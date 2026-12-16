# DMXAPI — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

DMXAPI is an OpenAI-protocol relay (its own homepage: "our service is fully
compatible with the OpenAI API protocol"), and the error surface splits in two:
the relay's own documented ten-code table, and the pass-through statuses the
upstream providers hand back.

TRANSIENT OVERLOAD (keep retrying — the platform's docs say so explicitly for
each): `429` (upstream load saturated — "请继续尝试" / keep trying), `504` and
`524` (upstream did not answer in time — "请再次尝试"), and `500` (relay or
upstream internal error — "请再次尝试"; escalate to the admin only when the
retries persist).
PERMANENT REJECTION until something is fixed: `400` and `413` (fix the request or
the payload), `401` (fix the token), `403` (fix the token's group/permission or
quota), `404` (fix the base URL), and `503` — the relay documents 503 as "no
available channel for model xxxx under group NNN", an **operator-side** gap (the
model has no channel in the token's group); retrying cannot conjure a channel,
the fix is the administrator adding the model. The docs' boilerplate "try again"
applies to 503, but the operator-side reading is what matters for routing.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | Bad Request — "请检查你的请求格式，一般都是客户端错误。例如 o1 系列模型不支持 system 参数" ("Check your request format, usually a client error — e.g. the o1 series models do not support the system parameter"). | Error (PERMANENT REJECTION of this attempt) | Fix the request body. Re-sending the same body cannot succeed; the docs treat it as a client-side format error. | DMXAPI error-status table (`报错状态码说明`), captured 2026-12-13 at `/home/omega/.cache/docs/dmx-models.html` (page served by www.dmxapi.com) |
| `401` | Invalid token — "无效的令牌" ("Invalid token"): "API密钥验证未通过" ("API key verification failed"). The docs add a triage: "换个模型测试来验证你的API密钥是否正确。如果你换模型正常，请联系管理员反馈处理" ("switch models to test whether your API key is correct; if other models work normally, contact the administrator"). | Error (PERMANENT REJECTION until the credential is fixed) | Correct or replace the key. Cross-check with a second model per the docs; if only one model fails and others succeed, escalate to the administrator — that pattern is relay-side, not a dead key. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` · Live probe 2026-12-14: `GET https://www.dmxapi.com/v1/models` with no key → `401`; `POST /v1/chat/completions` with a junk key and with no `Authorization` header at all → `401`, identical body |
| `403` | Token group disabled — "令牌分组 XXX 已被禁用" ("Token group XXX has been disabled"): "一般是令牌权限问题或令牌限额用完。编辑令牌取消令牌限额 或 新建令牌可以解决" ("usually a token permission problem or the token's quota is used up; edit the token to remove the quota limit, or create a new token"). | Error (PERMANENT REJECTION, account/operator-side) | Fix the token in the DMXAPI panel: remove the token's quota cap or create a new token. Do not bench the route; other keys/groups are unaffected. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` |
| `404` | Not Found — "请检查 Base Url是否填写正确，尝试带上 /v1 或最后一个斜杠/" ("Check whether your Base URL is correct; try including /v1 or the trailing slash"). The documented cause is a mistyped base URL, not a missing model. | Error (PERMANENT REJECTION — wrong URL) | Fix the base URL to `https://www.dmxapi.com/v1` (with or without the trailing slash, per the docs). | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` · Live probe 2026-12-14: `GET /v1/no-such-route` → `404` `{"error":{"message":"Invalid URL (GET /v1/no-such-route)","type":"invalid_request_error","param":"","code":""}}` |
| `413` | Request Entity Too Large — "prompt可能超长了。请缩短你的prompt，再次尝试，确认短prompt是否可以正常调用" ("The prompt is probably too long. Shorten your prompt and try again; confirm a short prompt works"). | Error (PERMANENT REJECTION of this payload) | Shorten the prompt / reduce input size, then retry. Verify with a short prompt first, per the docs. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` |
| `429` | Upstream load saturated — "当前分组上游负载已饱和" ("The current group's upstream load is saturated"): "openai对单个账号有限流，429说明后端某个账号并发太高遇到限流，请继续尝试" ("OpenAI rate-limits a single account; 429 means a backend account's concurrency got too high and hit the limit — keep trying"). | Error (TRANSIENT OVERLOAD — relay-side queueing behind a rate-limited upstream account) | Keep retrying. This is the relay's shared upstream account hitting its own limit, not the caller's quota; no `Retry-After` is documented, so use bounded exponential backoff. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` |
| `500` | Internal Server Error — "服务器内部的错误。可能是中转服务器或OpenAI服务器的问题，不是你的问题。请再次尝试，多次持续报错请联系管理员处理" ("Internal server error — could be the relay server's or OpenAI's problem, not yours. Try again; if it errors repeatedly, contact the administrator"). | Error (TRANSIENT OVERLOAD) | Retry after a brief wait; escalate to the administrator only when retries persist. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` |
| `503` | No available channel — "当前分组NNN下对于模型 xxxx 无可用渠道" ("No available channel for model xxxx under group NNN"): a relay back-end management problem — "请联系管理员，让他帮你加上这个模型" ("contact the administrator to add this model"), with the boilerplate "请再次尝试，多次持续报错请联系管理员处理". | Error (OPERATOR-SIDE outage — the model has no channel in this token's group; **not** a caller overload) | The fix is the administrator adding a channel, not retrying. A caller can only switch model/group or escalate. Benching the route would misread an operator gap as a capacity limit. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` |
| `504` | Gateway Timeout — "504错误表示'网关超时'，未能在规定时间内从上游服务器获得响应。请再次尝试，多次持续报错请联系管理员处理" ("Gateway timeout — no response from the upstream server in the allotted time. Try again; if it errors repeatedly, contact the administrator"). | Error (TRANSIENT OVERLOAD — upstream did not answer in time) | Retry; if it persists, escalate to the administrator. A long-running model (the docs' o1 example sets `timeout=(10.0, 300.0)`) makes this more likely — raise the client read timeout. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` |
| `524` | Connection timeout — "连接超时" ("Connection timeout"): "服务器没有在规定时间内完成请求，可能是DMXAPI通道拥挤造成。请再次尝试，多次持续报错请联系管理员处理" ("The server did not complete the request in time, possibly because the DMXAPI channel is congested. Try again; if it errors repeatedly, contact the administrator"). | Error (TRANSIENT OVERLOAD — channel congestion) | Retry with backoff; the docs attribute it to channel congestion, a shared-resource signal rather than a caller error. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` |

## Not established

- **The verbatim bodies for 400/403/413/429/500/503/504/524.** Only `401` and `404` were provoked live (2026-12-14); every unauthenticated request — including deliberately malformed JSON (`{not json`) and the documented o1-with-system-role case — is answered `401 Invalid token` first, so auth precedes body validation and the remaining bodies need a valid key. Checked: `GET /v1/models`, `POST /v1/chat/completions` (junk key, no header, malformed body, o1+system), `GET /models`, `GET /v1/no-such-route` against `https://www.dmxapi.com` (2026-12-14), and the captured docs page.
- **Which 429/503/504/524 come from the upstream vs the relay.** The docs attribute 429 to upstream account rate limits and 504/524 to upstream/channel timeouts, but no capture separates a relay-generated status from a passed-through one. Checked: the docs page and the four probes above; the relay identifies itself as new-api (`x-new-api-version: v1.0.0-rc.40` on the 401 response, 2026-12-14), which is a pass-through proxy, so both layers are in play.
- **Numeric rate limits, `Retry-After`, or rate-limit response headers.** The captured page explains RPM/RPD/IPM/TPM/TPD only as general API knowledge ("知识普及" block); no per-token or per-group numbers are published, and the 401 response carried only `server`, `date`, `content-type`, `x-new-api-version` and `x-oneapi-request-id`. Checked: the docs page and the 2026-12-14 probe headers.
- **408, 409, 422, or any non-standard codes.** Not in the documented ten-code table and not provoked. Checked: the docs page.
- **Streaming error timing, pagination, idempotency, concurrency caps.** Not documented anywhere in the captured pages. Checked: `/home/omega/.cache/docs/dmx-models.html` and `/home/omega/.cache/docs/dmx-com.html` (both fetched 2026-12-13).

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.