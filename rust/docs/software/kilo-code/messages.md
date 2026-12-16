# Kilo Code — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Interpretation used for this document

Kilo Code is an *AI client* (a fork of opencode): the `kilo` CLI/TUI, the VS Code and
JetBrains extensions, and a headless `kilo serve` HTTP API. Every string below is copied
from the TypeScript source (template verbs shown as `${…}`) or from the repo's own docs,
and the `Status` column names the family from `status-codes.md` that carries it: `exit`
(CLI process), `err` (typed error tag/code), `api` (Kilo's own HTTP API), `call` (upstream
status Kilo reads). Repo paths are relative to a checkout of `github.com/Kilo-Org/kilocode`
at commit `a360e0ee2a86c9bfab2aa46565dfe7e2571c75a1`, read 2026-12-14.

## Config loading — startup and warnings

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `err` / `exit 1` | `Config file at ${path} is not valid JSON(C)` + `: ${message}` where `message` is `\n--- JSONC Input ---\n${text}\n--- Errors ---\n${issues}\n--- End ---` and each issue is `${printParseErrorCode(e.error)} at line ${line}, column ${column}` followed by the offending source line and a `^` caret | A config file failed JSONC parsing. Trailing commas *are* allowed, so this means a real syntax error. | Fix the named file; the line/column pinpoints it. Nothing else in that file loads. | `packages/opencode/src/config/parse.ts:8-33` (diagnostic shape); formatter `packages/opencode/src/cli/error.ts:80-85`; expected text asserted in `packages/opencode/test/cli/error.test.ts:11-14,42-52`. |
| `err` / warning | `Config file at ${err.data.path} is not valid JSON(C)` (no `: message` when the detail is empty) | Same failure, converted into a non-fatal `Warning` for the config-warning list. | Same, but the run continues. | `packages/opencode/src/kilocode/config/config.ts:263-267`. |
| `err` / `exit 1` | `Configuration is invalid at ${path}` + `: ${message}` + one line per issue, `↳ ${issue.message} ${issue.path.join(".")}` | Schema decode of a config file failed. | Each issue line names a dotted key path; fix them. | `packages/opencode/src/cli/error.ts:111-119`; expected text in `packages/opencode/test/cli/error.test.ts:23-29`. |
| `err` / warning | `Configuration is invalid at ${path}: ${formatIssues(issues)}` where `formatIssues` maps each issue to `${issue.path.join(".")}: ${issue.message}` (or just the message at the root), joined by newlines | Same, as a warning. | Same; non-fatal. | `packages/opencode/src/kilocode/config/config.ts:268-278,283-291`. |
| `err` / warning | `Configuration is invalid at ${source}: ${detail}` where `detail` = `Unrecognized key${s}: ${keys.join(", ")}` | A key the V1 decoder drops and the V2 lowering does not consume — i.e. a probable typo. Probed per-key so the answer does not depend on the rest of the document. | Remove or rename the key. | `packages/opencode/src/config/config.ts:366-386`; key/issue text at `packages/opencode/src/kilocode/config/excess.ts:5-13`. |
| warning (log) | `tui keys in the main config are deprecated; move them to tui.json` (attached `path: ${source}`) | A config still carries the legacy `theme`, `keybinds` or `tui` keys. | Move them to `tui.json`; they are deleted from the loaded object. | `packages/opencode/src/config/config.ts:88-97`. |
| warning (log) | `ignored retired experimental.semantic_indexing config; use indexing.enabled instead` / `ignored retired experimental.codebase_search config` / `ignored retired experimental.shared_agent_board config; use the top-level shared_agent_board key instead` | A retired `experimental.*` flag is present. | Use the replacement key named in the message. | `packages/opencode/src/kilocode/config/config.ts:216-241`. |
| `err` / `exit 1` | `Config file at ${item} is invalid: ${text}` (or `Config file at ${item} is invalid` when there are no issues) | An agent or command markdown file has invalid frontmatter. | Fix the named file; the failure is also published as a session error event. | `packages/opencode/src/kilocode/config/config.ts:296-306`. |
| `err` / warning | `ConfigFrontmatterError` → `${message}` verbatim | Frontmatter parse failure. | Fix the file. | `packages/opencode/src/cli/error.ts:93-96`. |
| `err` / `exit 1` | `Directory "${dir}" in ${path} is not valid. Rename the directory to "${suggestion}" or remove it. This is a common typo.` | A config *directory* name is a known typo (e.g. `.opencode` for `opencode`). | Rename or remove it. | `packages/opencode/src/cli/error.ts:87-91`; expected text in `packages/opencode/test/cli/error.test.ts:15-19`. |
| warning (log) | `skipped config due to error` (attached `source`, `err`) | A config source failed and was skipped rather than aborting the load. | Read the source and the nested error. | `packages/opencode/src/kilocode/config/config.ts:333-341` (`caught`). |
| warning (log) | `skipped remote config due to error` (attached `url`, `err`) | Remote well-known org config could not be fetched/decoded. | Nothing required; the chain continues. | `packages/opencode/src/config/config.ts:741-746`. |
| warning (log) | `failed to load global config, using defaults` (attached `error`) | Global config raised a defect; the cached effect falls back to `{}`. | The run proceeds with defaults — not a hard failure. | `packages/opencode/src/config/config.ts:523-531`. |
| warning (log) | `KILO_PERMISSION contains invalid JSON, skipping` (attached `err`) | `KILO_PERMISSION` is not valid JSON. | Fix the env var; the permission overlay is dropped. | `packages/opencode/src/config/config.ts:1030-1035`. |
| warning (log) | `migrated bash permission to allow for existing user` (attached `path`) | The one-time bash-permission migration wrote `permission.bash: "allow"` into the highest-precedence global file. | Informational; idempotent via a marker file. | `packages/opencode/src/kilocode/config/config.ts:560-580`. |
| notification | Title `Move your opencode configuration`; body `Kilo no longer falls back to opencode configuration. Found opencode config at ${found[0]}${suffix}. Move it into a .kilo directory (project) or ${Global.Path.config} (global).`; action `Learn more` → `https://kilo.ai/docs/getting-started/settings` | A leftover `.opencode` config directory was detected. | Move the config; id `kilo.local.opencode-config-detected` is used for dismissal. | `packages/opencode/src/kilocode/config/config.ts:743-766`. |
| warning (log) | `Claude Code configuration migration failed` (attached `error`) | `KILO_EXPERIMENTAL_CLAUDE_MIGRATION` migration raised; it runs once with no automatic retry. | Re-run manually if wanted. | `packages/opencode/src/config/config.ts:452-462`; `packages/kilo-docs/pages/getting-started/settings/index.md` ("off by default and runs once, with no automatic retry"). |

