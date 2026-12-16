# Codex CLI — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

Repo paths are relative to a checkout of `github.com/openai/codex`, read 2026-12-13.
The repo's own `docs/` tree redirects user-facing topics to
`https://developers.openai.com/codex/...`, so most rows here are source-derived.

## Config resolution and precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| `CODEX_HOME` | `~/.codex` when unset. When set, the value **must exist and must be a directory** — it is canonicalised and the call errors otherwise. When unset, `~/.codex` is not required to exist. | A typo'd `CODEX_HOME` is a hard startup failure, not a silent fallback to `~/.codex`. | `codex-rs/utils/home-dir/src/lib.rs:13-64`; doc comment `codex-rs/core/src/config/mod.rs:5617-5624`. |
| Config file name | `config.toml`, always. There is no alternate extension and no directory-scope search other than `.codex/config.toml`. | — | `codex-rs/config/src/lib.rs:61` `CONFIG_TOML_FILE = "config.toml"`. |
| Layer stack (lowest → highest) | `package` (defaults embedded via `include_str!("../../defaults.toml")`) → `admin` (macOS managed preferences only) → `system` (`/etc/codex/config.toml`, or `%ProgramData%\OpenAI\Codex\config.toml`) → `cloud` (enterprise bundle fragments) → `user` (`${CODEX_HOME}/config.toml`) → `profile` (`${CODEX_HOME}/<name>.config.toml` when selected) → `cwd` (`${PWD}/config.toml`) → `tree` (parents up to root, `./.codex/config.toml`) → `repo` (`$(git rev-parse --show-toplevel)/.codex/config.toml`) → `runtime` (`-c` flags, UI model selector). | This is the authoritative precedence list, and it is **richer than a two-layer user/project split**. Project and repo layers are "loaded but disabled when untrusted". | `codex-rs/config/src/loader/mod.rs:160-186`; the embedded defaults at `mod.rs:212-230`; `/etc/codex/config.toml` at `mod.rs:123-127`. |
| `ConfigLayerStack` precedence mapping | A second, coarser view used by the stack itself: `LegacyManagedConfigTomlFromMdm` → `LegacyManagedConfigTomlFromFile` → `SessionFlags` (CLI overrides as dotted-path TOML writes) → `Project` → `User` profile → `User` → `EnterpriseManaged` → `System`. Layers are stored lowest-first so later layers fold over earlier ones. | Managed layers sit **above** project and session layers in the final stack. | `codex-rs/config/src/loader/README.md` "Layering model" (1-8). |
| Project-local config denylist | `openai_base_url`, `chatgpt_base_url`, `apps_mcp_product_sku`, `responses_api_metadata`, `model_provider`, `model_providers`, `notify`, `profile`, `profiles`, `experimental_realtime_webrtc_call_base_url`, `experimental_realtime_ws_base_url`, `otel` are **refused from a project's `.codex` directory** (still allowed from user, system, managed and runtime layers). The stated reason: "Project-local config comes from repository contents, so it should not get to choose where a user's credentials are sent or which local commands are run." | A `.codex/config.toml` in a cloned repo cannot redirect credentials or provider endpoints. This is the single most important routing-safety rule in the loader. | `codex-rs/config/src/loader/mod.rs:130-147` `PROJECT_LOCAL_CONFIG_DENYLIST`. |
| Project trust | Project layers are *loaded* even when the directory is untrusted, but **disabled** in the effective config. Layers with a `disabled_reason` are still surfaced for UI but ignored for `effective_config()` and origins. | An untrusted project contributes no settings but is still visible in the layer list. | `codex-rs/config/src/loader/mod.rs:173-176`; `README.md` "Layers with a `disabled_reason` are still surfaced for UI, but are ignored when computing the effective config and origins metadata." |
| Trust lookup order | Cwd entries — including an entry with **no** trust level — take precedence over repository-root entries. Each canonical spelling is tried before its original spelling. Windows keys are matched case-insensitively; POSIX keys stay case-sensitive. | A cwd row with an empty trust level still wins over a repo-root row, so it can shadow it. | `codex-rs/config/src/project_trust.rs:18-60` (comments at `:20-22`, `:34-52`). |
| Relative path resolution | `resolve_relative_paths_in_config_toml` resolves relative paths **against each layer's own base directory**. | A relative path in the user config is not re-interpreted against a project directory. | `codex-rs/config/src/loader/mod.rs:221-226`; same helper used for managed config at `loader/project_discovery.rs:18-33`. |
| Symlinked `CODEX_HOME` | Opt-in via `allow_symlinked_codex_home` in the *user* config only. A configured alias is preserved only when lexical normalisation did not change its target; project config is never consulted. | Symlinked homes are rejected by default. | `codex-rs/config/src/codex_home_symlink.rs:1-26`. |

