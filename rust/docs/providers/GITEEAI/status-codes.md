# GITEEAI — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Gitee AI is 模力方舟 / MoArk. The host **moved**: `ai.gitee.com` now redirects to
`moark.com` (re-verified 2026-12-14 — the fetch of `https://ai.gitee.com/` resolved
to `https://moark.com/` and returned the identical 2,945-byte page), the real API
base is `https://api.moark.com/v1`, and the **old** `https://api.gitee.com/v1` no
longer serves an API — the 2026-12-14 probe of `https://api.gitee.com/v1/models`
returned `404` with `{"status":"404","error":"Not Found"}` (and notably the same
`Server: ADAS/1.0.214` as the live MoArk host, i.e. the same backend answering
"not found" rather than a redirect).

MoArk publishes **no error-code catalogue**. Every row below is from a dated live
probe; the gaps are recorded honestly in the Not-established section rather than
guessed.

TRANSIENT OVERLOAD: none observed. No rate-limit or overload status could be
reached unauthenticated.
PERMANENT REJECTION: `401` (no key), `404` (unknown path or the retired
`api.gitee.com` route).

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success — and **`GET /models` answers `200` with a full model catalogue while unauthenticated**. The body is an OpenAI-shaped `{"object":"list","data":[{"id":…,"object":"model","created":…,"owned_by":…}, …]}` in which `owned_by` names the **upstream vendor**, not MoArk: e.g. `HappyWan-Prime` / `HappyWan` → `aliyun_happyhorse`, `MiniMax-M4` → `minimax`, `qwen4-35b-a3b` / `qwen-audio-3.1-jev` → `qwen`, `step-5` → `stepfun`, `cohere-transcribe-2.0`, `Unlimited-SVG`, `Kandinsky-ImageSR-2.0`, `Qwen3-Omni-30B-…` → `Other` / `qwen`. | Info | Nothing to correct. But note the catalog is **readable without a credential**, and the `owned_by` field exposes the routing topology — a caller can enumerate which upstream vendors are behind the gateway and see that MoArk is an aggregator, not a model owner. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` (`GET https://api.moark.com/v1/models` → `200`, 4,500 ms, `Server: ADAS/1.0.214`) |
| `401` | Unauthorized on the inference path. Body: `{"error":{"code":"401","message":"Unauthorized","type":"server_error"}}`. | Error (PERMANENT REJECTION, account-scope) | Supply the access token in `Authorization: Bearer <token>` (the docs' example). Note the shape: `code` is the **HTTP status as a string** (`"401"`), `message` is bare `Unauthorized`, and `type` is `server_error` — not an auth slug. A classifier keyed on `type` will read "server error" for an auth failure. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` (`POST https://api.moark.com/v1/chat/completions` → `401`, 2,232 ms) |
| `404` | Not found. Two distinct bodies: (a) unknown path → **HTML**, `<html><body><h1>Resource not found</h1></body></html>`; (b) the retired `api.gitee.com/v1/models` route → JSON `{"status":"404","error":"Not Found"}` with header `X-Request-Id: 983da72857130094526e8512de9287d2`. | Error (PERMANENT REJECTION, model/route-scope) | Fix the path or use the current base. A JSON parser will throw on the HTML variant; the two variants indicate different layers (gateway page vs backend JSON). | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |

## Not established

- **Any documented error-code catalogue.** MoArk's published docs (`https://moark.com/docs/products/apis`, `/docs/products/apis/texts/text-generation`, `/docs/products/apis/async-task`) cover endpoints, streaming, function calling, structured output, async tasks and webhooks, but contain **no error-code page, no status-code table and no error-message list**. Checked: those three pages in `/tmp/cn-docs/moark-*.txt` and the docs navigation in `/tmp/cn-docs/moark-docs.html` (which lists products, billing, compute, organization, OAuth, appstore and pocketclaw sections — no error reference).
- **Any rate limit, concurrency limit, or rate-limit header.** Not documented and not observable (no rate limit could be reached unauthenticated). Checked: the MoArk docs pages and `/tmp/cn-docs/probes/rest.txt`.
- **Whether `429`, `5xx`, `402`, `403` or any other status exists.** None was reachable without a credential. Checked: the probes.
- **The verbatim English text of an insufficient-balance, quota, invalid-model or content-safety error.** None published, none observable. Checked: the docs and the probes.
- **Whether a `429` would carry `Retry-After`.** Not documented. Checked: the docs pages.
- **Whether the `code` field ever holds a slug rather than the HTTP status string.** The only observed code is `"401"`. Checked: the probe.
- **Whether the async-task endpoints (`/async/...`) return a task-status error vocabulary.** The async guide documents the submit + poll pattern, the `X-WebHook` header, HMAC-SHA256 signing and the callback payload fields (`task_id`, …), but no error codes. Checked: `/tmp/cn-docs/moark-async.txt`.
- **Whether the old `api.gitee.com` host redirects or 404s.** The probe shows a `404` JSON from the same backend, not a redirect; whether the redirect behaviour seen on `ai.gitee.com` also applies here was not tested for a redirect chain. Checked: `/tmp/cn-docs/probes/rest.txt` and the `ai.gitee.com` → `moark.com` redirect.