## Config variable substitution

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `err` / warning | `environment references are not allowed in project config: "{env:VAR}"` | An *untrusted* (project-scope) config used `{env:…}`; there is no scoped form, so it is rejected outright. | Move the reference to global config, or hardcode a non-secret value. | `packages/opencode/src/config/variable.ts:62-69`. |
| `err` / warning | `file references cannot be resolved without a project scope: "{file:…}"` | Untrusted config used `{file:…}` with no `fileScope` supplied by the caller. | Caller-side guard; a normal project load always supplies a scope. | `packages/opencode/src/config/variable.ts:70-82`. |
| `err` | `blocked environment reference: "{env:VAR}"` | The variable name is on the secret deny-list (`KILO_SERVER_PASSWORD`, `KILO_SERVER_USERNAME`, `KILO_BROWSER_BROKER_URL`, `KILO_BROWSER_BROKER_TOKEN`). | Use a different variable. | `packages/opencode/src/config/variable.ts:87-93`; list at `packages/opencode/src/kilocode/config/variable.ts:19-24,28-30`. |
| `err` | `blocked file reference outside project config scope: "{file:…}"` | A `{file:…}` in untrusted config resolved outside the project root. | Keep the reference inside the project. | `packages/opencode/src/kilocode/config/variable.ts:31-43`. |
| `err` | `blocked file reference changed during read: "{file:…}"` | The path was swapped between `open()` and the inode check (TOCTOU guard). | Investigate the filesystem; do not retry blindly. | `packages/opencode/src/kilocode/config/variable.ts:55-62`. |
| `err` | `blocked process environment reference` | The resolved path matched `/proc/…/environ`. | Remove the reference. | `packages/opencode/src/kilocode/config/variable.ts:65`. |
| `err` | `bad file reference: "{file:path}" ${resolvedPath} does not exist` | A `{file:…}` target is missing (ENOENT). | Create the file or fix the path. | `packages/opencode/src/config/variable.ts:136-143`. |
| `err` | `bad file reference: "{file:path}"` | A `{file:…}` read failed for a non-ENOENT reason. | Check permissions/IO. | `packages/opencode/src/config/variable.ts:144-148`. |

