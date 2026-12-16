# FRIENDLI — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD: nothing is documented as such — the only rate-limit answer is
`429`, and no 5xx row appears in the published inference material. PERMANENT
REJECTION until the caller acts: `429` beyond the tier's RPM, and the
account-level blocks (exhausted credit, a suspended account, an inactive key).

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success — the Model APIs are OpenAI-compatible, so a normal chat completion. | Info | Nothing. | `https://friendli.ai/docs/guides/openai-compatibility.md` (base URL + SDK swap) |
| `429` | Too Many Requests — "If you exceed your limit, you get a 429 Too Many Requests error." Two limits can trip it: the requests-per-minute limit and the max-output-tokens limit, and "These limits apply to both the requests you send and the responses you get." | Error (a tier ceiling, so persistent until the tier changes or the caller slows) | Slow down, or move up a tier. The docs point to `https://learn.friendli.ai/collections/7848741143-rate-limits-quota-and-tiers` for troubleshooting 429s. No `Retry-After` header is documented. | `https://friendli.ai/docs/guides/model-apis/rate-limits.md` |
| No credits left (status not published) | "When You Have No Credits — Purchase credits ($10 minimum) to continue using the platform. Adding credits also unlocks higher rate limits for the Model APIs." | Error (account-scope PERMANENT REJECTION until topped up) | Buy credits ($10 minimum) or enable Auto Recharge, which "keeps your prepaid account running without interruption by automatically topping up credits when your balance runs low". | `https://friendli.ai/docs/guides/suite/credits.md` |
| Suspension (status not published) | Account Suspension is a documented state: a billing- or policy-related suspension restricts access, with steps to resolve it. | Error (account-scope PERMANENT REJECTION) | Follow the suspension-resolution steps; no request will answer while it holds. | `https://friendli.ai/docs/guides/suite/account-suspension.md` (index entry, page title "Account Suspension") |
| `403` (management API) | The management routes check permissions: on `/credits/balance` a key whose member role is Editor, Developer or Viewer is rejected with `organization_permission_denied` because the route requires `manage_billing`. | Error (PERMANENT REJECTION, account-scope) | Use an Admin key for billing routes. | `https://friendli.ai/docs/openapi/administration/cost.md` · `https://friendli.ai/docs/openapi/administration/usage.md` (index entries) |
| Dedicated-endpoint API errors | The FriendliAI management APIs (Dedicated Endpoints) report errors as "HTTP status codes and the error object with a code and a message", with a separate page listing "Every error code … with its HTTP status and message". | Error | Read the code first, then the message. The per-code table could not be captured — see Not established. | `https://friendli.ai/docs/openapi/dedicated/errors.md` · `https://friendli.ai/docs/openapi/dedicated/error-codes.md` (both pages render with no body in the markdown view) |

## Not established

- **The full status list for the inference path.** Friendli publishes no error page for Model APIs inference: the only status named anywhere in the rate-limits guide is `429`. Checked: `https://friendli.ai/docs/guides/model-apis/rate-limits.md`, `https://friendli.ai/docs/guides/openai-compatibility.md`, `https://friendli.ai/docs/guides/capabilities/streaming.md` (index entries) and `https://friendli.ai/docs/llms.txt` — there is no `api-reference/error-codes` page for the Model APIs equivalent, only for Dedicated Endpoints management.
- **The credit-balance and suspension status codes.** The guides describe the condition ("Purchase credits ($10 minimum) to continue using the platform"; a suspension restricts access) without naming an HTTP status. No 4xx row for either is published for Model APIs.
- **The Dedicated Endpoints error-code table** (every code with its status and message) — both the `errors.md` and `error-codes.md` pages returned empty bodies through the markdown view, and the HTML view is client-rendered. Checked: both URLs.
- **The numeric RPM per usage tier.** The rate-limits page states that tiers exist and are spend-based, and carries two footnotes ("FriendliAI adjusts these limits based on current demand", "The model's max output tokens still apply"), but the tier table itself did not render in either the markdown or the HTML view. Checked: `https://friendli.ai/docs/guides/model-apis/rate-limits.md` in both formats.
- **Whether a `429` carries `Retry-After`.** No header of any kind is documented for Friendli Model APIs.
- **No dated probe of an authenticated Friendli call exists on disk.** The folder README records the verification as first-party documentation only.