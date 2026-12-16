# CLOUDFLAREWORKERS — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Cloudflare publishes Workers AI's messages verbatim as "Name / Internal Code /
HTTP Code / Description" rows — every string below is quoted from that table
(fetched 2026-12-14); nothing is invented. Calls routed through AI Gateway
arrive in a different shape, quoted at the bottom.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` (`5007`) | `No such model ${model} or task` | The model ID or task type is wrong. | Use an exact catalog model/task pair. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `400` (`5004`) | `Invalid data type for base64 input: ${type}` | Base64 input has the wrong data type. | Fix the input type. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `400` (`3039`) | `Finetune is missing required files (model.safetensors and config.json)` | A finetune was submitted without its required files. | Upload `model.safetensors` and `config.json`. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `400` (`3003`) | `Request is missing headers or body: {what}` | The request is incomplete; `{what}` names the missing part. | Send the complete request. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `403` (`5018` / `3041`) | `The account is not allowed to access this model` | Private-model access is not granted to this account. | Request access; two internal codes (`5018`, `3041`) carry this same message. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `403` (`5016`) | `User has not agreed to Llama3.2 model terms` | The model's terms were not accepted. | Accept the terms, then retry. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `403` (`3023`) | `Service unavailable for account` | The account is blocked from the service. | Contact Cloudflare. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `403` (`5035`) | `This model requires a Workers Paid plan. See pricing for details.` | The model is gated to the paid plan. | Upgrade or route to a non-paid model. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `405` (`5019`) | `Request trying to use deprecated SDK version` | The client SDK is deprecated. | Update the SDK. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `405` (`5005`) | `The model ${this.model} does not support LoRa inference` | LoRA was used against a model that doesn't support it. | Use a LoRA-capable model or drop the LoRA parameters. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `404` (`3042`) | `The model name is invalid` | The model ID is malformed/unknown. | Correct the model name. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `410` (`5028`) | `${model} was deprecated on ${date}. See the model catalog for alternatives.` | The model was retired on the named date. | Migrate to a catalog alternative. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `413` (`3006`) | `Request is too large` | The request exceeds the size limit. | Reduce the request. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `408` (`3007`) | `Request timeout` | The request timed out. | Retry with backoff; reduce the request if persistent. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `408` (`3008`) | `Request was aborted` | The caller aborted the request. | No server action; check client timeouts. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `429` (`3036`) | `You have used up your daily free allocation of 10,000 neurons. Please upgrade to Cloudflare's Workers Paid plan if you would like to continue usage.` | The daily free neuron allocation is exhausted. | Upgrade to Workers Paid or wait for the allocation to reset; retrying does not restore service. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| `429` (`3040`) | `Capacity temporarily exceeded, please try again.` | No capacity for the model right now; the same code appears when `rejectIfBusy` rejects a request because capacity is unavailable. | Retry with backoff and jitter — the benchmarkable overload row. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14) |
| Via AI Gateway | `AiGatewayError: <CODE>: <MESSAGE>` — the documented gateway error shape when calling through AI Gateway (`env.AI.run()` with a `gateway` option or a third-party model); the page's own example is `AiGatewayError: 7003: User Input Error`. | The call went through the gateway, whose codes differ from Workers AI's internal codes. | Map `<CODE>` on the AI Gateway troubleshooting reference. | `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14; "Errors from AI Gateway") · `https://developers.cloudflare.com/ai-gateway/reference/troubleshooting/` (fetched 2026-12-14) |

## Not established

- **A verbatim success-body shape for text generation** (the Workers AI `ai` output envelope). The errors page documents only error rows. Checked: `https://developers.cloudflare.com/workers-ai/platform/errors/` (fetched 2026-12-14).
- **A verbatim `401`/auth-failure message** on Workers AI's own surface. Not in the published table. Checked: same page.
- **Whether the internal codes appear in the response body or only in logs.** The table pairs names with codes but does not print a JSON envelope. Checked: same page.