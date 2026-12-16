# codecompanion.nvim — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** codecompanion.nvim is a Neovim plugin (no CLI exit codes).
This table records the HTTP statuses its HTTP client consumes, the curl exit codes
it maps, the request-state machine it exposes, and its config/schema validation
statuses. All rows are read from the plugin source.

## Status codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| HTTP < 400 | Request accepted (stream or full body) | Info | Continue | codecompanion.nvim `lua/codecompanion/http.lua` (`if response and response.status >= 400`) |
| HTTP 400–599 | The client's generic failure bucket: `err = { message = string.format([[%d error: ]], response.status), stderr = response, status = response.status }`, response discarded | Error | Read `err.status` for the code; the body is in `err.stderr` | codecompanion.nvim `lua/codecompanion/http.lua` (request_sync path, line ~360) |
| HTTP 401 or 403 | `is_auth_failure(status)` is true → the adapter's cached `cmd:` env values are cleared (`clear_cached_cmds(adapter)`) before the error is returned | Error | Re-authenticate; expect the next request to re-run `cmd:` key commands | codecompanion.nvim `lua/codecompanion/http.lua` (`is_auth_failure`, lines 88-90; calls at 357 and 440) |
| HTTP 429 | Falls in the generic ≥400 bucket (no special-casing, no Retry-After consumption) | Error | Caller must implement its own limit handling; the plugin does not wait out a limit | codecompanion.nvim `lua/codecompanion/http.lua` (no 429 branch exists; verified 2026-12-13) |
| Content-Type not `text/event-stream` on a stream request | Treated as an error before any decoding (`resp.StatusCode != http.StatusOK \|\| !strings.HasPrefix(ct, "text/event-stream")`-style guard exists per provider backend) | Error | Check the endpoint is a streaming endpoint | codecompanion.nvim `lua/codecompanion/http.lua` (`build_curl_args` stream handling) |
| Stream chunk matching `^%s*{"error"` or `^%s*{"type"%s*:%s*"error"` | `stream_error_body` is captured; the final callback receives `{ message = "Request failed", stderr = stream_error_body }` and `opts.status = "error"` | Error | An error emitted inside a "successful" SSE stream is still a failure — do not trust stream completion alone | codecompanion.nvim `lua/codecompanion/http.lua` (stream handler, lines ~475-480, 444-447) |
| Request states | `"pending" \| "streaming" \| "success" \| "error" \| "cancelled"` (the `opts.status` field fireable to autocmds/events) | Info | Poll these states instead of guessing from output | codecompanion.nvim `lua/codecompanion/http.lua` (line 218) |
| curl exit ≠ 0 or signal ≠ 0 | `message = fmt("%s %s - curl error exit_code=%d signal=%d stderr=%s", method, url, code, signal, stderr)`; returns `{ message, stderr, exit }` | Error | Transport failure — distinct from any HTTP status | codecompanion.nvim `lua/codecompanion/utils/curl.lua` (`build_response`) |
| curl spawn failure | `message = fmt("%s %s - could not start curl: %s", method, url, process)` with `exit = -1` | Error | curl binary missing; fix the environment | codecompanion.nvim `lua/codecompanion/utils/curl.lua` (`spawn`) |
| Status parsed from headers | Status is read from the `--dump-header` file (`^HTTP/%S+%s+(%d+)`), defaulting to 0 if no status line is found | Info | status 0 with exit 0 means the headers file was unreadable | codecompanion.nvim `lua/codecompanion/utils/curl.lua` (`read_headers`) |
| Schema type mismatch | `M.validate` returns a per-key error table: enum → `must be one of <choices>`; otherwise `Not a valid <type>` | Error | Reject the adapter config rather than sending a malformed request | codecompanion.nvim `lua/codecompanion/schema.lua` (`validate_type`, `M.validate`) |
| Unknown schema param type | Lua `error(string.format("Unknown param type '%s'", ptype))` | Error | Adapter bug — the type must be string/number/integer/boolean/enum/list/map | codecompanion.nvim `lua/codecompanion/schema.lua` |
| Adapter setup refused | `Failed to setup adapter` with `stderr = "setup=false"` (a `setup` handler returned false) | Error | The adapter declined; surfaced as `err`, no request is sent | codecompanion.nvim `lua/codecompanion/http.lua` (`prepare_adapter`) |
| Log levels | `config.opts.log_level` gates output; only `"ERROR"`/`"INFO"` values allow error/info logging in the request path | Info | Verbose diagnosis requires `log_level = "DEBUG"`/`"TRACE"` | codecompanion.nvim `lua/codecompanion/http.lua` (line 59) + `lua/codecompanion/config.lua` |

## Not established

- **No per-status retry policy.** The client performs no retries on 429 or 5xx in
  the paths inspected (`lua/codecompanion/http.lua`, `lua/codecompanion/utils/curl.lua`),
  and reads no `Retry-After` header. Not recorded rather than guessed.
- **The legacy `Client:request` path vs. the newer sync path** both share the same
  ≥400 treatment; no divergent status semantics were found.