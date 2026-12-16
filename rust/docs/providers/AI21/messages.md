# AI21 — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## To be researched

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|

**AI21 publishes no error message of any kind.** There is no error page, no
error-code catalogue, no example error response and no error-envelope description
anywhere in its 56-page documentation index (`https://docs.ai21.com/llms.txt`).
Unlike most providers in this folder set, AI21's docs do not even print one
example body.

The only "message-like" vocabulary in the whole index is unrelated to HTTP
errors — it is the async run-status vocabulary:

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| (async job states, not HTTP) | `completed`, `failed`, `in_progress` | "The status can be `completed`, `failed`, or `in_progress`" for a run retrieved by ID. | Poll the run; a `failed` run is the only documented failure state. | `https://docs.ai21.com/reference/retrieve-run.md` (fetched 2026-12-14) |

## Not established

- **Any error message, error code, or error envelope shape for AI21's inference path.** Checked: the whole `https://docs.ai21.com/llms.txt` index and the rate-limits page `https://docs.ai21.com/reference/api-rate-limits.md` — no error content exists in either.
- **Whether a `failed` run carries a reason or an error object.** The run-retrieve description names the three states and nothing more.
- **Any in-stream error event** for SSE responses.
- **No dated probe capture.** The folder README records only an unauthenticated route probe, so there is no captured body to quote either.

The remaining rows in this table can only be filled by an authenticated probe of
`api.ai21.com`. Until one exists, every row here would be a guess.