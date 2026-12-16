# Crush — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

## Interpretation used for this document

Crush is an *AI client*, so it has no upstream provider HTTP status code of its own to
mirror. Three families of "own status" are used here, and each row says which family it
belongs to:

1. **`exit`** — the process exit code the `crush` CLI returns to a shell or a wrapper.
2. **`api`** — the HTTP status codes of the *local* Crush HTTP API (`crush server` /
   client-server mode). This is Crush's own server surface, so any client of that API
   has to read these.
3. **`call`** — HTTP status codes Crush itself reads while calling *something else*
   (provider `/models` key test, the fetch/download tools, DuckDuckGo, GitHub,
   MCP OAuth). These decide whether the call is treated as a rejection, a limit, or a
   retry.

Repo paths below are relative to a checkout of `github.com/charmbracelet/crush`, read
2026-12-13.

## `exit` — CLI exit codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `exit 0` | Command completed (or no signal cancelled it). | Info | Treat as success. | `internal/cmd/root.go` `Execute()`: `code := signalExitCode(ctx)`; `if code != 0 { os.Exit(code) }; case err != nil: os.Exit(1)` — i.e. both fall through to normal cobra/fang return only when the code is 0 and no error. |
| `exit 1` | The command returned an error and no termination signal fired (config load failure, `crush run` with no prompt, provider configuration failure, selected-model resolution failure, …). | Error | Read stderr; every one of the wrapped errors listed in `behaviours.md` produces exit 1. Do not retry blindly — these are deterministic, not transient. | `internal/cmd/root.go` `Execute()`: `case err != nil: os.Exit(1)`. Error text producers in `internal/config/load.go`. |
| `exit 2` | `crush` pinentry-gpg helper reported a failure with no parsed exit code. | Error | GPG/passphrase plumbing is broken; a wrapped caller should treat this as a local auth failure, not a provider failure. | `internal/cmd/pinentry_gpg.go:83` `os.Exit(2)`. |
| `exit ee.Code` | Pinentry-gpg: the `gpg`/`pinentry` child exited with a specific code, propagated. | Error | Propagate the child's code; treat as a local credential-prompt failure. | `internal/cmd/pinentry_gpg.go:85` `os.Exit(ee.Code)`. |
| `exit 1` (pinentry) | Pinentry-gpg: `exit_err.Error.Code` was 0 / unreadable, i.e. the default failure branch. | Error | As above. | `internal/cmd/pinentry_gpg.go:88` `os.Exit(1)`. |
| `exit 128+N` | Crush was terminated by a signal: `SIGINT` (Ctrl+C) → **130**, `SIGTERM` → **143**, `SIGHUP` → **129** (closed terminal). | Info (not a failure) | Treat as "the user stopped it", not as an error. The signal handler cancels the whole command context, so in-flight LLM requests and shell tools are cancelled too. | `internal/cmd/signals.go:41-51` `signalExitCode` returns `128 + int(n)`; `terminationSignals()` = `os.Interrupt`, `syscall.SIGTERM`, `syscall.SIGHUP` (`internal/cmd/signals.go:11-17`). |
| `exit 130` fallback | A signal with no numeric value (e.g. a Plan 9 note) is reported as Ctrl+C. | Info | As above. | `internal/cmd/signals.go:49-50`. |

## `exit` — FinishReason statuses recorded on a message

These are not process exit codes; they are the terminal status Crush stamps on the
assistant message (`Message.FinishReason`, a Go `string` type) and that is what any
harness reading a Crush session should switch on.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `end_turn` | Normal completion of the turn. | Info | Nothing. | `internal/message/content.go:40`. |
| `max_tokens` | The model hit its output cap. | Warning | Do not treat as an error; the response is truncated, so a follow-up turn is needed. | `internal/message/content.go:41`, and `func (m *Message) FinishReason()` / `IsMaxTokens` helper at `internal/message/content.go:425,451`. |
| `tool_use` | The turn ended asking for a tool call. | Info | Nothing; the agent loop continues. | `internal/message/content.go:42`. |
| `canceled` | The user (or a signal, or a queued-prompt injection) cancelled the turn. | Info | Do not retry. Title written is `"User canceled request"`. | `internal/message/content.go:43`; written in `internal/agent/agent.go:1452-1453` `currentAssistant.AddFinish(message.FinishReasonCanceled, "User canceled request", "")`. |
| `error` | A provider error, a request timeout, or any other unexpected error. | Error | Branch on the title/message strings in `messages.md`. Retrying is not automatic — see the retry behaviour rows in `behaviours.md`. | `internal/message/content.go:44`; written by `internal/agent/agent.go:1447-1477`. |
| `content_filter` | The provider's safety classifier refused and every refusal retry was spent. | Error | Do not re-send verbatim. The accompanying detail is deliberately empty; the banner comes from the refusal path. | `internal/message/content.go:45-49`; `internal/agent/agent.go:1449-1451` `errors.Is(err, errRefused)` → `AddFinish(message.FinishReasonContentFilter, "", "")`. |
| `unknown` | Anything else. | Warning | Treat as an error and surface the text. | `internal/message/content.go:52`. |

