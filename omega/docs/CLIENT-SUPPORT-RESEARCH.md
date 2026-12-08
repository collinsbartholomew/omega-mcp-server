# Client support research dossier (Codex CLI, Antigravity, Hermes CLI)

Research date: 2026-12-07. Method: official documentation only, fetched directly.
Two delegated research agents failed because the Token Harbor `:free` allowance on
their accounts was exhausted by earlier probing; their scope was covered here by
direct doc fetches instead. Sources are cited per section. Anything marked
"(verify)" was not directly stated by a primary source and must be confirmed
against a real client before the implementation relies on it.

---

## 1. OpenAI Codex CLI

Sources:
- https://tokenharbor.ai/docs/integrations/codex (vendor integration snippet)
- https://learn.chatgpt.com/docs/config-file/config-advanced.md (fetched markdown)
- https://learn.chatgpt.com/docs/config-file/config-sample.md (fetched markdown)
- https://raw.githubusercontent.com/openai/codex/main/docs/config.md (index)
- https://github.com/openai/codex (docs directory listing)

### Facts

- Config home: `CODEX_HOME` (default `~/.codex`; on Windows
  `%USERPROFILE%\.codex`). Token Harbor states the Codex VS Code extension shares
  the same file.
- Files: `config.toml` (user config), `auth.json` (file credential store) or OS
  keychain/keyring (`cli_auth_credentials_store = file|keyring|auto`),
  `history.jsonl`, `hooks.json`, logs under `$CODEX_HOME/log`.
- Profiles: since 0.134.0, `codex --profile <name>` overlays
  `$CODEX_HOME/<name>.config.toml` on top of `config.toml` (top-level keys, not
  `[profiles.x]`). The legacy `[profiles.*]` table and top-level `profile =`
  selector are retired.
- Project layer: `<repo>/.codex/config.toml` is read for trusted projects and
  cannot change credentials/providers (`model_provider`, `model_providers`,
  `openai_base_url`, `profiles`, `notify`, `otel` are ignored there).
- Custom providers:
  ```toml
  model = "deepseek-v4.1-flash:free"
  model_provider = "tokenharbor"

  [model_providers.tokenharbor]
  name = "Token Harbor"
  base_url = "https://tokenharbor.ai/v1"
  wire_api = "responses"
  env_key = "TOKENHARBOR_API_KEY"
  ```
  Root keys must precede tables. Provider fields: `name`, `base_url`,
  `wire_api`, `env_key`, `env_key_instructions`, `http_headers`,
  `env_http_headers`, `query_params`, `request_max_retries`,
  `stream_max_retries`, `stream_idle_timeout_ms`, `supports_websockets`,
  `supports_standalone_web_search`, `requires_openai_auth`,
  `experimental_bearer_token` (dev-only), `[model_providers.x.auth]` (command
  bearer-token helper), `[model_providers.x.gateway_oauth]` (OAuth gateway),
  `model_catalog_url`, `[model_providers.x.capabilities]`.
  Reserved ids: `openai`, `ollama`, `lmstudio`, `amazon-bedrock`,
  `amazon-bedrock-runtime`, `gcp`.
- Built-in OpenAI provider override without a new provider entry:
  `openai_base_url = "https://..."`.
- Reasoning/limits: `model_reasoning_effort` (`low|medium|high|xhigh|max` by
  model; `none`/`minimal` clamp), `plan_mode_reasoning_effort`,
  `model_reasoning_summary` (`auto|concise|detailed|none`), `model_verbosity`
  (Responses-only), `model_context_window`,
  `model_auto_compact_token_limit`, `model_post_turn_compact_threshold_percent`,
  `hide_agent_reasoning`, `show_raw_agent_reasoning`.
- MCP: `[mcp_servers.<name>]` with `command`/`args`/`env`/`env_vars`/`cwd`
  (stdio) or `url`/`bearer_token_env_var`/`http_headers`/`[mcp_servers.x.oauth]`
  (HTTP), plus `enabled_tools`/`disabled_tools`, timeouts, `required`.
- Updates: `check_for_update_on_startup` exists (client-managed).
- Auth to custom provider: `env_key` names an environment variable; the value is
  read from the environment, not stored in `config.toml`.

### Writer proposal

- Target: `$CODEX_HOME/config.toml` (`~/.codex` default, `CODEX_HOME` override,
  `%USERPROFILE%\.codex` on Windows) plus project-safe handling: never write
  provider keys into a repo `.codex/config.toml`.
