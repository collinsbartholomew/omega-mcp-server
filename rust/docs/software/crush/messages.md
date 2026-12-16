# Crush — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Every string below is copied from the Go source (format verbs shown as `%s`, `%d`,
`%q`) or from the markdown docs. Repo paths are relative to a checkout of
`github.com/charmbracelet/crush`, read 2026-12-13.

## Startup / configuration

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| exit 1 | `failed to load config from paths %v: %w` | A config file in the discovered path list could not be read or parsed. `%v` is the ordered list of candidate paths. | Read the nested cause; it is one of the `invalid JSON in config file %s` / `failed to load shell config %s` / `shell config %s produced invalid JSON` errors below. | `internal/config/load.go:256`. |
| exit 1 | `failed to open config file %s: %w` | The file exists but could not be opened (permissions, I/O). Missing files are skipped silently, so this is not "file absent". | Fix permissions or remove the file. | `internal/config/load.go:1360-1363`. |
| exit 1 | `invalid JSON in config file %s` | A `crush.json` / `.crush.json` / `.crush/crush.json` in the discovery set is not valid JSON. | Validate the named file. Nothing else is loaded. | `internal/config/load.go:1381-1384` (project configs) and `internal/config/load.go:276` (workspace `<data-dir>/crush.json`). |
| exit 1 | `failed to load shell config %s: %w` | A `crushrc` / `.crushrc` / plugin `.sh` script failed while being interpreted by the built-in shell. | Read the nested error; it names the failing script. | `internal/config/load.go:1372-1375`. |
| exit 1 | `shell config %s produced invalid JSON` | The `crushrc` ran, but its builtins marshalled to something that is not valid JSON. A defect in the script rather than a syntax error in it. | Fix the script; validate the JSON it emits. | `internal/config/load.go:1376-1379`. |
| exit 1 | `failed to configure providers: %w` | `configureProviders` failed. | Read the nested `invalid API key format for provider %s` / `not a valid bedrock api key` / `not a valid vercel api key` / `failed to create request for provider %s` / `env %s` errors. | `internal/config/load.go:356`. |
| exit 1 | `failed to configure selected models: %w` | `resolveSelectedModels` failed. | Contains `model %q not found for provider %q` and `model %q does not support reasoning effort %q, accepted values: %s` (`internal/config/config.go:1295,1304`). Correct the model name or effort level. | `internal/config/load.go:371`. |
| exit 1 | `invalid hook configuration: %w` | `hook %s: unknown event`, `hook %s[%d]: command is required`, `hook %s[%d]: matcher is only supported on tool events`, `hook %s[%d]: invalid matcher regex %q: %w`. | Fix the named hook. Validated after *all* merging, including workspace hooks. | `internal/config/load.go:293`; `internal/config/hooks.go:19,30,36,39`. |
| exit 1 | `invalid tool configuration: %w` | `ValidateCustomTools` failed. | Fix the named custom tool. | `internal/config/load.go:296`. |
| exit 1 | `invalid prompt configuration: %w` | `ValidatePrompts` failed. | Fix `options.prompts`. | `internal/config/load.go:300`. |
| exit 1 | `invalid coreutils configuration: %w` | `ValidateCoreutils` failed. | Fix the coreutils list. | `internal/config/load.go:304`. |
| exit 1 | `invalid default mode configuration: %w` | `ValidateDefaultMode` failed. | Fix the default mode. | `internal/config/load.go:308`. |
| exit 1 | `invalid auto-summarize configuration: %w` | `ValidateAutoSummarizeThreshold` failed. | Fix the threshold. | `internal/config/load.go:312`. |
| exit 1 | `failed to update preferred %s model: %w` | A model selection that fell back from the user's saved choice could not be persisted. | Read the nested error; the user's saved choice is NOT overwritten. | `internal/config/load.go:415-417` `persistFallbacks`. |
| (warn, not fatal) | `Continuing with the previously known providers` | The provider catalog / provider load returned an error but at least one provider is still known. | Informational: Crush continues with the stale set. | `internal/config/load.go:336-341` (`slog.Warn`). |
| (warn, not fatal) | `No providers configured` | `cfg.IsConfigured()` is false. Load *succeeds* and returns the store. | The TUI opens in an unconfigured state. Do not treat this as a hard failure of the run. | `internal/config/load.go:359-362` (`return store, nil`). |
| (warn, not fatal) | `No signed-in provider yet, sign in to one of the configured providers` | A provider exists but the current selection resolved to nothing usable (signed out, or the catalog is down). Load succeeds. | Sign in; the user's saved model choice is preserved. | `internal/config/load.go:376-380`. |
| (warn, not fatal) | `Found both a JSON config and a crushrc in the same directory; merging with crushrc taking precedence` | Both formats coexist in one directory and define overlapping top-level keys. `%s` (the conflicting key list) is attached as `conflicting_keys`. | Remove the duplicate keys from one file. Disjoint coexistence is intentional and does not warn. | `internal/config/load.go:1427-1433`. |
| (warn, not fatal) | `No git repository detected in working directory, will limit file walk operations` | The working directory is not in a git worktree. | `ls` and completions are silently capped at `depth=2` / `items=100`. | `internal/config/load.go:314-322`. |
| (warn, not fatal) | `Detected Apple Terminal, enabling transparent mode` | Running under Apple Terminal. | Transparency is forced on unless already set. | `internal/config/load.go:323-326`. |
| (warn, not fatal) | `Ignoring reasoning options for a model that does not declare reasoning support` | The selected model carries `reasoning_effort`/`think` but does not declare reasoning. Attached `hint`: `set "reasoning": {"thinking": "toggleable"} on the model if it reasons`. | Fix the selection or the model metadata. The options are dropped. | `internal/config/load.go:1244-1253`. |
| (warn, not fatal) | `Malformed tool call JSON from provider, replacing with empty object` | A tool call's input argument was not valid JSON. | The call proceeds with `{}`; expect the tool to fail or ask for input. Attached fields `tool`, `id`, `input_len`. | `internal/agent/agent.go:3453-3461` `sanitizeToolInput`. |

