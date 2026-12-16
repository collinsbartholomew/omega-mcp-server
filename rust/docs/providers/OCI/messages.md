# OCI — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

OCI publishes no error message, no error code and no error body for Generative AI
inference. What its documentation does give is a small vocabulary of **response
statuses** on the background-mode Responses API, plus the one piece of handling
guidance attached to them.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Background polling guidance | `Initial status: {response.status}` / `Current status: {response.status}` — the strings the docs print from the response object | The response object carries a `status` string that moves from `queued` or `in_progress` to a terminal value. | Poll `GET /responses/{response_id}` and compare the status; "Any other status indicates that processing has ended." | `/home/omega/.cache/omega-probe/docs/oci-responses-api.txt` |
| Terminal non-completion | `Response ended with status: {response.status}` — the docs' own message for a run that did not complete | The run ended but not as `completed`, so `output_text` is not usable. | "For production applications, select a polling interval that avoids unnecessary requests and handle non-completion statuses before attempting to use the output." | `/home/omega/.cache/omega-probe/docs/oci-responses-api.txt` |
| Cancellation | `Status: {response.status}` printed after `client.responses.cancel(response_id)` | A cancelled background response reports its final state. | "Repeating the cancel operation for the same response doesn't change its final result. The service returns the response in its current final state." — the only idempotent operation documented. | `/home/omega/.cache/omega-probe/docs/oci-responses-api.txt` |
| Stream resumption (background + stream) | `GET /responses/{response_id}?stream=true&starting_after={sequence_number}` | "Resume a background stream after the last event that the client received." | Track the last sequence number the client saw and pass it as `starting_after` to resume without losing or duplicating events. | `/home/omega/.cache/omega-probe/docs/oci-responses-api.txt` |
| Background-mode guidance | "Use background mode when a response might take longer than you want to keep an HTTP connection open. … Background mode changes how your application waits for the result. It doesn't reduce model processing time." | An explicit expectation-setting statement: background mode is a connection-l lifetime fix, not a latency fix. | Save the returned response ID — "you need it to retrieve or cancel the request." | `/home/omega/.cache/omega-probe/docs/oci-responses-api.txt` |

## Not established

- **Any HTTP error body or message text.** No OCI Generative AI page captured on disk prints an error object, an error code, or an error message for the inference path. Checked: `/home/omega/.cache/omega-probe/docs/oci-openai-compat.txt`, `oci-responses-api.txt`, `oci-limits.txt`, `oci-quotas.txt`, and the live `https://docs.oracle.com/en-us/iaas/Content/generative-ai/overview.htm`.
- **Whether a rate-limit or overload answer carries a message, a `Retry-After` header, or a body at all.** Nothing is documented.
- **In-stream error events** for SSE responses on the synchronous path.
- **No dated authenticated probe capture is on disk.**

The OpenAI-compatible surface means the *shape* of an error is asserted to be OpenAI's, but OCI never publishes an example, so this table cannot be filled from documentation alone.