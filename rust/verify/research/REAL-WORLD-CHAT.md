# Real-world chat-completions audit — what a live OpenAI-compatible client hits

**Surface:** `POST /v1/chat/completions` and the shared `handle_chat` path used by `/v1/messages`.
**Files traced:** `server.rs` (`handle_chat`, `prepare_chat`, `forward_chat`, `forward_chat_attempt`, `rewrite_model`, the rate-limit queue, `stream_outcome_watch`), `upstream.rs` (`post`, `copy_client_headers`, `carries_completion`, `SseLines`), `http.rs`, `catalog.rs`, `sanitize.rs`, `verdict.rs`.

---

## D1 — HIGH — The client's `Accept-Encoding` is forwarded upstream; any non-gzip compression the provider chooses destroys a valid completion

**Symbols:** `copy_client_headers` / `WITHHELD_UPSTREAM_HEADERS`, `forward_chat`, `upstream::post`, `carries_completion` + the `silent` defence.

Every real HTTP client advertises content codings it can decode: browsers and Node/undici send `gzip, deflate, br` (often `zstd`); `curl --compressed` sends `deflate, gzip, br`.

`WITHHELD_UPSTREAM_HEADERS` withholds only `authorization, x-goog-api-key, x-api-key, api-key, host, content-length` — **`Accept-Encoding` is not withheld**, so it rides upstream verbatim. ureq only transparently decompresses **gzip** (the workspace builds it with `default = ["rustls","gzip"]`; brotli is a non-default feature no crate enables, and `deflate`/`zstd` are not handled at all).

- **Buffered answer.** If the provider compresses the 200 with anything but gzip, the bridge buffers opaque compressed bytes. `carries_completion` tries `parse_json_value` → not a JSON object → not an SSE prefix → `false`. The `silent` defence concludes "the provider answered HTTP 200 while serving nothing", **benches the pair for `overload_bench`, discards the real response, and substitutes a synthetic 502**. If every account in the family compresses the same way, the client's perfectly good completion is thrown away and the family is benched pair by pair.
- **Streaming answer.** `post` keys "is this a stream" on `Content-Type: text/event-stream` alone, so a brotli-compressed SSE body arrives as raw compressed bytes. `handle_chat` relays it with **only** `Content-Type`, `Cache-Control`, `X-Accel-Buffering` — `Content-Encoding` is dropped, so the client receives undecodable binary labelled `text/event-stream`.

**What the user sees.** Intermittent, model-scoped `502 upstream_silent_response` or garbled streams on providers that compress with `br`/`zstd`/`deflate`, while the same request succeeds from a client that only advertises `gzip`. Each occurrence also silently stands the account/model down, so a burst reads as "the family went dark".

**Fix direction.** Do not forward the client's `Accept-Encoding`; let ureq advertise only `gzip`, or enable brotli/zstd decompression.

---

## D2 — HIGH/MEDIUM — A buffered 200 completion to a `stream:true` request is relayed, then benched as a spurious "stream produced no frames" failure

**Symbols:** `handle_chat` streaming branch, `StreamTap::finish` / `StreamOutcome::NoFrames`, `stream_outcome_watch`.

`call.stream` is true. If the provider answers 200 with a **buffered** JSON completion and `Content-Type: application/json` (a real behaviour when a model/plan does not support streaming and the gateway falls back instead of erroring), the bytes relay correctly. But `handle_chat` still takes the streaming branch because `streaming = call.stream || is_event_stream()` is true on `call.stream` alone. `StreamTap` then scans the JSON for `data:` lines, finds none, and reports `StreamOutcome::NoFrames`. `stream_outcome_watch` treats that as a stream failure: it **benches the pair for `overload_bench` (30s)** — immediately after `note_success` had just cleared that very bench.

**What the user sees.** This turn succeeds; the *next* turns to the same model are routed away from that account, or fail with "no eligible account" if it is the family's only key. A family whose provider systematically returns buffered JSON to `stream:true` is driven into a permanent stand-down loop while every individual response looks fine.

