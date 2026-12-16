# GROQ — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Groq documents one structured error object and quotes its own code descriptions
(fetched 2026-12-14); every string below is quoted from the docs. No verbatim
per-status message body is published, and the gaps are named in "Not established"
rather than invented.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Envelope shape (any error) | `{"error": {"message": "String - description of the specific error", "type": "invalid_request_error"}}` | The documented error object: `message` (string, "A descriptive message explaining the nature of the error, intended to aid developers in diagnosing the problem") and `type` ("A classification of the error type, such as `"invalid_request_error"`"). | Parse `error.type` and relay `error.message`; the bridge should quote Groq's `message` verbatim. | `https://console.groq.com/docs/errors` (fetched 2026-12-14; "Error Object Structure", "Components") |
| `498` | The custom status code's documented meaning: "Flex Tier Capacity Exceeded… we will return in the event that the flex tier is at capacity and the request won't be processed. You can try again later." (no verbatim body published) | Flex tier at capacity; the request won't be processed. | Retry later — a capacity signal, not a rejection. | `https://console.groq.com/docs/errors` (fetched 2026-12-14; "Client Error Codes") |
| `499` | The custom status code's documented meaning: "Request Cancelled… a custom status code we use in our logs page to signify when the request is cancelled by the caller." (no verbatim body published) | The caller cancelled; visible in Groq's logs page. | No server action. | `https://console.groq.com/docs/errors` (fetched 2026-12-14) |
| `422` | No verbatim body published; the documented meaning includes "semantic errors or model hallucinations". | Well-formed but semantically unprocessable — a shape that can also come from a model hallucination. | "Verify the data provided for correctness and completeness or retry your request." | `https://console.groq.com/docs/errors` (fetched 2026-12-14) |
| `424` | No verbatim body published; documented as a dependency failure, possible "when using Remote MCP in the case of authentication issues". | The dependent request failed. | Fix the Remote MCP credentials; retry after the dependency is healthy. | `https://console.groq.com/docs/errors` (fetched 2026-12-14) |
| `5xx` | No verbatim bodies published; the documented meanings are "A generic error occurred on the server" (500), "The server received an invalid response from an upstream server" (502), "The server is not ready to handle the request, often due to maintenance or overload" (503). | Server-side faults. | Retry later (500), retry as possibly temporary (502), wait before retrying (503). | `https://console.groq.com/docs/errors` (fetched 2026-12-14; "Server Error Codes") |

## Not established

- **Per-status verbatim message strings** (for example the `429` body, or a rate-limit `error.code` value). Only the one generic `{"error": {"message", "type"}}` sample is published. Checked: `https://console.groq.com/docs/errors` (fetched 2026-12-14).
- **A full enumeration of `error.type` values.** The page names `invalid_request_error` only as an example. Checked: same page.
- **Streaming in-stream error events.** Not documented on the fetched pages. Checked: `https://console.groq.com/docs/errors` and `/docs/rate-limits` (both fetched 2026-12-14).