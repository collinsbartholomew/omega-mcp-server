# YI01 — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

This provider is **DISCONTINUED** — there is no overload/rejection split left to
bench. Every observed response is a terminal signal: the service answers from a
dead backend, and no request shape, key, or retry produces anything else. The
classification below reflects that: the whole surface is PERMANENT.

The most dangerous response is the keyed chat answer, a `410` whose body reads
`"try again"` — a literal instruction that must **not** be followed. It is a
retry-shaped message on a permanently closed service; retrying can only burn
time and tokens.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `410` on `GET /v1/models` | Gone — `{"error":{"code":"model_service_closed","message":"Model service has been discontinued","type":"server_error","param":null}}`. The catalogue endpoint reports the model service itself as closed. | Error (PERMANENT REJECTION — service discontinued; treat the slot as dead) | Do not configure this route. The keyless probe is decisive: no credential can reopen a service whose own catalogue says `model_service_closed`. | Live probe 2026-12-14 (twice): `GET https://api.lingyiwanwu.com/v1/models` with no key → `410` `model_service_closed`, identical body both passes |
| `400` on `POST /v1/chat/completions` (keyless) | Bad Request — `{"error":{"code":"400","message":"Invalid request","type":"invalid_request_error","param":null}}`. A credential-less chat request is rejected before it reaches any model. | Error (PERMANENT REJECTION of the request) | Do not read this as a transient or overload answer: the platform is closed. Adding a key changes the code (410, below) but not the outcome. | Live probe 2026-12-14 (twice): `POST https://api.lingyiwanwu.com/v1/chat/completions` with body `{"model":"yi-lightning","messages":[{"role":"user","content":"hi"}]}` and no `Authorization` header → `400` `invalid_request_error`, identical body both passes |
| `410` on `POST /v1/chat/completions` (with a key) | Gone, different envelope — `{"error":{"code":"unknown","message":"try again","type":"server_unavailable_error","param":null}}`. Once any `Authorization` header is present the request passes the front door and reaches the closed model service. | Error (PERMANENT REJECTION — service discontinued; the `"try again"` text is misleading) | Never follow the `try again` text: this is a 410 on a discontinued service, not a 503 with a real queue. Retries only consume budget. | Live probe 2026-12-14 (twice): `POST /v1/chat/completions` with `Authorization: Bearer sk-invalid-probe` → `410` `{"error":{"code":"unknown","message":"try again","type":"server_unavailable_error","param":null}}`, identical body both passes |
| `404` on `GET /v1` (with a key) | Not Found — Spring-style body `{"timestamp":"2026-12-14T05:36:10.819+00:00","status":404,"error":"Not Found","path":"/v1"}`. The bare `/v1` path is not a route on this host. | Error (PERMANENT REJECTION — wrong path) | Not a service signal; the documented base URL is `https://api.lingyiwanwu.com/v1` with a resource path under it (`/v1/models`, `/v1/chat/completions`). | Live probe 2026-12-14: `GET https://api.lingyiwanwu.com/v1` with a junk key → `404` `{"timestamp":...,"error":"Not Found","path":"/v1"}` |

## Not established

- **Any success path (`200`) or any other status code.** Every probe — keyless and keyed, on models, chat and the bare `/v1` — was answered by the four codes above. Checked: the 2026-12-14 probe set listed per row.
- **Rate-limit, quota, or authentication-failure codes.** None appear: a junk key never produced a `401`/`403`, because the front door only distinguishes "no credential" (400) from "credential presented" (frontier passes, model service answers 410). Checked: same probe set.
- **Anything from the platform's documentation.** The docs host is unreachable from this machine (`https://dev.lingyiwanwu.com` and `https://platform.lingyiwanwu.com` both fail to connect — probe 2026-12-14), and the original pass recorded the same. The only live first-party host is the corporate site `https://www.lingyiwanwu.com` (200, title "01.AI 零一万物 - 大模型赋能千行百业"), which carries no API documentation. Checked: those three hosts on 2026-12-14 and the recorded result in `rust/docs/providers/YI01/README.md`.
- **Whether the service might return.** The 410 bodies carry no resumption date or maintenance window. Checked: the four probe bodies above.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.