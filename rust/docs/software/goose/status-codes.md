# Goose — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** goose is open source, so this table is (1) goose's own
HTTP-status → `ProviderError` mapping from the source
(`crates/oi-kit-providers/src/http_status.rs`), (2) the CLI process exit codes
(`crates/goose-cli/src/main.rs`, `cli.rs`), and (3) the `ConfigError` /
`ProviderError` enums the CLI surfaces. Cite-per-row; nothing is inferred.

## HTTP statuses goose maps to its own error variants

Source: `crates/oi-kit-providers/src/http_status.rs`, `map_http_error`
(observed on `main` 2026-12-13; same file vendored at
`omega/tests/clientconf/goose/declarative_providers.rs`'s sibling fixtures and
summarised in `omega/internal/autosvc/goose.go`).

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200 OK` (upstream) | Provider call succeeded; `map_http_error` is never called with OK (`unreachable!` guard) | Info | Nothing | `crates/oi-kit-providers/src/http_status.rs:298` |
| HTTP 401 / 403 | Upstream rejected the credential or authorization | Error → `ProviderError::Authentication` | Do not retry; the key or OAuth token is wrong/expired. Rotate the account key or re-run the provider's auth flow | `http_status.rs:299-303` |
| HTTP 404 | Endpoint/resource missing at the configured `base_url` | Error → `ProviderError::RequestFailed("Resource not found (404) at {url}: …")` | Check the base URL/path in the provider file; do not retry | `http_status.rs:304-307` |
| HTTP 402 | Provider reports the account is out of credits | Error → `ProviderError::CreditsExhausted` | Top up or switch account; not retried by the retry loop | `http_status.rs:308-311`; `retry.rs:109-118` |
| HTTP 413 | Request body too large for the endpoint | Error → `ProviderError::ContextLengthExceeded` | Trim context / lower the model's context limit; not retried | `http_status.rs:312` |
| HTTP 400 with a context-length signal | Payload too big, recognised by code `context_length_exceeded`, `metadata.error_type`, `n_prompt_tokens > n_ctx`, or the phrase list ("context length", "input is too long", …) | Error → `ProviderError::ContextLengthExceeded` | Same as 413 — compact the session, not a transient fault | `http_status.rs:117-250,313-320` |
| HTTP 400 (other) | Malformed request from the model/provider side | Error → `ProviderError::RequestFailed("Bad request (400): …")` | Fix the request; retried only when the retry config allows `RequestFailed` retries (default: allowed, `transient_only: false`) | `http_status.rs:318`; `retry.rs:34-43,115` |
| HTTP 429 | Rate limited; `retry_delay` is `None` at mapping time | Error → `ProviderError::RateLimitExceeded` | Retried by the agent loop; honour the server's `Retry-After`/`retry_after_seconds` (see behaviours.md) | `http_status.rs:321-324`; `retry.rs:144-152` |
| HTTP 5xx | Provider-side failure | Error → `ProviderError::ServerError("Server error ({status}) at {url}: …")` | Retried with exponential backoff | `http_status.rs:325-329`; `retry.rs:111-113` |
| Any other non-2xx (e.g. 408, 409, 422, 501) | Unclassified failure | Error → `ProviderError::RequestFailed("Request failed with status {status} at {url}: …")` | Inspect the upstream body; retried unless `transient_only` | `http_status.rs:330-334` |
| Non-success status (logging) | Every non-2xx also emits a `tracing::warn!` "Provider request failed with status: {}. Payload: {:?}. Returning error: {:?}" | Warning | Read goose's logs when a call fails without a user-visible message | `http_status.rs:337-344` |

## Process exit codes (goose CLI)

Source: `crates/goose-cli/src/main.rs` (returns `anyhow::Result` — Rust's default
`Termination` for `Result` prints `Error: …` and exits with status **1**) and the
explicit `std::process::exit(1)` sites in `crates/goose-cli/src/cli.rs`.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| 0 | Command completed | Info | Nothing | `crates/goose-cli/src/main.rs:37-56` (Result main; success path) |
| 1 | Any returned `Err` from the command (including panic in the spawned thread — `"goose-cli main thread panicked"`) | Error | Fix the reported error; the CLI prints `Error: {:?}` for the returned anyhow error | `crates/goose-cli/src/main.rs:37-56`; `cli.rs` error returns |
| 1 (explicit) | `--session-id` passed without `--resume` | Error | Add `--resume`, or drop `--session-id` | `cli.rs:1985-1986`, `cli.rs:2222-2223` |
| 1 (explicit) | Instruction file unreadable ("Instruction file not found — did you mean to use goose run --text?") | Error | Check the path; use `--text` for inline instructions | `cli.rs:2119-2123` |
| 1 (explicit) | Recipe render error (`--render-recipe`) | Error | Fix the recipe file | `cli.rs:2164-2165` |
| 1 (explicit) | No input source: neither `--instructions (-i)`, `--text (-t)`, nor `--recipe` ("Error: Must provide either --instructions (-i), --text (-t), or --recipe. Use -i - for stdin.") | Error | Provide one of the three | `cli.rs:2188-2191` |
| 1 (explicit) | `goose validate-bundled-extensions` failed | Error | Inspect the bundle file | `cli.rs:2945-2946` |
| 1 (explicit) | `--ram-gb` not a positive number | Error | Pass a positive number | `cli.rs:2466` |
| 1 (warning, continues) | Logging setup failed: `"Warning: Failed to initialize logging: {}"` on stderr, process continues | Warning | Check the log path/permissions; not fatal | `crates/goose-cli/src/main.rs:20-22` |

## Config-layer error enum (`ConfigError`)

Source: `crates/goose/src/config/base.rs:37-70`.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `Configuration value not found: {0}` | A requested key is absent in both env and file | Error | Set the value (e.g. the provider key) | `base.rs:38-40` |
| `Failed to deserialize value: {0}` | A config value has the wrong type | Error | Fix the value's type in `config.yaml`/JSON | `base.rs:41-42` |
| `Failed to read config file: {0}` | I/O failure reading a config path | Error | Check the file's presence/permissions | `base.rs:43-44` |
| `Failed to create config directory: {0}` | The config dir could not be created | Error | Check the parent path's permissions | `base.rs:45-46` |
| `Failed to access keyring: {0}` | Secret storage (system keyring) failed | Error | Set `GOOSE_DISABLE_KEYRING` to fall back to `secrets.yaml` | `base.rs:47-48`; docs `environment-variables.md` (`GOOSE_DISABLE_KEYRING`) |
| `Failed to lock config file: {0}` | The in-process config mutex/lock failed | Error | Internal; retry the operation | `base.rs:49-50` |
| "Failed to load config {:?}: {}. Skipping." | A config file in the merge chain is unreadable or unparseable — that layer is **skipped**, the rest still load | Warning | Fix the offending file; note that a broken layer silently loses its values | `base.rs:544-547` |
| `Secret stored using file-based fallback` | Marker error variant used by the keyring-disabled path | Info | Expected when `GOOSE_DISABLE_KEYRING` is set | `base.rs:51-52` |

## Provider-level status (`ProviderError`) classification used for retries

Source: `crates/oi-kit-provider-types/src/retry.rs:109-118`.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `RateLimitExceeded` / `ServerError` / `NetworkError` | Transient — always retryable | Error (transient) | Let the agent's retry loop run; for 429 prefer the server hint | `retry.rs:111-113,144-152` |
| `RequestFailed` with a permanent marker | Deterministically permanent: Anthropic thinking-block immutability ("blocks in the latest assistant message cannot be modified", "must remain as they were in the original response", "Reasoning is mandatory for this endpoint") | Error (permanent) | Do not retry; change the conversation/config | `retry.rs:94-107,114` |
| `RequestFailed` (other 4xx) | Retryable by default | Error | Default `RetryConfig` has `transient_only: false`, so these are retried | `retry.rs:34-43,115` |
| `Authentication`, `CreditsExhausted`, `ContextLengthExceeded` | Not retried by `should_retry` | Error | Fix credentials, billing, or context before re-running | `retry.rs:109-118` |

## Not established

- goose publishes no numbered CLI exit-code table (e.g. "exit code 2 for usage
  errors"): the only exits found in source are 0 and 1, so 1 is documented here
  as the generic failure code rather than a per-cause code.
  Checked: `crates/goose-cli/src/main.rs`, `cli.rs`, and a repo-wide code search
  for `process::exit` (hits: `crates/goose/src/bin/analyze_cli.rs`,
  `crates/goose-cli/src/bin/mcp_conformance_driver.rs`,
  `crates/goose-cli/src/recipes/recipe.rs`, `crates/goose-cli/src/session/builder.rs`,
  `crates/goose-cli/src/cli.rs`, `crates/goose-cli/src/recipes/extract_from_cli.rs`,
  `crates/goose/src/hooks/mod.rs`, `crates/goose/src/agents/platform_extensions/developer/shell_process.rs`,
  `crates/goose-test/src/mcp/stdio/playback.rs`, `crates/goose/tests/developer_shell_cleanup.rs`).
- Whether the Desktop app shows any additional status codes (it is a separate
  front end over the same ACP core) was not verified this session.