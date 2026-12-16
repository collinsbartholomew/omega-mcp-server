# DMXAPI — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Two message layers exist. The relay's own **documented** explanations (the
`报错状态码说明` table) are Chinese prose, quoted verbatim below with a
translation. The relay's own **wire** messages are JSON envelopes that name the
relay software directly: `"type":"new_api_error"` on auth failures and
`"type":"invalid_request_error"` on bad URLs — both captured live on 2026-12-14.
Everything else (400/403/413/429/500/503/504/524 bodies) is only known as the
documented prose, because auth is checked before body validation on this
platform.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | `请检查你的请求格式，一般都是客户端错误。例如 o1 系列模型不支持 system 参数。` ("Check your request format — usually a client error, e.g. the o1 series models do not support the system parameter.") | The request body is malformed for the target model. | Fix the request format; dropping the `system` role for o1-series models is the documented example. | DMXAPI error-status table (`报错状态码说明`), captured 2026-12-13 at `/home/omega/.cache/docs/dmx-models.html` |
| `401` | `无效的令牌` ("Invalid token") — documented prose; live body: `{"error":{"code":"","message":"Invalid token (request id: 202612140530158843155258268d9d6k9VDrnyh)","type":"new_api_error"}}` | API key verification failed. The relay's live envelope carries a request id and names itself `new_api_error`. | Correct or replace the key; the request id correlates the failure with the platform. | Live probes 2026-12-14: `GET https://www.dmxapi.com/v1/models` (no key), `POST /v1/chat/completions` (junk key, and again with no `Authorization` header) — identical body each time |
| `403` | `令牌分组 XXX 已被禁用` ("Token group XXX has been disabled") — "一般是令牌权限问题或令牌限额用完。编辑令牌取消令牌限额 或 新建令牌可以解决。" ("usually a token permission problem or the token's quota is used up; edit the token to remove the quota limit, or create a new token.") | The token's group is disabled — permission problem or the token's quota cap is exhausted. | Edit the token to remove the quota limit, or create a new token, in the DMXAPI panel. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` |
| `404` | `请检查 Base Url是否填写正确，尝试带上 /v1 或最后一个斜杠/。` ("Check whether your Base URL is correct — try including /v1 or the trailing slash.") — documented prose; live body for an unknown API route: `{"error":{"message":"Invalid URL (GET /v1/no-such-route)","type":"invalid_request_error","param":"","code":""}}` | Wrong base URL, or an unknown route on the relay. | Set the base URL to `https://www.dmxapi.com/v1`; the relay echoes the offending method and path in its `Invalid URL` body. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` · Live probe 2026-12-14: `GET /v1/no-such-route` with a junk key → `404` `Invalid URL` body |
| `413` | `prompt可能超长了。请缩短你的prompt，再次尝试，确认短prompt是否可以正常调用。` ("The prompt is probably too long. Shorten your prompt and try again; confirm that a short prompt works.") | The request entity exceeds the relay's limit. | Shorten the prompt; verify with a short prompt first, per the docs. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` |
| `429` | `当前分组上游负载已饱和` ("The current group's upstream load is saturated") — "openai对单个账号有限流，429说明后端某个账号并发太高遇到限流，请继续尝试。" ("OpenAI rate-limits a single account; 429 means a backend account's concurrency got too high and hit the limit — keep trying.") | The relay's shared upstream account hit the provider's per-account rate limit. | Keep trying (per the docs); no `Retry-After` is documented, so use bounded backoff. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` |
| `500` | `服务器内部的错误。可能是中转服务器或OpenAI服务器的问题，不是你的问题。请再次尝试，多次持续报错请联系管理员处理。` ("Internal server error — possibly the relay's or OpenAI's problem, not yours. Try again; if it errors repeatedly, contact the administrator.") | A fault on the relay or its upstream. | Retry; escalate to the administrator when retries persist. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` |
| `503` | `当前分组NNN下对于模型 xxxx 无可用渠道` ("No available channel for model xxxx under group NNN") — "中转平台后端管理的问题，请联系管理员，让他帮你加上这个模型。请再次尝试，多次持续报错请联系管理员处理。" ("A relay back-end management problem — contact the administrator to add this model. Try again; if it errors repeatedly, contact the administrator.") | The model has no channel in the token's group: an operator-side gap. | Switch model/group or escalate to the administrator; retrying cannot add a channel. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` |
| `504` | `504错误表示"网关超时"，未能在规定时间内从上游服务器获得响应。请再次尝试，多次持续报错请联系管理员处理。` ("504 means gateway timeout — no response from the upstream server in the allotted time. Try again; if it errors repeatedly, contact the administrator.") | The upstream did not answer inside the relay's timeout. | Retry; raise the client read timeout for slow models (the docs' own o1 example uses `timeout=(10.0, 300.0)`). | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` |
| `524` | `连接超时` ("Connection timeout") — "服务器没有在规定时间内完成请求，可能是DMXAPI通道拥挤造成。请再次尝试，多次持续报错请联系管理员处理。" ("The server did not complete the request in time, possibly because the DMXAPI channel is congested. Try again; if it errors repeatedly, contact the administrator.") | Channel congestion on the relay. | Retry with backoff; the docs attribute it to shared-channel congestion, not the caller. | DMXAPI error-status table at `/home/omega/.cache/docs/dmx-models.html` |
| Response header on any call | `x-new-api-version: v1.0.0-rc.40`, `x-oneapi-request-id: <id>`, `server: nginx` | The relay runs new-api `v1.0.0-rc.40`; the request id correlates any failure with the platform's logs. | Save the request id with the failure. No `Retry-After` or rate-limit headers were present on the probed 401. | Live probe 2026-12-14: response headers of `GET https://www.dmxapi.com/v1/models` → `401` |

## Not established

- **The verbatim JSON bodies for the documented 400/403/413/429/500/503/504/524 cases.** The captured page records only the Chinese explanatory prose for those codes; the live bodies above were the only ones provoked, because every unauthenticated request is answered `401` before body validation is reached. Checked: the docs page at `/home/omega/.cache/docs/dmx-models.html` and the 2026-12-14 probe set (`GET /v1/models`; `POST /v1/chat/completions` with a junk key, with no header, with `{not json`, and with the documented o1+system body; `GET /models`; `GET /v1/no-such-route`).
- **Whether a valid-key 400 names the offending parameter** (e.g. `param`/`code` fields populated, as the relay's 404 body does with `"param":"","code":""`). Checked: same probe set; auth-first ordering blocks it without a key.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.