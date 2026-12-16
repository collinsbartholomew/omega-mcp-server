# OVH — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD: nothing in OVH's published material is described as transient
— see the `529` note at the end. PERMANENT until the caller acts: `400`, `401`,
`402`, `403`, `404`, `413` (payload), `429` (a hard per-minute ceiling).

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success — the only response the OpenAI-compatible spec documents for `/v1/chat/completions`, `/v1/completions`, `/v1/responses`, `/v1/embeddings`, `/v1/models`, `/v1/batches` and the transcription routes. | Info | Nothing. Note the inference spec documents **no error responses at all** — see Not established. | `/home/omega/.cache/omega-probe/docs/ovh-oai-openapi.json` (paths' `responses` keys are all `['200']`, plus `['200','204']` on none) |
| `400` | Bad request — payload format/content wrong (management API), or the documented payload-size overrun: most endpoints cap the request body at 2 MB, Visual Language Models at 10 MB. | Error (PERMANENT REJECTION) | Fix the body, or reduce it under the endpoint's cap; for a VLM keep the body under 10 MB. | `/home/omega/.cache/omega-probe/docs/ovh-openapi.json` (responses `400`) · `https://docs.ovhcloud.com/en/guides/public-cloud/ai-machine-learning/ai-endpoints-capabilities.md` (Payload size limits) |
| `401` | Unauthorized — no valid credentials (management API: `/v1/app`, `/v1/app/{id}` and friends). | Error (PERMANENT REJECTION, account-scope) | Authenticate. On the inference path the access key is an API access key in each request. | `/home/omega/.cache/omega-probe/docs/ovh-openapi.json` · `https://docs.ovhcloud.com/en/guides/public-cloud/ai-machine-learning/ai-endpoints-capabilities.md` (Access with Personalized Access Keys) |
| `402` | Payment required — documented on `/v1/app` POST in the management API. | Error (PERMANENT REJECTION, account-scope per the bridge) | Fix billing. | `/home/omega/.cache/omega-probe/docs/ovh-openapi.json` (responses on `POST /v1/app`) · `rust/crates/omega-bridge/src/upstream.rs` (`401..=403` = Account) |
| `403` | Forbidden — the key lacks permission for the resource. | Error (PERMANENT REJECTION, account-scope) | Check permissions. | `/home/omega/.cache/omega-probe/docs/ovh-openapi.json` |
| `404` | Not found — the resource does not exist (management API). | Error (PERMANENT REJECTION, model-scope) | Check the id; the model is not routable on this key. | `/home/omega/.cache/omega-probe/docs/ovh-openapi.json` · `rust/crates/omega-bridge/src/upstream.rs` (`404` = Model) |
| `413` | Payload too large — "Most endpoints are limited to 2 MB per request body" (String and Json parameters); VLM endpoints 10 MB; audio transcription endpoints are limited by audio file size and duration, with per-model values in the model documentation. | Error (PERMANENT REJECTION) | Shrink the body, or use an endpoint configured for larger payloads. | `https://docs.ovhcloud.com/en/guides/public-cloud/ai-machine-learning/ai-endpoints-capabilities.md` |
| `429` | Too Many Requests — the only rate-limit answer OVH documents: "If you exceed this limit, a 429 error code will be returned." Limits: anonymous 2 requests per minute per IP and per model; authenticated 400 requests per minute per Public Cloud project and per model. | Error (a hard per-minute ceiling) | Wait out the minute and slow down; note that anonymous traffic is capped per IP, so several anonymous callers behind one NAT share the 2 rpm. | `https://docs.ovhcloud.com/en/guides/public-cloud/ai-machine-learning/ai-endpoints-capabilities.md` (Model rate limit) |
| `204` | No content — returned by management-API `DELETE /v1/app/{id}` and the label/restart-policy/scaling-strategy `PUT` routes. | Info | Nothing; it is a success, not a failure. | `/home/omega/.cache/omega-probe/docs/ovh-openapi.json` (responses `204`) |

## Not established

- **`529` ("no serving capacity").** The folder's earlier material recorded OVH answering 529 for no serving capacity, but no OVH documentation states it and no dated probe capture exists on disk. Checked: the whole OVHcloud AI Endpoints documentation index (`https://docs.ovhcloud.com/en/llms/public-cloud-ai-and-machine-learning-ai-endpoints/llms.txt`, 60 entries), the AI Endpoints features/capabilities page (`lastUpdated: 2026-11-10`), the 10 MB documentation bundle `https://docs.ovhcloud.com/en/llms-full.txt` (grep for `529`, "serving capacity", "no capacity" — no AI Endpoints hit), and both on-disk OpenAPI captures `/home/omega/.cache/omega-probe/docs/ovh-oai-openapi.json` and `ovh-openapi.json` (no 529 anywhere). Only an authenticated probe can confirm or retire this row.
- **Every error response on the inference path.** The OpenAI-compatible spec documents only `200` for all 24 inference operations; the 400/401/402/403/404 rows above come from the separate management API spec (`ovh-openapi.json`, title "OVHcloud AI Solution"). No error body, no error schema and no example is published for chat completions.
- **Whether `429` carries `Retry-After` or any rate-limit header.** Checked: the capabilities page names no header, and the specs' responses carry no headers.
- **`500`, `502`, `503`, `504`, `499`, `408`, `409`, `422`, `425`.** None appears in any OVH AI Endpoints material captured. The only `Error` schema in the management spec is undocumented as to contents (checked `ovh-openapi.json` `components.schemas.Error`).

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.