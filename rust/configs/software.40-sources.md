# Config-structure sources for the open-source clients

For each open-source (or source-available) client: the repository, the exact files that define the
config structure and format (schema/struct, path resolution, parser/defaults, docs), and the license.
These are the files to vendor and turn into tests, per NEXT-BIG-THING.md part 7 — "a strict direction
and must follow". All paths verified against the repos on 2026-12-13.

A vendored file is a *fixture*, not a dependency: the parser in Rust reads the fixture and must
reproduce the client's own behaviour. The point of vendoring is that a client's schema change upstream
becomes a failing test here rather than a silent divergence in the field.

## 1. Crush — github.com/charmbracelet/crush — FSL-1.1-MIT
- `internal/config/config.go` — the `Config`/`SelectedModel`/`ProviderConfig` structs: `base_url`,
  `api_key`, `disable` (provider enabled flag), `models[]` per provider, plus jsonschema descriptions
  (de-facto schema).
- `internal/config/provider.go` — provider loading/catalog (catwalk), API-key resolution.
- `internal/config/load.go` — `GlobalConfig()`: `<home>/.config/crush/crush.json`, honors
  `CRUSH_GLOBAL_CONFIG`; `shellConfigSibling` finds the `crushrc` next to crush.json.
- `internal/shellconfig/load.go` — the `crushrc` shell-script format: script executed, config
  builtins (provider/model/mcp), marshalled to JSON and merged.
- `internal/home/home.go` — home/XDG resolution (`CRUSH_GLOBAL_CONFIG`, `CRUSH_GLOBAL_DATA`, `XDG_*`).
- `internal/skills/builtin/crush-config/SKILL.md` + `docs/configuration` — the documented schema
  (legacy crush.json + crushrc).
- Capabilities: (a) yes base_url (b) yes api_key (c) yes models[] w/ catalog metadata (d) yes
  `disable`. **ALL FOUR** — the only client that is fully universal today.

## 2. Claude Code — github.com/anthropics/claude-code — proprietary, source-available (Anthropic
Commercial ToS; NOT open source)
- `examples/settings/*.json` (settings-lax/strict/hipaa/bash-sandbox), `examples/mdm/managed-settings.json`
  — canonical settings.json examples.
- `mods/sec-default/hooks/early-run/*.ts` (is-settings-file, names-settings-file,
  settings-write-refusal, user-settings-hold) — settings-file semantics/guards.
- Config: `~/.claude/settings.json` (verified via anthropics/claude-code-base-action
  src/setup-claude-code-settings.ts and the repo tree).
- Capabilities: (a) only Anthropic-format via ANTHROPIC_BASE_URL env (b) via env/apiKeyHelper (c) no
  (d) no → **uniqueness case needed**.

## 3. Codex CLI — github.com/openai/codex — Apache-2.0
- `codex-rs/core/src/config/mod.rs` — `ConfigToml`: `[model_providers.<id>]` (base_url, env_key, …),
  `model`, `model_provider`, `chatgpt_base_url`, layered config.
- `codex-rs/core/src/config/schema.rs` — config schema/validation surface (strict-config rejects
  unknown fields).
- `codex-rs/cli/tests/features.rs` + `tests/suite/strict_config.rs` — behaviour tests (config.toml in
  CODEX_HOME).
- `docs/config.md`, `docs/example-config.md` — documented schema; `.github/codex/home/config.toml` —
  example.
- Path: `$CODEX_HOME/config.toml` (default `~/.codex/config.toml`), verified in tests.
- Capabilities: (a) yes base_url (b) yes env_key per provider (c) no model-metadata list (d) no
  enabled flag → **uniqueness case**.

## 4. Cline — github.com/cline/cline — Apache-2.0
- `apps/vscode/src/core/storage/disk.ts` — `getClineHomePath()` = `~/.cline` (all platforms),
  GlobalFileNames (cline_mcp_settings.json, .clinerules, …).
- `apps/vscode/src/core/storage/StateManager.ts` — global-state persistence of provider/model settings.
- `apps/cli/src/utils/startup-settings.ts` + `apps/cli` fixtures
  `apps/cli/src/tests/configs/*/data/settings/providers.json` and `cline_mcp_settings.json` — CLI
  settings layout (`settings/providers.json`, `cline_mcp_settings.json`).
- Capabilities: (a) yes (OpenAI-compatible base URL in provider settings) (b) yes (c) no
  model-metadata list (d) no → **uniqueness case**.

## 5. Roo Code — github.com/RooCodeInc/Roo-Code — Apache-2.0
- `packages/types/src/provider-settings.ts` — zod `providerSettingsSchema`,
  `providerSettingsEntrySchema`, provider/model lists (`modelInfoSchema`).
