# A3 — Database Schema Deep Dive: migration 002 (Phase 2)

Agent: A3 · Date: 2026-11-02 · Status: complete. Full DDL below is the authoritative migration 002 draft.

## migration 002_production_ready.sql (summary; full DDL in agent output — apply in Phase 3)
- Wrap in BEGIN + pg_advisory_lock(hashtext('omega_migrations')) + schema_migrations(version PK, checksum) + COMMIT.
- generation_jobs += provider_job_id, idempotency_key (UNIQUE), retry_at, attempts, max_attempts, last_error, locked_at, worker_id; backfill from retry_count/max_retries/error; map legacy pending/queued -> available; CHECK status IN (pending,available,running,retrying,completed,failed,cancelled); partial composite claim index (status, priority DESC, created_at) WHERE status IN ('available','retrying'); indexes on provider_job_id, locked_at (running), retry_at.
- job_events append-only audit (trigger prevent_mutation + REVOKE UPDATE,DELETE): job_id FK CASCADE, event_type, worker_id, payload JSONB.
- assets += storage_key (UNIQUE partial), sha256, version, parent_asset_id (self FK SET NULL), seed, prompt_hash, effective_params JSONB + GIN; job_id FK -> ON DELETE SET NULL.
- lighting_refs new table (LIGHT-01: exposure, torch_color_temp_k, shadow_direction, fog_density).
- character_references/environment_references += reference_image_asset_id, depth_map_asset_id (env), prompt_template, negative_prompt, seed, lora_asset_id, lighting_ref (FKs to assets SET NULL; lighting RESTRICT).
- scene_specs += start/end_frame_asset_id (FK assets), duration_sec, depends_on JSONB, required_assets JSONB, prompt_template_version, seed + GIN indexes.
- continuity_checks += ssim, psnr, clip_score, threshold, verdict CHECK (pass,warn,fail).
- asset_approvals + audit_log append-only tables.
- model_registry table: id PK, provider, category, capabilities JSONB GIN, endpoint/limits/output JSONB, verification, account_status, approved, commercial_use, licensing_notes, is_healthy, consecutive_failures, known_errors JSONB, last_verified_at, last_health_check_at, source, synced_at.
- exports += preset, resolution, fps, loudness_target, output_storage_key.
- set_updated_at() trigger on all mutable tables; timeline_clips += updated_at.

## Queue SQL (verbatim, in agent output)
(a) claim: UPDATE ... WHERE id = (SELECT id ... WHERE status IN ('available','retrying') AND (retry_at IS NULL OR retry_at<=NOW()) ORDER BY priority DESC, created_at FOR UPDATE SKIP LOCKED LIMIT 1) SET status='running', locked_at=NOW(), worker_id, attempts+1 ... RETURNING. (b) heartbeat every 15s: UPDATE ... SET locked_at=NOW() WHERE id AND worker_id AND status='running' RETURNING id (0 rows = lock lost). (c) reaper every 60s vs DB NOW(): stale running -> retrying with retry_at = NOW() + LEAST(60*2^attempts, 3600)s, or failed if attempts>=max_attempts; sweeper pending->available. (d) unique-job insert ON CONFLICT (idempotency_key) DO NOTHING RETURNING id, fallback SELECT. (e) startup requeue: running/retrying with stale locked_at -> available.

## Schema/code mismatches (file:line)
- job.go:269-275 result never written (resultJSON discarded); job.go:89-92 Submit lacks idempotency_key; job.go:109-115 GetStatus reads in-memory map first (delete map, DB only); job.go:215-250 sync-only processJob needs provider_job_id polling (R2); job.go:101-106 Submit blocks on full channel -> 503+Retry-After; JobStatusQueued not in new CHECK; scanJob ignores unmarshal errors (job.go:304,307).
- continuity/manager.go:151-164 genID process-local counter -> uuid; INSERT omits checked_by + new metric columns; column lists miss new R7 columns.
- 001 assets.uri vs storage.go deriving keys assets/{type}/{id} on the fly (never stored) -> content-addressed storage_key; exports lacks preset/fps/etc; assembly.go 30fps hardcode vs SVD fps (R2); no model_registry/job_events/asset_approvals/audit_log/lighting_refs in 001; schema.go Migrate validation-only (nothing applies migrations at runtime).

## Edge cases
idempotent migration + advisory lock (3 processes); CREATE INDEX CONCURRENTLY note for large tables; SKIP LOCKED claim correctness with matching partial index; CHECK vs enums; GIN jsonb_path_ops for depends_on; job_events/audit_log monthly partitioning at >10M rows, retention windows (jobs 90d cold, audit 7y append-only, raw/ intermediates 30d S3 lifecycle, approved assets permanent content-addressed); FK ON DELETE semantics (CASCADE children, SET NULL assets, RESTRICT lighting); reaper uses DB NOW() (clock-skew safe); heartbeat 15s / stale 120s; job timeout >= video duration.
