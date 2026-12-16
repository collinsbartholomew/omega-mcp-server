# NVIDIA — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

NVIDIA's API-catalog documentation publishes no error-message catalogue, and no
probe capture for NVIDIA exists on disk, so there is no verbatim message set to
map. The table below records the two documented strings that touch this slot's
request shape; everything else is in "Not established" rather than invented.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Request documentation | `URL: https://integrate.api.nvidia.com` / `Endpoint: POST /v1/chat/completions` — the documented route description for the LLM NIM endpoints (quoted verbatim). | The path this slot calls. | Point the client base at `https://integrate.api.nvidia.com/v1` and the request at `/chat/completions`. | `https://docs.api.nvidia.com/nim/docs/models` (fetched 2026-12-14) |
| Model-scoped limit (from first-party client code) | "NVIDIA NIMs currently limits the number of stops for Starcoder 2 to 4" — the Continue client's comment, citing `https://docs.api.nvidia.com/nim/reference/bigcode-starcoder2-7b-infer`. | A documented per-model stop-words cap (`maxStopWords = 4`). | Clamp stop-word lists to the model's documented cap. | `repos-src/continue/core/llm/llms/Nvidia.ts` (comment + `maxStopWords` field) |
| Error messages of any status | Not established. | — | — | See "Not established". |

## Not established

- **Any verbatim error message or error body shape** (`error.code`/`error.message` text, a `detail` field, etc.). NVIDIA's documentation pages publish no error reference and no sample error body. Checked: `https://docs.api.nvidia.com/nim/docs/models`, `/nim/docs/product`, `/nim/docs/api-quickstart`, `/nim/docs/debugging`, `/nim/reference/llm-apis` and the per-model page `/nim/reference/meta-llama-3_1-8b-infer` (all fetched 2026-12-14); `build.nvidia.com/openai/errors` (404).
- **A message for a bad/missing `nvapi-` key.** No probe capture exists on disk for NVIDIA. Checked: `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/.crush/probe/` (170 captures — none for NVIDIA) and `rust/docs/providers/NVIDIA/README.md`.
- **Rate-limit or overload message text.** Not published on the fetched pages. Checked: same pages.