## Malformed config

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Strict config | `--strict-config` (a `global` flag on `codex exec`, a flag on the TUI CLI) turns unknown keys into an error: `unknown configuration field \`dotted.path\``, with the source file and a text range. Implemented on `serde_ignored` + `serde_path_to_error`, so it catches keys serde would have silently dropped. | Without the flag, a typo'd key is silently dropped — the exact opposite default from the flag's name. | `codex-rs/cli/src/lib.rs`-style flag registration at `codex-rs/tui/src/cli.rs:31-32` and `codex-rs/exec/src/cli.rs:47-48`; the checker at `codex-rs/config/src/strict_config.rs:36-46, 126-174`. |
| Strict-config subcommand guards | `--strict-config` is rejected with `--strict-config is not supported for \`codex {subcommand}\`` on unsupported root subcommands, and separately on app-server subcommands. | Not every entry point can run strict mode. | `codex-rs/cli/src/main.rs:1148-1150`, `:1341-1343`, `:2396-2425`, `:2465-2485`. |
| Strict config also applies to cloud config | `CloudConfigBundleLayers::from_bundle_strict_config` validates enterprise-managed cloud fragments the same way; the test asserts "strict config should reject unknown fields". | Managed bundles get the same unknown-key discipline. | `codex-rs/config/src/cloud_config_bundle.rs:119-146`; test at `cloud_config_bundle_tests.rs:214-232`. |
| The `[tui]` section gets an extra pass | `serde_ignored` cannot observe keys consumed by the flattened notification settings, so `unknown_tui_toml_value_path` round-trips the TUI config and flags keys `Tui` does not serialise. | A key that survives serde is still checked. | `codex-rs/config/src/strict_config.rs:100-124`. |
| Feature keys | `unknown_feature_toml_value_path` flags unknown `features.*` keys against `codex_features::is_known_feature_key`. | Feature names are validated too, not just structural keys. | `codex-rs/config/src/strict_config.rs:175-…`; the `unknown_feature_toml_value_field` helper. |
| Bad TOML syntax | `config_error_from_toml_for_source` renders the serde/toml parse error with the source and range. | Exit 1 with `Error loading config.toml:\n…`. | `codex-rs/config/src/strict_config.rs:36-46`, `:75-96`. |

