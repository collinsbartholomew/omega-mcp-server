# OLLAMACLOUD — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Every string below was captured live on 2026-12-14 against
`https://ollama.com`; the envelope *shapes* are additionally documented at
`https://docs.ollama.com/api/errors`. Two envelope families are in play — the
OpenAI-compatible structured object and the native bare string — and the same
401 carries different shapes depending on the path, so a classifier must accept
both.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` (catalog) | `{"object":"list","data":[{"id":"gpt-oss:20b","object":"model","created":1754352000,"owned_by":"ollama"},{"id":"mistral-large-4",...}]}` — public, with and without a key | The catalog answers keylessly; entries carry only `id`, `object`, `created`, `owned_by` (no pricing, no context window). | Use it for keyless route discovery; do not expect pricing or limits here. | Live probes 2026-12-14: `GET https://ollama.com/v1/models` with no key and with a junk key (both `200`); `GET /v1/models/gpt-oss:20b` → `{"id":"gpt-oss:20b","object":"model","created":1754352000,"owned_by":"ollama"}` |
| `401` (OpenAI-compatible) | `{"error":{"message":"Unauthorized","type":"api_error","param":null,"code":null}}` | A junk or missing `Authorization: Bearer` key on `/v1/chat/completions`. `type` is `api_error`, and `code`/`param` are `null` — the shape carries no machine-readable cause. | Replace the key; branch on `error.message`, not `error.code`. | Live probe 2026-12-14: `POST /v1/chat/completions` with `Authorization: Bearer junk-probe-key` |
| `401` (System One) | `{"error":"Unauthorized"}` | The `/v1/systemone` route answers with the bare-string envelope, not the structured one. | Accept both shapes; the same credential fault reads differently per path. | Live probe 2026-12-14: `POST /v1/systemone` with a junk key |
| `401` (native metering) | `{"error":"invalid credentials"}` | The native `/api/balance` and `/api/usage` endpoints reject a junk key with a bare string — and a distinct message from the inference paths. | Same fix (valid key); note the differing text so a bare `invalid credentials` is not misread as an inference failure. | Live probes 2026-12-14: `GET /api/balance` and `GET /api/usage?range=24h` with a junk key |
| Response headers on any call | `x-build-commit: <sha>`, `x-build-time: 2026-12-12T14:20:37-08:00`, `x-request-id: <uuid>`, `x-frame-options: DENY`, `set-cookie: aid=...; HttpOnly; Secure; SameSite=Lax` | The hosted service publishes its build identity (`x-build-commit`, `x-build-time`) on catalog responses and a per-request id. | Save `x-request-id` with a failure for support correlation. | Live probe 2026-12-14: response headers of `GET /v1/models` |

## Not established

- **The verbatim bodies for 400/402/403/404/413/429/500/502/503.** Only `401` was provoked (junk key, four paths); the rest are documented states whose strings the docs do not print. Checked: `https://docs.ollama.com/api/errors` (fetched 2026-12-13) and the 2026-12-14 probe set.
- **Cloud-side 402/403 text and the exhaustion sequence** (what a depleted-credit request returns before, at, and after depletion). Checked: the docs page; not capturable without a paid key.
- **Native `/api/chat` error envelope on the cloud path.** The docs note native errors use the `{"error": "..."}` string shape but no cloud-native chat body was captured. Checked: same sources.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.