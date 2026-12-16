# OPENCODEZEN — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

OpenCode Zen (OpenCode Console) documents its status codes per surface, and the
surfaces disagree in envelope shape:

- **Inference, Batches and the model lists** answer `{"error": {"code", "message"}}`
  with the field that is wrong. The batch page enumerates the whole status set:
  `400`, `401`, `402`, `403`, `404`, `409`, `413`, `429`, `502` (docs fetched
  2026-12-14).
- **The management API** (`/api/v2/me`, `/members`, `/tags`, `/invitations` and
  anything unmatched under `/api/v2`) answers `{"error": {"code", "message",
  "hint", "details"}}` where `code` is a stable machine-readable string, with a
  full enumeration: `400 invalid_input`/`org_required`, `401 unauthorized`/
  `api_key_expired`, `403 missing_scope`/`forbidden`/`insufficient_role`/
  `owner_role_protected`, `404 member_not_found`/`tag_not_found`/
  `invitation_not_found`, `409 tags_conflict`/`directory_managed_tag`/
  `last_owner_protected`/`cannot_remove_self`/`already_member`/
  `invitation_exists`/`invitation_already_accepted`/`workspace_member_limit`/
  `idempotency_in_progress`, `429 rate_limited`/`invite_quota_exceeded`
  (with `retry-after`), `503 service_unavailable` (with `retry-after`).

TRANSIENT OVERLOAD (bench it): `429 rate_limited` on the management API (with
`retry-after`), `429` for the 10-open-batch ceiling on the Batch API, `503
service_unavailable` (with `retry-after`), and `502` "The provider refused or
couldn't take the batch" — a downstream fault, not this platform's own.
`409` on `GET /inference/v1/batches/{id}/results` is also transient *by design*:
"The endpoint returns 409 until the results are ready, so a loop can poll the
first page while it gets 409."

