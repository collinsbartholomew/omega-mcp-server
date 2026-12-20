# REAL-WORLD BRIDGE FINDINGS

**Scope traced:** `omega-bridge/src/` (`server.rs`, `upstream.rs`, `http.rs`, `responses_surface.rs`, `gemini.rs`, `verdict.rs`, `catalog.rs`, `sanitize.rs`), the config writers in `clients.rs`, `rust/configs/`, the Go bridge as parity reference, and the client corpus.

---

## Finding 1 — CRITICAL: `/v1/messages` speaks no Anthropic wire protocol; Claude Code is unusable against the Rust bridge

`Server::route` maps `"/v1/chat/completions" | "/v1/messages"` to the **same** handler, `handle_chat`. It parses an OpenAI chat-completions body, forwards it as-is (only `model` rewritten) to `{base_url}/chat/completions`, and relays the provider's OpenAI JSON — or OpenAI SSE — back untouched.

There is **no Anthropic request translation, no response translation, and no Anthropic streaming-event translation anywhere in `rust/crates/`**. Greps for `message_start`, `content_block`, `stop_reason`, `input_schema` return nothing.

The Go bridge had all of it: `anthropicToOpenAI`, `openAIToAnthropic`, `streamAnthropic` (emitting `message_start` / `content_block_start` / `content_block_delta` / `message_delta` / `message_stop` with a `finishReasonMap` to `stop_reason`), and `writeAnthropicError` / `anthropicStatus` / `anthropicErrorType` for every error path. **The Rust port kept only `anthropic_error` and uses it for the 401 path alone.** The 405 test even pins the *OpenAI* envelope on the Anthropic surface, where Go wrote the Anthropic envelope.

`write_claude` exists precisely to point Claude Code at the bridge — it writes `ANTHROPIC_BASE_URL` and `ANTHROPIC_AUTH_TOKEN` and nothing else. Claude Code then speaks the Anthropic Messages API.

**Per failure mode:**

- The top-level `system` field, `stop_sequences`, and `input_schema`-shaped tools are unknown to an OpenAI-compatible provider: it either 400s, or **silently drops the system prompt and the tool definitions** — Claude Code's entire instruction set and tool surface vanish even when the call "succeeds".
- The response comes back as `{"id":"chatcmpl-…","object":"chat.completion","choices":[…]}` where the Anthropic SDK expects `{"id":"msg_…","type":"message","content":[…],"stop_reason":…}` → SDK validation failure.
- Streaming relays `data: {"choices":[…]}` + `data: [DONE]` where Claude Code expects `event: message_start`. Per the corpus, Claude Code re-sends unstreamed, which fails the same way, and the user sees `API returned an empty or malformed response (HTTP 200)` after up to 10 retries.
- All non-401 errors use the OpenAI envelope, which Claude Code cannot classify.

**Secondary:** `write_claude` writes no model of any kind. Claude Code sends its own default (`claude-sonnet-4-5-…` or an alias), which `Server::resolve` will not match against a catalog of provider ids → 404 "unknown model" **before the wire-format problem is even reached**.

---

## Finding 2 — HIGH: Codex `model_catalog_url` points at a URL that serves the wrong catalog format

`write_codex` writes `model_catalog_url = http://127.0.0.1:8091/v1/models`. Codex expects the Codex-native catalog format.

`handle_models` serves the OpenAI list shape.

The project's own research says this twice: `CONFIG-CONSUMERS.md` — *"model_catalog_url must serve the Codex-native catalog format, NOT the public /v1/models API — parse succeeds, semantics wrong"*; and `REGISTRATION-PATTERNS.md` — *"Writing a /v1/models-shaped list into codex is a defect, not a no-op."* The writer still emits it unchanged.

Codex's model picker is empty/broken. Chat still routes, so it degrades rather than kills.

---

## Finding 3 — HIGH: free models are silently truncated to the paid model (DEFECT B2), plus an unpinned 404 on metadata GETs

`handle_gemini_model` splits the model id at the **last** colon (`rfind(':')`) to recover the method. For `nvidia/g:free`:

- With `?alt=sse` and no method suffix: method reads as `"free"`, tolerated because `alt_sse` is set, and **the id is truncated to `nvidia/g` — the paid model**. Pinned as a live defect by `scenario_tests.rs::defect_b2_a_free_model_requested_with_alt_sse_is_truncated_to_the_paid_one`.
- For the metadata GET: method `"free"` is not a known method and `alt_sse` is unset → **404 "unsupported method free"**. Not covered by the B2 pin.

The client asked for the free model and is served the paid one — wrong model, wrong price, no annotation, no log.

---

## Finding 4 — MEDIUM-HIGH: tool-call ids are keyed by function name; parallel same-name calls permanently break the conversation

Gemini models emit **parallel** function calls — reading several files with one tool is routine. `ChatBody::append` synthesizes ids `call_read-file_1`, `call_read-file_2` but stores them **keyed by function name**, so the second overwrites the first.

