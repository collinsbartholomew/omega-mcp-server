# avante.nvim — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** avante.nvim is a Neovim plugin, not a CLI — it has no
process exit codes. This table therefore records (a) the HTTP statuses it consumes
when it makes its own HTTP calls, (b) the curl exit codes its HTTP wrapper maps,
(c) the Lua `error()` / exception statuses raised by its config and provider
resolution, and (d) the error-kind enum used by its Agent Client Protocol (ACP)
client. All rows are read from the plugin source.

## Status codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| HTTP 200 on `<endpoint>/models` | The OpenAI-compatible `/models` listing succeeded; body parsed into the model picker | Info | Use the returned model ids | avante.nvim `lua/avante/providers/openai.lua` (`response.status ~= 200` guard, main, verified 2026-12-13) |
| HTTP non-200 on `<endpoint>/models` | Listing failed (`Failed to fetch OpenAI-compatible models (HTTP %d): %s`); the plugin returns an empty list and logs an error | Error | Do not treat an empty model list as "no models exist" — the call failed | avante.nvim `lua/avante/providers/openai.lua` |
| HTTP 200 on Ollama `/models` (implicit) | Any non-200 raises `Failed to fetch Ollama models (HTTP %d): %s` | Error | Same as above for the Ollama provider | avante.nvim `lua/avante/providers/ollama.lua` (lines 62-64) |
| curl exit 0 with no `%{http_code}` | The response had no trailing status line — the wrapper rewrites exit to 1 and reports `Invalid HTTP response` | Error | Treat as a transport failure, not an HTTP status | avante.nvim `lua/avante/utils/curl.lua` (`finish()`: `invalid_response`) |
| curl exit N (non-zero), no callback | Message becomes the curl stderr if present, else `curl exited with code N`; raised as a Lua error when `on_error` is unset | Error | Retry/transport decision belongs to the caller's provider module | avante.nvim `lua/avante/utils/curl.lua` |
| curl exit 0 but body unparsable as JSON in `list_models` | `Failed to parse OpenAI-compatible model list response` (body is not a table or has no `data` array) | Error | Do not guess a model list | avante.nvim `lua/avante/providers/openai.lua` (lines 88-91) |
| `Failed to find provider: <name>` (Lua error) | `get_provider_config` was called with a name absent from `providers`/`acp_providers` | Error | Fall back to the configured default provider | avante.nvim `lua/avante/config.lua` (`M.get_provider_config`) |
| `Circular provider inheritance: <name>` (Lua error) | A `__inherited_from` chain loops back on itself | Error | Fix the provider table; no fallback is attempted | avante.nvim `lua/avante/providers/init.lua` (`resolve_config`) |
| `The configuration of provider "<name>" must set \`__inherited_from\`` (Lua error) | A custom provider key is not a known protocol name and names no parent | Error | Add `__inherited_from` (wiki: Custom-providers) | avante.nvim `lua/avante/providers/init.lua` |
| `Provider "<name>" does not support auth_type "<type>"` (Lua error) | `auth_type` must be `api_key` or `subscription`; `subscription` is only valid on the claude/openai/copilot protocols, and `api_key` is invalid on copilot | Error | Correct `auth_type`; resolution aborts before any request | avante.nvim `lua/avante/providers/init.lua` (`__index` metatable check) |
| `Requires key_name` (Lua error) | `avante.utils.environment.parse` called without a key name | Error | Internal invariant; implies a misconfigured provider | avante.nvim `lua/avante/utils/environment.lua` |
| `failed to get key: (error code<code>)\n<stdout>` | A `cmd:`-prefixed `api_key_name` command exited non-zero (only exit 0 is accepted) | Error (once) | The key is not cached; a login UI is offered instead | avante.nvim `lua/avante/utils/environment.lua` |
| ACP error kinds: `invalid_request`, `invalid_input`, `unsupported`, `not_found`, `session_not_found`, `cancelled`, `authentication`, `timeout`, `internal` | The ACP client's error taxonomy, returned through callbacks instead of raised | Error (kind-dependent) | Map to provider behaviour; `session_not_found` should start a new session | avante.nvim `lua/avante/libs/acp_client.lua` (`avante.acp.ACPError` alias, line 82) |
| `Timed out stopping ACP client` | An ACP client failed to stop inside the client's stop timeout (kind `timeout`) | Error | Force-kill the child process | avante.nvim `lua/avante/libs/acp_client.lua` |
| `Session is already loading` | `session/new` invoked twice on the same client (kind `invalid_request`) | Error | Await the in-flight load | avante.nvim `lua/avante/libs/acp_client.lua` |
| `session/new returned an invalid sessionId` | Agent returned no usable session id (kind `internal`) | Error | Retry or re-spawn the agent | avante.nvim `lua/avante/libs/acp_client.lua` |
| `ACP client stopped` (kind `cancelled`) | The client was stopped while an operation was in flight | Warning (normal during cancel) | Drop the operation | avante.nvim `lua/avante/libs/acp_client.lua` (line 344) |
| `:checkhealth avante` — `H.ok` / `H.warn` / `H.error` | Health-check results: missing nui.nvim is an error; missing icons plugin is a warning; removed `dressing` input provider is an error | Info/Warning/Error | Install/fix the named dependency | avante.nvim `lua/avante/health.lua` |
| Log level (default `vim.log.levels.WARN`) | `Utils.error`/`Utils.warn`/`Utils.info` map to `vim.log.levels.ERROR`/`WARN`/`INFO`; messages below the level are suppressed | Info | Silence diagnosis: raise `log_level` to ERROR or WARN per need | avante.nvim `lua/avante/config.lua` (`log_level` default) + `lua/avante/utils/init.lua` (`M.error/M.info/M.warn`) |

## Not established

- **The chat request path itself does not branch on HTTP status.** The provider
  modules for claude/openai/claude etc. build requests and stream responses; the
  only explicit `response.status` check in the whole plugin is the `/models`
  listing above (verified by grepping `lua/avante/providers/*.lua`,
  `lua/avante/llm.lua`, `lua/avante/api.lua` and `lua/avante/utils/*` on
  2026-12-13). How a provider's HTTP failure surfaces inside a chat turn is not
  documented in source comments or wiki text I could fetch — record as unverified.
- **Copilot provider (`providers/copilot.lua`) is a thin stub** — it only sets
  `tokenizer_id = "gpt-4o"`; the actual Copilot HTTP calls live in the closed
  subscription-auth module and were not inspected. No status rows are claimed for it.
- **No process exit codes exist** (plugin runs inside Neovim); none are invented here.