- `packages/types/src/global-settings.ts` — global settings schema incl. providerProfiles.
- `packages/types/src/roomodes-schema.ts` + `schemas/roomodes.json` — custom-modes schema.
- `src/core/config/ProviderSettingsManager.ts` — provider settings manager (global state keys).
- `src/package.json` — contributes.configuration (`roo-cline.*` VS Code settings keys, e.g.
  customStoragePath, autoImportSettingsPath).
- `apps/cli/src/lib/storage/config-dir.ts` (`~/.roo`) + `settings.ts` (cli-settings.json).
- Capabilities: (a) yes (b) yes (c) no model-metadata list (d) no → **uniqueness case**.

## 6. Kilo Code — github.com/Kilo-Org/kilocode — MIT (fork of opencode)
- `packages/core/src/global.ts` — `Path.config` = xdgConfig + "kilo" (`~/.config/kilo`),
  KILO_CONFIG_DIR override.
- `packages/opencode/src/config/paths.ts` — config file discovery (`kilo.json`/`kilo.jsonc`, project
  `.kilocode`, `.kilo`).
- `packages/opencode/src/config/config.ts` + `parse.ts` — parser; `packages/opencode/parsers-config.ts`.
- Capabilities: (a) yes (b) yes (c) models map with metadata (d) no enabled flag → **uniqueness case**.

## 7. Continue — github.com/continuedev/continue — Apache-2.0
- `extensions/vscode/config_schema.json` — JSON Schema for config.yaml (registered by
  activation/activate.ts).
- `packages/config-yaml/*` — YAML config loading/merging.
- `core/util/paths.ts` — `getContinueRcPath` (`~/.continue`).
- `docs/customize/deep-dives/configuration.mdx` — schema docs.
- Capabilities: (a) yes apiBase (b) yes apiKey (c) yes contextLength/capabilities (d) no → **uniqueness
  case (d only)**.

## 10. Zed — github.com/zed-industries/zed — GPL-3.0 + Apache-2.0 dual (LICENSE-APACHE, LICENSE-GPL)
- `crates/settings/src/settings_file.rs` — settings.json parsing; `crates/settings/src/settings_store.rs`,
  `settings.rs`; `crates/settings/src/vscode_import.rs`.
- `assets/settings/default.json` + `assets/settings/initial_user_settings.json` — defaults (incl.
  `language_models`, `assistant` sections).
- Path: `~/.config/zed/settings.json` (Linux, doc-verified),
  `~/Library/Application Support/Zed/settings.json` (macOS), `%APPDATA%\Zed\settings.json` (Windows) —
  the same three the port's `omega-settings/src/paths.rs` implements.
- Capabilities: (a) yes custom endpoints in `language_models` (b) yes (c) partial (available_models w/
  max_tokens) (d) no → **uniqueness case**.

## 11. Aider — github.com/Aider-AI/aider — Apache-2.0
- `aider/main.py` — `.aider.conf.yml` discovery (CWD, git root, home) and merge order.
- `aider/args.py` — arg→config mapping and defaults (the parser/validator).
- `aider/website/assets/sample.aider.conf.yml` — the full documented setting list (schema of record).
- `aider/website/docs/config.md`, `docs/config/api-keys.md`, `docs/config/aider_conf.html` — schema docs
  (openai-api-base, api-key list, extra-params).
- Capabilities: (a) yes (b) yes (c) no (d) no → **uniqueness case**.

## 12. Gemini CLI — github.com/google-gemini/gemini-cli — Apache-2.0
- `packages/cli/src/config/settingsSchema.ts` — settings.json schema.
- `packages/cli/src/config/settings.ts` — defaults + merge (user → workspace), `~/.gemini/settings.json`.
- `docs/cli/tutorials/mcp-setup.md` confirms `~/.gemini/settings.json`.
- Capabilities: (a) no (b) env only (c) no (d) no → **uniqueness case**.

## 13. Qwen Code — github.com/QwenLM/qwen-code — Apache-2.0 (fork of gemini-cli)
- `packages/cli/src/config/settingsSchema.ts` — settings schema.
- `packages/cli/src/config/settings.ts` — path resolution: `~/.qwen/settings.json`, QWEN_HOME override,
  legacy-dir handling, System Defaults → User → Workspace layering (lines 1207-1240, 1306-1363).
- Capabilities: (a) via env OPENAI_BASE_URL (b) via env (c) no (d) no → **uniqueness case**.

## 16. OpenHands — github.com/All-Hands-AI/OpenHands — MIT
- `.env.sample` — the V1 env-var config surface (LLM_API_KEY, LLM_MODEL, OH_PERSISTENCE_DIR default
  `~/.openhands`).
