# HYPERBOLIC — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Every string below is a **verbatim probe body** from the dated 2026-12-14 re-probe
(and matches the 2026-12-13 correction surviving in the README). Nothing is
invented; the inference surface has no other documented messages.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `404` (every inference call) | `{"object":"error","message":"This inference endpoint has been decommissioned and is no longer available.","type":"","param":null,"code":40401,"error":{"code":40401,"message":"This inference endpoint has been decommissioned and is no longer available.","type":"","param":null}}` | The inference endpoint is decommissioned — the answer is unconditional across model, body and credential. The message appears twice in the body: top-level (`object`/`message`/`code`) and inside a nested `error` object; `type` and `param` are empty/null. | Recognise `code: 40401` (or the sentence) as a permanent surface removal. Do not retry; do not re-credential; remove the route. | Dated probe 2026-12-14: `POST https://api.hyperbolic.xyz/v1/chat/completions` (model `meta-llama/Llama-3.1-8B`, valid-shaped body, no credential) · `rust/docs/providers/HYPERBOLIC/README.md` (2026-12-13) |
| `200` (host root) | `{"msg":"Hello! Welcome to Hyperbolic AI Inference."}` | A static host-greeting answer on `GET /` — it advertises an inference product that no longer exists on this API. | Do not read this as availability. A liveness probe against `GET /` reports healthy while every model call 404s. | Dated probe 2026-12-14: `GET https://api.hyperbolic.xyz/` |
| `404` (bare version route) | `{"detail":"Not Found"}` | The `/v1/` root route is not served. | Treat the whole versioned surface as removed. | Dated probe 2026-12-14: `GET https://api.hyperbolic.xyz/v1/` |

## Not established

- **Any other message, error code, or header.** The docs' inference pages return 404 as of 2026-12-14 (`/docs/inference/errors`, `/docs/inference/quickstart`, `/docs/inference/overview`, `/docs/changelog`), so no first-party message catalogue remains. Checked: those URLs (fetched 2026-12-14).
- **Whether a `Retry-After` or any rate-limit header exists.** Nothing to measure — the surface answers a static 404. Checked: the 2026-12-14 probe bodies above carry no such headers.