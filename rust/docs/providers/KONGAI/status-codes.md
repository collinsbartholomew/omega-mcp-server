# KONGAI — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Kong AI Gateway is **self-hosted software with no fixed URL** — the operator runs
their own proxy host — so there is no provider-operated status-code table to
quote. Instead, this folder documents the statuses Kong AI Gateway **documents
itself**, which fall into four groups:

1. **Statuses Kong's own rate limiter emits** — a verbatim `429` body is published.
2. **Statuses Kong's load balancer emits** — a documented `500` when all targets
   are unhealthy, and configurable failover on named statuses.
3. **Statuses Kong's proxy layer emits** — the Nginx-derived `413`, plus Kong's
   configured `X-Kong-*` response headers that *report* the upstream status.
4. **Statuses that arrive from upstream providers** — pass-through, with Kong's
   `X-Kong-Upstream-Status` header exposing them.

TRANSIENT OVERLOAD (bench it): `429` from the AI Rate Limiting Advanced policy
(explicitly carrying `Retry-After` and `X-AI-RateLimit-Retry-After`), plus the
statuses the operator lists in `config.balancer.failover_criteria` — by default
`error` and `timeout`, and configurable to include `http_429` and `http_500` as
documented examples. Whether a `429` is transient here is an *operator* decision:
Kong will fail over on `http_429` if the operator configures it.

PERMANENT REJECTION (refuse it): everything else the operator does not list in
`failover_criteria`. Because the list is operator-controlled, the same upstream
`429` can be a hard rejection on one deployment and a failover trigger on
another — which is the single most important routing fact about this provider.
A `403` from an auth policy, and a `400` from a guardrail policy, are
Kong-generated rejections that never reach an upstream.

