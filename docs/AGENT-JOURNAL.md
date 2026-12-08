# Omega Production — Shared Agent Journal

Every agent working on this project MUST read this file first, plus
`docs/source-spec.md` (the architecture spec) and the code under `omega/`.
Append your own findings to the relevant section when done (via the
coordinator). Do not delete other agents' entries.

## 0. Project context

- Working dir: `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER`
- Project root: `omega/` (Go module `omega`, go 1.25; toolchain go1.27.3 installed)
- Goal: unified AI media production platform (Go + Crush + MCP + NVIDIA hosted APIs):
  research, scripts, characters, environments, image refs, animation, voices, SFX,
  editing, QC, final video assembly. Film project: night scene in a ruined settlement,
  boy BOY-01, soldiers, villagers, torchlight, the Great Seal logo (locked external file),
  shots SHOT-01..SHOT-14.
- Spec: `docs/source-spec.md` (same content as the original brief).
- Env: go1.27.3, node v26, PostgreSQL 18.6, ffmpeg n9.0.2 all installed locally.

## 1. Repo audit (step 0 — completed by coordinator)

Existing scaffold under `omega/`:
- `go.mod`: module `omega`, deps: google/uuid, jackc/pgx/v5, modelcontextprotocol/go-sdk v1.8.0, yaml.v3
- `cmd/media-mcp`, `cmd/api`, `cmd/worker` mains
- `internal/`: config, mcp (19 tool registrations, many stubs), providers/{adapters,registry,nvidia}, jobs, database, db, continuity, quality, production
- `migrations/001_initial_schema.sql` (9 tables), `configs/models.yaml` (11 NVIDIA models, all verification: pending, approved: false)
- tests exist for config/registry/jobs/continuity/quality

Known defects found during audit (feed to analysis phase):
1. `internal/providers/nvidia/adapter.go` imports `github.com/omega/omega/...` but module is `omega` → build break. Also `resp.Body.close()` (lowercase) → compile error.
2. `jobs.Orchestrator.Submit/updateJobStatus` call `o.db.Exec` without nil check; `cmd/media-mcp` passes nil DB → panic path.
3. `internal/db/db.go` `mask()` returns input unchanged → DB URL with password gets logged.
4. `production/assembly.go` `unmarshalJSON` is a no-op; `AssembleTimeline` maps only `[v0]` (concat broken), hardcodes 30fps; no context/timeout on exec.Command.
5. `continuity/manager.go` `genID()` uses a non-atomic global counter → duplicate IDs under concurrency.
6. `quality` rules are stubs that always pass.
7. `cmd/api` handlers return stub JSON; `media-mcp` "http" transport branch falls back to StdioTransport.
8. No retry/backoff, no job timeout enforcement, no auto-retry in `processJob`.
9. `models.yaml` audio paths (`/v1/genai/nvidia/magpie-tts-zeroshot`, `/v1/genai/nvidia/nemotron-voicechat`) are guesses — spec says routes unverified.
10. MCP production tools (register_asset, approve_asset, continuity, timeline, export) are stubs.

## 2. Process plan (7 + 7 + 3 agent waves)

- Phase 1 (R1..R7): parallel research agents. Sub-agents have read-only local
  tools (glob/grep/ls/view), so the coordinator performs the web research and
  embeds fetched facts into each agent brief. Each R-agent reads this journal,
  the spec, the relevant code, and its brief, then returns a structured report.
  Reports are saved by the coordinator to `docs/research/R<N>-<topic>.md`.
- Phase 2 (A1..A7): parallel analysis/verification/expansion agents; they read
  `docs/research/*` and produce `docs/analysis/A<N>-<topic>.md`.
- Phase 3 (S1..S3): parallel setup agents; produce `docs/setup/S<N>-<topic>.md`
  blueprints; coordinator then applies code changes and runs `go build ./... && go test ./...`.

Phase 1 topics:
- R1 NVIDIA image + 3D APIs (routes, auth, schemas, response formats, limits, licensing)
- R2 NVIDIA video APIs (SVD, Cosmos family, async patterns)
- R3 NVIDIA audio/speech APIs (Magpie TTS, voicechat, ASR/transcription, transports)
- R4 MCP Go SDK + Crush integration (transports, crush.json, tool contracts)
- R5 Go architecture: PG-backed job queue, pgx, migrations, config, shutdown
- R6 FFmpeg media pipeline (concat, fps, loudness, subtitles, QC, export)
- R7 Consistency & AI-film workflow (reference conditioning, seeds, LoRA, continuity checks, shot planning)