## Provider / model selection

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `err` / `exit 1` | `Model not found: ${providerID}/${modelID}` + (if suggestions) `Did you mean: ${suggestions.join(", ")}` + `Try: \`kilo models\` to list available models` + `Or check your kilo.json provider/model names` | The selected model does not exist. | Run `kilo models`; correct `kilo.json`. Not retried. | `packages/opencode/src/cli/error.ts:59-72`; expected text in `packages/opencode/test/cli/error.test.ts:76-88`. |
| `err` (thrown form) | `Model not found: ${providerID}/${modelID}.${suggestions ? ` Did you mean: ${suggestions.join(", ")}?` : ""}${catalogError ? ` ${catalogError}` : ""}` | Same, as the raw error's `message` getter (note the trailing period and the `?`). | As above. | `packages/opencode/src/provider/provider.ts:1204-1206`. |
| `err` / warning | `No models are currently available.` | `modelsEmpty` was set on the model-not-found error (catalog came back empty). | Check the catalog/connection; the catalog-retry row in `behaviours.md` applies. | `packages/opencode/src/kilocode/provider/catalog-recovery.ts:18-22`. |
| `err` | `Failed to load the Kilo model catalog (${reason}). Check your connection and credentials.` where `reason` is `error.kind` or `HTTP ${error.status}` | The Kilo gateway model catalog could not be loaded. | Fix the connection/credentials; retriable per `catalog-recovery.ts`. | `packages/opencode/src/kilocode/provider/catalog-recovery.ts:14-18`. |
| `err` / `exit 1` | `Failed to initialize provider "${providerID}". Check credentials and configuration.` | Provider construction failed. | Fix credentials/config. | `packages/opencode/src/cli/error.ts:74-78`; expected text in `packages/opencode/test/cli/error.test.ts:91-93`. |
| `err` (thrown form) | `Failed to initialize provider: ${providerID}` | Same, raw error message. | As above. | `packages/opencode/src/provider/provider.ts:1219-1221`. |
| `err` | `No providers are available` | `ProviderNoProvidersError`. | Configure a provider or sign in. | `packages/opencode/src/provider/provider.ts:1228-1236`. |
| `err` / `api 404` | `MCP server "${name}" failed.` | An MCP server failed. | Check that server's config/auth. | `packages/opencode/src/cli/error.ts:48-52`; mirrored in `packages/tui/src/util/error.ts`. |

