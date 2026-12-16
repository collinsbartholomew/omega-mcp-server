# REQUESTY — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Requesty prints its whole error catalogue with verbatim messages
(`/tmp/pdocs/rq-error-codes.md`, from `https://docs.requesty.ai/features/error-codes`),
so every string below is the platform's own text. The envelope is
`{"error": {"origin": "router"|"provider", "message": "…"}}` — the `origin` field
names whether Requesty or an upstream produced it.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Any | `{"error":{"origin":"router","message":"Unauthorized"}}` | The documented `401` body shape — confirmed by dated probe: `POST https://router.requesty.ai/v1/chat/completions` → 401, 2026-12-14T05:25Z. | Send `Authorization: Bearer sk-...`. | `/tmp/probe-results.txt` (2026-12-14); `/tmp/pdocs/rq-error-codes.md` (Authentication & Authorization) |
| `404` (example printed by the docs) | `{"error":{"origin":"router","message":"Provider and/or model not supported"}}` | The provider/model pair is not in the library. | Check the model library. | `/tmp/pdocs/rq-error-codes.md` (example error response) |
| `400` (example printed by the docs) | `{"error":{"origin":"router","message":"Invalid model, expected: \"provider/model\""}}` | The `model` field is not in `provider/model` form. | Use `provider/model` (e.g. `openai/gpt-6-sol`). | `/tmp/pdocs/rq-error-codes.md` (Request Validation; router-error tab) |
| `529` (example printed by the docs) | `{"error":{"origin":"provider","message":"The provider is overloaded, please try again"}}` | Upstream overload — the docs' canonical provider-side transient. | Wait and retry, or fail over via policy. | `/tmp/pdocs/rq-error-codes.md` (provider-error tab) |
| `401` | `Unauthorized` | No `Authorization` header, or empty. | Include the bearer header. | `/tmp/pdocs/rq-error-codes.md` |
| `402` | `Insufficient balance, top up at: [https://app.requesty.ai/settings](https://app.requesty.ai/settings)` | Organization balance exhausted. | Top up or contact the admin. | `/tmp/pdocs/rq-error-codes.md` |
| `403` | `Invalid authorization token` | Key invalid, expired or revoked. | Generate a new key at app.requesty.ai/api-keys. | `/tmp/pdocs/rq-error-codes.md` |
| `403` | `Your account has been restricted...` | Organization restricted for a policy violation. | Contact support@requesty.ai. | `/tmp/pdocs/rq-error-codes.md` |
| `403` | `Requests from this IP address are not allowed for your organization...` | Allowed-IPs policy and the request came from another address. | Send from an allowed address or have an admin add it on the Compliance page. | `/tmp/pdocs/rq-error-codes.md` |
| `403` | `Provider blocked by policy` | Model not in the approved-models or access-list for the key (also used when org routing policy blocks the model). | Ask an admin to add the model, or use an approved model. | `/tmp/pdocs/rq-error-codes.md` (Auth table; Security & Guardrails) |
| `403` | `` `requesty.sample` is only available for organizations on the enterprise plan `` | The request set `requesty.sample.webhook_url`; Sample Requests is Enterprise-only. | Remove the `sample` object or upgrade. | `/tmp/pdocs/rq-error-codes.md` |
| `412` | `Reached monthly spend limit for API key` | Monthly cap for the key/project reached. | Wait for the next billing cycle or ask an admin to raise the spend limit. | `/tmp/pdocs/rq-error-codes.md` |
| `400` | `Invalid request format` | Malformed body, missing required fields, or invalid JSON. | Fix the body against the API reference. | `/tmp/pdocs/rq-error-codes.md` |
| `400` | `Request body is empty` | Empty body sent. | Provide a valid JSON body. | `/tmp/pdocs/rq-error-codes.md` |
| `413` | `Request body exceeds the size limit. Send fewer or smaller images and files, or compact the conversation history. Limit = {limit} MB` | Body over the endpoint cap (50MB chat/messages/responses/embeddings/decisions/image-gen/speech; 32MB audio transcriptions; 20MB image edits). | Shrink images/history; do not retry the same body. | `/tmp/pdocs/rq-error-codes.md` |
| `400` | `Invalid model, expected: "provider/model"` | Model format wrong. | Use `provider/model`. | `/tmp/pdocs/rq-error-codes.md` |
| `400` | `Invalid model params` | Region, reasoning effort or similar params invalid. | Check supported model parameters and region suffixes. | `/tmp/pdocs/rq-error-codes.md` |
| `404` | `Provider and/or model not supported` | Unknown provider/model pair. | Check the model library spelling. | `/tmp/pdocs/rq-error-codes.md` |
| `400` | `Routing policy is unknown` | The referenced `policy/<name>` does not exist. | Verify or create the policy. | `/tmp/pdocs/rq-error-codes.md` |
| `422` | `Routing policy uses forbidden models or BYOK is missing` | All policy models are outside the access list or need unconfigured BYOK keys. | Fix access list or BYOK config. | `/tmp/pdocs/rq-error-codes.md` |
| `500` | `Routing policy is corrupted` | Policy exists but failed to compile into a valid plan. | Re-create the policy. | `/tmp/pdocs/rq-error-codes.md` |
| `500` | `Smart routing failed` | The smart-routing classifier could not select a model. | Retry; if persistent, fall back to a specific model or policy. | `/tmp/pdocs/rq-error-codes.md` |
| `429` | `Too many requests` (origin `provider`) | Upstream provider rate limit. | Reduce frequency or build a routing policy that fails over. | `/tmp/pdocs/rq-error-codes.md` |
| `429` | `Your organization reached its limit of concurrent requests` (origin `router`) | Org in-flight limit exceeded — "your balance multiplied by your organization tier's multiplier". | Retry once a request finishes, top up to raise the limit, or contact support. | `/tmp/pdocs/rq-error-codes.md`; `/tmp/pdocs/rq-inflight.md` |
| `429` | `You reached your user-level limit of concurrent requests` (origin `router`) | User/group/service-account in-flight limit exceeded. | Reduce parallelism or ask an org admin to raise it. | `/tmp/pdocs/rq-error-codes.md` |
| `502` | `Provider is down: Bad Gateway` (origin `provider`) | Upstream answered 502. | Retry after a short delay; fallback policy recommended. | `/tmp/pdocs/rq-error-codes.md` |
| `502` | `There was a problem with the provider stream` (origin `router`) | Provider sent an error inside the SSE stream after streaming started. | Retry; if consistent, try another provider/model. | `/tmp/pdocs/rq-error-codes.md` |
| `503` | `The provider timed out, please try again` (origin `router`) | Upstream exceeded the timeout window. | Retry; for long requests use higher-timeout models or a fallback policy. | `/tmp/pdocs/rq-error-codes.md` |
| `424` | `Invalid provider response format` (origin `router`) | Provider response unparseable. | Retry — "typically a transient provider issue"; if persistent, contact support. | `/tmp/pdocs/rq-error-codes.md` |
| `424` | `Provider response missing usage` (origin `router`) | Provider omitted token usage. | Retry — "a transient provider issue". | `/tmp/pdocs/rq-error-codes.md` |
| `529` | `The provider is overloaded, please try again` (origin `provider`) | Upstream overloaded — "common with Anthropic". | Wait and retry, or fail over via policy. | `/tmp/pdocs/rq-error-codes.md` |
| `504` | `Provider is down: Gateway timeout` (origin `provider`) | Upstream returned 504. | Retry after a short delay; set up automatic failover. | `/tmp/pdocs/rq-error-codes.md` |
| `403` | `Provider blocked by policy` (guardrails section) | Organization routing policy blocks the model. | Use an allowed model or update the policy. | `/tmp/pdocs/rq-error-codes.md` (Security & Guardrails) |
| `400` | `Request security policy not found` | Guardrail policy referenced in configuration does not exist. | Verify guardrail configuration in the dashboard. | `/tmp/pdocs/rq-error-codes.md` |
| `400` | `Request violated security policy` | Guardrail violation with the `block` action. | Review content or update guardrail settings (false positive?). | `/tmp/pdocs/rq-error-codes.md` |
| `499` | `Client closed connection` | Client disconnected before completion. | Raise the client timeout; keep streams open until the end. | `/tmp/pdocs/rq-error-codes.md` |
| `499` | `Stream interrupted, please try again` | Stream broke after data was already sent. | Retry; ensure a stable network connection. | `/tmp/pdocs/rq-error-codes.md` |
| `500` | `Internal server error` | Unexpected router error. | Retry; if persistent, contact support with the request ID. | `/tmp/pdocs/rq-error-codes.md` |
| `500` | `Get API key configuration failed` | Router failed to load the key's configuration. | Retry; may be a temporary platform issue. | `/tmp/pdocs/rq-error-codes.md` |
| `500` | `Apply rate-limit failed` | The rate-limiting system errored internally. | Retry — "a transient infrastructure issue". | `/tmp/pdocs/rq-error-codes.md` |
| `400` | `Your input is {actual} tokens, which exceeds the model's maximum context length of {max} tokens.` | Input over the model's window (provider-specific error translated by Requesty). | Shorten messages, remove history, or summarize. | `/tmp/pdocs/rq-error-codes.md` (Context Length Errors) |
| `400` | `Your input is {actual} tokens and max_tokens is {max}, which together exceed the model's context limit of {limit} tokens.` | Input + completion budget overflow. | Lower `max_tokens` or shorten input. | `/tmp/pdocs/rq-error-codes.md` |
| `400` | `Your input exceeds the model's maximum context length.` | Same, without token counts. | Shorten messages; check the model library for window sizes. | `/tmp/pdocs/rq-error-codes.md` |
| `400` | `max_tokens must be greater than thinking.budget_tokens.` | Reasoning budget exceeds output budget. | Increase `max_tokens` or decrease `thinking.budget_tokens`. | `/tmp/pdocs/rq-error-codes.md` |
| `400` (policy creation) | `retries must be at most 5` / `total retries across all models must be at most 35` | A routing policy was created/updated above the retry caps. | Keep per-model retries 1–5 and the total ≤35. | `/tmp/pdocs/rq-fallback.md` ("How Retries Work") |

## Not established

- **The body of a free-model rate-limit answer.** The free-models page says "requests to free models return a rate limit error until the window resets" without printing the body or naming the status. Checked: `/tmp/pdocs/rq-freemodels.md`, `/tmp/pdocs/rq-error-codes.md`.
- **Any body carrying `Retry-After` or the `x-request-id` value format.** The header is documented ("Every response includes an `x-request-id` header") but no captured response with it is on disk. Checked: `/tmp/probe-results.txt` (2026-12-14 — the 401 response carried no `x-request-id`), `/tmp/pdocs/rq-error-codes.md`.
- **Upstream providers' own message wording when Requesty relays them.** The docs show the translated router message; the raw provider text is not published. Checked: `/tmp/pdocs/rq-error-codes.md`.