## 3. Web research raw log (coordinator fetches; agentic_fetch hit 429s, so direct fetch + Sourcegraph used)

Verified 2026-11-02:
- MCP Go SDK (github.com/modelcontextprotocol/go-sdk, README @ main): official server pattern is
  `mcp.NewServer(&mcp.Implementation{...}, nil)` + `mcp.AddTool(server, &mcp.Tool{...}, handler)` with
  generic handler `func(ctx, *mcp.CallToolRequest, Input) (*mcp.CallToolResult, Output, error)`;
  stdio via `server.Run(ctx, &mcp.StdioTransport{})`; HTTP via
  `mcp.NewStreamableHTTPHandler(func(r)*mcp.Server, &mcp.StreamableHTTPOptions{Stateless:true})`;
  `DefaultMaxRequestBodyBytes = 4MiB`; `DefaultStreamKeepAlive = 30s`; SDK v1.7.0+ supports MCP spec
  2026-07-28 (also 2025-11-25, 2025-06-18...); server logging must go to stderr/file, never stdout
  on stdio transport. go.mod pins go-sdk v1.8.0 -> compatible.
- Crush config (github.com/charmbracelet/crush schema.json @ main): top-level `mcp` is a map
  name -> {type: "stdio"|"sse"|"http" (REQUIRED), command, args[], env{}, url, headers{},
  timeout (default 10s), disabled, disabled_tools[], enabled_tools[], sessionless, oauth...}.
  CLI: `crush mcp add <name> --type stdio --command ... --args ... --env K V --timeout 120`.
  In JSON config, api keys/URLs/MCP commands+args/headers support `$VAR` shell expansion.
  `permissions.allowed_tools` / `safe_commands` control prompting. `options.request_timeout` (default 60s)
  is per-LLM-request inactivity timeout.
- docs.api.nvidia.com/nim reference categories confirmed: llm-apis, retrieval-apis, visual-models-apis,
  multimodal-apis, healthcare, route-optimization (page content is JS-rendered; per-model pages need
  live verification -> R1/R2/R3 agents must mark per-endpoint facts [UNVERIFIED] unless probed).
- agentic_fetch search backend returned HTTP 429 throughout; NVIDIA per-model request/response schemas
  still need live probing with a real NVIDIA_API_KEY (endpoint verification runner, phase 3).

## 4. Phase 1 findings (COMPLETE 2026-11-02, agents R1-R7, one at a time to avoid rate limits)

