# AZUREOPENAI — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD (retry with backoff and jitter, honour `retry-after-ms`):
`429` from real rate limiting — "Occasional transient 429s are expected behavior,
not a service defect" on shared Standard deployments — including a **temporary
rate-limit adjustment** that lowers the effective limit without changing
configured quota. PERMANENT REJECTION: content-filter and parameter rejections,
auth failures, and wrong deployment/resource paths. The Azure spec documents no
per-code status table for the inference API (each non-200 is a documented
`default` error response), so the rejection codes that would be permanent are
listed below only where the fetched pages establish them.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. Chat completion object (`id`, `choices`, `created`, `model`, `object: "chat.completion"`) or the streamed chunk sequence; on Azure the success body additionally carries `prompt_filter_results[].content_filter_results` for prompt filtering. | Info | Accept the answer; read `prompt_filter_results` to know whether the prompt was filtered before generation. | `https://raw.githubusercontent.com/Azure/azure-rest-api-specs/main/specification/ai/data-plane/OpenAI.v1/azure-v1-v1-generated.json` (fetched 2026-12-14; `/chat/completions` 200 response) |
| `default` (any non-200) | The documented error envelope for every inference operation: `{"code": ..., "message": ..., "param": ..., "type": ..., "inner_error": {...}}` with `code` and `message` required, and an `apim-request-id` response header ("A request ID used for troubleshooting purposes"). | Error | Parse `code`/`message`; save `apim-request-id` for support. The spec gives no per-status enumeration — every non-200 is this `default` shape. | `https://raw.githubusercontent.com/Azure/azure-rest-api-specs/main/specification/ai/data-plane/OpenAI.v1/azure-v1-v1-generated.json` (fetched 2026-12-14; `/chat/completions`, `/completions`, `/embeddings` `default` response) |
| Content-filter rejection (body code, document-level) | `ResponsibleAIPolicyViolation` as the `inner_error` code — "The prompt violated one of more content filter rules." The success-time filter results carry per-category `severity`/`filtered` fields (sexual, violence, hate, self_harm, profanity, jailbreak, custom_blocklists). | Error (PERMANENT REJECTION of the content — not overload) | Change the prompt/content per the filter categories; retrying the same content cannot succeed. | `https://learn.microsoft.com/en-us/azure/ai-foundry/openai/reference` (fetched 2026-12-14; `innerErrorCode` enum — "ResponsibleAIPolicyViolation The prompt violated one of more content filter rules.") |
| `429` | "When the deployment reaches its TPM limit, further requests receive an HTTP 429 response until token capacity becomes available." Also returned when RPM (requests per minute) is exceeded — "If this average flow isn't maintained… requests might receive a 429 response" — and during a shared-pool **temporary rate-limit adjustment**: "requests that would have been accepted under normal conditions return 429 responses — even though your configured quota didn't change… The adjustment is temporary and typically resolves within a few hours." | Error (TRANSIENT OVERLOAD) | "Retry with backoff — honor the `retry-after-ms` header"; spread traffic across deployments/regions; ramp gradually. For a suspected temporary adjustment, compare `x-ratelimit-limit-tokens` against the configured TPM; sustained 429s below approved quota are a support case, not a bench fault. | `https://learn.microsoft.com/en-us/azure/ai-foundry/openai/how-to/quota` (fetched 2026-12-14; "Understanding rate limits", "Why you might see 429s even when token usage metrics are below quota") |
| `400`-shaped pre-limit rejection | Input-length-limit rejections land as `HTTP 400`, and the docs note they "might still count toward rate limiting but won't appear in billed token metrics". | Error (PERMANENT REJECTION of the request — but it consumed rate-limit headroom) | Shorten/correct the input; do not expect the metric to show the consumption. | `https://learn.microsoft.com/en-us/azure/ai-foundry/openai/how-to/quota` (fetched 2026-12-14; "Why you might see 429s even when token usage metrics are below quota" — common reason 1) |

## Not established

- **A documented per-status error table for the inference API.** The Azure OpenAI v1 spec defines one `default` error response for every non-200 (no 401/404/409/500 enumeration), and the image/audio GA reference only enumerates `200` plus that default. Checked: `https://raw.githubusercontent.com/Azure/azure-rest-api-specs/main/specification/ai/data-plane/OpenAI.v1/azure-v1-v1-generated.json` and `https://learn.microsoft.com/en-us/azure/ai-foundry/openai/reference` (both fetched 2026-12-14). The full text reference on `learn.microsoft.com/en-us/rest/api/microsoft-foundry/azureopenai/chat` renders client-side and did not yield a status table from the downloaded HTML.
- **Verbatim `401`/`404`/`409` message strings** (e.g. deployment-not-found wording). Not printed on the fetched pages. Checked: same two sources.
- **Whether Azure returns `503` on the inference path** and its wording. Not documented on the fetched pages. Checked: same two sources plus `https://learn.microsoft.com/en-us/azure/ai-foundry/openai/quotas-limits` (fetched 2026-12-14).
- **Any live probe of this route.** The README records first-party-documentation verification only (per-resource URL), no unauthenticated probe — Azure OpenAI has no keyless inference surface to probe. Checked: `rust/docs/providers/AZUREOPENAI/README.md`.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.