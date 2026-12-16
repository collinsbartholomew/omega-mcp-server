# Copilot Chat — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** GitHub Copilot Chat (`github.copilot-chat`) is a
proprietary VS Code extension with no open repository. As a dated observation, the
shipped `0.48.1` VSIX (published 2026-05-15, pulled 2026-12-13) was downloaded and
its `package.json` and `dist/extension.js` bundle read; rows below are codes and
enums extracted from that artifact plus the official docs. Because the bundle is
minified, symbol names are not recoverable and are therefore not claimed.

## Status codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| CAPI `rate_limited` | Generic CAPI rate-limit code → `failKind: "rateLimited"` | Error | Limit-class; the user message depends on `isAuto`/plan | `github.copilot-chat@0.48.1` `dist/extension.js` (error mapper, 2026-12-13) |
| CAPI `user_model_rate_limited` | Per-model rate limit → `rateLimited` | Error | Suggest switching model or Auto | same |
| CAPI `user_global_rate_limited` | Session/global rate limit → `rateLimited`; the message differs by plan (`free`/`individual`/`individual_pro` get an upgrade CTA) | Error | Wait for reset or upgrade | same |
| CAPI `user_weekly_rate_limited` | Weekly limit → `rateLimited`; when `retryAfter` is present the message carries an absolute local-date/time reset, else a relative wait | Error | Wait or switch to Auto | same |
| CAPI `integration_rate_limited` | Upstream integration throttled → `rateLimited` | Error | Wait | same |
| CAPI `model_overloaded` | Model/upstream overload → `rateLimited` | Error | Wait or switch to Auto | same |
| CAPI `agent_mode_limit_exceeded` | Agent-mode-specific limit → `rateLimited` | Error | Switch to ask mode | same |
| CAPI `quota_exceeded` | Quota exhausted → `failKind: "quotaExceeded"` | Error | Message is plan-specific (monthly chat quota / premium model quota) | same |
| CAPI `free_quota_exceeded` | Free-plan quota → `quotaExceeded`; the mapper rewrites the code to `quota_exceeded` before dispatch | Error | Same | same |
| CAPI `overage_limit_reached` | Additional-usage cap → `quotaExceeded`; the model is auto-switched to a plan-included one | Error | Configure additional spend or continue on the fallback model | same |
| CAPI `billing_not_configured` | Billing not set up → `quotaExceeded` | Error | Configure billing | same |
| CAPI `content_filter` | Responsible-AI filter → `failKind: "contentFilter"` (HTTP path) / `type: "promptFiltered"` (WebSocket path, `category: "prompt"`) | Error | Rephrase; prompt-side filtering is distinct from response-side | same |
| CAPI `not_found` | → `notFound` | Error | Model/endpoint missing | same |
| CAPI `bad_request` | HTTP path: `failKind: "unknown"` with `Request Failed: {code} {message}`; WebSocket path: `type: "badRequest"` | Error | Fix the request | same |
| CAPI `request_too_large` | → `failKind: "unknown"`, reason `Request Failed: {code} {message}` | Error | Shrink the request | same |
| CAPI `service_unavailable` | → `failKind: "serverError"`, reason `Request Failed: {code} {message}` | Error | Transient upstream | same |
| Any unmapped WebSocket code | → `type: "failed"`, reason `Request Failed: {code} {message \|\| "WebSocket server error"}` | Error | Read the reason | same |
| HTTP 402 (quota path) | On quota/overage/billing codes the client calls `resetCopilotToken(402)` (clearing the cached Copilot token and re-fetching it) before surfacing the error | Error | Expect one token refresh; the error still surfaces | same |
| Tool limit | Requests with more than `RC = 128` tools fail client-side validation unless the model supports tool search (`supportsToolSearch`): `Tool limit exceeded (n/128). Click "Configure Tools" in the chat input to disable X tools and retry.` | Error | Disable tools or use a tool-search-capable model; `github.copilot.chat.virtualTools.threshold` exposes 128 as a setting | same |
| Retry policy (config) | `chat.advanced.enableRetryNetworkErrors` default `true` and `chat.advanced.retryServerErrorStatusCodes` default `"500,502"` — the declared retry surface for network errors and server statuses | Info | Retries are limited to the listed statuses plus network errors | same |
| Response validation | `No messages provided`, `Invalid response token parameter` (`max_tokens < 1`), `Function names must match ^[a-zA-Z0-9_-]+$` — all prefixed `Prompt failed validation with the reason: {reason}. Please file an issue.` | Error | Fix the request shape | same |
| Cloud-agent session polling | Statuses `401`, `403`, `422` are treated as expected (not "unexpected") when checking whether cloud/coding agents are enabled; other non-200 statuses are reported as telemetry errors (`copilot.codingAgent.CCAIsEnabledUnexpectedStatus`, with `isRateLimited` for 429) | Info/Error | Polling code must not treat 401/403/422 as unexpected faults | same |
| Debug simulation | `chat.debug.simulateWebSocketResponse` (string, default `""`) forces a canned WebSocket response | Debug | Test hook | same |

## Not established

- **Raw HTTP status codes on the chat path** (e.g. whether the extension sees 429
  directly or only the CAPI code strings) — the bundle maps CAPI codes, and the
  Copilot gateway's own status contract is not published in the extension.
- **The full failKind enumeration** — the extract above covers every branch found
  in the mapper; other codes may exist in the un-inspected bundle.