PERMANENT REJECTION (refuse it): everything else — and note the trap. The
platform returns `429` for **two different causes**. The documented `429` for a
budget is a rejection, not an overflow: "New requests fail with HTTP 429 until
the budget resets or an owner or admin raises it. The response identifies a policy
budget failure but does not name the budget." Likewise the Go allowance limits
(`rolling`, `weekly`, `monthly` meters reaching `status: "rate-limited"`) produce
a `429` that does not clear in five seconds — the rolling window lasts five hours
and the weekly one resets on Monday. A router that treats every `429` as a
transient overflow will spin for hours against a budget.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | OK — inference success. Every response reports cost beside the usage its API returns: `usage.cost` for OpenAI/Anthropic, `usageMetadata` for Gemini. | Info | Read the cost from the same envelope; streams report it on the final-usage event. | `https://opencode.ai/docs/console/api/inference/` (fetched 2026-12-14; "Cost") |
| `202` | Accepted — a batch submission. "The batch is accepted with 202 and returned with status validating or in_progress." | Info | Poll `GET /inference/v1/batches/{id}`; do not expect results in the submit response. | `https://opencode.ai/docs/console/api/batches/` (fetched 2026-12-14; "Submit a batch") |
| `204` | No Content — a successful management write (`DELETE /api/v2/members/{id}`, `DELETE /api/v2/invitations/{id}`). | Info | — | `https://opencode.ai/console/api/v2/llms.txt` (fetched 2026-12-14) |
| `400` | Bad Request — "An invalid field, a duplicate custom_id, a model that can't be batched, or a provider key's model." Also: a batch with one request that can't be sent is "refused whole, with 400 naming that request"; image generations over `n: 1` on Gemini; `partial_images`, `response_format: "url"` and image edits on `/v1/images/generations`; OpenAI-only fields such as `quality` and `background` on Gemini image batches. | Error (PERMANENT REJECTION) | "Errors return `{ "error": { "code", "message" } }`, and the message names the field that's wrong." — e.g. `{"error": {"code": 400, "message": "requests[3].custom_id must be a string of 1 to 64 characters."}}`. Fix the named field. | `https://opencode.ai/docs/console/api/batches/` (fetched 2026-12-14; "Submit a batch", "Generate images", "Errors") |
| `400` `invalid_input` | Management: "a parameter, query string or JSON body does not decode". | Error (PERMANENT REJECTION) | Fix the body; `message` and `hint` name the problem and the fix. | `https://opencode.ai/console/api/v2/llms.txt` (fetched 2026-12-14) |
| `400` `org_required` | Management: "a workspace is required". | Error (PERMANENT REJECTION) | Supply the workspace the credential belongs to. | `https://opencode.ai/console/api/v2/llms.txt` (fetched 2026-12-14) |
| `400` no batch price | "A model without a batch price returns 400 saying it has no batch price." | Error (PERMANENT REJECTION, model-scope) | Choose a model that carries a batch price on models.dev; free and Go models can't be batched. | `https://opencode.ai/docs/console/api/batches/` (fetched 2026-12-14; "Models and pricing") |
| `401` | Unauthorized — "No credentials, or an expired or revoked key." On the model lists: "No credentials, or an expired or revoked key." On Go usage: "Requests without a valid key return HTTP 401." "Revoked and expired keys stop working immediately and return HTTP 401." | Error (PERMANENT REJECTION) | Create a new key; "An expired key can't be renewed, so create a new one." | `https://opencode.ai/docs/console/api/models/` · `/console/api/batches/` · `/console/go/` · `/console/api/` (fetched 2026-12-14) |
| `401` `unauthorized` / `api_key_expired` | Management: "the credential is missing, invalid or expired". | Error (PERMANENT REJECTION) | Refresh the credential. | `https://opencode.ai/console/api/v2/llms.txt` (fetched 2026-12-14) |
| `402` | Payment Required — "Paid requests fail with HTTP 402 once the balance reaches zero. The balance never goes negative." On invoiced billing: "Requests fail with HTTP 402 when the credit limit is reached or an invoice is overdue." | Error (PERMANENT REJECTION — quota, not overload) | Top up credits, enable auto-recharge, or pay the overdue invoice. | `https://opencode.ai/docs/console/billing/` (fetched 2026-12-14; "When credits run out", "Invoiced billing") |
| `402` batch estimate | "A batch your balance, or your pay-later credit limit, can't cover returns 402 with the estimate and what's available. Budgets must have room for the estimate when you submit." | Error (PERMANENT REJECTION of the batch — a reservation check, before any spend) | Lower the output limit or split the batch; "Set your own limit for longer answers; the hold grows with it." | `https://opencode.ai/docs/console/api/batches/` (fetched 2026-12-14; "Billing") |
| `403` | Forbidden — three documented causes. (a) Free-tier chat models: "Free-tier chat models are only available from within OpenCode; other clients receive HTTP 403, even with an API key." (b) Batch compliance: "Workspaces with compliance obligations, such as HIPAA. They return 403, because providers keep a batch's requests and results for up to about 30 days, outside zero data retention and BAAs." (c) "The key's permissions don't allow calling models" — "Requests outside a key's permissions return HTTP 403." | Error (PERMANENT REJECTION) | (a) Use a paid model or a Go subscription from outside OpenCode. (b) Batch is unavailable by policy — use the Inference API instead, but note it is also non-ZDR on providers that retain. (c) Grant `models:request` / `models:read`. | `https://opencode.ai/docs/console/api/inference/` · `/console/api/batches/` · `/console/api/` (fetched 2026-12-14) |
| `403` `missing_scope` | Management: "the key lacks the endpoint's scope". For `GET /api/v1/models` it is "always this envelope", whatever other body that endpoint would use. | Error (PERMANENT REJECTION) | Grant the named scope: `details.required_scope` names it, as in `missing_scope` "names the scope in `details.required_scope`". | `https://opencode.ai/console/api/v2/llms.txt` (fetched 2026-12-14; "Errors") |
| `403` `forbidden` / `insufficient_role` / `owner_role_protected` | Management: "the caller's role cannot do it". | Error (PERMANENT REJECTION) | Raise the caller's role, or use an owner/admin credential. "A key never does more than whoever it acts as." | `https://opencode.ai/console/api/v2/llms.txt` · `/console/api/` (fetched 2026-12-14) |
| `403` `EntitlementError` | Go: "Keys Go doesn't cover return HTTP 403 with a message that explains why, for example when the workspace has no active Go subscription." | Error (PERMANENT REJECTION — entitlement) | Subscribe, or use a key the subscription covers. | `https://opencode.ai/docs/console/go/` (fetched 2026-12-14; "Usage") |
| `403` (model lists) | "The key can't list models. Service account and Custom keys need Models › Read." | Error (PERMANENT REJECTION) | Grant `models:read`. | `https://opencode.ai/docs/console/api/models/` (fetched 2026-12-14; "Errors") |
| `404` | Not Found — "No batch with that ID in the workspace." "A path that matches no endpoint returns 404 not_found with those URLs in its hint." | Error (PERMANENT REJECTION) | Check the id and the workspace; a key sees only its own workspace's batches. | `https://opencode.ai/docs/console/api/batches/` · `/console/api/` (fetched 2026-12-14) |
| `404` `member_not_found` / `tag_not_found` / `invitation_not_found` | Management: "the named thing is not in the workspace". | Error (PERMANENT REJECTION) | Check the id's workspace scope. | `https://opencode.ai/console/api/v2/llms.txt` (fetched 2026-12-14) |
| `409` | Conflict — three documented causes on the Batch API: "The results aren't ready yet, the batch already ended (cancel), or it's still running (delete)." On results specifically: "The endpoint returns 409 until the results are ready… Once a batch has ended, including one that failed as a whole, the endpoint returns 200. A batch the provider refused before it ran has an empty page." | Info while polling (`results` readiness); Error for a state conflict on cancel/delete | Poll `results` on a `409` — that is the documented polling contract. For cancel/delete, check the batch status first. | `https://opencode.ai/docs/console/api/batches/` (fetched 2026-12-14; "Read the results", "Cancel a batch", "Delete a batch") |
| `409` management codes | `tags_conflict` (returns `details.current_tags`), `directory_managed_tag`, `last_owner_protected`, `cannot_remove_self`, `already_member` (`details.member_id`), `invitation_exists` (`details.invitation_id`), `invitation_already_accepted`, `workspace_member_limit`, `idempotency_in_progress` — "the write conflicts with the workspace's current state". | Error (PERMANENT REJECTION — a state conflict) | Read `details` for the conflicting value; `idempotency_in_progress` is the one case to retry after a delay. | `https://opencode.ai/console/api/v2/llms.txt` (fetched 2026-12-14) |
| `413` | Request Entity Too Large — "Size of a batch: 64 MiB. Past it: 413." | Error (PERMANENT REJECTION) | Split the batch; the request ceiling is 50,000 requests *and* 64 MiB, whichever binds first. | `https://opencode.ai/docs/console/api/batches/` (fetched 2026-12-14; "Limits") |
| `429` | Too Many Requests — two documented causes, with opposite handling. (a) "The workspace already has 10 open batches" (Batch API). (b) `429 rate_limited` on the management API, "when a rate or quota limit is reached (`rate_limited`, `invite_quota_exceeded`, with `retry-after`)". | (a) and (b) Error (TRANSIENT OVERLOAD — bench it) | Wait for `retry-after`; for the batch ceiling, wait for one of the 10 open batches to end. | `https://opencode.ai/docs/console/api/batches/` (fetched 2026-12-14; "Errors") · `https://opencode.ai/console/api/v2/llms.txt` (fetched 2026-12-14) |
| `429` budget exceeded | NOT a transient overload. "New requests fail with HTTP 429 until the budget resets or an owner or admin raises it. The response identifies a policy budget failure but does not name the budget." Budgets reset on the 1st of each month at 00:00 UTC. | Error (PERMANENT REJECTION until the monthly reset — refuse it, do not bench it) | Read the message to distinguish it from a rate limit, and check Activity › Logs for "the policy that blocked it". Raise the budget or wait for the reset. | `https://opencode.ai/docs/console/budgets/` (fetched 2026-12-14; "When a budget is reached", "Amounts and resets") |
| `429` Go allowance exhausted | NOT a five-second wait. The Go meters are `rolling` (5 hours), `weekly` (50% of the monthly allowance, resetting Monday 00:00 UTC) and `monthly`. "If you reach a limit, you can use a free model or turn on Use balance to use your workspace balance until you have allowance available again." | Error (PERMANENT REJECTION for the window — the rolling window is 5 hours) | Poll `GET /inference/go/v1/usage` for `status`, `percent` and `resetsAt` and route to a free model, a paid model on the balance, or wait for `resetsAt`. | `https://opencode.ai/docs/console/go/` (fetched 2026-12-14; "Usage limits", "Usage", "Usage beyond limits") |
| `500` | Internal Server Error — "an internal error (`500`) is never this envelope" (i.e. the management envelope does not apply to it). | Error (TRANSIENT OVERLOAD — the platform's own guidance for 502/503-class faults is `retry-after`; no 500-specific body is published) | Retry with backoff; the shape is not the documented envelope, so parse defensively. | `https://opencode.ai/console/api/v2/llms.txt` (fetched 2026-12-14) |
| `502` | Bad Gateway — "The provider refused or couldn't take the batch." | Error (TRANSIENT OVERLOAD — downstream/upstream provider, not this caller) | Retry the submit; if the provider refuses deterministically (e.g. a model it does not serve), the retry will keep failing — check the model's provider first. | `https://opencode.ai/docs/console/api/batches/` (fetched 2026-12-14; "Errors") |
| `503` | Service Unavailable — management: "a dependency is temporarily unavailable (`service_unavailable`, with `retry-after`)". | Error (TRANSIENT OVERLOAD — bench it) | Wait for `retry-after` and retry. | `https://opencode.ai/console/api/v2/llms.txt` (fetched 2026-12-14) |

## Not established

- **A numeric inference rate limit** (RPM/RPS/TPM, or a `429` body for the inference path). The only inference-adjacent `429` causes documented are the batch ceiling, the budget policy and the Go allowance; no per-request rate ceiling, and no `retry-after` on the inference path, is published. Checked: `https://opencode.ai/docs/console/api/inference/`, `/console/api/batches/`, `/console/api/models/`, `/console/go/`, `/console/budgets/`, `/console/`, `/console/api/`, `/console/api/ai-sdk/`, `/docs/troubleshooting/` (all fetched 2026-12-14).
- **A verbatim `429` body for a rate limit on inference.** The budget `429` message is published (`Upstream request failed: Policy budget exceeded`) and the `402` message is published (`Upstream request failed: Insufficient account funds`); the Go `403` entitlement body is published. No plain rate-limit body is. Checked: same pages.
- **`408`, `409` on the inference path, `418`, `422`, `425`, `451`, and any 5xx beyond `500`/`502`/`503` on inference.** Only the Batch API publishes a full status set; the Inference page publishes none. Checked: `/docs/console/api/inference/` and `/docs/console/api/batches/` (fetched 2026-12-14).
- **Streaming in-stream error events, and whether a stream's final-usage event survives an upstream error.** The cost is documented to arrive on the final usage chunk (`response.completed` for Responses, `message_delta` for Messages, the last chunk for Gemini) — but no page documents an in-stream `error` event or its shape. Checked: `/docs/console/api/inference/` (fetched 2026-12-14; "Cost").
- **HTTP timeouts** — no client or server timeout is documented anywhere in the Console or Inference docs. The only time bounds are the 24-hour batch window and the Go meter windows. Checked: all pages listed above.
- **Per-key model-allowance error bodies** — a key limited to a set of models is documented to fail with `403` on `GET /api/v1/models`, but the equivalent body on an *inference* call is not published. Checked: `/docs/console/api/models/` and `/docs/console/api/ai-sdk/` (fetched 2026-12-14).
- **The keyless catalogue's error surface.** `GET https://opencode.ai/inference/v1/models` without a key is documented to return every public model; nothing documents what an unauthenticated *inference* call returns. The 2026-12-13 probe recorded `probe:200 (catalog public). Free models listed.` in `rust/docs/providers/OPENCODEZEN/README.md` and `rust/configs/providers.100.md`. Checked: those two workspace files, plus the docs pages above.
- **Whether the current base URL is `/inference/...` or the `/zen/v1` recorded in the inventory.** Both are recorded in this workspace: `rust/configs/providers.100.md` and `rust/docs/providers/OPENCODEZEN/README.md` carry `https://opencode.ai/zen/v1`, while the live first-party docs (fetched 2026-12-14) serve the API at `https://opencode.ai/inference/...` and the public discovery index at `https://opencode.ai/console/api/v2`. Neither doc set states that one path replaced the other. A caller must resolve this against a live key before it is treated as fact; it is not resolved here.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.