## `crush run` (non-interactive)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| exit 1 | `no prompt provided` | Neither positional args nor piped stdin produced a prompt. | Pass a prompt or pipe input. | `internal/cmd/run.go:88` `return fmt.Errorf("no prompt provided")`. |
| (stderr) | `Failed to read from stdin` | Stdin could not be read. | Logged as an error and returned; exit 1. | `internal/cmd/run.go:82-85`. |
| (stderr) | `warn: %s` | A version mismatch between the client and the running server it attached to. | Non-fatal. The text comes from `workspace.ServerVersionWarning`. | `internal/cmd/run.go:110-112`. |
| (flag help) | `Reasoning effort for the model (e.g. low, medium, high). Levels depend on the model; unsupported values are rejected with the accepted values listed` | The documented contract for `--reasoning-effort`. | The rejection itself is `model %q does not support reasoning effort %q, accepted values: %s`, or `model %q does not support reasoning effort`, or `model %q not found for provider %q`. | `internal/cmd/run.go:188`; `internal/config/config.go:1292-1307`. |

## Provider / model errors seen by the user in a turn

These are the *terminal* title + detail pair written onto the assistant message
(`AddFinish(reason, title, detail)`).

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `canceled` | `User canceled request` | Ctrl+C / signal / queued-prompt injection cancelled the turn. | Do not retry. | `internal/agent/agent.go:1452-1453`. |
| `content_filter` | `The provider's safety classifier refused this response. Rephrase the request or try a different model.` | The safety classifier stopped the response and the refusal retry budget is spent. Default title written alongside is `Refused`. | Rephrase or change model. Retrying verbatim wastes the budget (it retries exactly once). | `internal/agent/refusal_retry.go:11` (`refusalMessage`), `internal/agent/refusal_retry.go:70-77` (`Title: "Refused"`, `TransientError`), `internal/agent/agent.go:1449-1451`. |
| `error` | `Request timed out` (log) / `LLM request timed out after %s` / `The model did not respond within %s.` | The per-request deadline expired. The user message always ends with the hint: `Increase the limit with "option request-timeout SECONDS" or set it to 0 to disable the timeout.` | Raise `options.request_timeout` or disable it. Note this error is marked **retryable** by Crush itself (`IsRetryable() { return true }`). | `internal/agent/request_guard.go:24-31` (four wording variants), `request_guard.go:36-60` (`userMessage`), `request_guard.go:53-55`; surfaced at `internal/agent/agent.go:1454-1456`. |
| `error` | `LLM stream sent no first part within %s` / `The model did not send any data within %s.` | First-part (prefill/thinking) budget expired. | Same hint as above. | `internal/agent/request_guard.go:28` (`timeoutFirstPart`). |
| `error` | `LLM stream received no data for %s` / `The model stopped sending data for %s.` | The stream went silent after starting. | Same hint as above. | `internal/agent/request_guard.go:29` (`timeoutIdle`). |
| `error` | `LLM stream sent only keepalives for %s` / `The connection stayed open but the model sent nothing for %s.` | The stream stayed open but sent only keepalives for the stall budget. | Same hint as above. | `internal/agent/request_guard.go:30` (`timeoutStalled`). |
| `error` | `Unauthorized` | A 401 from the provider for a model that authenticates by OAuth. | Sign in again. Detail: `Please sign in to %s again. You can also run "crush login %s --force".` (`%s` = provider name, then provider ID). | `internal/agent/agent.go:1457-1458`; `internal/agent/agent.go:3470-3474`. |
| `error` | `Copilot model not enabled` | The provider literally returned `The requested model is not supported.` (a Copilot-specific string Crush matches exactly). | Detail: `%q is not enabled in Copilot. Go to the following page to enable it. Then, wait 5 minutes before trying again. %s` where the last `%s` is a hyperlink to `https://github.com/settings/copilot/features`. | `internal/agent/agent.go:1459-1470`. |
| `error` | `Provider Error` (default title) | A `fantasy.ProviderError` whose `Title` was empty, or any error that is neither cancel/refusal/timeout/provider/transport. Detail is the provider's own `Message`, or `err.Error()`. | Read the detail. | `internal/agent/agent.go:1472` `cmp.Or(stringext.Capitalize(providerErr.Title), defaultTitle)` with `const defaultTitle = "Provider Error"` (`internal/agent/agent.go:1447`). |
| `error` | Capitalised provider title (e.g. `Rate Limit`, `Overloaded`) | A `fantasy.ProviderError` that carried a title; Crush title-cases it and passes the message through. | Treat the message as authoritative; this is the bridge relaying the provider's own words. | `internal/agent/agent.go:1466-1468`. |
| `error` | Transport error title + message | The failure was a transport-level error, wrapped by `fantasy.NewTransportError(err)`. | Fix connectivity. | `internal/agent/agent.go:1472-1474` + `fantasy.IsTransportError`. |
| `channel` | `Something went wrong while handling your message. Please try again.` | A channel-originated turn failed and there is no caller watching the error. | Sent as a channel reply so the sender is not left hanging. | `internal/agent/agent.go:1496-1499` `channelErrorReplyWanted`. |