## `api` — HTTP status codes returned by Crush's own server

`crush server` and client-server mode expose `/v1/...` on a Unix socket (or TCP with
`--host`). The mapping is one function, `controllerV1.handleError`, plus a handful of
handlers.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200 OK` | Every normal read/write endpoint, including `GET /v1/health` and `GET /v1/version`. | Info | — | `internal/server/endpoints.go` (dozens of `w.WriteHeader(http.StatusOK)`); `docs/server/api/06-endpoints.md` "`GET /v1/health` Answers `200` when the server is up." |
| `202 Accepted` | `POST {id}/agent` — a prompt send. The handler returns before the run starts (fire-and-forget); the run's result arrives over the SSE event stream. | Info | Do **not** wait for the response body to contain the answer. Subscribe to the workspace event stream and read the `FinishReason` from the stream. | `internal/server/endpoints.go:669` `w.WriteHeader(http.StatusAccepted)`; `docs/server/api/06-endpoints.md` "`POST {id}/agent` Sends a prompt. Answers `202`." |
| `400 Bad Request` | Malformed/undecodable request body (default `"failed to decode request"`), a missing required name (`"name is required"`), or a typed backend error: `ErrAgentNotInitialized`, `ErrPathRequired`, `ErrInvalidPermissionAction`, `ErrUnknownCommand`, `ErrInvalidClientID`, `ErrInvalidTheme`. | Error | Fix the request; none of these are transient. `ErrInvalidTheme` names every offending colour so the theme can be corrected from the response. | `internal/server/proto.go:1030-1055` `handleError`; `internal/server/config.go` (≈61 `jsonError(w, http.StatusBadRequest, …)` sites); `internal/server/theme.go:41`. |
| `403 Forbidden` | Cross-origin / DNS-rebinding guard on TCP listeners: an unrecognised `Host` header, or `Origin`/`Sec-Fetch-Site` showing a cross-site request. Unix-socket and named-pipe listeners skip this check entirely. | Error | Do not retry with a different body. Connect via `localhost`, an IP literal, or the exact host the server listens on; a browser client must be same-origin. | `internal/server/cross_origin.go:20-40`: `jsonError(w, http.StatusForbidden, "host not allowed: connect via localhost, an IP address, or the host the server listens on")` and `jsonError(w, http.StatusForbidden, "cross-origin requests are not allowed")`. |
| `404 Not Found` | `ErrWorkspaceNotFound` (the workspace was torn down, or the server was replaced — the server no longer knows the workspace ID) or `ErrLSPClientNotFound`. | Error | Re-register/create the workspace rather than retrying the same ID. Crush's own client encodes this: `ErrNotFound` → "re-register rather than retry the same ID, which can never start succeeding again". | `internal/server/proto.go:1030-1035`; `internal/client/errors.go:16-22` and `checkStatus` at `internal/client/errors.go:52-54`. |
| `409 Conflict` | Busy/taken state, not a wrong request: `ErrAgentBusy` (switching the main agent mid-run), `ErrClientNotAttached` (the workspace exists, the caller just has no live stream — deliberately 409 not 404 so it is not mistaken for "workspace gone"), `ErrWorkspaceClosing`, `ErrServerNotIdle`, `ErrClientRetired`, `ErrPromptOverrideMismatch`. Also the whole `shutdown_if_idle` family when the server is still hosting workspaces. | Warning | Wait and retry for the busy family. `ErrClientNotAttached` → open a stream. `ErrServerNotIdle` → leave the server running. `ErrClientRetired` → the goodbye was already sent; stop creating workspaces as that client ID. | `internal/server/proto.go:1036-1066`; `internal/client/client.go:135-146` (`ShutdownServerIfIdle` → `ErrServerBusy` on 409, `ErrUnsupported` on 400); `docs/server/api/06-endpoints.md` "`POST /v1/control` … returns `409` if any are open or opening." |
| `413 Request Entity Too Large` | `"theme request is too large"`. | Error | Send a smaller theme body. | `internal/server/theme.go:41`. |
| `500 Internal Server Error` | Default for any unclassified backend error, plus the two docs handlers (`"failed to render docs"`, `"failed to render spec"`). | Error | Read the JSON `Error.Message`; there is no automatic retry. | `internal/server/proto.go:1030` (`status := http.StatusInternalServerError` default) and `proto.go:1029` comment explaining that `context.Canceled` gets no special case and falls through to 500; `internal/server/docs.go:27,36`. |
| `503 Service Unavailable` | `ErrServerShuttingDown` — the server has already committed to exiting. Also `proto.ErrServerShuttingDown`. | Warning | This is *retryable by design*: start a replacement server and send the request to it. Crush's own client maps 503 to `ErrServerShuttingDown` and comments "The work is not lost: a replacement server can be started and the request retried against it." | `internal/server/proto.go:1067-1069` and its comment ("503, not 409: the request is not wrong, this process is just leaving. Clients retry against its replacement."); `internal/proto.go:29`; `internal/client/errors.go:25-27,52-56`. |

## `call` — status codes Crush reads from other services

### Provider API-key test (`--provider` "test connection" path)

`ProviderConfig.TestConnection` performs a `GET` against a provider's `/models` (or
`/credits` for OpenRouter, `https://generativelanguage.googleapis.com/v1beta/models?key=…`
for Gemini) with a **5 second** timeout.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200 OK` | Key accepted at the models endpoint. | Info | Nothing. | `internal/config/config.go:1635-1640` `if resp.StatusCode != http.StatusOK { return fmt.Errorf("failed to connect to provider %s: %s", c.ID, resp.Status) }`. |
| Non-`200` (default branch) | The models endpoint rejected the key or the URL is wrong. | Error | Surface `failed to connect to provider <id>: <status>`. Fix the key or `base_url`; do not retry without a change. | `internal/config/config.go:1636-1641`. |
| `401 Unauthorized` — **Z.ai only** | For Z.ai, 401 is the *only* status that is treated as a failure. Every other status is accepted. | Error | Do not assume "non-200 means failure" for Z.ai; only 401 does. | `internal/config/config.go:1632-1639`: `case catwalk.InferenceProviderZAI: if resp.StatusCode == http.StatusUnauthorized { return … }` falls through, `default:` checks `!= http.StatusOK`. |
| `401 Unauthorized` — provider path, OAuth model | A streaming/generate call answered 401 for a model that authenticates by OAuth. | Error | Crush re-auths and retries once, then surfaces `"Unauthorized"` with `Please sign in to <provider> again. You can also run "crush login <provider> --force".` | `internal/agent/agent.go:1456-1458`; `internal/agent/agent.go:3470-3474` `signInAgainMessage`; the re-auth callback chain is `internal/agent/coordinator.go:2267-2290`. |

### Validation statuses that stand in for HTTP statuses

Four providers never make an HTTP call during the key test; the *pattern* of the key is
the status.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| key does not start with `sk-` (Alibaba Singapore) | `invalid API key format for provider <id>` | Error | Provide a correctly-prefixed key. No HTTP call is made, so there is no network round trip to diagnose. | `internal/config/config.go:1557-1563`. |
| key does not start with `ABSK` (Bedrock / Bedrock Europe) | `not a valid bedrock api key` | Error | Provide an `ABSK…` key. The `/foundation-models` endpoint is deliberately *not* used because authorization is region-specific. | `internal/config/config.go:1564-1572`. |
| key does not start with `vck_` (Vercel) | `not a valid vercel api key` | Error | Provide a `vck_…` key. Vercel does not validate keys on `/models`, so the prefix is all there is. | `internal/config/config.go:1573-1578`. |
| any value (MiniMax / MiniMax China) | Always accepted — MiniMax has no usable validation endpoint. | Info | A "successful" key test means nothing for MiniMax. | `internal/config/config.go:1552-1557`. |

### Provider errors surfaced from an LLM call

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `403` from Hypermode/Hyper credits endpoint | Non-200 from `internal/agent/hyper/provider.go` | Error | `unexpected status code: %d`. | `internal/agent/hyper/provider.go:181-183`. |
| non-`200` from the MCP OAuth "protected resource" probe | A 401/403 tells Crush the MCP server needs OAuth. | Info (expected) | Nothing; this is the normal trigger for the OAuth round tripper. | `internal/agent/tools/mcp/init.go:1467` `if resp.StatusCode == http.StatusUnauthorized || resp.StatusCode == http.StatusForbidden` → start the OAuth handler; the round tripper retries once after `Authorize` (`internal/agent/tools/mcp/init.go:1458-1472`). |
| non-`200` from `fetch` / `fetch_helpers` tool | `Request failed with status code: %d %s` | Error | Do not re-fetch without changing something; the body is not downloaded at all. | `internal/agent/tools/fetch.go:118-123`, `internal/agent/tools/fetch_helpers.go:55-57` `"request failed with status code: %d"`. |
| non-`200` from `download` tool | `Request failed with status code: %d %s` | Error | As above. | `internal/agent/tools/download.go:142-147`. |
| `202 Accepted` from DuckDuckGo Lite | **A rate-limit signal, not a result page** — the anomaly-challenge interstitial. | Warning → error text | Stop searching; `errSearchRateLimited` says "Do not retry or rephrase; wait a few minutes or fetch known URLs directly". Treat 202 here as hard rate limiting. | `internal/agent/tools/search.go:91-94,49-55`. |
| `200` with an anomaly marker in the body (DuckDuckGo) | The bot-check page is served *with a 200*, so the marker strings are the real status: `anomaly-modal`, `/anomaly.js`, `Unfortunately, bots use DuckDuckGo too`. | Warning → error text | Same as 202 above — never parse this into "your query found nothing". | `internal/agent/tools/search.go:57-62, 107-110`. |
| non-`200` from DuckDuckGo (other) | `search failed with status code: %d` | Error | Nothing special. | `internal/agent/tools/search.go:96-98`. |
| `404` from GitHub API | The repo may simply be unreadable with the offered credentials. | Error | `%s not found. If it is private, export GITHUB_TOKEN with access to it`. | `internal/plugins/github.go:158-160`. |
| `401` from GitHub API | Bad `GITHUB_TOKEN`/`GH_TOKEN`. | Error | Replace the credential. | `internal/plugins/github.go:161-163`. |
| `403` or `429` from GitHub API | Rate limit (body contains "rate limit") or an outright refusal. | Warning | `%s rate limit reached. Export GITHUB_TOKEN to raise it: %s`, otherwise `%s refused the request (403): %s`. | `internal/plugins/github.go:164-167`. |
| non-`200` from GitHub API (other) | `%s returned %s: %s` | Error | — | `internal/plugins/github.go:168`. |
| `503 Service Unavailable` from a running server, seen by a client CLI | The server is on its way out; the CLI checks for this explicitly. | Warning | Fall back to spawning a new local server. | `internal/cmd/root.go:1157` `if rsp.StatusCode == http.StatusServiceUnavailable`. |
| `401` from the provider catalog (Catwalk) sync | Stale-credential / unauthorized catalog fetch. | Error | `internal/config/syncer.go:227` `case http.StatusUnauthorized:`. | `internal/config/syncer.go:227`. |

## Not established

- **A documented CLI exit-code table.** Crush's own docs (`docs/reference/01-cli.md`,
  `docs/reference/03-cli-reference.md`, `docs/03-troubleshooting.md`) publish no
  exit-code reference. The `exit` rows above are derived from the source
  (`internal/cmd/root.go`, `internal/cmd/signals.go`, `internal/cmd/pinentry_gpg.go`),
  not from a published table.
- **Any rate-limit status the LLM provider path returns at a user.** Crush does not
  map `429`/`Retry-After` anywhere in `internal/` (verified by grepping `internal/`
  for `429`, `RateLimit`, `Retry-After`: no hits other than the DuckDuckGo search tool
  and the GitHub plugin, both recorded above). Provider retry/backoff lives in the
  `charm.land/fantasy` SDK (a Go module dependency, `go.mod` line 11, `v0.48.4`), whose
  retry policy is not vendored in this repo — see `behaviours.md`.
- **Exit code for a `crush run` whose turn ends in a provider error.** `runNonInteractive`
  propagates the error up through cobra, which lands on the generic `os.Exit(1)` path;
  I did not find a distinct code, but I did not exhaustively trace every early-return in
  `internal/cmd/run.go` to confirm.