- Write one `[model_providers.<family>]` per account family with
  `base_url`, `env_key = "<FAMILY>_AGENT_<n>"`, and `wire_api` chosen per family
  (`responses` for Token Harbor; `chat` for NVIDIA NIM - verify Codex accepts
  `chat`; if not, NVIDIA cannot be a Codex provider and must be documented as
  unsupported).
- Root `model = <default>` and `model_provider = <family>` only when the user
  enables `clients.codex.set_default`; otherwise only add providers and leave
  the user's current selection untouched (safer, matches "preserve foreign").
- Merge strategy: read the existing TOML, replace only the tables we own
  (`model_providers.<our ids>`), preserve everything else byte-meaningful;
  keep a `.bak`.
- Multi-account limitation: Codex has one `env_key` per provider; it cannot
  rotate across the five Token Harbor accounts the way the daemon does. Options:
  one provider per account (`tokenharbor1..5`, same models) and let the user
  pick, or one provider using the first healthy account. Needs a decision
  (see open questions).

---

## 2. Nous Research Hermes Agent CLI

Sources:
- https://hermes-agent.nousresearch.com/docs/user-guide/configuration
- https://hermes-agent.nousresearch.com/docs/user-guide/configuring-models
- https://hermes-agent.nousresearch.com/docs/integrations/providers
- https://hermes-agent.nousresearch.com/docs/user-guide/features/mcp
- https://tokenharbor.ai/docs/integrations/hermes (vendor snippet)
- https://github.com/NousResearch/hermes-agent

### Facts

- Home: `~/.hermes/` with `config.yaml` (settings), `.env` (secrets),
  `auth.json` (OAuth), `SOUL.md`, `memories/`, `skills/`, `sessions/`, `logs/`.
  Profiles are supported (`HERMES_HOME`, `-p <profile>`); Windows native and
  WSL2 are both documented.
- Precedence: CLI args > `config.yaml` > `.env` > built-in defaults. Secrets
  belong in `.env`; `hermes config set UPPER_SNAKE ...` writes to `.env`
  automatically, dotted paths go to `config.yaml`.
- Model config:
  ```yaml
  model:
    provider: openrouter          # provider id (built-in or custom)
    default: anthropic/claude-opus-4.7
    base_url: ''                  # optional endpoint override
    api_mode: chat_completions    # chat_completions | codex_responses | anthropic_messages
  ```
- Custom providers (modern, config v12):
  ```yaml
  providers:
    my-gateway:
      api: https://llm.internal.example.com/v1   # base URL (legacy name: base_url)
      api_key: ${MY_KEY}                          # or key_env: MY_KEY
      discover_models: false
      models:
        - my-finetune-v2
      extra_headers: { CF-Access-Client-Id: "..." }
      session_affinity_header: x-litellm-session-id
      capabilities: { openai_native_compaction: true }
  model:
    provider: my-gateway
    default: my-finetune-v2
  ```
  Per-provider `request_timeout_seconds`, `stale_timeout_seconds`, per-model
  overrides under `providers.<id>.models.<model>`; transport values
  `openai_chat`, `anthropic_messages`, `codex_responses` (verify exact id for
  responses for a custom endpoint).
- Native providers (API-key unless noted): Nous Portal (OAuth), OpenAI Codex
  (ChatGPT OAuth, imports `~/.codex/auth.json`), Anthropic (OAuth/API key),
  OpenRouter, Fireworks, Novita, AI Gateway, z.ai/GLM, Kimi, Arcee, GMI, Nebius,
  MiniMax, xAI, DashScope/Qwen, MiMo, Tencent, OpenCode Zen/Go, DeepSeek,
  Hugging Face, Gemini (`GOOGLE_API_KEY`/`GEMINI_API_KEY`), Vertex, OpenAI API
  (`OPENAI_API_KEY` + optional `OPENAI_BASE_URL`), Azure, AWS Bedrock,
  NVIDIA Build (`NVIDIA_API_KEY`, provider `nvidia`), LM Studio, Ollama Cloud,
  Custom Endpoint (`hermes model` -> "Custom endpoint", saved to `config.yaml`).
- MCP: `mcp_servers:` in `config.yaml`; stdio (`command`, `args`, `env`, `cwd`)
  or HTTP (`url`, `headers`, `auth: oauth`, oauth client fields); tool filters
  `tools.include` / `tools.exclude`; `${VAR}` substitution from `.env`.