**Why it is a defect.** `NoFrames` means "the provider answered 200 and *streamed nothing*" — the streamed shape of the silent-200 defence. It misfires because the tap cannot tell a live SSE stream from a buffered completion routed through the streaming branch. The defence should apply only when `upstream.is_event_stream()`.

The existing test (`a_stream_with_no_frame_reports_that_it_carried_none`) only covers a genuinely frame-less live stream, so this case is unguarded.

---

## D3 — MEDIUM/HIGH — Every bridge-generated error is `{"error":"<string>"}`, not the OpenAI error object; `ChatFailure.err_type`/`code` are computed and thrown away

**Symbols:** `handle_chat` failure arm, `limit_envelope`, `blocked_envelope`, `ForwardError::Caller`/`Unavailable`, `ChatFailure`. Contrast `relayable_body`, which *does* emit the correct object.

Renders `{"error":"<message>"}` — `error` as a bare **string** — for every bridge-owned error (400 invalid conversation/body, 404 unknown model, 429 `limit_envelope`, 503 `blocked_envelope`/`Unavailable`, 400 `Caller`). `ChatFailure` carries `err_type` ("invalid_request_error", "server_error") and `code` ("model_not_found", …), but `handle_chat` reads only `failure.message` and never emits them.

**What the user sees.** OpenAI-compatible clients that read `error.message` / `error.type` / `error.code` (LangChain, LlamaIndex, Vercel AI SDK, most custom httpx integrations) get a string where the schema promises an object: they raise, print `undefined`, or surface an unhelpful raw blob exactly when the client most needs a parseable reason. The official `openai` SDK degrades more gracefully, which hides the breakage in the happy path and exposes it in every third-party integration.

**Fix direction.** Emit `{"error":{"message":…,"type":failure.err_type,"code":failure.code}}` on all bridge-owned errors.

---

## D4 — MEDIUM — `rewrite_model` re-serialises **every** request body through a hand-rolled f64 JSON encoder, silently changing large integers (e.g. `seed`)

**Symbols:** `rewrite_model`, `JsonValue::Number(f64)`, `write_json`'s number arm.

`rewrite_model` always parses the body and re-emits it, even when only the `model` field needed changing. Every number therefore round-trips through `f64`. Integers beyond 2^53 lose precision: `seed: 9007199254740993` becomes `9007199254740992` — a different seed than the one sent.

**What the user sees.** Deterministic-sampling requests (`seed`) silently sample differently whenever the seed exceeds ~9×10^15 — reproducibility breaks with no error anywhere. Large numeric identifiers/metadata can shift. Most traffic is unaffected because small integers round-trip exactly, which is why this hides.

**Fix direction.** Preserve number tokens verbatim, or do a surgical in-place replacement of just the `model` field.

---

## D5 — MEDIUM — `Transfer-Encoding: chunked` request bodies are not read; the request is answered from an empty body and the leftover chunk bytes corrupt the next read on a kept-alive connection

**Symbols:** `read_request_from` / `content_length`, and the comment *"a chunked body is not accepted (no client the bridge serves sends one)"*.

`content_length` finds no `Content-Length`, so `body` stays an empty `Vec` and the chunk-framed payload is never consumed. `prepare_chat` parses an empty body and answers **400 "invalid request body: the body is not valid JSON"** — a misleading refusal naming the wrong cause. Worse, on a persistent connection the unread chunk bytes remain in the reader buffer, so the *next* read parses chunk-size lines as a request line, producing a garbage 400/404 and tearing down a connection the client believed was healthy.

**What the user sees.** A chunked-upload client gets a confusing "not valid JSON" 400 for a perfectly valid request, and its follow-up requests on the same socket fail with unrelated errors.

**Fix direction.** Detect `Transfer-Encoding: chunked`, dechunk up to the cap, or answer 411 naming the encoding; never leave unread body bytes on a reusable connection.

---

## D6 — LOW/MEDIUM — Context-window preflight estimates tokens as `chars/4`, so it can wrongly refuse a request that would fit (and misses real overflows)

**Symbols:** `measure_payload`, `payload_violation`'s context arm, `PayloadFacts.text_estimate`.

