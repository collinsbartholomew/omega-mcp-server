-- ============================================================
-- Omega Production — Migration 002: production-ready queue,
-- assets provenance, continuity, approvals, audit, model registry
-- Idempotent: safe to re-run (IF NOT EXISTS guards).
-- ============================================================

-- 1. generation_jobs: queue hardening columns
ALTER TABLE generation_jobs ADD COLUMN IF NOT EXISTS provider_job_id TEXT;
ALTER TABLE generation_jobs ADD COLUMN IF NOT EXISTS idempotency_key TEXT;
ALTER TABLE generation_jobs ADD COLUMN IF NOT EXISTS retry_at TIMESTAMPTZ;
ALTER TABLE generation_jobs ADD COLUMN IF NOT EXISTS attempts INTEGER NOT NULL DEFAULT 0;
ALTER TABLE generation_jobs ADD COLUMN IF NOT EXISTS max_attempts INTEGER NOT NULL DEFAULT 3;
ALTER TABLE generation_jobs ADD COLUMN IF NOT EXISTS last_error TEXT;
ALTER TABLE generation_jobs ADD COLUMN IF NOT EXISTS locked_at TIMESTAMPTZ;
ALTER TABLE generation_jobs ADD COLUMN IF NOT EXISTS worker_id TEXT;

UPDATE generation_jobs SET attempts = retry_count WHERE attempts = 0 AND retry_count > 0;
UPDATE generation_jobs SET max_attempts = max_retries WHERE max_attempts = 3 AND max_retries <> 3;
UPDATE generation_jobs SET last_error = error WHERE last_error IS NULL AND error IS NOT NULL;
UPDATE generation_jobs SET status = 'available' WHERE status IN ('pending', 'queued');

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ck_generation_jobs_status') THEN
        ALTER TABLE generation_jobs ADD CONSTRAINT ck_generation_jobs_status
            CHECK (status IN ('pending','available','running','retrying','completed','failed','cancelled'));
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'uq_generation_jobs_idempotency_key') THEN
        ALTER TABLE generation_jobs ADD CONSTRAINT uq_generation_jobs_idempotency_key UNIQUE (idempotency_key);
    END IF;
END $$;

CREATE INDEX IF NOT EXISTS idx_generation_jobs_claim
    ON generation_jobs (status, priority DESC, created_at)
    WHERE status IN ('available', 'retrying');

CREATE INDEX IF NOT EXISTS idx_generation_jobs_provider_job_id
    ON generation_jobs (provider_job_id) WHERE provider_job_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_generation_jobs_reaper
    ON generation_jobs (locked_at) WHERE status = 'running';
CREATE INDEX IF NOT EXISTS idx_generation_jobs_retry_at
    ON generation_jobs (retry_at) WHERE status = 'retrying';

-- 2. job_events append-only audit trail
CREATE TABLE IF NOT EXISTS job_events (
    id         BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    job_id     VARCHAR(255) NOT NULL REFERENCES generation_jobs(id) ON DELETE CASCADE,
    event_type VARCHAR(50)  NOT NULL,
    worker_id  TEXT,
    payload    JSONB NOT NULL DEFAULT '{}',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_job_events_job_id ON job_events (job_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_job_events_type ON job_events (event_type, created_at);

-- 3. assets: content-addressed storage + provenance
ALTER TABLE assets ADD COLUMN IF NOT EXISTS storage_key TEXT;
ALTER TABLE assets ADD COLUMN IF NOT EXISTS sha256 CHAR(64);
ALTER TABLE assets ADD COLUMN IF NOT EXISTS version INTEGER NOT NULL DEFAULT 1;
ALTER TABLE assets ADD COLUMN IF NOT EXISTS parent_asset_id VARCHAR(255);
ALTER TABLE assets ADD COLUMN IF NOT EXISTS seed BIGINT;
ALTER TABLE assets ADD COLUMN IF NOT EXISTS prompt_hash CHAR(64);
ALTER TABLE assets ADD COLUMN IF NOT EXISTS effective_params JSONB NOT NULL DEFAULT '{}';

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'fk_assets_parent') THEN
        ALTER TABLE assets ADD CONSTRAINT fk_assets_parent
            FOREIGN KEY (parent_asset_id) REFERENCES assets(id) ON DELETE SET NULL;
    END IF;
END $$;

-- Ensure job_id FK is ON DELETE SET NULL (keep assets when jobs archived)
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'assets_job_id_fkey') THEN
        ALTER TABLE assets DROP CONSTRAINT assets_job_id_fkey;
    END IF;
    ALTER TABLE assets ADD CONSTRAINT assets_job_id_fkey
        FOREIGN KEY (job_id) REFERENCES generation_jobs(id) ON DELETE SET NULL;
