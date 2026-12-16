# XIAOMIMIMO — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Two corrections to the earlier record, both evidence-backed:

1. **The domain resolves and answers.** An earlier pass recorded XIAOMIMIMO as
   probe-only on the grounds that "the domain does not resolve from two network
   paths". On 2026-12-14 `https://api.xiaomimimo.com/v1` resolved and answered
   `401` on `GET /models` and `POST /chat/completions`, with
   `Server: MiFE/3.4.29`. It is no longer unresolved.
2. **A first-party documentation set does exist** at `https://mimo.mi.com/docs/`
   with a full `llms.txt` index, an error-code page and a rate-limit page. The
   earlier pass's "no first-party doc page is findable" is superseded.

MiMo publishes **nine HTTP statuses**, including `421 - Content Filter` — a
non-standard status used here for content moderation, which no other provider in
this set uses.

TRANSIENT OVERLOAD (retry with exponential backoff): `429`, `500`, `503`.
PERMANENT REJECTION (correct the request or credentials first): `400`, `401`,
`402`, `403`, `404`, `421`.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | **Invalid Format** — "Invalid request format". The published checks are: (1) the JSON format is correct; (2) all required parameters are included; (3) parameter values are within the valid range; (4) the message format meets the interface requirements; (5) the model exists; (6) the fields are entered correctly; (7) multimodal file input complies with format, size and other restrictions; (8) multimodal file input is publicly accessible; (9) **in multi-turn conversations under thinking mode, the `reasoning_content` field must be fully passed back to the API**. | Error (PERMANENT REJECTION) | Walk the nine checks. Item (9) is a distinctive requirement: a bridge that strips `reasoning_content` when replaying history will fail every subsequent turn. | `/tmp/cn-docs/mimo-errcode.txt` (`https://mimo.mi.com/docs/en-US/api/guidance/error-codes.md`) |
| `401` | **Authentication Fails** — two documented causes: (a) "Missing or invalid API Key, or incorrect Authorization request header format"; (b) **"API Key that mixes Token Plan and Pay-as-you-go API"**. | Error (PERMANENT REJECTION, account-scope) | "Check if the API key and request header format are correct" and "Check if a dedicated Base URL and API Key are used when using the Token Plan". Cause (b) is the platform's key insight: MiMo has **two credential families with separate base URLs**, and mixing them is an auth failure. **Observed live**: `GET /models` and `POST /chat/completions` without a key returned `401` with `{"error":{"message":"Invalid API Key","param":"Please provide valid API Key","code":"401","type":"invalid_key"}}`. | `/tmp/cn-docs/mimo-errcode.txt` · 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| `402` | **Insufficient Balance** — "Insufficient account balance". | Error (PERMANENT REJECTION, account-scope) | "Check your account balance and recharge in a timely manner." | `/tmp/cn-docs/mimo-errcode.txt` |
| `403` | **Forbidden Access** — "The service is currently not available in the current region, **or the API Key has been restricted by risk control**." | Error (PERMANENT REJECTION, account/network-scope) | "Create a new API Key and pay attention to the security of input content." Two causes — a geo restriction and a risk-control restriction — with a single remedy, and the docs explicitly tell the caller to create a **new** key rather than fix the old one. | `/tmp/cn-docs/mimo-errcode.txt` |
| `404` | **Not Found** — "The requested endpoint or model does not support image input capability." | Error (PERMANENT REJECTION, model-scope) | "Verify that the model / endpoint being used supports image input capability." A `404` used for a **capability** mismatch rather than a missing route — a caller will mis-file this as a routing error. | `/tmp/cn-docs/mimo-errcode.txt` |
| `421` | **Content Filter** — "Content moderation and blocking". | Error (PERMANENT REJECTION, policy-scope) | "Avoid entering unsafe or sensitive content." `421` (Misdirected Request) used as a moderation status — unique in this provider set, and a status-only classifier keyed on the usual 4xx set will not have a row for it. | `/tmp/cn-docs/mimo-errcode.txt` |
| `429` | **Too Many Requests** — "Requests are too frequent, or the quota of Token Plan has been exhausted". | Error (TRANSIENT OVERLOAD on the frequency branch; PERMANENT until the Token Plan quota window rolls on the quota branch) | "Implement **exponential backoff and retry logic**, or reduce the request frequency"; "Upgrade the Token Plan package or switch to pay-as-you-go API." MiMo is the only provider in this set whose own docs name *exponential backoff* as the remedy. | `/tmp/cn-docs/mimo-errcode.txt` |
| `500` | **Server Error** — "Our server encounters an issue". | Error (TRANSIENT OVERLOAD) | "Please try again later, or contact us for resolution." | `/tmp/cn-docs/mimo-errcode.txt` |
| `503` | **Server Overloaded** — "The server is overloaded due to high traffic". | Error (TRANSIENT OVERLOAD — bench it) | "Please try again later." | `/tmp/cn-docs/mimo-errcode.txt` |

## Observed live

| Status | Body | Meaning | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"error":{"message":"Invalid API Key","param":"Please provide valid API Key","code":"401","type":"invalid_key"}}` (header `Server: MiFE/3.4.29`) | No key on `GET /models` and `POST /chat/completions` at `https://api.xiaomimimo.com/v1`. | Supply the key. Note `code` is the **HTTP status as a string** (`"401"`), `param` carries a second instruction ("Please provide valid API Key"), and `type` is `invalid_key` — a bridge keyed only on `type` will handle it, but one keyed on `code` sees a status, not a slug. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| (none for unknown paths) | An unknown path was not probed. | — | — | — |

## Not established

- **Any status beyond 400/401/402/403/404/421/429/500/503.** Checked: the whole of `/tmp/cn-docs/mimo-errcode.txt` — the table has exactly nine rows.
- **The behaviour of an unknown path** (no `404`-for-routing sample; the documented `404` is the capability case). Checked: the probes (no unknown-path probe was run for this host).
- **Whether a `429`/`503` carries `Retry-After` or rate-limit headers.** Not documented; the observed 401 carried only `Server: MiFE/3.4.29`. Checked: `/tmp/cn-docs/mimo-errcode.txt`, `/tmp/cn-docs/mimo-ratelimit.txt`, the probes.
- **The verbatim English text of a rate-limit or balance error** (only the 401 body is observed; the rest are described in the table's cause column without message strings). Checked: `/tmp/cn-docs/mimo-errcode.txt` and the probes.
- **Whether the numeric `code` field ever holds a slug** (only `"401"` was observed). Checked: the probe.
- **Whether the Token Plan hosts return the same catalogue.** Checked: only `api.xiaomimimo.com` was probed.
- **Whether the ASR/TTS paths share the same nine statuses.** The catalogue is generic ("common error codes and solutions when using API calls to the MiMo model"). Checked: `/tmp/cn-docs/mimo-errcode.txt`.