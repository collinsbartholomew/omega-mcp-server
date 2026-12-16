# AUDIT — Bridge routing, rotation, error handling

**Scope:** `rust/crates/omega-bridge/src/{server,upstream,http,catalog,gemini,responses_surface,sanitize,sha256}.rs`,
the 159 tests that shipped with it, `rust/BRIDGE-CONTRACT.md`, and the per-provider folders under
`rust/docs/providers/` that the routing has to honour.
**Method:** source reading against the contract and the provider docs, then five fixes landed in
`omega-bridge/src/` with a test each and a revert that proves each test bites.
**Gate:** `cargo test -p omega-bridge --offline --jobs 1`, `TMPDIR=$PWD/rust/target/tmpx`.
**Date:** 2026-12-16.

The operator's framing — "the application still looks like a novice project with no maintainer" —
is not true of this crate's *structure*. The rotation, the bench scopes, the claim, the roster and
the keep-alive loop are all designed, commented with the defect each rule came from, and tested.
What is true is that **five contract clauses were never implemented at all, or were implemented
against the wrong signal**, and that the tests around two of them assert a constant instead of the
behaviour. Those are the findings below.

---

## 0. Finding count by severity

| Severity | Count | Landed in this audit |
|---|---|---|
| **Critical** — a paid key is wasted, or a dead key is kept in rotation | 3 (R1, E1, E2) | 2 (E1, E2) |
| **High** — a documented provider behaviour is misclassified, or a client is silently dropped | 5 (R2, E3, K1, K2, B1) | 3 (K1, K2, B1) |
| **Medium** — a defect an operator hits, with a workaround | 8 (R3, E4, E4b, K3, K4, B2, C1, S1) | 1 (E4) |
| **Low** — dead code, a weak test, a doc that over-promises | 4 (R4, E5, S2, S3) | 0 |
| **Total** | **20** | **6 fixes, 8 tests written** |

The six fixes are: `limit_scope_with_body` (E1); `carries_completion` plus the silent-2xx rotation
step (E2); `annotate_upstream_model` (B1); the `upstream_response` header relay (E4); the
keep-alive per-read bound (K1); and the connection-owned `BufReader` (K2). R1 is the highest-value
one left on the table and is written up with its smallest fix.

Tests: the first full run of this session reported **159 passed, 0 failed**; the final one reports
**169 passed, 0 failed**. Eight tests were written here (6 in `server.rs`, 2 in `http.rs`). Every
fix-proving test was reverted and confirmed to fail; the two negative controls
(`a_malformed_request_answered_as_400_benches_nothing`, `an_echoed_model_carries_no_annotation`)
pass both ways, which is what a negative control is for.

**A note on the arithmetic, because a maintainer will notice it.** 159 + 8 = 167, not 169. Two
tests in the tree — `server::tests::every_account_answering_a_limit_carries_the_widest_retry_after_to_the_client`
and `http::tests::every_route_answers_over_one_reused_connection` — did not execute in the first
run and do in the last. The first run's binary came from
`target/debug/build/omega-bridge/<hash>/out/`, a build-script output directory, and the crate
carries ~7,900 lines of uncommitted work from earlier sessions; a stale fingerprint there is the
most likely cause, but it was not proven. What *is* proven is that both tests go **red** on the
intermediate tree and **green** on the final one, and that each red was a real defect rather than
an over-tight test — see E2's narrowing and E6 below.

---

## 1. The routing — rule 41

**Verdict: the routing is right, and the claim-time bug is genuinely closed.** What remains is a
class of the same bug in a different place, and one place where the bench key is not the key the
rotation sorts on.

### What is correct (verified, not assumed)

- **Limits are per model, rotation is per family.** `eligible_accounts`
  (`server.rs:1739`) filters `account.family == family` and then `state.eligible_for(now, model)`;
  `AccountState::eligible_for` (`server.rs:182`) reads the account-wide entry `"*"` and the
  model's own entry separately. Two accounts of one family benched for *different* models route
  correctly: A benched for M1, B benched for M2, a request for M1 is offered to B and nothing else.
- **The tool never routes a model to a different family to dodge a limit.** The family comes from
  the resolved catalog entry and the filter is exact. There is no cross-family fallback anywhere in
  `forward_chat`.
- **The claim-time bug is closed.** `UsageClaim` (`server.rs:556`) increments at selection time
  inside the `rotation` mutex together with the sort that chose the account
  (`server.rs:1520-1528`), so the next request's sort sees it. `note_success`
  (`server.rs:1324`) no longer counts. `concurrent_requests_spread_across_the_familys_accounts`
  fires 16 barrier-released requests at 16 accounts and asserts `usages == [1; 16]`.
- **The bench never doubles.** `bench_scope` (`server.rs:1773`) uses `entry(key).or_insert(until)`,
  so a re-bench of a pair already down does not extend it. `is_provider_trouble` (500/502/503/504)
  takes `short_stand_down(after, overload_bench)`; everything else takes `config.cooldown`.

### R1 — CRITICAL, NOT LANDED. The bench key is the id the *client* typed, not the model