END $$;

CREATE UNIQUE INDEX IF NOT EXISTS ux_assets_storage_key ON assets (storage_key) WHERE storage_key IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_assets_sha256 ON assets (sha256) WHERE sha256 IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_assets_parent ON assets (parent_asset_id) WHERE parent_asset_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_assets_version ON assets (id, version DESC);
CREATE INDEX IF NOT EXISTS gin_assets_effective_params ON assets USING GIN (effective_params);

-- 4. Continuity workflow tables
CREATE TABLE IF NOT EXISTS lighting_refs (
    id                 VARCHAR(255) PRIMARY KEY,
    name               VARCHAR(255) NOT NULL,
    description        TEXT,
    exposure           TEXT,
    torch_color_temp_k INTEGER,
    shadow_direction   TEXT,
    fog_density        DOUBLE PRECISION,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE character_references ADD COLUMN IF NOT EXISTS reference_image_asset_id VARCHAR(255);
ALTER TABLE character_references ADD COLUMN IF NOT EXISTS prompt_template TEXT;
ALTER TABLE character_references ADD COLUMN IF NOT EXISTS negative_prompt TEXT;
ALTER TABLE character_references ADD COLUMN IF NOT EXISTS seed BIGINT;
ALTER TABLE character_references ADD COLUMN IF NOT EXISTS lora_asset_id VARCHAR(255);
ALTER TABLE character_references ADD COLUMN IF NOT EXISTS lighting_ref VARCHAR(255);

ALTER TABLE environment_references ADD COLUMN IF NOT EXISTS reference_image_asset_id VARCHAR(255);
ALTER TABLE environment_references ADD COLUMN IF NOT EXISTS depth_map_asset_id VARCHAR(255);
ALTER TABLE environment_references ADD COLUMN IF NOT EXISTS prompt_template TEXT;
ALTER TABLE environment_references ADD COLUMN IF NOT EXISTS negative_prompt TEXT;
ALTER TABLE environment_references ADD COLUMN IF NOT EXISTS seed BIGINT;
ALTER TABLE environment_references ADD COLUMN IF NOT EXISTS lora_asset_id VARCHAR(255);
ALTER TABLE environment_references ADD COLUMN IF NOT EXISTS lighting_ref VARCHAR(255);

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'fk_charref_image') THEN
        ALTER TABLE character_references ADD CONSTRAINT fk_charref_image
            FOREIGN KEY (reference_image_asset_id) REFERENCES assets(id) ON DELETE SET NULL;
        ALTER TABLE character_references ADD CONSTRAINT fk_charref_lora
            FOREIGN KEY (lora_asset_id) REFERENCES assets(id) ON DELETE SET NULL;
        ALTER TABLE character_references ADD CONSTRAINT fk_charref_lighting
            FOREIGN KEY (lighting_ref) REFERENCES lighting_refs(id) ON DELETE RESTRICT;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'fk_envref_image') THEN
        ALTER TABLE environment_references ADD CONSTRAINT fk_envref_image
            FOREIGN KEY (reference_image_asset_id) REFERENCES assets(id) ON DELETE SET NULL;
        ALTER TABLE environment_references ADD CONSTRAINT fk_envref_depth
            FOREIGN KEY (depth_map_asset_id) REFERENCES assets(id) ON DELETE SET NULL;
        ALTER TABLE environment_references ADD CONSTRAINT fk_envref_lora
            FOREIGN KEY (lora_asset_id) REFERENCES assets(id) ON DELETE SET NULL;
        ALTER TABLE environment_references ADD CONSTRAINT fk_envref_lighting
            FOREIGN KEY (lighting_ref) REFERENCES lighting_refs(id) ON DELETE RESTRICT;
    END IF;
