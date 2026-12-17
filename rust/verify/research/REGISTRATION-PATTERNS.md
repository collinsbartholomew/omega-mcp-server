# REGISTRATION-PATTERNS.md — the 42 clients, each with its own pattern

**Status:** research only. No source file edited, no cargo run, no service touched.
**Date:** 2026-12-16 · **Model:** stepfun-ai/step-5-preview.

**The operator's instruction, verbatim:** "from the begining, i did say that we need a system that can detect if a model is active, the modes it acceps and context and thing and other information required before any registration and the fact that every single software have their own unique pattern of doing al these registration"

**Sources:** all 42 `rust/docs/software/<slug>/{README,behaviours,messages,status-codes}.md`, `WRITABLE-SURFACE.md`, `PLUGIN-MCP-SURFACE.md`, `SOFTWARE-BEHAVIOUR-MATRIX.md`, `rust/configs/software.40.md`, the 19 vendored fixtures under `rust/configs/fixtures/`, and the 8 on-disk checkouts in `repos-src/`.

> **A source note that changes how much to trust some rows:** the fixture READMEs cite a second tree at `/home/omega/@OMEGA/repos-src/` (chatbox, cherry-studio, gemini-cli, openhands, open-webui, anythingllm, qwen-code, void, oh-legacy, oh-sdk). **That tree is empty on disk today** — every directory has 0 entries. Those clients' claims rest on the docs and fixtures alone, not on a live source file.

## The headline finding

There is **no single** "declare a provider + model + modes + context + capabilities" pattern across these 42 clients. There are **five distinct declaration architectures**:

1. **Full per-model metadata blocks** — crush, zed, continue, goose, roo-code, chatbox, jan, cherry-studio, librechat, pearai, junie, droid, kilo-code. Context window and/or capabilities are per-model fields a writer fills.
2. **Provider-only blocks with a pinned model string** — codex, cline, wave, avante, codecompanion, llm-vscode, aider, gemini-cli, qwen-code, amp, copilot-cli. The model is an id; the rest is inferred or probed.
3. **Discoverers** — crush-by-default, continue `AUTODETECT`, librechat `fetch`, amp, void, cursor-TUI, tabnine, msty, jetbrains-ai, roo, aider, openhands, amazon-q, claude-code gateway. The model list and/or its limits are fetched, so writing a model is either merged-and-won or a dropped field.
4. **Account/server-decided with no registration surface at all** — kiro, amazon-q, windsurf, chatgpt-desktop, copilot-chat, sourcegraph-cody, codeium, tabnine-server, jetbrains-ai-org. The tool writes nothing and reports the gap.
5. **GUI/encrypted/app-held stores** — void, jetbrains-ai, msty, trae, cursor-editor, cherry-studio-DB. The entry must be handed to the operator, not written.

A generic writer cannot serve all five. That is the finding, and it is why "write the model" is not one operation.
---

## The probe-before-register requirements

This is the operator's rule restated: no registration without the facts, and **each fact has exactly one honest source**.

| Fact | Clients that need it before registration | Where it must come from |
|---|---|---|
| **The provider answers at all** | crush (a 5 s GET: `/v1/models` with `x-api-key`+`anthropic-version` for Messages, `/models` with Bearer for OpenAI-family, `/credits` for OpenRouter, `/v1beta/models?key=` for Gemini; **four providers are validated by key prefix only**, and Z.ai only against 401) · jetbrains-ai (`Test Connection`) · trae (validation call) · amp (`Check Access` — a 200 body can still be a failure) · tabnine (model-listing API) · msty (Fetch Models) · cursor-TUI (`{base}/models`) | **a probe against the provider** |
| **The model id exists** | every client that pins an id — crush, zed, continue, goose, jan, chatbox, roo, cline, wave, avante, codecompanion, llm-vscode, aider, droid, kilo, cherry-studio, librechat, pearai, junie, copilot-cli | the provider's catalogue **or the operator** — never a guess |
| **The context window** | crush (`context_window`, **required**) · zed (`max_tokens`) · continue (`contextLength`) · goose (`context_limit`) · chatbox · cherry-studio · junie (`maxContextLength`) · droid (`maxContextLimit`) · kilo (`limit.context`) · avante (per-provider) · llm-vscode · pearai · trae (GUI) · jetbrains-ai (local default 64000) · msty | the provider's `/v1/models` metadata, a probe, or the operator. For amp/roo/aider/openhands it is **fetched**. For **wave, claude-code, codex, cline, cursor, gemini-cli, qwen-code, jan, void it CANNOT be told** — the tool must report that the client will guess |
| **The accepted reasoning-effort levels** | crush (`reasoning.effort_levels[]`) · zed (`reasoning_effort`) · roo (`supportsReasoningEffort` bool-or-array) · kilo (`reasoning` + `variants`) · goose (`reasoning` bool) · junie (`efforts[]`/`defaultEffort`) · claude-code (`maxEffortLevel`) · copilot-cli · msty (`thinkingConfig`) | the provider's model metadata. **codex's own schema states the value is "advertised by the model"** |
| **Capabilities (vision/audio/tools)** | crush (`vision`/`audio`, **both required**) · continue (`uploadImage`/`tools`) · roo (`supportsImages`, tool lists) · kilo (`modalities`, `tool_call`) · goose (`supports_vision`) · chatbox · cherry-studio (part of a CHECK) · wave (`ai:capabilities`) · copilot-cli (`COPILOT_PROVIDER_VISION`) · trae · jetbrains-ai · zed | the provider's metadata **or the operator**. amp's default is "tool-capable unless the endpoint says otherwise" |
| **Streaming support** | goose (`supports_streaming`) · cherry-studio (`supportsStreaming`, required for a fully custom model) | provider metadata or the operator |

