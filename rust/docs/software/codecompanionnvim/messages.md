# codecompanion.nvim — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

All strings are verbatim from the plugin source (Lua `%s`/`%d` placeholders shown
as-is).

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| HTTP ≥ 400 | `%d error: ` (format string with the status appended, e.g. `429 error: `) — `stderr` carries the raw response | The generic HTTP failure shape for both the sync and legacy request paths | Match on the numeric prefix, then the body | codecompanion.nvim `lua/codecompanion/http.lua` (`string.format([[%d error: ]], response.status)`) |
| Error inside a stream | `Request failed` with `stderr = <the chunk that matched {"error"…}>` | An error frame arrived on an otherwise-200 SSE stream | Treat as failure even though the HTTP status was fine | codecompanion.nvim `lua/codecompanion/http.lua` |
| Adapter setup refused | `Failed to setup adapter` / `stderr: "setup=false"` | The adapter's `setup` handler returned `false` | Fix the adapter's setup conditions | codecompanion.nvim `lua/codecompanion/http.lua` (`prepare_adapter`) |
| Adapter not found (extend) | `[adapters::http::extend] Adapter not found: %s` | `adapters.http.extend.<name>` named an unknown adapter | Correct the name | codecompanion.nvim `lua/codecompanion/adapters/http/init.lua` |
| curl transport error | `%s %s - curl error exit_code=%d signal=%d stderr=%s` (method, URL, exit code, signal, stderr) | Non-zero curl exit or kill signal | Distinguish from HTTP errors by `exit` | codecompanion.nvim `lua/codecompanion/utils/curl.lua` |
| curl start failure | `%s %s - could not start curl: %s` with `exit = -1` | `vim.system` could not spawn curl | Ensure curl exists | codecompanion.nvim `lua/codecompanion/utils/curl.lua` |
| cmd: env not executable | `[Adapters] Could not execute cmd: %s` | `vim.system` returned no process object for a `cmd:` env value | Check the command | codecompanion.nvim `lua/codecompanion/adapters/utils/init.lua` |
| cmd: env failed | `[Adapters] Command execution failed: %s` | The `cmd:` command exited non-zero | Fix the command; the value stays unresolved (nil) | codecompanion.nvim `lua/codecompanion/adapters/utils/init.lua` (`run_cmd`) |
| file: env missing | `[Adapters] Could not find file: %s` | `file:`-prefixed env value points at a nonexistent path (normalized, relative to cwd if not absolute) | Fix the path | codecompanion.nvim `lua/codecompanion/adapters/utils/init.lua` (`read_file`) |
| file: env unreadable | `[Adapters] Could not read file: %s` | The file exists but could not be read | Fix permissions | codecompanion.nvim `lua/codecompanion/adapters/utils/init.lua` |
| Enum validation | `must be one of <choice list>` (per schema key) | A value outside the schema's `choices` | Pick a listed value | codecompanion.nvim `lua/codecompanion/schema.lua` (`validate_type`) |
| Type validation | `Not a valid <type>` (per schema key) | Wrong Lua type for the field | Correct the type | codecompanion.nvim `lua/codecompanion/schema.lua` (`M.validate`) |
| Copilot: no OAuth token | `Copilot Adapter: No token found. Please refer to https://github.com/github/copilot.vim` | No GitHub OAuth token in `GITHUB_TOKEN`+`CODESPACES`, `github-copilot/hosts.json`, `apps.json`, or the `auth.db` SQLite token | Authenticate the Copilot CLI/extension first | codecompanion.nvim `lua/codecompanion/adapters/http/copilot/token.lua` (`M.init`) |
| Copilot: token read failure | `Copilot Adapter: Could not read token from %s: %s` | The hosts/apps JSON could not be read or decoded | Fix the file | codecompanion.nvim `lua/codecompanion/adapters/http/copilot/token.lua` |
| Copilot: sqlite requirement | `Copilot Adapter: sqlite3 is required to read tokens from the database` | Token only exists in `auth.db` and `sqlite3` is not executable | Install sqlite3 | codecompanion.nvim `lua/codecompanion/adapters/http/copilot/token.lua` |
| Copilot: exchange failure | `Copilot Adapter: Could not authorize your GitHub Copilot token: %s` | `https://api.github.com/copilot_internal/v2/token` failed | Re-auth; check network | codecompanion.nvim `lua/codecompanion/adapters/http/copilot/token.lua` |
| Copilot: decode failure | `Copilot Adapter: Could not decode token response: %s` | The token endpoint's body was not JSON | Inspect the response (proxy interference) | codecompanion.nvim `lua/codecompanion/adapters/http/copilot/token.lua` |
| Config guard | `Your config table cannot have the field \`constants\`` (vim.notify, ERROR level, title `CodeCompanion`) — `setup()` returns immediately | `constants` is reserved by the plugin | Remove the field | codecompanion.nvim `lua/codecompanion/config.lua` (`M.setup`) |
| Deprecation (tool opts) | `[CodeCompanion] The \`%s\` tool option is deprecated. Use \`%s\` instead.` (pairs: `allowed_in_yolo_mode`→`protect`, `judge_in_yolo_mode`→`judge`) | Legacy per-tool yolo options; values are migrated automatically (`opts.protect = not opts.allowed_in_yolo_mode`) | Rename the keys | codecompanion.nvim `lua/codecompanion/config.lua` (`migrate_yolo_tool_opts`) |
| Deprecation (buffer sync) | `[CodeCompanion] \`buffer_%s\` is deprecated. Use \`%s\` instead.` (`buffer_sync_all`→`sync_all`, `buffer_sync_diff`→`sync_diff`) | Renamed keymaps/icons; value copied to the new key if unset | Rename | codecompanion.nvim `lua/codecompanion/config.lua` |
| Deprecation (context mgmt) | `[CodeCompanion] \`context_management.trigger\` is deprecated. Use \`context_management.compaction.trigger\` instead.` | Moved key; value migrated | Rename | codecompanion.nvim `lua/codecompanion/config.lua` |

## Not established

- **Provider-side message text** (Anthropic/OpenAI/Gemini error bodies) is passed
  through as `stderr` and rendered by the UI; the plugin does not rewrite those
  strings, so none are claimed here.
- **Slash-command/chat-UI user-facing strings** live in `lua/codecompanion/ui` and
  the interactions modules; only config- and HTTP-path strings were extracted.