# CHUTES — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD (retry with backoff and jitter, small attempt limit, honour
`Retry-After`): `429`, `5xx`, connection failures.
PERMANENT REJECTION (correct the request or credentials first): `400`, `401`,
`402`, `403`, `404`, `422`.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success — but note that some custom chutes return an error inside an HTTP 200 body. | Info / Warning | Check the selected operation's response format; for media endpoints, check `Content-Type` before decoding, because errors may arrive as JSON instead of the image/audio/video file. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (`https://chutes.ai/docs/guides/error-handling/`) |
| `400` | Bad request — method, JSON fields, types or unsupported settings are wrong. | Error (PERMANENT REJECTION) | Correct the fields, types or supported values; do not retry. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (error-handling "Read the error"; troubleshooting) |
| `401` | Unauthorized — the Bearer key is missing, inactive, or a website password was used. | Error (PERMANENT REJECTION, account-scope) | Use an active invocation API key, not the website password. Do not retry. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (troubleshooting "Sign-in or permission errors"; `/agents/connect/` troubleshooting) |
| `402` | Payment required — an account balance problem; private invocations may depend on the private chute owner's balance, not the caller's. | Error (PERMANENT REJECTION, account-scope) | Check the caller's billing **and** the chute owner's balance; prepaid credits are the funding model. Do not retry. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (error-handling "Read the error"; troubleshooting) |
| `403` | Forbidden — the key lacks the scopes, ownership or sharing needed for the resource. | Error (PERMANENT REJECTION, account-scope) | Check the key's scopes and access to the resource; create an invoke-scoped key if needed. Do not retry. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (error-handling; troubleshooting) |
| `404` | Not found — wrong model ID or endpoint path (a client base URL that already ends in `/chat/completions` is a common cause). | Error (PERMANENT REJECTION, model-scope) | Use the exact model ID from Models and remove `/chat/completions` from the client base URL. The model is not routable on this key. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (`/agents/connect/` troubleshooting) · `rust/crates/omega-bridge/src/upstream.rs` (`404` = Model) |
| `422` | Validation error — the request body failed validation (the API reference documents a `422` response schema for the JSON endpoints). | Error (PERMANENT REJECTION) | Correct the fields; do not retry. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (API reference response schemas; error-handling) |
| `429` | Too many requests — request rate or concurrency is above the limit, or an account quota for the chute is exhausted. Also returned when a model has no free capacity. | Error (TRANSIENT OVERLOAD when it is rate/capacity; a quota ceiling needs a different fix) | Read the returned detail and reduce rate or concurrency, or resolve the quota; wait before retrying with jittered backoff and a small attempt limit. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (error-handling "Retry transient failures"; troubleshooting; `/agents/connect/`) |
| `500` | Internal error — for a custom chute, the handler raised; readiness endpoints return 500 when the model is not ready. | Error (TRANSIENT OVERLOAD on the platform path; a caller's own chute code must be fixed) | Retry with backoff for platform trouble; inspect the chute's code and logs when the error comes from a private deployment. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (guides/streaming, guides/error-handling) |
| `502` | Bad gateway — a gateway/routing failure in front of the model. | Error (TRANSIENT OVERLOAD) | Retry with backoff; check service status if it persists. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (error-handling "Read the error" — 5xx/connection failure) |
| `503` | Service unavailable — the model has no free capacity, or the deployment is still starting (the health endpoint returns 503 until startup succeeds). | Error (TRANSIENT OVERLOAD) | Retry with backoff; for a private chute, raise `concurrency`/`max_instances` or wait for startup. Claude Code retries automatically. | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (guides/error-handling; `/agents/claude/` troubleshooting) |
| `504` | Gateway timeout — the request timed out in front of the model. | Error (TRANSIENT OVERLOAD, but a timeout may leave work running) | Treat as transient but do not blindly resubmit: "A timeout can leave inference running; repeating it may repeat the charge." | `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` (error-handling "Retry transient failures") |

## Not established

- **Whether Chutes returns any non-`401/402/403/404/422/429/5xx` code on the inference path** (for example `408`, `409`, `413`, or the non-standard `529` other platforms use). Checked: `/home/omega/.cache/omega-probe/docs/chutes-llms-full.txt` — the error-handling guide lists only 400/422, 401, 403, 402, 404, 429 and 5xx; the API reference response schemas document only `200` and `422`; no mention of `Retry-After`, `x-ratelimit-*` headers or any 5xx variant appears anywhere in the 42k-line capture.
- **The exact body of a `429`.** The docs say "Read the detail" without printing a verbatim body, and no authenticated probe capture is on disk.
- **Per-key numeric rate limits and concurrency ceilings.** The docs describe quotas as an admin-set per-chute map (`GET /users/me/quotas`, `/users/me/quota_usage/{chute_id}`) with no default numbers. Checked: the whole `chutes-llms-full.txt` capture.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.