# LAMBDA — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

There is **no provider message** to map: the slot's inference base does not
resolve, so no HTTP response (and no error body) exists from this provider on the
inference path. The only literal strings are the local resolver's own error and
the surviving correction's words — quoted below verbatim. Nothing is invented.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| None (client-side) | `Name or service not known` — the system resolver's error for each of the four candidate hostnames (`api.lambdalabs.com`, `lambda-dev-api.lambdalabs.com`, `api.lambda.ai`, `api.lambdalabs.ai`). | No DNS record exists for any candidate base; the request never reaches a server. | Treat as a permanent routing defect: remove the slot, do not retry, do not record a provider failure. | Dated DNS check 2026-12-14 (`socket.getaddrinfo` → `gaierror [Errno -2] Name or service not known` for all four) |
| None (surviving correction) | "No DNS record exists for `api.lambdalabs.com`, nor `lambda-dev-api.lambdalabs.com`, `api.lambda.ai` or `api.lambdalabs.ai`… Lambda's docs tree documents GPU rental, not an inference API. Do not ship until a real inference base is established." | The 2026-12-13 docs-pass correction's own words, preserved in the README and inventory. | Same action: do not ship the slot. | `rust/docs/providers/LAMBDA/README.md` (corrected 2026-12-13) · `rust/configs/providers.100.md` (LAMBDA row) |

## Not established

- **Any HTTP message body, header, or status from this provider.** None can exist while the base is unresolvable. Checked: the four hostnames (dated DNS check 2026-12-14) and `rust/docs/providers/LAMBDA/README.md`.
- **Whether a future working base produces an OpenAI-shaped `{"error": {...}}` envelope.** Speculative; not documented anywhere on the fetched pages. Checked: `https://lambda.com/` and `https://lambda.com/inference-models` (fetched 2026-12-14 — no inference API reference exists).