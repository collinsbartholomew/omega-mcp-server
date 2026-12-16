# AI21 — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

## To be researched

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|

**AI21 publishes no error documentation at all.** Its documentation index
(`https://docs.ai21.com/llms.txt`, 56 pages) contains one page about limits — a
rate-limits page listing RPS and RPM per model — and no error page, no error-code
page, no status-code table and no retry guidance. A grep of the index for
`error`, `status code`, `429` and `error code` returns only the rate-limits page
and the run-status page (`completed` / `failed` / `in_progress`, which are job
states, not HTTP statuses).

What *is* published, and belongs in behaviours rather than here:

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| (unnamed) | "Rate limits restrict the number of requests that can be made within a specific time frame… commonly measured by **RPM**… or **RPS**". Foundation models: Jamba Large and Jamba Mini, 10 RPS and 200 RPM each. "If you require a higher limit for your particular use case, please don't hesitate to get in touch with us at sales@ai21.com." | Not established (the docs never say what an over-limit call answers) | Not established | `https://docs.ai21.com/reference/api-rate-limits.md` (fetched 2026-12-14) |

## Not established

Everything else. Specifically:

- **Every status code this provider returns** — no page in the AI21 documentation index lists one. Checked: the full `https://docs.ai21.com/llms.txt` index (56 pages: overview, create-api-key, SDK, Maestro, RAG, user-provided tools, MCP, HTTP tools, instruction-following, Jamba, run retrieve, and the reference set including `api-rate-limits` only).
- **The error body shape, any error code, any error message.** There is nothing to quote. Checked: the same index.
- **Whether a rate-limit answer carries `Retry-After` or any rate-limit header.** Checked: `https://docs.ai21.com/reference/api-rate-limits.md` — it names no header of any kind.
- **Retry/backoff semantics, concurrency, tier structure, timeouts, pagination, idempotency for the inference path.** None is documented. Checked: the index.
- **The one non-inference hint that does exist**: run status can be `completed`, `failed`, or `in_progress` (`https://docs.ai21.com/reference/retrieve-run.md`), which is an async-job state machine rather than an HTTP status.
- **No dated probe capture is on disk**, so this table cannot be filled from evidence either. Filling it would require an authenticated probe of `api.ai21.com` — the folder README records only an unauthenticated route probe.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.