Both tool messages then come out with `tool_call_id = call_read-file_2` while the assistant message carries `tool_calls [call_read-file_1, call_read-file_2]`. The provider 400s. Because the corrupted history is replayed **every turn**, the conversation 400s forever after.

The Go bridge has the identical name-keyed map, so this is faithfully ported — but it is still a real defect on the surface Antigravity uses.

---

## Finding 5 — MEDIUM: a truncated Gemini stream is indistinguishable from a clean finish

`StreamGemini::pump` treats end-of-stream exactly like `[DONE]` and emits `finishReason: "STOP"`. There is **no `saw_done` tracking at all** — contrast `StreamResponses`, which marks `status: "incomplete"` with `upstream_stream_truncated`.

Additionally `write_finish` **hardcodes** `finishReason: "STOP"` whenever `tool_seen` is true, even if the upstream said `"length"` — a tool call cut off mid-arguments is reported as a clean stop.

When the provider dies mid-answer, the client receives a well-formed, complete-looking answer containing partial text or partial tool arguments, and commits it.

---

## Finding 6 — MEDIUM: truncation never reaches Codex in the vocabulary Codex reads

`StreamResponses::finish_stream` computes `status: "incomplete"` correctly — then emits it inside a **`response.completed`** event unconditionally. The `response.incomplete` event type is never emitted.

On the non-streaming path `responses_from_chat` ignores `finish_reason` entirely: a provider answering `finish_reason: "length"` yields `status: "completed"`.

The non-streaming half is certain from the code alone. Whether Codex keys on the event name is unverified from this workspace.

---

## Finding 7 — MEDIUM: client abort no longer cancels the upstream call

For buffered requests `route` is blocked inside `upstream::post`; the client's disappearance is not noticed until the full provider answer arrives. The provider call runs to completion — **tokens and quota burned, up to `call_timeout` (300s)**.

Go tied the upstream request to the client request; the Rust port has no cancellation mechanism.

For streaming, streams get `set_write_timeout(None)` and there is no read-side liveness: a client that accepts the socket and stops reading pins the connection thread and the upstream slot for the life of the stream. `max_connections` (512) bounds the damage.

Aborted generations keep billing; under enough stalled clients the bridge answers `503 the bridge is at its connection limit`.

---

## Finding 8 — LOW: chunked request bodies are unread

`read_request_from` only honors `Content-Length`; a chunked request gets an empty body → 400 "not valid JSON", and the chunk-framing bytes remain in the reader buffer so the **next** iteration parses chunk-size lines as a request line → connection reset.

`Expect: 100-continue` is also ignored, so curl-based testing of bodies >1 KB pays a ~1s client-side wait per request.

None of the three named clients do this today, so it is robustness rather than a live break.

---

## Finding 9 — LOW: the bridge's own control header is forwarded to third-party providers

`model_scope` reads `x-omega-scope` from the client request, but `WITHHELD_UPSTREAM_HEADERS` does not list it — so it rides along to the provider on every scoped request. Harmless in effect, but an internal routing header leaking to every upstream.

---

## Finding 10 — NEEDS VERIFICATION: `write_claude`'s `ANTHROPIC_BASE_URL` carries a `/v1` suffix the fixture does not

The vendored fixture uses `http://127.0.0.1:8091` (no `/v1`); `codex_bridge_base_url` produces `http://127.0.0.1:8091/v1`. The tests assert both values separately, so the disagreement is invisible.

Whether it breaks depends on how the Anthropic SDK joins base URL and path: httpx-style concatenation gives `/v1/v1/messages` → **404 on every request**; WHATWG-style absolute-path resolution swallows it harmlessly. **Flagged, not asserted.**

---

## Checked and found sound

- **gzip upstream** — ureq 3.6 decompresses and strips `Content-Encoding`/`Content-Length` transparently, so the relay stays consistent. *(This corrects the `Accept-Encoding` concern in `REAL-WORLD-CHAT.md`: gzip is handled; `br`/`zstd`/`deflate` are not.)*
- **Keep-alive/pipelining**, rotation/limit behaviour, pair-scoped benches, the bounded rate-limit queue, hard blocks never queued, widest-`Retry-After` relay, roster-vs-catalog 503/404 distinction, `PROVIDER_STATED_WAIT_CEILING`.
- **`StreamTap`** is genuinely record-only; **`SseLines`** caps lines at 1 MiB; **`sanitize_tool_call_arguments`** is byte-preserving for untouched fields.
- **Auth** — all four credential sources work as contracted; `run()` refuses to start unauthenticated; 401 on `/v1/messages` correctly uses the Anthropic envelope.

---

## Could not determine from this workspace

1. Claude Code's exact base-URL→path joining (Finding 10) — needs a live probe.
2. Whether Codex keys `ResponseIncomplete` on the event name or on `status` inside `response.completed` (Finding 6 severity).
3. How each real provider reacts to an Anthropic-format body on `/chat/completions` (the breakage in Finding 1 does not vary).
4. Whether Antigravity/gemini-cli fetch per-model metadata via GET (Finding 3's second variant).
