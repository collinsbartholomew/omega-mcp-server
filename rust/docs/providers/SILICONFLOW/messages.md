# SILICONFLOW — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Messages

The envelope is `{"code":<number>,"message":"<text>","data":null}`. Two business
codes are documented or observed, and the HTTP status is only the first-level
locator — the page's own instruction is "Try obtaining the HTTP error code to
initially locate the issue… In your code, try to print the error code and error
message (`message`). Using this information, most issues can be located."

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | `{"code":20012,"message":"Model does not exist. Please check it carefully.","data":null}` | The model does not exist — the docs' own worked example of a 400, shown in a full shell transcript (`HTTP/1.1 400 Bad Request`, `Content-Type: application/json; charset=utf-8`, `Content-Length: 87`). | Check the model id. | `/tmp/cn-docs/sf-errcode.txt` (`https://docs.siliconflow.com/en/faqs/error-code.md`, the shell block) |
| `401` | `{"code":30014,"data":null,"message":"Token is invalid."}` | The API key/token is not properly set. **Observed live, identical on `https://api.siliconflow.cn/v1` and `https://api.siliconflow.com/v1`**, on `GET /models`, `GET /user/info` and `POST /chat/completions`. | Set the API key correctly. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` · `/tmp/cn-docs/sf-errcode.txt` (401 row: "API Key is not properly set") |
| `403` | (no verbatim message published) — "Insufficient permissions. The most common reason is that the model requires real-name authentication." | The account lacks permission; the usual cause is a model gated on real-name authentication. | Complete real-name authentication, or read the message. | `/tmp/cn-docs/sf-errcode.txt` |
| `429` | `Request was rejected due to rate limiting. If you want more, please contact contact@siliconflow.com` — delivered as `HTTP/1.1 429 Too Many Requests` with `Content-Type: application/json`. | A rate limit was triggered. The docs instruct the caller to read the message to determine **which** of RPM / RPD / TPM / TPD / IPM / IPD was hit. | Pace the dimension the message names; or raise the usage tier. | `/tmp/cn-docs/sf-rl.txt` (`https://docs.siliconflow.com/cn/userguide/rate-limits/rate-limit-and-upgradation`, 3.1 超出 Rate Limits 报错信息) |
| `500` | (no verbatim message published) — "An unknown server error occurred. You can send an email to help@siliconflow.com for troubleshooting." | An unknown server error. | Email `help@siliconflow.com`. Note the docs prescribe **no retry** for 500, unlike 429/503/504. | `/tmp/cn-docs/sf-errcode.txt` |
| `503` / `504` | (no verbatim message published) — "Generally caused by high system load. You can try again later." And: "For chat and text-to-speech requests, you can try using streaming output (`\"stream\": true`)." | High system load. | Retry later; for chat and TTS switch to `stream: true`. | `/tmp/cn-docs/sf-errcode.txt` |
| `404` | `Not Found` — **plain text, not JSON**. Observed live on `GET /nonexistent`. | The path does not exist. | Fix the path; a JSON parser will throw on this body. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` |
| `200` | `{"code":20000,"message":"OK","status":true,"data":{…}}` | The documented success envelope for `GET /user/info`; `data` carries the user id, name, and account fields. | Nothing to correct. | `/tmp/cn-docs/sf-userinfo.txt` (`https://docs.siliconflow.com/en/api-reference/userinfo/get-user-info.md`, OpenAPI example) |
| support | `contact@siliconflow.com` (rate limits) and `help@siliconflow.com` (server errors) | Two different escalation addresses by failure class. | Use the right one. | `/tmp/cn-docs/sf-rl.txt` · `/tmp/cn-docs/sf-errcode.txt` |
| guidance | "2. Try switching to another model to see if the issue persists" | The page's second diagnostic step after reading the status and message. | Model failover is the documented second step — a real in-platform rotation hint, and the only provider in this set that prescribes it as step 2 of error triage. | `/tmp/cn-docs/sf-errcode.txt` |

## Not established

- **Any other numeric business code.** Only `20000` (success), `20012` (400, model not found) and `30014` (401, invalid token) are known. Checked: `/tmp/cn-docs/sf-errcode.txt`, `/tmp/cn-docs/sf-userinfo.txt`, `/tmp/cn-docs/probes/rest.txt`.
- **The verbatim English text for `403`, `429`, `500`, `503`, `504`.** Only the `429` body text and the `20012`/`30014` bodies are published or observed; the rest are described in prose. Checked: both sources.
- **Whether a `429` body's `message` names the dimension in a fixed format** (e.g. "RPM limit reached"). The docs say to read it but never show it. Checked: `/tmp/cn-docs/sf-errcode.txt`, `/tmp/cn-docs/sf-rl.txt`.
- **Whether a `Retry-After` header exists.** Not documented, not observed. Checked: both sources.
- **Any Chinese-language messages.** The captured pages are English (the CN-hosted page is the English version). Checked: `/tmp/cn-docs/sf-errcode.txt`.
- **Whether the numeric code appears in a mid-stream error frame.** Not documented. Checked: `/tmp/cn-docs/sf-stream.txt`.