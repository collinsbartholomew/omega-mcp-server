# R2 — NVIDIA Hosted Video Generation APIs (Phase 1 research)

Agent: R2 · Date: 2026-11-02 · Status: complete. Unprobed facts tagged [UNVERIFIED].

## 1. Stable Video Diffusion (SVD)
- Route: POST https://ai.api.nvidia.com/v1/genai/stabilityai/stable-video-diffusion, Bearer nvapi key — HIGH (spec §2; models.yaml:262-292; adapter.go:28). Account enablement per-key [UNVERIFIED].
- Request (image-to-video only) [UNVERIFIED wire names]: `image` (b64/data-URL), `height`/`width` (SVD native 1024x576 landscape / 576x1024 portrait), `num_frames` (14 SVD, 25 SVD-XT), `fps` (6-30), `motion_bucket_id` (1-255), `noise_aug_strength` (0-1), `seed`, `cfg_scale`, optional `steps`.
- Response: sync 200 with video bytes/JSON envelope (accept `{"video":b64}`, artifacts[], data[] variants), or 202 + NVCF-REQID.
- Limits: single image input ~1024px long edge [UNVERIFIED byte cap]; clip ~0.5-4s; models.yaml max_duration_sec:5 [UNVERIFIED]; SVD checkpoint licensing applies (models.yaml:288).

## 2. Cosmos family
- Hosts: ai.api.nvidia.com (/v1/cosmos/...) and build.nvidia.com. Model IDs with HIGH existence confidence: nvidia/cosmos-predict1-5b, cosmos-predict1-7b (text/image/video2world), cosmos-transfer1-7b (2025-06-13), cosmos-transfer2_5-2b (2026-02-26), cosmos-reason2-8b, cosmos3-nano / cosmos3-super NIMs. Exact /v1/cosmos slugs per model [UNVERIFIED] except spec's POST /v1/cosmos/nvidia/cosmos3-nano (models.yaml:228-260).
- Transfer2.5-2B NIM schema (HIGH, quoted from NIM docs): source MP4 `video` + `prompt` + control (`edge`/`depth`/`vis`/`seg`, b64/URL), optional `mask`, `control_weight` (0-1, >1 normalized), `guidance` 0-7, `num_steps` default 35, `num_conditional_frames` 1-2, source 93-480 frames, `resolution` 256|480|512|720, output matches input resolution. Transfer1 controls: depth/seg/edge/vis/keypoint/HDMap/LiDAR.
- Output MP4 [UNVERIFIED envelope for cosmos3-nano]; async = 202 + NVCF-REQID, poll GET https://api.nvcf.nvidia.com/v2/nvcf/pexec/status/{reqid} (HIGH mechanics, garak nvcf.py). Webhooks [UNVERIFIED] — don't rely on them.
- Caps: Predict1/Transfer1 720p-1080p multi-second; Transfer2.5 source 93-480 frames (~3-16s @30fps) [MEDIUM]; cosmos3-nano max_duration_sec:10 guess [UNVERIFIED].

## 3. Go async design
Submit -> 202 + NVCF-REQID -> store provider_job_id -> poll every 5s with exp backoff + full jitter (base 2s cap 30s) -> on 200 download result into storage with size cap. Two timeout layers: per-request ctx timeout 30-60s (replacing hardcoded 120s client timeout) vs overall job deadline cfg.Job.JobTimeout (3600s default, config.go:109). Cancel = local (stop polling); NVCF delete route [UNVERIFIED]. Idempotency: client key = hash(model+params+asset refs) stored in generation_jobs; re-submit after crash reuses provider_job_id (NVCF has no idempotency header [UNVERIFIED]).

## 4. Mapping to adapters.Provider + jobs.Orchestrator
interface.go:37-45. Sync providers (FLUX/SD/SVD-if-200): Generate returns final result with AssetRef after download; other methods "not supported". Async (202/Cosmos/TRELLIS): Generate returns Status=accepted, JobID=NVCF-REQID; GetJobStatus polls NVCF; GetResult streams asset. processJob (job.go:203-238) assumes sync-only — must persist provider_job_id (NEW column; 001_initial_schema.sql lacks it) and requeue poller instead of blocking worker up to 900s. Job struct needs ProviderJobID field.

## 5. Defects in current code (file:line)
1. adapter.go:148,178,198 guessed /v1/jobs/* routes — replace with NVCF polling.
2. adapter.go:64 + config.go:96 — 120s client-wide timeout wrong for video; per-request ctx + long poll ctx.
3. job.go:203-238 — no retry/backoff/timeout; ignores cfg.Job.JobTimeout; no provider_job_id.
4. cmd/worker/main.go:58-68 — exits on signal without stopping orchestrator; no requeue of stuck 'running' jobs on startup.
5. cmd/media-mcp/main.go:52-58 — nil DB into NewOrchestrator; job.go:90,114,134,162,259 call o.db.Exec unguarded -> panic. Use InMemoryOrchestrator.
6. adapter.go:216-230 generic body matches no real SVD/Cosmos schema.
7. adapter.go:232-239 NVIDIAResponse matches no real envelope.
8. adapter.go:100-145 no 202 handling, no retry, maxRetries unused (:55,67).
9. models.yaml:245,277 duration/rpm guesses; asynchronous:false wrong for 202.
10. omega/internal/generation/videos/ is an empty dir — no video package despite spec §4.

## 6. Alternative video providers for character animation [UNVERIFIED pending probes]
- Runway Gen-4/Act-One: POST /v1/videos async, poll /v1/tasks/{id}, start/end images, Act-One performance transfer for lip/face — best for BOY-01 dialogue.
- Kling: /v1/videos/text2video + /image2video, image_tail last frame, motion/lip-sync modes, 5-10s.
- Luma: /v1/generations poll, keyframes first/last; no lip sync.
- Veo 3.1: predictLongRunning, image+reference inputs, native audio/lip sync, 8s 720p/1080p.
- MiniMax Hailuo: /v1/video_generation async, first/last frame, strong consistency, up to 10s.
- Pika: /v1/videos/generate async, ingredients/first frame, separate lip-sync endpoints.
All submit->poll async -> same §4 mapping.

## 7. Edge cases
Video input size (controls tens of MB; stream, never inline > few MB vs 4MiB MCP cap); keyframe conditioning + aspect mismatch -> 422, normalize to 1024x576/576x1024; fps mismatch: SVD 6-25fps vs assembly.go hardcoded 30fps -> ffmpeg fps=24 before concat; duration caps clamp client-side; seed=0 semantics [UNVERIFIED], log effective seed per shot; 429 during poll = retryable; result URL expiry [UNVERIFIED] -> download immediately on 200, 404 -> re-submit same idempotency key; moderation 4xx non-retryable -> content_policy_violation; verify output magic bytes (don't trust media_type); video endpoints return SILENT video — audio is separate track (spec §7); 202 without NVCF-REQID = hard error; never b64 video over MCP.

## 8. Open questions for Phase 2
1. Live-probe SVD: field names, w/h sets, fps set, 14 vs 25, sync vs 202 trigger, envelope, errors. 2. Exact /v1/cosmos slugs/schemas per model on our key; 202 applicability; result expiry; webhooks. 3. NVCF completion schema (asset URL vs inline); cancel route. 4. Video pricing/quota headers; SVD vs Cosmos billing. 5. Self-hosted Transfer2.5-2B NIM cost at our shot volume. 6. Lip-sync/first-last-frame per alternative provider. 7. Migration adding provider_job_id + idempotency_key; requeue-on-startup for running jobs. 8. ffmpeg fps normalization policy in production/assembly.go.