The estimate ignores `tools`, the system-prompt overhead, and the model's reserved output, and `chars/4` is a poor proxy for non-English/code text. If the catalog's `context` is stale or understated, a request that would actually fit is refused; conversely for token-dense text the estimate under-counts and genuine overflows sail through to be rejected by the provider with the caller's session spent.

**What the user sees.** "Trim the conversation" 400s on conversations that fit, or provider 400s on overflows the bridge claimed to pre-screen. Both erode trust in the preflight.

**Fix direction.** Treat the context check as advisory unless `context` is high-confidence, or use a tokenizer-aware estimate.

---

## D7 — LOW/MEDIUM — The chat streaming relay has no SSE line cap; a stream that never emits `\n` grows memory without bound

**Symbols:** `StreamTap::inspect` / its `line` buffer, `SSE_LINE_CAP` (used only by `SseLines` in the Gemini/Responses surfaces), `relay_chunked`.

`handle_chat`'s streaming branch wraps the upstream reader in `StreamTap`, which accumulates a partial line across chunks with **no length bound**. `SSE_LINE_CAP` (1 MiB) is enforced only inside `SseLines`, which the chat path never uses. The in-code comment claiming the provider "is already refused by SSE_LINE_CAP before it reaches a client" is therefore inaccurate for this surface.

**What the user sees.** A single misbehaving or compromised account can exhaust the bridge's memory and take down every client, with the failure attributed to the whole daemon.

**Fix direction.** Enforce a per-line cap in `StreamTap` (refuse or truncate the record-only inspection, never the relayed bytes).

---

## D8 — LOW/MEDIUM — `sanitize_tool_call_arguments` replaces array / non-object `arguments` with `{}`, destroying non-standard but real tool calls

**Symbols:** `normalize_arguments`, reached from `prepare_chat`.

Maps any string not starting with `{` (and any array/number/bool/null) to `"{}"`. The tool call is forwarded with **empty arguments**, so the tool executes with no inputs and the model receives a fabricated result. Because any such change flips `sanitize_messages` to `changed`, the entire request document is then re-encoded through the f64 writer (D4), so one bad arguments row also perturbs every number in the body.

**What the user sees.** Tool calls that "succeed" but run with default/empty inputs — wrong answers with no error.

**Fix direction.** Pass through array/scalar arguments unchanged (let the provider refuse them with its own wording) rather than fabricating `{}`.

---

## D9 — LOW — `Expect: 100-continue` is never answered; curl clients with bodies over ~1 KiB pay a penalty on every request

`curl` and some .NET/Java clients add `Expect: 100-continue` to POSTs whose body exceeds ~1 KiB — essentially every chat request with history — and wait briefly for a `100 Continue`.

The bridge ignores the header and blocks in `read_exact` for a body the client is withholding. curl gives up after ~1s and sends the body anyway; stricter clients wait longer or time out.

**What the user sees.** A consistent ~1s added latency per request for curl-based agents/CI.

---

## D10 — LOW (observation, likely by design) — The response's `model` field carries the provider's id, not the served id the client asked for

`rewrite_model` sets the request `model` to the provider id and relays the provider's body, so the response's `model` is the provider's spelling. `annotate_upstream_model` only *adds* `omega_upstream_model` when they differ — it never restores the client's spelling.

Clients that assert the response `model` matches the request see a mismatch. The official SDK does not check, so this is usually invisible.

---

## Verified *not* defects (the named fields survive)

Traced field-by-field and confirmed preserved end-to-end:

- **`tools` and `tool_choice`** (string or object form) — passed through untouched, except the numeric drift of D4 inside nested schemas.
- **`system` / `developer` / `user` / `assistant` / `tool` roles** — all accepted; multi-turn history, `content:null` assistant messages with `tool_calls`, and unknown message fields all survive. No reordering, no dropping.
- **Credentials** — the client's `Authorization`/`x-api-key` are withheld and replaced with the account's key, so the caller's token never leaks upstream.
- **`stream` flag, `stream_options`, `response_format`, `seed` presence, `logprobs`, `metadata`** — forwarded (subject to D4's numeric re-render).

The request side is largely faithful; the real-world damage concentrates on the **response** side (D1 compression, D2 stream mis-classification, D3 error shape) and the **always-on body re-encode** (D4).
