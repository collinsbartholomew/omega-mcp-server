# VERIFY-BRIDGE-HALF — four bridge-half fixes re-derived from current code

Read-only verification. Every claim re-derived from the code on disk, not from commit
messages. Verdicts: **PRESENT+TESTED**, **PRESENT+UNTESTED (gap)**, or
**PRESENT+PARTIAL**.

No toolchain on this host, so nothing was compiled; `ureq`'s timeout semantics come
from the code's own consistent documentation plus the ureq 3.x public API.

---

## 1. `upstream.rs` — streaming has NO body timeout; header bound kept

**PRESENT + effectively UNTESTED (gap), plus dead code left behind.**

The fix is real. `post()` branches on `stream`:

- The streaming agent sets only `timeout_connect(10s)` and `timeout_recv_response(30s)`
  (a floor). It sets **no** `timeout_recv_body` and **no** `timeout_global`.
- The per-request streaming config adds only `.timeout_recv_response(Some(header_budget.min(budget)))`.
  Again **no** body timeout.
- The buffered branch carries `.timeout_global(Some(budget))`, and the buffered agent
  separately carries `.timeout_recv_body(Some(90s))`. That bound is deliberately NOT on
  the streaming path.

So a stream is bounded to receive **headers** by `header_budget`, then unbounded for the
body. Nothing downstream re-imposes a deadline: the stream is handed to the client as a
raw reader, `SseLines` bounds only memory, and `StreamTap` only observes. A reasoning
model silent >90s mid-stream is therefore not cut.

Git confirms: commit `631eec6` removed `.timeout_recv_body(Some(HEADER_STALL_BOUND))`.

**Gap A — the header bound's value is never exercised.** No test drives a streaming
request whose header arrival is slow enough to trip `header_budget`.

**Gap B — "no body timeout" is not catchable by a unit test as written.** To regress,
someone re-adds `timeout_recv_body` to the streaming branch. Catching that needs a mock
upstream silent >90s *after headers* — impractical in CI — and ureq's `Config` exposes
no getter. So the fix is present and correct with no regression guard.

**Gap C — dead + contradictory code.** `HEADER_STALL_BOUND` is `pub(crate)` and
**referenced nowhere**. Its doc still reads "How long a stream may go without delivering
a chunk before it is cut … Ninety seconds of silence mid-stream is a dead peer" — which
now **contradicts** the streaming branch's own comment, "NO body timeout on a stream,
and that is deliberate". Delete the constant and its stale doc, or re-point the doc at
the buffered path it no longer governs.

---

## 2. `server.rs` — rotation spreads across a family's accounts

**PRESENT + TESTED.**

`eligible_accounts` takes `let offset = self.rotation_cursor.fetch_add(1, …)` and sorts by

```rust
(state.usage.load(Ordering::Relaxed), position.wrapping_add(offset) % width)
```

Equal-usage accounts are rotated by the cursor instead of always resolving to position 0.
In-flight `usage` still sorts first, so a busy account is still avoided.

Why it was broken: `usage` counts *in-flight* claims. Sequentially every count reads 0 at
sort time, so the old `(usage, position)` tiebreak always picked position 0.

**Regression coverage — yes, directly.**

- `requests_are_spread_across_a_familys_accounts_not_all_sent_to_the_first` — six calls
  over a 2-account family, asserting a 3/3 split. Fails if the cursor is removed.
- `a_fresh_family_spreads_evenly` — end-to-end via `route`, 3 accounts, asserts each
  round's usages are even and each upstream saw its credential.
- `concurrent_requests_spread_across_the_familys_accounts` — a barrier-released burst.
- `a_benched_account_is_not_permanently_preferred`,
  `a_request_that_fails_after_selection_releases_its_claim`.

**Caveat (narrow, untested).** The tiebreak is `(position + offset) % width`. If two
*eligible* positions are congruent modulo `width` (eligible `{0, 2}` with `width == 2`),
their keys are always equal, the stable sort keeps config order, and rotation collapses
to "always the first" for that subset. No test covers a non-contiguous eligible subset —
benched holes in the middle of a family.

