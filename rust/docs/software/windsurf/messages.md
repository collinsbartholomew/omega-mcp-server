# Windsurf — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** Windsurf is closed-source (no CLI, no message catalogue
in a repository), so the strings below are the ones its documentation publishes
verbatim: the Windsurf-branded Enterprise Analytics API error strings (still
served under the windsurf.com/docs URL scheme), the legacy-Cascade reference's
own quoted UI text, and the account/quota pages' wording. Sourcing is as in
status-codes.md; all pages fetched 2026-12-13.

## Analytics API error strings (verbatim, with the response shape)

Source: docs.windsurf.com/windsurf/accounts/api-reference/errors.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| any error | `{"error": "Error message describing what went wrong"}` | The API's error response format | Parse the `error` field | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| auth | `Invalid service key` | Key invalid or revoked | Verify; check revocation; regenerate | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| auth | `Insufficient permissions` | Key lacks the endpoint's permission | Update key permissions in team settings | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| query | `at least one field or aggregation is required` | Empty selections | Add a selection | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| query | `invalid query table: QUERY_DATA_SOURCE_UNSPECIFIED` | Typo in `data_source` | Use a valid `QUERY_DATA_SOURCE_*` value | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| query | `all selection fields should have an aggregation function, or none of them should` | Mixed aggregation | Make selections consistent | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| query | `invalid aggregation function for string type field ide: QUERY_AGGREGATION_SUM` | Aggregation not supported for the field type | Use `COUNT`/`UNSPECIFIED` for strings | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| query | `tried to aggregate on a distinct field: distinct_developer_days. Consider aggregating on the non-distinct fields instead: [api_key date]` | `distinct_*` cannot be aggregated | Use the suggested fields | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| query | `duplicate field alias for selection/aggregation: num_acceptances` | Duplicate alias (default `{aggregation_function}_{field_name}`) | Make aliases unique | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| query | `invalid group name: GroupName` | Unknown group | Fix spelling; verify existence | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| query | `invalid timestamp format` | Not RFC 3339 | Use `2023-01-01T00:00:00Z` form | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| query | `Cannot use both group_name and emails parameters` | Conflicting filters | Provide exactly one | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| rate limit | `429 Too Many Requests` | API rate limit exceeded | "Wait before making additional requests / Implement exponential backoff in your client / Consider batching multiple queries into single requests where possible / Contact support if you need higher rate limits" | docs.windsurf.com/windsurf/accounts/api-reference/errors |

## Access-control string (legacy Windsurf Enterprise)

Source: docs.devin.ai/cli/enterprise/windsurf-auth.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| policy block | `CLI access is disabled for this user - ask your admin for access` | Per-user CLI access disabled (a user's individual setting takes precedence; otherwise the team default applies) | Ask the admin; SCIM `cliActive` or Team Members dashboard toggle | docs.devin.ai/cli/enterprise/windsurf-auth |

## Legacy Cascade UI strings (recognition strings)

Source: docs.devin.ai/desktop/cascade (the legacy-Cascade reference; Windsurf's
agent, documented as legacy on 2026-12-13).

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| invocation limit | `continue` (button) — "If the trajectory stops at this limit, simply press the `continue` button and Cascade will resume from where it left off. However, each `continue` will count as a new prompt credit due to tool calling costs." | Hit the 40-invocation limit | Press continue or enable `devin.autoContinue` | docs.devin.ai/desktop/cascade |
| settings key | `devin.autoContinue` — "`0` or a negative value turns auto-continue on, so Cascade continues indefinitely, and a positive value (the default is `40`) turns it off" | The auto-continue setting in `settings.json` | Set the value per need | docs.devin.ai/desktop/cascade |
| settings key | `git.showDevinWorktrees` (default false; "The older `git.showWindsurfWorktrees` setting is deprecated. It is still honored for existing configurations when `git.showDevinWorktrees` is not set") | Worktree visibility in the SCM panel | Prefer the new key | docs.devin.ai/desktop/cascade |
| queue | "Send immediately" / "Delete" (queue controls) — queue a message while Cascade works; Enter again on an empty box sends immediately | Message queue controls | — | docs.devin.ai/desktop/cascade |
| problems panel | "Send all to agent" / "Send to agent" (per file) | Sends editor Problems to the agent as context | — | docs.devin.ai/desktop/cascade |
| lint fix | `Auto-fix` (on the tool call; click `disable` to turn off) — "This edit will not consume any credits." | Auto lint-fixing on generated code | Disable per tool call | docs.devin.ai/desktop/cascade |
| workflow invocation | `/[name-of-workflow]` — "Workflows are **manual-only** — Cascade will never invoke a workflow automatically." | Workflows are invoked by slash command only | Use a Skill for model-selected procedures | docs.devin.ai/desktop/cascade |
| concurrency warning | "If two Cascades edit the same file at the same time, the edits can race, and sometimes the second edit will fail." | Documented race when running parallel Cascades on the same file | Use worktrees to isolate | docs.devin.ai/desktop/cascade |
| revert warning | "Reverts are currently irreversible, so be careful!" | Reverts cannot be undone | — | docs.devin.ai/desktop/cascade |

## Capacity / quota wording (recognition strings)

Source: docs.windsurf.com/troubleshooting/windsurf-common-issues and
docs.windsurf.com/windsurf/accounts/quota (fetched 2026-12-13).

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| rate limiting | "We're subject to rate limits and unfortunately sometimes hit capacity for the premium models we work with. We are actively working on getting these limits increased and fairly distributing the capacity that we have!" | Capacity throttling on premium models | Wait; not a route failure | docs.windsurf.com/troubleshooting/windsurf-common-issues |
| quota exhausted | "**Free**: Wait until your next daily or weekly reset." | Included allowance exhausted | Wait for reset, or use extra usage | docs.windsurf.com/windsurf/accounts/quota |
| quota visibility | "You can check your remaining quota and when it resets from the usage meter in Devin Desktop, or on your plan page" | Usage meter surfaces the state | Read the meter | docs.windsurf.com/windsurf/accounts/quota |

## Not established

- In-app toast strings for the editor (quota banners, login prompts, update
  prompts) are not published verbatim; only the strings above are documented.
- The original Windsurf-era error strings (pre-Cognition docs pages) are no
  longer served; archive.org holds snapshots but was rate-limiting (HTTP 429)
  on 2026-12-13, so no Windsurf-era string is quoted from there.