### The registration order the tool must honour

1. **Probe the provider first** where the client itself probes. A registration written before the probe succeeds is unverified.
2. **Declare the provider before the model** wherever the model lives inside the provider entry: crush (`providers.<id>.models[]`), goose (`custom_providers/<id>.json` + `active_provider` — and **goose refuses to start a session without an active provider**, so the JSON provider file alone is not enough), codex (`model_provider` selects from `model_providers`), continue (the `models[]` entry carries both), droid, cherry-studio (the model FK cascades from the provider).
3. **Honour the trust gate before touching a project file**: zed, gemini-cli, qwen-code, copilot-cli, junie, kiro, claude-code, kilo, trae, tabnine all gate project scope on trust.
4. **Default to the user-global file and merge, never replace** — because 20 clients rewrite their own config on launch and 24 have same-name or precedence conflicts.

---

## The findings that change what a writer may do

**`crush`'s `discover_models` defaults to TRUE**, and merging is "yours win". So an explicit model write is safe and authoritative there — the one hybrid where discovery and writing coexist.

**`codex`'s `model_catalog_url` must serve the Codex-native catalog format, NOT the public `/v1/models` API.** Writing a `/v1/models`-shaped list into codex is a defect, not a no-op.

**A guessed `context_window` is a truncation defect, not a rounding error.** Writing one into crush/zed/continue/goose/chatbox/cherry-studio/junie/droid/kilo gives the client a number it will trust. Writing one into wave/claude/codex/cline/cursor/gemini/qwen/jan/void is a **dropped field** — the client has no such key.

**`openhands` errors at startup below `MIN_CONTEXT_WINDOW_TOKENS = 16384`** unless `ALLOW_SHORT_CONTEXT_WINDOWS` is set. A wrong guess there is a startup failure, not a truncation.

**`amp` only offers a model in its selector when Amp knows its token limits** — "a model with no known limits is invisible to the agent". So an unprobed model is not merely mis-registered in amp; it is absent.

**`cherry-studio`'s written provider row starts DISABLED** (`user_provider.isEnabled` defaults false), and deleting a provider **cascades** to its models. A write that looks successful has done nothing until the operator enables it.

## What is genuinely unknown

Listed rather than guessed, because a writer acting on a guess breaks a client:

1. **pearai — the on-disk path** for its `models[]`. Schema verified, path not; `beh:pearai:1-11` is a stub.
2. **qwen-code — the mode surface.** The fork's 704-line schema was not fully read; "no mode control" is none-*verified*, not none-exists.
3. **zed — `capabilities` subfields.** `OpenAiCompatibleModelCapabilities` is named; its fields are not in the vendored excerpt.
4. **codex — `ModelProviderCapabilities`** is referenced but not in the excerpt.
5. **claude-code — the `modelSettings` element shape.**
6. **copilot-cli — the `providers.json` entry schema.** The file and its precedence are documented; the release-repo checkout carries no schema.
7. **cherry-studio — the DB columns beyond the CHECK.** The checkout that would carry `userModel.ts` is gone from disk.
8. **The second `repos-src` tree is empty**, so ten clients' claims rest on docs and fixtures alone.

## What the tool takes from this

1. **A generic writer cannot serve these 42.** The declaration unit differs per client across five architectures.
2. **Probe before register.** The context window, the effort levels and the capability flags are exactly the facts demanded "before any registration", and for 14+ clients they can only come from the provider's own metadata or from the operator.
3. **Report, don't write, for the no-surface clients.** The 13 with no mode control and the 9 with no registration surface must receive a status answer with its citation — never a field the client drops.