## Provider call failures (the messages Kilo relays)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `call` / `err` | `Provider response headers timed out after ${ms}ms` (error name `ProviderHeaderTimeoutError`) | Response headers did not arrive in time. Marked retryable; `metadata.timeoutMs` carries the value. | Retry; for OpenAI the default is 300 000 ms. | `packages/opencode/src/provider/error.ts:8-14`; default at `packages/opencode/src/provider/provider.ts:64,244`; classification at `packages/opencode/src/session/message-v2.ts:815-825`. |
| `call` / `err` | `Response decompression failed` (metadata `code: "ZlibError"`) | The response body could not be decompressed. Marked retryable unless the turn was already aborted. | Retry. | `packages/opencode/src/session/message-v2.ts:795-813`. |
| `call` / `err` | `Provider rate limit exceeded. Please try again shortly.` | A stream error frame with code `rate_limit_exceeded` and no usable message. Retryable. | Back off and retry. | `packages/opencode/src/provider/error.ts:129-138`. |
| `call` / `err` | `Quota exceeded. Check your plan and billing details.` | `insufficient_quota`. **Not** retryable. | Fix billing. | `packages/opencode/src/provider/error.ts:140-146`. |
| `call` / `err` | `To use Codex with your ChatGPT plan, upgrade to Plus: https://chatgpt.com/explore/plus.` | `usage_not_included`. Not retryable. | Upgrade the plan. | `packages/opencode/src/provider/error.ts:147-152`. |
| `call` / `err` | `Invalid prompt.` | `invalid_prompt`. Not retryable. | Fix the prompt. | `packages/opencode/src/provider/error.ts:154-159`. |
| `call` / `err` | `Server error.` | `server_is_overloaded` or `server_error`. Retryable. | Retry with backoff. | `packages/opencode/src/provider/error.ts:161-167`. |
| `err` | `Input exceeds context window of this model` | `context_length_exceeded` or an equivalent message match; also HTTP 413. Never retried. | Compact or shorten. | `packages/opencode/src/provider/error.ts:122-127,192`. |
| `err` | `Unknown error` | An `APICallError` with an empty message, no response body and no status code. | Inspect the nested cause. | `packages/opencode/src/provider/error.ts:47-52`. |
| `call` / `err` | `Unauthorized: request was blocked by a gateway or proxy. Your authentication token may be missing or expired — try running \`kilo auth login <your provider URL>\` to re-authenticate.` | HTTP 401 whose body is an HTML login page. | Re-authenticate. | `packages/opencode/src/provider/error.ts:66-70`. |
| `call` / `err` | `Forbidden: request was blocked by a gateway or proxy. You may not have permission to access this resource — check your account and provider settings.` | HTTP 403 with an HTML body. | Check account/provider settings. | `packages/opencode/src/provider/error.ts:71-74`. |
| `call` / `err` | `Please reauthenticate with the copilot provider to ensure your credentials work properly with Kilo.` | HTTP 403 from a `github-copilot` provider. | Re-run copilot auth. | `packages/opencode/src/provider/error.ts:38-41`. |
| `call` / `err` | `Google Gemini rejected this API key. Check its type and status in Google AI Studio. Replace a Standard key with a new auth key; if it is already an auth key, check its Gemini API access or create a replacement. Restricted Standard keys work only until September 2026. See https://kilo.ai/docs/ai-providers/gemini.` | Google returned 401 with the exact expected `AUTH_ERROR` string. | Replace the key. | `packages/opencode/src/kilocode/provider/error.ts:88-98`. |
| `err` / retry | `Provider is overloaded` | Any retryable error whose message contains `Overloaded`, or whose message contains `exhausted`/`unavailable`. | Retry with backoff; this is the string shown as the retry reason. | `packages/opencode/src/session/retry.ts:96,127-129`. |
| `err` / retry | `Too Many Requests` | A non-`APIError` failure whose message contains `too_many_requests`. | Retry with backoff. | `packages/opencode/src/session/retry.ts:126`. |
| `err` / retry | `Reconnected` | The offline wait completed and the attempt counter reset to 0. | Nothing; the run continues. | `packages/opencode/src/session/retry.ts:172`. |
| warning (log) | `waiting for network` (attached `sessionID`, `requestID`, `message`) | A retryable network failure is being held for reconnection. | Nothing; the session status becomes `offline`. | `packages/opencode/src/session/network.ts:363`; status set in `packages/opencode/src/kilocode/session/processor.ts:207-211`. |
| info (log) | `network restored` (attached `sessionID`, `requestID`) | Connectivity returned. | Nothing. | `packages/opencode/src/session/network.ts:384`. |

