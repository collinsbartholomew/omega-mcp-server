# HYPERBOLIC — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Hyperbolic's inference endpoint is DECOMMISSIONED.** The 2026-12-13 docs-pass
correction (surviving in the README and inventory) records that "Every inference
request returns 404 code `40401`, 'This inference endpoint has been decommissioned
and is no longer available', unconditional across model, body and credential.
Meanwhile `GET /` returns 200, so a host-liveness probe reports it healthy while
every model call fails." A dated re-probe on **2026-12-14** confirms both halves
verbatim (bodies quoted below). The routing consequence: the `404`/`40401` row is
a **PERMANENT REJECTION of the entire surface** — not overload — and the `200` on
`GET /` must not be read as availability. This slot is DO-NOT-SHIP.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `404` code `40401` | Inference decommissioned — every model call on the inference path returns this: "This inference endpoint has been decommissioned and is no longer available", "unconditional across model, body and credential". | Error (PERMANENT REJECTION — the whole inference surface is gone; not transient, not fixable by retry or credential) | Do not route traffic here; remove the slot from the live inventory. A retry policy cannot fix it; a key cannot unlock it. | Dated probe 2026-12-14: `POST https://api.hyperbolic.xyz/v1/chat/completions` → `404 {"object":"error","message":"This inference endpoint has been decommissioned and is no longer available.","type":"","param":null,"code":40401,"error":{"code":40401,...}}` · `rust/docs/providers/HYPERBOLIC/README.md` (corrected 2026-12-13) · `rust/configs/providers.100.md` (HYPERBOLIC row) |
| `200` (host root, misleading) | `GET /` answers `200 {"msg":"Hello! Welcome to Hyperbolic AI Inference."}` — a host-liveness answer, not a health answer for inference. | Warning (misleading liveness signal — the probe trap this folder exists to prevent) | A liveness probe against `GET /` reports healthy while every model call 404s. Discovery must special-case this slot rather than trust the root 200. | Dated probe 2026-12-14: `GET https://api.hyperbolic.xyz/` → `200 {"msg":"Hello! Welcome to Hyperbolic AI Inference."}` · `rust/docs/providers/HYPERBOLIC/README.md` (2026-12-13 correction) |
| `404` (route-level) | `GET /v1/` answers `404 {"detail":"Not Found"}` — the bare version route is also gone. | Error (PERMANENT REJECTION, route-scope) | Nothing to call on `/v1/`; treat the whole surface as removed. | Dated probe 2026-12-14: `GET https://api.hyperbolic.xyz/v1/` → `404 {"detail":"Not Found"}` |

## Not established

- **Any other status the host could return** (the docs' inference pages, including `/docs/inference/errors`, return 404 as of 2026-12-14, so no first-party error catalogue remains). Checked: `https://docs.hyperbolic.ai/docs/inference/errors` (404, fetched 2026-12-14), `/docs/inference/quickstart` (404), `/docs/inference/overview` (404), `/docs/changelog` (404) — the nav still lists them, the pages do not resolve.
- **Whether the GPU-rental surface (marketplace/on-demand) is unaffected.** The marketing site still advertises GPU instances; the established fact covers only the inference API. Checked: `https://hyperbolic.ai/` (fetched 2026-12-14) — this folder's scope is the inference slot only.
- **Any rate-limit, header or retry semantics.** No surface remains to document them. Checked: the 404s above.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.