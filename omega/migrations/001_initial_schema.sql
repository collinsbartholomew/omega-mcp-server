-- Omega Production Database Schema
-- Migration 001: Initial schema

CREATE TABLE IF NOT EXISTS generation_jobs (
    id              VARCHAR(255) PRIMARY KEY,
    model_id        VARCHAR(255) NOT NULL,
    category        VARCHAR(50)  NOT NULL,
    status          VARCHAR(50)  NOT NULL DEFAULT 'pending',
    request         JSONB        NOT NULL,
    result          JSONB,
    error           TEXT,
    created_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW(),
    started_at      TIMESTAMPTZ,
    completed_at    TIMESTAMPTZ,
    retry_count     INTEGER      NOT NULL DEFAULT 0,
    max_retries     INTEGER      NOT NULL DEFAULT 3,
    priority        INTEGER      NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_generation_jobs_status ON generation_jobs(status);
CREATE INDEX IF NOT EXISTS idx_generation_jobs_model_id ON generation_jobs(model_id);
CREATE INDEX IF NOT EXISTS idx_generation_jobs_created_at ON generation_jobs(created_at);

CREATE TABLE IF NOT EXISTS assets (
    id              VARCHAR(255) PRIMARY KEY,
    job_id          VARCHAR(255) REFERENCES generation_jobs(id),
    type            VARCHAR(50)  NOT NULL,
    mime_type       VARCHAR(100),
    uri             TEXT         NOT NULL,
    size_bytes      BIGINT,
    duration_sec    DOUBLE PRECISION,
    metadata        JSONB        DEFAULT '{}',
    approved        BOOLEAN      NOT NULL DEFAULT FALSE,
    approved_at     TIMESTAMPTZ,
    approved_by     VARCHAR(255),
    created_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_assets_job_id ON assets(job_id);
CREATE INDEX IF NOT EXISTS idx_assets_type ON assets(type);
CREATE INDEX IF NOT EXISTS idx_assets_approved ON assets(approved);

CREATE TABLE IF NOT EXISTS character_references (
    id              VARCHAR(255) PRIMARY KEY,
    name            VARCHAR(255) NOT NULL,
    description     TEXT,
    face_description TEXT,
    hair_description TEXT,
    body_proportions TEXT,
    age_appearance  VARCHAR(50),
    clothing        TEXT,
    locked          BOOLEAN      NOT NULL DEFAULT FALSE,
    version         INTEGER      NOT NULL DEFAULT 1,
    created_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_character_references_name ON character_references(name);
CREATE INDEX IF NOT EXISTS idx_character_references_locked ON character_references(locked);

CREATE TABLE IF NOT EXISTS environment_references (
    id              VARCHAR(255) PRIMARY KEY,
    name            VARCHAR(255) NOT NULL,
    description     TEXT,
    layout          TEXT,
    lighting        TEXT,
    locked          BOOLEAN      NOT NULL DEFAULT FALSE,
    version         INTEGER      NOT NULL DEFAULT 1,
    created_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_environment_references_name ON environment_references(name);

CREATE TABLE IF NOT EXISTS scene_specs (
    id              VARCHAR(255) PRIMARY KEY,
    shot_id         VARCHAR(255) NOT NULL UNIQUE,
    start_state     TEXT,
    end_state       TEXT,
    camera_position TEXT,
    motion          TEXT,
    continuity_req  TEXT,
    created_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_scene_specs_shot_id ON scene_specs(shot_id);

CREATE TABLE IF NOT EXISTS continuity_checks (
    id              VARCHAR(255) PRIMARY KEY,
    shot_id         VARCHAR(255) NOT NULL,
    next_shot_id    VARCHAR(255),
    consistent      BOOLEAN      NOT NULL DEFAULT TRUE,
    issues          JSONB        DEFAULT '[]',
    checked_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW(),
    checked_by      VARCHAR(255)
);

CREATE INDEX IF NOT EXISTS idx_continuity_checks_shot_id ON continuity_checks(shot_id);

CREATE TABLE IF NOT EXISTS timelines (
    id              VARCHAR(255) PRIMARY KEY,
    name            VARCHAR(255) NOT NULL,
    status          VARCHAR(50)  NOT NULL DEFAULT 'draft',
    created_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS timeline_clips (
    id              VARCHAR(255) PRIMARY KEY,
    timeline_id     VARCHAR(255) REFERENCES timelines(id),
    asset_id        VARCHAR(255) REFERENCES assets(id),
    start_time      DOUBLE PRECISION NOT NULL DEFAULT 0,
    duration_sec    DOUBLE PRECISION NOT NULL,
    order_index     INTEGER      NOT NULL DEFAULT 0,
    created_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_timeline_clips_timeline_id ON timeline_clips(timeline_id);

CREATE TABLE IF NOT EXISTS exports (
    id              VARCHAR(255) PRIMARY KEY,
    timeline_id     VARCHAR(255) REFERENCES timelines(id),
    format          VARCHAR(50)  NOT NULL,
    status          VARCHAR(50)  NOT NULL DEFAULT 'pending',
    download_url    TEXT,
    created_at      TIMESTAMPTZ  NOT NULL DEFAULT NOW(),
    completed_at    TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_exports_timeline_id ON exports(timeline_id);
