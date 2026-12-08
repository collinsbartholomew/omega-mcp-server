# A5 — Complete Failure-Mode Catalogue (Phase 2)

Agent: A5 · Date: 2026-11-02 · Status: complete.

## 1. Provider failures (NVIDIA/NVCF)
401/403 permanent (account_status=denied, alert, key-revocation playbook); 404 on result URL retryable once (download immediately on poll-200; 404 -> re-submit same idempotency_key); 422 permanent (parse detail, clamp params client-side: aspect 1024x576, duration caps, w/h whitelist, TRELLIS 77 chars); 429 retryable (honor Retry-After + x-ratelimit-*; pre-emptive self-throttle at <10% remaining); 5xx/timeout/transport retryable (min(cap, base*2^attempt)+full jitter, per-request ctx 30-60s replacing 120s client-wide timeout adapter.go:64/config.go:96); moderation 4xx permanent (content_policy_violation, never loop); NVCF 202 poll failure retryable backoff 2s cap 30s, persist provider_job_id (migration 002), requeue poller not block worker (fix job.go:203-238), 202 without NVCF-REQID = hard error; schema drift -> versioned parsers + known_errors + magic-byte sniff (flux JPEG vs png); duplicate submit after crash -> idempotency_key UNIQUE + ON CONFLICT (A3) + provider_job_id reuse.
Cross-cutting: circuit breaker per model (circuit/breaker.go exists, unwired; count only retryable); bulkhead per provider (semaphores); failover NVIDIA -> Runway Act-One/Kling/Luma/Veo 3.1/Hailuo/Pika via same adapters.Provider interface gated on breaker+is_healthy; cost guard budgets per job/day.

## 2. Queue/orchestrator
claim races -> SKIP LOCKED + partial index + delete o.jobs map (job.go:135 vs 213-246 race); heartbeat 15s RETURNING id (0 rows = lock lost), stale 120s reaper every 60s vs DB NOW() (clock-skew safe), startup requeue (fix worker main.go:58-68); worker crash -> reaper + provider idempotency; queue overflow -> 503+Retry-After (fix job.go:100-105 block); dead letters at max attempts + poison-prompt detection via prompt_hash; priority aging (priority + age_boost); DB down mid-job -> do NOT swallow status-write errors (job.go:266-275) -> outbox or fail-to-retrying; pool sizing; nil-DB panic -> InMemoryOrchestrator (media-mcp main.go:52-58, job.go unguarded Exec).

## 3. Storage
content-addressed keys assets/{type}/{sha256}.{ext} + storage_key column; multipart >5GiB + resume + ETag/sha256 verify; presign TTL + re-presign, CDN URLs without Bearer; path traversal -> wire validateAssetRef (assembly.go:173-184 unused) into GetAssetPath (:191); corrupt object -> sha256 verify + magic sniff; bucket-create-on-init + /ready probe; MinIO down -> file:// fallback same interface; size cap MaxFileSizeMB on GetResult (adapter.go:197-214 lacks it); never inline >4MiB over MCP.

## 4. ffmpeg
hang -> CommandContext + deadline + Setpgid + Kill(-pid, SIGKILL) + stderr-silence watchdog; crash -> stderr tail (trunc 64KiB) in last_error; corrupt input -> ffprobe pre-check (r_frame_rate vs avg -> fps=24), zero-length reject, anullsrc for missing audio; disk full -> Statfs 3x headroom; atomic output tmp+rename in per-job MkdirTemp; post-encode ffprobe verify; zombies -> process-group kill + Wait; filter injection -> args array + escape/-filter_complex_script + validateAssetRef; fix silent-wrong-output defects: unmarshalJSON no-op, [v0]-only map, 30fps hardcode (R6 §1).

## 5. MCP/API
stdio EPIPE -> stderr-only logging, clean exit; client disconnect mid-job -> job continues in PG, poll via GET /v1/jobs/{id}; oversized -> 4MiB caps both transports; malformed args -> IsError not Go error; concurrent handlers -> PG-only state; restart -> no-op; HTTP -> StreamableHTTPHandler Stateless (fix main.go:79-88 stdio fallback); genID counter -> uuid (continuity/manager.go:151-164).

## 6. End-to-end production
dependency_not_approved gate (scene_specs.depends_on + approvals; fail fast, never silent omit); continuity verdict blocks export (A3 CHECK); narration longer than shot -> word-timestamp check vs scene_specs.duration_sec at planning; missing audio track -> anullsrc + separate audio pipeline (video endpoints silent); license gate -> reject commercial export if any asset used non-commercial model (Canary CC-BY-NC); key revoked mid-production -> 401/403 -> denied + breaker + failover, queued jobs re-routed.

## 7. Degradation modes
DB down: /health 200, /ready 503, POST /v1/jobs 503+Retry-After, worker drains, MCP read-only tools from cached registry, no stale writes. No NVIDIA key: mock provider fixtures (OMEGA_ALLOW_MOCK_PROVIDER=true only). No MinIO: file:// fallback. No ffmpeg: reject export jobs with ffmpeg_unavailable, /ready degraded.

## 8. Monitoring/alerting
Structured logs per provider call {model,status,latency_ms,retryable,req_id}; counters provider_calls/retries, breaker transitions (breaker.go Stats), queue_depth{status}, job_duration, reaper_reclaims, dead_letters, attempts histogram, storage bytes+sha mismatches+fallbacks, ffmpeg exit codes+disk headroom, MCP sessions+payload rejects+EPIPE. SLOs: job success >=99% 7d (excl client 4xx), p95 latency image<60s video<900s, queue depth<100. Alerts: success<95% 15min page; auth failure page; breaker open>5min page; dead letters>0 ticket; queue>500 10min ticket; disk<10% page; sha mismatch>0 page.

## 9. Chaos test plan (Phase 3)
kill -9 worker mid-job (requeue + provider_job_id reuse + single completion); kill DB mid-job (no swallowed writes, retrying/outbox, /ready 503); 429 storm (Retry-After backoff, breaker opens, eventual success); corrupt S3 object (sha mismatch detected, clean fail, metric); ffmpeg SIGKILL (group kill, no partial final, idempotent rerun); MCP disconnect mid-job (job continues, reconnect poll, idempotency_key dedupe); poison prompt 422 -> dead-letter; queue overflow -> 503; presign expiry -> re-presign; path traversal asset ref -> rejected.

## 10. Open questions
NVCF cancel route + result expiry [live-probe]; x-ratelimit header presence (degrade gracefully); failover cost/latency thresholds; outbox vs fail-to-retrying (pick one); dead-letter UX; heartbeat 15s/120s vs 3600s timeout for long Cosmos jobs; retention 30d raw vs 7y audit; job_events partitioning needed only >10M rows; NTP skew <1s deploy check; priority aging owner.
