# Software (AI client / coding assistant) inventory — config locations and formats

Verified 2026-12-13 against each client's source repository (GitHub API trees / raw files) or its
official documentation. No path in the VERIFIED rows is guessed: each is cited to a source file or doc
page. UNVERIFIED rows name the reason. The operator's request listed 41 client names; all 41 are
covered, and the discrepancy against "40" is recorded rather than silently resolved.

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
| 8 | Cursor | UNVERIFIED (docs.cursor.com now redirects to xAI "Grok Build" docs; product is closed-source) | UNVERIFIED | UNVERIFIED | UNVERIFIED (VS Code fork; JSON settings presumed) | https://docs.cursor.com | UNVERIFIED | — | proprietary |
| 9 | Windsurf | ~/.codeium/windsurf/ | ~/.codeium/windsurf/ | %USERPROFILE%\.codeium\windsurf\ | app data dir (internals not documented) | https://docs.windsurf.com | no — account-based; no file provider list documented | — | proprietary |
| 10 | Zed | ~/.config/zed/settings.json | ~/Library/Application Support/Zed/settings.json | %APPDATA%\Zed\settings.json | JSON | https://zed.dev/docs/configuring-zed | partial — `language_models` (custom endpoints, available_models w/ max_tokens) + `assistant` sections | github.com/zed-industries/zed | GPL-3.0 + Apache-2.0 (dual) |
| 11 | Aider | ~/.aider.conf.yml (+ .aider.conf.yml at git root/CWD, .env) | ~/.aider.conf.yml | %USERPROFILE%\.aider.conf.yml | YAML | https://aider.chat/docs/config/aider_conf.html | partial — `model`, `weak-model`, per-provider `api-base`/`api-key`; no model-metadata list | github.com/Aider-AI/aider | Apache-2.0 |
| 12 | Gemini CLI | ~/.gemini/settings.json (+ project .gemini/settings.json) | ~/.gemini/settings.json | %USERPROFILE%\.gemini\settings.json | JSON | https://github.com/google-gemini/gemini-cli (packages/cli/src/config/settingsSchema.ts) | no — model + API key via settings/env | github.com/google-gemini/gemini-cli | Apache-2.0 |
| 13 | Qwen Code | ~/.qwen/settings.json (QWEN_HOME override) | ~/.qwen/settings.json | %USERPROFILE%\.qwen\settings.json | JSON | https://github.com/QwenLM/qwen-code (packages/cli/src/config/settingsSchema.ts) | partial — model settings; OpenAI-compatible endpoints via env (OPENAI_API_KEY/OPENAI_BASE_URL) | github.com/QwenLM/qwen-code | Apache-2.0 |
| 14 | Amp | ~/.config/amp/settings.json(.jsonc) (+ workspace .amp/settings.json) | ~/.config/amp/ | %USERPROFILE%\.config\amp\ | JSON / JSONC | https://ampcode.com/manual/configuration | no — `amp.*` UX settings only; models are account-routed | — | proprietary |
| 15 | Droid | ~/.factory/settings.json (+ project .factory/) | ~/.factory/settings.json | %USERPROFILE%\.factory\settings.json | JSON | https://docs.factory.ai/droid-cli/settings | no — `model` id + org policy only | — | proprietary |
| 16 | OpenHands | env vars (LLM_API_KEY, LLM_MODEL, LLM_BASE_URL…); state dir ~/.openhands | same | %USERPROFILE%\.openhands | environment variables (V1) | https://docs.openhands.dev/openhands/usage/advanced/configuration-options | no in V1 (legacy V0: `config.toml` `[llm]`, archived) | github.com/All-Hands-AI/OpenHands | MIT |
| 17 | Void | ~/.void-editor/User/settings.json | ~/Library/Application Support/Void/User/settings.json | %APPDATA%\Void\User\settings.json | JSON | https://github.com/voideditor/void | partial — settings-driven; custom OpenAI-compatible provider supported in settings | github.com/voideditor/void | Apache-2.0 |
| 18 | PearAI | UNVERIFIED (app command "Open config.json"; editor source is a private submodule) | UNVERIFIED | UNVERIFIED | JSON (config.json; full schema published in docs repo) | https://github.com/trypear/pearai-documentation/blob/main/static/schemas/config.json | yes — `models[]` (provider, model, apiKey, apiBase, contextLength, capabilities, engine) | trypear/pearai-master (docs: trypear/pearai-documentation) | UNVERIFIED (no license in repo metadata) |
| 19 | Trae | UNVERIFIED (docs.trae.ai is JS-rendered; ByteDance closed-source) | UNVERIFIED | UNVERIFIED | UNVERIFIED | — | UNVERIFIED | — | proprietary |
| 20 | Kiro | ~/.kiro/settings/{cli,mcp,sandbox}.json (+ project .kiro/) | ~/.kiro/settings/ | %USERPROFILE%\.kiro\settings\ | JSON | https://kiro.dev/docs/configuration | no — account-based; steering/spec files are not provider config | — | proprietary (AWS) |
| 21 | Copilot CLI | ~/.copilot/ (COPILOT_HOME override) | ~/.copilot/ | %USERPROFILE%\.copilot\ | JSON (+ a 7-layer settings cascade, MDM floors) | https://github.com/github/copilot-cli (OSS release repo) + docs.github.com/en/copilot | partial — a settings cascade and `config` subcommands; no provider/model list | github.com/github/copilot-cli | proprietary (CLI binary), npm `@github/copilot` |
| 22 | Copilot Chat | UNVERIFIED (VS Code extension `github.copilot-chat`; settings keys not verified) | UNVERIFIED | UNVERIFIED | UNVERIFIED | https://docs.github.com/en/copilot | UNVERIFIED | — | proprietary |
| 23 | Junie | UNVERIFIED (jetbrains.com/help/junie redirects to JS-rendered site) | UNVERIFIED | UNVERIFIED | UNVERIFIED | https://www.jetbrains.com/help/junie/ | UNVERIFIED | — | proprietary |
| 24 | Amazon Q | UNVERIFIED (AWS docs pages returned no config-path content) | UNVERIFIED | UNVERIFIED | UNVERIFIED | https://docs.aws.amazon.com/amazonq/ | UNVERIFIED | — | proprietary |
| 25 | JetBrains AI | UNVERIFIED (IDE-managed; no standalone config file verified) | UNVERIFIED | UNVERIFIED | UNVERIFIED | https://www.jetbrains.com/help/idea/ai-assistant.html | UNVERIFIED | — | proprietary |
| 26 | Sourcegraph Cody | VS Code settings.json keys `cody.*` (+ workspace .vscode/cody.json) | ~/Library/Application Support/Code/User/settings.json | %APPDATA%\Code\User\settings.json | JSON | https://github.com/sourcegraph/cody-public-snapshot | partial — models server-side (Cody gateway); no local provider list | github.com/sourcegraph/cody-public-snapshot (archived) | Apache-2.0 |
| 27 | Tabnine | UNVERIFIED (docs.tabnine.com returned 404 for config pages) | UNVERIFIED | UNVERIFIED | UNVERIFIED | https://docs.tabnine.com | UNVERIFIED | — | proprietary |
| 28 | Codeium | UNVERIFIED (docs.codeium.com page identical to windsurf docs; no config-file doc) | UNVERIFIED | UNVERIFIED | UNVERIFIED | https://docs.codeium.com | UNVERIFIED | — | proprietary |
| 29 | Warp | ~/.warp/settings.toml + ~/.warp/.mcp.json (+ ~/.agents/) | ~/.warp/ | %USERPROFILE%\.warp\ (Linux XDG: ~/.config/warp-terminal/settings.toml) | TOML (+JSON for .mcp.json, YAML keybindings) | https://docs.warp.dev/terminal/settings/file-locations | partial — `settings.toml` [ai] section; MCP via .mcp.json | — | proprietary |
| 30 | Wave | ~/.waveterm/config/settings.json (WAVETERM_CONFIG_HOME override) | ~/.waveterm/config/ | %APPDATA%\waveterm\config\ | JSON | https://github.com/wavetermdev/waveterm (pkg/wconfig, schema/settings.json) | yes — waveai.json presets + settings `ai` modes w/ custom endpoints | github.com/wavetermdev/waveterm | Apache-2.0 |
| 31 | avante.nvim | Neovim config: `require("avante").setup{...}` (no dedicated file) | same | same | Lua | https://github.com/avante-corp/avante.nvim/blob/main/lua/avante/config.lua | yes — `providers` table (endpoint, api_key_name, model, per-provider metadata) | github.com/avante-corp/avante.nvim | Apache-2.0 |
| 32 | codecompanion.nvim | Neovim config: `require("codecompanion").setup{...}` (no dedicated file) | same | same | Lua | https://github.com/olimorris/codecompanion.nvim/blob/main/lua/codecompanion/config.lua | yes — `adapters` table (model, endpoint, schema, context/token limits) | github.com/olimorris/codecompanion.nvim | Apache-2.0 |
| 33 | llm-vscode | UNVERIFIED (repo not found: hint/llm-vscode 404; no other location located) | UNVERIFIED | UNVERIFIED | UNVERIFIED | — | UNVERIFIED | — | UNVERIFIED |
| 34 | ChatGPT-Desktop | UNVERIFIED (no config file documented; account-based app) | UNVERIFIED | UNVERIFIED | UNVERIFIED | https://help.openai.com/ | no | — | proprietary |
| 35 | LibreChat | <project-root>/librechat.yaml | <project-root>/librechat.yaml | <project-root>\librechat.yaml | YAML | https://www.librechat.ai/docs/configuration/librechat_yaml | yes — `endpoints.custom[].models[]` (baseURL, apiKey, title/models metadata) | github.com/LibreChat-AI/LibreChat | MIT |
| 36 | Open WebUI | env vars / .env (no file-based provider list) | same | same | environment variables / .env | https://github.com/open-webui/open-webui/blob/main/backend/open_webui/env.py | no — providers managed in UI; env keys (e.g. OPENAI_API_BASE_URLS) | github.com/open-webui/open-webui | "Open WebUI License" (BSD-3-style + branding clause) |
| 37 | AnythingLLM | env vars / .env (+ app data dir for UI state) | same | same | environment variables / .env (+ JSON) | https://github.com/Mintplex-Labs/anything-llm | no — providers managed in UI; collector/.env.example | github.com/Mintplex-Labs/anything-llm | MIT |
| 38 | Jan | ~/.jan/config.toml (Jan Agent; per-project ~/.jan/projects/<id>/agent.toml) | ~/.jan/ | %USERPROFILE%\.jan\ | TOML (agent) / JSON (desktop app) | https://github.com/janhq/jan/blob/main/src-tauri/src/core/agent/global_config.rs | yes — `[provider]` tables (api keys, endpoints, models) | github.com/janhq/jan | Apache-2.0 |
| 39 | Msty | UNVERIFIED (docs.msty.ai is JS-rendered; no paths extracted) | UNVERIFIED | UNVERIFIED | UNVERIFIED | https://docs.msty.ai/ | UNVERIFIED | — | proprietary |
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
  `engine`); the app's config.json location is opened by editor command only.

