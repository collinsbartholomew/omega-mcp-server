# NVIDIA — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

NVIDIA's hosted API catalog (`integrate.api.nvidia.com`) documents its route and
its access model, but **no status-code table or error-code reference is published
on the fetched documentation pages** — the per-model reference pages render their
request/response schemas client-side and carry no error catalogue. No live probe
capture for NVIDIA exists on disk either (the README's verification was the
shipped family in `defaults.rs`, not a probe). Nothing below is guessed: the rows
record the route surface that is established, and everything else is named in
"Not established" with what was checked.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| Route surface (establishing context, not a response) | The documented LLM surface is `URL: https://integrate.api.nvidia.com`, `Endpoint: POST /v1/chat/completions` — the OpenAI-shaped chat route this slot's base URL (`https://integrate.api.nvidia.com/v1`) targets. | Info | Use the documented endpoint; the README and the shipped family agree on the base. | `https://docs.api.nvidia.com/nim/docs/models` (fetched 2026-12-14; "URL" and "Endpoint") · `rust/crates/omega-settings/src/defaults.rs` (NVIDIA family, `base_url`/`client_base_url`) |
| Authentication surface | Requests carry the `nvapi-` key (README/inventory key prefix; `Authorization: Bearer ...` in the client examples in `repos-src`). | Info | Send the bearer credential; the failure mode for a bad key is **not documented** in the fetched sources — see "Not established". | `rust/docs/providers/NVIDIA/README.md` · `rust/configs/providers.100.md` (NVIDIA row) · `repos-src/continue/core/llm/llms/Nvidia.ts` (`Authorization: Bearer ${this.apiKey}`) |
| Any other status | Not established. | — | — | See "Not established". |

## Not established

- **The full status-code catalogue for the hosted API** (`200`, `4xx`, `429`, `5xx` and their reasons). NVIDIA's API-catalog documentation pages (`docs.api.nvidia.com`) publish route/access documentation and per-model OpenAI-compatible schemas, but no error-code or HTTP-status reference; the per-model reference pages render client-side. Checked: `https://docs.api.nvidia.com/nim/docs/models`, `/nim/docs/product`, `/nim/docs/api-quickstart`, `/nim/docs/debugging`, `/nim/reference/llm-apis`, `/nim/reference/meta-llama-3_1-8b-infer` (all fetched 2026-12-14); `build.nvidia.com/openai/errors` (404) and `docs.nvidia.com/nim/large-language-models/latest/api-reference/errors.html` (404) do not exist.
- **The auth-failure status** (401 vs 403). No authenticated or unauthenticated probe capture for NVIDIA is on disk, and the docs don't state it. Checked: the pages above plus `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/.crush/probe/` (170 captures — none for NVIDIA).
- **Overload/limit statuses and any documented rate-limit headers.** Not published on the fetched pages. Checked: same pages.
- **Streaming and timeout behaviour on the hosted API.** The per-model pages document `stream` in the request schema (OpenAI-compatible), but no status/stream-error semantics appear in the fetched sources. Checked: same pages.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.