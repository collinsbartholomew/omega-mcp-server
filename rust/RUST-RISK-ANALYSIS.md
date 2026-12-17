# Rust Port Risk Analysis — Omega Agent Studio daemon

> **Re-verified 2026-12-16 (doc-truth audit), read-only.** Status of each
> finding against the current tree:
>
> | # | Finding | Status |
> |---|---|---|
> | 1 | ffmpeg/ffprobe deadline + kill | **CLOSED** — `omega-production/src/ffprobe.rs` now runs every media tool under a hard deadline with a kill (`waitDelay` bounds a killed process's pipes; the runner "turns the deadline into a kill") |
> | 2 | Bridge serial accept, unbounded reads, poison panics, silent listener death | **CLOSED** — per-connection scoped threads (`server.rs:1747-1816`, `spawn_scoped` with a refused-spawn path that does not kill the listener), `serve_keep_alive`, in-flight cap (`BridgeTunables::max_connections`), zero request-path lock unwraps (grep: 0) |
> | 3 | SQLite subset: panic on overflow, u8 cells, flush-only sync | **CLOSED** — `pager.rs` stores the cell count as `u16` (:428), returns errors instead of panicking on leaf overflow, and `sync` temp-files, `sync_all`s, atomically renames, and `sync_all`s the parent directory (lib.rs:20-21, :266-267) |
> | 4 | Job pool lock-across-recv, silent worker death | **CLOSED** — `omega-jobs/src/lib.rs:468-480`: the processor runs inside `catch_unwind`, a panicking job transitions to `Failed`, the lock is not held across `recv` |
> | 5 | `fsx::replace` no fsync | **CLOSED** — `replace_unix.rs` brackets the rename with the source `sync_all` and the directory `sync_all` (lib.rs:13-17, :40-43) |
> | 6 | Shared `LAST_STAMP` watcher collision | **CLOSED** — per-watcher state (RUST-PORT-PLAN §12 "What closed") |
> | 7 | `run_capture` captures nothing | **CLOSED** — children spawn with piped stdio drained on reader threads (`ffprobe.rs:243-256`) |
> | 8 | Lock-poison `.unwrap()` landmines | **PARTIALLY OPEN** — the bridge is clean, but `omega-auth/src/store.rs:60,67`, `omega-metrics/src/lib.rs:58,72,78` and `omega-health/src/lib.rs:75,80` still unwrap guards (DOC-TRUTH-AUDIT CD-8) |
> | 9 | Poll-only cancellation | **SUPERSEDED** — the bridge no longer relies on the daemon-loop poll; per-connection threads own their deadlines |
> | 10 | Uninterruptible background threads | **PARTIALLY OPEN** — media-fix/worker threads still lack a shutdown kill path tied to the daemon (unchanged from the finding) |
>
> The "Crates out of scope" note at the bottom of this file is stale:
> `omega-memory`, `omega-feed` and the `omega-mcp` server now compile and carry
> 26, 37 and 61 tests respectively (COVERAGE-REPORT, 2026-12-16).

Scope: `crates/` of the std-only Rust port (`/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/rust`).
Method: read-only review of the ported sources against the Go behaviours they replace
(select loop, goroutines, `context` deadlines, ffmpeg kill-on-deadline, atomic writes with
fsync, real SQLite via pgx/modernc). Compiler-caught defects are out of scope; the crates
under review (`omega-production`, `omega-bridge`, `omega-database`, `omega-jobs`,
`omega-fsx`, `omega-agent-studio`) compile clean. Ranking is by likely production impact
(availability / data loss / silent wrong results).

## Risk-ranked list

| Rank | Risk | Location | Severity |
|-----|------|----------|----------|
| 1 | ffmpeg/ffprobe deadline never enforced; process never killed; output never captured | `crates/omega-production/src/ffprobe.rs` (`run_capture`, 167-202); `crates/omega-production/src/assembly.rs` (`run_ffmpeg_impl`, 298-315) | Critical |
| 2 | Bridge accept loop handles connections serially; blocking unbounded reads with no timeouts; lock `.unwrap()` poison panics; accept errors silently kill the listener | `crates/omega-bridge/src/server.rs` (`run`, 419-435; `handle`, 214-221); `crates/omega-bridge/src/http.rs` (`read_request`, 42-87; `write_to`, 175-187) | Critical |
| 3 | SQLite subset panics on leaf-page overflow, has no overflow pages / b-tree splits / interior-page writes, truncates cell count to u8, and `sync()` only `flush()`es — no fsync, no WAL/journal, no atomic commit, in-place page rewrite | `crates/omega-database/src/pager.rs` (`encode_leaf_table_page`, 186-222; `sync`, 124-144); `crates/omega-database/src/store.rs` (`write_root` callers, 362-451) | High |
| 4 | Job worker pool holds one mutex across a blocking channel recv (de facto single worker); no `catch_unwind` around the processor (thread death silently drains the pool and loses the job); unbounded queue; discarded `submit` errors | `crates/omega-jobs/src/lib.rs` (`WorkerPool::new`, 428-518; `submit`, 502-509) | High |
| 5 | `fsx::replace` is a raw `rename` with no fsync of the source file and no directory fsync — renamed settings/client-config/updater files can be lost or zeroed after a crash. The correct fsync+rename+dir-fsync pattern (`atomic_write`) lives only in `omega-agent-studio` and is not reproduced by `fsx::replace` callers | `crates/omega-fsx/src/replace_unix.rs` (`replace_impl`, 15-17); `crates/omega-fsx/src/lib.rs`; reference: `crates/omega-agent-studio/src/files.rs` (`atomic_write`, 287-335) | High |
| 6 | Settings-reload watcher shares one static `Mutex<Option<String>>` stamp (`LAST_STAMP`) across all watcher instances, so instances collide and suppress reload notifications | `crates/omega-agent-studio/src/cli.rs` (`poll_settings_reload`, 1107-1131) | Medium |
| 7 | `run_capture` captures nothing: `cmd.status()` inherits stdio and returns `String::new()`, so ffprobe always parses empty JSON (silently falls back to 30 fps) and loudnorm measurement always fails (silently skipped); deadlines remain unused either way | `crates/omega-production/src/ffprobe.rs` (`run_capture`, 167-202; `probe_clip_with_ffprobe`, 205-222); `crates/omega-production/src/assembly.rs` (`measure_loudness`, 271-276) | Medium |
| 8 | Lock-poison landmines: `.unwrap()` on `Mutex`/`RwLock` in the request path (auth store, metrics, health, bridge catalog) — one panic while holding a lock poisons it and the next `.unwrap()` crashes the process | `crates/omega-auth/src/store.rs` (60, 67); `crates/omega-metrics/src/lib.rs` (99); `crates/omega-health/src/lib.rs` (69); `crates/omega-bridge/src/server.rs` (catalog reads) | Medium |
| 9 | `Context::done()` is poll-only; there is no blocking wait primitive for cancellation, so any ported goroutine-equivalent that sleeps on context cancellation must busy-poll or piggyback on the 250 ms daemon-loop poll | `crates/omega-production/src/ffprobe.rs` (`Context`, 38-86); `crates/omega-agent-studio/src/cli.rs` (`SHUTDOWN_POLL_INTERVAL`, 65; `SHUTDOWN_REQUESTED`, 1169) | Medium |
| 10 | Media fix / worker threads spawned with `thread::spawn` have no shutdown coordination beyond a polled flag; a thread blocked in a long ffmpeg call cannot be interrupted by daemon shutdown | `crates/omega-agent-studio/src/cli.rs` (`spawn_media_fix`, 1136-1149); `crates/omega-jobs/src/lib.rs` (worker loop) | Medium |

---

## Detail

### 1. ffmpeg/ffprobe deadline + kill never enforced (Critical)

`run_capture` (ffprobe.rs:167-202) computes `let _timeout = ctx.remaining().unwrap_or(FFMPEG_TIMEOUT);` and immediately discards it. It then calls `cmd.status()`, a blocking `waitpid` with **no timeout, no pipe draining, and no `child.kill()`**. The same hole exists in `run_ffmpeg_impl` (assembly.rs:298-315), where `_ctx` is entirely unused. `run_capture` also returns `String::new()` regardless of output, so nothing is captured.

**Scenario.** ffmpeg/ffprobe hangs on a malformed input, an unresponsive network stream, or a device file. Go's equivalent kills the process at the deadline; the Rust port waits forever. The production assembly path (`assemble_timeline`, `mix_audio`) and probe path block a daemon worker thread indefinitely; FFMPEG_TIMEOUT (30 min), FFPROBE_TIMEOUT (60 s), AUDIO_TIMEOUT and FRAMES_TIMEOUT are dead constants.

**Mitigation.** Spawn the child with `Stdio::piped` for stdout/stderr, drain both pipes on dedicated reader threads (bounded buffers), and run a deadline watchdog that calls `child.kill()` + `child.wait()` when `ctx.done()` fires or `Instant::now() >= deadline`. Return captured output so `parse_ffprobe_json`/`parse_loudnorm` get real data. Propagate a distinct "timed out" error so callers can fail fast instead of hanging.

### 2. Bridge server: serial accept, unbounded blocking reads, no timeouts, poison panics (Critical)

`Server::run` (server.rs:419-435) does `for stream in listener.incoming() { self.handle(&mut stream); }` — **each connection is handled serially in the accept thread**. The Go port services one connection per goroutine; one stuck connection here stalls every other client. `handle` reads exactly one request and returns, so there is no per-connection concurrency at all.

`read_request` (http.rs:42-87) issues blocking `read_line`/`read_exact` on a raw `TcpStream` with no `set_read_timeout`. Headers are read line-by-line with no size bound other than the 64 MiB body cap; a Slowloris client sending headers one byte at a time, or a body trickling below the cap, blocks the entire bridge. `write_to` (175-187) has no write deadline either. All lock reads in the path (catalog, roster, accounts) use `.unwrap()` (server.rs:427, 439, etc.); if any earlier holder panicked while holding the lock, the mutex is poisoned and the `.unwrap()` crashes the accept thread. `run` treats an accept error as `break` — listener death is silent.

**Scenario.** A single malicious or broken client connection DoSes the bridge for everyone; a panic in any handler (e.g. poisoned lock) takes the listener down with it; a client that never sends Content-Length bytes blocks accept forever.

**Mitigation.** Spawn a thread (or small fixed pool) per accepted connection, exactly like Go's goroutine-per-connection. Set `set_read_timeout`/`set_write_timeout` per connection (derived from the request deadline), bound header count and line length, wrap `handle` in `catch_unwind` so one bad request cannot kill the server, and log-and-continue on accept errors instead of `break`.

### 3. SQLite subset: no crash durability, panic on overflow, no b-tree splits (High)

`pager.rs` implements a hand-rolled SQLite subset where Go uses real SQLite (pgx / modernc.org/sqlite). `encode_leaf_table_page` (186-222) calls `panic!` when cells exceed one 4096-byte leaf page; overflow pages and interior pages (type 0x05) are explicitly unimplemented ("single-level trees only"), and the cell count is stored as `u8` (`page[4] = cells.len() as u8`) — tables with more than 255 cells per page silently corrupt the count.

`Pager::sync` (124-144) rewrites dirty leaf pages **in place** and ends with `self.file.flush()` only — userspace buffering, no `sync_all`, no WAL, no rollback journal, no atomic commit. `store.sync` (store.rs:527-529) forwards straight to `pager.sync`. `write_root` is called on insert/update/delete (store.rs:362, 414, 451) but persistence is not durable.

**Scenario.** A generation job whose result record is larger than one leaf page panics the whole daemon (no catch boundary). A crash or power loss after a write was acknowledged leaves torn pages or lost committed data; on reopen, `read_header`/`decode_leaf_page` may silently return empty/None for damaged pages. Behaviour diverges from Go's transactional SQLite.

**Mitigation.** Replace the `panic!` with a returned error and implement overflow pages (or enforce a documented max row size with validation at the API boundary). Call `file.sync_all()` after writing dirty pages and `sync_all` on the parent directory after the file grows; add a write-ahead journal or copy-on-write + atomic rename for transactions so `sync` is atomic. Match Go's cell/page limits (u16 cell count, interior b-trees) rather than truncating.

### 4. Job worker pool: lock across blocking recv, panicking workers die silently (High)

`WorkerPool::new` (jobs/lib.rs:428-518) shares one `Receiver` behind a single `Mutex`; each worker locks the mutex and then calls blocking `guard.recv()` — so the lock is held across a blocking operation and workers are effectively serialized (one at a time). If `processor(&job)` panics, that worker thread dies with no `catch_unwind`: pool capacity silently shrinks and the in-flight job is lost (its status stays `Running` forever). The `mpsc` channel is unbounded, so a fast submitter can grow memory without limit under backpressure. `submit` discards the orchestrator's `Result` (`let _ = orchestrator.submit(job)`), so status transitions can be silently dropped.

**Scenario.** A panicking generation processor wedges the job system over time; a burst of submissions exhausts memory; completed jobs never reach `Completed`/`Failed` because the final `submit` failed.

**Mitigation.** Give each worker its own receiver (or use a condvar-based work queue) and lock only around the receive attempt. Wrap processor invocation in `catch_unwind`, record failures as `Failed`, and never lose a job. Bound the queue and apply backpressure or a drop-oldest policy. Propagate `submit` errors instead of discarding them, and drain in-flight jobs on shutdown before joining.

### 5. `fsx::replace` has no fsync — durability hole for settings/updater/client-config writes (High)

`replace` (replace_unix.rs:15-17) is `std::fs::rename` with **no fsync of the source file before rename and no fsync of the parent directory after**. On crash, the renamed file may be lost or zero-length even though the write was acknowledged. `replace_windows.rs` has the same issue (retry loop but no fsync). The correct pattern exists in the tree — `omega-agent-studio/src/files.rs::atomic_write` (287-335: create temp, chmod, write_all, `sync_all`, close, `replace`, then directory `sync_all`) — but it is local to omega-agent-studio. `omega-fsx::replace` is documented as shared by the settings writer, self-updater and client writers.

**Scenario.** A settings edit or client-config rewrite reports success; after a crash, the config file is missing or zero bytes, and the daemon restarts with stale or empty configuration.

**Mitigation.** Add `src.sync_all()` before rename and `Dir::sync_all()` (or open+sync of the parent directory) after rename inside `fsx::replace`, mirroring `atomic_write`; audit every caller (settings writer, updater, packager) to confirm they rely on `fsx::replace` durability rather than re-implementing writes with plain `fs::write`.

---

### Supporting findings

**6. Stamp collision in the settings watcher (Medium).** `poll_settings_reload` (cli.rs:1107-1131) guards reloads with `static LAST_STAMP: Mutex<Option<String>>` — a single global for all watcher instances. Two watches on different paths can suppress each other's change notifications; an edited settings file may not be reloaded until an unrelated instance touches its own stamp.

**7. `run_capture` captures nothing (Medium).** Because `cmd.status()` inherits stdio and the function always returns `String::new()`, `probe_clip_with_ffprobe` parses empty JSON and silently falls back to `DEFAULT_FRAME_RATE` (30 fps), and `measure_loudness` always fails so loudnorm is silently skipped. Combined with finding 1, a hung probe/ffmpeg also blocks forever.

**8. Lock-poison `.unwrap()` landmines (Medium).** `omega-auth` (store.rs:60, 67), `omega-metrics` (lib.rs:99), `omega-health` (lib.rs:69) and bridge catalog reads all call `.unwrap()` on `Mutex`/`RwLock` guards. A panic while holding any of these locks poisons it; the next `.unwrap()` crashes the process. In the bridge this kills the whole accept thread (finding 2).

**9. Poll-only cancellation (Medium).** `Context::done()` (ffprobe.rs:65-68) and the daemon shutdown flag (`SHUTDOWN_REQUESTED`, cli.rs:1169, polled every 250 ms) are poll-only. There is no blocking wait primitive for context cancellation, so ported goroutine-equivalents that sleep on `ctx.Done()` cannot exist; wakeups are quantised to the daemon loop and shutdown latency is bounded by 250 ms plus the longest in-flight blocking call.

**10. Uninterruptible background threads (Medium).** `spawn_media_fix` (cli.rs:1136-1149) and job workers run ffmpeg/ffprobe calls with no kill path tied to daemon shutdown; `WorkerPool::join` drops the sender and joins, but a worker blocked in `processor` (an ffmpeg call) cannot be interrupted — shutdown waits for it or leaks the thread.

## Crates out of scope

`omega-memory`, `omega-feed`, `omega-mcp` server, `omega-continuity` database driver, `omega-updater` signing, and `omega-packaging` are stubs or do not compile (pre-existing errors in `rpm.rs`/`sign.rs` are unrelated to the daemon paths reviewed) and were not analysed in depth.
