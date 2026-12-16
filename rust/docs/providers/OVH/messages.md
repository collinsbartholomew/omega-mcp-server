# OVH — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

OVH's AI Endpoints publish **no error message at all**: the OpenAI-compatible
spec documents a `200` response for every one of its 24 inference operations and
no error response, and the capabilities page names only one status (`429`) without
a body. The only machine-readable error vocabulary OVH publishes is the management
API's `Error` schema — an object whose fields are not enumerated in the spec.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Management API, any error | `Error` object (schema name only; no field list, no example) | The management API (`/v1/app`, `/v1/app/{id}`, scaling strategy, restart policy, image, label, log) declares a component schema named `Error` but never documents its properties. | Read the body without assuming a field set; nothing more is published. | `/home/omega/.cache/omega-probe/docs/ovh-openapi.json` (`components.schemas.Error`, referenced only by name in the 400/401/402/403/404 responses) |
| Inference path, any error | Not published — the spec's `responses` for `/v1/chat/completions`, `/v1/completions`, `/v1/responses`, `/v1/embeddings`, `/v1/models`, `/v1/batches`, `/v1/files`, `/v1/images/generations`, `/v1/audio/transcriptions`, `/v1/rerank`, `/v1/systemone`, `/api/dlp/*` and the `api/{id}/*` routes contain only a `200` (and the DLP info route only `200`). | There is no documented error envelope for the OpenAI-compatible surface. | Do not rely on any field name; a relay should pass the body through verbatim. | `/home/omega/.cache/omega-probe/docs/ovh-oai-openapi.json` (paths' responses) |
| `429` | Docs wording: "If you exceed this limit, a **429 error code** will be returned." No body, no message text, no header. | The per-minute request ceiling was exceeded. | Wait out the minute and slow down; anonymous 2 rpm per IP per model, authenticated 400 rpm per project per model. | `https://docs.ovhcloud.com/en/guides/public-cloud/ai-machine-learning/ai-endpoints-capabilities.md` (Model rate limit) |
| `529` | Not published — and unverified | The folder's earlier material recorded OVH answering 529 for "no serving capacity". No OVH documentation mentions 529, and no dated probe capture exists on disk. | Do not treat a 529 as documented behaviour until an authenticated probe records it. | See status-codes.md Not established for the full list of what was checked (`llms-full.txt` grep, both OpenAPI captures, the AI Endpoints doc index) |

## Not established

- **Any verbatim error string** from either the inference or the management surface. Checked: `/home/omega/.cache/omega-probe/docs/ovh-oai-openapi.json` (144,966 bytes), `/home/omega/.cache/omega-probe/docs/ovh-openapi.json` (134,640 bytes), `/home/omega/.cache/omega-probe/docs/ovh-endpoints.txt` (138 bytes, an expired-session redirect page with no content), the AI Endpoints capabilities page, and the 10 MB `https://docs.ovhcloud.com/en/llms-full.txt` bundle (grep for `529`, "serving capacity", and the AI Endpoints pages).
- **The `Error` schema's fields** on the management API — the spec references it by `$ref` without inlining its properties.
- **Whether a `429` body carries a `message`, a `code`, or anything else.** Checked: the same sources.
- **In-stream error events** for SSE responses. Not mentioned anywhere in the captured material.