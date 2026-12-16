# BAICHUAN — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Messages

Baichuan publishes no message catalogue — its documentation site is a
JavaScript-only single-page application and no static error page, `llms.txt` or
`.md` twin could be reached. Both strings below come from dated live probes of
`https://api.baichuan-ai.com/v1`, and they use **two different envelope shapes**:
the auth error is OpenAI-shaped, the routing error is a Spring-style object.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"error":{"code":"api_key_empty","param":null,"type":"authentication_error","message":"You didn't provide an API key. You need to provide your API key in an Authorization header using Bearer auth (i.e. Authorization: Bearer YOUR_KEY). You can obtain an API key from https://platform.baichuan-ai.com/console/apikey."}}` | No credential supplied. **Observed live**, identical on `GET /models` and `POST /chat/completions`. | Supply the key in the `Authorization` header. Note the message is unusually instructive: it names the header, the scheme, the placeholder `YOUR_KEY`, **and** the console URL to obtain a key — so a raw error string is a self-contained setup guide. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| `404` | `{"timestamp":"2026-12-14T09:52:30.817+00:00","status":404,"error":"Not Found","path":"/v1/nonexistent"}` | The path does not exist. **Observed live** on `GET /nonexistent`. | Fix the path. Note the shape is **not** the OpenAI envelope: it is a Spring `DefaultErrorAttributes` object with `timestamp`, `status`, `error` and `path`, and the `path` field echoes the request path back — so the body itself reports which route was tried. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` |

## Not established

- **Any other message.** Only the 401 and 404 bodies were reachable. Checked: `/tmp/cn-docs/probes/rest.txt`.
- **Whether the `code` field (`api_key_empty`) appears on other error paths** — no other error was observable, and no catalogue exists to say. Checked: the probes and the doc host.
- **Whether a wrong key yields a different `code`** (e.g. `invalid_api_key` as distinct from `api_key_empty`). Only the missing-key case was reachable. Checked: the probes.
- **The English or Chinese text of any rate-limit, balance, model or safety error.** Not published, not observable. Checked: both sources.
- **Whether a `429` carries `Retry-After`.** Not documented; not observable. Checked: the probes.
- **Whether the 404 body is always Spring-shaped** (one sample only). Checked: the probe.
- **Whether the `timestamp` is always UTC** (the single sample carried `+00:00`). Checked: the probe.