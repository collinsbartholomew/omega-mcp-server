# SILICONFLOWINTL — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Messages

The envelope is `{"code":<number>,"message":"<text>","data":null}`. The page's
instruction: "In your code, try to print the error code and error message
(`message`). Using this information, most issues can be located."

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"code":30014,"data":null,"message":"Token is invalid."}` | The API key/token is not properly set. **Observed live** on `GET /models` and `POST /chat/completions` at `https://api.siliconflow.com/v1`, with response headers `Server: cloudflare` and `CF-RAY: a69c50b7283f03ae-EWR` / `a69c50bc78f50f51-EWR`. | Set the API key correctly. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` · `/tmp/cn-docs/sf-errcode.txt` (401 row) |
| `400` | `{"code":20012,"message":"Model does not exist. Please check it carefully.","data":null}` | The model does not exist — the docs' worked example, shown with `HTTP/1.1 400 Bad Request`, `Content-Type: application/json; charset=utf-8`, `Content-Length: 87`. | Check the model id. | `/tmp/cn-docs/sf-errcode.txt` (`https://docs.siliconflow.com/en/faqs/error-code.md`) |
| `429` | `Request was rejected due to rate limiting. If you want more, please contact contact@siliconflow.com` — delivered as `HTTP/1.1 429 Too Many Requests` with `Content-Type: application/json`. | A rate limit was triggered. The docs instruct reading the message to determine which of RPM / RPD / TPM / TPD / IPM / IPD was hit. | Pace the named dimension, or raise the usage tier. | `/tmp/cn-docs/sf-rl.txt` (`https://docs.siliconflow.com/cn/userguide/rate-limits/rate-limit-and-upgradation`, 3.1) |
| `403` | (no verbatim message) — "Insufficient permissions. The most common reason is that the model requires real-name authentication." | Missing permission; usually a model gated on real-name authentication. | Complete real-name authentication, or read the message. | `/tmp/cn-docs/sf-errcode.txt` |
| `500` | (no verbatim message) — "An unknown server error occurred. You can send an email to help@siliconflow.com for troubleshooting." | Unknown server error. | Email `help@siliconflow.com`. No retry advice published. | `/tmp/cn-docs/sf-errcode.txt` |
| `503` / `504` | (no verbatim message) — "Generally caused by high system load. You can try again later." And for chat/TTS: "you can try using streaming output (`\"stream\": true`)". | High system load. | Retry later; switch to streaming for chat and TTS. | `/tmp/cn-docs/sf-errcode.txt` |
| `200` | `{"code":20000,"message":"OK","status":true,"data":{…}}` | The documented success envelope for `GET /user/info` (user id, name, account fields). | Nothing to correct. | `/tmp/cn-docs/sf-userinfo.txt` (`https://docs.siliconflow.com/en/api-reference/userinfo/get-user-info.md`) |
| support | `contact@siliconflow.com` (rate limits) · `help@siliconflow.com` (server errors) | Two escalation addresses by failure class; the rate-limit address is embedded in the 429 body. | Use the matching address. | `/tmp/cn-docs/sf-rl.txt` · `/tmp/cn-docs/sf-errcode.txt` |
| guidance | "2. Try switching to another model to see if the issue persists" | The error page's step 2 after reading status and message. | Model failover is the documented second triage step. | `/tmp/cn-docs/sf-errcode.txt` |
| curl fallback | "If the client does not output corresponding information, you can try running the curl command in the command line (taking an LLM model as an example)" | The docs give a `curl -i` fallback for when a client swallows the error, using `https://api.siliconflow.com/v1/chat/completions` with `authorization: Bearer Replace_with_your_apikey`. | Use the international host in the curl example — that is the documented host for this deployment. | `/tmp/cn-docs/sf-errcode.txt` |

## Not established

- **Any other numeric business code.** Only `20000`, `20012` and `30014` are known. Checked: `/tmp/cn-docs/sf-errcode.txt`, `/tmp/cn-docs/sf-userinfo.txt`, `/tmp/cn-docs/probes/rest.txt`.
- **The verbatim English text for `403`, `429` (beyond the one documented string), `500`, `503`, `504`.** Only the 429 body text and the 20012/30014 bodies are published or observed. Checked: both sources.
- **Whether a `429` body's `message` names the dimension in a fixed format.** The docs say to read it but never show it. Checked: `/tmp/cn-docs/sf-errcode.txt`, `/tmp/cn-docs/sf-rl.txt`.
- **Whether a `Retry-After` header exists.** Not documented, not observed. Checked: both sources.
- **Any Chinese-language messages.** The captured pages are the English versions. Checked: `/tmp/cn-docs/sf-errcode.txt`.
- **Whether the numeric code appears in a mid-stream error frame.** Not documented. Checked: `/tmp/cn-docs/sf-stream.txt`.
- **The international host's 404 body shape.** Not probed (the plain-text `Not Found` was observed only on the CN host). Checked: `/tmp/cn-docs/probes/rest.txt`.