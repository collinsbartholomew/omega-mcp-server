# STREAMING-LIFECYCLE — where a stream is cut, leaked, or never finished

Scope traced end to end, read-only: `server.rs` (the streaming branch, `stream_outcome_watch`, accept loop, `handle`, `stop`, rotation, `wait_for_gate`), `upstream.rs`, `http.rs`, `verdict.rs`, the three translated surfaces, and the Go original.

**One assumption is flagged where it occurs:** ureq 3.6.0 is not vendored, so its internal `Agent::shutdown()` behaviour is reasoned from the bridge's own comments and standard pooling semantics, not read from source.

---

## The relay path

One thread per connection, fully synchronous. A streaming request:

1. `route → handle_chat` walks the rotation and calls `upstream::post(..., stream=true, ...)`.
2. `post` uses the **streaming** agent. For a 2xx `text/event-stream` it returns the body **un-read**. At this instant the upstream TCP connection is checked out of ureq's pool and held for the life of the stream.
3. The streaming branch wraps that reader in a record-only `StreamTap` and returns `Response::streaming(...)`.
4. `Response::write_head` takes the stream out and runs `relay_chunked`: a blocking `reader.read(chunk)` from the tap, then chunk-frame writes to the client.

The reader chain is `relay_chunked` → (translator) → `SseLines`/`BufReader` → `StreamTap` → ureq body reader → upstream socket.

**The client socket is only ever written, never read, while a stream is in flight; the upstream socket is only ever read. There is no poll/select over both, no context, no cancellation channel.**

Two structural facts drive everything below:

- `relay_chunked` returns `Err` on either a read or a write error **without writing the terminating `0\r\n\r\n` chunk** — the terminator is only reached on `read == 0`.
- The tap/translator/upstream-reader are dropped exactly when `write_head` returns, success or failure.

---

## 1. Every way a stream ends

| # | Ending | What the CLIENT sees | Upstream released? |
|---|--------|---------------------|--------------------|
| 1 | **Clean finish** | Complete chunked stream, properly terminated. Tap records `Healthy`. | **Yes.** Body consumed → connection returned to the pool. |
| 2 | **Client abort mid-stream** | Nothing (client is gone). Bridge stops on the *next* client write. | **Yes, but only when noticed.** See §2. |
| 3 | **Upstream transport error mid-stream** | Headers + partial chunks, then abrupt close with **no chunked terminator** → the client's HTTP parser reports a truncated/invalid body. | **Yes.** Read returns `Err`, reader dropped. |
| 4 | **Upstream stall after headers** | Headers, then silence forever. Stream never ends. | **No.** Relay blocks forever; the connection is held. |
| 5 | **Connection limit** | Bridge-owned `503` + `Retry-After: 1`. Not a stream. | N/A. |
| 6 | **Shutdown / restart** | Abrupt socket close mid-stream, no terminator. | **Attempted** — see §4. |
| 7 | **Client asks `Connection: close`** | Full stream, then close. | Yes. |

Ending #4 is the "never finished" case and is **unbounded**.

---

## 2. Client abort — Go ties the two together; Rust does not

**Go:** the upstream request is bound to the request context. `http.Server` cancels it when the client's connection closes, **driven by the runtime poller — independent of whether the handler goroutine is making progress**. So even while the handler is blocked reading a silent upstream, a client disconnect aborts the upstream request.

**Rust:** there is no context and nothing watching the client socket during a stream. `relay_chunked` only reads upstream then writes client, and the loop checks `stopped` **only between requests**.

**The only way the bridge learns of a client disconnect is a failed write to the client socket — and a write is only attempted when upstream data arrives.**

Consequences:

- **Upstream actively streaming:** noticed within one chunk. Latency is one chunk.
- **Upstream idle** — a reasoning model thinking between tokens, or stalled: the bridge is blocked in `reader.read()` and **never attempts a write**, so it never notices the client is gone. **The upstream call keeps running, and the provider may keep generating — and billing — indefinitely.** No timer, no poller, no cancellation.
- **Even when noticed, the teardown is passive, not a cancel.** The bridge drops the ureq reader; it sends no abort. Whether the provider stops generating on connection-close is provider-dependent — the repo's own corpus says so.

So: **yes, the Rust upstream call can keep running and billing after the client is gone**, with an unbounded window whenever the upstream is momentarily idle.

---

## 3. A stalled client

The client's receive window fills, the kernel send buffer fills, and the client write **blocks**. The write has **no timeout** for streams, so the thread is **pinned indefinitely**.

Because the thread is blocked on the write, it **stops reading the upstream socket** (backpressure). The upstream connection stays checked out and held, idle.

It pins **one thread + one upstream slot + one `in_flight` slot**.

