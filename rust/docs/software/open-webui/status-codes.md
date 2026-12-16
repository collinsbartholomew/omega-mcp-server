# Open WebUI — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Open WebUI is a self-hosted FastAPI/uvicorn server, so its "own"
statuses are (a) the **HTTP status codes it serves** — from `main.py`, the routers, the
exception handlers, the pure-ASGI `AppHTTPMiddleware`, and the rate limiter; and (b) its
**process exit code** on a hard startup failure. Statuses it *classifies* from upstream
providers are separated into their own table at the end so they are not confused with
statuses it emits itself. There is no `sys.exit`-based exit-code enum besides the single
startup guard.

## Process exit status

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `SystemExit` (no numeric code) | Startup aborts before serving: `WEBUI_AUTH` is true and `WEBUI_SECRET_KEY` is `''`. Message is a multi-line block ending with `See https://docs.openwebui.com/reference/env-configuration#webui_secret_key` | Error | Set `WEBUI_SECRET_KEY` (or use `start.sh` / `start_windows.bat` / `open-webui serve`), then restart | `backend/open_webui/env.py:817-825` |
| `ENV_VAR_NOT_FOUND` | `Required environment variable not found. Terminating now.` — this constant **exists but is no longer referenced anywhere in the backend** (only its own declaration) | n/a | Do not treat this string as a live failure path | `backend/open_webui/constants.py:42`; `grep -r ENV_VAR_NOT_FOUND backend/open_webui` returns only `constants.py:42` |

## HTTP statuses it serves — readiness / health

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` `{status: true}` | `GET /health` — always returns 200 with `{"status": true}`, unconditionally | Info | Use `/ready` or `/health/db` for real liveness | `backend/open_webui/main.py:3203-3205` |
| `200` `{status: true}` | `GET /ready` — startup work complete **and** DB ping OK **and** Redis ping OK (when configured). Health probes are deliberately kept outside the sync-session commit path so DB pressure cannot delay them | Info | Prefer this as the readiness gate | `backend/open_webui/main.py:3208-3242`; bypass path at `backend/open_webui/utils/asgi_middleware.py:125-127` |
| `503` `Startup not complete` | `GET /ready` while `app.state.startup_complete` is false | Error | Retry after startup; do not route traffic yet | `backend/open_webui/main.py:3213-3219` |
| `503` `Database not ready` | `GET /ready` or `GET /health/db` when `async_db_ping()` raises | Error | Fix the database; the readiness gate stays 503 | `backend/open_webui/main.py:3222-3228, 3249-3253` |
| `503` `Redis not ready` | `GET /ready` when Redis is configured and `redis.ping()` returns false or raises (a ping returning `False` is treated as an error) | Error | Fix Redis; only `/health` still answers 200 | `backend/open_webui/main.py:3231-3238` |

## HTTP statuses it serves — request validation and auth

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` `Invalid WebSocket upgrade request` | Pure-ASGI middleware rejects a `/ws/socket.io` request with `transport=websocket` in the query but no `Upgrade: websocket` + `Connection: upgrade` headers | Error | Fix the upgrade headers; the response is a plain `JSONResponse` from middleware, outside the app's exception handlers | `backend/open_webui/utils/asgi_middleware.py:155-172` |
| `401` | Unauthorized on API-key/cookie/bearer routes; the app's own error text is the literal string `401 Unauthorized` (`ERROR_MESSAGES.UNAUTHORIZED`) | Error | Re-authenticate | `backend/open_webui/constants.py:70`; token stash at `backend/open_webui/utils/asgi_middleware.py:136-142` |
| `403` `ACCESS_PROHIBITED` | `You do not have permission to access this resource. Please contact your administrator for assistance.` | Error | Fix permissions; do not retry | `backend/open_webui/constants.py:71-73`; raised at `backend/open_webui/main.py:1593` |
| `403` `ACTION_PROHIBITED` | `The requested action has been restricted as a security measure.` | Error | Do not retry; the action is blocked | `backend/open_webui/constants.py:74` |
| `403` `You can't turn off authentication because there are existing users. If you want to disable WEBUI_AUTH, make sure your web interface doesn't have any existing users and is a fresh installation.` | Attempt to disable auth on a non-fresh install | Error | Reset the install or keep auth on | `backend/open_webui/constants.py:68` |
| `403` `Use of API key is not enabled in the environment.` | `API_KEY_NOT_ALLOWED` — API key presented where disabled | Error | Enable API keys or use session auth | `backend/open_webui/constants.py:82` |
| `403` `Oops! It looks like there's a hiccup. The API key is missing. Please make sure to provide a valid API key to access this feature.` | `API_KEY_NOT_FOUND` | Error | Supply a valid API key | `backend/open_webui/constants.py:81` |
| `403` | `/oauth/<provider>/login` when simple SSO login is disabled on a multi-user instance | Error | Ask the admin to enable it | `backend/open_webui/main.py:3069-3074` (403 at `main.py:1381-1392`) |
| `403` `API key creation is not allowed in the environment.` | `API_KEY_CREATION_NOT_ALLOWED` | Error | Enable key creation or use an existing key | `backend/open_webui/constants.py:93` |
| `404` `We could not find what you're looking for :/` | `NOT_FOUND` / `USER_NOT_FOUND` (identical string for both) | Warning | Fix the identifier | `backend/open_webui/constants.py:79-80`; raised at `main.py:1569` |
| `404` `Model "<id>" not found` | Requested model id does not exist | Error | Choose an existing model | `backend/open_webui/main.py:1043` |
| `404` `Model not found` | Alternate literal used in the middleware layer | Error | Same | `backend/open_webui/utils/middleware.py:2372` |
| `404` `Model '<name>' was not found` | `MODEL_NOT_FOUND` (templated) | Error | Same | `backend/open_webui/constants.py:89` |
| `404` `Temporary chat expired or unavailable` | Temporary chat no longer available | Warning | Start a new chat | `backend/open_webui/main.py:1357` |
| `404` `Message not found.` | Message id lookup failed | Warning | Fix the id | `backend/open_webui/utils/middleware.py:3647` |
| `404` | Static/SPA fallback path — `main.py` re-raises non-404 HTTPExceptions as-is when the static handler 404s | Info | Handle SPA fallback | `backend/open_webui/main.py:343-353` |

