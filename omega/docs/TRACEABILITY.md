# Traceability: every instruction → implementation → status

| # | Instruction | Implementation | Status / notes |
|---|---|---|---|
| 1 | Set up Token Harbor keys, free models only | Crush/pi/Zed writers + free-only catalog | Done; later generalized |
| 2 | Move everything into the Go project (no external runners) | `internal/autosvc` probes/writers; python runner removed | Done |
| 3 | Keys in `~/.zshrc` as `<FAMILY>_AGENT_<N>`, all platforms, edge cases | `env.go` discovery, shell-rc fallback, validation; aliases added | Done; all ten keys verified |
| 4 | Unique, correct provider env names | `validateProviderEnvNames`, `KeyVar` per account, aliases | Done (writer-time validation) |
| 5 | Cross-platform production build | build-tagged locks/replace, modernc sqlite, zed path, crossbuild, dist | Done (6 OS/arch, cross vet) |
| 6 | Admin install/execution | `installer` systemd/launchd/sc.exe plans, privilege checks, dry-run | Done |
| 7 | Auto-update from GitHub release manifest, no interruption | `updater` (manifest, sha256, replace, re-exec), release workflow, `update` CLI/daemon | Done; E2E verified |
| 8 | Runtime config system with defaults, regeneration, live reload | `internal/settings` + `config` CLI + watcher; all sections | Done |
| 9 | Context/thinking correctness | `--thinking always`, catalog context/reasoning, per-provider wire API | Done; provider-specific wire flags |
| 10 | Zed config fixed (nested `openai_compatible`) | Zed writer | Done |
| 11 | Add Codex CLI, Antigravity, Hermes + native providers | Research docs + writers; Antigravity via MCP/Gemini bridge | Codex/Hermes done; Antigravity App MCP-only (vendor limitation), CLI via bridge; Claude Code added in the continuation pass (bridge serves the Anthropic Messages API) |
| 12 | Production MCP bridge for tools without custom providers, toggleable | `internal/bridge`: OpenAI + Gemini + MCP, auth, rotation | Done; enabled/disabled by config |
| 13 | Know if a key is pro; mark free/pro; free keys register free only; configurable both | Tier probe, `providers.models`, `(Free)` labels, free-list gating | Done |
| 14 | Rotate keys per model until limits | Bridge eligibility + cooldowns + tier/limit state | Done; least_used default |
| 15 | Real-time limit detection, config update, keep monitoring | `limits` settings, probe 429/402/503, `RunLimitRecheck` ticker | Done |
| 16 | Context management: hidden PROGRESS.md, compaction after N requests, no loss, system prompt, in our MCP | `internal/memory`, seven MCP tools, settings, design doc | Done (server-side half; clients cannot be forced to rewrite their windows) |
| 17 | Document every step and instruction | `IMPLEMENTATION-LOG.md` (phases 1–12), design docs | Done; this user guide added |
| 18 | Provider-specific behaviour wherever possible | capability flags (`has_pricing`, `wire_api`, `tier_url`, `free_models_field`, `free_suffix`), models_enabled + free-list gating, auth-header isolation, media genai routing | Done for known providers; new families are declarative |

## Known limitations (honest list)

- Antigravity **App/IDE** cannot use custom endpoints at all; only MCP tools.
  The CLI works through the bridge's Gemini-compatible surface
  (`GOOGLE_GEMINI_BASE_URL`), which must be exported by the user (we write
  `customModelsConfig`, not process env).
- An MCP server cannot rewrite a client's conversation window. Compaction is
  agent-driven: the tools persist and verify, the client drops tokens.
- Codex `wire_api = "responses"` is the only value Codex 0.174 accepts; NVIDIA
  NIM does not implement `/v1/responses` (verified by probe: 404), so every
  managed provider table points at the local bridge, which translates and
  rotates accounts. The bridge auth token comes from
  `omega-auto-services token --bridge` (auth.command).
- Hermes provider entries use the modern `providers:` dict (config v12); older
  Hermes versions need `custom_providers:` which is not written.
- NVIDIA media models are probed on the genai host; the bridge only proxies chat
  completions.
- Per-account allowance exhaustion blocks that key's free models until reset;
  adding accounts is the only way to extend the free pool.

## Continuation pass (2026-12-08, session-reconstruction)

