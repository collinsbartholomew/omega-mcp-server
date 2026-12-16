# LIGHTNINGAI — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Three message shapes, one per host situation: a JSON body on the old host (the
`moved` envelope), a plain-HTML access page on the new host, and the Model API's
documented `429` (whose body text the docs never publish — only the four
`x-ratelimit-*` headers that accompany it).

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `410` | `{"error":"moved","message":"The Lightning API has moved to https://platform.lightning.ai. Upgrade the Lightning SDK and CLI: pip install -U lightning-sdk. Point OpenAI-compatible clients at https://platform.lightning.ai/api/v1.","platform":"https://platform.lightning.ai"}` | The API moved. The message carries three facts in one body: the new host (`platform.lightning.ai`), the SDK/CLI upgrade command (`pip install -U lightning-sdk`), and the OpenAI-compatible base URL to use (`https://platform.lightning.ai/api/v1`); a separate `platform` field repeats the host. Observed on both `GET /api/v1/models` and `POST /api/v1/chat/completions` at `lightning.ai`. | Re-point the client, upgrade the SDK. A matcher should key on `"error":"moved"`; the `message` field is the operator-facing hint. | Live probes 2026-12-14 `/tmp/mcp-docs/probes/lightningai.txt` |
| `403` | `This page isn't available. It may not be open to you yet, or the link may be out of date. If you think it should work, contact support and include this page's address. Go to Lightning AI.` — an HTML page ("empty-state" styled), `Content-Type: text/html; charset=UTF-8`, no JSON and no challenge form. | The new host's pages are not open to this caller (unauthenticated/region-gated or not yet available). The text itself offers the two candidate causes: "not open to you yet" or "the link may be out of date". | Nothing to fix client-side; the family remains unverified until a keyed probe. A parser expecting JSON finds none — classify this shape (HTML 403 with this text) as "cannot verify", not as API `PERMISSION_DENIED`. | Live probes 2026-12-14 `/tmp/mcp-docs/probes/lightningai.txt` (`platform.lightning.ai/v1/models`, `/v1/chat/completions`, `/api/v1/models`) |
| `429` | Body text not published; the docs document only the response headers: `x-ratelimit-limit-requests` ("Requests allowed per minute"), `x-ratelimit-remaining-requests` ("Requests left this minute"), `x-ratelimit-limit-tokens` ("Tokens allowed per minute"), `x-ratelimit-remaining-tokens` ("Tokens left this minute"). | A request over the per-minute request or token limit for that model on the organization's plan. | Read the four headers to pace; the limits are per model per minute and set by the organization's plan, so a ceiling reached on one model says nothing about another. | `https://lightning.ai/docs/platform/inference/model-apis` (fetched 2026-12-14; Rate limits table) |
| Documented client configs (not errors) | Claude Code: `{"env":{"ANTHROPIC_BASE_URL":"https://lightning.ai","ANTHROPIC_API_KEY":"<your-api-key>","ANTHROPIC_MODEL":"claude-opus-4-7"}}`; OpenCode: `LIGHTNING_MODEL_API_KEY` + `options.baseURL "https://lightning.ai/api/v1"`, models `deepseek-v4.1-flash`, `glm-5.3`. | The documented integration surface: one API "accepts OpenAI and Anthropic requests", so an existing client "works once you change its base URL and key". Model ids in the catalog carry a provider prefix (`openai/gpt-5`, `deepseek-v4.1-flash`, `glm-5.3`), except Claude ids in `ANTHROPIC_MODEL`, which drop the `anthropic/` prefix. | Per-client base URLs differ by wire: OpenAI-shaped clients use `…/api/v1`; the Anthropic SDK uses the bare origin (it appends `/v1/messages` itself). | `https://lightning.ai/docs/platform/inference/model-apis` (fetched 2026-12-14; Call a model, Connect Claude Code, Connect OpenCode) |
| Low-credit notice (not an API status) | "When credits are running low, Lightning AI will warn users and then attempt to gracefully shut down all workloads and Studios." | Credit exhaustion is handled by warnings and workload shutdown, not by a documented API status. | Watch credits; "To continue using Lightning AI, either wait for additional free credits or purchase additional credits." | `https://lightning.ai/docs/platform/overview/faq/billing` (fetched 2026-12-14) |

## Not established

- **The 429's message body and any error codes** for the Model API — the docs publish only the headers. Checked: model-apis page in full; no error reference exists in the docs index.
- **Any other Model API message** (401/400/5xx bodies): no catalogue published. Checked: model-apis page, docs llms.txt index.
- **The new host's authenticated message shapes** — access-gated from this host. Checked: three probes of `platform.lightning.ai` (all the 403 HTML page).