END $$;

CREATE INDEX IF NOT EXISTS idx_charrefs_image ON character_references (reference_image_asset_id) WHERE reference_image_asset_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_envrefs_image ON environment_references (reference_image_asset_id) WHERE reference_image_asset_id IS NOT NULL;

ALTER TABLE scene_specs ADD COLUMN IF NOT EXISTS start_frame_asset_id VARCHAR(255);
ALTER TABLE scene_specs ADD COLUMN IF NOT EXISTS end_frame_asset_id VARCHAR(255);
ALTER TABLE scene_specs ADD COLUMN IF NOT EXISTS duration_sec DOUBLE PRECISION;
ALTER TABLE scene_specs ADD COLUMN IF NOT EXISTS depends_on JSONB NOT NULL DEFAULT '[]';
ALTER TABLE scene_specs ADD COLUMN IF NOT EXISTS required_assets JSONB NOT NULL DEFAULT '[]';
ALTER TABLE scene_specs ADD COLUMN IF NOT EXISTS prompt_template_version INTEGER;
ALTER TABLE scene_specs ADD COLUMN IF NOT EXISTS seed BIGINT;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'fk_scene_start_frame') THEN
        ALTER TABLE scene_specs ADD CONSTRAINT fk_scene_start_frame
            FOREIGN KEY (start_frame_asset_id) REFERENCES assets(id) ON DELETE SET NULL;
        ALTER TABLE scene_specs ADD CONSTRAINT fk_scene_end_frame
            FOREIGN KEY (end_frame_asset_id) REFERENCES assets(id) ON DELETE SET NULL;
    END IF;
END $$;

CREATE INDEX IF NOT EXISTS gin_scene_specs_depends_on ON scene_specs USING GIN (depends_on);
CREATE INDEX IF NOT EXISTS gin_scene_specs_required_assets ON scene_specs USING GIN (required_assets);

ALTER TABLE continuity_checks ADD COLUMN IF NOT EXISTS ssim DOUBLE PRECISION;
ALTER TABLE continuity_checks ADD COLUMN IF NOT EXISTS psnr DOUBLE PRECISION;
ALTER TABLE continuity_checks ADD COLUMN IF NOT EXISTS clip_score DOUBLE PRECISION;
ALTER TABLE continuity_checks ADD COLUMN IF NOT EXISTS threshold DOUBLE PRECISION;
ALTER TABLE continuity_checks ADD COLUMN IF NOT EXISTS verdict VARCHAR(20);
UPDATE continuity_checks SET verdict = CASE WHEN consistent THEN 'pass' ELSE 'fail' END WHERE verdict IS NULL;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ck_continuity_checks_verdict') THEN
        ALTER TABLE continuity_checks ADD CONSTRAINT ck_continuity_checks_verdict
            CHECK (verdict IN ('pass','warn','fail'));
    END IF;
END $$;

-- 5. Approvals + append-only audit
CREATE TABLE IF NOT EXISTS asset_approvals (
    id         BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    asset_id   VARCHAR(255) NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
    actor      VARCHAR(255) NOT NULL,
    action     VARCHAR(20) NOT NULL CHECK (action IN ('approved','rejected','locked','unlocked')),
    note       TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_asset_approvals_asset ON asset_approvals (asset_id, created_at DESC);

CREATE TABLE IF NOT EXISTS audit_log (
    id          BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    actor       VARCHAR(255) NOT NULL,
    action      VARCHAR(100) NOT NULL,
    entity_type VARCHAR(50)  NOT NULL,
    entity_id   VARCHAR(255),
    payload     JSONB NOT NULL DEFAULT '{}',
    ip          INET,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_audit_log_entity ON audit_log (entity_type, entity_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_audit_log_actor ON audit_log (actor, created_at DESC);

CREATE OR REPLACE FUNCTION prevent_mutation() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'append-only table %: UPDATE/DELETE forbidden', TG_TABLE_NAME;
END $$ LANGUAGE plpgsql;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgname = 'trg_asset_approvals_append_only') THEN
        CREATE TRIGGER trg_asset_approvals_append_only BEFORE UPDATE OR DELETE ON asset_approvals
        FOR EACH ROW EXECUTE FUNCTION prevent_mutation();
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgname = 'trg_audit_log_append_only') THEN
        CREATE TRIGGER trg_audit_log_append_only BEFORE UPDATE OR DELETE ON audit_log
        FOR EACH ROW EXECUTE FUNCTION prevent_mutation();
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgname = 'trg_job_events_append_only') THEN
        CREATE TRIGGER trg_job_events_append_only BEFORE UPDATE OR DELETE ON job_events
        FOR EACH ROW EXECUTE FUNCTION prevent_mutation();
    END IF;
