# R5 — Go Architecture: PG Job Queue, Persistence, Storage, Config (Phase 1 research)

Agent: R5 · Date: 2026-11-02 · Status: complete.
Note: repo has evolved since initial audit — now has internal/database/pool.go, internal/storage/storage.go (minio-go v7.4.1 in go.mod, MinIO in docker-compose.yml), internal/logging/logger.go, internal/circuit/breaker.go, openapi.yaml, .env.example. Mains already use pgxpool (not single *pgx.Conn); no db.go mask() anymore; only continuity/manager.go still takes *pgx.Conn. Nil-DB panic in jobs.Orchestrator is still real (job.go:91,139,167,268).

## 1. Job queue: hand-rolled on generation_jobs (not River yet)
- River gives SKIP LOCKED/leader election/unique jobs but splits schema; hand-rolled = zero new deps, one schema. Current code is NOT a PG queue: in-memory chan cap 100 (job.go:59), DB write-only; jobs submitted via cmd/api invisible to cmd/media-mcp workers (cross-process breakage).
- Claim query (one tx): SELECT ... WHERE status='available' OR (status='retrying' AND retry_at<=NOW()) ORDER BY priority DESC, created_at LIMIT n FOR UPDATE SKIP LOCKED; UPDATE ... SET status='running', locked_at=NOW(), worker_id, attempts+1 RETURNING *.
- States: pending -> available -> running -> completed | retrying(retry_at) | failed (dead-letter at attempts>=max_attempts) | cancelled. Schema 001 lacks retry_at, attempts, max_attempts, last_error, provider_job_id, idempotency_key, locked_at, worker_id -> migration 002.
- Reaper: workers heartbeat locked_at ~15s; reaper requeues running jobs with stale locked_at using DB NOW() (not app time).
- Unique jobs: idempotency_key TEXT UNIQUE + INSERT ... ON CONFLICT DO NOTHING RETURNING id.
- Composite partial index (status, priority DESC, created_at) WHERE status IN ('available','retrying').
- Concurrency: per-provider semaphore + global cap (cfg.Job.ConcurrencyLimit defined but unused, config.go:64,110).

## 2. Retry policy
None today (processJob fails once, job.go:212-247; Retry manual-only; JOB_RETRY_DELAY/JOB_TIMEOUT dead config). Design: backoff min(cap, base*2^attempts) + full jitter, retry_at = NOW()+sleep (base 1s cap 5m); typed error {StatusCode, Retryable} in adapter layer; 429/5xx/timeout retryable, other 4xx permanent; dead-letter at max attempts; job timeout via ctx deadline + heartbeat, reaper as backstop.

## 3. Graceful shutdown
worker main uses context.Background(), exits on SIGTERM without stopping orchestrator. Design: stop accepting -> drain (wg.Wait, grace 30s) -> jobs past grace get ctx cancel, status back to 'available' without attempts increment; startup requeue: UPDATE ... SET status='available' WHERE status='running' (plus stale-locked_at reaper for cross-instance).

## 4. pgx: pool everywhere, nil-safe orchestrator
Use database.NewPool (pool.go:44-78) in all mains instead of hand-rolled DSN strings; convert continuity.Manager off *pgx.Conn (manager.go:15,18). NewOrchestrator(nil,...) must return InMemoryOrchestrator, not panic. DB is the ONLY source of truth — delete the o.jobs map (root of dual-state races; Cancel mutates shared *Job without lock job.go:135 while workers mutate job.go:213-246).

## 5. Persistence defects (file:line)
- job.go:266-273 updateJobStatus marshals resultJSON but UPDATE has no result column; error swallowed (_ = err).
- job.go:96-98,262-264 GetStatus reads map first; job.go:300-305 scanJob ignores unmarshal errors; job.go:100-105 Submit blocks forever on full channel with background ctx (add default/timeout -> 503 + Retry-After).
- database/schema.go:18-46 Migrate is validation-only; nothing applies migrations/*.sql at runtime (pool.go:154-193 reads via os.ReadDir).

## 6. Migrations
Embed with //go:embed migrations/*.sql; schema_migrations(version PK, checksum, applied_at); pg_advisory_lock(hashtext('omega_migrations')) around run (3 processes start concurrently); each migration idempotent + one tx. Migration 002 adds: provider_job_id, idempotency_key UNIQUE, retry_at, attempts/max_attempts, last_error, locked_at, worker_id, job_events audit table, model_registry table mirroring models.yaml, assets.storage_key, updated_at trigger, composite claim index.

## 7. Storage layer
minio-go already pinned; S3Storage + AssetStorage exist (storage.go:18-23 interface, :34-66 client, :99-105 PresignedGetObject, :160-162 keys assets/{type}/{id}). Gaps: make keys content-addressed assets/{type}/{sha256}.{ext} + assets.storage_key column; bucket prefixes raw/ assets/ exports/ thumbs/ jobs/{job_id}/; multipart for >5GiB; local fs fallback implementing same Storage interface rooted at storage/assets (assembly.go:191 GetAssetPath hardcodes it); path traversal: validateAssetRef exists (assembly.go:173-184) but never called and GetAssetPath returns absolute inputs unchanged — wire validation in, filepath.Clean + prefix check, reject .. in S3 keys.

## 8. Config & secrets
config.Load() returns no error, no validation (port 0, workers 0 pass); change to Load() (*Config, error) fail-fast. No .env parsing though .env.example exists — load in mains only. logging/logger.go replaceAttr normalizes time/level only — add redaction for keys matching password|secret|api_key|token|authorization. DSN built inline with password in pool.go:45-46, cmd/api/main.go:32-34, cmd/worker/main.go:25-27, cmd/media-mcp/main.go:47-49; only media-mcp sanitizes (sanitizeDSNErr). Route all mains through database.NewPool + shared sanitizer; switch std log -> slog.

## 9. API surface
cmd/api handlers are canned JSON (main.go:118-142) though openapi.yaml:24-251 already specifies /health /models /jobs /jobs/{id} /retry /result. Propose Go 1.22 mux patterns: GET /v1/models, POST /v1/jobs (Idempotency-Key header, MaxBytesReader 4MiB), GET /v1/jobs/{id}, POST /v1/jobs/{id}/cancel|retry, GET /v1/jobs/{id}/result, GET /v1/assets, POST /v1/assets/{id}/approve, GET /v1/assets/{id}/url (presigned TTL), GET /health, GET /ready (DB ping via pool.Health, migrations applied, storage reachable). OMEGA_API_KEYS env auth exists (main.go:69-75) for dev.

## 10. Edge cases
DB down at startup (API degraded /health + /ready 503, retry Ping with backoff); DB down mid-job (status write failure must not be swallowed — outbox/retry); pool exhaustion (size pool >= workers+reaper+API+heartbeats; MaxConnLifetime); queue overflow (503+Retry-After); duplicate submit (idempotency key); worker crash (reaper + provider idempotency via provider_job_id); clock skew (DB NOW()); huge request JSON (cap at Submit); migration races (advisory lock); cross-process visibility (PG claim loop makes api/mcp/worker interchangeable).

## 11. Open questions
hand-rolled vs River threshold; which processes run workers (spec prefers one deployable); idempotency key client vs derived; dead-letter UX; presign TTL + proxy vs direct; retention/lifecycle of raw intermediates; single vs per-env buckets + cred rotation; heartbeat 15s/reaper 2min and 3600s job timeout vs long video jobs; model_registry yaml vs DB table; when to move from OMEGA_API_KEYS to managed secrets.
