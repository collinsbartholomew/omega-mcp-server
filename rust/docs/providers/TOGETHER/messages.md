# TOGETHER — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Together's error reference documents causes and solutions as prose — the row
labels are the docs' own words (quoted below, fetched 2026-12-14) — and points
to the message itself as the diagnostic ("The error message names the reason"
for `403`; the management API's `unknown field "..."` for `400`). No verbatim
message bodies are published, and none are invented here.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | `unknown field "..."` — the documented message shape for the dedicated model inference management API ("If a management API request returns an `unknown field "..."` error, remove the named field.") | The management-API request carries a field the endpoint does not accept. | Remove the named field; see the management-API troubleshooting page. | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `400` (other causes) | No verbatim string published; causes: misconfigured request, input tokens plus `max_tokens` over the model's context length. | Request invalid or oversized. | Validate the JSON and key; use the model's prompt format; lower `max_tokens` or set it `null` to let the model decide when to stop. | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `403` | No verbatim string published; "The error message names the reason" — plan exclusion, credit card required, passthrough models off, or account blocked. | Account/model access fault with a self-describing message. | Read the message and act on the named reason (upgrade, add payment, enable passthrough, or unblock). | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `429` | No verbatim string published; documented as serverless limiting during high demand, or a dedicated-endpoint deployment exceeding the project/org GPU quota for its GPU type. | Rate/capacity or quota breach — two different causes on one status. | Read the message to tell them apart: serverless → reduce rate/backoff; GPU quota → lower replicas, stop unused deployments, or raise quota. | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `529` | No verbatim string published; "The model has reached its maximum replica count and can't take more requests." | Model-capacity ceiling. | Backoff; persistent → contact support to raise the model's maximum replica count. | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `5xx` family | No verbatim strings published; documented meanings: `500` "An unknown server error occurred", `503` "The service is temporarily unavailable, for example during high demand", `504` "The request didn't complete in time", `524` "The connection timed out at the network edge". | Server, service, request and edge timeouts. | Wait briefly, then retry (exponential backoff for `503`); contact support if persistent. | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |

## Not established

- **A JSON error-envelope sample.** The docs document codes/causes/solutions only. Checked: `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14).
- **Verbatim `401`/`402`/`404`/`413` messages.** Not printed. Checked: same page.
- **In-stream SSE error events on the chat surface.** Not covered by the fetched pages. Checked: same page and `/docs/serverless/rate-limits` (fetched 2026-12-14).