There is no chat-surface status catalogue published by Kong, because the chat
statuses *are* the upstream provider's. Kong's job here is to report them
(`X-Kong-Upstream-Status`) and to decide whether to retry.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | OK — generation complete, proxied from an upstream model target. In passthrough mode "Request and response bodies reach their destination byte-for-byte." | Info | — | `https://developer.konghq.com/ai-gateway/passthrough.md` (fetched 2026-12-14; "What is passthrough?") · `/ai-gateway/get-started.md` ("Validate") |
| `200` (AI Semantic Cache hit) | A cache hit returns without calling the upstream; `time_per_token` and `llm_latency` are **omitted** from the log entry in that case, and `ai.proxy.cache.cache_status` is `Hit`. | Info | A cached response looks like a success but carries no latency metrics; a bench that measures TPS on a warm cache measures the cache, not the model. | `https://developer.konghq.com/ai-gateway/ai-audit-log-reference.md` (fetched 2026-12-14; "AI Semantic Cache logs": the note) |
| `400` | Bad Request — Kong-generated when the request is malformed, and the documented status for several AI Policy rejections. The AI Rate Limiting Advanced page lists `http_429` and `http_500` as the examples of failover criteria, implying `400` is not in the default set. | Error (PERMANENT REJECTION unless the operator adds it to `failover_criteria`) | Read the body; on the OpenAI-compatible route this is normally the upstream's own `400`. | `https://developer.konghq.com/ai-gateway/load-balancing.md` (fetched 2026-12-14; `failover_criteria`: "Specifies which types of failures (e.g., `http_429`, `http_500`) should trigger a failover") |
| `413` | Request Entity Too Large — emitted by Kong's proxy layer. "Defines the maximum request body size allowed by requests proxied by Kong, specified in the `Content-Length` request header. If a request exceeds this limit, Kong will respond with a 413 (Request Entity Too Large). Setting this value to `0` disables checking the request body size." The default is `0` — **no limit by default**. | Error (PERMANENT REJECTION, operator-configured) | Reduce the body, or check the operator's `nginx_http_client_max_body_size` and `nginx_proxy_client_max_body_size` settings. A deployment that never sets these never returns `413`. | `https://developer.konghq.com/ai-gateway/configuration.md` (fetched 2026-12-14; `nginx_http_client_max_body_size`, default `0`) |
| `429` | Too Many Requests — from the AI Rate Limiting Advanced Policy: "If any of the limits are reached, the AI Rate Limiting Advanced Policy returns an `HTTP/1.1 429` status code to the client with the following JSON body: `{ "message": "API rate limit exceeded for provider azure, cohere" }`". | Error (TRANSIENT OVERLOAD — bench it, but against an operator-configured window) | Read `Retry-After` and the `X-AI-RateLimit-*` headers; the body names the provider(s) that were exhausted. | `https://developer.konghq.com/ai-gateway/policies/ai-rate-limiting-advanced.md` (fetched 2026-12-14; "Headers sent to the client") |
| `500` | Internal Server Error — two documented Kong-generated causes. (a) Load balancer: "If all targets become unhealthy simultaneously, requests fail with `HTTP 500`." (b) The general Kong semaphore failure mode: a datastore semaphore timeout "will generally result in the associated proxy or Admin API request failing with an HTTP 500 status code." | Error (TRANSIENT OVERLOAD in case (a); PERMANENT in case (b)) | In case (a), retry — the balancer will reconsider targets after `fail_timeout`. In case (b), the datastore is the problem, not the models. | `https://developer.konghq.com/ai-gateway/load-balancing.md` (fetched 2026-12-14; "Health check and circuit breaker") · `/ai-gateway/configuration.md` (`pg_semaphore_timeout` default `60000`) |
| `502` / `503` / `504` (from upstream) | Not emitted by Kong by name; Kong forwards the upstream status and exposes it as the `X-Kong-Upstream-Status` response header — "The HTTP status code returned by the upstream service. This is particularly useful for clients to distinguish upstream statuses if the response is rewritten by a plugin." | Error (TRANSIENT OVERLOAD if the operator lists them in `failover_criteria`; otherwise PERMANENT) | Read `X-Kong-Upstream-Status` to see what the provider actually said. Whether to retry is `failover_criteria`, not the code. | `https://developer.konghq.com/ai-gateway/configuration.md` (fetched 2026-12-14; `headers`: `X-Kong-Upstream-Status`) · `/ai-gateway/load-balancing.md` (`failover_criteria`) |
| `timeout` (not an HTTP status) | A failover class, not a status: "A `timeout` indicates that any of those stages exceeded the allowed time", where the stages are connect, forward, and read-response-header, each with its own `connect_timeout`, `read_timeout` and `write_timeout`. `error` is the sibling class: "a failure occurred while connecting to the server, forwarding the request, or reading the response header." Both are in the default `failover_criteria` set. | Warning/Error (TRANSIENT OVERLOAD — retried by default) | A timeout produces a failover by default, so a slow target costs a retry rather than a client error — unless all targets are slow, in which case the client gets `500`. | `https://developer.konghq.com/ai-gateway/load-balancing.md` (fetched 2026-12-14; "Retry and fallback configuration") |
| `403` from an auth policy | Kong-generated, before any upstream call: the AI Model's auth and ACL policies ("Your key can't use this model" is not Kong's phrasing; Kong's documented equivalents are AI Consumer authentication, identity and access control lists). | Error (PERMANENT REJECTION) | Fix the consumer credential or the consumer-group ACL; no retry and no upstream call occurred. | `https://developer.konghq.com/ai-gateway/passthrough.md` (fetched 2026-12-14; "What is passthrough?" lists "AI Consumer authentication, identity, and access control lists") · `/ai-gateway/entities/ai-agent/` and `/ai-gateway/ai-audit-log-reference.md` (`ai.mcp.audit[].action` = `deny`) |
| `400`/`429` from a guardrail policy | Kong-generated when a guardrail blocks the request or the response. The logs distinguish `input_block_reason` / `output_block_reason`, `block_source`, and `block_direction` (`AI_GUARDRAIL_BLOCK_INPUT` / `AI_GUARDRAIL_BLOCK_OUTPUT`). | Error (PERMANENT REJECTION — a policy verdict, not a limit) | Read the block reason; a blocked request never reached the model. Note "This object is populated even when the Policy has `config.continue_on_detection` set to `true`, in which case the request or response isn't blocked" — so a populated `ai.proxy.guardrail_triggered` does not by itself mean a rejection. | `https://developer.konghq.com/ai-gateway/ai-audit-log-reference.md` (fetched 2026-12-14; "AI Prompt Guard, AI Semantic Prompt Guard, and AI Semantic Response Guard logs" and the shared `ai.proxy.guardrail_triggered` description) |

