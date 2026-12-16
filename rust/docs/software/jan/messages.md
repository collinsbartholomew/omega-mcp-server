# Jan — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

All strings are verbatim from the Jan source (Rust format strings shown as
written).

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Any CLI failure | `Error: {e}` (stderr) | The generic error prefix every failing subcommand prints before exiting | Strip the prefix; the remainder is the cause | Jan `src-tauri/jan-cli/src/main.rs` |
| ACP disabled | `` `jan acp` is experimental and off by default. Enable it with JAN_EXPERIMENTAL_ACP=1, or set `acp = true` under `[experimental]` in ~/.jan/config.toml. `` | `jan acp` was started without the opt-in | Follow the two remedies | Jan `src-tauri/src/core/cli/acp.rs` (`DISABLED_MESSAGE`) |
| Upstream HTTP failure | `Upstream returned HTTP {status}: {described}` | The provider answered with a non-2xx status | Status is embedded in the text | Jan `src-tauri/src/core/agent/genai_bridge.rs` |
| Transport failure | `Upstream request failed: {described}` | No HTTP response (connect/timeout/stream-died) | Transport, not a status | Jan `src-tauri/src/core/agent/genai_bridge.rs` |
| Context overflow | `[{marker}] {last_err}` with marker `context-overflow` | The upstream rejected for prompt/context length | Compact and retry the turn | Jan `src-tauri/src/core/agent/genai_bridge.rs`, `upstream.rs` (`CONTEXT_OVERFLOW_MARKER`) |
| Attempt exhaustion | `{last_err} (after 10 attempts)` | 10 tries on one key failed | Rotate keys or slow down | Jan `src-tauri/src/core/agent/genai_bridge.rs` |
| Budget exhaustion | `{last_err} (retry budget exhausted)` | 45 s of waiting consumed | Wait longer; upstream is throttling | Jan `src-tauri/src/core/agent/genai_bridge.rs` |
| Retry announcement (event) | `genai: {last_err} -- retrying in {ms}ms (attempt {n}/10)` — emitted as a `StreamEvent::Retry` (the TUI mutes the log facade, so the event is the user-visible form) with a single-line `reason` (genai's multi-line error flattened) | A retry is about to happen | Surface to the user; do not double-retry | Jan `src-tauri/src/core/agent/genai_bridge.rs` (lines 853-866) |
| Key rotation (log) | `genai: HTTP {status} with API key index {i}, trying next key` (warn) · `converted stream: HTTP {status} with API key index {i}, trying next key` | 401/403/429 with more keys available | Nothing — automatic | Jan `src-tauri/src/core/agent/genai_bridge.rs`, `upstream.rs` |
| Turn limit | `reached the {n}-turn limit while the model was still calling tools` (prefix shape; exit code 53) | The one-shot run hit its turn budget | Increase `--budget`/`max_turns` or finish the task interactively | Jan `src-tauri/jan-cli/src/main.rs` (`exit_code`) |
| TOML root-key hint | `Failed to parse {path}: {err}` + `hint: \`{key}\` is a top-level key, but it landed inside a \`[providers.*]\` table - appending to the end of the file puts it under whichever provider is last.` + `hint: move \`{key}\` above the first \`[providers.*]\` header, or set it with \`/settings\` in the console, which writes it to the right place.` | `echo 'key = v' >> ~/.jan/config.toml` appended under the last provider table | Follow the hint | Jan `src-tauri/src/core/agent/global_config.rs` (`parse_error`) |
| Project missing | `project directory does not exist: {path}. Pass --project with a path to an existing directory (paths are case-sensitive).` | `--project` pointed nowhere | Fix the path | Jan `src-tauri/src/core/agent/project.rs` (`ensure_project`) |
| agent.toml unreadable | `Failed to read {path}: {e}` | The project agent.toml missing/unreadable (project store auto-created elsewhere) | Fix the file | Jan `src-tauri/src/core/agent/project.rs` |
| agent.toml malformed | `Failed to parse {path}: {e}` | The project agent.toml is invalid TOML | Fix it; path included in the message | Jan `src-tauri/src/core/agent/project.rs` |
| Home resolution | `could not resolve the user's home directory` | `dirs::home_dir()` returned None | Set HOME | Jan `src-tauri/src/core/agent/global_config.rs` |
| Provider name | `provider name must not be empty` | `set_provider("")` | Pass a name | Jan `src-tauri/src/core/agent/global_config.rs` |
| Config create/write | `Failed to create {dir}: {e}` · `Failed to serialize config: {e}` · `Failed to write {path}: {e}` | `~/.jan` creation/serialization/write failed | Check permissions | Jan `src-tauri/src/core/agent/global_config.rs` (`write_raw`) |
| Already-latest | `Already on the latest {channel} build ({current})` (`jan update --check`) | No update available | — | Jan `src-tauri/jan-cli/src/main.rs` (`handle_update`) |

## Not established

- **The `jan` TUI's own on-screen strings** (statusline, prompts, permission
  dialogs) live in the TUI crates and were not extracted; only the CLI/bridge
  strings above are claimed.
- **`/settings` console copy** was referenced by the config hint but its text was
  not fetched.