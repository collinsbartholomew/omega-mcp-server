# Omega Bridge — Behavioural Contract (Rust port)

This file is the normative requirement for `rust/crates/omega-bridge`.
It is derived from the operator's standing instructions (see `TOTAL-PROMPTS.MD`),
NOT from the Go implementation. The Go tree is explicitly not a reference: it
carries wrong implementations. Where this contract is silent, the answer is
"make it internally correct and self-consistent, then document the decision".

---

## 1. Routes (all nine, all mandatory)

| Path | Method(s) | Notes |
|---|---|---|
| `/v1/models` | GET | lists every currently-served model id |
| `/v1/chat/completions` | POST | OpenAI chat surface |
| `/v1/responses` | POST | OpenAI Responses surface |
| `/responses` | POST | alias of the above |
| `/v1/messages` | POST | Anthropic messages surface |
| `/v1beta/models` | GET | Gemini model list |
| `/v1beta/models/{model}:generateContent` | GET + POST | Gemini generate; the `:generateContent` suffix is part of the path, and `{model}` may itself contain slashes |
| `/healthz` | GET | liveness |
| `/health` | GET | health with the model count |

Anything else answers the 404 envelope below **before** authentication.

## 2. Error envelopes (exact shapes)

- Unknown path — status 404, body:
  `{"error":"unknown path <path>","routes":["/v1/models","/v1/chat/completions","/v1/responses","/responses","/v1/messages","/v1beta/models","/v1beta/models/{model}:generateContent","/healthz","/health"]}`
  Evaluated before auth, so no credential is needed to receive it.
- Wrong method on a POST-only surface — status 405, body
  `{"error":"POST required"}` plus header `Allow: POST`.
  The Responses surface answers with the Responses error envelope
  `{"error":{"message":"POST required","type":"invalid_request_error","param":null,"code":"method_not_allowed"}}`.
- Oversized body — over 32 MiB, status 413,
  `{"error":"request body too large"}` on every surface.
- Upstream answered but the body was empty/unusable — the bridge owns the
  error, it does not pass an empty success through.
- Health — status 200, `{"status":"ok","models":<count>}`.
- Model the bridge has served before but is not serving right now — status 503
  (retryable) and the body says so explicitly:
  `model <id> is known but not being served right now (last served <duration> ago); it will return when the account recovers`
- Model the bridge has never served — status 404 with the closest served ids.
- Fully-benched model — status 503 whose message names the *real* reason, per
  section 4, never a bare `{"error":"no eligible account"}`.

## 3. Authentication

Accepted credential sources:
- `Authorization: Bearer <token>`
- `x-goog-api-key: <token>`
- `x-api-key: <token>`
- `?key=<token>` query parameter, **only** on Gemini (`/v1beta/*`) paths, because
  that surface's contract requires it.

A token must never reach a URL query string on any other surface: query
strings land in logs, history and crash reports.

## 4. Rotation, bench, and stand-down

- An account that answers an overload status stands down for a **short bench**
  (15 s) and the rotation continues. A plain 500 benches the same short way and
  **never doubles** the rotation.
- **The bench is scoped to the (account, model) pair, never the whole account
  and never the whole provider.** Upstreams limit per model, so one model's
  limit leaves that account serving every other model, and every other account
  serving that model.
- A model that no account is currently benched for is **never** reported
  unavailable. Practically: before answering 503 for a model, the bridge must
  have found at least one account that wanted to try it and was blocked.
- The 503 message for a fully-benched model must name the real cause, the
  account, and the until-time, e.g.
  `nvidia/nemotron-3-ultra-550b-a55b: nvidia1 until 19:16:19 (provider limit); nvidia2 until 19:16:19 (provider limit)`.
- Rotation continues until the limits are exhausted; then the bridge benches and
  continues on the next account. It never silently fails: an overload on one
  account routes immediately to the next available account, and every such
  switch is logged.
