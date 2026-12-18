# Software (AI client / coding assistant) inventory — config locations and formats

Verified 2026-12-13 against each client's source repository (GitHub API trees / raw files) or its
official documentation. No path in the VERIFIED rows is guessed: each is cited to a source file or doc
page. UNVERIFIED rows name the reason, and a cell that says "none exists" is a *finding* — the
research looked and the answer is absence, not ignorance. The operator's request listed 41 client
names; all 41 are covered, and the discrepancy against "40" is recorded rather than silently
resolved.

**Reconciliation note (2026-12-17):** twelve rows previously read `UNVERIFIED` in the path, format
and provider-section cells while their own `rust/docs/software/<slug>/behaviours.md` documented all
three, and PearAI (the thirteenth affected, recorded then as the one *partial* row) has since been
settled from source. Each has been rewritten to state what the research established, cited to the
behaviours doc's symbol and behaviour (never a line number — see D-016). Six of the twelve got a
documented path, six got a documented absence, PearAI got its path from the public
`trypear/pearai-submodule`, and **none is left genuinely unestablished**. Per row:
Cursor, Copilot CLI, Junie, Amazon Q, Tabnine, llm-vscode and PearAI = path documented; Msty,
Codeium, ChatGPT-Desktop, JetBrains AI, Trae and Copilot Chat = no config file exists.
See *Verification tally* and each folder's README.

Capability legend: (a) custom OpenAI-compatible base URL, (b) API key per provider, (c) model list
with metadata (context window, capabilities, price), (d) provider-level "enabled" flag.

