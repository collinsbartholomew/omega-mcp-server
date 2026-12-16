# SCALEWAY — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Scaleway publishes two error envelopes and their field names, but no example
message text. The strings below are the headings and cause sentences its
troubleshooting page uses — the platform's own words, quoted, with the shape
stated separately.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Any non-2xx, recent models | `{"error": {"message": string, "type": string, "param": null, "code": number}}` | Recent models (Mistral Small 3.2, GPT-OSS 120b, Qwen3 235b) use a nested `error` object; `code` is a **number**. | Read `code` as a number; do not expect a string code. | `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx` (Recent models tab) |
| Any non-2xx, legacy models | `{"object": "error", "message": string, "type": string, "param": null, "code": number}` | Legacy models (Llama 3.3, Gemma 3) use a flat `object: "error"` shape; "We are gradually upgrading the error message format for legacy models". | A parser must accept both envelopes; the flat one is being phased out. | `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx` (Legacy models tab) |
| `400` | Heading: `400: Bad Request - You exceeded maximum context window for this model` | Input (or input plus `max_completion_tokens`) exceeds the model's context window. | Reduce the input below the model's window — and note the doc's warning that a third-party tool such as an IDE must be reconfigured, not just the request. | `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` |
| `400` | Heading: `400: Bad Request - Invalid JSON body` | "You provided a JSON body that does not follow the standard JSON structure, therefore your request cannot be analyzed." | Fix quoting/escaping of `"` `'` `,` `\n` `\\`. | `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` |
| `400` | Heading: `400: Invalid Request error - Text must be "grounding"` | An OCR model was asked for the grounding feature but the trigger word was misspelled. | Spell `grounding` exactly and put it in the `content` array of the user message alongside the file. | `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` |
| `401` | Cause sentence: the `authorization` header is missing. | No credentials on the request. | Send the API secret key. | `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx` |
| `403` | Heading: `403: Forbidden - Insufficient permissions to access the resource` | "You are not providing valid credentials / You do not have the required IAM permissions sets / You are not connecting to the right endpoint URL." | Provide a secret key with `GenerativeApisFullAccess` (or narrower), and use the project URL `https://api.scaleway.ai/{project_id}/v1`. | `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` |
| `404` | Heading (documented issue): a client still calling `/v1/completions` against a chat-only deployment | The requested resource (or the older completions route) does not exist. | Reconfigure the tool for `/v1/chat/completions`, or proxy-rewrite `/v1/completions` to it. | `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` |
| `416` | Heading: `416: Range Not Satisfiable - max_completion_tokens is limited for this model` | "You provided a value for `max_completion_tokens` that is too high and not supported by the model you are using." | Remove the field or reduce it below the model's supported value, or switch to a model with a higher cap. | `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` |
| `422` | Cause sentences: `Model Not Found` ("The `model` key is present in the request payload, but the corresponding model is not found") and `Missing Model` ("The `model` key is missing from the request payload"). | Two different 422s with the same status: a bad model id and an absent one. | Supply a supported `model`, or add the key. | `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx` |
| `423` | Heading: `423: Model Locked` | "This model has been disabled from quotas or consumption limits" — account blocked or no valid payment method, project rate limit set to 0, or daily/monthly user rate limit set to 0. | Validate the payment method or raise the limit above 0; a configuration fix, not a wait. | `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` |
| `429` | Headings: `429: Too Many Requests - You exceeded your current quota of requests/tokens per minute` and `429: Too Many Requests - You exceeded your current threshold of concurrent requests` | Three distinct 429 causes under one status: too many requests, too many tokens, too many concurrently open HTTP sessions. | Smooth the rate, cut token volume, and close open sessions; read the `x-ratelimit-*` headers to pace. | `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` |
| `500` | Cause sentence: "An unexpected internal error has occurred within Scaleway's systems." | Server-side failure. | Retry; if it persists, open a support ticket. | `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx` |
| `504` | Heading: `504: Gateway Timeout` | "The query is too long to process" (even within the context window) or "The model goes into an infinite loop while processing the input (which is a known structural issue with several AI models)." | Shorten the query; for a looping model, retrying reproduces the failure. | `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` |
| SSE stream, mid-flight | "For streaming responses via SSE, 5xx errors may occur after a 200 response has been returned." | A stream can fail with no status to read. | Treat a premature end as a failure; there is no error envelope guarantee in-band. | `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx` |

## Not established

- **The literal `message` strings.** No example error body appears in any Scaleway doc page captured on disk — the docs give the envelope shape and the heading text only. Checked: `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx`, `scw-troubleshooting-fixing-common-issues.mdx`, `scw-api-cli-using-chat-api.mdx`, `scw-api-cli-openai-compatibility.mdx`, `scw-costs-and-limits-rate-limits.mdx`, `scw-inference-sdk.go`.
- **The numeric `code` values** that accompany each status in the `code` field — the schema declares `code: number` without publishing any value.
- **Whether the `423` body uses a distinctive code or message.** Only the heading and causes are documented.