END $$;
REVOKE UPDATE, DELETE ON asset_approvals, audit_log, job_events FROM PUBLIC;

-- 6. model_registry: DB mirror of configs/models.yaml
CREATE TABLE IF NOT EXISTS model_registry (
    id                   VARCHAR(255) PRIMARY KEY,
    provider             VARCHAR(100) NOT NULL,
    category             VARCHAR(50)  NOT NULL,
    capabilities         JSONB NOT NULL DEFAULT '[]',
    endpoint             JSONB NOT NULL DEFAULT '{}',
    limits               JSONB NOT NULL DEFAULT '{}',
    output               JSONB NOT NULL DEFAULT '{}',
    verification         VARCHAR(50)  NOT NULL DEFAULT 'pending',
    account_status       VARCHAR(50),
    approved             BOOLEAN NOT NULL DEFAULT FALSE,
    commercial_use       BOOLEAN NOT NULL DEFAULT FALSE,
    licensing_notes      TEXT,
    is_healthy           BOOLEAN NOT NULL DEFAULT FALSE,
    consecutive_failures INTEGER NOT NULL DEFAULT 0,
    known_errors         JSONB NOT NULL DEFAULT '[]',
    last_verified_at     TIMESTAMPTZ,
    last_health_check_at TIMESTAMPTZ,
    source               VARCHAR(50) NOT NULL DEFAULT 'models.yaml',
    synced_at            TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at           TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_model_registry_provider ON model_registry (provider, category);
CREATE INDEX IF NOT EXISTS idx_model_registry_approved ON model_registry (approved) WHERE approved;
CREATE INDEX IF NOT EXISTS idx_model_registry_healthy ON model_registry (is_healthy) WHERE is_healthy;
CREATE INDEX IF NOT EXISTS gin_model_registry_caps ON model_registry USING GIN (capabilities);

-- 7. exports extensions
ALTER TABLE exports ADD COLUMN IF NOT EXISTS preset VARCHAR(50);
ALTER TABLE exports ADD COLUMN IF NOT EXISTS resolution VARCHAR(20);
ALTER TABLE exports ADD COLUMN IF NOT EXISTS fps DOUBLE PRECISION;
ALTER TABLE exports ADD COLUMN IF NOT EXISTS loudness_target DOUBLE PRECISION;
ALTER TABLE exports ADD COLUMN IF NOT EXISTS output_storage_key TEXT;
ALTER TABLE exports ADD COLUMN IF NOT EXISTS updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW();

-- 8. updated_at triggers on all mutable tables
CREATE OR REPLACE FUNCTION set_updated_at() RETURNS trigger AS $$
BEGIN
    NEW.updated_at := NOW();
    RETURN NEW;
END $$ LANGUAGE plpgsql;

DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['generation_jobs','assets','character_references',
        'environment_references','lighting_refs','scene_specs','continuity_checks',
        'timelines','timeline_clips','exports','model_registry']
    LOOP
        IF NOT EXISTS (SELECT 1 FROM pg_trigger WHERE tgname = 'trg_' || t || '_updated_at') THEN
            EXECUTE format('CREATE TRIGGER trg_%I_updated_at BEFORE UPDATE ON %I
                            FOR EACH ROW EXECUTE FUNCTION set_updated_at()', t, t);
        END IF;
    END LOOP;
END $$;

ALTER TABLE timeline_clips ADD COLUMN IF NOT EXISTS updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW();
