# COHERE — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD: `429` (a per-minute request or token limit) and `500`.
PERMANENT until the caller acts: `400`, `401`, `402`, `404`. `499` is a
client-cancelled request, not a failure.

Cohere's error page is unusual: it names **no error code and no `type` field at
all** — its whole vocabulary is a status plus a free-text `message`. That makes
the message the only machine-adjacent signal, and it is the reason the messages
table in this folder is the long one.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. | Info | Nothing. | `https://docs.cohere.com/v2/reference/errors.md` (fetched 2026-12-14) |
| `400` | Bad Request — "sent when the body of the request is not valid. This can happen when required fields are missing, or when the values provided are not valid." | Error (PERMANENT REJECTION) | "consult the API spec to ensure that you are providing the correct fields and values." Retrying unchanged repeats the error. | `https://docs.cohere.com/v2/reference/errors.md` (400 section) |
| `401` | Unauthorized — "sent when the API key is missing, invalid or has expired." | Error (PERMANENT REJECTION, account-scope) | "ensure that you are providing a valid API key." Note the distinct message for an **expired** key — see messages.md. | `https://docs.cohere.com/v2/reference/errors.md` (401 section) |
| `402` | Payment Required — "sent when the account has reached its billing limit." | Error (PERMANENT REJECTION, account-scope) | "add or update a payment method." Note the per-key framing: "Maximum billing reached for **this API key** as set in your dashboard." | `https://docs.cohere.com/v2/reference/errors.md` (402 section) |
| `404` | Not Found — "sent when the requested resource is not found. This can happen when the model, dataset, or connector ID is incorrect, or when the resource has been deleted." | Error (PERMANENT REJECTION, model-scope) | Check the model ID, dataset ID or connector ID; the model is not routable on this key. | `https://docs.cohere.com/v2/reference/errors.md` (404 section) |
| `429` | Too Many Requests — "sent when the rate limit has been exceeded." Both per-minute **requests** and per-minute **tokens** are documented, and the message names which one (e.g. `trial token rate limit exceeded, limit is 100000 tokens per minute`). | Error (TRANSIENT OVERLOAD) | "consult the rate limit documentation to understand the limits and how to avoid these errors." No `Retry-After` header is documented for this path. | `https://docs.cohere.com/v2/reference/errors.md` (429 section) · `https://docs.cohere.com/v2/docs/rate-limits.md` |
| `499` | Request Cancelled — "sent when a user cancels the request. To resolve these errors, try the request again." | Info / Warning (client-side, recoverable) | Retry. The message set includes `streaming error - scroll down for more streaming errors`, so a cancelled stream is reported here too. | `https://docs.cohere.com/v2/reference/errors.md` (499 section) |
| `500` | Server Error. | Error (TRANSIENT OVERLOAD) | Retry after a delay. No 5xx beyond 500 is documented. | `https://docs.cohere.com/v2/reference/errors.md` (500 section) |

## Not established

- **Any error body beyond `message`.** No `code`, `type`, `param` or nested `error` object is documented anywhere on the errors page — the whole page presents a single-column "message" table per status. Checked: `https://docs.cohere.com/v2/reference/errors.md` (the entire page, 177 lines).
- **`403`, `405`, `408`, `409`, `413`, `422`, `425`, `502`, `503`, `504`.** None appears on the errors page. Checked: the whole page plus the v2 documentation index `https://docs.cohere.com/v2/llms.txt` (the page list contains no error-code page beyond `reference/errors`).
- **The `500` example messages.** The 500 section header is present with no `<details>` block. Checked: the same page.
- **Whether a `429` carries `Retry-After` or any rate-limit header.** Checked: the 429 section and the rate-limits page — no header is named on either.
- **No dated authenticated probe capture is on disk.**

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.