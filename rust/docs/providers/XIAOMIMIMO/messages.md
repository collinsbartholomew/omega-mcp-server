# XIAOMIMIMO — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Messages

The error-code page publishes **cause and solution columns, not message strings**
("common error codes and solutions are as follows"). One message string was
observed live. The envelope is OpenAI-shaped but with `code` holding the HTTP
status as a string and `param` holding a second instruction.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"error":{"message":"Invalid API Key","param":"Please provide valid API Key","code":"401","type":"invalid_key"}}` (header `Server: MiFE/3.4.29`) | Missing or invalid key. **Observed live**, identical on `GET /models` and `POST /chat/completions` at `https://api.xiaomimimo.com/v1`. | Supply the key. Note `param` is not `null` here (unlike most OpenAI-compatible providers) — it carries a second instruction, so a bridge that drops `param` loses guidance. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| `400` | **Invalid Format** — the published checks: "Check if the JSON format is correct · Check if all required parameters are included · Check if parameter values are within the valid range · Check if the message format meets the interface requirements · Check if the model exists · Check if the fields are entered correctly · Check multimodal file input for compliance with format, size and other restrictions · Check multimodal file input is publicly accessible · In multi-turn conversations under thinking mode, the `reasoning_content` field must be fully passed back to the API." | Invalid request format, with nine enumerated checks. | Walk the checks; item 9 is a history-replay requirement. | `/tmp/cn-docs/mimo-errcode.txt` (`https://mimo.mi.com/docs/en-US/api/guidance/error-codes.md`) |
| `401` | **Authentication Fails** — causes: "Missing or invalid API Key, or incorrect Authorization request header format" and "API Key that mixes Token Plan and Pay-as-you-go API". | Auth failure, including a **credential-family mismatch**. | "Check if the API key and request header format are correct"; "Check if a dedicated Base URL and API Key are used when using the Token Plan". | `/tmp/cn-docs/mimo-errcode.txt` |
| `402` | **Insufficient Balance** — "Insufficient account balance" | The account is out of money. | "Check your account balance and recharge in a timely manner." | `/tmp/cn-docs/mimo-errcode.txt` |
| `403` | **Forbidden Access** — "The service is currently not available in the current region, or the API Key has been restricted by risk control" | Geo restriction, or the key is under risk control. | "Create a new API Key and pay attention to the security of input content." | `/tmp/cn-docs/mimo-errcode.txt` |
| `404` | **Not Found** — "The requested endpoint or model does not support image input capability" | The model/endpoint lacks image input. | "Verify that the model / endpoint being used supports image input capability." | `/tmp/cn-docs/mimo-errcode.txt` |
| `421` | **Content Filter** — "Content moderation and blocking" | Content moderation blocked the request or response. | "Avoid entering unsafe or sensitive content." | `/tmp/cn-docs/mimo-errcode.txt` |
| `429` | **Too Many Requests** — "Requests are too frequent, or the quota of Token Plan has been exhausted" | Rate limit or plan-quota exhaustion. | "Implement exponential backoff and retry logic, or reduce the request frequency"; "Upgrade the Token Plan package or switch to pay-as-you-go API". | `/tmp/cn-docs/mimo-errcode.txt` |
| `500` | **Server Error** — "Our server encounters an issue" | A server-side issue. | "Please try again later, or contact us for resolution." | `/tmp/cn-docs/mimo-errcode.txt` |
| `503` | **Server Overloaded** — "The server is overloaded due to high traffic" | Overload. | "Please try again later." | `/tmp/cn-docs/mimo-errcode.txt` |
| credential | `sk-xxxxx` (pay-as-you-go) · `tp-xxxxx` (Token Plan individual) · `ttp-xxxxx` (Token Plan team) | The three documented API-key formats. The key prefix identifies the credential family. | Use the matching base URL for each family. | `/tmp/cn-docs/mimo-firstapi.txt` (`https://mimo.mi.com/docs/en-US/quick-start/summary/first-api-call.md`) |
| system prompt | Chinese: `你是MiMo（中文名称也是MiMo），是小米公司研发的AI智能体助手。今天的日期：{date} {week}，你的知识截止日期是2024年12月。` | The docs' "highly recommended" system prompt, with a date placeholder and a stated knowledge cutoff of **December 2024**. | Inject the date; the cutoff is fixed per model. | `/tmp/cn-docs/mimo-firstapi.txt` |

## Not established

- **Any verbatim message string beyond the live 401 body.** The catalogue publishes causes and solutions, not message text; no example error body appears. Checked: `/tmp/cn-docs/mimo-errcode.txt` and the probes.
- **Whether the numeric `code` field ever holds a slug** (only `"401"` was observed). Checked: the probe.
- **Whether a `429`/`503` carries `Retry-After`.** Not documented; not observable. Checked: both doc pages and the probes.
- **Any Chinese-language messages.** The captured catalogue is English; the Chinese docs twin was not fetched. Checked: `/tmp/cn-docs/mimo-llms.txt` (the index lists only `en-US` pages in the captured portion).
- **The behaviour of an unknown path** (no routing 404 was observed). Checked: the probes.
- **Whether the Token Plan hosts produce different message text.** Only `api.xiaomimimo.com` was probed. Checked: the probes.