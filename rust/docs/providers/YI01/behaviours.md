# YI01 — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

This folder has **no documented behaviour to record** — the platform is
discontinued and its docs host is unreachable. What follows is the observed
behaviour of a dead service, which matters precisely because it looks live: the
host answers fast, with well-formed envelopes and trace headers, and could be
mistaken for a healthy route.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Service state | The platform's catalogue endpoint answers `410 model_service_closed` ("Model service has been discontinued") to keyless requests, twice, and the chat endpoint answers `400 invalid_request_error` keyless / `410 server_unavailable_error` with a key, twice each. | The slot must be treated as **permanently closed**. There is no rate limit to pace against, no transient to wait out, and nothing a caller can fix. Remove the route; do not bench it. | Live probes 2026-12-14 against `https://api.lingyiwanwu.com` (`GET /v1/models`; `POST /v1/chat/completions` keyless, keyed, and body variants) |
| Misleading retry text | The keyed chat 410 body reads `{"error":{"code":"unknown","message":"try again","type":"server_unavailable_error","param":null}}` — the word "try again" on a terminal state. | Any retry policy that keys off message text rather than status will loop forever here. Classify by the `410` status and the `model_service_closed`/`server_unavailable_error` envelope types. | Live probe 2026-12-14: `POST /v1/chat/completions` with a junk Bearer key (two passes) |
| Credential-gated error shape | Keyless chat → `400 invalid_request_error`; the same request with any `Authorization` header → `410 server_unavailable_error`. The front door still distinguishes "no credential" from "credential presented", but no key error (`401`/`403`) is ever produced. | A stale key in configuration looks like a 400 "invalid request" until a key is present, then 410 — neither is an auth failure. Do not spend a rotation cycle on this slot; the credential is not the problem. | Live probes 2026-12-14: the keyless and keyed chat passes |
| Response latency | The dead service answers in milliseconds (`x-envoy-upstream-service-time: 2` ms, `req-cost-time: 2`). | A dead-but-fast endpoint passes any liveness check that only measures reachability. The routing decision must key off the 410/400 bodies, not off timeout or connection success. | Live probe 2026-12-14: response headers of `GET /v1/models` (`x-envoy-upstream-service-time: 2`, `req-cost-time: 2`) |
| Infrastructure | The host answers behind Envoy (`x-envoy-upstream-service-time`, `vary: Origin,...`) with Alibaba-edge cookies (`acw_tc`) and an `eagleeye-traceid` per response. | The corporate platform remains up (`https://www.lingyiwanwu.com` → 200, "01.AI 零一万物") while the model API is closed — the infrastructure shutdown was API-scoped, not company-scoped. | Live probes 2026-12-14 (headers; corporate host) |
| Documentation availability | The API docs hosts are unreachable from this network: `https://dev.lingyiwanwu.com` and `https://platform.lingyiwanwu.com` fail to connect (curl exit, no HTTP status). | No doc URL exists to cite for any behaviour row; the entire folder rests on the dated probes plus the recorded result from the 2026-12-13 pass. | Live probes 2026-12-14 (the two docs hosts); `rust/docs/providers/YI01/README.md` (2026-12-13 method/reprobe records) |

## Not established

- **Rate limits, retry semantics, streaming, concurrency limits, tier transitions, timeouts, pagination, idempotency, auth modes.** None of it exists to observe: the service is closed and no documentation host is reachable. Checked: the 2026-12-14 probe set against `https://api.lingyiwanwu.com` (`/v1/models` ×2 keyless, `/v1/chat/completions` ×2 keyless, ×2 keyed, `/v1` ×1 keyed) and the unreachable docs hosts `dev.lingyiwanwu.com` / `platform.lingyiwanwu.com`.
- **Whether the model list, pricing or tier surface was ever public.** The catalogue endpoint is closed before it can list anything. Checked: same probes.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.