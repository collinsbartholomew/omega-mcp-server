# OPPER — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Opper returns errors "in the OpenAI error shape" (`error.message` / `error.code`
/ `error.type`), with one documented extension: rule refusals carry
`error.details.reason` — "The status and the error's code or type are the same for
every refusal; `error.details.reason` says which it was"
(`/tmp/pdocs/op-chat.md`). The only verbatim body on disk is the dated probe
capture below (`/tmp/probe-results.txt`, 2026-12-14T05:25Z).

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` (probe — verbatim live body) | `{"docs_url":"https://docs.opper.ai/quickstart","error":"No API key was sent. Send it as \"Authorization: Bearer <key>\". Sign up without a credit card at https://opper.ai/sign-up/free?via=api-401, or run \"npx @opperai/cli login\" to get a key. A coding agent can instead connect to the MCP server at https://api.opper.ai/mcp and create the key itself once you approve it in the browser. Docs: https://docs.opper.ai/quickstart","mcp_url":"https://api.opper.ai/mcp","signup_url":"https://opper.ai/sign-up/free?via=api-401"}` | No API key on `POST /v3/compat/chat/completions`; the body is an onboarding payload — `error` string plus `docs_url`, `signup_url` (tagged `via=api-401`) and `mcp_url`. | Use `signup_url` (free, no card) or run `npx @opperai/cli login`; an agent may connect to `https://api.opper.ai/mcp` and create the key after browser approval. | `/tmp/probe-results.txt` (2026-12-14) |
| `403` (rule refusal — documented shape) | OpenAI error shape with `error.details.reason` naming the refusal: the caller's rules or the project's Model access lock refused the call. | A governance rule rejected the request before any provider ran — model access, EU-residency, ZDR, or a key IP restriction. | Read `error.details.reason`; adjust the requested model/route or the rule. The status/code/type are identical across refusals, so the reason field is the only discriminator. | `/tmp/pdocs/op-chat.md` (`403` response description); `/tmp/pdocs/op-gateway.md` ("Anything that breaks a rule is rejected at the gateway before it reaches a provider") |
| `400` (bad tier value) | Message text not published — documented behaviour: "Any other value is a `400`" for an unrecognised `service_tier`. | The `service_tier` field carried a value outside `flex`, `priority`/`fast`, `ultrafast`, `default`, and the standard-tier aliases. | Use a valid value; note `auto`, `default`, `standard`, `standard_only` and `scale` all mean standard "so clients that send them (Codex does, for example) keep working". | `/tmp/pdocs/op-tiers.md` (Request a tier) |
| `400` (batch tier misuse) | Message text not published — documented behaviour: "`service_tier: "batch"` on a normal request answers `400`". | Batch is a catalog tier reachable only through the Batch API (`POST /v3/batches`), not the request field. | Move the work to `POST /v3/batches`. | `/tmp/pdocs/op-tiers.md` (NOTE on batch) |
| `429` (flex capacity) | Message text not published — documented behaviour: "when the provider has no flex capacity the call fails with 429 instead of running at the full price." | The requested flex endpoint has no capacity; the request is refused rather than silently billed at standard. | Retry with backoff or add the standard-tier endpoint as a `models` fallback entry. | `/tmp/pdocs/op-chat.md` (`service_tier` description); `/tmp/pdocs/op-tiers.md` |
| `429`/`503` (tier unavailable, general) | Message text not published — documented behaviour: "the request fails (for example `429` or `503`). It never silently runs at the full price." | No endpoint at the requested tier could serve the request (flex case). | Backoff or fail over to a standard-tier entry; the call is never quietly upgraded to full price. | `/tmp/pdocs/op-tiers.md` (What happens when the tier isn't available) |
| `402` (spend limit) | Message text not published — documented behaviour: the call at/over the limit completes and "Opper blocks the next call with **HTTP 402 Payment Required**". | The organization monthly budget (or a project cap) is exhausted; project usage counts toward the organization budget and "is not an additional allowance". | Raise/remove the budget or cap — re-evaluated on save; adding credit does not clear the block; budgets reset at the start of each calendar month in UTC. | `/tmp/pdocs/op-spend.md` (What happens when you reach a limit; Add project caps) |
| `500` | `ErrorResponse` (OpenAI error shape), documented description "Internal server error". | Gateway-internal failure. | Retry with backoff; the `models` fallback chain does not cover gateway-internal 500s (it fires on "provider error; rate limit; timeout; a member blocked by one of your rules"). | `/tmp/pdocs/op-chat.md` (`500` response); `/tmp/pdocs/op-chat.md` (`models` field description) |
| Fallback exhaustion | No distinct message documented — when every `models` entry fails, the request returns the standard error shape for the last failure. | The fallback chain (at most 10 entries) was exhausted. | Treat as the last entry's failure; `meta.routing.served` names which model answered on success. | `/tmp/pdocs/op-chat.md` (`models` field description) |

## Not established

- **The verbatim `error.message` text for every documented status** (`400` tier misuse, `402`, `403` rule refusals, `404`, `429`/`503` tier failures, `500`) — Opper documents behaviour and shapes, not bodies, apart from the probe-captured 401. Checked: `/tmp/pdocs/op-chat.md` (whole reference), `/tmp/pdocs/op-tiers.md`, `/tmp/pdocs/op-spend.md`, `/tmp/pdocs/op-gateway.md`, `/tmp/pdocs/op-rules.md`.
- **The concrete values `error.details.reason` can take.** The field is named as the discriminator without an enumerated list. Checked: `/tmp/pdocs/op-chat.md`.
- **The upstream provider's own message when its error is relayed.** Opper re-shapes errors into the OpenAI envelope; upstream wording is not published. Checked: `/tmp/pdocs/op-chat.md`, `/tmp/pdocs/op-gateway.md`.
- **Any streaming error frame format** (an SSE `error` event or a `finish_reason` variant). The streaming page documents only the happy-path chunk shape. Checked: `/tmp/pdocs/op-streaming.md` (whole page).