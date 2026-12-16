# LIGHTNINGAI — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

This family's live surface is in migration, and the two hosts answer differently:

- **Old host, `lightning.ai/api/v1`** (probe 2026-12-14): every route answers
  `410 {"error":"moved", …}` — the API moved to `platform.lightning.ai`. This is a
  **PERMANENT REJECTION of the old base URL**: no retry and no credential changes
  it; the remedy is the new host.
- **New host, `platform.lightning.ai`** (probe 2026-12-14): `/v1/…` and `/api/v1/…`
  answer `403` with a plain-HTML access page ("This page isn't available. It may
  not be open to you yet, or the link may be out of date") from this host — the
  page is access-gated for unauthenticated callers, so the new host's exact path
  behaviour **cannot be confirmed without a key**. The migration body itself names
  the target as `https://platform.lightning.ai/api/v1` for OpenAI-compatible
  clients.

Beyond those two probes the platform documents exactly one status for its Model
API — the `429` rate limit — so the table is short by documentation, not by
research: the Model API docs publish no other error code, no error catalogue,
and no status page.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `410` `moved` | The old API host refuses every route with a JSON body: `{"error":"moved","message":"The Lightning API has moved to https://platform.lightning.ai. Upgrade the Lightning SDK and CLI: pip install -U lightning-sdk. Point OpenAI-compatible clients at https://platform.lightning.ai/api/v1.","platform":"https://platform.lightning.ai"}`. Observed on `GET /api/v1/models` and `POST /api/v1/chat/completions` (Server: cloudflare, Content-Type: application/json). | Error (PERMANENT REJECTION of the old base URL) | Re-point the client at `https://platform.lightning.ai/api/v1` and upgrade `lightning-sdk` (`pip install -U lightning-sdk`). Do not retry the old host — the 410 is a terminal answer, not a wait. Remove `https://lightning.ai/api/v1` from the routing table; the inventory's base URL must move with it. | Live probes 2026-12-14 `/tmp/mcp-docs/probes/lightningai.txt` |
| `403` (access page, new host) | `platform.lightning.ai/v1/models`, `POST /v1/chat/completions` and `GET /api/v1/models` answer `403` with `Content-Type: text/html; charset=UTF-8` — a styled access page: "This page isn't available / It may not be open to you yet, or the link may be out of date / If you think it should work, contact support and include this page's address / Go to Lightning AI." | Error (access-gated from this host — not an API envelope) | Treat as "cannot verify": the family stays do-not-ship until a key confirms the new host's routes. Do not classify this 403 as an API `PERMISSION_DENIED` — it is the edge page, with no JSON, no canonical code and no auth challenge in the body. | Live probes 2026-12-14 `/tmp/mcp-docs/probes/lightningai.txt` |
| `200` (marketing host) | `GET https://lightning.ai/` answers `200` (the Lightning AI marketing site). | Info | Liveness of the domain proves nothing about the API — the API routes on the same domain 410. Probe `/api/v1`, not `/`. | Live probe 2026-12-14 `/tmp/mcp-docs/probes/lightningai.txt` |
| `429` (documented Model API limit) | "Your organization's plan sets how many requests and tokens it can send to each model per minute. A request over the limit gets a `429` response." The limits and remainders are reported in `x-ratelimit-limit-requests`, `x-ratelimit-remaining-requests`, `x-ratelimit-limit-tokens`, `x-ratelimit-remaining-tokens`. | Error (TRANSIENT OVERLOAD) | Pace to the header values; the limits are per model per minute at the organization (plan) level, so one model's ceiling does not imply another's. No retry/backoff guidance is published beyond the headers themselves. | `https://lightning.ai/docs/platform/inference/model-apis` (fetched 2026-12-14; Rate limits) |

## Not established

- **Any other Model API status code** (401 for a bad key, 400 for a malformed body, 5xx): the docs publish no error catalogue for the Model API, and the new host is access-gated from this host. Checked: `https://lightning.ai/docs/platform/inference/model-apis` (full page — one 429 mention, no error table), the docs llms.txt index (no error/limits page under inference), live probes of both hosts.
- **The status the new host returns with a valid key** (what `/api/v1` looks like authenticated): unreachable from this host. Checked: probes of `platform.lightning.ai/v1/*` and `/api/v1/*` — all 403 access pages.
- **Whether the 410 body differs by route or method**: two routes probed (GET models, POST chat), identical. Checked: `/tmp/mcp-docs/probes/lightningai.txt`.
- **Any `Retry-After` or retry semantics on the 429**: the docs document the four `x-ratelimit-*` headers but no backoff rule. Checked: model-apis page.
- **The old concurrency-shaped limit** — an earlier pass recorded the platform's documented limit as per-project/per-user concurrency rather than requests; the current Model API docs instead document per-minute request and token limits per model (headers above), so the concurrency figure could not be re-derived from the reachable pages (it may live in the access-gated new-host docs). Checked: model-apis, autoscaling, sandbox, api-cli and billing pages fetched 2026-12-14 — the only concurrency documentation found is the deployment autoscaling metric "Max concurrent requests" (per replica, a self-serve-deployment concept, not a Model API limit).