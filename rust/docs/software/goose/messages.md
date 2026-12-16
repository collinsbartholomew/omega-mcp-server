# Goose — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the literal strings are the ones in goose's own source —
the `thiserror` `#[error("…")]` texts of `ProviderError`, the `format!` bodies in
`map_http_error`/`map_http_error_to_provider_error`, the `eprintln!`/`anyhow!`
strings of the CLI, and the documented config-file wording. No message below is
paraphrased; `{…}` marks an interpolated field.

## Provider error messages (`ProviderError` Display)

Source: `crates/oi-kit-provider-types/src/errors.rs:8-57` (observed on `main`
2026-12-13; same source vendored at
`omega/tests/clientconf/goose/provider-types-base.rs`, which imports
`crate::errors::ProviderError`).

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `ProviderError::NotConfigured` | `Provider is not configured` | The provider has no usable credential/config | Configure the provider (env, keychain, or `custom_providers` file) | `errors.rs:9` |
| `ProviderError::Authentication` | `Authentication error: {0}` | Credential rejected (maps 401/403) | Rotate/re-enter the key; do not retry blindly | `errors.rs:12`; `http_status.rs:299-303` |
| `ProviderError::ContextLengthExceeded` | `Context length exceeded: {0}` | Prompt too large (maps 413 and context-shaped 400s) | Compact/trim the session | `errors.rs:15` |
| `ProviderError::RateLimitExceeded` | `Rate limit exceeded: {details}` | Upstream throttled (maps 429) | Wait for the server hint, then retry | `errors.rs:18`; `retry.rs:144-152` |
| `ProviderError::ServerError` | `Server error: {0}` | Upstream 5xx | Retried with backoff | `errors.rs:24` |
| `ProviderError::NetworkError` | `Network error: {0}` | Transport failure/timeout | Retried with backoff | `errors.rs:27` |
| `ProviderError::RequestFailed` | `Request failed: {0}` | Other non-2xx | Inspect the body; retried unless permanent marker | `errors.rs:30`; `retry.rs:114-115` |
| `ProviderError::InvalidValue` | `Invalid value: {0}` | Bad parameter value | Fix the value | `errors.rs:35` |
| `ProviderError::ExecutionError` | `Execution error: {0}` | Tool/execution failure | Varies | `errors.rs:38` |
| `ProviderError::UsageError` | `Usage data error: {0}` | Telemetry/usage reporting failed | Non-fatal | `errors.rs:41` |
| `ProviderError::NotImplemented` | `Unsupported operation: {0}` | Capability not supported by the provider | Use a provider that supports it | `errors.rs:44` |
| `ProviderError::EndpointNotFound` | `Endpoint not found (404): {0}` | Model/endpoint missing | Check the model id / base URL | `errors.rs:47` |
| `ProviderError::CreditsExhausted` | `Credits exhausted: {details}` | Billing exhausted (maps 402) | Top up / switch account | `errors.rs:50` |
| `ProviderError::Refusal` | `Provider refused request: {details}` | Model refused the request | Adjust the request | `errors.rs:56` |
| telemetry error-code field | Variant codes: `not_configured`, `auth`, `context_length`, `rate_limit`, `server`, `network`, `request`, `invalid_value`, `execution`, `usage`, `not_implemented`, `endpoint_not_found`, `credits_exhausted`, `refusal` | Machine-readable class of the failure | Map these when relaying telemetry | `errors.rs:70-83` |

## HTTP error message bodies built by goose

Source: `crates/oi-kit-providers/src/http_status.rs:283-346` (the `extract_message`
closure and each `format!`).

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 401/403 | `Authentication failed for {url}. Status: {status}. Response: {message}` | Auth rejection, with the upstream message and request-id suffix appended | Fix the credential for that provider | `http_status.rs:299-303,294` |
| 404 | `Resource not found (404) at {url}: {message}` | Wrong path/provider endpoint | Fix `base_url`/model id | `http_status.rs:304-307` |
| 402 | `Credits exhausted: {details}` (details = upstream message) | Account out of credits | Top up | `http_status.rs:308-311` |
| 413 | `Context length exceeded: {message}` | Body too large | Trim | `http_status.rs:312` |
| 400 (context-shaped) | `Context length exceeded: {payload_str}` when the payload has code `context_length_exceeded`, `metadata.error_type` = `context_length_exceeded`, `n_prompt_tokens > n_ctx`, or the phrase list ("context length", "context window", "input is too long", "reduce the length", …) | 400 that is really a size problem | Compact rather than retry | `http_status.rs:117-250,315-317` |
| 400 (other) | `Bad request (400): {payload_str}` | Genuine malformed request | Fix the request | `http_status.rs:318` |
| 429 | `Rate limit exceeded: {details}` (`retry_delay: None` at this layer; filled later from `Retry-After`/`retry_after_seconds`) | Throttled | Wait out the hint | `http_status.rs:321-324,262-274` |
| 5xx | `Server error ({status}) at {url}: {message}` | Upstream failure | Retry | `http_status.rs:325-329` |
| other non-2xx | `Request failed with status {status} at {url}: {message}` | Unclassified | Inspect | `http_status.rs:330-334` |
| any non-2xx (log) | `Provider request failed with status: {status}. Payload: {payload:?}. Returning error: {error:?}` | `tracing::warn!` line emitted for every failure | Read logs to diagnose | `http_status.rs:337-344` |
| request id present | suffix appended to the extracted message: ` (provider request id: {id})` | goose folds the provider's request id into the message | Use the id in provider support tickets | `http_status.rs:413,428-431` |
| retry log | `Request failed, retrying ({attempts}/{max_retries}): {error:?}` | `tracing::warn!` on each retry | Confirms backoff is happening | `retry.rs:136-142` |

