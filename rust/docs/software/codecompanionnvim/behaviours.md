# codecompanion.nvim — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Config merge | `M.setup(args)` deep-copies args and does `vim.tbl_deep_extend("force", defaults, args)` — user config wins per key; setup aborts early if the config contains `constants` | Effective config = defaults overridden by user table; no file-based config layer | codecompanion.nvim `lua/codecompanion/config.lua` (`M.setup`) |
| Legacy migrations applied silently | `strategies` → `interactions` (merged over defaults); `buffer_sync_*` → `sync_*`; `chat.editor_context` → `interactions.shared.editor_context`; `context_management.trigger` → `context_management.compaction.trigger` — each warns once and migrates the value | Old configs keep working; the old key is nil'd after migration | codecompanion.nvim `lua/codecompanion/config.lua` |
| Env resolution order for `adapter.env` values | `cmd:<command>` (shell, cached per `{var, cwd}`), `file:<path>` (normalized; relative to cwd), plain name via `os.getenv`, a Lua function, a dotted schema path into the adapter (e.g. `api_key`), else the literal string. `cmd:` default timeout 5000 ms; the HTTP path passes `config.adapters.opts.cmd_timeout` (default 20 000 ms) | Key precedence is per-value-type, not a list; `cmd:` output is cached per working directory, so the same key in another project re-runs | codecompanion.nvim `lua/codecompanion/adapters/utils/init.lua` (`M.get_env_vars`, `run_cmd`), `lua/codecompanion/http.lua` (`prepare_adapter`) |
| `${var}` substitution | `set_env_vars` replaces `${name}` in URLs, headers, bodies and string-valued table entries from `adapter.env_replaced`; functions are called first | Adapter URLs carrying `${api_key}` are resolved per request | codecompanion.nvim `lua/codecompanion/adapters/utils/init.lua` (`replace_var`, `M.set_env_vars`) |
| 401/403 cache invalidation | On auth failure the adapter's `cmd:` cache entries are dropped (`clear_cached_cmds(adapter)`), so the next request re-runs the key command | Rotated credentials are picked up without restarting Neovim — only after an auth failure | codecompanion.nvim `lua/codecompanion/http.lua`, `lua/codecompanion/adapters/utils/init.lua` |
| Default request timeout | 120 000 ms (`opts.timeout or 120000` in the sync path; per-request `timeout` can override) | Requests above two minutes are cut with a curl exit, not an HTTP status | codecompanion.nvim `lua/codecompanion/http.lua` |
| Model cache | `adapters.http.opts.cache_models_for = 1800` seconds (30 min) | Adapter model lists are cached half an hour | codecompanion.nvim `lua/codecompanion/config.lua` |
| Streaming transport | Requests are spawned with `vim.system` and curl (`-sSL --dump-header <file> --request M`), body via `--data-binary @<file>` or stdin; SSE chunks are parsed line-wise by the caller's `stream` handler | Stream and non-stream are different code paths (`Client.resolve_method`), with different error shapes | codecompanion.nvim `lua/codecompanion/utils/curl.lua`, `lua/codecompanion/http.lua` |
| Error-in-stream detection | Only chunks starting with `{"error"` or `{"type": "error"` (leading whitespace allowed) are treated as errors mid-stream | A provider that emits errors in another JSON shape is invisible until the stream ends | codecompanion.nvim `lua/codecompanion/http.lua` |
| Temp-file hygiene | Request body, headers file and response file are written under a temp dir and deleted after the request (`delete_temp_files` with status `"error"`/`"success"`) | Failed requests still clean up; nothing persists for post-mortem | codecompanion.nvim `lua/codecompanion/http.lua` |
| Events | `RequestStarted`, `RequestStreaming`, `RequestFinished` autocmd/events fire unless `opts.silent`; a user-defined `opts.event` fires at completion with the final status | External tooling can hook these instead of polling | codecompanion.nvim `lua/codecompanion/http.lua` |
| HTTP adapter catalogue | Built-in adapters: anthropic, azure_openai, copilot, deepseek, gemini, gemini_legacy, huggingface, kimi, novita, mistral, n8n, ollama, openai, openai_legacy, openrouter, xai + web-search adapters duckduckgo, jina, markitdown, serply, tavily (last four hidden by default via `opts.hidden`) | A deployment that only understands a subset must map the adapter name, not the model | codecompanion.nvim `lua/codecompanion/config.lua` (`adapters.http`) |
| ACP adapter catalogue | acp adapters: auggie_cli, cagent, claude_code, cline_cli, codex, cursor_cli, copilot_acp, gemini_cli, goose, kilocode, kimi_cli, kiro, mistral_vibe, opencode (`opts.show_presets`, `opts.subagents`) | Same mapping concern for agent-style adapters | codecompanion.nvim `lua/codecompanion/config.lua` (`adapters.acp`) |
| Insecure/proxy | `adapters.http.opts.allow_insecure = false` and `adapters.http.opts.proxy = nil` are global switches applied to every request | TLS verification is off only when globally configured | codecompanion.nvim `lua/codecompanion/config.lua`, `lua/codecompanion/http.lua` |
| Copilot token exchange | Token fetched from `https://api.github.com/copilot_internal/v2/token` with `User-Agent: CodeCompanion.nvim`; cached until `expires_at` (unix seconds); concurrent fetches are serialized by a flag + `vim.wait` (5000 ms, 50 ms interval); token lookup order: `$CODECOMPANION_TOKEN_PATH`, `$XDG_CONFIG_HOME` (if a directory), `~/AppData/Local` on win32, else `~/.config`, then `github-copilot/hosts.json`, `apps.json`, then `auth.db` via sqlite3 | Reused until expiry; the endpoints map from the token response rewrites the adapter URL to `endpoints.api .. "/chat/completions"` | codecompanion.nvim `lua/codecompanion/adapters/http/copilot/token.lua` |
| Copilot env fallback | `GITHUB_TOKEN` is used only when `CODESPACES` is also set | Else the on-disk Copilot CLI credentials are the source | codecompanion.nvim `lua/codecompanion/adapters/http/copilot/token.lua` (`get_oauth_token`) |
| Header removal helper | `remove_header(headers, key, value)` drops one comma-separated header value and deletes the key when empty | Header surgery helper used by adapters | codecompanion.nvim `lua/codecompanion/adapters/utils/init.lua` |
| Body merge order | `Client.merge_body` uses `vim.tbl_deep_extend("keep", ...)`: handler-built parameters, messages, tools, structured output, then `adapter.body`, then `build_body` — earlier (leftmost) keys win | Adapter-level `body` overrides handler-built params; important when two layers set the same key | codecompanion.nvim `lua/codecompanion/http.lua` (`Client.merge_body`) |
| Deprecated config keys | `constants` is a hard error; deprecated keys are migrated with one-time warnings (see messages.md) | A config using old keys still boots; `constants` does not | codecompanion.nvim `lua/codecompanion/config.lua` |

## Not established

- **Retry/backoff and rate-limit handling** — none in the plugin (no Retry-After
  read, no 429 branch, no retry loop) as of 2026-12-13; not recorded rather than
  guessed.
- **Concurrency limits** — no declared semaphore/queue for in-flight requests in
  the files inspected.
- **Session/state persistence** — the chat buffer/session handling was not
  traced; nothing claimed.