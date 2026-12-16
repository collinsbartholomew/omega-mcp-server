# Goose — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** "everything that affects agentic work" for an OSS client
means (1) how it resolves config and with what precedence, (2) malformed-config
behaviour, (3) retry/timeout/streaming semantics, (4) concurrency, (5) session
state, (6) missing/invalid provider key behaviour, (7) rate-limit behaviour, and
(8) its provider configuration channels — the operator's "every software must
support every provider" test. All rows are from goose's source or goose's own
docs; the "provider configuration channels" rows answer the account-gated
question for this OSS client concretely.

## Config resolution and precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Config path chain (default) | `/etc/goose/config.yaml` (Windows `%PROGRAMDATA%\goose\config.yaml`), then each entry of `GOOSE_ADDITIONAL_CONFIG_FILES` (split on the platform path-list separator), then `<config_dir>/config.yaml` (`~/.config/goose` on Linux/macOS, `%APPDATA%\Block\goose\config` on Windows) | A machine-level file can be overridden by an operator file, which is overridden by the user file | `crates/goose/src/config/base.rs:157-179,200-207` |
| Precedence within the chain | "Later entries take precedence over earlier ones. The last entry is where changes will be written." | Writes always land in the user config; a stale system value can silently lose to the user file | `base.rs:121-124` |
| Env vs file | "Configuration values are loaded with the following precedence: 1. Environment variables (exact key match) 2. Configuration file" — keys are looked up UPPERCASE (`openai_api_key` → `OPENAI_API_KEY`) | An exported env var silently overrides every config file | `base.rs:84-86,114-118` |
| Root override | `GOOSE_PATH_ROOT` — when set, the whole config/data/state/plugins tree moves under it; it must be an absolute path (relative values are ignored) | A sandboxed/relocated goose reads none of the default paths | `crates/goose/src/config/paths.rs:path_root(), validated_path_root` |
| XDG is not used | goose joins `.config/goose` directly off the home dir; it does not read `XDG_CONFIG_HOME` | Substituting XDG silently hides the config (the port's `goosepath_unix.go` records this) | `crates/goose/src/config/paths.rs`; `omega/internal/settings/goosepath_unix.go` |
| Provider/model env override | `GOOSE_PROVIDER` and `GOOSE_MODEL` "override the config file for that process"; old flat `GOOSE_PROVIDER`/`GOOSE_MODEL` config keys are read for compatibility and migrated | One-off provider switches need no file edit | `documentation/docs/guides/config-files.md:41` |
| Provider endpoint env | `GOOSE_PROVIDER__HOST` (custom API endpoint), `GOOSE_PROVIDER__API_KEY`, `GOOSE_PROVIDER__TYPE` | A custom OpenAI-compatible endpoint can be configured with zero files | `documentation/docs/guides/environment-variables.md:46-48` |
| Secrets precedence | 1. Environment variables (exact key match) 2. System keyring (disable with `GOOSE_DISABLE_KEYRING`) 3. `~/.config/goose/secrets.yaml` when the keyring is disabled | A GUI-launched goose inherits none of the shell's exports, so keychain/file storage is what makes a key visible | `base.rs:88-92`; `environment-variables.md` (`GOOSE_DISABLE_KEYRING`); `omega/internal/autosvc/goose.go:18-32` |
| Malformed config (lenient path) | A file that cannot be read/parsed logs `Failed to load config {path:?}: {error}. Skipping.` and **that layer is dropped**; the rest still load | A broken system/operator file silently loses all its values — routing falls back to lower layers | `base.rs:529-553` |
| Malformed config (write path) | `load_write_config` returns an empty mapping when the writable file is missing or unparseable, so a read-modify-write can proceed from empty | A corrupt user config can be silently overwritten rather than repaired | `base.rs:504-527` |
| Migrations | `run_migrations` / `run_read_migrations` run on load and on write; a failed post-migration save warns `Failed to save migrated config: {e}` | Old key shapes are upgraded in place, changing file content outside the port's writer | `base.rs:520-522,550` |
| Non-mapping root | If a YAML document has no mapping root, strict load surfaces the error (not silently skipped) | Distinguishes "unparseable" from "not a map" | `base.rs:215-219` region (`load_strict`), `omega/internal/autosvc/goose.go:215-219` behaviour |

## Retry, timeout, streaming

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Retry defaults | `max_retries = 3`, `initial_interval_ms = 1000`, `backoff_multipllier = 2.0`, `max_interval_ms = 30000`, `transient_only = false` | Up to 4 attempts; waits ≈1s, 2s, 4s before the last | `crates/oi-kit-provider-types/src/retry.rs:14-43` |
| Backoff jitter | Each delay is multiplied by `0.8 + rand*0.4` (i.e. 0.8×–1.2×) "to avoid thundering herd" | Identical agents do not retry in lockstep | `retry.rs:80-87` |
| Retry policy | `RateLimitExceeded`, `ServerError`, `NetworkError` always retried; other `RequestFailed` retried by default (`transient_only: false`); `Authentication`, `CreditsExhausted`, `ContextLengthExceeded` never retried | Auth/billing/size errors must not be retried — they are dead ends | `retry.rs:109-118` |
| Permanent-marker short-circuit | `RequestFailed` messages containing "blocks in the latest assistant message cannot be modified", "must remain as they were in the original response", or "Reasoning is mandatory for this endpoint" are never retried (Anthropic thinking-block immutability) | Retrying can never succeed for these, so the loop stops immediately | `retry.rs:94-107,114` |
| Rate-limit hint wins | When a `RateLimitExceeded` carries `retry_delay`, that delay is used verbatim instead of the exponential delay | A 429 waits exactly as long as the provider asked | `retry.rs:144-152` |
| Retry-After sources | Body `error.metadata.retry_after_seconds` (OpenRouter shape) preferred; else the RFC 7231 `Retry-After` header, both delay-seconds and HTTP-date forms (IMF-fixdate, RFC 850, asctime) | Servers with non-standard hints are still honoured | `crates/oi-kit-providers/src/http_status.rs:41-115` |
| Retry-After clamp | A malformed/absurd hint (`retry_after_seconds: 1e30`, far-future date) degrades to "no hint"; hard cap `MAX_RETRY_AFTER_SECS = 3600`; NaN/negative/infinite return `None` | A hostile 429 cannot freeze the agent or panic the process | `http_status.rs:36-77` |
| Past HTTP-date | A `Retry-After` date already in the past is honoured as `Duration::ZERO` (retry now) rather than dropped | Clock skew does not add pointless delay | `http_status.rs:79-95` |
| Provider read timeout | `DEFAULT_PROVIDER_TIMEOUT_SECS = 600` (10 min) used as the reqwest read/total timeout | A slow model gets 10 minutes before the call fails | `crates/oi-kit-providers/src/api_client.rs:19,314-318` |
| Connect timeout | `DEFAULT_CONNECT_TIMEOUT_SECS = 30` | Dead endpoints fail fast | `api_client.rs:20,316` |
| Streaming vs total deadline | Streaming requests bypass the total deadline (response deadline only bounds the non-streaming body): tests `streaming_request_survives_beyond_total_timeout` and `streaming_request_fails_when_stream_stalls` | A long SSE stream is not killed mid-answer, but a stalled stream still times out | `api_client.rs:578-616,792,904-992`; `http_status.rs:349-421` (`ResponseDeadline`) |
| Request id capture | `extract_request_id` pulls the provider's request id from response headers and folds it into the error message (` (provider request id: {id})`) | Provider-side debugging becomes possible from goose's own error text | `http_status.rs:423-437` |

## Concurrency, sessions, state

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Subagent concurrency | `GOOSE_MAX_CONCURRENT_SUBAGENTS` — max subagents per parent session; "Additional tasks wait for a slot"; "Unset or invalid values use the default" (5) | Parallel fan-out is capped at 5 by default | `documentation/docs/guides/environment-variables.md:139` |
| Turn budget | `GOOSE_MAX_TURNS` default 1000; `GOOSE_SUBAGENT_MAX_TURNS` and `GOOSE_GATEWAY_MAX_TURNS` override per context (gateway falls back to `GOOSE_MAX_TURNS`, then 5) | Long unattended runs are bounded by turn count, not time | `environment-variables.md:137-140` |
| Auto-compaction | `GOOSE_AUTO_COMPACT_THRESHOLD` (fraction of context, default 0.8) and `GOOSE_AUTO_COMPACT_TOKEN_LIMIT` (absolute, default 225000); the earlier of the two triggers; 0.0 disables the percentage trigger | Context growth silently rewrites the prompt before the provider sees a too-large request | `environment-variables.md:155-156`; `documentation/docs/guides/config-files.md:67-68` |
| Context limits | `GOOSE_CONTEXT_LIMIT` overrides the main model's context (default "Model-specific default or 128,000") | A wrong override routes oversized prompts to a provider that rejects them | `environment-variables.md:237` |
| Session state | Sessions are files under goose's state dir; `--resume <id|name>` / `--session-id` selects one; naming is AI-generated by default and can be disabled with `GOOSE_DISABLE_SESSION_NAMING` (keeps "CLI Session"/"New Chat") | Session resume is id-based; a missing session is an error, not a fresh session | `crates/goose-cli/src/cli.rs:425-508`; `environment-variables.md:142` |
| Editable session guard | Editing a session with no messages errors: `session has no messages to edit` | Empty sessions cannot be edited in place | `cli.rs:2012` |
| Config hot reload / locking | `Config` holds a `Mutex<()>` guard and an `AtomicU64` generation counter; there is one global instance | Concurrent writers to config are serialized inside one process | `base.rs:120-129` |

## Rate limits (the platform's own guidance)

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Documented guidance | goose's docs tell the operator: "If you frequently hit rate limits, consider upgrading your LLM plan … or configure a provider that has built-in rate limiting" — naming Tetrate Agent Router ("built-in rate limiting, and automatic failover") and OpenRouter ("the provider will automatically switch models when necessary to avoid interruptions due to rate limiting") | The documented answer to 429 is provider-side failover, not client-side queueing | `documentation/docs/guides/handling-llm-rate-limits-with-goose.md:12-28` |
| Client-side | No client-side token-bucket or rate-limit governor was found; the only mechanism is the retry loop's delay handling (above) | goose does not slow itself down pre-emptively; it reacts to 429 | repo-wide search of `crates/` (no rate-limiter crate in `crates/goose/Cargo.toml`; retry logic lives in `oi-kit-provider-types/src/retry.rs`) |

## Missing / invalid provider key

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Missing key | `ProviderError::NotConfigured` — "Provider is not configured"; not retried | The session fails at the first model call; configure the provider first | `crates/oi-kit-provider-types/src/errors.rs:9`; `retry.rs:109-118` |
| Invalid/expired key | `ProviderError::Authentication` — "Authentication error: {0}" from 401/403; not retried | Rotate the key; a retry loop will not rescue it | `errors.rs:12`; `http_status.rs:299-303` |
| Key resolution failure | `Required environment variable {name} is not set` when a `${VAR}` has no value, no default and `required: true` | The provider is unusable until the var is exported | `crates/goose/src/config/declarative_providers.rs:46-51` |
| Exhausted credits | `ProviderError::CreditsExhausted` — "Credits exhausted: {details}" from 402; not retried | Top up or fail over to another account | `errors.rs:50-52`; `http_status.rs:308-311` |
| GUI launch caveat | "A GUI-launched goose inherits none of the shell's exports" — the port's writer therefore emits `api_key_env` names that the shell rc files export, or `auth.command` | A key that works in the terminal can be invisible to goose Desktop | `omega/internal/autosvc/goose.go:18-32,57-59,342-349` |

## MCP / extension registration

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Registration point | Extensions are registered in `config.yaml` under `extensions:` (one block per server) — goose's own MCP client registration; there is no separate `mcp.json` | A new MCP server is a YAML edit, not a separate file to write | `documentation/docs/guides/config-files.md:131-147` |
| Supported types | `builtin`, `platform`, `stdio`, `streamable_http`; **"SSE is not supported; migrate old SSE configurations to `streamable_http`"** | An SSE-only MCP config fails to run | `config-files.md:147` |
| Per-extension fields | `bundled`, `display_name`, `enabled`, `name`, `timeout` (seconds, 300 in the documented examples), `type`, `available_tools` (empty = all tools) | Tool availability and per-server timeout are config-file decisions | `config-files.md:133-145,188-190` |
| stdio shape | `cmd` + `args` + `env_keys` + `envs` (e.g. `npx -y @modelcontextprotocol/server-filesystem /tmp`) | Env for the child is passed explicitly via `env_keys`/`envs` | `config-files.md:160-176` |
| streamable_http shape | `uri` + `headers` + `env_keys` + `envs` | Remote MCP servers are configured in the same file | `config-files.md:178-186` |
| Tool deferral | `GOOSE_TOOL_DEFERRAL: lookup` publishes MCP tool names up front and loads schemas on demand via `enable_tools`; `GOOSE_TOOL_DEFERRAL_ALWAYS_LOAD` keeps named tools eager (exact model-visible names, comma-separated, whitespace-insensitive) | Large MCP surfaces can be hidden until requested, changing what the model sees | `config-files.md:54-55,78`; `environment-variables.md` |
| Command search path | `GOOSE_SEARCH_PATHS` (JSON array) → built-in fallback paths → system `PATH`; extensions needing binaries resolve through this order | A missing binary in PATH fails the extension launch, not the session | `config-files.md:192-200`; `environment-variables.md:265` |
| Extension allowlist | `GOOSE_ALLOWLIST` — "Launch-time policy for extension installation links; requires control of the Desktop process environment" | Desktop extension-link installs can be restricted to a URL allowlist | `environment-variables.md:313` |

## How a provider is actually configured (the operator's "every provider" test)

goose accepts a provider through **four** distinct channels; all four are documented above and repeated here as the concrete answer:

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| 1. Environment variables | `GOOSE_PROVIDER`, `GOOSE_MODEL`, `GOOSE_PROVIDER__HOST` (custom base URL), `GOOSE_PROVIDER__API_KEY`, `GOOSE_PROVIDER__TYPE` | Zero-file configuration; overrides files for that process | `environment-variables.md:19-23,46-48`; `config-files.md:41` |
| 2. `config.yaml` providers block | `active_provider: <id>` + `providers.<id>.{enabled, configured, model}` | The file-based selection goose itself writes | `config-files.md:30-41`; `omega/internal/autosvc/goose.go:191-241` (exact YAML keys the port maintains) |
| 3. Declarative custom providers | One JSON file per provider at `<config_dir>/custom_providers/<id>.json`: `name`, `engine` (e.g. `openai`), `display_name`, `description`, `api_key_env` (env var **name**), `base_url`, `models[]` (`name`, `context_limit`, `supports_vision`, `reasoning`), `headers`, `supports_streaming`, `requires_auth` | This is the "any OpenAI-compatible provider" channel: an arbitrary base URL plus a model list | `crates/goose/src/config/declarative_providers.rs:218-248` (fixture `omega/tests/clientconf/goose/declarative_providers.rs`); `config-files.md` (custom_providers dir) |
| 4. `auth.command` | `auth: {command, timeout_seconds}` runs a command that prints the credential to stdout — mutually exclusive with `api_key_env` ("cannot set both apiKey and auth.command") | Supports credential helpers instead of env vars | `declarative_providers.rs:157-158,186-193`; `omega/internal/autosvc/goose.go:20-32` |
| Key name generation | For a custom provider with id `x`, goose stores the credential under `X_API_KEY` (id uppercased) and writes that name into `api_key_env` | A GUI launch needs that var exported (the port exports it via the shell rc files) | `declarative_providers.rs:139-141,195-209`; `omega/internal/autosvc/goose.go:57-59` |
| Literal keys | `DeclarativeProviderConfig` has **no literal-key field** — a JSON file with an inline `api_key` is not a shape goose reads | Any writer that inlines a key produces a provider that sends no Authorization header | `omega/internal/autosvc/goose.go:20-32`; `declarative_providers.rs` (fields enumerated) |
| Active provider requirement | Installing a provider file is not enough: goose "refuses to start a session without an active provider", so `active_provider` and the provider's `model` must also be set | A port that only writes the JSON files produces an unusable goose | `omega/internal/autosvc/goose.go:184-190`; `config-files.md:30-41` |

## Not established

- goose Desktop's own UI behaviours (settings modal, onboarding) are not in the
  repository and were not verified this session.
- No documented per-provider tier-transition behaviour (e.g. automatic
  downgrade on quota) beyond the OpenRouter/Tetrate note quoted above.
- `goose serve`/roaming/ACP endpoint behaviours were out of scope for this
  folder; only lock and allowlist notes recorded above were taken from source.