## CLI messages (verbatim)

Source: `crates/goose-cli/src/cli.rs` and `crates/goose-cli/src/main.rs`.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| exit 1 | `Error: --session-id can only be used with --resume flag` | Flag misuse | Add `--resume` | `cli.rs:1985-1986`, `cli.rs:2222-2223` |
| exit 1 | `Instruction file not found — did you mean to use goose run --text?\n{err}` | The `-i` file is missing/unreadable | Check path, or use `--text` | `cli.rs:2119-2123` |
| exit 1 | `Error: Must provide either --instructions (-i), --text (-t), or --recipe. Use -i - for stdin.` | `goose run` had no input | Supply one input source | `cli.rs:2188-2191` |
| exit 1 | `Invalid identifier` | Session identifier unparseable | Pass a valid id/name | `cli.rs:446` |
| exit 1 | `No identifier provided` | Resume/edit with no target | Pass `--resume`/name | `cli.rs:508` |
| exit 1 | `No session found to resume` | No resumable session | Start a new session | `cli.rs:425` |
| exit 1 | `No session found with name '{name}'` | Named session missing | Check the name | `cli.rs:437`, `cli.rs:501` |
| exit 1 | `Could not extract session ID from path: {path:?}` | Path-shaped identifier failed | Pass the id directly | `cli.rs:443`, `cli.rs:506` |
| exit 1 | `Cannot use --session-id without --resume` (returned as error, not printed) | Same guard as above, returned form | Add `--resume` | `cli.rs:462` |
| exit 1 | `session has no messages to edit` | Edit target is empty | Pick another session | `cli.rs:2012` |
| exit 1 | `--ram-gb must be a positive number` | Bad `--ram-gb` | Fix the flag | `cli.rs:2466` |
| warning (continues) | `Warning: Failed to initialize logging: {e}` | Logging setup failed | Check log destination | `main.rs:20-22` |
| roaming | `roaming disabled: cannot acquire the endpoint lock: {error:#}` | Roaming endpoint lock unavailable | Investigate lock ownership | `cli.rs:1612` |
| recipe render | `Error: {err}` (styled red "Error") | `--render-recipe` failed | Fix recipe | `cli.rs:2164-2165` |

## Config-layer messages

Source: `crates/goose/src/config/base.rs:37-70,505-553`.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `ConfigError` | `Configuration value not found: {0}` | Key missing in env+file | Set the key | `base.rs:38-40` |
| `ConfigError` | `Failed to deserialize value: {0}` | Wrong type for the key | Fix type | `base.rs:41-42` |
| `ConfigError` | `Failed to read config file: {0}` / `Failed to create config directory: {0}` / `Failed to access keyring: {0}` / `Failed to lock config file: {0}` | Environment/filesystem/keyring faults | Fix the environment; `GOOSE_DISABLE_KEYRING` for keyring faults | `base.rs:43-50` |
| warning | `Failed to load config {path:?}: {error}. Skipping.` | A layer in the merge chain is broken and is **skipped** | Fix that file; note the silent value loss | `base.rs:544-547` |
| warning | `Failed to save migrated config: {e}` | A migrated config could not be written back | Check write permissions | `base.rs:520-522` |

## Declarative custom-provider messages

Source: `crates/goose/src/config/declarative_providers.rs` (fixture
`omega/tests/clientconf/goose/declarative_providers.rs`, same paths).

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| provider write | `Required environment variable {name} is not set` | `${VAR}` expansion found no value, no default, `required: true` | Export the var or give a default | `declarative_providers.rs:46-51` |
| provider write | `Invalid provider id: provider id cannot be empty` | Empty id | Give the provider a name | `declarative_providers.rs:101-103` |
| provider write | `Invalid provider id: {id}` | Id has characters outside `[a-z0-9_-]` (first must be lowercase/digit/`_`) | Rename; generated ids are `custom_<normalized name>` | `declarative_providers.rs:106-114`, `:68-96` |
| provider write | `Invalid provider id: {id}` | Id contains `/`, `\`, or a control character (path guard) | Rename | `declarative_providers.rs:117-129` |
| provider write | `cannot set both apiKey and auth.command` | Both credential channels set at once | Choose exactly one | `declarative_providers.rs:186-193,255-263` |
| provider write | `apiKey cannot be empty` | `requires_auth` with a blank key | Supply a key | `declarative_providers.rs:200-202` |
| provider update | `apiKey is required when auth is enabled and no secret is stored` | Update enabled auth with no key and no stored secret | Provide the key or store the secret | `declarative_providers.rs:278-282` |
| api key name | generated key name is `{ID_UPPERCASED}_API_KEY` (e.g. `custom_openai_compatible_API_KEY`) | The env var goose resolves for the credential | Export that var for GUI launches | `declarative_providers.rs:139-141` |

## Not established

- Session/agent conversational strings (e.g. the CLI's turn banner, spinner
  text, thinking messages) were not enumerated this session; only error-path
  strings were captured.
- goose Desktop's UI strings are not in the repository and were not checked.