- `config/defaults.json` — version/pin defaults.
- docs (openhands/docs, `openhands/usage/advanced/configuration-options.mdx`) — env-based V1
  configuration; legacy config.toml archived.
- Capabilities: (a) yes (LLM base URL via agent-server/LiteLLM env) (b) yes (c) no (d) no →
  **uniqueness case**.

## 17. Void — github.com/voideditor/void — Apache-2.0
- `product.json` — applicationName `void`, dataFolderName `.void-editor`, serverApplicationName
  `void-server` (drives user-data/settings paths).
- Settings JSON (VS Code-fork schema) holds provider/model config.
- Capabilities: (a) yes (b) yes (c) no model-metadata list (d) no → **uniqueness case**.

## 26. Sourcegraph Cody — github.com/sourcegraph/cody-public-snapshot (archived) — Apache-2.0
- `vscode/package.json` — contributes.configuration (`cody.*` settings keys).
- `vscode/src/autoedits/autoedits-config.ts` and `src/auth/*` — config/auth surfaces;
  `.vscode/cody.json` (workspace config example present in repo).
- Capabilities: (a) no (b) Sourcegraph account/gateway (c) no (d) no → **uniqueness case**.

## 30. Wave — github.com/wavetermdev/waveterm — Apache-2.0
- `pkg/wconfig/settingsconfig.go` — settings.json read/write (SettingsFile const).
- `pkg/wavebase/wavebase.go` — GetWaveConfigDir (`.waveterm/config`; WAVETERM_CONFIG_HOME env;
  RemoteWaveHomeDirName ".waveterm").
- `pkg/wconfig/defaultconfig/settings.json`, `waveai.json`, `presets/ai.json` — defaults + AI presets
  (provider modes/endpoints).
- `schema/settings.json` — JSON schema for settings.json.
- Capabilities: (a) yes (custom AI mode endpoints) (b) yes (c) preset/model list (d) no → **uniqueness
  case**.

## 31. avante.nvim — github.com/avante-corp/avante.nvim — Apache-2.0
- `lua/avante/config.lua` — the config schema/defaults (provider table selection, mappings, windows).
- `lua/avante/providers/init.lua` + `providers/*.lua` (e.g. `openai.lua`) — per-provider definitions:
  endpoint, api_key_name, model list with per-model metadata.
- `tests/config_spec.lua` — config tests.
- Capabilities: (a) yes (b) yes (c) yes per-provider models (d) no → **uniqueness case (d only)**.

## 32. codecompanion.nvim — github.com/olimorris/codecompanion.nvim — Apache-2.0
- `lua/codecompanion/config.lua` — config defaults/schema.
- `lua/codecompanion/schema.lua` — schema validation.
- `lua/codecompanion/adapters/*` — adapter definitions (model, endpoint, context/token limits,
  capabilities).
- `.codecompanion/acp/acp_json_schema.json` — ACP config schema.
- Capabilities: (a) yes (b) yes (c) yes (d) no → **uniqueness case (d only)**.

## 35. LibreChat — github.com/LibreChat-AI/LibreChat — MIT
- `api/server/services/Config/loadCustomConfig.js` — librechat.yaml loading/merge.
- `api/config/paths.js` — path constants.
- `librechat.yaml` (example at repo root / examples) + `.env.sample`.
- Capabilities: (a) yes baseURL (b) yes apiKey (c) partial (title/model metadata; context window via
  model spec) (d) no → **uniqueness case**.

## 36. Open WebUI — github.com/open-webui/open-webui — "Open WebUI License" (BSD-3-style + branding
clause; NOT OSI-open)
- `backend/open_webui/env.py` — the env-var config surface + defaults.
- `backend/open_webui/config.py` — config application.
- Capabilities: (a) yes (OPENAI_API_BASE_URLS) (b) yes (c) no file list (d) no → **uniqueness case**.

## 37. AnythingLLM — github.com/Mintplex-Labs/anything-llm — MIT
- `collector/.env.example` — collector config; server config via .env/env vars (UI-managed providers).
- Capabilities: (a) yes (generic OpenAI-compatible provider) (b) yes (c) no (d) no → **uniqueness
  case**.

## 38. Jan — github.com/janhq/jan — Apache-2.0 (LICENSE, Menlo Research)
- `src-tauri/src/core/agent/global_config.rs` — `~/.jan/config.toml` schema: `[provider]` tables,
  default_model/smol_model, per-project `~/.jan/projects/<project>/agent.toml`.
- `src-tauri` (Tauri app) + `core/` (desktop settings).
- Capabilities: (a) yes (b) yes (c) yes model lists (d) no → **uniqueness case (d only)**.