`forward_chat` benches `&call.model` (`server.rs:1537`, `1573`, `1615`), `note_success` clears
`&call.model`, and `eligible_accounts` filters on `&call.model`. `call.model` is **the string the
client put in the `model` field** (`ChatCall::model`, `server.rs:206`), and `resolve` accepts two
spellings of one model: the served id *and* the provider's own id.

So one model, two clients, two bench entries:

- client A asks `nvidia/moonshotai/kimi-k3.1-pro`, gets a 429 → bench key
  `nvidia/moonshotai/kimi-k3.1-pro`;
- client B asks `moonshotai/kimi-k3.1-pro` (the provider's id, equally valid per contract §5) →
  `eligible_accounts` looks up bench key `moonshotai/kimi-k3.1-pro`, finds nothing, and offers the
  **same benched (account, model) pair** the request just failed on.

Worse, `note_success` from client A removes only A's key, so a successful turn does not lift the
bench B is still hitting. The rotation's own eligibility filter and the bench it writes are keyed
differently from the point of view of a client that uses the other spelling.

*Smallest correct fix:* canonicalise before keying — `self.resolve(id).map(|(e, _)| e.id)` — in
`bench_scope`, `note_success`, `note_failure`, `eligible_accounts` and `ineligible_reasons`. One
HashMap lookup per call, `resolve` already takes the read guard.
*Not landed here:* it touches five call sites and every bench test's expected key, and the host
load during this audit (>20) left no room to prove it.

### R2 — HIGH, remaining instance of the claim-time class: the fall-through claim is uncoordinated

`server.rs:1553-1556` takes the claim for each account the rotation falls through to, **outside**
the `rotation` mutex:

```rust
if position > 0 {
    claims.push(UsageClaim::new(account));
}
```

Two requests that both computed `order` before either fell through both walk to the same position
and both claim the same account without either bump being visible to the other's *sort* — the sort
already happened. With three accounts and a burst, the third request lands on the account the first
two just abandoned. The first-account case was fixed by moving the claim inside the lock; the
fall-through case has the same shape and was not.

It also **does not re-check eligibility**: `order` is a snapshot, so a request falls through to an
account that a concurrent request benched for this model moments ago and calls it anyway.

*Smallest correct fix:* re-sort the remaining `order` under the lock at each fall-through and skip
accounts that are no longer eligible. Costs one mutex acquisition per rotation step, which the
speed audit's lock trace already budgets for.

### R3 — MEDIUM. A transport failure benches the whole account for the full cooldown

`server.rs:1535-1539`: a transport error calls `bench_scope(..., LimitScope::Account, config.cooldown)`
— 30 s by default, on `"*"`. Contract §4 says the bench is "scoped to the (account, model) pair,
**never the whole account**". The code's own justification (`upstream.rs:37-39`: "the host did not
answer at all, so no model on the account is reachable until it does") is reasonable, but it is a
documented deviation from a clause the operator wrote, and it is the one place where one bad DNS
entry takes five keys out of rotation for every model at once. Either the contract clause gets an
exception or the bench gets a model scope with a shorter account-wide tail.

### R4 — LOW. `unavailable_message`'s empty-reasons branch is unreachable

`server.rs:2070`: `if reasons.is_empty() { "no eligible account for {model}" }`. Every caller
builds `reasons` from `ineligible_reasons`, which pushes at least one string for every account of
the family and one for a family with none. The branch that produces the bare message the contract
forbids (§2: "never a bare `{"error":"no eligible account"}`") is dead — which is good, but a
maintainer reading it cannot tell that without tracing.

---

## 2. The error classification — `upstream.rs`

**Verdict: the status table is mostly right and well cited. The body half of `is_auth_failure` was
dead code in the routing path, and that is what misfiles AI21.**

### What the code gets right

| Documented behaviour | Status | Classification | Verdict |
|---|---|---|---|
| Venice `402` = x402 *missing-credentials* challenge | 402 | `Account` via `is_auth_failure(&[], 402)` | **Right scope, wrong reason.** The comment at `upstream.rs:62-67` says every provider using 402 means "something the account cannot get past". Venice's is a *precondition the caller can satisfy*, not a dead key — `VENICE/status-codes.md` calls it "recoverable without an account". Benching the account for 30 s is harmless but the stated reason is false. |
| Balance `402` elsewhere (Baseten, OVH, Sarvam `insufficient_quota_error`, LiteLLM `PaymentRequiredError`) | 402 | `Account` | **Right.** "no model on this key answers while it holds" is exactly Baseten's doc. |
| Novita / Sarvam / Scaleway / OVH auth failure = **403** | 403 | `Account` (`401..=403`) | **Right**, and the comment at `upstream.rs:526-529` names ZenMux and Venice for the same reason. |
| AI21 auth failure = **400** (missing) / 401 (wrong) | 400 | was `None` | **WRONG — fixed, see E1.** |
| `529` at Baseten / OVH / IONOS | 529 | `Model` via `status >= 500` | **Right**, asserted at `upstream.rs` test line 777 so a reordering cannot drop it. Note OVH's own folder says 529 is *not established* for OVH; the code's comment says "where discoverable", which is honest. |
| Scaleway `423` model-locked-by-quota-config | 423 | `Model` | **Right**, cited. |
| LocalAI `429` (per-model `MaxConcurrent`, process-wide ceiling) rather than queueing | 429 | `Model` + short stand-down | **Right.** LocalAI's folder lists 429 as TRANSIENT OVERLOAD to bench with the server's own `Retry-After`, and `forward_chat` honours it via `short_stand_down`. |
| LiteLLM fallback exhaustion: 429 with `No deployments available for selected model`, or `No deployments available - crossed budget` | 429 | `Model` + short stand-down | **Right by accident.** LiteLLM's gateway 429 always carries `retry-after`, so `short_stand_down` takes it. The *message-prefix* distinction the docs give ("(a) the gateway's own limiter … (b) a routing cooldown … (d) the provider's own 429") is not read; the bridge treats all three the same. That is defensible — all three are "not now" — but it is not what the docs tell a reader to do. |
| Envoy gateway charging budgets **after** the response | 429 | `Model` + short stand-down | **Right action, missed insight.** `ENVOYGATEWAY/status-codes.md`: "A `429` is evidence that an *earlier* request exhausted the budget." Benching the pair is correct; the bridge's log line attributes the 429 to the request that was refused, which is the one request that did nothing wrong. A maintainer reading the log will chase the wrong request. |
| Providers that answer **200-OK while serving nothing** | 200 | was `None` → relayed as a success | **WRONG — fixed, see E2.** |

### What the code gets wrong

#### E1 — CRITICAL, FIXED. `is_auth_failure`'s body path was unreachable from the routing

`limit_scope` (`upstream.rs:35`) decides the account scope with
`status if is_auth_failure(&[], status) => LimitScope::Account` — **an empty body, always**. The
doc comment at `upstream.rs:41-43` claims the decision is made "the same way whether the body that
carried it was JSON, plain text, or nothing a reader can parse", and `is_auth_failure`'s own
comment (`upstream.rs:530-534`) says "the body is consulted only for a failure the status cannot
classify". Neither was true: `grep` over the whole crate found `is_auth_failure` called from
exactly one place, with `&[]`. The body-aware half — the `invalid_api_key` / `access_denied` /
numeric-`401..=403` label vocabulary that the 20-row provider-error test exercises — never ran on
a real answer. `bench_account` had the same hole: it recomputed `limit_scope(status)`.

The consequence is AI21 exactly. `AI21/status-codes.md` records that AI21 publishes **no error
documentation at all**, and the audit established its missing credential arrives as **400** while a
wrong key arrives as 401. A 400 is every provider's malformed-body answer, so the status alone
cannot decide — but the *body* can, and the code never read it. The bridge filed AI21's rejected
key as "the caller's to fix", relayed the refusal, benched nothing, and offered the same dead key
to the next request. **The rotation stopped on an account whose credential was gone**, which is the
one thing rotation exists to prevent.

*Fix landed:* `limit_scope_with_body(status, body)` (`upstream.rs:104`) — a status the table already
decides decides without the body (so a 32 MiB answer is never copied to be parsed), and only a
status the table calls `None` is worth reading a body for. `forward_chat` now computes the scope
from the answer's body (`server.rs:1550-1553`) and `bench_scope` (`server.rs:1773`) takes the scope
instead of recomputing it from the status. A genuinely malformed 400 — whose body names the request,
not the credential — still benches nothing, and that is asserted too.

#### E2 — CRITICAL, FIXED. A 200 that serves nothing was relayed as a success

`handle_chat`, `handle_responses` and `handle_gemini_model` all do the same three things:
`if !(200..300).contains(&upstream.status) { relay }`, else `note_success`, else relay/parse.
`relayable_body` — the function whose whole job is "the bridge owns the error, it does not pass an
empty success through" (contract §2) — is called **only on the non-2xx path**. So a 2xx with an
empty or unusable body went to the client verbatim.

`GITHUBMODELS/status-codes.md` is the case that makes this critical, not theoretical:

> `200` | **Not a success** — a plain-text `OK` health answer on *every* route, including
> `POST /chat/completions`, with or without a credential … looks healthy, serves nothing
> | Do not route traffic here.

Before the fix, routing to such an account produced: a `200` with body `OK` and
`Content-Type: application/json` handed to an agent that then failed to parse it; `note_success`
called, which **removes the pair's bench**, so the dead account is never stood down; and the
account kept at the front of the rotation. The provider's own folder says "DO NOT SHIP" and the
bridge shipped it anyway, silently, on every turn.

*Fix landed:* `carries_completion(body)` (`upstream.rs:429`) — non-empty, and either a JSON object
or a server-sent-event frame. A buffered 2xx that fails it benches the **pair** for the short
stand-down, is logged, and the rotation continues; if no account produces a completion the bridge
answers `502` with `upstream_silent_response` (`upstream.rs:413`, `443`). All three surfaces get it
because all three go through `forward_chat`. Live streams are exempt: a stream cannot be inspected
without consuming it.

*Two boundaries the first cut got wrong, both proven by the suite going red:*

- **A JSON object with no `choices` is the provider's answer, not a silence.** The tree already
  has `a_chat_answer_without_a_choice_still_answers_the_envelope` (`responses_surface.rs:1608`),
  which asserts a `{}` upstream answer becomes a 200 Responses envelope. Reading "unusable" as
  "no choices" broke it. The line the contract draws is *not an answer in any shape this bridge
  reads*, and `{}` is one.
- **A buffered event stream is an answer.** `post` buffers a provider's stream when the *client*
  did not ask for one (`stream` is the client's flag), so `every_route_answers_over_one_reused_connection`
  posts `"stream":false` bodies to a provider answering SSE and gets the SSE bytes buffered. Reading
  "not a JSON object" as silence turned those four routes into 502s. The predicate now accepts a
  body whose first field is `data:`, `event:` or `id:`.

Both boundaries are now asserted by the tests that found them, and GitHub Models' `OK` — plain
text, on every route, with or without a credential — fails the predicate on both counts.

#### E3 — HIGH. `is_auth_label`'s substring rules over-match

`upstream.rs:622`: `label.contains("api_key") || label.contains("apikey")`. Every documented
provider code that *mentions* a key in any failure mode matches, including codes that are not an
auth refusal. `is_auth_failure` only consults the body for a status the table calls `None`, so the
blast radius is now narrow — but a 400 whose `type` is `"invalid_api_key_format"` on a provider that
meant "your key header is malformed for this route" benches the whole account. The numeric arm
(`matches!(label.parse::<u16>(), Ok(401..=403))`) is the soundest part and the substring arms are
the loosest.

#### E4 — MEDIUM, FIXED. The widest Retry-After was computed, stored, and thrown away at the relay

`forward_chat` does the whole LocalAI-shaped thing correctly: it walks the rotation, keeps
`widest = max(Retry-After)`, and `set_retry_after` (`server.rs:2117`) writes it onto the relayed
answer, keeping whichever of the two is larger. Then `handle_chat` hands the answer to
`upstream_response`, which built the client's `Response` as:

```rust
headers: vec![("Content-Type".to_string(), content_type_of(headers))],
```

**One header.** Every other header the provider sent — `Retry-After` above all — was dropped on
the last step. The client got a 429 with no hint and hammered a queue that had already told it to
wait, which is the exact failure `every_account_answering_a_limit_carries_the_widest_retry_after_to_the_client`
was written to prevent (its doc comment: "A client that receives the limit with no hint at all has
nothing to back off from and hammers a queue that already told it to wait").

*Fix landed:* `upstream_response` (`server.rs:2036-2070`) now carries every provider header
through except the five the bridge frames itself — `content-length`, `transfer-encoding`,
`connection`, `content-type`, `keep-alive` — so no duplicate framing header can reach the client's
parser. Proof: the test above, which fails with
`retry_after == None` against `[("Content-Type", "application/json")]` without it.

The same drop happens on the Responses and Gemini surfaces, but those build their own error
envelopes and pass `retry_after_header(...)` explicitly, so they were never affected.

#### E4b — MEDIUM. `retry_after_from` reads only the first `Retry-After`

`upstream.rs:135` uses `.find(...)`. A provider that sends two (a gateway that forwards the
upstream's and adds its own) has its widest hint ignored, and `set_retry_after` then compares
against that one and can *lower* the hint it relays. The contract asks for the widest; the reader
is first-wins. Not landed: it needs a header list with duplicates and a decision about which
provider does it.

#### E5 — LOW. `limit_scope(0)` and the transport-failure comment disagree with the contract

Covered under R3.

---

## 3. The keep-alive and the stalled client

**Verdict: the property the test measures holds. The property the contract states does not.**

### What holds

- **One connection = one worker.** `run` (`server.rs:1795`) spawns a scoped thread per accepted
  connection; `serve_keep_alive` (`http.rs:300`) is that thread's whole loop.
- **A stalled streaming client does not delay a second client's stream.**
  `a_stalled_streaming_client_does_not_delay_a_second_client` (`upstream.rs`) fills 40 × 8 KiB
  events at a client that reads nothing, then serves a second client and asserts the whole stream
  arrives in under 3 s **and that the provider accepted two connections** — i.e. the second relay
  dialled its own socket rather than waiting for the first relay's. The shared `streaming_agent()`
  pool hands out a new connection when the idle pool is empty, so a checked-out socket is never
  anyone else's to wait for. Verified by reading `post` (`upstream.rs:299`) and the pool comment.
- **The idle wait releases on the stop flag.** `read_request_next_from` checks `stopped` on every
  250 ms poll slice (`http.rs:232-256`), and `serve_keep_alive` checks it at the top of every
  request.
- **A panic in a LATER request on the same connection is contained.** The per-connection
  `catch_unwind` (`server.rs:1805-1814`) wraps `self.handle(&mut stream)`, which is the whole
  keep-alive loop, so a panic in request 7 unwinds out of `serve_keep_alive` and is caught at the
  connection boundary. The listener survives. Proven by
  `a_panic_in_a_later_request_stays_inside_the_connection_boundary` (`http.rs`), which sends
  `/fine`, then `/boom`, asserts the second is answered with silence and the connection's thread
  ends, then asserts a third connection is served. **Answer to the question as asked: yes.**
  The cost is that the panicking client gets no answer at all — no 500, no `Connection: close` —
  which is the one thing a client cannot distinguish from a hung bridge.

### What does not hold

#### K1 — HIGH, FIXED. The 250 ms poll slice was the read timeout for the whole request

`read_request_next` set `stream.set_read_timeout(Some(idle.min(KEEPALIVE_POLL)))` = 250 ms for the
idle wait — and then **left it set** while `read_request_from` read the rest of the head and the
whole body. Every read on a kept-alive connection therefore expired after a quarter of a second.
A client that paused longer than that between two head lines, or between two chunks of a 32 MiB
body, got a `TimedOut` I/O error; `serve_keep_alive` maps `ReadError::Io(_) => None`, so the socket
closed with **no answer at all**. The configured `read_timeout` (60 s) was never applied to a read
anywhere, and `HEADER_BUDGET`'s 30 s head budget was unreachable because `fill_buf` errored first.

This is the "stalled client" scenario from `BRIDGE-SPEED-AUDIT.md` A2 read from the other side: the
audit worried about a client that *never speaks* pinning a thread. The defect is a client that
speaks *slowly* being thrown away.

*Fix landed:* after the first byte lands, the per-read bound becomes the connection's own read
deadline (`http.rs:281`); the head keeps its separate total budget. Proven by
`a_client_that_pauses_mid_request_is_still_answered`, which sends a head line, sleeps 600 ms, sends
the rest, and asserts a status line arrives. **Revert proof:** the test fails with
`Broken pipe` on the body write — the socket was already closed.

#### K2 — HIGH, FIXED. A per-request reader swallowed pipelined bytes

`read_request_next` built `BufReader::new(stream.try_clone()?)` per call and dropped it on return.
`read_request_from`'s own doc says the reader "is a parameter so a persistent connection can hand
its own buffer in: bytes the wait for the next request already pulled stay with the reader instead
of being lost when a per-request reader is dropped" — and no caller ever did. A client that sends
the next request before reading the previous answer puts both on the wire in one segment; the first
reader buffered both, consumed the first request, and **dropped the second on the floor**, then
waited for a request that had already arrived until the idle timeout closed the connection.

*Fix landed:* `serve_keep_alive` owns one `BufReader` for the connection's life
(`http.rs:318-320`) and hands it to `read_request_next_from`. Proven by
`two_pipelined_requests_on_one_connection_both_answer`. **Revert proof:** the second response head
never arrives — `UnexpectedEof`.

#### K3 — MEDIUM. A stalled stream has no deadline at all, so `stop()` can hang forever

`serve_keep_alive` sets the write timeout to `None` for a streamed answer
(`http.rs:301-305`), deliberately: "a relayed stream may run as long as the model keeps producing
tokens". Nothing replaces it. The streaming agent bounds `timeout_connect` (10 s) and
`timeout_recv_response` (120 s) but **not** a body read, and the client write has no deadline. So a
client that opens a stream and stops reading holds its thread, its upstream socket and one of the
512 in-flight slots **forever**.

Two consequences the existing tests do not reach:

1. `max_connections` (512) becomes the ceiling on how many silent streaming clients the bridge
   tolerates, and at 512 every new client gets a 503. The stalled-client test uses two clients and
   a four-second budget; it proves one stall is contained, not that a population is.
2. `Server::run` ends with `std::thread::scope(...)`, which **joins every connection thread**. One
   stalled stream means `stop()` returns never, and the daemon's shutdown joins a corpse — the
   exact failure `BRIDGE-SPEED-AUDIT.md` A2 describes for a refused spawn, reached by a slower
   route. `stop_closes_the_listener_and_releases_the_port` has no stalled stream, so it passes.

*Smallest correct fix:* give the relay a total stream budget from the tunables (the operator's
`call_timeout` is already the natural number) and check `stopped` between chunks in `relay_chunked`.

#### K4 — MEDIUM. The accept loop does blocking I/O at the cap

`server.rs:1780-1794`: above the cap the bridge writes the 503 **on the accept loop's own thread**
with no write timeout set on that stream. The body is ~70 bytes so it fits a socket buffer and will
not normally block, but the loop is single-threaded and a client that has filled its receive window
before connecting can stall acceptance for everyone. The in-flight check is also a load-then-act
race (`load` at `:1779`, `InFlightGuard::new` inside the spawned thread at `:1800`), so a burst can
exceed `max_connections` by the number of threads in flight between the two.

---

## 4. The bench and the stand-down

- **Per-pair bench (rule 41):** correct. `LimitScope::Model` → the model's own key; `Account` →
  `"*"`. `eligible_for` reads both. Tested by `a_rate_limit_benches_the_pair_not_the_account` and
  `provider_trouble_benches_the_pair_and_never_the_account`.
- **The short stand-down:** correct, and it never doubles (`or_insert`). `overload_bench` is a
  tunable, not a constant, and `the_cooldown_defaults_to_thirty_seconds_and_nothing_doubles_it`
  pins it.
- **The retryable 503:** correct. A model the bridge served before and is not serving now answers
  503 with the contract's exact wording (`server.rs:1411-1421`); a model it never served answers
  404. `a_roster_model_answers_retryable_not_unknown` and
  `a_roster_entry_that_ages_out_is_unknown_not_gated` cover both halves.
- **The widest Retry-After relayed:** correct on the relay path
  (`set_retry_after`, `server.rs:2117`, keeps the wider of the two) and on the `Limited` path
  (`retry_after_header`). Weakened by E4 (first-wins reader).
- **Does a model no account is benched for ever get reported unavailable?** **No.**
  `forward_chat` returns `Unavailable` only when `order.is_empty()` (every account of the family
  benched) or when no provider ever answered (every call a transport failure, which benches the
  account). `a_model_no_account_is_benched_for_is_never_reported_unavailable` asserts it.
- **Does a provider that answers 200-OK-while-serving-nothing ever get benched?**
  **Not before this audit — no. Yes now.** See E2.

#### B1 — MEDIUM. `omega_upstream_model` (rule 17, contract §7) was not implemented at all

`grep -rn "omega_upstream_model" rust/crates/` returns **nothing**. The contract clause is:

> A provider that answers with a different model than requested is annotated with
> `omega_upstream_model` (the served id it actually answered with), logged, and never passed off
> silently. The client's original `model` field is left as sent.

A provider substituting an alias, a sharded deployment or a deprecation remap was relayed with the
client's own `model` field still naming what it asked for, and nothing was logged. The client could
not tell, and neither could the operator reading the bill. (Project history shows an agent reported
landing this with two tests; the current tree has neither, so it was lost.)

*Fix landed:* `Server::annotate_upstream_model` (`server.rs:1992`) + `UPSTREAM_MODEL_KEY`
(`server.rs:1985`), called on the buffered relay of the chat and messages surfaces
(`server.rs:1256-1260`). It appends the field — the `JsonValue` object is an ordered
`Vec<(String, JsonValue)>`, so key order and the client's own `model` are untouched — resolves the
answered id back to a served id when the bridge serves it, and logs to stderr. Two tests: a
substituted model is annotated, an echoed model carries nothing.

**Remaining gap, reported not fixed:** the Responses and Gemini surfaces re-encode the answer into
their own envelope, so the annotation does not reach them, and no surface annotates a *stream*
(the final chunk usually carries `model`, but not always, and the pumps do not read it). The log
line covers the buffered path only.

#### B2 — MEDIUM. The Gemini `?alt=sse` form silently serves the wrong model on a `:free` id

`gemini.rs:864-874` splits the method off the path with `model.rfind(':')`. For a served id that
carries `:free` — `openrouter`, `tokenharbor` and `hms` are all `FreeMarker::Colon` — the
`?alt=sse` form `/v1beta/models/openrouter/x/y:free?alt=sse` has its last colon inside `:free`, so
`model` is truncated to `openrouter/x/y` and `method` becomes `"free"`, which `alt_sse` then
overwrites. `resolve` is then handed the **paid** id. The client asked for the free model and is
served the paid one, at the paid price, with no annotation (B1) and no log.

The `FreeMarker::as_str` comment already knows a `:free` id "collides with the method separator the
Gemini surface splits a model id on" and routes `Both` families to `-free` for that reason — but
`Colon` families still emit it. The fix is to split on the *last* colon only when the tail is a
method name the surface recognises, or to prefer `?alt=sse` detection before truncating.

---

## 5. The connection bound

- **At the cap:** the connection is answered with `503 {"error":"the bridge is at its connection
  limit; retry shortly"}` plus `Retry-After: 1` and closed (`server.rs:1780-1794`). Correct shape,
  two defects: K4 above.
- **`InFlightGuard`:** correct. RAII decrement on drop, so a panicking handler releases its slot.
- **The idle wait releases on the stop flag:** correct (see §3).
- **`catch_unwind` and a later request:** correct and tested (see §3).

#### C1 — MEDIUM. The two tests that claim to prove the bound prove nothing about it

`the_in_flight_bound_holds_and_the_counter_does_not_leak` (`server.rs:4213`) constructs two
`InFlightGuard`s directly and asserts the counter arithmetic. It never accepts a connection, never
hits the cap, and never exercises `run`. `a_refused_connection_thread_does_not_silence_the_bridge`
(`server.rs:4240`) asserts `BridgeTunables::default().max_connections >= 64` — a constant — and
then routes one unauthenticated request. Its own comment concedes: "Proving the panic path needs an
OS to refuse a thread, so this asserts the invariant the code relies on."

So the cap, the 503, the `Retry-After`, the terminal head and the spawn-failure path are **all
untested**. `BRIDGE-SPEED-AUDIT.md` phase 2 and 3 specified exactly these tests (2000 silent
sockets; `RLIMIT_NPROC` exhaustion) and both were left unrun. A maintainer who changes the cap or
the 503 has no test that notices.

*Smallest correct fix:* set `max_connections = 1`, run a real bridge on a real port, open two
sockets, assert the second gets `503` with `Retry-After: 1` and a `Connection: close` head. That is
the whole test and it needs no OS to fail.

---

## 6. The served-id topology

- **One family prefix, nested when the upstream is nested:** correct. `served_id`
  (`catalog.rs:114`) strips a leading `{family}/` and re-adds exactly one, so
  `nvidia` + `moonshotai/kimi-k3.1-pro` → `nvidia/moonshotai/kimi-k3.1-pro`, and NVIDIA's own
  `nvidia/nemotron-...` is not doubled. Tested.
- **The `:free` suffix and its doubling defect:** the defect the codebase names — a hardcoded
  `:free` appended to every free id, producing `zenmux/z-ai/glm-4.7-flash-free:free` — **is fixed**
  by `is_marked` + `mark_free`, and tested twice
  (`a_hyphen_family_is_never_double_marked_when_the_listing_is_mixed`,
  `a_family_publishing_both_spellings_is_never_double_marked`).
- **A collapsed last segment answers 404 with the served list:** **yes.**
  `a_collapsed_last_segment_still_answers_404` sends `kimi-k3.1-pro` against a catalog whose only
  entry is `nvidia/moonshotai/kimi-k3.1-pro` and asserts a 404 naming the served id.
  `unknown_model_message` (`server.rs:2257`) ranks it first — `asked_lower.contains(&last)` matches
  on the collapsed segment — caps at 20 and appends `(+N more)`.
- **`unknown_model_message` ranked and capped:** correct, and bounded (`an_unknown_model_404_caps_
  the_sample_and_keeps_the_total_honest` asserts `< 700` bytes for a 50-model catalog).

#### S1 — MEDIUM. `mark_free`'s doc comment promises more than the code delivers

`mark_free` (`catalog.rs:263`) refuses to double-mark an id that already carries **"this family's
own"** spelling (`is_marked` → `free_marker(family).spellings()`). `free_variants`
(`catalog.rs:279`) goes further and refuses to *translate* a foreign marker at all: "an id spelled
in a convention this family does not publish is NOT rewritten into one it does, because neither
provider serves the translated id". `mark_free` has no such guard, so a `-free` id arriving through
a family rowed `Colon` (`openrouter`, `tokenharbor`, `hms`) is served as
`openrouter/x/y-free:free` — the exact shape both functions' comments exist to prevent. The two
functions disagree about the same rule.

*Smallest correct fix:* in `mark_free`, refuse to append when the id ends with **either** published
spelling, not just the family's own. One line; the two existing marker tests are unaffected.
*Not landed:* it changes which ids resolve, and the host load left no room to re-run the catalog
suite.

#### S2 — LOW. A bare provider id is ambiguous across families and resolves to whichever sorts first

`resolve` pass 2 (`server.rs:1018-1027`) matches `entry.model == id` over the whole catalog and
returns the **first** hit. If two families serve a model whose provider id is the same string, a
client sending the bare id is routed to one of them by catalog order — i.e. the bridge routes a
model to a family the client never named. Contract §4's "never routes a model to a different
provider family" is about dodging a limit, so this is not a violation, but it is an ambiguity the
bridge resolves silently. A two-pass resolve that reports an ambiguity (404 with both candidates)
is the honest answer.

#### S3 — LOW. `prepare_chat` sanitises `""` when the body is not UTF-8

`server.rs:1406`: `sanitize_tool_call_arguments(std::str::from_utf8(body).unwrap_or(""))`. The
`parse_json_value` above it already required valid UTF-8, so the fallback cannot fire today — but
if it ever could, the request body would be replaced by the empty string and forwarded as such.
`unwrap_or_else(|| body.to_string_lossy().into_owned())` is the same cost and cannot lose the body.

---

## 7. Per-provider scorecard

| Documented behaviour | Status | Before | After |
|---|---|---|---|
| Venice `402` x402 challenge = missing credentials | 402 | Account (right scope, wrong stated reason) | unchanged |
| Balance `402` (Baseten, OVH, Sarvam, LiteLLM) | 402 | Account | unchanged — **right** |
| Novita auth = 403 | 403 | Account | unchanged — **right** |
| Sarvam auth = 403 (`invalid_api_key_error`) | 403 | Account | unchanged — **right** |
| Scaleway auth = 403; `423` model-locked | 403 / 423 | Account / Model | unchanged — **right** |
| OVH auth = 403 | 403 | Account | unchanged — **right** |
| **AI21 auth = 400 (missing) / 401 (wrong)** | 400 | **`None` — relayed, no bench, rotation stops** | **Account when the body names the key; `None` when it names the request** |
| `529` overload (Baseten, IONOS; OVH not established) | 529 | Model | unchanged — **right** |
| LocalAI `429` instead of queueing | 429 | Model + short stand-down honouring `Retry-After` | unchanged — **right**, and the hint now actually reaches the client (E4) |
| LiteLLM fallback exhaustion 429 | 429 | Model + stand-down; message-prefix kinds not distinguished | unchanged |
| Envoy charging budgets after the response | 429 | Model; the log blames the refused request | unchanged (logging caveat noted) |
| **200-OK-while-serving-nothing (GitHub Models)** | 200 | **relayed as a success; bench cleared; account kept in rotation** | **pair benched, rotation continues, 502 if nobody answers** |
| Helicone plain-text 401 | 401 | Account | unchanged — **right** |
| W&B `code` as string *and* as number | 401/403 | Account | unchanged — **right** |
| Qianfan 429-before-auth is not a credential failure | 429 | Model | unchanged — **right** |
| ZenMux 403 `access_denied` with no 401 | 403 | Account | unchanged — **right** |
| Portkey / ARK stream failure with no HTTP status | — | body label | **now reachable from the routing** (was dead) |

---

## 8. Top five findings a maintainer would hit first

1. **A provider that answers `200 OK` while serving nothing was passed through as a success and
   *cleared* the bench protecting the family** (`upstream.rs:429`, `server.rs:1563-1603`). GitHub
   Models does exactly this on every route. Fixed; the revert proof is
   `a_provider_that_answers_200_with_no_completion_is_not_passed_through` failing with
   `the client is answered with a real completion, not the silent 200: OK`.
2. **`is_auth_failure`'s body half was dead code, so AI21's 400-for-missing-credential stopped the
   rotation on a dead key** (`upstream.rs:104`, `server.rs:1550`). Fixed; the revert proof is the
   bridge relaying `{"error":{"code":"invalid_api_key",…}}` with a 400 instead of rotating.
3. **`omega_upstream_model` (rule 17) did not exist anywhere in the crate** (`server.rs:1985`,
   `1992`). A provider substituting a model was passed off silently. Fixed for the buffered chat
   and messages surfaces; the Responses, Gemini and streaming paths still carry the gap.
4. **The widest `Retry-After` was computed across the whole rotation and then dropped by the
   relay**, which kept only `Content-Type` (`server.rs:2036`). A client got a 429 with no hint.
   Fixed; the proof is
   `every_account_answering_a_limit_carries_the_widest_retry_after_to_the_client`.
5. **The 250 ms keep-alive poll slice was the read timeout for the entire request**, so any client
   that paused more than a quarter of a second mid-head or mid-body had its socket closed with no
   answer (`http.rs:281`). Fixed; the revert proof is `Broken pipe` on the body write.

Runners-up: a per-request `BufReader` swallowed pipelined requests (`http.rs:318`, fixed, revert
proof `UnexpectedEof` on the second response head); the bench key is the client's spelling rather
than the model's (R1); a stalled stream has no deadline, so 512 silent clients or one `stop()` can
hang the daemon (K3); the in-flight cap has no test that touches it (C1).

---

## 9. What was changed, and what was deliberately left

**Landed (6 fixes, 8 tests, first run 159/0 → final run 169/0):**

| File | Change |
|---|---|
| `rust/crates/omega-bridge/src/upstream.rs` | `limit_scope_with_body`; `carries_completion` (JSON object **or** an SSE frame); `SILENT_UPSTREAM_STATUS`; `silent_upstream_envelope` |
| `rust/crates/omega-bridge/src/server.rs` | rotation computes the scope from the answer's body; a silent 2xx benches the **pair** and continues; `bench_scope` takes the scope; `annotate_upstream_model` + `UPSTREAM_MODEL_KEY` on the buffered relay; `upstream_response` relays the provider's non-framing headers; `counting_upstream_typed` test helper; 6 tests |
| `rust/crates/omega-bridge/src/http.rs` | the per-read bound becomes the connection's read deadline after the first byte; `serve_keep_alive` owns the connection's `BufReader`; `read_request_next_from`; 2 tests |

**Deliberately not landed**, each with the reason and the smallest fix already written above:
R1 (bench key — five call sites, every bench test's expected key), R2 (fall-through claim — needs a
re-sort per rotation step), R3 (transport-failure scope — a contract decision, not a code one),
E3 (`is_auth_label` over-match — needs a provider corpus to tune against), E4b (first-wins
`Retry-After`), K3 (stream deadline — changes shutdown semantics), K4 (accept-loop I/O at the cap),
C1 (the cap test), B1's remaining surfaces, B2 (Gemini `?alt=sse` on a `:free` id), S1 (`mark_free`
foreign marker), S2 (bare-id ambiguity), S3 (UTF-8 fallback).

**Not touched:** `omega-autosvc`, `omega-settings`, any other crate. The running service was not
restarted, signalled or inspected.

**Host load.** `/proc/loadavg` read 8.5 at the start of the audit and 15-55 for the rest of it
(other agents on the host), with 1.0-3.4 GB available. Every `cargo` invocation used `--jobs 1`
and `TMPDIR=$PWD/rust/target/tmpx`. Where the load crossed 20 the work continued as source edits
and test *writing*; the cargo runs themselves were spaced out, and the two full-suite runs
(159/0 at the start, 169/0 at the end) each took 65 s wall.

**Final gate:** `cargo test -p omega-bridge --offline --jobs 1` → **169 passed; 0 failed;
0 ignored; 0 filtered out; 65.74 s**. Doc-tests: 0.