**What bounds it:**

- `max_connections` (default **512**) caps how many such connections can exist.
- `Server::stop()` shutting the client socket down.
- The client eventually reading or closing.

**Nothing else.** There is no write timeout, no stream deadline, and no TCP keep-alive is configured on the accepted socket — only `set_nodelay(true)`. A client that vanishes without closing is bounded only by the OS TCP retransmit timeout (~15 min on Linux), which is not a bridge-level bound.

This is a resource-exhaustion shape: stalled clients are cheap to create and each holds a thread and an upstream connection for as long as the bridge runs.

---

## 4. Shutdown — the drain waits on live streams, and a restart can strand one

`Server::run` runs the accept loop inside `std::thread::scope` and every connection is a scoped thread. **A scope joins all its threads before returning**, so `run()` does not return until every connection thread — including every relaying stream — has finished.

`Server::stop` tries to unblock them: sets the flags, calls `upstream.shutdown()`, drains `active_streams`, and shuts every client socket.

**Whether a relaying thread actually unblocks is the open question.** `stop()` can definitely end a thread that is idle in the keep-alive read, waiting in the rate-limit queue, or blocked in a **buffered** `post` (`upstream.shutdown()` aborts it).

But a thread **relaying a stream is blocked reading an already-checked-out ureq body**. The client-socket shutdown does **not** help that thread, because it is blocked on the *upstream* socket.

**The daemon's backstop, and the stranding:** the daemon stops the bridge with a join budget of **2 seconds**; after that the serve thread is **detached** and the process is allowed to exit.

**So a restart can strand a live stream:** if the stream does not end within ~2s of `stop()`, the daemon detaches and exits. The stream is then cut by **process death** — the client sees an abrupt close, and the upstream connection is closed by the OS rather than released gracefully.

---

## 5. The write deadline — streams are exempt; what replaces it

**Verified exempt.** A buffered answer gets `write_timeout` (default 60s); a streamed answer gets `None`. The comment is explicit: *"a relayed stream may run as long as the model keeps producing tokens, so it must not be bound."*

**What replaces it — essentially nothing that bounds duration:**

- **Client-write side:** no replacement at all. A stalled client's write blocks forever.
- **Upstream-read side:** the streaming agent sets only `timeout_connect(10s)` and `timeout_recv_response` (the header budget). It deliberately sets **no `timeout_recv_body` and no `timeout_global`**. The 90s buffered stall bound applies **to the buffered agent only**.
- `SSE_LINE_CAP` = 1 MiB bounds a single line's **size**, not duration.

Net: the write deadline is replaced by **no deadline**. A stream is unbounded on all three I/O operations. The design intent is documented; the consequence is §3 and §4.

---

## What can go wrong

1. **Unbounded stream lifetime.** No write timeout, no upstream body timeout, no stream deadline. A stalled upstream or stalled client pins a thread + an upstream connection + an in-flight slot until `stop()`. Bounded only by `max_connections` and process lifetime.

2. **Client abort is not coupled to upstream cancellation.** Rust discovers a disconnect only on the next client write. While the upstream is idle the bridge cannot discover it, so the call keeps running and may keep billing with no upper bound. Go cancels via `r.Context()`; Rust does not.

3. **A restart can strand a live stream.** The scope join waits on every relay thread; `stop()` may not interrupt a thread blocked reading a checked-out body; the daemon detaches after 2s and exits. The stream is killed by process exit rather than finished.

4. **Mid-stream failures reach the client as a truncated chunked body.** `relay_chunked` writes no terminator on error, so an upstream transport error presents as an incomplete/invalid chunked stream rather than a clean error.

5. **A client abort before the first frame is misattributed to the provider.** `StreamTap::finish` records `NoFrames` when no frame was inspected, and the watch benches the pair. If the client disconnects before any complete `data:` line, that is indistinguishable from "the provider answered 200 and streamed nothing" — **a healthy pair can be stood down because of client behaviour.**

6. **Success is noted before the stream completes.** `note_success` runs when `post` returns 2xx, before relaying; a stream that starts and then fails is counted as a success (clearing the bench) and only re-benched by the tap.

7. **Minor: the in-flight cap is a TOCTOU check.** `in_flight` is read on the accept loop but incremented inside the spawned thread, so a burst can slip past `max_connections`. Overshoot only.

---

## The one thing I could not verify

ureq's `Agent::shutdown()` behaviour on a body reader already checked out and mid-read — finding #3's hinge. If ureq's shutdown does *not* interrupt a checked-out body read, the 2s join budget is what turns a stop/restart into a stream stranding; if it does, the strand window narrows to streams that outlive the budget for other reasons.