## 40. Cherry Studio — github.com/kangfenmao/cherry-studio — AGPL-3.0
- `src/main/core/paths/constants.ts` — CHERRY_HOME (`.cherrystudio`), boot-config.json path.
- `src/main/core/preboot/userDataLocation.ts` — Electron userData resolution (packaged dir
  "CherryStudio").
- `src/main/data/db/schemas/userProvider.ts` + `userModel.ts` — SQLite schema: providers (api host,
  key) and models (context size, capabilities).
- `packages/provider-registry/*` — provider catalog (normalize.ts, buildParamsSchema.ts).
- `src/main/data/migration/v2/migrators/ProviderModelMigrator.ts` +
  `mappings/ProviderModelMappings.ts` — legacy file→DB migration (documents the old on-disk shape).
- Capabilities: (a) yes (b) yes (c) yes (d) no → **uniqueness case (d only)**.

## 41. Chatbox — github.com/ChatboxAI/chatbox — GPL-3.0
- `src/main/store-node.ts` — `config.json` in Electron userData (settings + configs), backup rotation,
  validation.
- `packages/chatbox-core/src/domain/settings/settings-schema.ts` + `settings-defaults.ts` +
  `settings-migrations.ts` — settings schema/defaults/migrations.
- `packages/chatbox-core/src/domain/settings/merge-settings.ts`; `shared/models/types` (model
  metadata: contextWindow, capabilities).
- Capabilities: (a) yes (provider host) (b) yes (c) yes (d) no → **uniqueness case (d only)**.

## Source-available but NOT open source (listed for completeness; do not vendor)
- Claude Code (#2): Anthropic Commercial ToS — settings.json only.
- PearAI (#18): schema public (`trypear/pearai-documentation` `static/schemas/config.json`). The
  "private submodule" claim in the earlier version of this note was **wrong**: the editor source is
  `github.com/trypear/pearai-submodule`, a **public** Apache-2.0 repository ("An extension within
  PearAI. A fork of Continue"), default branch `main`, ~1 430 tracked files. Its
  `core/util/paths.ts` resolves the root as `process.env.CONTINUE_GLOBAL_DIR ??
  path.join(os.homedir(), ".pearai")` with no platform branch and
  `core/config/load.ts` (`loadSerializedConfig` → `resolveSerializedConfig(getConfigJsonPath(...))`)
  is the reader, throwing `Failed to parse config.json: {e}`. So PearAI is source-available and
  vendorable, and this row should move out of this section.

## What vendoring means here

The strict direction is that these files land in the project and become tests. Concretely, for each
client: the schema/struct file and the path-resolution file are vendored as fixtures under
`rust/configs/fixtures/<client>/`, and a test asserts that the port's writer for that client produces
a config the client's own schema accepts, and that the port's path resolution matches the client's
path resolution on each platform. A client with no path or schema in this file has no test, and no
test means no claim.

The next-tier clients whose configs are file-based and writable — the best candidates for additional
writers — are: Continue, Kilo Code (`~/.config/kilo/kilo.json`), Roo CLI (`~/.roo`), Cline
(`~/.cline`), Jan (`~/.jan/config.toml`), Warp (TOML), Wave (JSON).

Correction after the 2026-12-17 reconciliation (see `software.40.md`): the account-gated group below
was recorded as "cannot take a provider config file at all". That was true for six of them and false
for the rest, and each client's own `rust/docs/software/<slug>/behaviours.md` already said which:

- **Documented file channels, so these are writer candidates after all:** Junie
  (`~/.junie/models/*.json` custom model profiles and `~/.junie/config.json` `byok`/`proxies`),
  Copilot CLI (`~/.copilot/providers.json` BYOK, which beats the legacy `COPILOT_PROVIDER_*` env
  vars), Tabnine (legacy CLI `settings.json` at `/etc/tabnine-cli/`,
  `/Library/Application Support/TabnineCli/` and `C:\ProgramData\tabnine-cli\` from the System scope,
  plus `~/.tabnine/opencode/config/opencode.json`), Cursor (`~/.cursor/mcp.json`,
  `~/.cursor/hooks.json`, skills/agents/commands), Amazon Q (`~/.aws/amazonq/` agents and mcp.json)
  and llm-vscode (`llm.*` in the host's VS Code `settings.json`).
- **Genuinely no file** — documented absence, not an unknown path: Codeium (IDE properties
  `codeium.api_key` / `codeium.language_configuration`), Msty (app-held store; no Msty file names a
  provider, base URL or key), JetBrains AI (IDE settings screens; no published on-disk path),
  Trae (Settings>Models is app-held), ChatGPT-Desktop (for ChatGPT models the account is the
  configuration; its Codex view reads Codex CLI's `~/.codex/config.toml`), Copilot Chat
  (all 177 settings live in the host editor's `settings.json`).

A client with no path or schema in this file has no test, and no test means no claim.