---

## 3. `gemini.rs` — method split, and tool-call id pairing

### 3a. Method split — PRESENT + TESTED

`handle_gemini_model` splits at the last colon but consumes the tail as the method **only**
when it is exactly one of the two methods the surface advertises:

```rust
if matches!(tail, "generateContent" | "streamGenerateContent") { … }
else if tail != "free" && self.resolve(&model).is_none() && self.resolve(&model[..index]).is_some() { … }
```

A `:free` (or ZenMux `model_slug:provider_slug`) tail stays part of the id; `free` is
exempt so an uncataloged id answers "unknown model", not "unsupported method free". The
`?alt=sse` override runs **after** the guard, so it can no longer force a truncated paid
id — the exact defect the old code had.

Tested by `a_free_suffix_is_part_of_the_id_and_a_foreign_method_is_still_named`,
`an_unsupported_method_answers_not_found`, and end-to-end by the inverted B2 pin, whose
fixture carries both the paid and free spellings so the bug would be observable rather
than a 404.

### 3b. Tool-call id pairing — PRESENT + PARTIAL

`ChatBody.call_ids` is a per-name FIFO `HashMap<String, VecDeque<String>>` plus a
`call_seq`. `Part::Call` mints and `push_back`s; `Part::Reply` `pop_front`s, falling back
to `"call_unknown"`. This replaces the name-keyed map that let a second parallel call
overwrite the first id.

**Gap — order is not pinned.** `parallel_calls_to_one_tool_each_keep_their_own_id` uses
`contains` for both ids and counts answers; it never asserts the *first* response answers
the *first* call. A LIFO regression (`pop_back`) would still emit each id exactly once —
just swapped — and the test would **pass**. Since the wire carries no id, "in order" is
the only correct correlation the protocol allows, so the guarantee is real in code but
unguarded.

---

## 4. `omega-installer/src/lib.rs` — socket unit

### 4a. Install writes the socket before the reload — PRESENT + TESTED

`linux_install_plan` pushes: service → **socket** → recovery → reload → enable.
`Plan::apply` executes in list order, so the `.socket` file is on disk before
`daemon-reload` resolves the service's `Requires=`.

`the_plan_writes_the_socket_unit_the_service_requires` asserts the step exists, the path,
`ListenStream=127.0.0.1:8091`, `Service=…`, **and** `socket_at < reload_at` — a genuine
ordering guard.

### 4b. Uninstall removes the socket — PRESENT + UNTESTED (gap)

`linux_uninstall_plan` does handle it: the disable loop stops `{unit}.socket` **before**
`{unit}.service`, and the `rm -f` step includes the socket path.

**But no test exercises it.** The installer test module never calls any uninstall plan;
the only `uninstall` strings in tests are Windows CLI-argument round-trips. **Deleting
the socket from the uninstall plan would fail no test.**

---

## Summary

| # | Fix | In code? | Regression-tested? | Honest gap |
|---|-----|----------|--------------------|------------|
| 1 | No body timeout on stream; header bound kept | **Yes** | **No** | Untestable as written (>90s stall); dead `HEADER_STALL_BOUND` + contradictory doc |
| 2 | Rotation cursor spreads across family | **Yes** | **Yes** | Corner: eligible positions congruent mod `width` collapse to first |
| 3a | Method split takes tail only for a real method | **Yes** | **Yes** | — |
| 3b | Tool-call ids pair in order | **Yes** | **Partial** | Test pins "each id once" but **not order**; a LIFO regression passes |
| 4a | Socket written before reload | **Yes** | **Yes** | asserts `socket_at < reload_at` |
| 4b | Uninstall removes socket | **Yes** | **No** | No test builds any uninstall plan |

Three of the four headline fixes are present and guarded. Two (1, 4b) are present and
correct but **untested** — the "present but untested is a gap" case.
