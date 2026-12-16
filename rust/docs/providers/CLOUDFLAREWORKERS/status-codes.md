# CLOUDFLAREWORKERS — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Cloudflare publishes a complete Workers AI error table with internal codes, HTTP
codes and descriptions (all quoted below). TRANSIENT OVERLOAD: `429` code `3040`
"Capacity temporarily exceeded, please try again." (also the `rejectIfBusy`
rejection when capacity is unavailable), `408` `3007` timeout, `408` `3008`
aborted, and `429` `3036` (daily-neuron allocation exhausted — an allowance
ceiling, benchable as a free-tier boundary). PERMANENT REJECTION: every `400`
(model, data, model-agreement, request-shape faults), `403` (private-model
access, terms not agreed, account blocked, paid-plan requirement), `404`
(invalid model ID), `405` (deprecated SDK, LoRa unsupported), `410` (model
deprecated), `413` (request too large). The `429` `3036` needs a plan upgrade,
not a retry.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` `5007` | No such model — `No such model ${model} or task` | Error (PERMANENT REJECTION, model-scope) | Use an exact model ID/task pair from the Workers AI model catalog. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `400` `5004` | Invalid data — `Invalid data type for base64 input: ${type}` | Error (PERMANENT REJECTION) | Fix the input data type. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `400` `3039` | Finetune missing required files — `Finetune is missing required files (model.safetensors and config.json)` | Error (PERMANENT REJECTION) | Upload the required finetune files. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `400` `3003` | Incomplete request — `Request is missing headers or body: {what}` | Error (PERMANENT REJECTION) | Send the complete request; `{what}` names what is missing. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `403` `5018` | Account not allowed for private model — `The account is not allowed to access this model` | Error (PERMANENT REJECTION, account-scope) | Request access to the private model on this account. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `403` `5016` | Model agreement — `User has not agreed to Llama3.2 model terms` | Error (PERMANENT REJECTION until the terms are accepted) | Accept the model's terms in the dashboard, then retry. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `403` `3023` | Account blocked — `Service unavailable for account` | Error (PERMANENT REJECTION, account-scope) | Contact Cloudflare; the account is out of service. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `403` `3041` | Account not allowed for private model — `The account is not allowed to access this model` (second internal code for the same condition as `5018`) | Error (PERMANENT REJECTION, account-scope) | Request access; do not retry. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `403` `5035` | Model requires Workers Paid plan — `This model requires a Workers Paid plan. See pricing for details.` | Error (PERMANENT REJECTION on this plan — an account/entitlement boundary, not a limit) | Upgrade to Workers Paid, or route to a non-paid model. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `405` `5019` | Deprecated SDK version — `Request trying to use deprecated SDK version` | Error (PERMANENT REJECTION until the client is updated) | Update the client SDK version. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `405` `5005` | LoRa unsupported — `The model ${this.model} does not support LoRa inference` | Error (PERMANENT REJECTION, model-scope) | Use a model that supports LoRA, or call without LoRA. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `404` `3042` | Invalid model ID — `The model name is invalid` | Error (PERMANENT REJECTION, model-scope) | Correct the model name. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `410` `5028` | Model deprecated — `${model} was deprecated on ${date}. See the model catalog for alternatives.` | Error (PERMANENT REJECTION, model-scope) | Move to a catalog alternative; the message names the deprecation date. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `413` `3006` | Request too large — `Request is too large` | Error (PERMANENT REJECTION) | Reduce the request size. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `408` `3007` | Timeout — `Request timeout` | Error (TRANSIENT OVERLOAD on the timeout path) | Retry with backoff; if persistent, the request is too heavy — reduce it. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `408` `3008` | Aborted — `Request was aborted` | Error (client-side abort — the caller cancelled) | No server-side action; investigate client timeouts if frequent. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `429` `3036` | Account limited — `You have used up your daily free allocation of 10,000 neurons. Please upgrade to Cloudflare's Workers Paid plan if you would like to continue usage.` | Error (allowance ceiling — the free-tier boundary, not a transient overflow; retries do not restore service until the daily allocation resets or the plan changes) | Treat as the free-tier boundary: upgrade to Workers Paid or wait for the allocation window. Do not bench this as overload. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `429` `3040` | Out of capacity — `Capacity temporarily exceeded, please try again.` "Also returned when `rejectIfBusy` rejects a request because capacity is unavailable." | Error (TRANSIENT OVERLOAD — the benchmarkable capacity signal for this provider) | Retry with backoff and jitter; this is the row a bench should measure. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| Through-AI-Gateway calls | Errors surface as `AiGatewayError: <CODE>: <MESSAGE>` (e.g. `AiGatewayError: 7003: User Input Error`) when the call goes through AI Gateway (`env.AI.run()` with a `gateway` option, or a third-party model). | Error (delivered with the gateway's own codes, mapped at `/ai-gateway/reference/troubleshooting/`) | Map the gateway code on that reference page; the shape differs from Workers AI's own internal codes. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14; "Errors from AI Gateway") · `https://developers.cloudflare.com/ai-gateway/reference/troubleshooting/` (fetched 2026-12-14) |

## Not established

- **A documented `401` for Workers AI's own REST surface.** The error table lists no authentication-failure row (auth is via Cloudflare account credentials on `api.cloudflare.com`); the README records documentation-verified per-account URL, no live probe. Checked: `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) and `rust/docs/providers/CLOUDFLAREWORKERS/README.md`.
- **Rate-limit response headers on the Workers AI surface.** The limits page documents per-task-type RPM ceilings but no response headers reporting them. Checked: `https://developers.cloudflare.com/workers-ai/platform/limits/` (fetched 2026-12-14).
- **A `500`/`502`/`503` row for Workers AI's own inference path** — the table lists none; gateway-side `500`/`503` codes (2002/7005) belong to the AI Gateway surface. Checked: both pages fetched 2026-12-14.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.