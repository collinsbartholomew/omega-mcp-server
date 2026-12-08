# 4. Clients: how each tool gets its models

Two ways a client can receive providers:

1. **Native config** — Omega writes the tool's own config file (best when the
   tool supports custom providers).
2. **Bridge / MCP** — Omega runs a local bridge and/or MCP server (needed when
   the tool only supports a specific API or only MCP).

## Matrix

| Client | Native custom providers? | Omega strategy | Config file(s) |
|---|---|---|---|
| Crush | yes | native rc allowlists + providers in `crushrc` | `~/.config/crush/crushrc`, `<provider>-models.rc` |
| Zed | yes (`language_models.openai_compatible`) | native settings | `~/.config/zed/settings.json` |
| Codex CLI | yes (`model_providers`) | native managed TOML block pointed at the bridge (Codex only speaks the Responses API) | `$CODEX_HOME/config.toml` (`~/.codex`, Windows `%USERPROFILE%\.codex`) |
| Goose | yes (`custom_providers/*.json`) | one declarative provider file per account | `~/.config/goose/custom_providers/<id>.json` (Windows `%APPDATA%\Block\goose\config\custom_providers`) |
| Hermes Agent | yes (`providers` dict) | native YAML + `.env` | `~/.hermes/config.yaml`, `~/.hermes/.env` |
| Antigravity App/IDE | **no** | **MCP only** | `~/.gemini/config/mcp_config.json` |
| Antigravity CLI | Gemini-compatible only | bridge Gemini surface + MCP | settings.json + env (`GOOGLE_GEMINI_BASE_URL`) |
| Any MCP client | — | bridge MCP server | client-specific |

Paths are per-OS: Antigravity uses `~/.gemini/...` (`%USERPROFILE%\.gemini` on
Windows); Zed uses `%APPDATA%\Zed\settings.json` on Windows.

## Writer commands

```sh
omega-auto-services write-rc          # Crush allowlists from state
omega-auto-services write-crushrc     # provider blocks in ~/.config/crush/crushrc
omega-auto-services write-zed
omega-auto-services write-codex   # model_providers + auth.command, via the bridge
omega-auto-services write-goose    # one declarative provider JSON per account
omega-auto-services write-hermes
omega-auto-services write-antigravity
```

All writers are **merge-only** (foreign settings preserved), write atomically at
0600 with a `.bak`, are idempotent, and honour `clients.<name>.only_if_installed`
(default `true`, so nothing is created for tools you do not have).

## What gets written

**Codex** (`config.toml`, inside a delimited block):

```toml
model_provider = "nvidia1"
model = "z-ai/glm-5.3-flash"
openai_base_url = "http://127.0.0.1:8091/v1"
approval_policy = "on-request"
sandbox_mode = "workspace-write"
# >>> omega managed providers (do not edit this block) >>>
[model_providers.nvidia1]
name = "NVIDIA 1"
base_url = "http://127.0.0.1:8091/v1"
wire_api = "responses"
model_catalog_url = "http://127.0.0.1:8091/v1/models"

[model_providers.nvidia1.auth]
command = "/usr/local/bin/omega-auto-services"
args = ["--provider", "nvidia1"]
# <<< omega managed providers <<<
```

Three properties matter here:

- **`wire_api = "responses"` only.** Codex removed its chat wire API, so the
  native NVIDIA/Token Harbor endpoints (chat completions) cannot be used
  directly; every provider points at the Omega bridge, which speaks Responses
  and rotates accounts per model. Enable `bridge.enabled` and set
  `bridge.auth_token`; the writer refuses to run without a token.
- **No key in the file.** `auth.command` is asked for the credential at
  runtime and it is the bridge token, never a provider key.
- **The model selection is at the top.** Codex reads `model`,
  `model_provider` and `openai_base_url` as root keys; below the first table
  heading they would silently belong to that table. `approval_policy` and
  `sandbox_mode` are only added when the file does not set them.

`clients.codex.chatgpt_accounts` additionally writes a `requires_openai_auth`
provider plus a `[profiles.<id>]` block for accounts logged in with
`codex login`. Set `clients.codex.base_url` to point Codex at a bridge that
runs elsewhere.

**Goose** (`custom_providers/<id>.json`, one file per account):

```json
{
  "name": "nvidia1",
  "engine": "openai",
  "display_name": "NVIDIA 1",
  "api_key_env": "NVIDIA_AGENT_1",
  "base_url": "https://integrate.api.nvidia.com/v1",
  "models": [{"name": "z-ai/glm-5.3-flash", "context_limit": 1048576}]
}
```

`api_key_env` names the variable, so the file holds no secret. The provider id
is the file name, and only files this writer created are ever removed, so a
hand-written provider in the same directory survives.

**Hermes** (`config.yaml` providers + `.env` credentials):

```yaml
providers:
  tokenharbor:
    api: https://tokenharbor.ai/v1
    api_key: ${TOKENHARBOR_AGENT_1}
    discover_models: false
    models: [deepseek-v4-flash:free, deepseek-v4.1-flash:free, mimo-v2.5:free, mimo-v2.6-flash:free]
```

`~/.hermes/.env` receives the literal values for every `${VAR}` referenced.

**Antigravity** (`mcp_config.json`):

```json
{"mcpServers": {"omega": {"command": "/path/to/omega-auto-services", "args": ["bridge", "mcp"]}}}
```

With `clients.antigravity.gemini_base_url` set, the CLI settings gain a
`customModelsConfig` whose entries are
`gemini-api://<bridge>/models/<family>/<model>`. For the CLI to use it:

```sh
export GOOGLE_GEMINI_BASE_URL=http://127.0.0.1:8091     # bridge URL
export GEMINI_API_KEY=<bridge auth token>               # the bridge token, not a Google key
agy models                                              # the bridge models appear
```

## Credential naming

Every account references a unique `<FAMILY>_AGENT_<N>` variable. Writers validate
this before writing; duplicates or malformed names are rejected. Client-facing
aliases (`NVIDIA_API_KEY[_N]`, `TOKENHARBOR_API_KEY[_N]`) exist for tools that
expect those names.