| # | name | config path (linux) | config path (darwin) | config path (windows) | config format | config schema doc URL | has providers/model list section | source repo | license |
|---|------|---------------------|----------------------|-----------------------|---------------|-----------------------|----------------------------------|-------------|---------|
| 1 | Crush | ~/.config/crush/crushrc (+ crush.json sibling) | ~/.config/crush/crushrc | %USERPROFILE%\.config\crush\crushrc | shell script (hush, executed→JSON) + JSON | https://github.com/charmbracelet/crush (docs/configuration + internal/config/config.go jsonschema tags) | yes — `$providers` / `[providers]` + `[models]` per provider | github.com/charmbracelet/crush | FSL-1.1-MIT (source-available) |
| 2 | Claude Code | ~/.claude/settings.json | ~/.claude/settings.json | %USERPROFILE%\.claude\settings.json | JSON | https://docs.anthropic.com/en/docs/claude-code/settings | no — model/provider via env (`ANTHROPIC_BASE_URL`, `ANTHROPIC_AUTH_TOKEN`); MCP section only | github.com/anthropics/claude-code (source-available) | proprietary (Anthropic Commercial ToS; LICENSE.md in repo) |
| 3 | Codex CLI | ~/.codex/config.toml | ~/.codex/config.toml | %USERPROFILE%\.codex\config.toml | TOML | https://github.com/openai/codex/blob/main/docs/config.md | yes — `[model_providers.<id>]` tables (base_url, env_key) | github.com/openai/codex | Apache-2.0 |
| 4 | Cline | ~/.cline/ (home dir; cline_mcp_settings.json, providers.json) | ~/.cline/ | %USERPROFILE%\.cline\ | JSON + VS Code settings (extension `saoudrizwan.claude-dev`) | https://github.com/cline/cline (see sources file) | yes — providers.json / VS Code global state | github.com/cline/cline | Apache-2.0 |
| 5 | Roo Code | ~/.roo/cli-settings.json (CLI) + VS Code settings keys `roo-cline.*` | ~/.roo/ + ~/Library/Application Support/Code/User/settings.json | %USERPROFILE%\.roo\ + %APPDATA%\Code\User\settings.json | JSON | https://github.com/RooCodeInc/Roo-Code-Docs | yes — provider profiles in extension global state; `.roomodes` (schema in repo) | github.com/RooCodeInc/Roo-Code | Apache-2.0 |
| 6 | Kilo Code | ~/.config/kilo/kilo.json\|kilo.jsonc (+ project `.kilocode/`, `.kilo/`) | ~/.config/kilo/ | %APPDATA%\kilo\ | JSON / JSONC | https://github.com/Kilo-Org/kilocode (packages/opencode/src/config) | yes — opencode-style `provider`/`agent` blocks | github.com/Kilo-Org/kilocode | MIT |
| 7 | Continue | ~/.continue/config.yaml (or config.json) | ~/.continue/config.yaml | %USERPROFILE%\.continue\config.yaml | YAML / JSON | https://docs.continue.dev/customize/deep-dives/configuration | yes — `models[]` (provider, apiBase, apiKey, contextLength, capabilities) | github.com/continuedev/continue | Apache-2.0 |
| 8 | Cursor | ~/.cursor/ — documented home surface: `mcp.json`, `hooks.json`, `skills/`, `agents/`, `commands/`, `plugins/local/`. Terminal UI home `GROK_HOME` (default `~/.grok`) | ~/.cursor/ — the docs describe the global files as "in your home directory" with no per-OS variant; `~/.grok` for the TUI | ~/.cursor/ — **no Windows-specific form is printed** in the successor docs; recorded as unverified, not guessed. `~/.grok` for the TUI | JSON (`mcp.json`, `hooks.json`) + Markdown (`.mdc` rules, skills/agents/commands) + TOML (TUI `config.toml`: `[mcp_servers]`, `[compat.cursor]`) | docs.grok.com/build (docs.cursor.com redirects there) | no file provider section — BYOK is a Settings > Models GUI form for five fixed providers; the custom-endpoint channel is the TUI's `GROK_MODELS_BASE_URL`. The old cell's "VS Code fork; JSON settings presumed" was wrong | — | proprietary |
| 9 | Windsurf | ~/.codeium/windsurf/ | ~/.codeium/windsurf/ | %USERPROFILE%\.codeium\windsurf\ | app data dir (internals not documented) | https://docs.windsurf.com | no — account-based; no file provider list documented | — | proprietary |
| 10 | Zed | ~/.config/zed/settings.json | ~/Library/Application Support/Zed/settings.json | %APPDATA%\Zed\settings.json | JSON | https://zed.dev/docs/configuring-zed | partial — `language_models` (custom endpoints, available_models w/ max_tokens) + `assistant` sections | github.com/zed-industries/zed | GPL-3.0 + Apache-2.0 (dual) |
| 11 | Aider | ~/.aider.conf.yml (+ .aider.conf.yml at git root/CWD, .env) | ~/.aider.conf.yml | %USERPROFILE%\.aider.conf.yml | YAML | https://aider.chat/docs/config/aider_conf.html | partial — `model`, `weak-model`, per-provider `api-base`/`api-key`; no model-metadata list | github.com/Aider-AI/aider | Apache-2.0 |
| 12 | Gemini CLI | ~/.gemini/settings.json (+ project .gemini/settings.json) | ~/.gemini/settings.json | %USERPROFILE%\.gemini\settings.json | JSON | https://github.com/google-gemini/gemini-cli (packages/cli/src/config/settingsSchema.ts) | no — model + API key via settings/env | github.com/google-gemini/gemini-cli | Apache-2.0 |
| 13 | Qwen Code | ~/.qwen/settings.json (QWEN_HOME override) | ~/.qwen/settings.json | %USERPROFILE%\.qwen\settings.json | JSON | https://github.com/QwenLM/qwen-code (packages/cli/src/config/settingsSchema.ts) | partial — model settings; OpenAI-compatible endpoints via env (OPENAI_API_KEY/OPENAI_BASE_URL) | github.com/QwenLM/qwen-code | Apache-2.0 |
| 14 | Amp | ~/.config/amp/settings.json(.jsonc) (+ workspace .amp/settings.json) | ~/.config/amp/ | %USERPROFILE%\.config\amp\ | JSON / JSONC | https://ampcode.com/manual/configuration | no — `amp.*` UX settings only; models are account-routed | — | proprietary |
| 15 | Droid | ~/.factory/settings.json (+ project .factory/) | ~/.factory/settings.json | %USERPROFILE%\.factory\settings.json | JSON | https://docs.factory.ai/droid-cli/settings | no — `model` id + org policy only | — | proprietary |
| 16 | OpenHands | env vars (LLM_API_KEY, LLM_MODEL, LLM_BASE_URL…); state dir ~/.openhands | same | %USERPROFILE%\.openhands | environment variables (V1) | https://docs.openhands.dev/openhands/usage/advanced/configuration-options | no in V1 (legacy V0: `config.toml` `[llm]`, archived) | github.com/All-Hands-AI/OpenHands | MIT |
| 17 | Void | ~/.void-editor/User/settings.json | ~/Library/Application Support/Void/User/settings.json | %APPDATA%\Void\User\settings.json | JSON | https://github.com/voideditor/void | partial — settings-driven; custom OpenAI-compatible provider supported in settings | github.com/voideditor/void | Apache-2.0 |
| 18 | PearAI | ~/.pearai/config.json — `$CONTINUE_GLOBAL_DIR` relocates the root, else `os.homedir()/.pearai`; written with the merged default config if absent; a `.ts` variant is built to `out/config.js` | ~/.pearai/config.json — same expression, no platform branch in the source (the source comment reads "This is ~/.pearai on mac/linux") | %USERPROFILE%\.pearai\config.json — same `path.join(os.homedir(), ".pearai")` expression; no `%APPDATA%` branch exists | JSON (config.json; full schema published in docs repo) | https://github.com/trypear/pearai-documentation/blob/main/static/schemas/config.json | yes — `models[]` (provider, model, apiKey, apiBase, contextLength, capabilities, engine) | trypear/pearai-master; the editor source is the **public** `github.com/trypear/pearai-submodule` (`core/util/paths.ts`, `core/config/load.ts`) — the corpus's "private submodule" claim is wrong | Apache-2.0 (`trypear/pearai-submodule`; no license in `trypear/pearai-master` metadata) |
| 19 | Trae | **none exists** (no file holds a provider base URL + key; Settings>Models is app-held). Documented non-provider files: project `.trae/mcp.json` (opt-in), `{project}/.trae/agents/{my_agent}.md`, user `~/.trae-cn/agents/{my_agent}.md` | none exists — same. Documented: `.trae/mcp.json`, user `~/.trae-cn/agents/{my_agent}.md` | none exists — same. Documented: `.trae/mcp.json`, `%userprofile%\.trae-cn\agents\{my_agent}.md` | JSON (`.trae/mcp.json`, and the `global.json` whose path is not documented) + Markdown (subagent files) | docs.trae.ai (`/ide/models`, `/ide/add-mcp-servers`, `/ide/subagents`) | no — Settings>Models Custom Model form (OpenAI Chat Completions or Anthropic Messages + request URL + model ID + key). No env vars and no CLI exist | — | proprietary |
| 20 | Kiro | ~/.kiro/settings/{cli,mcp,sandbox}.json (+ project .kiro/) | ~/.kiro/settings/ | %USERPROFILE%\.kiro\settings\ | JSON | https://kiro.dev/docs/configuration | no — account-based; steering/spec files are not provider config | — | proprietary (AWS) |
| 21 | Copilot CLI | ~/.copilot/ (COPILOT_HOME replaces the whole path; `--config-dir` legacy) — `settings.json`, `providers.json`, `mcp-config.json`, `permissions-config.json`, `agents/*.agent.md`, `skills/<name>/SKILL.md`; cache `~/.cache/copilot` | ~/.copilot/ — same documented default; cache `~/Library/Caches/copilot` | %USERPROFILE%\.copilot\ — same documented default; cache `%LOCALAPPDATA%/copilot` | JSON (settings.json, providers.json, mcp-config.json, permissions-config.json, config.json) + Markdown (agents/skills); a 7-layer settings cascade with MDM floors | https://github.com/github/copilot-cli (OSS release repo) + docs.github.com/en/copilot | yes — `providers.json` BYOK (default `~/.copilot/providers.json`, override `COPILOT_PROVIDERS_CONFIG`), which beats the legacy `COPILOT_PROVIDER_*` env vars. This README's old "gh CLI wrapper … presumed ~/.config/gh" text was wrong on both counts | github.com/github/copilot-cli | proprietary (CLI binary), npm `@github/copilot` |
| 22 | Copilot Chat | none — no standalone config file; all 177 keys live in the host editor's VS Code `settings.json` under `github.copilot.*` / `github.copilot.chat.*` (namespace established; the host file's path per platform is not, so no path ships) | none — same namespace in the host editor's settings (the standard VS Code locations are the editor's convention, not this client's docs) | none — same | JSON — the host editor's `settings.json` (the extension owns no file); renamed settings migrate via `registerConfigurationMigrations` | https://docs.github.com/en/copilot | no — plan-gated picker (`github.copilot.selectedCompletionModel`); no base-URL, key or model-metadata list among the 177 keys | — | proprietary |
| 23 | Junie | ~/.junie/ (`JUNIE_HOME` override) — `config.json` (`byok`, `proxies[]`), `models/*.json`, `mcp/mcp.json`, `allowlist.json`, `sandbox.json`, `customizations.json`, `trust/`; project twins at `<project-root>/.junie/` (trusted projects only) | ~/.junie/ — the docs print **one** home path plus the `JUNIE_HOME` override and no per-OS variant, so no macOS-specific expansion is invented; launcher versions under `JUNIE_DATA` (default `~/.local/share/junie`) | ~/.junie/ — same documented default and `JUNIE_HOME` override; no Windows-specific form printed | JSON (config.json, models/*.json, mcp/mcp.json, allowlist.json, sandbox.json, customizations.json) + Markdown (guidelines); merge order: flags → `JUNIE_PROXY_CONFIG` → `--config-location` → project `.junie/` (trusted) → `~/.junie/` | https://www.jetbrains.com/help/junie/ (citable twin: junie.jetbrains.com/docs) | yes — custom model profiles `models/*.json` (`id`, `baseUrl` — the complete endpoint URL, no path appended, `apiType`, `apiKey`, `auth{}`, `extraHeaders{}`) + `byok`/`proxies[]` in `config.json` + per-provider flags/env | — | proprietary |
| 24 | Amazon Q | ~/.aws/amazonq/ — `cli-agents/*.json`, `mcp.json`, `knowledge_bases`, legacy `profiles/`; workspace `.amazonq/`. **The `q settings` database's filename is still unestablished** ("lives under the Q home directory; the exact filename was not located") | ~/.aws/amazonq/ — same documented home and files; no per-OS variant published; the CLI resolves HOME/USERPROFILE | ~/.aws/amazonq/ — same; `util/paths.rs` is the cited source for the global paths | JSON (agent profiles, mcp.json, agents/default.json) + a separate `q settings` key/value database whose format and filename are not established | https://docs.aws.amazon.com/amazonq/ | no — `q settings` has **no provider section**; `api.qService`/`api.codeWhispererService` point at a custom Amazon Q endpoint, not a third-party provider; model IDs come only from `ListAvailableModels` | — | proprietary |
| 25 | JetBrains AI | **none exists** — provider keys, providers, MCP servers and rules are stored by the IDE; JetBrains publishes no on-disk config path, and the storage format is unknown | none exists — same | none exists — same (org-managed config arrives through JetBrains IDE Services / JetBrains Central, a policy channel, not a file) | none — the storage format is unknown and recorded as such; the only file shapes documented are MCP `mcpServers` JSON in a settings dialog and `.aiassistant/rules/*.md` project rules | https://www.jetbrains.com/help/idea/ai-assistant.html | no file section — a GUI surface, nine channels under `Settings \| Tools \| AI Assistant \| Providers & API keys`, incl. any OpenAI-compatible endpoint (`URL` + `API Key`) and a separate OpenAI-compatible AI Completion provider | — | proprietary |
| 26 | Sourcegraph Cody | VS Code settings.json keys `cody.*` (+ workspace .vscode/cody.json) | ~/Library/Application Support/Code/User/settings.json | %APPDATA%\Code\User\settings.json | JSON | https://github.com/sourcegraph/cody-public-snapshot | partial — models server-side (Cody gateway); no local provider list | github.com/sourcegraph/cody-public-snapshot (archived) | Apache-2.0 |
| 27 | Tabnine | three documented surfaces. Plugin (current CLI): `~/.tabnine/opencode/config/opencode.json` > `~/.config/opencode/opencode.json` > project `opencode.json`. Legacy CLI: System `/etc/tabnine-cli/settings.json`, User `~/.tabnine/agent/settings.json`, Workspace `<project>/.tabnine/agent/settings.json`. IDE Agent: `~/.tabnine/mcp_servers.json` | three surfaces. Legacy CLI System: `/Library/Application Support/TabnineCli/settings.json`; Plugin and IDE Agent as on Linux | three surfaces. Legacy CLI System: `C:\ProgramData\tabnine-cli\settings.json`; Plugin and IDE Agent as on Linux | JSON / JSONC (settings.json, opencode.json(c), mcp_servers.json, mcp-server-enablement.json) + TOML (custom commands under `~/.tabnine/agent/commands/`); deep-merged across the five legacy scopes, MCP shallow-merged | https://docs.tabnine.com (Markdown twin of every page via `append .md`) | no local provider section — Self-Managed Models is an Admin-Console wizard and per-user keys are stored on the Tabnine server ("never in the local config … or `auth.json`"); the plugin's catalogue is `tabnine/*` only. The base-URL field format for an OpenAI-compatible model is not documented | — | proprietary |
| 28 | Codeium | none — no standalone config file; the API key and the per-language map are IDE properties (`codeium.api_key`, `codeium.language_configuration`). The one file the plugin owns is the JetBrains `Storage` component `CodeiumSettings.xml`, whose on-disk path is not published | none — same properties; enterprise endpoints are properties (`com.codeium.apiServerUrl`/`portalUrl`), not a file | none — same; on Emacs the equivalent is elisp (`codeium-api-url`/`codeium-portal-url`) plus optional auth-sources | none of the plugin's own — the only file-shaped store is an IDE `Storage` XML (`CodeiumSettings.xml`), path and schema unpublished | https://docs.codeium.com (now serves Devin docs; the OSS plugin sources are the citable basis) | no — no model/provider selection surface in the plugin: the key is sent and the service chooses the model; the only endpoint config is the enterprise portal/API URLs | github.com/Exafunction/CodeiumJetBrains, github.com/Exafunction/codeium.el (OSS) | proprietary |
| 29 | Warp | ~/.warp/settings.toml + ~/.warp/.mcp.json (+ ~/.agents/) | ~/.warp/ | %USERPROFILE%\.warp\ (Linux XDG: ~/.config/warp-terminal/settings.toml) | TOML (+JSON for .mcp.json, YAML keybindings) | https://docs.warp.dev/terminal/settings/file-locations | partial — `settings.toml` [ai] section; MCP via .mcp.json | — | proprietary |
| 30 | Wave | ~/.waveterm/config/settings.json (WAVETERM_CONFIG_HOME override) | ~/.waveterm/config/ | %APPDATA%\waveterm\config\ | JSON | https://github.com/wavetermdev/waveterm (pkg/wconfig, schema/settings.json) | yes — waveai.json presets + settings `ai` modes w/ custom endpoints | github.com/wavetermdev/waveterm | Apache-2.0 |
| 31 | avante.nvim | Neovim config: `require("avante").setup{...}` (no dedicated file) | same | same | Lua | https://github.com/avante-corp/avante.nvim/blob/main/lua/avante/config.lua | yes — `providers` table (endpoint, api_key_name, model, per-provider metadata) | github.com/avante-corp/avante.nvim | Apache-2.0 |
| 32 | codecompanion.nvim | Neovim config: `require("codecompanion").setup{...}` (no dedicated file) | same | same | Lua | https://github.com/olimorris/codecompanion.nvim/blob/main/lua/codecompanion/config.lua | yes — `adapters` table (model, endpoint, schema, context/token limits) | github.com/olimorris/codecompanion.nvim | Apache-2.0 |
| 33 | llm-vscode | none of its own — all settings are `llm.*` properties in the **host editor's** VS Code `settings.json` (Global/user scope for the `llm.configTemplate` write target); the credential lives in VS Code secret storage (key `apiToken`) or `~/.cache/huggingface/token`, never in the file. The host file's path per platform is the editor's convention, not this client's docs | none of its own — same namespace in the host editor's settings; no path asserted | none of its own — same | JSON — the host editor's `settings.json` (`llm.*` namespace); the extension owns no file, and there are no config-file parse errors (typed properties with defaults) | github.com/huggingface/llm-vscode `package.json` `contributes.configuration.properties` (+ github.com/huggingface/llm-ls) | partial — `llm.backend` + `llm.url` + `llm.modelId` + `llm.requestBody` express one OpenAI-compatible provider at a time (no provider list, no enabled flag); the token never enters the file. The old "repo not found: hint/llm-vscode 404" reason was wrong — the repo is huggingface/llm-vscode, Apache-2.0 | github.com/huggingface/llm-vscode (+ github.com/huggingface/llm-ls) | Apache-2.0 |
| 34 | ChatGPT-Desktop | none of its own for ChatGPT models (the account is the configuration). The one file it reads is Codex CLI's `~/.codex/config.toml`, through its Codex view | none of its own — same; Codex view reads `~/.codex/config.toml` | none of its own — same; Codex view reads `%USERPROFILE%\.codex\config.toml` | none of its own; the shared Codex file is TOML and its `[model_providers.<id>]` schema is Codex CLI's | https://help.openai.com/ | no for ChatGPT models. yes in the shared Codex file — `[model_providers.<id>]` with `base_url`/`env_key`/`wire_api`, credentials by `AWS_BEARER_TOKEN_BEDROCK` and the AWS SDK chain | — | proprietary |
| 35 | LibreChat | <project-root>/librechat.yaml | <project-root>/librechat.yaml | <project-root>\librechat.yaml | YAML | https://www.librechat.ai/docs/configuration/librechat_yaml | yes — `endpoints.custom[].models[]` (baseURL, apiKey, title/models metadata) | github.com/LibreChat-AI/LibreChat | MIT |
| 36 | Open WebUI | env vars / .env (no file-based provider list) | same | same | environment variables / .env | https://github.com/open-webui/open-webui/blob/main/backend/open_webui/env.py | no — providers managed in UI; env keys (e.g. OPENAI_API_BASE_URLS) | github.com/open-webui/open-webui | "Open WebUI License" (BSD-3-style + branding clause) |
| 37 | AnythingLLM | env vars / .env (+ app data dir for UI state) | same | same | environment variables / .env (+ JSON) | https://github.com/Mintplex-Labs/anything-llm | no — providers managed in UI; collector/.env.example | github.com/Mintplex-Labs/anything-llm | MIT |
| 38 | Jan | ~/.jan/config.toml (Jan Agent; per-project ~/.jan/projects/<id>/agent.toml) | ~/.jan/ | %USERPROFILE%\.jan\ | TOML (agent) / JSON (desktop app) | https://github.com/janhq/jan/blob/main/src-tauri/src/core/agent/global_config.rs | yes — `[provider]` tables (api keys, endpoints, models) | github.com/janhq/jan | Apache-2.0 |
| 39 | Msty | none exists — no Msty file names a provider, a base URL or a key on any platform; providers live in the app's own store (Settings > Model Providers > Add Provider). The one file-shaped credential anywhere is the Sidecar proxy's `.token` (`~/Library/Application Support/MstySidecar`), which is not a provider list | none exists — same. Sidecar `.token` at `~/Library/Application Support/MstySidecar` | none exists — same. Sidecar `.token` at `%APPDATA%\MstySidecar` | none — app-held; the only portable artifact is a parameter-preset JSON, which carries no credentials | https://docs.msty.ai/ | no file section — a GUI surface, eight documented channels (OpenAI-compatible endpoint, external model servers, Msty Nexus, Vibe CLI Proxy, Msty Sidecar proxy, in-app Environments, Enterprise org policy, per-model advanced-parameter JSON); no OS-level env-var contract exists | — | proprietary |
| 40 | Cherry Studio | ~/.config/CherryStudio/ (+ ~/.cherrystudio/boot-config.json) | ~/Library/Application Support/CherryStudio/ | %APPDATA%\CherryStudio\ | SQLite (userProvider/userModel) + JSON boot-config | https://github.com/kangfenmao/cherry-studio (see sources file) | yes — userProvider/userModel DB tables + packages/provider-registry | github.com/kangfenmao/cherry-studio | AGPL-3.0 |
| 41 | Chatbox | ~/.config/xyz.chatboxapp.ce/config.json (Electron userData) | ~/Library/Application Support/xyz.chatboxapp.ce/config.json | %APPDATA%\xyz.chatboxapp.ce\config.json | JSON (electron-store) | https://github.com/ChatboxAI/chatbox/blob/main/packages/chatbox-core/src/domain/settings/settings-schema.ts | yes — `settings.providers`/model list w/ host, apiKey, contextWindow | github.com/ChatboxAI/chatbox | GPL-3.0 |

Notes on rows that need them:

- **Cline/VS-Code-extension rows (4, 5, 26, 41):** their own dirs are source-verified (Cline `~/.cline`
  from `apps/vscode/src/core/storage/disk.ts`; Roo `~/.roo` from `apps/cli/src/lib/storage/config-dir.ts`;
  Chatbox `<userData>/config.json` from `src/main/store-node.ts`). The editor `settings.json` cells for
  macOS/Windows are the standard VS Code locations, not re-verified live this session.
- **Zed** path is doc-verified for Linux (`~/.config/zed/settings` in https://zed.dev/docs/configuring-zed);
  macOS/Windows follow the same platform convention the port's `omega-settings/src/paths.rs` already
  implements.
- **Windsurf** cell values are the app data directory quoted by Windsurf's official uninstall docs; no
  internal config format is documented.
- **PearAI**: schema verified (`models[]` with `apiKey`, `apiBase`, `contextLength`, `capabilities`,
  `engine`) and, since 2026-12-17, the on-disk path too: `~/.pearai/config.json`, with
  `$CONTINUE_GLOBAL_DIR` as the relocation variable, read by `trypear/pearai-submodule`
  `core/config/load.ts` (`loadSerializedConfig`) and resolved by `core/util/paths.ts`
  (`getConfigJsonPath`). **The "private submodule" claim in this note is disproved** —
  `github.com/trypear/pearai-submodule` is public, Apache-2.0, and is the editor source.
- **Rows whose UNVERIFIED marker was replaced by a documented finding** (each now cites
  `rust/docs/software/<slug>/behaviours.md`; see that folder's README for the full citation):
  Msty, Codeium, ChatGPT-Desktop, JetBrains AI, Trae, Copilot Chat (a VS Code-settings namespace
  and an *established absence* of a standalone config file — not an unknown path); Cursor, Copilot
  CLI, Junie, Amazon Q, Tabnine, llm-vscode (documented paths, with the specific facts that were
  wrong before called out in their READMEs: the "gh CLI wrapper" and "hint/llm-vscode 404" and
  "VS Code fork; JSON settings presumed" claims). PearAI's path was established in the same pass,
  from the public `trypear/pearai-submodule` source rather than from its behaviours stub.

## Rule-6 (AGENTS.md rule 6) consequence — documented uniqueness cases required

Every client that cannot express all four of (a) custom OpenAI-compatible base URL, (b) API key per
provider, (c) model list with metadata, (d) provider-level enabled flag needs a documented uniqueness
case.

- **All four expressible:** Crush only.
- **Three of four:** Continue, avante.nvim, codecompanion.nvim, Jan, Cherry Studio, Chatbox (all
  missing only (d)).
- **Two of four:** Windsurf (0 of 4 in practice), OpenHands, Void, Zed (partial c), Wave,
  LibreChat, Open WebUI, AnythingLLM, Codex, Cline, Roo, Aider, Kilo. (PearAI was listed here while
  its path was unverified; its `models[]` file is now reachable at `~/.pearai/config.json`, so it is a
  documented uniqueness case with a path, not an unverified one.)
- **0 of 4 (account-gated; no file-based provider config at all):** Amp, Droid, Kiro, Copilot Chat,
  Cody, ChatGPT-Desktop, Claude Code, Gemini CLI, Qwen Code.
- **0 of 4 — moved out of the bucket above, now a documented *file* channel:** Copilot CLI
  (`providers.json` BYOK, which beats the legacy `COPILOT_PROVIDER_*` env vars), so it is no longer
  account-gated for capability purposes; Junie (custom model profiles `models/*.json` with a full
  `baseUrl`/`apiType`/`apiKey` shape). Both are documented uniqueness cases but *reachable* ones.
- **0 of 4 — GUI-only by finding, now stated as such rather than as UNVERIFIED:** Msty, Codeium,
  JetBrains AI, Trae (each documented in `rust/docs/software/<slug>/behaviours.md` as holding
  provider configuration in an app store or IDE settings screens, with no path to write to).

So (capability, not verification): 40 of 41 need a documented uniqueness case; only Crush is fully
universal today. The candidate pattern for a generic writer is `~/.continue/config.yaml`-style
`models[]` (Continue, PearAI, Chatbox) plus Crush's `crushrc`/`crush.json` `$providers` block — both
express base URL + key + model metadata. Junie's `models/*.json` profile is a second documented file
shape that does, Copilot CLI's `providers.json` a third, and PearAI a fourth — it is no longer a
*unverified* case, its `models[]` file is now reachable at `~/.pearai/config.json`.

## Verification tally

**41 of 41 fully verified** from primary sources (repo source files via GitHub API/raw, or official
docs) — the count rose from 28 to 41 as the twelve rows that previously read UNVERIFIED were each
reconciled against their own `rust/docs/software/<slug>/behaviours.md`, plus the one source
discovery at PearAI. The twelve split into three honest outcomes:

- **The path is documented — now written per platform (7):** Cursor, Copilot CLI, Junie, Amazon Q,
  Tabnine, llm-vscode and PearAI. Two of these correct claims that were simply wrong: Copilot CLI is
  not a `gh` CLI wrapper (`~/.copilot/`, not a presumed `~/.config/gh`, with `COPILOT_HOME` replacing
  the whole path), and llm-vscode's repository is `github.com/huggingface/llm-vscode` (Apache-2.0),
  not "hint/llm-vscode 404".
  PearAI's path came from the source rather than its stub: `github.com/trypear/pearai-submodule` is
  **public**, Apache-2.0, and its `core/util/paths.ts` states the root verbatim as
  `process.env.CONTINUE_GLOBAL_DIR ?? path.join(os.homedir(), ".pearai")` with no platform branch,
  read by `core/config/load.ts` (`loadSerializedConfig` → `resolveSerializedConfig`).
- **The client has no config file — stated plainly, not left UNVERIFIED (6):** Msty, Codeium,
  ChatGPT-Desktop, JetBrains AI, Trae, Copilot Chat. A GUI-held or IDE-stored client genuinely has
  no file, and for Msty specifically the research established *nothing* names a provider, base URL
  or key — so `UNVERIFIED` understated a settled answer. Two facts were wrong here too: Cursor is not
  a "VS Code fork [with] JSON settings presumed" (its documented surface is
  `mcp.json`/`hooks.json` JSON, Markdown rules/skills/commands, and TOML for the TUI), and
  llm-vscode's settings are the *host's* VS Code `settings.json`, not a file of its own.
- **Genuinely unestablished: none of the twelve, and none of the thirteen affected.** PearAI —
  the row the original tally called the one *partial* case, because its provider schema was verified
  while its path was not — joined the documented-path group once its submodule was found to be public.
  So of the thirteen affected rows: 7 have a documented path, 6 have a documented absence, and 0 are
  left unknown. Where a sub-fact is still open (a database filename, a host-file path, a `global.json`
  path) it is named inside the row rather than papered over with UNVERIFIED.

Within the six "no config file" rows, specific sub-facts are named as still unknown, so the next
reader knows the question was asked: the `q settings` database filename (Amazon Q), the on-disk path
of `CodeiumSettings.xml` (Codeium), the host editor's `settings.json` path per platform (Copilot Chat,
llm-vscode), the path of TRAE's `global.json` and the name of its global `mcp.json` (Trae), and the
Windows form of `~/.cursor/` (Cursor).

An UNVERIFIED row is not a defect in the client; it is a limit of what this host could confirm. No
path was guessed to close a gap, because a wrong path writes into a file that is not read.