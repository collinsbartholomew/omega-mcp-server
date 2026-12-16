# YI01 — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Because the provider never documents anything reachable from this host, every
string below is a **live capture**, each taken twice on 2026-12-14 with identical
results. The three envelopes name the discontinued service in the platform's own
words; the fourth is a stock framework answer.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `410` (catalogue, keyless) | `{"error":{"code":"model_service_closed","message":"Model service has been discontinued","type":"server_error","param":null}}` | The platform states the model service is discontinued. `param` is explicitly `null` — the body is a platform state, not a request fault. | Treat the slot as dead; remove the route from rotation. No caller fix exists. | Live probe 2026-12-14 (two passes): `GET https://api.lingyiwanwu.com/v1/models`, no key |
| `400` (chat, keyless) | `{"error":{"code":"400","message":"Invalid request","type":"invalid_request_error","param":null}}` | A chat request without a credential is refused at the front door with a generic rejection. | Do not spend effort repairing the request: the platform is closed. Supplying a key changes the code to 410 but not the outcome. | Live probe 2026-12-14 (two passes): `POST https://api.lingyiwanwu.com/v1/chat/completions`, no key |
| `410` (chat, with key) | `{"error":{"code":"unknown","message":"try again","type":"server_unavailable_error","param":null}}` | The request passed credential checking and met the closed model service. The `code` degrades to `unknown` and the message is the generic `try again` — a misleading instruction on a terminal state. | **Do not retry.** A 410 carrying the word "try again" is the trap in this folder: the service is gone, and the retry-shaped text is boilerplate. Classify by the status, not the verb. | Live probe 2026-12-14 (two passes): `POST /v1/chat/completions` with `Authorization: Bearer sk-invalid-probe` |
| `404` (bare path, with key) | `{"timestamp":"2026-12-14T05:36:10.819+00:00","status":404,"error":"Not Found","path":"/v1"}` | A Spring-framework style envelope (`timestamp`/`status`/`error`/`path`) — the bare `/v1` path is not a route. | Use a resource path under `/v1`. Not a service-state signal. | Live probe 2026-12-14: `GET https://api.lingyiwanwu.com/v1` with a junk key |
| Response headers on any call | `eagleeye-traceid: <id>`, `req-cost-time`, `req-arrive-time`, `resp-start-time`, `x-envoy-upstream-service-time`, `vary: Origin,...`, `set-cookie: acw_tc=...` | The platform runs behind Envoy (upstream-service-time header); the trace ids correlate a failure with the operator's logs; the `acw_tc` cookie is Alibaba-cloud edge session state. | Save `eagleeye-traceid` with a failure if escalation is ever possible; no `Retry-After` or rate-limit header is present on any answer. | Live probe 2026-12-14: response headers of `GET /v1/models` and `POST /v1/chat/completions` against `https://api.lingyiwanwu.com` |

## Not established

- **Any documented error text.** No documentation host is reachable (`dev.lingyiwanwu.com` and `platform.lingyiwanwu.com` fail to connect; `www.lingyiwanwu.com` serves only the corporate site, title "01.AI 零一万物 - 大模型赋能千行百业"). Every string above is a live capture. Checked: the three hosts plus the API host on 2026-12-14.
- **The keyed catalogue (`GET /v1/models` with a key) and any non-chat/catalogue route.** The keyless catalogue 410 and the keyed chat 410/404 establish the state; remaining routes are unreachable-by-docs and unprobed. Checked: the 2026-12-14 probe set.
- **Whether a valid key produces different text on the catalogue.** The junk key changed the *chat* envelope (400→410); the catalogue was only probed keyless. Checked: the probe set.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.