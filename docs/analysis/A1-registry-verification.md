# A1 — Endpoint Registry Verification & Consolidation (Phase 2)

Agent: A1 · Date: 2026-11-02 · Status: complete.

## 1. Consolidated registry (hosts: ai.api.nvidia.com genai/cosmos; integrate.api.nvidia.com/v1 OpenAI-compat + /v1/asr; NVCF per-function invocation hosts + api.nvcf.nvidia.com polling; one nvapi- Bearer key covers all)
11 entries in models.yaml all verification:pending. Image: flux.1-dev/schnell, flux.2-klein-4b, flux-3-image-klein [slug UNVERIFIED], sd-3-medium, sdxl [slug UNVERIFIED] — routes [VERIFIED-spec]. 3D: trellis. Video: cosmos3-nano (/v1/cosmos/nvidia/cosmos3-nano, hosted_preview), SVD. Audio: magpie-tts-zeroshot + nemotron-voicechat paths GUESSED [UNVERIFIED]. Missing: cosmos-transfer2.5-2b (no hosted route), magpie-tts-multilingual (NVCF fn 877104f7..., /v1/audio/synthesize + /v1/audio/list_voices), all ASR (integrate /v1/asr multipart; /v1/audio/transcriptions maybe NIM-only; canary CC-BY-NC-4.0; whisper downloadable).

## 2. Contradictions found
1. models.yaml:305,335 audio paths guessed. 2. voicechat declared POST/wav but is WebSocket /v1/realtime duplex (R3). 3. flux media_type png but live bytes JPEG -> sniff. 4. asynchronous:false wrong for 202-capable endpoints -> make it auto/detected. 5. HealthCheck GET /v1/models only fits integrate host. 6. Registry coverage gaps (transfer2.5, magpie-multi, ASR). 7. All limits (1440x1440, 1024x1024, rpm 60/30, durations) are guesses. 8. documented != enabled per key.

## 3. Must-live-probe list (16 probes)
flux.1-dev (512x512 steps4 seed1 "a red square"), schnell, klein-4b (+1x1 b64 edit image), flux-3, sd3m (aspect 16:9), sdxl, trellis (prompt<=77 chars, glb), cosmos3-nano, SVD (1024x576 png b64, num_frames 14, fps 6, motion_bucket_id 127), magpie-zeroshot (find route via integrate /v1/models first), voicechat (WS /v1/realtime session.update), magpie-multi NVCF fn, integrate /v1/asr (2s 16k wav + model=parakeet-ctc-0_6b-asr; try TDT for word ts), /v1/audio/transcriptions existence, GET integrate /v1/models (entitlement master list), NVCF poll schema. Record per probe: status, envelope keys, field names, x-ratelimit-*/Retry-After, latency, price, verdict -> set verification/account_status/health in registry.

## 4. cmd/verify-endpoints design
Flags: --config, --models filter, --key-env, --mode auth|schema|full, --dry-run, --concurrency 4, --timeout 30s, --poll-timeout 900s, --cost-threshold $0.50, --max-bytes, --update-config, --report docs/research/endpoint-probe-results.md, --region, --verbose. models.yaml gains per-model `probe:` section (mode, sample_prompt, params, sample_image_b64, sample_audio_b64, expect{status,envelope}, cost_estimate_usd, timeout). Exit codes 0 ok / 1 denied / 2 auth / 3 usage / 4 cost / 5 partial. --update-config writes verification/health/limits/media_type fixes + new entries from /v1/models.

## 5. Health checks
No reliable GET model card on ai.api host -> liveness = authenticated minimal POST (or OPTIONS to distinguish 401/403/404); integrate GET /v1/models = free key-validity check. Cadence: on first use + background 5min; 10s liveness timeout. Breaker wiring via internal/circuit/breaker.go: >=3 consecutive retryable failures -> open 60s; 4xx set account_status not breaker; 10 consecutive -> is_healthy:false. Persist to model_registry PG table (models.yaml = boot seed, DB = runtime truth). Columns listed.

## 6. NVCF async consolidated
202 + NVCF-REQID -> provider_job_id -> poll GET api.nvcf.nvidia.com/v2/nvcf/pexec/status/{id} every 5s (backoff 2s cap 30s jitter) within 900s; 202=running, 200=done (URL or inline [UNVERIFIED]), >=400=error; cancel local-only [UNVERIFIED delete]; result expiry [UNVERIFIED] -> download immediately, 404 -> resubmit same idempotency key; sync-vs-async purely response-driven; 202 without reqid = hard error; download URL results WITHOUT Bearer (leak).

## 7. Probing edge cases
401 abort exit 2; 403 denied (no breaker, no retry); 404 route wrong vs not-enabled (disambiguate via /v1/models); 400/422 capture detail whitelist; 429 Retry-After+x-ratelimit record; 5xx retryable; timeouts separate class; malformed key preflight; region 404; beta 403; envelope variants image/artifacts/data + data: prefix strip; sniff media type; >4MiB never over MCP; scrub nvapi from error bodies; moderation 4xx -> content_policy_violation non-retryable; empty audio RMS QC; trellis 77-char cap; big GLB streaming.

## 8. Open questions
zeroshot exact route; /v1/audio/transcriptions on integrate; 403 vs 404 per host; ratelimit header names + price source; klein edit fields + multi-ref cap; trellis image field/GLB size/cancel/poll schema; NVCF expiry/cancel/webhooks; sync vs 202 guarantee per endpoint; function-id stability; licensing (trial eval-only, FLUX dev non-commercial, Canary CC-BY-NC, voice-clone consent, SVD checkpoint); self-host NIM fallback; music/SFX provider + loudness target.