## Agent-loop messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| (log) | `Provider request failed, retrying` | The SDK retried a provider call. Fields attached: `retry_delay`, `status_code`, `title`, `message`. Streamed content is reset before the retry so the two attempts do not concatenate. | Read `status_code` to classify. On the final attempt the partial content is left in the message as context beneath the error. | `internal/agent/agent.go:1269-1277`; `internal/agent/agent.go:3434-3445` `providerRetryLogFields`. |
| (log) | `Failed to reset message on retry` | The DB write that clears partial streamed content failed. | The message may contain concatenated partial output; treat its text as suspect. | `internal/agent/agent.go:1276-1278`. |
| (log) | `Provider safety classifier refused the response` | A content-filter finish was seen. `retrying` field says whether the refusal budget allowed another attempt. | One retry per turn. | `internal/agent/refusal_retry.go:63-66`. |

## Tool and plugin messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `error` | `Failed to fetch URL: %s` / `Request failed with status code: %d %s` / `Failed to read response body: %s` | The `fetch` tool could not complete. | Read the status; do not re-fetch unchanged. | `internal/agent/tools/fetch.go:116,118-123,125`. |
| `error` | `request failed with status code: %d` | The `fetch_helpers` helper variant. | As above. | `internal/agent/tools/fetch_helpers.go:55-57`. |
| `error` | `Failed to download from URL: %s` / `Request failed with status code: %d %s` / `Failed to create output file: %s` | The `download` tool could not complete. | Read the status. | `internal/agent/tools/download.go:137-147`. |
| `error` | `DuckDuckGo is rate-limiting this machine. Do not retry or rephrase; wait a few minutes or fetch known URLs directly` | DuckDuckGo served the anomaly challenge, either as HTTP 202 or as a 200 containing `anomaly-modal`, `/anomaly.js`, or `Unfortunately, bots use DuckDuckGo too`. | Wait out the limit. Never rephrase and retry in a loop — that is the behaviour Crush explicitly calls out. | `internal/agent/tools/search.go:49-55, 92-110`. |
| `error` | `search failed with status code: %d` | Any other non-200 from DuckDuckGo. | — | `internal/agent/tools/search.go:96-98`. |
| `error` | `%s not found. If it is private, export GITHUB_TOKEN with access to it` | GitHub API answered 404. | Distinguish "does not exist" from "not readable". | `internal/plugins/github.go:158-160`. |
| `error` | `%s rejected the credentials in GITHUB_TOKEN or GH_TOKEN (401)` | GitHub API answered 401. | Replace the token. | `internal/plugins/github.go:161-163`. |
| `error` | `%s rate limit reached. Export GITHUB_TOKEN to raise it: %s` | GitHub answered 403/429 with "rate limit" in the body. | Export a token. | `internal/plugins/github.go:164-166`. |
| `error` | `%s refused the request (403): %s` | GitHub answered 403 without a rate-limit body. | Read the snippet. | `internal/plugins/github.go:167`. |
| `error` | `%s returned %s: %s` | Any other non-200 from GitHub. | — | `internal/plugins/github.go:168`. |
| `error` | `docker mcp is not available, please ensure docker is installed and 'docker mcp version' succeeds` | The Docker MCP bridge cannot be used. | Install/repair Docker. | `internal/config/docker_mcp.go:87`. |

