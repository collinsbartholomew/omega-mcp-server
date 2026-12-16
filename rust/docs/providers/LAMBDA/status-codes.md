# LAMBDA — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Lambda's inference base URL is UNRESOLVABLE.** The 2026-12-13 docs-pass
correction (surviving in the README and inventory) records: "No DNS record exists
for `api.lambdalabs.com`, nor `lambda-dev-api.lambdalabs.com`, `api.lambda.ai` or
`api.lambdalabs.ai`. The inventory's 'docs redirects; base verified from docs
redirect target' was wrong: Lambda's docs tree documents GPU rental, not an
inference API. Do not ship until a real inference base is established." A dated
re-check on **2026-12-14** confirms all four hostnames still fail resolution.
The routing consequence: there is **no HTTP status to classify** — a call never
reaches a server; the slot is DO-NOT-SHIP, and a client-side DNS failure must not
be recorded as a provider fault or retried as overload.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| None (DNS resolution failure) | The slot's base host does not resolve — no request leaves the machine, so no HTTP status code exists for this provider on the inference path. | Error (PERMANENT — routing/base-URL defect, not transient; retries cannot fix an unresolvable name) | Remove the slot from the live inventory; do not retry, do not bench. Establish a real inference base (with a credential) before any routing decision. | Dated DNS check 2026-12-14: `api.lambdalabs.com`, `lambda-dev-api.lambdalabs.com`, `api.lambda.ai`, `api.lambdalabs.ai` all fail with `Name or service not known` · `rust/docs/providers/LAMBDA/README.md` (corrected 2026-12-13) · `rust/configs/providers.100.md` (LAMBDA row) |
| Any HTTP status from a *new* base | Not established — if a working inference base is found later, its status catalogue must be researched from that base's own documentation before any routing row is written. | — | — | See "Not established". |

## Not established

- **Any HTTP status code at all for this slot.** No host resolves, so no status exists to document. Checked: the four hostnames (dated DNS check 2026-12-14) and `rust/docs/providers/LAMBDA/README.md` (2026-12-13 correction).
- **A verbatim error body or headers.** Nothing to capture. Checked: same sources.
- **Whether a hosted inference API exists under any other Lambda hostname.** The public site (lambda.com, lambdalabs.com) documents GPU rental — supercomputers, 1-Click Clusters, Instances — and its "LLM index" is model cards for self-hosted deployment ("architecture breakdowns, hardware requirements, deployment guides, and throughput benchmarks on NVIDIA GPUs"), not an inference API. Checked: `https://lambda.com/` and `https://lambda.com/inference-models` (both fetched 2026-12-14).

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.