- `hermes model` writes `model.provider` + `model.default` (plus
  `agent.reasoning_effort` after a step), `hermes config get/set/unset/check`,
  `hermes mcp add` and `hermes update` exist.
- Vendor guidance for Token Harbor: set `OPENAI_BASE_URL=https://tokenharbor.ai/v1`
  and `OPENAI_API_KEY=<key>`, open a new terminal, run `hermes model`, select
  `deepseek-v4.1-flash:free`.

### Writer proposal

- Target: `~/.hermes/config.yaml` (merge `providers.<family>` entries and
  optionally `model.provider/default`), plus keys written as `${VAR}`
  references with the actual value in `~/.hermes/.env` (0600). This follows
  Hermes' own secret model instead of embedding literals.
- One provider entry per family with the model list from the Crush allowlist
  (`discover_models: false`, explicit `models:` list) so Hermes shows exactly the
  curated set; `api` = family client base URL.
- Optionally register our Omega MCP server under `mcp_servers`.
- Multi-account: a single provider entry uses one `api_key`; for rotation,
  either write `providers.tokenharbor1..5` (same models) or rely on a single
  account. Decide with the user.

---

## 3. Google Antigravity (CLI `agy`, desktop App, IDE extensions)

Sources:
- https://antigravity.google/docs/settings/ (fetched HTML, 257 KB)
- https://antigravity.google/docs/mcp/
- https://antigravity.google/docs/models/
- https://antigravity.google/docs/cli/reference/
- https://antigravity.google/docs/agent-settings/
- https://antigravity.google/docs/overview/

### Facts

- CLI binary: `agy`. Persistent settings:
  `~/.gemini/antigravity-cli/settings.json` (sparse JSON: only non-default
  values are written). Related files: keybindings
  `~/.gemini/antigravity-cli/keybindings.json`, hooks
  `~/.gemini/config/hooks.json` (or `<workspace>/.agents/hooks.json`), plugins
  `~/.gemini/config/plugins/<plugin>/`, artifacts under `~/.gemini/antigravity/`.
- MCP: global `~/.gemini/config/mcp_config.json`; workspace
  `<workspace>/.agents/mcp_config.json`. Managed with `/mcp` or
  `agy mcp add|remove|...`. Schema is `{"mcpServers": {name: {...}}}` with
  `command`/`args`/`env`/`cwd` for stdio, `serverUrl` + `headers` for remote,
  optional `auth: {type: "google_credentials"}`, `oauth: {clientId, clientSecret}`,
  timeouts. OAuth tokens cached in `~/.gemini/antigravity/mcp_oauth_tokens.json`.
- Models: Gemini-only in the App/IDE (Gemini 4 Neon/Hydrogen/Carbon/Argon,
  Gemini 3.x, plus partner Claude models on paid plans). Thinking levels
  low/medium/high/xhigh (`--effort`, `/effort`, or `--model gemini-4-neon-xhigh`).
  Context up to 512K on Neon.
- CLI custom Gemini endpoint: `GOOGLE_GEMINI_BASE_URL` is honoured by the
  **CLI only**; `modelProvider: "gemini"` + `GEMINI_API_KEY` enable direct Gemini
  API calls; `customModelsConfig` adds models when that path is active, each
  entry `modelName: "gemini-api://<base_url>/models/<model>"` with a `label`.
  The desktop App has no custom endpoint URL.
- Settings keys include `model` (label chosen via `/model`), `modelProvider`,
  `customModelsConfig`, `gcp`, `agentMode`, `permissions`, `sandboxProxy`,
  `statusLine`, `title`, `trustedWorkspaces`, `useTerminalCursor`,
  `aiCredits`-related keys.
- CLI flags: `--model`, `--effort`, `--agent`, `--add-dir`, `-c/--continue`,
  `-p` (headless), `--json`/`--output-format`. `agy models` lists ids.
- Windows: CLI supported from v1.4.4+.

### Writer proposal (scope decision required)

- Immediately useful and safe: register MCP servers in
  `~/.gemini/config/mcp_config.json` (merge `mcpServers`, preserve foreign
  servers) - e.g. the Omega MCP server.
- Optional, only with a Gemini-compatible endpoint supplied by the user:
  write `modelProvider: "gemini"`, `GEMINI_API_KEY` handling, and
  `customModelsConfig` entries of the form
  `gemini-api://https://<host>/v1beta/models/<model>` (verify exact path shape
  Antigravity expects for a custom Gemini-compatible gateway), plus
  `GOOGLE_GEMINI_BASE_URL` guidance for the CLI.