## HTTP statuses it serves — provider/model and proxy paths

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` `Invalid agent model` | Agent model was rejected | Error | Fix the agent model | `backend/open_webui/main.py:1125` |
| `400` `Agent model is unavailable on the selected machine` | Agent model not usable on the selected machine | Error | Change machine or model | `backend/open_webui/main.py:1135` |
| `400` `Model control options must be keyed by model.` | Malformed model-control payload | Error | Key options by model id | `backend/open_webui/main.py:1199` |
| `400` `Model control options cannot be applied to the fallback model.` | Control options targeted the fallback model | Error | Retarget | `backend/open_webui/main.py:1202` |
| `400` `Use one agent at a time in a conversation` | More than one agent requested | Error | Send one | `backend/open_webui/main.py:1262` |
| `400` `Invalid response ID.` | Bad response id | Error | Fix the id | `backend/open_webui/main.py:1598` |
| `400` `Invalid format. Please use the correct format<err>` | `INCORRECT_FORMAT` (templated) | Error | Fix the payload | `backend/open_webui/constants.py:86` |
| `400` `[ERROR: <fallback>]` / `[ERROR: <errno-specific text>]` / `Something went wrong :/` | `ERROR_MESSAGES.DEFAULT` via `_error_message()`: an empty error yields `Something went wrong :/`; an `OSError` with a known errno yields one of `[ERROR: File name is too long.]`, `[ERROR: The server is out of storage space.]`, `[ERROR: Server storage quota exceeded.]`, `[ERROR: Server storage is not writable.]`; a generic `Exception` yields `[ERROR: <fallback>]` or `Something went wrong :/`; a non-exception value yields `[ERROR: <err>]` | Error | Match on the bracket-wrapped errno text, not on the fallback | `backend/open_webui/constants.py:6-23` |
| `502` `Open WebUI: Server Connection Error` | `SERVER_CONNECTION_ERROR` — the proxy path could not reach the upstream (raised from the OpenAI proxy handler's HTTPException guard) | Error | Retry or fix the upstream; this is the string a client sees when the connection to the model server fails | `backend/open_webui/constants.py:133` (with the "LICENSE covers this Open WebUI error identifier" comment at 130-132); raised at `backend/open_webui/main.py:2103` |
| Upstream passthrough | Non-2xx upstream responses are re-emitted with the **upstream's own status and body** (`JSONResponse(status_code=response.status, content=response_data, headers=retry_headers)`), and a `Response` with `status_code >= 400` is returned as-is | Info | Read the upstream status; do not assume a 500 means an Open WebUI problem | `backend/open_webui/main.py:1752, 2071, 2095-2096` |

## HTTP statuses it serves — rate limits

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `429` `API rate limit exceeded` | `ERROR_MESSAGES.RATE_LIMIT_EXCEEDED` on login/password routes | Error | Back off and retry | `backend/open_webui/constants.py:87`; raised at `backend/open_webui/routers/auths.py:793-794, 1685-1686` |
| `429` `Too many requests` | Comments route | Error | Back off | `backend/open_webui/routers/comments.py:37` |
| `429` `Too many login attempts. Try again shortly.` | Sessions route | Error | Back off | `backend/open_webui/routers/sessions.py:87` |
| `429` `Too many attempts. Please try again later.` + `Retry-After: 900` (seconds) | MFA brute-force guard, two sites | Error | Respect the `Retry-After` header | `backend/open_webui/routers/mfa.py:47`; `backend/open_webui/utils/mfa.py:244` |
| `429` `Too many attempts. Please try again later.` + `Retry-After: <challenge.expires_at - now>` | MFA challenge lockout (header computed from the challenge's expiry) | Error | Respect the header | `backend/open_webui/utils/mfa.py:234-236` |
| `429` `Tether has too many active operations.` | Tether operation cap | Error | Wait for an operation to finish | `backend/open_webui/utils/tether.py:458, 481` |
| `429` | Automation scheduling limit | Error | Raise the limit or slow down | `backend/open_webui/routers/automations.py:607` |
| `400` `Automation limit reached (<size>)` | `AUTOMATION_LIMIT_EXCEEDED` (templated) | Error | Same | `backend/open_webui/constants.py:118` |
| `400` `Schedule too frequent. Minimum interval is <interval> seconds.` | `AUTOMATION_TOO_FREQUENT` | Error | Slow down | `backend/open_webui/constants.py:119` |
| `400` `Invalid RRULE: <err>` / `RRULE has no future occurrences` / `RRULE with COUNT requires an explicit DTSTART line to anchor the occurrence window` | `AUTOMATION_INVALID_RRULE`, `AUTOMATION_NO_FUTURE_RUNS`, `AUTOMATION_COUNT_REQUIRES_DTSTART` | Error | Fix the RRULE | `backend/open_webui/constants.py:120-123` |
| `400` `Recurring events cannot repeat more often than daily` | `CALENDAR_RRULE_TOO_FREQUENT` | Error | Same | `backend/open_webui/constants.py:125` |
| `503` `Machine unavailable: <e>` | Machine/container service unavailable | Error | Retry or fix the machine | `backend/open_webui/utils/middleware.py:3137` |

## Upstream statuses it classifies (relayed, not authored)

`events.py` classifies an upstream failure into a stable `error_type` string. These are the
statuses the classifier names explicitly; the mapping is used for logging and event sinks,
and the upstream status is otherwise surfaced to the client.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `404` + `model_not_found` / `model not found` / `does not exist` / `no such model` | `error_type: model_not_found` | Error | Change the model | `backend/open_webui/events.py:1388-1392` |
| `401`, `403` | `error_type: authentication_failed` | Error | Fix the key | `backend/open_webui/events.py:1393-1394` |
| `429` | `error_type: rate_limited` | Warning | Back off | `backend/open_webui/events.py:1395-1396` |
| `>= 500` | `error_type: server_failed` | Error | Retry with backoff | `backend/open_webui/events.py:1397-1398` |
| anything else | `error_type: upstream_error` | Error | Inspect the upstream body | `backend/open_webui/events.py:1399` |

## Not established

- Any CLI exit code table: Open WebUI ships `start.sh` / `start_windows.bat` and the
  `open-webui serve` entry point; the only numeric exit path found in the whole backend is the
  `SystemExit` for the missing secret key. `uvicorn`'s own exit codes were not investigated.
- The full set of `HTTPException` statuses across all routers: the grep below sampled
  `main.py`, `utils/middleware.py`, `routers/auths.py`, `routers/comments.py`, `routers/sessions.py`,
  `routers/mfa.py`, `routers/automations.py` and `utils/tether.py`. A per-endpoint census of every
  router was not performed.
- Whether the OpenAI-compatible `/openai/*` proxy router (`routers/openai.py`) emits its own
  distinct statuses was not read in full.