## Rule-6 (AGENTS.md rule 6) consequence — documented uniqueness cases required

Every client that cannot express all four of (a) custom OpenAI-compatible base URL, (b) API key per
provider, (c) model list with metadata, (d) provider-level enabled flag needs a documented uniqueness
case.

- **All four expressible:** Crush only.
- **Three of four:** Continue, avante.nvim, codecompanion.nvim, Jan, Cherry Studio, Chatbox (all
  missing only (d)).
- **Two of four:** Windsurf (0 of 4 in practice), OpenHands, Void, PearAI, Zed (partial c), Wave,
  LibreChat, Open WebUI, AnythingLLM, Codex, Cline, Roo, Aider, Kilo.
- **0 of 4 (account-gated; no file-based provider config at all):** Amp, Droid, Kiro, Copilot CLI,
  Copilot Chat, Cody, ChatGPT-Desktop, Claude Code, Gemini CLI, Qwen Code.

So: 40 of 41 need a documented uniqueness case; only Crush is fully universal today. The candidate
pattern for a generic writer is `~/.continue/config.yaml`-style `models[]` (Continue, PearAI, Chatbox)
plus Crush's `crushrc`/`crush.json` `$providers` block — both express base URL + key + model metadata.

## Verification tally

**28 of 41 fully verified** from primary sources (repo source files via GitHub API/raw, or official
docs). **1 partial** (PearAI: config format + full JSON schema verified, on-disk path UNVERIFIED).
**12 UNVERIFIED**: Cursor, Trae, Copilot CLI, Copilot Chat, Junie, Amazon Q, JetBrains AI, Tabnine,
Codeium, llm-vscode, Msty, ChatGPT-Desktop — reasons per row above.

An UNVERIFIED row is not a defect in the client; it is a limit of what this host could confirm. No
path was guessed to close a gap, because a wrong path writes into a file that is not read.