- **A rate limit is a gate, and a throttled request is queued, not failed.** When
  every account answers a pair-scoped 429 that time clears, the request is held
  for the earliest gate — the provider's own `Retry-After` when it states one,
  `bridge.throttle_gate` otherwise (the operator's measurement: the gate opens
  in under five seconds) — and re-offered when it lifts. The hold is bounded
  three ways: `bridge.limit_queue` (the deadline), `bridge.limit_queue_capacity`
  (how many requests may wait at once; past it the rotation path answers at
  once, exactly as before) and `bridge.limit_queue_retries` (the re-offer bound,
  so a provider that keeps refusing cannot make the bridge burn unbounded
  calls). A gate longer than the deadline is never waited: its answer relays
  with the provider's own hint. **A hard block never queues** — a condition only
  the operator clears is not something a five-second wait fixes.
- Requests spread **evenly across the accounts of the same provider family**
  (all accounts of provider `nvidia1..nvidia5` share the load for that family).
  The bridge never routes a model to a different provider family to dodge a
  limit unless the model genuinely lives there.

## 5. Model identity and resolution

- The served id carries **exactly one family prefix**, and `model` keeps the
  full upstream id the provider accepts.
- The served id carries the upstream id **in full, nested when the upstream is
  nested**: a host that serves another provider's models produces a two-slash id
  (`nvidia/moonshotai/kimi-k3.1-pro`); a plain upstream id keeps one slash.
- Resolution runs **Go's two resolve passes** (AGENTS.md rule 13): it accepts
  the **full served id** and the **upstream's full provider id**. A client
  configured with the provider's own id (`moonshotai/kimi-k3.1-pro`,
  `stepfun-ai/step-5-preview`) reaches the same entry, and the `model` field
  sent upstream carries the provider's id in full, because that is what the
  provider accepts.
- A collapsed last segment (`kimi-k3.1-pro`) — stripping the upstream's own
  prefix, not merely the family prefix — is not an id anything emits and
  answers 404 with the served list.

## 6. Reject before calling upstream

Never burn a provider call on a request the bridge can reject itself:
malformed bodies, invalid conversations, unknown models, wrong method,
oversized bodies and bad credentials are answered before any upstream call.

## 7. Upstream truthfulness

A provider that answers with a different model than requested is annotated with
`omega_upstream_model` (the served id it actually answered with), logged, and
never passed off silently. The client's original `model` field is left as sent.

## 8. Roster

- The roster is the record of every model the bridge has served.
- `mergeRoster` unions the previous roster with the new catalogue; entries older
  than the roster TTL (24 h) are dropped.
- Each entry records when it was last seen, so the bridge can report
  "known but not served right now" for a benched model and
  "never served" (404) for anything else.

## 9. Warmup and deadlines

- Warmup reaches the provider with a cheap connection-first request, waits for
  it to succeed, then lets the real turn use the connection. Some models take a
  long time to answer, so the budget is generous (seconds-to-tens-of-seconds per
  account) and the wait is bounded.
- Warmups run **in parallel** across accounts, never serially.
- Non-streaming upstream calls carry an explicit total deadline.
- Request deadlines are enforced end to end: a child process or connection that
  outlives its deadline is killed, not left hanging.

## 10. Sanitizers

- Tool-call arguments must be rewritten to a valid JSON **object** string; any
  null, empty, or non-object value becomes `{}`. Object key order and integer
  precision are preserved exactly as received.
- Tool output is walked recursively, control characters stripped, and the total
  length capped with an explicit truncation marker.

## 11. Concurrency and robustness

- One connection = one worker, so one slow client cannot stall the others.
- Per-connection read and write deadlines; a bounded number of header lines and
  a bounded header line length.
- A panic in one connection's handler must not kill the listener
  (`catch_unwind` per connection).
- An accept error is logged and the loop continues; listener death is never
  silent.
- No lock is ever unwrapped in the request path; a poisoned lock degrades that
  request, it does not crash the daemon.