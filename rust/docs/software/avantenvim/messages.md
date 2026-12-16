# avante.nvim — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

All strings below are verbatim from the plugin source (format placeholders shown
as `%s`/`%d` exactly as the code writes them).

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Missing API key | `<provider>: API key is not set, please set it in your environment variable or config file` | The selected provider has no key in env or config (only when `env.require_api_key` is true) | Set the key or switch provider; the plugin also offers the login UI | avante.nvim `lua/avante/providers/openai.lua` (line 63) |
| Missing endpoint | `OpenAI-compatible provider requires endpoint configuration` | `providers.<name>.endpoint` is empty when listing models | Set `endpoint` (defaults exist for built-ins) | avante.nvim `lua/avante/providers/openai.lua` (line 52) |
| Model list HTTP failure | `Failed to fetch OpenAI-compatible models (HTTP %d): %s` | `/models` returned non-200 | Don't read the empty list as authoritative | avante.nvim `lua/avante/providers/openai.lua` |
| Model list HTTP failure (Ollama) | `Failed to fetch Ollama models (HTTP %d): %s` | Same, Ollama flavour | Same | avante.nvim `lua/avante/providers/ollama.lua` (line 63) |
| Model list parse failure | `Failed to parse OpenAI-compatible model list response` | Body was not `{data=[...]}` | Check the endpoint is OpenAI-compatible | avante.nvim `lua/avante/providers/openai.lua` (line 90) |
| cmd: key failure | `failed to get key: (error code%d)\n%s` | `api_key_name = "cmd:..."` exited non-zero (only 0 accepted); shown once, title `Avante` | Fix the command; the key is not cached | avante.nvim `lua/avante/utils/environment.lua` |
| Login UI failure | `Failed to set <VAR>. Avante won't work as expected` (once) | User dismissed the key input and the env var is still unset | Re-run the login prompt (`AvanteRequestLogin`) | avante.nvim `lua/avante/providers/init.lua` (line 199) |
| curl transport, no stderr | `Invalid HTTP response` | curl exited 0 but emitted no `%{http_code}` line | Treat as transport error, retry | avante.nvim `lua/avante/utils/curl.lua` |
| curl transport | `curl exited with code <exit>` | Non-zero curl exit with empty stderr | Retry/transport | avante.nvim `lua/avante/utils/curl.lua` |
| curl input guard | `curl request values must not contain NUL, CR or LF` | URL/auth/proxy contained a forbidden byte | Sanitize header/URL values | avante.nvim `lua/avante/utils/curl.lua` |
| curl header guard | `curl header names and values must not contain NUL, CR or LF` | A header name/value contained a forbidden byte | Sanitize; note `_` in names is rewritten to `-` | avante.nvim `lua/avante/utils/curl.lua` |
| Deprecation (rag host) | `[DEPRECATED] \`rag_service.<key>\` is deprecated. Please remove it from your config.` (key ∈ `host_mount`, `image`, `docker_extra_args`) | Legacy RAG options still set | Remove the key | avante.nvim `lua/avante/config.lua` (`warn_deprecated_rag_options`) |
| Deprecation (windows.wrap) | `[DEPRECATED] \`windows.wrap\` is deprecated. Please remove it from your config. Avante sets wrap by default for the 'Avante' filetype. To disable it, add 'vim.wo.wrap=false' in after/ftplugin/Avante.lua` | Legacy `windows.wrap` key | Remove it | avante.nvim `lua/avante/config.lua` (`warn_deprecated_windows_wrap`) |
| Deprecation (web search providers) | `[DEPRECATED] \`web_search_engine.providers\` is no longer supported. Add your custom search engines to \`custom_tools\` instead; see \|avante-custom-tools\| or <migration_url>.` | Old web-search config surface | Migrate to custom_tools | avante.nvim `lua/avante/config.lua` (setup) |
| Deprecation (web search provider) | `[DEPRECATED]\`web_search_engine.provider' is no longer supported. Configure your favorite search engine via the tools API see <migration_url>.` (when provider ≠ `tavily`) | Same | Same | avante.nvim `lua/avante/config.lua` (setup) |
| Deprecation (top-level provider keys) | `[DEPRECATED] The configuration of \`<key>\` should be placed in \`providers.<key>\`. For detailed migration instructions, please visit: <migration_url>` | A provider table was configured at the top level | Move under `providers.<key>`; values are also copied into `extra_request_body` | avante.nvim `lua/avante/config.lua` (setup) |
| Deprecation (extra_request_body) | `[DEPRECATED] The configuration of \`<key>.<k_>\` should be placed in \`providers.<key>.extra_request_body.<k_>\`; for detailed migration instructions, please visit: <migration_url>` | Same, for extra-request-body keys | Move under the provider | avante.nvim `lua/avante/config.lua` (setup) |
| Scoping error | `` `disable_tools` is provider-scoped, not globally scoped. Therefore, you cannot set `disable_tools` at the top level. It should be set under a provider, for example: `openai.disable_tools = true` `` | `disable_tools` set globally | Move it under a provider | avante.nvim `lua/avante/config.lua` (setup) |
| Type error | `` `disabled_tools` must be a list, not a boolean. Please change it to `disabled_tools = { "tool1", "tool2" }`. Note the difference between `disabled_tools` and `disable_tools`. `` | `disabled_tools` was a boolean | Use a list | avante.nvim `lua/avante/config.lua` (setup) |
| State file empty | `Last used model file is empty: <path>` | `stdpath("state")/avante/config.json` existed but was empty; the file is deleted so the warning fires once | Nothing (self-healing) | avante.nvim `lua/avante/config.lua` (`get_last_used_model`) |
| State file corrupt | `Invalid or corrupt JSON in last used model file: <path>` | JSON decode failed or shape wrong; the file is renamed to `<path>.bad` (kept for inspection) and defaults are used | Inspect the `.bad` file | avante.nvim `lua/avante/config.lua` |
| State file stale provider | `Provider <name> is no longer a valid provider, falling back to default configuration` | Saved `last_provider` no longer exists; the state file is removed | Nothing (falls back) | avante.nvim `lua/avante/config.lua` |
| State write failure | `Could not write to <path>` | The last-used-model file could not be written | Check permissions on the state dir | avante.nvim `lua/avante/config.lua` (`save_last_model`) |
| Suggestion without provider | `Auto suggestions require an API provider. Set auto_suggestions_acp_provider to a configured API provider, e.g. "ollama", when using ACP.` (once) | Suggestions requested while the current provider is an ACP agent | Set `auto_suggestions_acp_provider` or disable suggestions | avante.nvim `lua/avante/suggestion.lua` (line 165) |
| Malformed suggestion | `Provider returned malformed or invalid suggestion data` (once) | Suggestion decode failed | Retry; check the suggestion provider | avante.nvim `lua/avante/suggestion.lua` (line 94) |
| Suggestion decode | `Error while decoding suggestions: <response>` (once) | Full-response decode failed | Retry | avante.nvim `lua/avante/suggestion.lua` (line 142) |
| Suggestion failure | `Error while suggesting: <err>` (once) | The suggestion call itself failed | Retry | avante.nvim `lua/avante/suggestion.lua` (line 265) |
| Binary upload | `Not sending binary unsupported file: <path> (see \`:h avante-upload\`)` (once) | Selected file is binary with no image support | Convert or drop the file | avante.nvim `lua/avante/llm.lua` (line 348) |
| File read | `error reading file: <error>` | A selected file could not be read | Fix the file/path | avante.nvim `lua/avante/llm.lua` (line 367) |
| Todos | `generate todos failed: <err>` | Generating the todo list failed | Retry the request | avante.nvim `lua/avante/llm.lua` (line 169) |
| Sidebar | `Avante sidebar not found` | The sidebar window is gone | Re-open the sidebar | avante.nvim `lua/avante/llm.lua` (line 921) |
| RAG not ready | `Rag Service is not ready, giving up` | The RAG service never became ready | Start the RAG service (docker/native) | avante.nvim `lua/avante/rag_service.lua` (line 91) |
| RAG container/process | `container %s failed to start, exit code: %d` / `service %s failed to start, exit code: %d` | Docker or native RAG launch failed | Check docker/runner; note the launch timeout constant | avante.nvim `lua/avante/rag_service.lua` (lines 233, 272) |
| ACP internal | `ACP client implementation is missing method: <method>` / `...returned an invalid result: <method>` / `...did not return an operation ID: <method>` | The ACP bridge failed an internal invariant | Re-spawn the agent | avante.nvim `lua/avante/libs/acp_client.lua` (lines 379-397) |
| ACP unrecognised error | string is `tostring(err)` with a leading `file:line:` prefix stripped | Any Lua error inside an ACP operation (kind `internal`) | Read the stripped message | avante.nvim `lua/avante/libs/acp_client.lua` (`operation_error`) |
| Copilot auth hint | `Authenticate to Copilot with :Avante copilot login` (health, Info) | Current provider is copilot | Run the login command | avante.nvim `lua/avante/health.lua` |
| Icons | `No icons plugin found (nvim-web-devicons or mini.icons). Icons will not be displayed` | Optional dependency missing (health, Warning) | Install an icons plugin (cosmetic) | avante.nvim `lua/avante/health.lua` |
| Input provider removed | `The 'dressing' input provider has been removed. Set input.provider to 'native' or 'snacks' in your config.` | `input.provider = "dressing"` | Switch to native/snacks | avante.nvim `lua/avante/health.lua` |
| Input provider missing | `Input provider is set to 'snacks' but snacks.nvim is not installed` | snacks selected but absent | Install snacks.nvim | avante.nvim `lua/avante/health.lua` |

## Not established

- **No verbatim catalogue for provider HTTP failures inside a chat turn.** The
  claude/openai/etc. provider modules forward whatever the upstream returns; no
  mapping table of upstream status → plugin message was found in source (only the
  `/models` listing has one). Any claim about e.g. "429 → …" would be invented.
- **`vscode-shim`/`TestClient` messages** are test doubles, not product strings;
  not listed.