| # | Instruction / finding | Implementation | Status |
|---|---|---|---|
| 19 | Study the Crush session DB, continue from where the previous agent stopped | Session history reconstructed from `.crush/crush.db`; every prompt mapped to code; this pass | Done |
| 20 | Make the user's prompts the priority, check they were all carried out | 4 verification agents (early instructions, platform, bridge, deepai/docs) + 5 defect audits, all findings folded into the fix list | Done; findings fixed below |
| 21 | Remove the DeepAI **provider** (the deepai-code app setup stays valid) | DEEPINFRA family, keys and writer remnants removed; `clients.deepai_code` writer restored and re-wired (models.json `$VAR` refs, auth.json literals, merge/backup/idempotent, 0600) | Done; live config refreshed |
| 22 | Project-config capability: find agent folders, write a hidden protected config with backup + restore + manual generate | `internal/autosvc/projectconfig.go`: `.omega/project.json` (0700 dir, 0600 file), `.bak`, `project scan\|generate\|restore\|show`, daemon startup sync, `OMEGA_PROJECT_ROOTS` | Done; deployed on this machine |
| 23 | Codex `wire_api = "chat"` error | Bridge routing for every provider (NVIDIA has no `/v1/responses`), `args = ["token"]`, no `models` array (Codex ignores it) | Done; live end-to-end 200 |
| 24 | Codex 404 `…/v1/responses` | Same bridge fix + the Responses stream now emits the full event lifecycle and reports truncation as `incomplete` | Done |
| 25 | Crush 401 "Invalid JWT serialization: Missing dot delimiter(s)" | Root cause proven (NVIDIA parses any non-nvapi credential as a JWT); crushrc generator now parses rc files instead of `eval` and guards each provider by family key prefix | Done; live |
| 26 | Settings families inherited base URLs by **index** (one family's keys could be sent to another family's host) | `applyFamilyDefaults`/`restoreFamilyIdentity` resolve every family by its prefix | Done; regression test |
| 27 | Feed server could start unauthenticated; chat proxy built `/v1/v1/...`; upstream bodies reflected | Fail-closed `runFeed`, `joinUpstreamPath`, Retry-After honoured, client disconnects no longer bench a key, errors no longer echo upstream bodies | Done |
| 28 | `write-rc`/model-list refresh refused to write while any model was limited | Shared `allowlistExpectation` across all writers honouring `drop_limited_models` | Done; regression test |
| 29 | Probe schedule lost when the rc write failed; per-model backoff never escalated | `persistSchedule` on every apply-failure path; `nextRetryCount` escalates 5m→60m | Done |
| 30 | Per-model media probes had no deadline | `autoservices.media_probe_timeout` (default 5m) through settings, config, service and prober | Done |
| 31 | Media fixer rewrote rows with no verification and no guard against a live session | Compare-and-swap UPDATE + post-write blob count that fails the sweep loudly | Done; regression test |
| 32 | Gemini surface dropped tool calling and streamed usage | `functionDeclarations`↔`tools`, `functionCall`↔`tool_calls` (args unwrapped to objects), usage-only chunks now delivered | Done; regression tests |
| 33 | Feed auth token dropped on construction (auth disabled) | `NewModelFeedServer` stores the token; 401 without it | Done; regression test |
| 34 | Workers/core writers could panic or clobber foreign config | Zed null-map guards, Antigravity managed-flag check, goose ownership-scoped prune, atomic 0600 backups | Done; regression tests |
| 35 | Compose/Docker SSL mismatch; no sandboxing in generated units; no memory ceiling; updater download size unchecked | Compose opts out explicitly, systemd/installer units sandboxed, `OMEGA_MEMORY_LIMIT_MIB`, size verified against the manifest | Done |
| 36 | Claude Code support (asked repeatedly) | Bridge serves `/v1/messages` (streaming + tools); `write-claude` writes the settings.json env block + MCP | Done; regression tests |
| 37 | Coarena preparation (deferred integration) | Family staged disabled with the verified base URL + research in `docs/CLIENT-SUPPORT-RESEARCH.md` | Done (one setting away) |

## New limitations (this pass)

- Codex now depends on the local bridge: `bridge.enabled=true` and a
  `bridge.auth_token` are required for Codex to work at all.
- The Claude Code and deepai-code writers carry the bridge token / account
  keys into `~/.claude/settings.json` / `~/.pi/agent/auth.json` respectively
  (0600) because neither client expands environment references.
