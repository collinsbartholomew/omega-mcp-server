# AI21 — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

AI21's whole limits documentation is one page. What it establishes is below;
everything else is in the Not established section rather than guessed at.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Rate limits — units | "Rate limits restrict the number of requests that can be made within a specific time frame. Rate limits are commonly measured by **RPM** (requests per minute) or **RPS** (requests per second), indicating the maximum allowed number of requests a user or application can make during a time." | Requests are the only measured quantity: no token limit is mentioned, so a caller has no TPM to respect. | `https://docs.ai21.com/reference/api-rate-limits.md` (fetched 2026-12-14) |
| Rate limits — numbers | Foundation models, "when accessed on the AI21 Platform via our SDK or REST endpoints": **Jamba Large** 10 RPS / 200 RPM; **Jamba Mini** 10 RPS / 200 RPM. | Two ceilings per model — a per-second one and a per-minute one — so a caller must pace against the tighter of the two. | `https://docs.ai21.com/reference/api-rate-limits.md` |
| Raising limits | "If you require a higher limit for your particular use case, please don't hesitate to get in touch with us at sales@ai21.com." | Limits are raised by contacting sales, not by a self-serve tier ladder. | `https://docs.ai21.com/reference/api-rate-limits.md` |
| Cloud-provider limits | "Cloud providers have their own rate limits. For instance, Amazon SageMaker rate limits are determined by the instance that you deploy to hold the model. Amazon Bedrock has their own pricing and rate limits for AI21 model usage." | The AI21-platform numbers do **not** apply when the model is reached through a cloud marketplace — the deployment shape sets the ceiling there. | `https://docs.ai21.com/reference/api-rate-limits.md` |
| Async run states | A run retrieved by ID has a status that "can be `completed`, `failed`, or `in_progress`". | A three-state async job model; `failed` is the only failure signal documented, with no reason attached. | `https://docs.ai21.com/reference/retrieve-run.md` |
| SDKs | "AI21 offers Python and TypeScript libraries that simplify the process of using our LLMs' API." | The supported clients; no retry behaviour is documented for either SDK. | `https://docs.ai21.com/llms.txt` (SDK page description) |
| Product surface | The index covers Maestro (an orchestration layer with RAG, validated output and user-provided tools), MCP and HTTP tools, and Jamba foundation models. | Maestro and Jamba are separate surfaces; the rate-limit numbers published are for "Foundation models". | `https://docs.ai21.com/llms.txt` |

## Not established

- **What an over-limit call answers.** The rate-limits page states the numbers but never says which status code or body an exceeded limit returns, and no error documentation exists to fill that in. Checked: `https://docs.ai21.com/reference/api-rate-limits.md` and the full 56-page index `https://docs.ai21.com/llms.txt`.
- **Whether a rate-limit answer carries `Retry-After` or any rate-limit header.** No header is named anywhere in AI21's documentation. Checked: the same two sources.
- **Retry/backoff semantics, concurrency limits, tier structure, timeouts, pagination and idempotency.** None is documented. Checked: the whole index.
- **Whether the per-second and per-minute limits are shared across models or per model.** The table is per model but the docs do not say whether the buckets are shared. Checked: the same page.
- **Streaming** — the index lists capabilities, but no stream contract or end marker is documented. Checked: the same index.
- **No dated probe capture.** The folder README records only an unauthenticated route probe, so the behaviours above cannot be extended from evidence either.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.