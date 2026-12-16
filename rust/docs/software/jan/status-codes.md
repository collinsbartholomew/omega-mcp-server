# Jan — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Jan ships two surfaces — the Jan desktop app (Tauri,
`src-tauri`) and the standalone `jan` CLI/agent (`src-tauri/jan-cli/src/main.rs`
plus `src-tauri/src/core`). This table records the CLI's **process exit codes**
(0/1/2/53 + clap's usage exit), the **HTTP status dispositions** its inference
bridge maps to retry/key-rotation/fatal, and its error markers. Read from the
Jan source on 2026-12-13.

## Status codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| Exit 0 | Success (any `jan` subcommand) | Info | — | Jan `src-tauri/jan-cli/src/main.rs` |
| Exit 1 | Generic failure: `eprintln!("Error: {e}")` then `std::process::exit(1)` — covers TUI run errors, login, auth, usage, config, worktrees, plugin, MCP serve, and non-turn-limit agent errors | Error | Read stderr for the cause | Jan `src-tauri/jan-cli/src/main.rs` (multiple `exit(1)` sites) |
| Exit 2 | `jan acp` refused: experimental opt-in off (`JAN_EXPERIMENTAL_ACP`, or `[experimental] acp` in `~/.jan/config.toml`) → prints the disabled message to stderr and exits 2 | Error | Enable the opt-in before driving ACP; a client pointed at `jan acp` by mistake gets a clean refusal, not a half-open channel | Jan `src-tauri/jan-cli/src/main.rs` (`handle_acp`), `src-tauri/src/core/cli/acp.rs` (`DISABLED_MESSAGE`) |
| Exit 2 (clap) | `Cli::from_arg_matches(...).unwrap_or_else(\|e\| e.exit())` — a usage error exits with clap's own code (2 for a usage error) | Error | Fix the invocation | Jan `src-tauri/jan-cli/src/main.rs` (line 851) |
| Exit 53 | Turn limit: `exit_code(error)` returns 53 when the error string starts with `reached the ` and ends with `-turn limit while the model was still calling tools`; anything else → 1 | Error (distinct outcome) | Treat as "stopped where asked, no final answer" — a pipeline reading only exit codes would otherwise take an unfinished task for a finished one; `--output-format json` reports the same as `stop_reason: "error"` | Jan `src-tauri/jan-cli/src/main.rs` (`exit_code`, lines 1277-1284) |
| HTTP 401 | `disposition_for_status` → `NextKey`; `should_try_next_api_key` also treats 401 as retryable-with-another-key | Error (credential) | Rotate to the next key in the chain; exhaustion surfaces the last error | Jan `src-tauri/src/core/agent/genai_bridge.rs` (lines 509, 840-850); `src-tauri/src/core/agent/upstream.rs` (`should_try_next_api_key`, lines 1407-1414) |
| HTTP 403 | Same as 401 — `NextKey` | Error (credential) | Same | Jan `src-tauri/src/core/agent/genai_bridge.rs` |
| HTTP 408 / 409 / 425 | `Disposition::Retry` — same key, backoff | Error (transient) | The client retries itself | Jan `src-tauri/src/core/agent/genai_bridge.rs` (line 513) |
| HTTP 429 | `Disposition::Retry`, but the caller prefers rotation when another key exists (`if status == Some(429) && key_index + 1 < keys.len() { break }`) | Error (limit) | With multiple keys the client rotates rather than waiting | Jan `src-tauri/src/core/agent/genai_bridge.rs` (lines 513, 842-847) |
| HTTP 500–599 | `Disposition::Retry` | Error (transient) | The client retries itself | Jan `src-tauri/src/core/agent/genai_bridge.rs` (line 514) |
| Any other 4xx | `Disposition::Fatal` — "a request the upstream will reject identically forever" | Error | Do not retry; fix the request | Jan `src-tauri/src/core/agent/genai_bridge.rs` (lines 504-517) |
| No HTTP response at all | `Disposition::Retry` (connect failure, timeout, or a stream that died before its first event — nothing was received, so another attempt is safe) | Error | Safe to retry | Jan `src-tauri/src/core/agent/genai_bridge.rs` (lines 819-825) |
| Error after streaming began | `progressed` is set as soon as anything is handed to the consumer; any failure after that returns the last error with **no** retry (retrying would replay tokens the user has seen) | Error | Never retry a partially-streamed turn | Jan `src-tauri/src/core/agent/genai_bridge.rs` (lines 813-817, `run_once`) |
| 402 (quota) | In the converted stream path, quota codes call `this._authenticationService.resetCopilotToken(402)` — the token is reset (forcing a refresh) before the error is returned; in the main bridge, 402 is any other 4xx → `Fatal` | Error | Refresh credentials (the desktop path does this automatically) | Jan `src-tauri/src/core/agent/upstream.rs` (line ~805), `genai_bridge.rs` |
| `[context-overflow] <last_err>` | The error body matched `is_context_overflow_body` (OpenAI `context_length_exceeded`, Anthropic "prompt is too long", Google token-limit phrasing, llama.cpp context messages, `exceed_context_size_error`, etc.) — marked so the caller compacts and retries the turn itself | Error (semantic) | Compact context and retry; do not treat as transport | Jan `src-tauri/src/core/agent/genai_bridge.rs` (lines 805-811), `upstream.rs` (`CONTEXT_OVERFLOW_MARKER`, `is_context_overflow_body`, lines 1250-1272) |
| `<last_err> (after 10 attempts)` | `MAX_ATTEMPTS = 10` per API key exhausted | Error | Raise/repair the key or reduce load | Jan `src-tauri/src/core/agent/genai_bridge.rs` (line ~838) |
| `<last_err> (retry budget exhausted)` | `RETRY_BUDGET = 45 s` of total waiting between attempts was consumed | Error | The upstream is throttling hard; wait longer | Jan `src-tauri/src/core/agent/genai_bridge.rs` (`budgeted`, line ~856) |
| TOML parse failure (global) | `Failed to parse {path}: {err}` plus, when the offending key is a known root key, two `hint:` lines about the key landing inside a `[providers.*]` table | Error | Move the key above the first `[providers.*]` header, or use `/settings` | Jan `src-tauri/src/core/agent/global_config.rs` (`parse_error`, lines 837-853) |
| TOML parse failure (project) | `Failed to parse {path}: {err}` for `~/.jan/projects/<project>/agent.toml` (missing file also errors, since the project store must exist) | Error | Create/repair the project's agent.toml | Jan `src-tauri/src/core/agent/project.rs` (`load_agent_config`) |
| Project path error | `project directory does not exist: {path}. Pass --project with a path to an existing directory (paths are case-sensitive).` | Error | Fix `--project` | Jan `src-tauri/src/core/agent/project.rs` (`ensure_project`, line ~714) |
| Home resolution | `could not resolve the user's home directory` | Error | `~/.jan` cannot be created without a home | Jan `src-tauri/src/core/agent/global_config.rs` (`global_jan_dir`) |
| Empty provider name | `provider name must not be empty` | Error | Pass a name to the provider setter | Jan `src-tauri/src/core/agent/global_config.rs` (`set_provider`) |
| Write failures | `Failed to create {dir}: {e}` · `Failed to serialize config: {e}` · `Failed to write {path}: {e}` | Error | Permission/disk problem in `~/.jan` | Jan `src-tauri/src/core/agent/global_config.rs` (`write_raw`) |
| Read failure (project) | `Failed to read {path}: {e}` | Error | See agent.toml | Jan `src-tauri/src/core/agent/project.rs` (`load_agent_config`) |

## Not established

- **The Jan desktop HTTP API's status codes** (the local server the desktop app
  exposes) were not fetched; the rows above are the agent/CLI surface only.
- **The Jan server API at jan.ai/docs** (hosted API status codes) is a separate
  product surface and is not covered by this folder's evidence yet.