## Retry, backoff and transport fallback

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Local backoff curve | 200 ms initial, factor 2.0, up to ±10 % jitter. **Attempts 0 and 1 both use the initial delay** (`exp = 2^(attempt-1)` with `saturating_sub`). | The first two retries are both ~200 ms; doubling starts at attempt 2. | `codex-rs/async-utils/src/backoff.rs:7-17`; used at `codex-rs/protocol/src/error.rs:524-527`. |
| Retry policy is per-error, not per-call | `CodexErr::retry_policy()` returns `Never`, `ServerDirected`, `Backoff` or `FallBackToHttp`. `retry_delay(retry_count)` returns `None` for `Never` — i.e. a terminal error. | Classify the error before sleeping; `ServerDirected` deliberately has **no** local fallback delay. | `codex-rs/protocol/src/error.rs:531-597`; `:516-529` (doc: "Retryable errors use server advice when available and otherwise use exponential backoff with jitter. Callers enforce their own retry budgets."). |
| Server advice is authoritative when present | `ServerDirected` (`ServerOverloaded`, `PolicyCapacityUnavailable`, `RetryLimit`) uses `server_retry_delay()` only; `Backoff` uses `server_retry_delay().unwrap_or_else(|| backoff(n))`. | A server-sent `Retry-After` always wins; a missing one on `ServerDirected` means *no* retry. | `error.rs:522-528`; `server_retry_delay()` at `:606-612`. |
| Expired advice stays present as zero | `remaining_delay()` saturates to `Duration::ZERO` after the deadline instead of falling back to a local delay. | An expired `Retry-After` still forces an immediate retry rather than adding jittered delay. | `error.rs:606-612` (`RetryAfter::remaining_delay` in `codex-rs/http-client/src/retry_after.rs:50-55`). |
| Retry limits | `request_max_retries` default **4**, hard cap **100**. `stream_max_retries` default **5**, hard cap **100**. Both are per-provider fields (`[model_providers.<id>]`). `request_max_retries()`/`stream_max_retries()` clamp with `.min(cap)`. | A user-set value above 100 is silently clamped, not rejected. | `codex-rs/model-provider-info/src/lib.rs:75-84`, `:559-570`. |
| Retry counter reset on transport switch | Switching WebSocket→HTTP resets `retry_state.retries = 0`, but the server's deadline is honoured first (`sleep_until(retry_after.deadline())`). | A transport switch buys a fresh retry budget without bypassing the server's rate-limit window. | `codex-rs/core/src/responses_retry.rs:186-201`. |
| Unbounded connection retries | `Feature::UnboundedConnectionRetries` + `ConnectionFailed` + not `session_source.is_internal()` + not Bedrock ⇒ retry forever, doubling from 5 s to a 60 s ceiling, with the notice `Reconnecting... waiting for network`. | A specific opt-in feature turns the 5-retry stream budget into an unbounded one for connection failures only. | `codex-rs/core/src/responses_retry.rs:143-169`, `:31-33`. |
| Post-turn remote compaction retries | `MAX_POST_TURN_REMOTE_COMPACTION_RETRIES = 2` — post-turn remote compaction is capped at 2 retries regardless of the provider setting. | Background compaction cannot burn the whole budget. | `codex-rs/core/src/responses_retry.rs:34`, `:181-186`. |
| Content-filter guidance before retry | Sampling requests only: `content_filter_guidance` from the resolved model messages is recorded as a conversational item before the retry decision. | A content-filter retry is not a blind retry — the model is told what to avoid. | `codex-rs/core/src/responses_retry.rs:116-133`. |

## Timeouts

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Stream idle timeout | `stream_idle_timeout_ms`, default **300 000 ms (5 minutes)**, per provider. | A stream silent for 5 minutes is treated as a lost connection and retried. | `codex-rs/model-provider-info/src/lib.rs:75, 573-577`. |
| WebSocket connect timeout | `websocket_connect_timeout_ms`, default **15 000 ms (15 s)**. | — | `codex-rs/model-provider-info/src/lib.rs:82, 579-582` `DEFAULT_WEBSOCKET_CONNECT_TIMEOUT_MS = 15_000`. |
| Child process timeout | `run_command_stream`'s child is given a **10 second** grace before `CodexErrorDetails::Timeout`. | Shell tool calls longer than 10 s to exit are reported as a timeout. | `codex-rs/protocol/src/error.rs:167-168` (doc comment: "the spawned child process timed out (10s)"). |
| Credential export timeout | `DEFAULT_CREDENTIAL_EXPORT_TIMEOUT_MS = 30_000`. | A credential-export command that hangs blocks the request for 30 s. | `codex-rs/model-provider-info/src/lib.rs:77`. |
| AWS auth refresh timeout | `DEFAULT_AWS_AUTH_REFRESH_TIMEOUT_MS = 300_000` (5 min). | A refreshable AWS auth failure gets up to 5 minutes. | `codex-rs/model-provider-info/src/lib.rs:78`. |
| Long-retry wait threshold | `LONG_RETRY_WAIT = 10 s` — a first WebSocket retry only gets a user-visible notice when the delay is at least this. | Quiet fast reconnects; visible slow ones. | `codex-rs/core/src/responses_retry.rs:31`, `:203-207`, `:243-252`. |

