# R1 — NVIDIA Hosted Image & 3D Generation APIs (Phase 1 research)

Agent: R1 · Date: 2026-11-02 · Status: complete
Sources: repo files (file:line), docs/AGENT-JOURNAL.md §0-3, docs/source-spec.md, Sourcegraph public-code probes. Unprobed facts tagged [UNVERIFIED].

## 1. Endpoint registry

Two NVIDIA hosts, same `nvapi-` key:
- `https://integrate.api.nvidia.com/v1` — OpenAI-compatible chat/embeddings only, not for genai.
- `https://ai.api.nvidia.com` — NIM/genai routes `/v1/genai/<org>/<model>` (matches models.yaml + config.go:95).

| Model | Route | Confidence |
|---|---|---|
| flux.1-dev | POST /v1/genai/black-forest-labs/flux.1-dev | HIGH (live-probed 2026-10-21 via models.dev) |
| flux.1-schnell | POST /v1/genai/black-forest-labs/flux.1-schnell | HIGH |
| flux.2-klein-4b | POST /v1/genai/black-forest-labs/flux.2-klein-4b | HIGH (unit test asserts URL) |
| flux-3-image-klein | POST /v1/genai/black-forest-labs/flux-3-image-klein | MEDIUM [UNVERIFIED live] |
| sd-3-medium | POST /v1/genai/stabilityai/stable-diffusion-3-medium | HIGH (live 200 seen in public logs) |
| sdxl | POST /v1/genai/stabilityai/stable-diffusion-xl | MEDIUM, slug [UNVERIFIED] |
| trellis | POST /v1/genai/microsoft/trellis | HIGH (opentryon default infer URL; docs.api.nvidia.com/nim/reference/microsoft-trellis-infer) |

All POST + JSON + Bearer. Documentation != account enablement (spec §1); all models.yaml entries stay `verification: pending`.

## 2. Auth
`Authorization: Bearer <nvapi-...>`; key from build.nvidia.com (formerly ngc.nvidia.com); one key covers both hosts. Never log it.

## 3. Request schemas
- FLUX.1 dev/schnell: `prompt, steps, cfg_scale, seed`; no temperature; height/width whitelisted (live 422 on bad height); response bytes were JPEG despite png labeling -> sniff magic bytes (models.yaml media_type wrong for flux).
- SD3M: observed `prompt, negative_prompt, cfg_scale, aspect_ratio ("16:9"), seed, steps`. SDXL assumed same [UNVERIFIED].
- Klein 4B/flux-3: `width, height, cfg_scale, steps, aspect_ratio, seed`; edit image field name [UNVERIFIED]; multi-ref cap [UNVERIFIED].
- TRELLIS: `output_format: glb|stl, samples, seed, no_texture, ss/slat cfg+steps`, plus `prompt` (cap ~77 chars) OR `image` (b64/data-URL; wire field name [UNVERIFIED]). Output GLB (model/gltf-binary, matches models.yaml) or STL.
- Async: POST may return 202 + `NVCF-REQID` header; poll `GET https://api.nvcf.nvidia.com/v2/nvcf/pexec/status/{req_id}` (202=running, 200=done, >=400=error); defaults: 5s interval, 900s deadline. Header name confirmed in NVIDIA/nvcf repo. Applies to any genai endpoint returning 202.

## 4. Response schemas
Image endpoints may return ANY of: `{"image": b64}`, `{"artifacts":[{"base64"|...}]}`, `{"data":[{"b64_json"}]}` or `{"data":[{"url"}]}` — adapter must accept all. TRELLIS: `artifacts[0].base64|content` fallback `data.base64|data.model`; strip `data:...;base64,` prefix. Errors: FastAPI `{"detail":...}` and/or `{"error"}`/`{"title"}`. Codes: 200 inline, 202 async, 400/422 validation, 401, 403/404 not-enabled [UNVERIFIED split], 429, 5xx. `x-ratelimit-*` headers exist [UNVERIFIED names]; honor Retry-After.

## 5. Limits
models.yaml values (1440x1440 flux / 1024x1024 SD, rpm 60/30) are our guesses [UNVERIFIED]; provider enforces height whitelist (422). Free tier exists (models.dev price=0 for flux.1 dev/schnell) [UNVERIFIED quota shape]. TRELLIS GLB can be tens of MB [UNVERIFIED].

## 6. Licensing
FLUX.1-dev upstream non-commercial — hosted commercial rights [UNVERIFIED], keep commercial_use:false. schnell Apache-2.0. SD3 Stability community license; SDXL base RAIL++-M. TRELLIS MIT. NVIDIA NIM ToS: trial = evaluation, not automatically commercial (spec §10). C2PA in some outputs [UNVERIFIED].

## 7. Go adapter design
- Per-model typed BodyBuilder dispatch replacing generic buildRequestBody (adapter.go:216). Klein edit: download asset refs via storage, b64 into image field(s).
- normalizeImageResponse tries all four envelopes; b64 -> decode -> storage.UploadAsset -> AssetRef + presigned URL; url -> stream-download WITHOUT Bearer header (credential leak risk) into storage with size cap (Output.MaxFileSizeMB).
- MCP boundary: never return b64 over MCP (SDK DefaultMaxRequestBodyBytes 4MiB).
- 202 -> store NVCF-REQID as provider job id, poll api.nvcf.nvidia.com every 5s within job deadline (default 3600s).
- Retry: transport/429/5xx with backoff + Retry-After; 4xx non-retryable (incl. moderation). Wire unused maxRetries field. Circuit breaker per model (repo has internal/circuit/breaker.go), count only retryable failures.

## 8. Defects in omega/internal/providers/nvidia/adapter.go
- :148,178,198 guessed /v1/jobs/* routes don't exist; use NVCF polling.
- :82 HealthCheck GET /v1/models may not exist on ai.api host; use per-model probe.
- :216-230 generic body wrong shape for every model; assets array wrong for edits.
- :232-239 NVIDIAResponse matches no real envelope -> AssetRef always empty.
- :100-145 no 202 handling, no retry, no status classification, no breaker, no ratelimit capture.
- :197-214 GetResult no size cap; error body detail discarded.
- models.yaml flux media_type png but live bytes JPEG -> sniff.
- Journal §1 defect 1 (omega/omega imports, .close() typo) does NOT reproduce in current file — re-verify with go build ./...
- cmd/media-mcp/main.go:79-88 http branch falls back to StdioTransport.

## 9. Edge cases
b64 > 4MiB MCP cap (persist+ref instead); seed=0 semantics [UNVERIFIED] (treat as random, store explicit seeds per shot for continuity); aspect strings validated; 422 height whitelist; multi-ref edit cap; big GLB streaming; 202 async must not block worker 900s (persist + requeue); 403/404 -> account_status=denied, surface in list_models; CDN URL expiry -> re-request; moderation 4xx -> content_policy_violation, never retry; data-URI prefix strip; TRELLIS empty prompt/no image -> client 400; prompt >77 chars.

## 10. Open questions for Phase 2
Exact envelope per image model; response_format support; allowed w/h/aspect sets; free-tier headers/quotas/pricing for Klein; flux-3 + sdxl slug existence; Klein edit field names; TRELLIS image wire field, GLB sizes, cancel route, poll schema; /v1/models existence on ai.api host; NIM ToS commercial grant + C2PA; 403 vs 404 semantics; moderation error body.
