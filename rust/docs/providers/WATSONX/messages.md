# WATSONX — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

watsonx publishes the error envelope, three verbatim bodies and the field
semantics. The distinguishing feature is that the machine-readable part lives in
`errors[].code` — an **array**, not a single object — and `code` is explicitly
described as "A simple string code that should convey the general sense of the
error", i.e. coarse by design.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Any error, envelope | `{"trace": "b12692e1-8582-4628-88ca-7a13fefb73e2", "errors": [{"code": "rate_limit", "message": "The requests from IBMid-310000A00A exceeds rate limit. Please try again later."}]}` | The documented error response: a `trace` identifier plus an `errors` list. `trace` "can be set using `X-Global-Transaction-Id`"; each error carries `code`, `message` and an optional `more_info` ("A reference to a more detailed explanation when available"). | Read `errors[0].code`, keep `trace` for support. | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` (Error response; fetched from the on-disk capture, `data-lastupdated="2025-12-02"`) |
| `429` | `{"trace": "b12692e1-8582-4628-88ca-7a13fefb73e2", "errors": [{"code": "rate_limit", "message": "The requests from IBMid-310000A00A exceeds rate limit. Please try again later."}]}` | "429 - The number of requests has exceeded the rate limit." The message names the IBMid that exceeded. | Back off; read the message to identify the identity. | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` (gateway reference, 429 response example) |
| `403` | `{"errors": [{"code": "endpoint_access_forbidden", "message": "max.mustermann@ibm.com is neither editor/admin of project b275be5f-10ff-47ee-bfc9-63f1ce5addbf nor allowlisted Service ID."}]}` | An endpoint-access denial: the caller is neither an editor/admin of the project nor an allowlisted Service ID. | Fix the caller's project role or the Service-ID allowlist — a configuration problem, not a rate problem. | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` (gateway reference, 403 response example) |
| `400` | "Be sure to include all required parameters in your request and check the request body." (recovery text) | A validation failure. | Fix the body. | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` (Error handling, 400 row) |
| `401` | "Log in and try again or provide a valid token… If this error persists, contact the account owner to check your permissions." (recovery text) | Not authorized. | Provide a valid IAM token. | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` |
| `429` / `503` | "Note that `429` and `503` errors may mean that the model is overloaded or unavailable, check the error description for more details." | The reference's own warning that the same two statuses mean either the caller's limit or the model's capacity — and that only the **description** distinguishes them. | Read the message before deciding whether to bench the account. | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` |
| Tracing header | `X-Global-Transaction-Id` — "An optional transaction ID can be passed to your request, which can be useful for tracking calls through multiple services using one identifier… If there is not a transaction ID that is passed in, then one is generated randomly." | A caller-supplied correlation id, echoed in the `trace` field. | Set it to correlate a call across services. | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` (Additional headers) |

## Not established

- **Any message for `400`, `403` and `404` on the IBM reference** — the table gives recovery text, not a body. Checked: the whole `watsonx-apidocs.html` capture (2.27 MB).
- **Any code other than `rate_limit` and `endpoint_access_forbidden`.** The reference never publishes a code list; `code` is described only as "A simple string code that should convey the general sense of the error". Checked: the same capture.
- **Whether `more_info` is ever populated**, and with what.
- **The body of a model-overload `429`/`503`** — the reference says only "check the error description", and prints no example.
- **In-stream error events** for SSE responses.
- **No dated probe capture is on disk.**