## Streaming

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Two transports, one fallback | Responses API over WebSocket by default when `supports_websockets`, with an automatic fallback to HTTPS on `WebsocketMessageTooLarge`. | A request that is too large for the peer's message limit is not an error; it is a transport switch. | `error.rs:154-156, 581`; `codex-rs/model-provider-info/src/lib.rs:231-232`; `requires_http_fallback()` at `error.rs:509-512`. |
| Sticky routing token | `x-codex-turn-state` is captured from a *response header* on turn start and must be replayed on every subsequent request in that turn. | Dropping it breaks routing affinity for the turn. | `codex-rs/core/src/client.rs:175`, `:399-414` (doc: "the `x-codex-turn-state` sticky-routing token, which must be replayed for all requests within…"). |
| Other per-request headers | `x-codex-installation-id`, `x-codex-routing-hint`, `x-codex-parent-thread-id`, `x-codex-window-id`, plus `x-codex-ws-stream-request-start-ms`, `x-codex-beta-features` (comma-separated beta feature keys), `x-codex-guardian`, `x-openai-actor-authorization`. | These are part of the wire contract; a proxy that strips them changes behaviour. | `codex-rs/core/src/client.rs:173-183, 3162, 3191-3192`; `codex-rs/model-provider-info/src/lib.rs:88`. |
| Stream error events are typed | `StreamErrorEvent { message, codex_error_info, additional_details }`; `WarningEvent { message }`. | A consumer should read `codex_error_info` rather than parsing the message text. | `codex-rs/core/src/responses_retry.rs:212-224`; sent via `sess.send_event`. |
| `Error while reading the server response` vs `unexpected status` | A failure *after* the handshake is `ResponseStreamFailed`; a failure *at* the handshake is `UnexpectedStatus`. Both are `Backoff`, but the classification differs. | Where in the stream the break happened changes which error type carries it. | `error.rs:736-748` vs `error.rs:199-201`. |