## Network error wording (offline guard)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `err` | `Request timed out` | A `DOMException` named `TimeoutError`, or `UND_ERR_HEADERS_TIMEOUT` / `ERR_SOCKET_CONNECTION_TIMEOUT`. | Retry. | `packages/opencode/src/session/network.ts:196-201,214`. |
| `err` | `Connection reset by server` | `ECONNRESET`. Treated as a *transient server-side* failure (normal backoff path), not a dead local network. | Retry through the normal retry path. | `packages/opencode/src/session/network.ts:190-193,203`; routing note at `packages/opencode/src/session/network.ts:212-219`. |
| `err` | `Connection refused` | `ECONNREFUSED`. | Check the endpoint; retry. | `packages/opencode/src/session/network.ts:204`. |
| `err` | `Host not found` | `ENOTFOUND`. | Check DNS/host. | `packages/opencode/src/session/network.ts:205`. |
| `err` | `DNS lookup failed` | `EAI_AGAIN`. | Retry. | `packages/opencode/src/session/network.ts:206`. |
| `err` | `Connection timed out` | `ETIMEDOUT` or `UND_ERR_CONNECT_TIMEOUT`. | Retry. | `packages/opencode/src/session/network.ts:207,211,213`. |
| `err` | `Network is unreachable` | `ENETUNREACH`. | Fix connectivity. | `packages/opencode/src/session/network.ts:208`. |
| `err` | `Host is unreachable` | `EHOSTUNREACH`. | Fix connectivity/routing. | `packages/opencode/src/session/network.ts:209`. |
| `err` | `Network is down` | `ENETDOWN`. | Fix connectivity. | `packages/opencode/src/session/network.ts:210`. |
| `err` | `Network socket failed` | `UND_ERR_SOCKET`. | Retry. | `packages/opencode/src/session/network.ts:212`. |
| `err` | `Network request failed` | A message containing `failed to fetch` or `fetch failed`. | Retry. | `packages/opencode/src/session/network.ts:224-226`. |
| `err` | `Network connection failed` | Anything else in the disconnected set. | Retry. | `packages/opencode/src/session/network.ts:227`. |

## Kilo gateway error codes

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `err` `PAID_MODEL_AUTH_REQUIRED` | Title `You need to sign in to use this model`; description `Sign in or create an account to access over 500 models, use credits at cost, or bring your own key.` | A paid model was selected without a signed-in Kilo account. | Sign in. **Not retryable.** | `packages/opencode/src/kilocode/kilo-errors.ts` (`KILO_ERROR_CODES`, `kiloErrorTitle`, `kiloErrorDescription`); non-retry at `packages/opencode/src/session/retry.ts:92`. |
| `err` `PROMOTION_MODEL_LIMIT_REACHED` | Title `You need to sign up to keep going`; description `Sign up for free to continue and explore 500 other models. Takes 2 minutes, no credit card required. Or come back later.` | Free-tier promotion cap reached. | Sign up or wait. **Not retryable.** | Same files. |
| `err` `INVALID_TOKEN` | Title `You've been signed out of Kilo`; description `Your Kilo session is no longer valid. Sign in again, then resend your message.` | The gateway rejected the stored credential. | Sign in again, resend. **Not retryable.** | Same files. |
| `err` (logged) | `session offline` (attached `sessionID`, `requestID`, `message`) | A Kilo/network failure is being held for reconnection. | Nothing; the UI shows the network message. | `packages/opencode/src/kilocode/session/processor.ts:201-205`. |