## Not established

- **Any Kong-authored status-code table for the inference path.** Kong publishes statuses only in the context of specific features (rate limiting, load balancing, passthrough, body size). No page enumerates the codes the proxy can return. Checked: `https://developer.konghq.com/ai-gateway/streaming.md`, `/ai-gateway/get-started.md`, `/ai-gateway/configuration.md`, `/ai-gateway/load-balancing.md`, `/ai-gateway/passthrough.md`, `/ai-gateway/ai-audit-log-reference.md`, `/ai-gateway/policies/ai-rate-limiting-advanced.md` (all fetched 2026-12-14).
- **A verbatim Kong error envelope for `400`/`403`/`404`/`500` on the inference path.** The only verbatim Kong error body published anywhere is the rate limiter's `{"message": "API rate limit exceeded for provider azure, cohere"}`. Kong's own generic error templates are configurable (`error_template_json`, `error_template_plain`, `error_template_html`, `error_template_xml` — "The template may contain up to two `%s` placeholders. The first one will expand to the error message. The second one will expand to the request ID"), so the shape is deployment-specific and cannot be quoted. Checked: `/ai-gateway/configuration.md` (`error_template_*` parameters).
- **`401` on the inference path.** Authentication of AI Consumers is documented (policies, ACLs, MCP audit `deny`), but the status it returns is not published. Checked: `/ai-gateway/passthrough.md`, `/ai-gateway/ai-audit-log-reference.md`.
- **`404` on the inference path.** Route matching is documented (`config.route.paths` combined with the capability path), but the status for an unmatched path is not. Checked: `/ai-gateway/get-started.md` (`config.route.paths`, `capabilities`).
- **Whether the upstream `429` is failover-eligible by default.** Not stated. The docs say the default `failover_criteria` set is `error` and `timeout`, and give `http_429`/`http_500` as the *examples* of what an operator can add. Checked: `/ai-gateway/load-balancing.md` ("Retry and fallback configuration").
- **The status the `ai-proxy-advanced` plugin returns for an upstream refusal on a `POST`.** The docs say "A request with a non-idempotent method like `POST` is retried only if `non_idempotent` is in this list", implying `non_idempotent` is a distinct criterion, but no page enumerates its values. Checked: `/ai-gateway/load-balancing.md` (`failover_criteria`).
- **Any status emitted during a stream.** The streaming page documents that a stream carries SSE chunks and a terminal `[DONE]`, and that `usage` appears in the final frame, but no in-stream error status is documented. Checked: `/ai-gateway/streaming.md` (fetched 2026-12-14).
- **Anything behind the operator's own proxy host.** Kong AI Gateway has no fixed URL, so no dated probe of any status code is possible from here; `rust/configs/providers.100.md` records `self-hosted gateway; no fixed URL — operator's own proxy host. Route shape per Kong AI Gateway docs.` and `rust/docs/providers/KONGAI/README.md` records the method as "first-party documentation". Checked: `rust/docs/providers/KONGAI/README.md` (Verification date 2026-12-13) and `rust/configs/providers.100.md` (KONGAI row).