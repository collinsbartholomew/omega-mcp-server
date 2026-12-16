# VENICE — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Venice publishes exactly one verbatim error string, and one whole **header-based**
protocol — the `402` x402 challenge is carried in a header, not a body.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `429` (failed-request budget) | `Too many failed attempts (> 50) resulting in a non-success status code. Please wait 30 seconds and try again. See https://docs.venice.ai/api-reference/rate-limiting for more information.` | The failed-request budget (50 per 30 s, per model per API key, on all endpoints) is exhausted. "The response body's `error` field names the threshold that tripped." | Wait 30 seconds. This is a self-inflicted budget, not a capacity limit. | `https://docs.venice.ai/api-reference/rate-limiting.md` (Error Budgets) |
| `402` (x402 challenge) | `402 Payment Required` with a `PAYMENT-REQUIRED` header "containing an `accepts` array. Each entry describes one accepted payment option, including `network`, `asset`, `payTo`, and `amount`." | A wallet-authenticated request without payment — the payment terms are in the header, not the body. | Choose the Base or Solana option, build a `PAYMENT-SIGNATURE` header from those exact details, and retry the same route. | `https://docs.venice.ai/guides/integrations/x402-venice-api.md` (fetched 2026-12-14) |
| `402` companion header | `PAYMENT-REQUIRED` (the current name); "The legacy `X-402-Payment` and `X-PAYMENT` header names are still accepted." | The response header name and its legacy aliases. | Accept all three spellings when reading a challenge. | `https://docs.venice.ai/guides/integrations/x402-venice-api.md` |
| `401` (wallet auth) | "Reusing a message returns `401` (nonce already used), as does a message issued more than 5 minutes ago." | A reused or stale signed message. | "Sign a new message with a fresh nonce for every request, either your own or the `nonce` from the latest `402` challenge, and send it within 5 minutes of its `issuedAt` time." | `https://docs.venice.ai/guides/integrations/x402-venice-api.md` |
| `SIGN-IN-WITH-X` header | "Venice expects an x402 sign-in-with-x proof in the `SIGN-IN-WITH-X` header: Base64-encoded JSON with the fields of the signed message (`domain`, `address`, `uri`, `version`, `chainId`, `type`, `nonce`, `issuedAt`, and the optional `expirationTime`, `notBefore`, `statement`, and `resources`) plus the `signature`." "The legacy `X-Sign-In-With-X` header name is still accepted, as are older payloads that send the signed `message` itself." | The wallet-authentication carrier. | "Call `createSiwxHeader()` immediately before every request." EVM wallets sign an EIP-4361 SIWE message on Base with `type: eip191`; Solana wallets sign the Solana sign-in message with Ed25519; `chainId` is the CAIP-2 identifier while the "Chain ID" line of the signed message carries the bare reference. | `https://docs.venice.ai/guides/integrations/x402-venice-api.md` |
| Top-up warning | "Sending USDC straight to a `payTo` address does not top up your balance. Credit is only added when a signed `PAYMENT-SIGNATURE` settles through `POST /x402/top-up`. Only Base and Solana are supported, so USDC sent on any other chain, including Ethereum mainnet, is not credited. The balance and transactions routes read the Venice ledger rather than the chain, so after a plain transfer they show nothing." | A plain transfer buys nothing. | Use the signed top-up flow; expect the balance routes to read the ledger, not the chain. | `https://docs.venice.ai/guides/integrations/x402-venice-api.md` |
| Agent guidance | "Read model IDs from `GET /models` and `GET /models/traits` at runtime. Don't hardcode them from memory or from these docs: models are added and retired often." | The model catalogue is volatile. | Discover models at runtime; a 404 on a remembered id is expected. | `https://docs.venice.ai/llms.txt` (Agent Instructions) |
| Agent guidance | "Quote video, music, and voice changer jobs with `POST /video/quote`, `POST /audio/quote`, and `POST /audio/voice-changer/quote` before you queue them." | Jobs must be priced before queueing. | Quote first; the quote is the price the caller must be able to pay. | `https://docs.venice.ai/llms.txt` |

## Not established

- **Any other verbatim message.** No error-code catalogue, no error envelope and no example body exist for `400`, `401` (API-key path), `403`, `404`, `500` or `503`. Checked: `https://docs.venice.ai/api-reference/rate-limiting.md`, `https://docs.venice.ai/guides/integrations/x402-venice-api.md`, `https://docs.venice.ai/llms.txt`, and the `api-reference/endpoint/...` index entries in `llms.txt`.
- **Whether the failed-request budget message is an `error` string inside an OpenAI-style envelope** — the docs say only that "The response body's `error` field names the threshold that tripped".
- **Any in-stream error event** for SSE responses.
- **No dated probe capture.** The folder README records only the documentation verification.