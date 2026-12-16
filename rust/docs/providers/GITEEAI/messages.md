# GITEEAI — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Messages

MoArk publishes no message catalogue. Every string below is from a dated live
probe of `https://api.moark.com/v1`.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | `{"object":"list","data":[{"id":"HappyWan-Prime","object":"model","created":1797215522,"owned_by":"aliyun_happyhorse"},{"id":"HappyWan","object":"model","created":1796988035,"owned_by":"aliyun_happyhorse"},{"id":"MiniMax-M4","object":"model","created":1796987368,"owned_by":"minimax"},{"id":"cohere-transcribe-2.0","object":"model","created":1796969025,"owned_by":"Other"},{"id":"qwen4-35b-a3b","object":"model","created":1796381989,"owned_by":"qwen"},{"id":"qwen-audio-3.1-jev","object":"model","created":1796363061,"owned_by":"qwen"},{"id":"Unlimited-SVG","object":"model","created":1796350585,"owned_by":"Other"},{"id":"step-5","object":"model","created":1796128426,"owned_by":"stepfun"},{"id":"Kandinsky-ImageSR-2.0","object":"model","created":1796117295,"owned_by":"Other"},{"id":"Qwen3-Omni-30B-…`},…]}` | The model catalogue, returned **unauthenticated**. `owned_by` names the upstream vendor (`minimax`, `stepfun`, `qwen`, `aliyun_happyhorse`, `Other`), so the list doubles as a map of the aggregation topology. | Nothing to correct. A bridge can enumerate the catalogue and the vendor mapping without a credential — useful for routing decisions and for detecting that a requested model is served by a third party. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` (`GET https://api.moark.com/v1/models` → `200`) |
| `401` | `{"error":{"code":"401","message":"Unauthorized","type":"server_error"}}` | No credential on `POST /chat/completions`. Note all three quirks: `code` is the HTTP status as a **string**, `message` is bare `Unauthorized`, and `type` is `server_error` (an auth failure typed as a server error). | Supply `Authorization: Bearer <access token>`. A classifier that reads `type` will mis-file this as a server fault; read `code`/status first. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` |
| `404` (unknown path) | `<html><body><h1>Resource not found</h1></body></html>` | The gateway did not find the resource. **HTML, not JSON.** | Fix the path; a JSON parser will throw on this body. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` (`GET /nonexistent`) |
| `404` (retired route) | `{"status":"404","error":"Not Found"}` with header `X-Request-Id: 983da72857130094526e8512de9287d2` | The old `https://api.gitee.com/v1/models` path. Served by the same backend (`Server: ADAS/1.0.214`) as the live host, so the answer is a genuine "no API here" rather than a redirect. | Use `https://api.moark.com/v1`. A caller still pointed at `api.gitee.com` sees a 404, not a 401 — so "404 on the old host" is the signature of a stale base URL, not of a bad key. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` |
| `200` (chat response) | `{"id":"chat-476266af435142d2bb7d342ea54694f2", …}` | The documented success shape from the text-generation guide; the id is prefixed `chat-` followed by 32 hex characters. | Nothing to correct. Log the id for correlation. | `/tmp/cn-docs/moark-textgen.txt` (`https://moark.com/docs/products/apis/texts/text-generation`, 示例一 response) |
| async (webhook) | `task_id` (async task id) among the callback payload fields | The async-task callback payload identifies the task by `task_id`. | Poll by `task_id` or accept the webhook. | `/tmp/cn-docs/moark-async.txt` (`https://moark.com/docs/products/apis/async-task`) |

## Not established

- **Any documented error message for auth, quota, balance, model, rate-limit, content-safety or server failure.** MoArk publishes no message catalogue. Checked: `/tmp/cn-docs/moark-docs.txt`, `/tmp/cn-docs/moark-textgen.txt`, `/tmp/cn-docs/moark-async.txt`, `/tmp/cn-docs/moark-serverless.txt`, `/tmp/cn-docs/moark-openapi.txt`, and the docs navigation in `/tmp/cn-docs/moark-docs.html`.
- **Whether the `401` body differs for a wrong key versus a missing key.** Only the no-key case was reachable. Checked: the probe.
- **Whether a `429` or `5xx` exists and what it says.** Not reachable, not documented. Checked: both sources.
- **Whether `Retry-After` or any rate-limit header is emitted.** Not documented, not observed. Checked: both sources.
- **Any Chinese-language messages.** None published or observed. Checked: both sources.
- **The full list of models in the catalogue** — the probe body was truncated at 1,500 bytes by the probe tool, so the catalogue beyond the first ten entries (including all `Qwen3-Omni-30B-…` entries) was not captured. Checked: `/tmp/cn-docs/probes/rest.txt`.
- **The webhook signature header names** (the doc describes HMAC-SHA256 signing with the account's WebHook key and an example callback URL with query params, but the header names were not captured in full). Checked: `/tmp/cn-docs/moark-async.txt`.