## `kilo run` (non-interactive)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `exit 1` | `--mini cannot be used with --command` | Mutually exclusive flags. | Drop one flag. | `packages/opencode/src/cli/cmd/run.ts:316`. |
| `exit 1` | `--mini must be used without the run subcommand` | `--mini` requires the bare `kilo mini …` form. | Use `kilo mini …`. | `packages/opencode/src/cli/cmd/run.ts:320`. |
| `exit 1` | `--mini cannot be used with --format json` | Interactive split-footer mode cannot emit raw JSON events. | Drop `--format json`. | `packages/opencode/src/cli/cmd/run.ts:328`. |
| `exit 1` | `Failed to change directory to ${args.dir}` | `--dir` could not be entered. | Fix the path. | `packages/opencode/src/cli/cmd/run.ts:365`. |
| `exit 1` | `File not found: ${filePath}` | A `--file` argument does not exist. | Fix the path. | `packages/opencode/src/cli/cmd/run.ts:388`. |
| `exit 1` | `Cannot attach local directory without a shared filesystem: ${filePath}` | `--attach` with a directory file argument. | Attach files only, or share the filesystem. | `packages/opencode/src/cli/cmd/run.ts:395`. |
| `exit 1` | `Cannot attach local file larger than 10 MiB or a special file: ${filePath}` | Attach size/special-file limit (`ATTACH_FILE_MAX_BYTES = 10 * 1024 * 1024`). | Use a smaller regular file. | `packages/opencode/src/cli/cmd/run.ts:65,405`. |
| `exit 1` | `You must provide a message or a command` | No prompt on argv, no command, and stdin gave nothing. | Pass a message/command or pipe input. | `packages/opencode/src/cli/cmd/run.ts:454`. |
| `exit 1` | `--fork requires --continue or --session` | `--fork` used alone. | Add `--continue` or `--session`. | `packages/opencode/src/cli/cmd/run.ts:465`. |
| `exit 1` | `Session not found` | `--continue`/`--session`/`--cloud-fork` found no matching session. | Pick an existing session. | `packages/opencode/src/cli/cmd/run.ts:535,560,782`. |
| `exit 1` | `Failed to resolve remote directory` | `--attach` could not resolve the remote directory. | Check the server/directory. | `packages/opencode/src/cli/cmd/run.ts:692`. |
| `exit 1` | `managed permission requires interactive approval; auto-rejecting` | A remote, managed permission request arrived during a non-interactive attach run. | Run interactively, or approve in the owning client. | `packages/opencode/src/cli/cmd/run.ts:1109-1113`. |
| `exit 1` | `run ended without an assistant message; the model returned no output` | The drain completed but no assistant output was produced. Deliberately not exit 0 so a caller cannot mistake an empty run for success. | Inspect the session; re-run. | `packages/opencode/src/cli/cmd/run.ts:1146`; documented at `packages/kilo-docs/pages/code-with-ai/platforms/cli.md:609`. |
| `exit 1` | any `FormatError`/`FormatUnknownError` text | The prompt request itself failed. | The formatted text is the provider/config error from the tables above. | `packages/opencode/src/cli/cmd/run.ts:94-96,1138-1140`. |
| JSON event | `{ "type": "error", "timestamp": <ms>, "sessionID": "<id>", "error": "<text>" }` written to **stdout** as one line | `--format json` error record; the same string is written to stderr by `UI.error` when the format is `default`. | Parse the JSON line; the `error` field is the message. | `packages/opencode/src/cli/cmd/run.ts:800-813` (emitter), `:931,963,1057,1110,1138,1148,1154` (emitters). |
| JSON event | `{ "type": <any>, "timestamp": <ms>, "sessionID": "<id>", ...data }` | Generic shape of every `--format json` record — the session event stream mirrored to stdout. | Handle unknown `type` values generically. | `packages/opencode/src/cli/cmd/run.ts:800-813`. |

