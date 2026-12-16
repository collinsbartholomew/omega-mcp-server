# WATSONX — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD: `429` and `503` — and watsonx is explicit that both can mean
the *model* is overloaded rather than the caller: "Note that `429` and `503`
errors may mean that the model is overloaded or unavailable, check the error
description for more details." PERMANENT until the caller acts: `400`, `401`,
`403`, `404`.

The captured material is the **watsonx.ai API reference** (the on-disk
`watsonx-apidocs.html`, `data-lastupdated="2025-12-02"`), together with the
gateway reference that rides in the same bundle. The IBM reference documents
five statuses; the gateway reference adds the token-bucket fields that expose
the rate limits themselves.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. | Info | Nothing. | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` (Error handling, "200 Success") |
| `400` | Bad Request — "The input parameters in the request body are either incomplete, or in the wrong format, or some other input validation failed." | Error (PERMANENT REJECTION) | "Be sure to include all required parameters in your request and check the request body." | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` |
| `401` | Unauthorized — "You are not authorized to make this request." | Error (PERMANENT REJECTION, account-scope) | "Log in and try again or provide a valid token… If this error persists, contact the account owner to check your permissions." | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` |
| `403` | Forbidden — "The supplied authentication is not authorized." | Error (PERMANENT REJECTION, account-scope) | Check permissions; the published example is an endpoint-access denial naming the project (`endpoint_access_forbidden`). | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` |
| `404` | Not Found — "The requested resource could not be found." | Error (PERMANENT REJECTION, model-scope) | Check the path and the model id. | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` |
| `429` | Too Many Requests — "The number of requests has exceeded the rate limit." Two documented causes on the reference: the caller exceeding a rate limit, and the model being overloaded or unavailable. | Error (TRANSIENT OVERLOAD for the caller's rate limit; a model-overload 429 is also transient but is the model's, not the account's) | "check the error description for more details" to tell the two apart, then back off. | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` (Error handling note; gateway reference 429 row) |
| `429` (verbatim body) | `{"trace": "b12692e1-8582-4628-88ca-7a13fefb73e2", "errors": [{"code": "rate_limit", "message": "The requests from IBMid-310000A00A exceeds rate limit. Please try again later."}]}` | The published 429 example: a `trace` plus an `errors` list whose `code` is `rate_limit` and whose message names the IBMid. | Read `errors[0].code`; the message names the identity that exceeded. | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` (gateway reference, 429 response example) |
| `503` | Service Unavailable — grouped with `429` in the reference's note as a possible model-overload answer. | Error (TRANSIENT OVERLOAD) | Retry with backoff; check the error description. | `/home/omega/.cache/omega-probe/docs/watsonx-apidocs.html` |

## Not established

- **`402`, `405`, `408`, `409`, `413`, `422`, `425`, `499`, `500`, `502`, `504` and any non-standard 5xx.** The IBM reference's error-handling table lists only 200/400/401/403/404 and then mentions 429 and 503 in prose; the gateway reference lists a 429 row. Checked: the whole `watsonx-apidocs.html` capture (2.27 MB, `data-lastupdated="2025-12-02"`) — its HTTP status mentions are the five above plus the two prose mentions.
- **Whether a `429`/`503` carries `Retry-After` or any rate-limit header.** No `Retry-After` or `x-ratelimit-*` appears anywhere in the capture (grep: 0 matches for both). Checked: the same file.
- **Whether a model-overload `429` uses a distinct `code`.** Only `rate_limit` is shown; the reference does not publish a code for the overload case. Checked: the same file.
- **No dated probe capture.** The folder README's verification is documented elsewhere; no capture of headers or bodies is on disk.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.