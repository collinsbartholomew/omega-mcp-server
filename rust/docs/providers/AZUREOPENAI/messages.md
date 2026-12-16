# AZUREOPENAI — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Azure documents the error message *envelope* in the v1 spec (every inference
operation's non-200 is one `default` response with `code`, `message`, `param`,
`type` and `inner_error`, plus the `apim-request-id` header) but prints almost no
verbatim strings; the quota how-to quotes its own header/behaviour words instead.
Everything below is quoted from the fetched sources; nothing is invented, and the
gaps are named in "Not established" rather than filled.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Envelope shape (any non-200) | `{"code": ..., "message": ..., "param": ..., "type": ..., "inner_error": {...}}` — `code` and `message` required | The documented error object for `/chat/completions`, `/completions`, `/embeddings` and the other inference operations. | Parse `code` programmatically; `message` is the human-readable text the bridge relays. | `https://raw.githubusercontent.com/Azure/azure-rest-api-specs/main/specification/ai/data-plane/OpenAI.v1/azure-v1-v1-generated.json` (fetched 2026-12-14; `default` response schema) |
| Header on any response | `apim-request-id` — "A request ID used for troubleshooting purposes." | Correlates the call with Azure's API management logs. | Save it with every failure for support. | `https://raw.githubusercontent.com/Azure/azure-rest-api-specs/main/specification/ai/data-plane/OpenAI.v1/azure-v1-v1-generated.json` (fetched 2026-12-14; 200 and `default` response headers) |
| `inner_error` code | `ResponsibleAIPolicyViolation` — "The prompt violated one of more content filter rules." | The inner error code Azure's reference documents for content-filter rejection (image/audio GA reference `innerErrorCode` enum). | Change the prompt/content; retrying the same content cannot succeed. | `https://learn.microsoft.com/en-us/azure/ai-foundry/openai/reference` (fetched 2026-12-14; `innerErrorCode` enum: "ResponsibleAIPolicyViolation — The prompt violated one of more content filter rules.") |
| Success-body filter annotation | `prompt_filter_results[].content_filter_results` — per-category objects `{"filtered": bool, "severity": "safe"|"very_low"|"low"|"medium"|"high"}`, plus `jailbreak`/`profanity` detected flags and `custom_blocklists` | Prompt-side filtering results delivered inside a 200 body. | Read these before treating a 200 as an unfiltered answer. | Same spec (`/chat/completions` 200 `prompt_filter_results`) · `https://learn.microsoft.com/en-us/azure/ai-foundry/openai/reference` (fetched 2026-12-14; `dalleFilterResults` severity scale) |
| `429` guidance words | "honor the `retry-after-ms` header"; "The adjustment is temporary and typically resolves within a few hours once traffic stabilizes." | The quota how-to's own words for 429 recovery and for the shared-pool temporary rate-limit adjustment. | Retry with backoff; ramp gradually; escalate only sustained 429s below approved quota. | `https://learn.microsoft.com/en-us/azure/ai-foundry/openai/how-to/quota` (fetched 2026-12-14; "Why you might see 429s even when token usage metrics are below quota") |

## Not established

- **A verbatim `429` body.** The docs describe when the 429 occurs and quote the `retry-after-ms` header name, but print no sample body for a rate-limit 429. Checked: `https://learn.microsoft.com/en-us/azure/ai-foundry/openai/how-to/quota` and `/quotas-limits` (both fetched 2026-12-14) and the v1 spec (fetched 2026-12-14).
- **Verbatim `400`/`401`/`404` bodies** (e.g. the classic "Requests to the CreateChatCompletion Operation under Azure OpenAI API version … have exceeded call rate limit" string) — not present on the fetched pages. Checked: same three sources.
- **A verbatim content-filter message.** Only the `ResponsibleAIPolicyViolation` description is quoted; no full JSON sample is printed. Checked: `https://learn.microsoft.com/en-us/azure/ai-foundry/openai/reference` (fetched 2026-12-14).
- **Streaming error events over SSE.** The v1 spec defines streamed chunk schemas but the fetched pages document no in-stream `error` event shape for the chat surface. Checked: the v1 spec (fetched 2026-12-14).