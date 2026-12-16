# OCI — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

OCI publishes **no HTTP status-code catalogue for Generative AI inference**. The
five Generative AI pages captured on disk cover the OpenAI-compatible endpoint
layout, service limits and quotas, and the Responses API's background mode —
none of them lists a status code, an error body, or a retry hint. The only
documented "states" are the **background-response statuses**, which are not HTTP
codes at all, and they are recorded below rather than guessed around.

## Background-response statuses (not HTTP codes)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `queued` | The background request was accepted and is waiting to run. "The initial status is typically `queued` or `in_progress`." | Info | Keep polling `GET /responses/{response_id}`; the request continues independently of the initial connection. | `/home/omega/.cache/omega-probe/docs/oci-responses-api.txt` |
| `in_progress` | The response is being generated. | Info | Keep polling — "Retrieve the response periodically while its status is `queued` or `in_progress`." | `/home/omega/.cache/omega-probe/docs/oci-responses-api.txt` |
| `completed` | "Any other status indicates that processing has ended", and this is the success case. | Info (success) | Read `response.output_text`. | `/home/omega/.cache/omega-probe/docs/oci-responses-api.txt` |
| any other terminal status | The response ended without completing. | Error | "handle non-completion statuses before attempting to use the output." The doc's own example prints `f"Response ended with status: {response.status}"`. | `/home/omega/.cache/omega-probe/docs/oci-responses-api.txt` |
| cancelled (via `POST /responses/{response_id}/cancel`) | A background response that had not reached a final status was cancelled. | Info | "Repeating the cancel operation for the same response doesn't change its final result. The service returns the response in its current final state." — the only idempotency statement in OCI's material. | `/home/omega/.cache/omega-probe/docs/oci-responses-api.txt` |

## Not established

- **Every HTTP status code on the inference path** (`200` through `5xx`, `429` above all). Checked: `/home/omega/.cache/omega-probe/docs/oci-openai-compat.txt` (145 lines — base endpoint, auth, endpoint paths), `oci-responses-api.txt` (background mode), `oci-limits.txt` (dedicated-hardware service limits), `oci-quotas.txt` (quota names), and the live `https://docs.oracle.com/en-us/iaas/Content/generative-ai/overview.htm`. No status code appears in any of them, and no error-code page exists at the URLs tried (`.../generative-ai/rate-limits.htm`, `.../generative-ai/troubleshooting.htm`, `.../generative-ai/api-reference/http-status-codes.htm` all return "Page not found").
- **The default values for the request-rate quotas.** `max-on-demand-chat-request-per-minute-count` and `max-on-demand-embed-request-per-minute-count` exist as quota names, "Regional" in scope, described as the maximum on-demand requests per minute per compartment — but no number is published in the captured quota page, so no 429 threshold can be stated.
- **Whether a rate-limit or overload answer carries `Retry-After` or any header.** Nothing is documented.
- **Any dated authenticated probe capture.** The folder README records an unauthenticated route probe; no capture of headers or bodies is on disk.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.