## HTTP API response bodies (JSON)

The API always answers errors as `{"message": "…"}` (`proto.Error`) with the HTTP status
from `status-codes.md`.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| any error | `{"message": "<err.Error()>"}` | The body shape for every non-2xx API answer. | Decode `message`; the human-readable cause is always there. | `internal/server/proto.go:1078-1083` `jsonError` → `json.NewEncoder(w).Encode(proto.Error{Message: message})`. |
| 400 | `failed to decode request` | The request body was not valid JSON / not the expected struct. | Fix the body. Repeated verbatim at ~40 endpoints. | `internal/server/config.go:17,35,53,71,89,125,186,257,290,343,364,382,411,483,507,522,569,573,…` |
| 400 | `name is required` | A config mutation with no name. | Supply the name. | `internal/server/config.go:261,294,347,466,573`. |
| 400 | `failed to set config field: status code %d` | Client-side view of a 400 from `/config/set`. | Fix the field/value. | `internal/client/config.go:25-27`. |
| 400 | `failed to remove config field: status code %d` | Client-side view of `/config/remove`. | Fix the field name. | `internal/client/config.go:41-43`. |
| 400 | `failed to update preferred model: status code %d` | Client-side view of `/config/model`. | Fix the model. | `internal/client/config.go:58-60`. |
| 400 | `failed to set compact mode: status code %d` | Client-side view of `/config/compact`. | Fix the flag. | `internal/client/config.go:74-76`. |
| 400 | `failed to set provider API key: status code %d` | Client-side view of `/config/provider-key`. | Fix the key. | `internal/client/config.go:121-123`. |
| 400 | `failed to import copilot: status code %d` | Client-side view of `/config/import-copilot`. | Fix the copilot credentials. | `internal/client/config.go:135-137`. |
| 400 | `failed to refresh OAuth token: status code %d` | Client-side view of `/config/refresh-oauth`. | Re-auth. | `internal/client/config.go:159-161`. |
| 400 | `status code %d: %s` (also `status code %d` with no body message) | The generic `checkStatus` failure text for any non-200 reply, used by most client calls. | The `%s` is the server's own `proto.Error.Message`. | `internal/client/errors.go:44-50`. |
| 403 | `host not allowed: connect via localhost, an IP address, or the host the server listens on` | DNS-rebinding guard on a TCP listener. | Fix the `Host`. | `internal/server/cross_origin.go:30-32`. |
| 403 | `cross-origin requests are not allowed` | `Origin`/`Sec-Fetch-Site` showed a cross-site request. | Be same-origin. | `internal/server/cross_origin.go:38`. |
| 404 | `not found` (sentinel text) | `ErrNotFound` — the server answered 404 for a workspace-scoped call. | Re-register; do not retry the same ID. | `internal/client/errors.go:16-19, 52-56`. |
| 409 | `server busy` (sentinel text) | `ErrServerBusy` — the server refused to stand down while hosting workspaces. | Keep using the server. | `internal/client/errors.go:21-24`; `internal/client/client.go:135-146`. |
| 409 | `server shutdown failed: %s` | Either control command was declined. | Read the wrapped sentinel. | `internal/client/client.go:139, 168`. |
| 413 | `theme request is too large` | Theme body exceeded the limit. | Shrink it. | `internal/server/theme.go:41`. |
| 500 | `failed to render docs` / `failed to render spec` | The `/v1/docs/` handlers could not produce output. | Non-retryable in practice; it is a server-side render failure. | `internal/server/docs.go:27,36`. |
| 503 | `server is shutting down` (sentinel text) | `ErrServerShuttingDown`. | Start a replacement server and retry there. | `internal/client/errors.go:25-28`; `internal/proto.go:29`. |
| health | `server health check failed: %s` | `GET /health` did not answer 200. | The `%s` is the response status line. | `internal/client/client.go:99-101`. |

## Not established

- **The `charm.land/fantasy` error strings.** Crush relays `fantasy.ProviderError.Title`
  and `.Message` through verbatim, but the SDK is a Go module dependency
  (`go.mod:11`, `charm.land/fantasy v0.48.4`) that is not vendored in this repository, so
  the exact set of titles/messages the SDK can produce (and which of them it retries)
  could not be read here. `https://charm.land/fantasy` was not reachable from this
  machine. Every row above is Crush's own wrapper text, which is what a reader of a
  Crush session actually sees, but the substrings to match on the *provider* side are
  not established.
- **Any UI-rendered toast/spinner strings** beyond those written by `AddFinish` and the
  slog calls listed above. The Bubble Tea UI composes messages from these values, but
  the exact rendered lines were not enumerated.
- **`crush login` subcommand messages.** The OAuth path (`internal/oauth/…`) was not
  read end-to-end; only the two OAuth strings that surface elsewhere were captured
  (`invalid authorization state`, `internal/oauth/generic/browser.go:267` and the 400 on
  the callback page, `internal/oauth/callback/page.go:173`).