## Concurrency, sessions and state

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Session/state location | `~/.codex/` (`CODEX_HOME`): `config.toml`, `.credentials.json`, `log/`, `history.jsonl`, sessions/rollouts. `cli_auth_credentials_store` chooses the credential backend. | State is one directory; pointing `CODEX_HOME` at a fresh dir starts from scratch. | `codex-rs/core/src/config/mod.rs:1003` (`CODEX_HOME/.credentials.json`), `:1064-1070` (`log_dir` defaults to `$CODEX_HOME/log`); `codex-rs/config/src/config_toml.rs:384` (`~/.codex/history.jsonl`). |
| Trust gates the git repo | `codex exec` refuses to run outside a trusted directory unless `--skip-git-repo-check` (or `--yolo`) is given: `Not inside a trusted directory and --skip-git-repo-check was not specified.` | The trust check is a *startup* gate, not a per-tool check. | `codex-rs/exec/src/lib.rs:751`, `:1126-1133`. |
| Trust levels are per project, stored in `CODEX_HOME/config.toml` | `ConfigEditsBuilder::set_project_trust_level` patches the user config; a project already marked `Untrusted` refuses `--trust` with `{trust_key} is marked as untrusted. Update its trust setting first.` | Trust is sticky state in the *user* config, not in the project. | `codex-rs/exec/src/lib.rs:598-613`; `codex-rs/core/src/config/mod.rs:2737` ("Patch `CODEX_HOME/config.toml` project state to set trust level."). |
| Execpolicy warnings gate startup | `check_execpolicy_for_warnings` failure prints `Error loading rules:\n{}` and exits 1. | A bad rules file is fatal, not a warning. | `codex-rs/exec/src/lib.rs:726-733`. |
| `--ignore-user-config` / `--ignore-project-config` | `LoaderOverrides` flags that drop those layers; `--worktree` refuses to combine with `--ignore-user-config`. | Layers can be suppressed individually, which changes the effective precedence. | `codex-rs/config/src/loader/mod.rs:246-255`; `codex-rs/exec/src/lib.rs:367`. |
| Concurrent-turn admission | `TurnAdmissionState` and `StartIfIdleSubmission` / `SteerSubmission` / `SuspendTurnOutcome` / `RecoverTurnRequest` exist as first-class protocol types, and a turn that cannot accept same-turn steering returns `ActiveTurnNotSteerable { turn_kind }`. | Codex has an explicit admission protocol rather than a simple busy flag. | `codex-rs/core/src/lib.rs:22-31`. |
| Managed hooks | `allow_managed_hooks_only = true` is only honoured in `requirements.toml`; setting it in `config.toml` does not enable managed-hooks-only mode. Requirements layers are collected in ascending precedence and merged with field-specific handling for hooks, rules, deny-read permissions and remote sandbox config. | Admin policy overrides project hooks, but only if declared in the right file. | `docs/config.md` (the repo's only substantive config doc); `codex-rs/config/src/loader/mod.rs:134-158`. |
| Residency / attestation | `set_managed_residency_requirement` / `read_managed_residency_requirement` hold a process-wide requirement loaded from managed config; agent spawn failures are annotated with bounded `AgentErrorContext` values (`ExecutionCapacity`, `ResidencyCapacity`, `RegistryCapacity`, `DuplicatePath`, `NicknameUnavailable`, `ManagerUnavailable`, `RuntimeShutdown`, `ForkHistory`, `ChildStartup`, `InputAdmission`) — first annotation wins. | A subagent spawn failure carries a machine-readable origin, not just a string. | `codex-rs/model-provider-info/src/lib.rs:60-72`; `codex-rs/protocol/src/agent_error.rs:7-21`. |

## Provider keys and auth

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| `env_key` per provider | `[model_providers.<id>] env_key = "…"`. Resolution reads the variable and treats an **empty or whitespace-only** value as missing. | An exported-but-empty key is an error, not a silent pass. | `codex-rs/model-provider-info/src/lib.rs:178-182, 537-556`. |
| `env_key_instructions` | Free-text shown after `Missing environment variable: \`X\`.` — the provider's own remedy, appended verbatim. | A provider can ship its own fix instructions. | `codex-rs/model-provider-info/src/lib.rs:182`, `:544-552`. |
| Auth-mode exclusivity | `provider auth cannot be combined with {env_key, experimental_bearer_token, requires_openai_auth}`; `provider aws cannot be combined with {env_key, experimental_bearer_token, auth, requires_openai_auth, and supports_websockets}`. | These are load-time rejections with explicit messages, so a config that mixes them fails fast. | `codex-rs/model-provider-info/src/lib.rs:374-400, 421-446`. |
| `aws.credential_export` vs `aws.profile` | Mutually exclusive; `aws.auth_refresh.command` must be exactly `aws` and non-empty. | — | `codex-rs/model-provider-info/src/lib.rs:409-425`. |
| `experimental_bearer_token` discouraged | Inlining a bearer token in config is documented as discouraged in favour of `env_key` "for security reasons", but supported for programmatic use. | — | `codex-rs/model-provider-info/src/lib.rs:184-186`. |
| `requires_openai_auth` | When true, the user is shown a login screen on first run and credentials are stored via `cli_auth_credentials_store`; when false (default) the key comes from `env_key` and no login screen appears. | This is the switch between interactive-login and env-key providers. | `codex-rs/model-provider-info/src/lib.rs:232-237`. |
| Cloud vs local login check | "Cloud checks the saved ChatGPT login at connection time. The local check prefers `CODEX_API_KEY` and can clear the saved login on a mismatch." | Local and cloud modes disagree about *when* a bad credential is detected. | `codex-rs/exec/src/lib.rs:737-747`. |
| Retry-after-unauthorized | A dedicated `PendingUnauthorizedRetry` flow refreshes the token and retries once, distinguishing a `retry_after_unauthorized` flag from a general recovery mode/phase. | 401 gets exactly one refresh+retry, and `Retry-After` on a 429 does not restart the WebSocket retry loop for the same request. | `codex-rs/core/src/client.rs:921-922`, `:3507-3567`, `:2015-2065`, `:2257-2287`, `:2509-2599`. |
| URL validation | `validate_endpoint_url(url, "usage_url")` rejects bad provider URLs; `usage_url`/`model_catalog_url` "requires a custom provider" when the name matches built-in auth. | A mis-set URL is a load-time error with a named field. | `codex-rs/model-provider-info/src/lib.rs:370-376`. |
| Bedrock-specific carve-outs | Unbounded connection retries exclude Bedrock; a `aws` provider cannot enable `supports_websockets` (SigV4 not yet supported on the upgrade). | Bedrock behaves differently from every other provider in the retry path. | `codex-rs/core/src/responses_retry.rs:146-152`; `codex-rs/model-provider-info/src/lib.rs:378-382`. |
| GCP/Vertex derivation | `project_id`/`location` on the built-in GCP provider take precedence over `GOOGLE_CLOUD_PROJECT`/`GOOGLE_CLOUD_LOCATION`; location defaults to `global`. `credential_file` overrides `GOOGLE_APPLICATION_CREDENTIALS` **in the auth command's environment only**. | Config beats env for the endpoint, but the credential file override is scoped to one subprocess. | `codex-rs/model-provider-info/src/lib.rs:192-202`. |

## Headers and body limits

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| `Retry-After` parsing | Accepts non-negative integer seconds **or** an HTTP date (`httpdate`). Wall-clock time is sampled before parsing "so a scheduling pause cannot shorten the server's deadline"; `deadline()` exposes the original instant and `remaining_delay()` saturates at zero. | Pass deadlines, not durations, between components. | `codex-rs/http-client/src/retry_after.rs:1-55`. |
| Error body truncation | `UNEXPECTED_RESPONSE_BODY_MAX_BYTES = 1000`, truncated on a char boundary with a trailing `...`. A structured `error.message` is preferred over the raw body. | A long provider error is silently cut; do not rely on the tail being present. | `codex-rs/protocol/src/error.rs:808, 819-838, 866-880`. |
| Body read failures do not hide status | If the bounded body read fails, the HTTP status and retry advice are still returned; only `ResponseTooLarge` and `Policy` errors short-circuit. Comment: "Keep bounded diagnostic-body failures from hiding HTTP auth/retry status." | A body-read failure never loses the status code. | `codex-rs/http-client/src/transport.rs:216-227`, `:245-264`. |

## Not established

- **A published user-facing behaviour doc.** The repo's `docs/config.md`, `docs/exec.md`,
  `docs/example-config.md`, `docs/sandbox.md`, `docs/slash_commands.md` and
  `docs/authentication.md` are one-to-three-line stubs pointing at
  `https://developers.openai.com/codex/...`. Those pages were not fetched, so anything
  only documented there is not recorded here.
- **Concurrency limits for the interactive TUI and app-server** (max parallel turns,
  per-session serialisation). The protocol types above exist, but I did not read the
  admission implementation, so no numeric limit is claimed.
- **`RateLimitSnapshot` provenance.** Which header or body populates it, and how
  `rate_limit_reached_type` maps to the message, were not traced.
- **Where each upstream status becomes `ModelNotFound` / `BadRequest` / `Unauthorized`.**
  That mapping is in `codex-rs/codex-client` and provider code not checked out here.
- **Compaction/checkpoint policy details.** `codex-rs/core/src/compact*.rs` is large and
  only the retry-relevant parts (`CompactPhase::PostTurn`, the 2-retry cap) were read.