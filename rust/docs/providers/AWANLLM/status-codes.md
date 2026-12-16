# AWANLLM — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

## To be researched

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|

Awan LLM publishes **no status-code reference at all**. Its whole documentation
site is a quick-start, a parameter list and a pricing/models page; there is no
error page, no error-code table and no retry guidance anywhere in it. Nothing
below is guessed at.

What *is* established, and only because the docs assert it in passing:

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| (none named) | The docs assert that the API is rate limited — the pricing page sells "20 req/minute" through "200 req/minute" by plan — but never state what an over-limit call answers. | Not established | Not established | `https://www.awanllm.com/pricing` (tier table) · `https://www.awanllm.com/docs` (parameter list only) |

Checked and found to contain nothing on status codes or error bodies:
`https://www.awanllm.com/docs`, `https://www.awanllm.com/pricing`,
`https://www.awanllm.com/models`, and the on-disk captures
`/home/omega/.cache/omega-probe/docs/awan-quickstart.txt` (chat-completions and
completions examples only), `/home/omega/.cache/omega-probe/docs/awan-models.txt`
(empty), `/home/omega/.cache/omega-probe/docs/awan-pricing.txt` (empty). The
`docs.awanllm.com` host does not exist in DNS, and the API host
`api.awanllm.com` is unreachable from this machine (`rust/configs/providers.100.md`
records "docs verified; DNS record exists; connection to API blocked from build
host"). An authenticated probe is the only way to fill this table.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.