# LITELLM — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as
a rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

LiteLLM's proxy documents its error surface with unusual precision: the **Error
Reference** (`/docs/proxy/error_reference`, last updated 2026-12-12, fetched
2026-12-14 — the full page including the sections truncated in the HTML render
was retrieved from the page's own markdown source) plus the **Diagnosing
Errors** page, the **Exception Mapping** page (the SDK-side status table and
the per-provider exception matrix), and the **Rate limits** page (the gateway's
own limit families). The decisive design fact: **"the gateway returns the
status code of the underlying failure rather than collapsing everything to
500"** — a LiteLLM 429 may be the gateway's own limiter or the upstream
provider's throttle, and the docs give an exact disambiguation order (see
the 429 row).

The second design fact a router needs: **when a fallback chain runs out, "the
gateway re-raises the original exception. The status code, `error.type`, and
`error.code` you receive are those of the *first* model group's failure, not
the last fallback's. A group whose primary fails with 500 and whose fallback
fails with 503 returns 500."**

The third: the body is OpenAI-shaped on the OpenAI routes, Anthropic-shaped on
the Messages routes — and `error.code` is a **string**, sometimes the
provider's own code string (`"invalid_api_key"`, `"context_length_exceeded"`)
rather than the numeric HTTP status.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success — **including a successful fallback**: "A fallback that *succeeds* is invisible in the response body, which is a normal 200. Detect it from the `x-litellm-attempted-fallbacks` header, and read `x-litellm-model-group` for the group that actually served the request. Those headers exist only on success". Successful responses also carry the `x-ratelimit-<scope>-remaining-requests` / `-remaining-tokens` / `-limit-*` headers for each limit that applied. | Info | A 200 does not mean the primary model served: check the fallback headers. Cache the remaining-count headers for your own pacing. | Error Reference ("Retries and fallbacks", "Response headers") · Rate limits page (the `x-ratelimit-*` headers) |
| `400` | Bad Request — either origin. Gateway: `invalid_request_error` ("A required parameter is missing or malformed. `error.param` names it"), the generic `bad_request_error`, an unparseable body (400 with `error.param` = `request_body`), a wrongly typed field (400, `type: invalid_request_error`), context-window exceeded or content-policy violation, and the routing message `There are no healthy deployments for this model` ("The model group has no deployment that can serve the request"). Provider: the provider's own 400 (malformed request, unknown model name, context window, content policy). | Error (PERMANENT REJECTION of this attempt) | Fix the request; the docs' retry guidance is "No, fix the request". A gateway-side 400 names the missing parameter; a provider-side 400 names the provider. | Error Reference ("HTTP status codes" table; "Gateway error types"; "Is it the gateway or the provider?") |
| `401` | Unauthorized — either origin. Gateway: `token_not_found_in_db` ("The virtual key does not exist" → `/key/generate`), `expired_key` (the key's `expires` passed → `/key/update`), `auth_error` (generic, "including JWT validation failures"), plus the management-surface sibling types `team_member_permission_error` and the four `*_vector_store_access_denied` types (which the gateway maps to **401**, not 403). Provider: "the credential configured for the deployment was rejected" (e.g. `litellm.AuthenticationError: OpenAIException - Incorrect API key provided…`). | Error (PERMANENT REJECTION until the credential is fixed) | For gateway 401s, issue/renew the virtual key; for provider 401s, fix the deployment's `api_key`. The gateway 401 body is `Invalid API Key. Please check your LiteLLM API key.` with `type: auth_error` (Diagnosing Errors example). | Error Reference ("Gateway error types"; the status table) · Diagnosing Errors (the two worked 401 examples) |
| `402` | Payment Required — surfaced on the Anthropic Messages surface as `error.type: billing_error` (the status→type table), and in the SDK as `PaymentRequiredError` (a `litellm.BadRequestError` subclass): "Raised when the provider answers 402, for example an account that is out of credits. The router cools that deployment down when its model group has another deployment." | Error (PERMANENT REJECTION — spend-side, not overload) | Top up the provider account; if the model group has another deployment, the router will already be cooling this one down. | Exception Mapping (the `PaymentRequiredError` row) · Error Reference (the Anthropic status→type table) |
| `403` | Forbidden — gateway only ("The key, team, user, or organization is not permitted to use the requested model, tool, or vector store"): `key_model_access_denied` ("The key's `models` list does not include the requested model"), the `team_`/`user_`/`org_`/`project_model_access_denied` siblings, `tool_access_denied` (the tool is not in the allowed-tools list), and the `key_`/`team_`/`user_search_tool_access_denied` family when `search_tool_deny_by_default` is on. | Error (PERMANENT REJECTION — an access-control decision) | Grant access on the named object, or call `/v1/models` to see what the key may use. Not retryable. | Error Reference ("Gateway error types") |
| `404` | Not Found — either origin ("The requested model or route does not exist"). Gateway: `not_found_error` ("The referenced object does not exist"); SDK `NotFoundError` ("raise when invalid models passed, example gpt-8"). Note the framework-level shape: "A request to a route that does not exist … returns the framework's own shape rather than the `error` envelope" — `{"detail": "Not Found"}` — which "usually means a wrong path or a wrong base URL, not a gateway fault". | Error (PERMANENT REJECTION) | Fix the model id or the path; `{"detail": …}` means the route never reached LiteLLM. | Error Reference ("The error payload"; the status table) · Exception Mapping (`NotFoundError`) |
| `408` | Request Timeout — either origin: "The call exceeded the timeout in force. The message reports both the configured timeout and the elapsed time." The docs' guidance: "Yes, with backoff". A `x-litellm-timeout` header carries the in-force timeout (seconds) on failures that reached a deployment. | Error (TRANSIENT — retry with backoff) | Retry with backoff; read `x-litellm-timeout` to know the ceiling. Note the streaming divergence: on the Messages routes, "When the provider times out or drops the connection before its first chunk, the status is 500 … The same request without streaming gets 408 and a message that names `AnthropicException`". | Error Reference (the status table; "Response headers") · Error Reference ("Streaming errors") |
| `409` | Conflict — mapped on the Anthropic Messages surface (`409: conflict_error`); no ratifier located on the OpenAI surface's gateway table. | Error (PERMANENT REJECTION) | Read the message; on the Messages surface the type is `conflict_error`. | Error Reference (the Anthropic status→type table) |
| `413` | Request Too Large — mapped on the Anthropic Messages surface (`413: request_too_large`); the gateway raises it for "the request size limit" before the Messages handler. | Error (PERMANENT REJECTION) | Shrink the request; on the Messages surface the type is `request_too_large`. | Error Reference (the pre-handler error list; the status→type table) |
| `422` | Unprocessable Entity — either origin. Gateway: the spend-cap rejection — `budget_exceeded` ("A key, team, user, or other spend cap was reached. The message reports current cost and max budget"), the default (configurable via `litellm_settings.budget_exceeded_status_code`, which can turn it into a 429); "An agent session cap (`max_budget_per_session`) returns a 429 `throttling_error`". A tag budget added by a guardrail is checked inside the Messages handler and returns 422 with `error.type: api_error`, message prefixed `Budget has been exceeded! Tag=`. Provider: "the provider accepted the shape of the request but could not process its contents". | Error (PERMANENT REJECTION — a budget, not a rate window; retrying cannot help until the window/cap changes) | Raise the budget or wait for the budget window to reset. On the Messages routes, read `error.litellm_error_type: budget_exceeded` (the `error.type` is Anthropic's `invalid_request_error`). | Error Reference ("Gateway error types"; the Anthropic-route budget example) · Rate limits page |
| `429` | Too Many Requests — **either origin, and the docs give the disambiguation order**: (a) the **gateway's own limiter** — `throttling_error`, "An RPM, TPM, or max-parallel-requests ceiling was exceeded" — always sets `retry-after`, `rate_limit_type` (`requests`/`tokens`/`concurrent_requests`), `rate_limited_by` (`api_key`, `team`, `end_user`, `model_per_key`, `model_per_team`, `model_per_end_user`, `model_per_project`, …) and `reset_at` (UTC); (b) a **routing cooldown** — 429 with `retry-after` and the message prefix `No deployments available for selected model` (every deployment in cooldown) or `No deployments available - crossed budget` (provider-budget routing exhausted); (c) a **provider-budget cap** defaults to 422 (`budget_exceeded`), not 429; (d) the **provider's own 429** — "a 429 that carries `retry-after` is the gateway's limit, and a 429 without it is the provider's" on the OpenAI-shaped routes (the gateway does not forward the provider's `retry-after` there; the `/anthropic/` routes do pass it back). | Error — (a)/(b) are gateway-capacity TRANSIENT (bench it, honouring `retry-after`); (d) is upstream TRANSIENT after the gateway "already exhausted its configured retries and fallbacks". | Work the "Which 429 is this?" order: check for the headers first (gateway), then the message prefixes (routing), then the `<Provider>Exception` token (provider). In the SDK, `litellm.RateLimitError` carries `category` (`litellm_rate_limit` vs `vendor_rate_limit`, also `*_batch_rate_limit`) and `rate_limit_type` — no string parsing needed. | Error Reference ("Which 429 is this?"; "Response headers" tip; the provider-vs-gateway table) |
| `499` | Client Closed Request — "The client disconnected and the upstream call was cancelled." | Info/observation (the *caller* ended it) | Nothing to retry; treat as a cancelled call. | Error Reference (the status table) |
| `500` | Internal Server Error — either origin. Gateway: `internal_server_error` ("Unhandled gateway exception"), body `{"error": {"message": "Internal server error", "type": "internal_server_error"}}` with no `param`/`code` (deliberately minimal "so that internal detail is never leaked"). Provider: "a provider-side error, including a network failure reaching the provider, which surfaces as `InternalServerError ... Connection error.`" **Key distinction**: "A connection that never reaches the provider (DNS failure, refused connection, wrong `api_base`) is reported as 500 with `Connection error.` in the message, not as 502 or 503. A 503 means the provider answered and told you it was unavailable." | Error — TRANSIENT with backoff per the docs' retry column ("Yes, with backoff") — but distinguish a config error (wrong `api_base`: permanent until fixed) from a network blip. | Check for `Connection error.` in the message (config/DNS) vs a plain provider 500 (backoff). The docs' own reproduction recipe: "port 9 refuses connections, which reproduces the 500 `Connection error.` path directly". | Error Reference (the status table; the 500-vs-503 note; "Reproducing these errors") |
| `503` | Service Unavailable — three origins. Provider: "The provider reported itself unavailable or overloaded" (retryable with backoff). Gateway: `auth_provider_unavailable` ("The identity provider needed to validate the request, for example its JWKS endpoint, is unreachable") — the one gateway-raised 503 — and the admission-control 503 (mapped `overloaded_error` on the Anthropic surface; `fail_closed_rate_limit_enforcement` also rejects "with a 503 while Redis cannot verify the counters", which "clients and load balancers can tell apart from a 429"). | Error — TRANSIENT OVERLOAD (bench it) when the provider or admission control is the source; the JWKS case needs operator action. | Back off and retry for provider/admission 503s; check identity-provider reachability for `auth_provider_unavailable`. | Error Reference ("Gateway error types"; the Anthropic status→type table) · Rate limits page ("Hard rate limit enforcement (fail closed)") |
| `504` | Gateway Timeout — mapped on the Anthropic Messages surface (`504: timeout_error`); no raiser on the OpenAI gateway surface located in the read pages. | Error (TRANSIENT) | Back off; on the Messages surface the type is `timeout_error`. | Error Reference (the Anthropic status→type table) |
| `529` | Overloaded — mapped on the Anthropic Messages surface (`529: overloaded_error`); no raiser on the OpenAI gateway surface located in the read pages. | Error (TRANSIENT OVERLOAD per the map) | Treat as the overload signal on that surface; distinguish from the generic 500. | Error Reference (the Anthropic status→type table) |

## Not established

- **Any live capture.** No LiteLLM proxy server was run on this host during this
  pass (it needs a config and a database for most of the error surface); every
  row is doc-derived, from pages whose stated `last_updated` is 2026-12-12
  (fetched 2026-12-14). Checked: the full Error Reference markdown, the
  Diagnosing Errors page, the Exception Mapping page, and the Rate limits page.
- **Whether the OpenAI-shaped routes ever raise 409/413/504/529 themselves**
  (they appear only in the Anthropic Messages surface's status→type table; the
  OpenAI gateway table documents 400/401/403/404/408/422/429/499/500/503).
  Checked: the Error Reference's status table and the Anthropic-route table.
- **The exact status when `litellm_settings.budget_exceeded_status_code` is set
  to 429** — the docs say the setting changes the status; the interaction with
  the 429-header families (a budget 429 with or without `retry-after`) is not
  spelled out. Checked: the "Gateway error types" row and the Rate limits page.
- **A request-size-limit 413 on the OpenAI-shaped routes** (the size limit is
  named in the Anthropic pre-handler error list; the OpenAI surface's handling
  is not printed). Checked: the Error Reference.
- **Any per-deployment or per-provider status the passthrough routes emit**
  (the `/anthropic/` routes pass Anthropic's own response "unchanged", so their
  statuses are Anthropic's, catalogued in the ANTHROPIC folder rather than
  here). Checked: the Error Reference's `/anthropic/` paragraphs.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.