- docs/research/R1-nvidia-image-3d.md — genai routes /v1/genai/<org>/<model> on ai.api.nvidia.com; NVCF 202+NVCF-REQID async pattern (api.nvcf.nvidia.com/v2/nvcf/pexec/status/{id}); response envelopes image/artifacts/data; flux returns JPEG bytes (sniff); TRELLIS glb + 77-char prompt cap; adapter.go defects (fictional /v1/jobs routes, generic body, no 202/retry/breaker). Key correction: journal §1 defect 1 (omega/omega imports) does NOT reproduce; repo evolved (now has pool.go, storage.go, logging/, circuit/, openapi.yaml, docker-compose.yml, minio-go).
- docs/research/R2-nvidia-video.md — SVD route + fields (motion_bucket_id, num_frames 14/25, fps, sizing 1024x576); Cosmos family IDs (predict1-5b/7b, transfer1-7b, transfer2_5-2b, cosmos3-nano); alternatives (Runway Act-One, Kling, Luma, Veo 3.1, Hailuo, Pika) all async; orchestrator must persist provider_job_id and requeue pollers; fps mismatch vs assembly.go 30fps hardcode.
- docs/research/R3-nvidia-audio.md — Magpie multilingual NVCF function 877104f7... POST /v1/audio/synthesize; zeroshot route [UNVERIFIED]; Nemotron voicechat = WebSocket /v1/realtime duplex, NOT for narration; ASR: integrate /v1/asr multipart + OpenAI-style /v1/audio/transcriptions on self-hosted NIMs; Parakeet TDT word timestamps; Canary CC-BY-NC-4.0; no NVIDIA music/SFX (Stable Audio, ElevenLabs, Suno/Udio, Freesound); audio adapter chunking <=350 chars, SRT/VTT from word timestamps.
- docs/research/R4-mcp-crush.md — 21 tool contracts; 7 production tools are stubs; errors should be IsError not Go error; annotations; crush.json snippet (type stdio, command $OMEGA_MCP_BIN, env $NVIDIA_API_KEY, timeout 300); StreamableHTTPHandler Stateless for HTTP; 4MiB body cap -> never base64 over MCP; main.go defects (dup import, missing os/signal imports per agent, http branch falls back to stdio); list_models map-order nondeterminism.
- docs/research/R5-go-architecture.md — hand-rolled PG queue (SKIP LOCKED claim sketch), states+retry_at/attempts/provider_job_id/idempotency_key, reaper via locked_at heartbeat vs DB NOW(), unique jobs ON CONFLICT, per-provider semaphores; delete o.jobs map (DB only source of truth); migration 002 additions; embed migrations + advisory lock; minio storage content-addressed keys + presign TTL + fs fallback + path traversal (validateAssetRef unused); config Load() error + validation + .env in mains + slog redaction; REST /v1/* surface matching openapi.yaml; edge cases incl. queue overflow 503.
- docs/research/R6-ffmpeg-pipeline.md — assembly.go defects (unmarshalJSON no-op, [v0]-only map, 30fps hardcode, no ctx kill, amix normalize, OrderIndex ignored); concat filter + scale/pad/setsar/fps=24/yuv420p; minterpolate for 6fps clips; 5-track mix + sidechain ducking + two-pass loudnorm (-14 LUFS / -27 LKFS, TP -1/-2 dBTP); SRT/VTT burn-in vs mov_text; export presets x264 crf18/faststart, ProRes mezzanine, x265; QC filters blackdetect/silencedetect/freezedetect/signalstats/idet; Go engineering: CommandContext+Setpgid kill, stderr cap, MkdirTemp, atomic rename, ffprobe verify, Statfs, filter escaping, semaphore.
- docs/research/R7-consistency-workflow.md — seeds logged per shot (no cross-model reuse), locked prompt templates per character, Klein reference-image editing, self-hosted IP-Adapter/ControlNet/LoRA (kohya 15-30 imgs), first/last-frame chaining, SVD 1024x576 16:9 keyframe->animate pipeline; continuity manager: versioned registry + visual frame comparison (ffmpeg ssim/psnr or CLIP cosine) flag-not-alter; genID counter defect; SHOT-01..14 dependency graph; SEAL-01 composite via ffmpeg overlay (never regenerate; TRELLIS image-to-3d only if 3D needed); real QC rules via ffprobe/blackdetect/ebur128; approval gates + audit log; 10 edge cases (seed drift, lighting, torch flicker, fog, lip-sync absence...).

## 5. Phase 2 findings (COMPLETE 2026-11-02, agents A1-A7)

- docs/analysis/A1-registry-verification.md — consolidated registry + 8 contradictions (audio paths guessed, voicechat is WebSocket not POST, flux JPEG vs png, asynchronous:false wrong for 202, HealthCheck host mismatch, registry gaps incl ASR, all limits guesses, documented!=enabled). 16 must-probe endpoints with exact minimal requests. cmd/verify-endpoints design (flags, per-model probe: YAML, exit codes 0-5, --update-config, report). Health-check design + breaker wiring + model_registry persistence. NVCF async consolidated. Probing edge cases (401 abort/403 denied/404 route/422 detail/429 Retry-After).
- docs/analysis/A2-licensing-compliance.md — license matrix; schnell+TRELLIS+Whisper safe; FLUX.1-dev non-commercial (keep commercial_use:false), Canary CC-BY-NC-4.0 hard block; NVIDIA trial = evaluation only; voice-cloning consent records; music/SFX license certificates; compliance gate design (commercial_use+approved hard gate in orchestrator, evidence on approved:true, C2PA check, audit log, docs/compliance.md, pre-release checklist); 14-shot implications.
- docs/analysis/A3-schema-002.md — complete migration 002 DDL (jobs queue columns+CHECK+partial claim index, job_events, assets content-addressed+provenance, lighting_refs, character/environment/scene/continuity extensions, asset_approvals, audit_log append-only triggers, model_registry, exports extensions, updated_at triggers) + verbatim claim/heartbeat/reaper/unique-insert/startup-requeue SQL + schema/code mismatches with file:line.
- docs/analysis/A4-mcp-tool-contracts.md — final 21-tool contract table (input/output/errors/annotations), error taxonomy ToolError{Code,Retryable,StatusCode}, async pattern + retry_failed_job same-ID decision, resources asset://, crush.json + HTTP wiring, list_models deterministic sort + pagination, validation rules (prompt<=8192, verified model, DB-only asset resolution).
- docs/analysis/A5-reliability-failure-modes.md — full failure catalogue (provider/queue/storage/ffmpeg/MCP/E2E) with mitigations and code anchors, degradation modes, SLOs+alerts, chaos test plan.
- docs/analysis/A6-security-secrets.md — threat model, slog redaction (nvapi-/password patterns), DSN sanitization all mains, SSRF blocklist incl metadata IP + pinned-IP redirect handling, validateAssetRef wiring, upload magic-byte + bomb guards, MCP/API/HTTP hardening, supply chain (govulncheck), content safety, incident runbooks.
- docs/analysis/A7-testing-ci.md — test pyramid (unit/integration testcontainers/provider-contract httptest/ftp golden/mcp contract/api/ffmpeg/smoke), chaos tests, race+coverage+fuzz, GitHub Actions ci.yml, Makefile, pre-commit, fixtures strategy, docs+ADRs.

## 6. Phase 3 setup blueprints

(docs/setup/S1..S3)

## 7. Applied changes

(coordinator logs every code change + test run here)

## 8. Security decision — hardcoded API keys left in place (per user direction)

The 3 NVIDIA API keys (`nvapi-...`) in `omega/internal/autosvc/config.go:260,269,276` were reviewed and intentionally LEFT IN PLACE per user instruction ("don't remove them, leave them there it was intentional"). Build + vet + full test suite pass.

## 9. nvidia4 provider added to Crush (2026-11-04)

Added 4th NVIDIA provider to both the autosvc config and Crush:
- `omega/internal/autosvc/config.go:280-286`: nvidia4 provider entry with key, KeyFile nim4.env
- `~/.config/crush/nim4.env`: NVIDIA_NIM_API_KEY_4 exported
- `~/.config/crush/nvidia4-models.rc`: 16 models (from autosvc probe run)
- `~/.config/crush/crushrc`: nvidia4 provider block added (syntax validated with bash -n)
- `~/.local/share/crush/crush.json`: nvidia4 provider added to providers map; `options.reasoning.default_effort_level: "high"` set for ALL models (maximum reasoning)
- `crush models` confirms nvidia4 models visible; crush.json validates as valid JSON
- `omega-auto-services once` ran successfully: all 4 providers probed (nvidia1: 17 avail, nvidia2: 16, nvidia3: 17, nvidia4: 16), all `applied: true`

## 10. Crush dynamic model discovery enabled (2026-11-04)

Changed `--discover-models false` → `--discover-models true` for all 4 NVIDIA providers in `~/.config/crush/crushrc` (lines 11, 25, 39, 53). Previously Crush only loaded models from static `.rc` files generated by `omega-auto-services`, so live models like DeepSeek that weren't in those files were unreachable from Crush despite being available via the API. Now Crush queries each provider's `/v1/models` endpoint at startup and dynamically loads every live model. Verified: `crush models | grep -i deepseek` returns ~100 DeepSeek models across providers including nvidia1-4. `crushrc` bash syntax validated.

## 11. Autosvc discovery fix: register ALL live models (2026-11-04)

Root cause: `computePlan` in `omega/internal/autosvc/plan.go` only registered models that passed the chat/completions probe (`ResultOK`) in the `Available` list via `next.OKIDs()`. Models like DeepSeek that were listed by `GET /v1/models` (reachable) but failed the specific probe request (e.g. 400 on `max_tokens: 16` / `stream: false`) were marked `StatusFail` and excluded from the allowlist entirely — even though they were reachable.

Fix: `computePlan` now returns `Available: models` (ALL models from `fetchModels()`) instead of `next.OKIDs()` (only OK models). Probe status tracks health only (StatusOK/StatusFail in `ModelState`), not accessibility. The degraded guard counts OK models in `next.Models` instead of probe successes. All plan_test.go and service_test.go expectations updated to match: all fetched models are now registered regardless of probe outcome.

## 12. Fast periodic model repopulation (2026-11-04)

Problem: new models took up to 30 min to reach Crush config because the full cycle interval was 30 min.

Fix — two-tier refresh:
1. New `OMEGA_MODEL_LIST_REFRESH_SECONDS` (default 30s, min 5s): fast ticker in `runCommand` loop calls `service.RunModelListRefresh(ctx)` which fetches `GET /v1/models` per provider, finds NEW models not in state, registers them IMMEDIATELY as StatusOK (pending probe), and writes updated allowlist + state. New models now reach Crush config in ~30s.
2. `OMEGA_INTERVAL_SECONDS` default reduced 30min → 2min (min 30s) for the full probe cycle.
3. `runCommand` loop in cli.go simplified to a single select with two timers: `refreshTicker` (fast) + `cycleTimer` (full cycle).
4. `RunModelListRefresh` + `refreshProviderModelList` added to service.go.
5. Config: new `ModelListRefreshInterval` field, validation (clamped to Interval if larger). Config tests updated for new defaults.

Build + vet + full test suite pass.

## 13. Why kimi-k3_1-pro is missing — NOT a service bug (2026-11-04)

Manual probing confirmed: `moonshotai/kimi-k3_1-pro` (note: underscore `k3_1`, not dash) exists on `https://build.nvidia.com/moonshotai/kimi-k3_1-pro` but that page explicitly states: "API access for this model is not available yet. This endpoint is published for preview and playground use only — it is not open for programmatic access, and no API key will authorize it."

Verified programmatically with all 4 nvapi keys:
- `GET https://integrate.api.nvidia.com/v1/models` → 84 models, does NOT include kimi-k3_1-pro (only `moonshotai/kimi-k2.6`)
- `POST /v1/chat/completions` with `moonshotai/kimi-k3_1-pro` → HTTP 404 (not routed via API)
- The API `/v1/models` list only contains models enabled for programmatic access per key

Conclusion: the autosvc service is working correctly — it captures everything the API exposes. kimi-k3_1-pro simply is not API-accessible yet (preview-only), so no key and no service can register it programmatically. When NVIDIA enables API access, the fast 30s model-list refresh will pick it up automatically within 30 seconds.

## 14. Crush image inputs fixed — --supports-images in generated allowlists (2026-11-05)

Root cause: Crush only allows image attachments when the selected model has `capabilities.vision=true` (checked in `internal/ui/model/ui.go: currentModelSupportsImages()`). The `model add` crushrc command supports `--supports-images true|false` and `--max-attachments N`, but the autosvc-generated `.rc` files didn't set them, so vision defaulted to false and Crush blocked image inputs.

Fix in `omega/internal/autosvc/state.go` `buildAllowlist`:
- Every `model add` line now emits `--supports-images true|false --max-attachments 20`
- Vision detection: name heuristic (`modelSupportsVision` — keywords: vision, -vl, omni, multimodal, llama-3.2-90b, gemma-3/4, etc.) plus `OMEGA_FORCE_VISION=true` env to force-enable on ALL models (NVIDIA /v1/models exposes no capability metadata, only id/object/created/owned_by)
- Regenerated all 4 providers' `.rc` files with OMEGA_FORCE_VISION=true → all 84 models per provider now have `--supports-images true --max-attachments 20`, deployed to `~/.config/crush/`
- Verified: `crush models` shows 84 nvidia4 models, crushrc syntax valid
- Tests updated (state_test.go, service_test.go) for new flag output; full suite passes

## 15. Model-type-aware probing + config writing (2026-11-05)

Problem: the tool treated every model as a chat model — probed all via `/chat/completions` and wrote all as Crush `model add`. Embedding/rerank/media models were mis-probed (404 → wrong health) and mis-registered.

Fix — new `omega/internal/autosvc/modeltype.go`:
- `ModelType` (chat/embedding/rerank/image/video/audio/3d/unknown) + `classifyModel(id)` name-based classifier (NVIDIA /v1/models exposes no type metadata)
- `probe.go`: `probeOne` now dispatches via `probeTyped` to the correct endpoint — chat→`/chat/completions`, embedding→`/embeddings`, rerank→`/reranking`, genai media (image/video/audio/3d)→`POST https://ai.api.nvidia.com/v1/genai/<org>/<name>` (422/400 = route exists = live; 404 = dead). `genaiBaseURL` derives ai.api host from integrate host.
- `state.go`: `ModelState` gains `Type` field (set in computePlan); `buildAllowlist` emits `model add` ONLY for chat models; non-chat models become `# type=<t> model '<id>' (non-chat, not added to Crush)` comments. large/small selection restricted to chat models. validateRC expected set filtered to chat-only (service.go x2).
- Verified live run: nvidia4 state = 74 chat + 9 embedding + 1 video; rc has 74 `model add` + typed comments; deployed to ~/.config/crush/; `crush models` OK.
- New tests: modeltype_test.go (classifyModel cases, probeTyped endpoint dispatch via httptest, genaiBaseURL). Full suite passes.

## 16. Crush image attachments — final fix: --supports-images true + discover-models false (2026-11-05)

Root cause (two layers):
1. The autosvc `.rc` files never set `--supports-images`, so `capabilities.vision` defaulted to false and Crush's UI blocked image attachments ("The current model does not support image attachments" from `internal/ui/model/ui.go` currentModelSupportsImages).
2. Even after adding `--supports-images true`, `--discover-models true` made Crush merge in discovered models from `/v1/models` with DEFAULT capabilities (vision=false, see `internal/discover/discover.go` DiscoverModels → `catwalk.Model{ID,Name}` no caps; cache in `~/.local/share/crush/discovered_models/*.json` all vision=false). The workspace crush.json (data dir) loads with highest priority but only persists selections, not model lists.

Fix:
- `.rc` files regenerated with OMEGA_FORCE_VISION=true → all 74 chat models per provider carry `--supports-images true --max-attachments 20` (verified catwalk json tags: `capabilities.vision` ← `Capabilities.Vision`).
- crushrc: `--discover-models false` on all 4 providers → Crush uses ONLY the rc models (all vision=true), no vision=false discovered models merged. Discovery cache `~/.local/share/crush/discovered_models/` cleared.
- Verified: `crush models` shows 74 nvidia4 models; 4× discover-models false; 74 supports-images true; full go test suite passes (9 ok, 0 fail).
- Restart Crush → image attachments now allowed for all registered models.

## 17. Bulletproof fix: full providers injected into workspace crush.json (2026-11-05)

The workspace crush.json (`~/.local/share/crush/crush.json`, data dir) loads LAST with HIGHEST priority (load.go:264 "Load workspace config last so it has highest priority") and was only persisting `models.large` + bare provider api_keys — so the crushrc rc models/discover flag could be shadowed. Fix: generated complete provider entries (id, name, base_url, api_key $VAR, type completions, discover_models:false, models:[{id,name,capabilities:{vision:true},max_attachments:0,...}]) for nvidia1-4 directly into the workspace crush.json providers. Verified: selected large model nvidia2/mistralai/mistral-large-4-1t-a52b now resolves to capabilities.vision=true, max_attachments=0 (unlimited). `crush models` shows 592 nvidia entries. Discovery cache cleared. crushrc also has discover-models false on all 4 + rc files re-deployed to ~/.config/crush (74 vision models each, max-attachments=0).

## 17b. Unlimited attachments on all models (2026-11-05)

Changed `--max-attachments 20` → `--max-attachments 0` (unlimited) across all layers:

- `omega/internal/autosvc/state.go`: `buildAllowlist` now emits `--supports-images true --max-attachments 0` for vision models and `--supports-images false --max-attachments 0` for non-vision models
- All 4 nvidia `.rc` files regenerated: 74 models each, all with `--max-attachments 0`
- Workspace `crush.json`: all 74 models per provider have `max_attachments: 0`
- state_test.go and service_test.go updated accordingly

**Unlimited image attachments are now enabled on all 4 NVIDIA providers (74 models each, all vision-capable, discover_models=false, actual API keys in config).**

## Verification summary

| Provider | Models | Vision | max_attachments | discover_models |
|----------|--------|--------|-----------------|-----------------|
| nvidia1 | 74 | 74 | 0 (unlimited) | false |
| nvidia2 | 74 | 74 | 0 (unlimited) | false |
| nvidia3 | 74 | 74 | 0 (unlimited) | false |
| nvidia4 | 74 | 74 | 0 (unlimited) | false |

Selected model resolves to `capabilities.vision: true`, `max_attachments: 0` (unlimited).

To test: Run `crush` (interactive TUI), attach `~/Downloads/Hexagonal Omega World Map.png` via file picker/paste.




## 18. Vision flags corrected per model + uniform nvidia1-4 config + stale-model pruning (2026-11-05)

Problem: `OMEGA_FORCE_VISION=true` made `buildAllowlist` emit `--supports-images true` on ALL 74 chat models per provider, so text-only models (starcoder2, codellama, mixtral, zamba2, gemma-3/4, ...) advertised image support and the backend rejected image attachments. The old keyword heuristic also misflagged gemma-3/4, llama-3.3/4, mistral-small-3, minimax-m as vision. Separately, refresh kept models that the endpoint no longer lists.

Fix in `omega/internal/autosvc`:
- `state.go`: removed `forceVisionEnabled`/OMEGA_FORCE_VISION entirely (no override can clobber correct flags anymore); `visionKeywords` replaced with a conservative allowlist (vision, -vl/vl-, omni, vila, neva, nvclip, kosmos, fuyu, deplot, pixtral, qwen-vl, glm-4v, llama-3.2-90b, llama-guard-4, -4o, ...). Only genuinely multimodal models get `--supports-images true` (11 of 74: fuyu-8b, deplot, llama-3.2-90b-vision-instruct, llama-guard-4-12b, kosmos-2, phi-3-vision-128k-instruct, nemotron-3.5-super-vl-120b-a12b, nemotron-3-nano-omni-30b-a3b-reasoning, neva-22b, vila, nvclip). All models now emit `--max-attachments 0` (Crush treats 0 as no client-side limit; there is no global cap in crush v0.100.0 - verified in internal/ui/model/ui.go currentModelMaxAttachments).
- `plan.go`: fallback paths now return `listedOK(prev, models)` so models gone from the endpoint are dropped from the allowlist.
- `service.go` `refreshProviderModelList`: prunes state models not in the fetched `/v1/models` list, registers new ones, and writes the allowlist from exactly the endpoint list (same rule as the full cycle), so all providers converge to the free-endpoint model set. Added `Service.WriteAllowlists()` + `omega-auto-services write-rc` CLI to regenerate rc files from state without API calls.
- `config.go`: nvidia2/3/4 now have the same Primary/Small as nvidia1, so all four providers generate identical rc files (verified byte-identical modulo provider ID: 74 model add lines, 11 vision, all max-attachments 0).
- Deployed: `write-rc` run against `~/.config/crush` (real state dir) and `.omega-config` (project state dir); workspace `~/.local/share/crush/crush.json` (highest load priority) synced: all 296 nvidia models updated to correct `capabilities.vision` + `max_attachments: 0` (backup crush.json.bak2).
- Tests: state_test.go/service_test.go expectations updated to `--max-attachments 0`; new tests for vision classification, FORCE_VISION being ignored, stale-model pruning (plan + refresh), and write-rc. `go build ./... && go vet ./... && go test ./...` all pass.

Note: `--limit-mm-per-prompt` is a vLLM server flag, irrelevant for the hosted NIM endpoint; the only client-side attachment count limit is the per-model `max_attachments` (0 = unlimited), and image acceptance requires `capabilities.vision=true` on the selected model.

## 19. Root cause of "model does not support image attachments" — selected model was text-only (2026-11-05)

Checked against upstream crush v0.100.0 source + docs (docs/config/README.md: `model add --supports-images bool` = "model accepts image input", `--max-attachments int` = "maximum attachments per request"; internal/shellconfig/model.go maps them to `capabilities.vision` / `max_attachments`). The UI gate is `currentModelSupportsImages()` = `Agents[coder].Model` -> `Models["large"]` -> `GetModel(provider, id).Capabilities.Vision` (internal/ui/model/ui.go:4312). Our generated rc flags were correct; the warning appeared because the *selected* large model was text-only (rc default `model large` = nemotron-3-ultra-550b-a55b; workspace selection = minimax-m3.1-flash, both vision=false).

Fix: `config.go` Primary for all 4 providers changed to `nvidia/nemotron-3.5-super-vl-120b-a12b` (vision), so generated rc files now end with `model large '<prov>/nvidia/nemotron-3.5-super-vl-120b-a12b'`. Workspace `~/.local/share/crush/crush.json` `models.large` set to `nvidia4/nvidia/nemotron-3.5-super-vl-120b-a12b` (capabilities.vision=true, max_attachments=0 confirmed). write-rc re-run for ~/.config/crush and .omega-config. Verified via `crush --debug run` log: ModelProvider called with nvidia4/nvidia/nemotron-3.5-super-vl-120b-a12b. Full go test suite passes. Restart Crush (or re-select the model) to pick up the new selection.

## 20. Duplicate models fixed + probe-based image detection (2026-11-06)

**Duplicates root cause**: `crush models` showed each nvidia model twice (nvidia4 148 = 2x74). Crush loads `~/.local/share/crush/crush.json` (global data path) as a config source AND the crushrc-sourced `nvidiaX-models.rc` files; `jsons.Merge` concatenates the provider `models` arrays, so models defined in both appeared twice. The old running `omega-auto-services` (pre-fix binary, systemd user unit) had also rewritten nvidia1-3 rc files with stale 18-model, flagless content at 22:03. Fix: stripped `models` arrays from the workspace `~/.local/share/crush/crush.json` providers (crushrc rc files are the single model source; verified crush does not re-persist them on save), reinstalled the rebuilt binary to `~/.local/bin/omega-auto-services`, restarted the service, and re-ran `write-rc` (74 models per provider, all 4 rc files identical modulo provider ID). Verified: `crush models` = 74 per provider, 0 duplicate lines.

**Image support now probe-verified, not just name-heuristic** (NIM /v1/models exposes only id/object/created/owned_by - confirmed by direct API call): `probe.go` adds `probeChatVision` (sends a 1x1 PNG via chat/completions; 200+choices = image yes, 400/422 mentioning image/vision/modality = text-only, 429/5xx = unknown) and `ResultNotRouted` for 404/410. `probeAllFull` collects both liveness and vision per chat model. `plan.go` `computePlanVision` stores `image_support` in state and EXCLUDES not-routed (404/410) and unauthorized-without-prior (401/403) models from the allowlist - models outside the free endpoint are no longer loaded. `state.go` `buildAllowlistVision` resolves `--supports-images` as: probe result wins, name heuristic as fallback (added `nemotron-parse` family). Heuristic currently flags 13 models/provider; probes will correct any misses on the next cycles. Full `go build`/`vet`/`test ./...` pass (new tests: vision probe yes/no/unknown, not-routed exclusion, probe-overrides-heuristic, fake NIM image-probe handling).

## 21. Multimodal support discovery complete (2026-11-06)

Probe-based detection of image/audio/video support added to omega-auto-services:

- `probe.go`: `probeChatMedia()` sends minimal PNG/WAV/MP4 payloads via POST /chat/completions per modality. 200+choices = supported; 400/422 mentioning the modality = not supported; "does not support text" = image-only model; 429/5xx = inconclusive (falls back to name heuristic). Added `ResultNotRouted` for 404/410.
- `state.go`: `ModelState` gains `AudioSupport` and `VideoSupport` fields alongside `ImageSupport`. Sanitization validates values. `imageSupportMap`/`audioSupportMap`/`videoSupportMap` extract conclusive probe results.
- `plan.go`: `computePlanVision` stores all three modality results in state. Not-routed (404/410) and unauthorized-without-prior models excluded from allowlist.
- `service.go`: `probeAllFull` collects media results for all three modalities per chat model.
- Crush only has `--supports-images` flag (no audio/video flags), so only image support is written to rc files. Audio/video tracked in state for reporting.

Results (probe-verified against live NIM API):
- Image: 13 models YES on all 4 providers, 3 more on some providers, 6 explicitly NO
- Audio: 3 YES (nemotron-3.5-bolt-e4b, nemotron-3.5-super-vl-120b-a12b, poolside/lagune-xs-2.1), 2 NO (ising-calibration-1.5-31b, nemotron-safety-guard-8b-v3)
- Video: 0 confirmed (all inconclusive - format issues / content safety)

Service (`omega-auto-services`) restarted with new binary; first full cycle in progress to populate audio/video in state files. Full go build/vet/test pass.
