# Windsurf — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Windsurf is a closed-source editor (now owned by
Cognition; its documentation host docs.windsurf.com now serves the Devin
documentation, and the product's own docs pages redirect there — observed
2026-12-13). It has **no CLI of its own and no published numeric error-code
table**; what it does have is (a) the Windsurf-branded Enterprise Analytics API
error catalogue (still served under the windsurf.com/docs URL scheme), (b) the
legacy-Cascade reference that documents Windsurf's limits (invocation cap,
worktree cap, workflow size), and (c) the account/quota states the docs
publish. This table records those; every row cites the page it came from.
Nothing from third-party mirrors or forums is used.

## Capacity / rate-limit states (the platform's own words)

Source: docs.windsurf.com/troubleshooting/windsurf-common-issues (now serving
the successor "Common Devin Desktop Issues" page; fetched 2026-12-13).

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| Rate limiting / capacity | "We're subject to rate limits and unfortunately sometimes hit capacity for the premium models we work with. We are actively working on getting these limits increased and fairly distributing the capacity that we have!" | Error (capacity) | Wait; the vendor's own framing is capacity, not rejection — a bench must not bench this as a dead route | docs.windsurf.com/troubleshooting/windsurf-common-issues ("I'm experiencing rate limiting issues") |
| Quota exhausted (Free) | "**Free**: Wait until your next daily or weekly reset." — the plan includes a daily and weekly usage allowance (replaced the credit system in March 2026) | Error (quota) | Wait for the daily/weekly reset | docs.windsurf.com/windsurf/accounts/quota (fetched 2026-12-13) |
| Extra usage after quota | "Extra usage lets you continue using Devin Desktop **after hitting your included quota**… Quota limits **never** limit your extra usage, just the built-in allowance from your plan." | Info (continuation) | Enable extra usage to continue past the included allowance | docs.windsurf.com/windsurf/accounts/quota |
| Add-on credit conversion | "Since prompt credits were sold for $0.04/credit, for every 250 add-on credits you had remaining on your account you received $10 in extra usage balance." | Info (migration) | A one-time conversion, not a per-request state | docs.windsurf.com/windsurf/accounts/quota |

## Windsurf Enterprise Analytics API errors (verbatim)

Source: docs.windsurf.com/windsurf/accounts/api-reference/errors ("Error
Handling"; fetched 2026-12-13). Response format: `{"error": "Error message
describing what went wrong"}`.

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `Invalid service key` | "The provided service key is not valid or has been revoked." | Error (auth) | Verify the key; check revocation; generate a new one | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| `Insufficient permissions` | "The service key doesn't have the required permissions for the endpoint you're calling." | Error (auth) | Update the key's permissions in team settings | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| `at least one field or aggregation is required` | Query has no selections/aggregations | Error (query) | Add at least one selection | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| `invalid query table: QUERY_DATA_SOURCE_UNSPECIFIED` | Typo in `data_source`; valid values are `QUERY_DATA_SOURCE_USER_DATA`, `QUERY_DATA_SOURCE_CHAT_DATA`, `QUERY_DATA_SOURCE_COMMAND_DATA`, `QUERY_DATA_SOURCE_PCW_DATA` | Error (query) | Fix the data source name | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| `all selection fields should have an aggregation function, or none of them should` | Mixed aggregation functions in selections | Error (query) | Make selections consistent | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| `invalid aggregation function for string type field ide: QUERY_AGGREGATION_SUM` | Aggregation unsupported for the field type (string fields "typically only support `COUNT` and `UNSPECIFIED`") | Error (query) | Use a supported aggregation | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| `tried to aggregate on a distinct field: distinct_developer_days. Consider aggregating on the non-distinct fields instead: [api_key date]` | `distinct_*` fields cannot be aggregated | Error (query) | Use the suggested non-distinct fields | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| `duplicate field alias for selection/aggregation: num_acceptances` | Two selections/aggregations share a name (default alias is `{aggregation_function}_{field_name}`) | Error (query) | Make aliases unique | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| `invalid group name: GroupName` | Group doesn't exist in the organization | Error (query) | Fix the spelling / verify the group exists | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| `invalid timestamp format` | Timestamp not RFC 3339 (valid example `2023-01-01T00:00:00Z`) | Error (query) | Use RFC 3339 | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| `Cannot use both group_name and emails parameters` | Both filters provided to a Cascade Analytics request | Error (query) | Provide exactly one | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| `429 Too Many Requests` | "You've exceeded the API rate limit." Documented remedies: "Wait before making additional requests / Implement exponential backoff in your client / Consider batching multiple queries into single requests where possible / Contact support if you need higher rate limits" | Error (rate limit) | Back off; batch; ask support for a higher limit | docs.windsurf.com/windsurf/accounts/api-reference/errors |

## Access-control and capability states

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `CLI access is disabled for this user - ask your admin for access` | Legacy Windsurf Enterprise: "CLI access is a separate per-user setting controlled by your admin: a user's individual setting takes precedence, and users without one follow your team's default CLI access policy, which may be disabled. If CLI access is disabled for you, `devin auth login` can still succeed, but Devin CLI requests fail with `CLI access is disabled for this user - ask your admin for access`." | Error (policy) | Ask the admin; SCIM attribute `cliActive` or the Team Members dashboard toggle | docs.devin.ai/cli/enterprise/windsurf-auth |
| Invocation limit reached | "By default, Cascade can make up to 40 invocations per prompt. If the trajectory stops at this limit, simply press the `continue` button… However, each `continue` will count as a new prompt credit due to tool calling costs." | Info (limit) | Press continue, or set `devin.autoContinue` | docs.devin.ai/desktop/cascade (legacy Cascade reference) |
| Revert performed | "Reverts are currently irreversible, so be careful!" | Warning | Treat revert as one-way | docs.devin.ai/desktop/cascade |
| Worktree cap | "Each workspace can have up to **20** worktrees"; older ones are cleaned up automatically, oldest accessed first | Info (limit) | Capacity limit on parallel isolated runs | docs.devin.ai/desktop/cascade |
| Workflow size cap | "Workflow files are limited to 12000 characters each." | Info (limit) | Split large workflows | docs.devin.ai/desktop/cascade |

## Not established

- **Exit codes:** none — Windsurf ships no CLI (the only CLI in the vendor's
  stack is Devin CLI, whose exit codes are not published in these pages).
- **Editor-side numeric codes / HTTP statuses:** the editor publishes no error
  code table and no HTTP status surface; its "statuses" are the quota/capacity
  states and the Analytics API errors above.
- The original Windsurf docs pages for the editor's own errors (e.g. the
  Windsurf-era "account" or "rate limits" pages) are no longer served at their
  original URLs; archive.org snapshots exist (e.g.
  docs.windsurf.com/windsurf/accounts/quota, snapshot 20260505191919) but
  web.archive.org was returning HTTP 429 to this workstation on 2026-12-13, so
  the live successor page was used and is cited as such.