## `kilo serve` and the HTTP API surface

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| stdout | `Warning: KILO_SERVER_PASSWORD is not set; server is unsecured.` | Starting the server with no password. | Set `KILO_SERVER_PASSWORD`. | `packages/opencode/src/cli/cmd/serve.ts:16`. |
| stdout | `kilo server listening on ${urls.bind}` / `  Local:   ${urls.local}` / `  Network: ${urls.network}` | Startup banner; `local` differs from `bind` only for wildcard binds (`0.0.0.0` → `localhost`, `::` → `::1`). | Use the printed URL. | `packages/opencode/src/cli/cmd/serve.ts:24-26`; URL shaping at `packages/opencode/src/kilocode/cli/server-urls.ts:28-39`. |
| `api 500` | `Unexpected server error. Check server logs for details.` with an `err_<8 hex>` `ref` | Unrecognised defect. | Quote the `ref`. | `packages/opencode/src/server/routes/instance/httpapi/middleware/error.ts:44-52`. |
| `api 503` | `Database is busy. Please try again in a moment.` with an `err_<8 hex>` `ref` | SQLite lock contention between local clients. | Retry shortly. | `packages/opencode/src/kilocode/database/sqlite-error.ts`; `middleware/error.ts:21-33`. |
| `api 409` | `Session is busy: ${sessionID}` | A second turn was requested on a busy session. | Wait or use another session. | `packages/opencode/src/server/routes/instance/httpapi/handlers/session-errors.ts:20-25`. |
| `api 400` | `{ "name": "BadRequest", "data": { "message": <truncated reason>, "kind": <kind> } }` for non-`/api/` paths, or the `InvalidRequestError` shape for `/api/` paths | Schema rejection of the request. Reason truncated at 1024 chars with a `… (N more chars)` suffix so payloads are never mirrored. | Read `data.message`. | `packages/opencode/src/server/routes/instance/httpapi/middleware/schema-error.ts:9-42`. |
| `api 401` | Response header `www-authenticate: Basic realm="Secure Area"` (empty body on the router middleware path) | Basic auth required and not satisfied. | Send credentials. | `packages/opencode/src/server/routes/instance/httpapi/middleware/authorization.ts:21,110-118`. |
| `err` / `exit 1` (startup) | `Database file is not writable: ${file}. Fix its permissions (chmod u+w "${file}") or point KILO_DB at a writable location.` | The startup WAL checkpoint cannot write. Kilo self-heals by `chmod` only for files it owns. | Fix permissions or repoint `KILO_DB`. | `packages/core/src/kilocode/db-preflight.ts:44-59`. |
| `err` / `exit 1` (startup) | `Database directory does not exist: ${dir}. Create it or point KILO_DB at an existing location.` | The DB's parent directory is missing. | Create it or repoint `KILO_DB`. | `packages/core/src/kilocode/db-preflight.ts:62-64`. |
| `err` / `exit 1` (startup) | `Database directory is not writable: ${dir}. SQLite must create WAL files next to the database. Fix its permissions or point KILO_DB at a writable location.` | WAL sidecars cannot be created. | Fix permissions. | `packages/core/src/kilocode/db-preflight.ts:65-67`. |
| warning (log) | `repaired read-only database file` (attached `file`) | Kilo chmod'ed a kilo-owned DB file back to writable. | Visible trail; investigate if it recurs. | `packages/core/src/kilocode/db-preflight.ts:38-53`. |
| `err` | `Failed to load remote config${remote ? ` from ${remote}` : ""}: the server returned a login page instead of JSON.` + `Authentication is missing or has expired (the endpoint is likely behind an SSO or identity-aware proxy).` + `Run \`kilo auth login ${url}\` to re-authenticate.` | `ConfigRemoteAuthError`. | Re-authenticate. | `packages/opencode/src/cli/error.ts:99-108`. |
| (empty output) | `""` — `UICancelledError` formats to the empty string | The user cancelled an interactive prompt. | Nothing; deliberately silent. | `packages/opencode/src/cli/error.ts:123-125`; `packages/opencode/test/cli/error.test.ts:104-106`. |

## Not established

- **Exact TUI/extension chrome text.** `packages/tui/src/util/error.ts` mirrors the CLI strings exactly (I verified the `ProviderModelNotFoundError`, `ProviderInitError`, `ConfigJsonError`, `ConfigDirectoryTypoError`, `ConfigFrontmatterError`, `ConfigInvalidError`, `MCPFailed`, `UICancelledError` branches), but I did not establish the surrounding banner/notification chrome, so only the message strings are claimed here.
- **i18n strings.** The VS Code extension ships full translation tables (`packages/kilo-vscode/webview-ui/src/i18n/*.ts`, e.g. `settings.config.source.envFile` = "KILO_CONFIG environment file"). I read only the English keys; no translated wording is claimed.
- **`kilo acp` protocol message texts.** I read `packages/opencode/src/acp/service.ts` only for auth-error classification; no ACP wire messages are claimed.
- **Streaming reasoning/tool-call rendering text.** `reasoning_display` / `terminal_command_display` / `code_edit_display` / `mcp_tool_display` values (`expanded`, `preview`, `headline`, `collapsed`) are documented in `packages/kilo-docs/pages/getting-started/settings/index.md`, but these are display *modes*, not messages, so they are recorded in `behaviours.md` rather than here.
- **Session compaction retry text.** The comment at `packages/opencode/src/session/compaction.ts:714-722` explains *why* an empty/truncated summary needs a visible retryable failure, but does not state the user-facing string; I did not find the literal text, so no row is claimed.