- Impossible without a new gateway: using Token Harbor/NVIDIA OpenAI endpoints as
  Antigravity providers. This must be stated plainly in the docs.

---

## 4. Cross-client design implications

- One credential source, three translations: `env_key` (Codex),
  `${VAR}`+`.env` (Hermes), `GEMINI_API_KEY`/`customModelsConfig` (Antigravity).
  The daemon already owns account discovery; writers must never invent keys.
- Multi-account pools are daemon-only today. Codex/Hermes/Antigravity take one
  key per provider entry; the tool must either publish per-account entries or
  pick the first healthy account, and must document the loss of rotation.
- Curated model lists stay authoritative: Codex has no per-provider model list
  field (the model id is chosen globally), Hermes supports explicit `models:`,
  Antigravity uses its own picker plus `customModelsConfig`. Free-tier filtering
  therefore happens before writing, in the shared pipeline.
- Preserving foreign config is mandatory: all three formats (TOML/YAML/JSON) get
  a merge-only writer with a `.bak` and a strict validation pass before write.
- Live reload: writers run on daemon start, after each successful cycle, and on
  settings change; the settings `clients` section toggles each target.
- Verification needs the clients installed (none are installed on this host):
  `codex --version`/startup provider list, `hermes model` picker,
  `agy models` + `/mcp` panel.

## 5. Open questions (mirrored in EXPANDED-CONTEXT.md)

1. Antigravity scope (MCP-only vs Gemini-compatible gateway vs key management).
2. Register the Omega MCP server in all three?
3. Default model policy per client?
4. Codex `wire_api = "chat"` acceptance for NVIDIA; per-family vs per-account
   provider ids.
5. Hermes: modern `providers:` dict only, or legacy `custom_providers:` too?
6. Windows support level.
7. Literal keys in client configs vs `${VAR}` everywhere possible.
---

## 4a. Antigravity addendum (second research pass, primary docs)

Additional verified facts that change the plan:

- **Config roots are `~/.gemini/...` on every platform** (`%USERPROFILE%\.gemini`
  on Windows): CLI settings `~/.gemini/antigravity-cli/settings.json`,
  keybindings alongside, shared config `~/.gemini/config/{config.json,
  mcp_config.json,hooks.json,plugins/,skills/,rules/,projects/}`, App data
  `~/.gemini/antigravity`, IDE `~/.gemini/antigravity-ide`. Workspace overrides:
  `<workspace>/.agents/{mcp_config.json,hooks.json,plugins/,agents/}`.
- **MCP schema (exact):** root `mcpServers`; stdio `{command, args, env, cwd,
  disabled, enabledTools, disabledTools, timeoutSeconds}`; HTTP
  `{serverUrl | url, headers, authProviderType: "google_credentials",
  oauth:{clientId, clientSecret}, tools:{<tool>:{eager, background}}}`.
  Managed via `/mcp` or `agy mcp add|remove|list|enable|disable`.
- **CLI Gemini-compatible gateway (the path our bridge can use):**
  `modelProvider: "gemini"` + `GEMINI_API_KEY` + `GOOGLE_GEMINI_BASE_URL` and
  `customModelsConfig.customModels[]` entries whose `modelName` is
  `gemini-api://<base_url>/models/<model>`. `modelProvider` accepts only
  `"gemini"`; `GOOGLE_API_KEY` has no effect; `.env` files are not loaded.
- **Enterprise gateway env (official changelog):** `AGY_LLM_GATEWAY_*`
  (models allowlist, proxy URL, per-model `maxOutputTokens`,
  `supportsThoughtCirculation`), `admin_settings.json`, live `/v1beta/models`
  discovery, HTTPS-only for remote gateways. Our bridge should expose
  `/v1beta/models` and the Gemini generateContent routes to serve this path
  (Antigravity CLI), while the App/IDE use the MCP server for tools and remain
  on Google models.
- **ToS caution:** Antigravity's FAQ forbids repurposing the harness as a raw
  model proxy; using a Gemini-compatible endpoint or MCP tools from headless
  `agy -p` sits within the documented integration paths.
- Thinking levels: low/medium/high/xhigh (CLI `/effort`, `--effort`); context
  window not user-resizable; `/context` and `/compact` exist; auto-compact
  threshold can be overridden with `AGY_CLI_AUTO_COMPACT_OVERRIDE`.
