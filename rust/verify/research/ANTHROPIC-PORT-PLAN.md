# ANTHROPIC-PORT-PLAN.md — porting the Anthropic Messages surface to Rust

**Status:** research/plan only. No source file edited, no build, no tests, no network.
**Task:** give `/v1/messages` its own translation layer in `rust/crates/omega-bridge`, ported from the Go authority `omega/internal/bridge/anthropic.go` (`anthropicToOpenAI`, `openAIToAnthropic`, `streamAnthropic`, `writeAnthropicError`, `finishReasonMap`) and matched to `anthropic_test.go`.
**Precedent:** `rust/crates/omega-bridge/src/responses_surface.rs` — the Responses surface already does exactly this shape (translate surface request → shared chat executor → translate answer back). The Anthropic surface is the same port with Anthropic's vocabulary.
**Related finding:** `rust/verify/research/ANTHROPIC-TOOLS.md` documents the three broken tool-use mappings (finding 1 `tool_use`, finding 2 `tool_result`, finding 3 `tool_choice` poisoning) this plan closes.

## 1. Current state (the defect)

- `Server::route` (`rust/crates/omega-bridge/src/server.rs`) dispatches `"/v1/chat/completions" | "/v1/messages"` to the SAME arm: `post_only(request, || self.handle_chat(request), false)`. An Anthropic Messages request is validated as an OpenAI chat body (`prepare_chat` → `invalid_conversation`, `sanitize_tool_call_arguments`), and forwarded verbatim to `/v1/chat/completions` — only the `model` field is rewritten (`rewrite_model` inside `forward_chat`).
- The only Anthropic-specific code in the crate is `anthropic_error` (`gemini.rs`), used solely for the 401 auth envelope that `route` answers on `/v1/messages`.
- Consequences: `tool_use`/`tool_result` blocks ride through as raw content (the provider rejects or misreads them), `tools[].input_schema` is never mapped to OpenAI `parameters`, the answer is never wrapped in the Messages envelope, and Anthropic SSE vocabulary (`message_start` … `message_stop`) is never emitted.
- One existing test pins the wrong shape and must change with the port: `a_get_on_messages_answers_405_with_allow` (server.rs tests) asserts the 405 body is `{"error":"POST required"}`; Go's `handleAnthropicMessages` answers 405 with the Anthropic envelope.

## 2. Architecture

New module `rust/crates/omega-bridge/src/anthropic_surface.rs`, declared in `lib.rs` (`pub mod anthropic_surface;`), mirroring `responses_surface.rs`:

- **Request direction:** parse the Anthropic body → build an OpenAI chat-completions body string → feed the existing `Server::prepare_chat` (model resolution via `resolve`/`roster_entry`, `invalid_conversation`, `sanitize_tool_call_arguments`, `measure_payload`/`payload_violation`) → `Server::forward_chat` (rotation, limit queue, benches, blocks, `rewrite_model` to the provider id).
- **Response direction:** buffered → `openai_to_anthropic` over `take_body`; streaming → `StreamAnthropic` (a `Read` impl, modelled on `StreamResponses`) wrapped around a `StreamTap`-wrapped reader.
- `handle_messages(&self, request: &Request) -> Response` lives in an `impl Server` block inside the new module (precedent: `handle_responses`).
- **Model ids:** the translated chat body keeps the CLIENT-ASKED id (exactly what `responses_to_chat` does); `prepare_chat` resolves it and `forward_chat`'s `rewrite_model` swaps in the provider id for the upstream call. The response envelope uses `call.model` (the asked id) — matching Go, which passes `request.Model` (not `upstreamModel`) to both `openAIToAnthropic` and `streamAnthropic`, and passes `upstreamModel` only to `anthropicToOpenAI`. Same wire result, Rust's shared path instead of Go's explicit argument.

**Route change** in `Server::route`: split the arm —
- `"/v1/chat/completions" => post_only(request, || self.handle_chat(request), false)` (unchanged),
- `"/v1/messages" => self.handle_messages(request)` — `handle_messages` owns its method check (Go's exact shape: 405 + `Allow: POST` + Anthropic envelope), so `post_only` is NOT used on this path. (The Responses route uses `post_only(..., true)` AND re-checks internally; a single owner for the messages check is cleaner and matches Go.)

**`anthropic_error` placement:** recommend MOVING it from `gemini.rs` into `anthropic_surface.rs` (it is the crate's only Anthropic-specific function and belongs with the surface that owns it now) and updating `server.rs`'s import (`use crate::gemini::{anthropic_error, responses_error}` → import `anthropic_error` from `crate::anthropic_surface`). Leaving it in `gemini.rs` is the lower-churn alternative; the envelope shape is Go's `writeAnthropicError` either way: `{"type":"error","error":{"type":…,"message":…}}`.

## 3. Function inventory

All in `anthropic_surface.rs` unless noted; names mirror the Go symbols.

### Request parsing
- `AnthropicRequest { model: String, system: Option<JsonValue>, messages: Vec<AnthropicMessage>, max_tokens: i64, stream: bool, tools: Vec<AnthropicTool> }` — parsed from `parse_json_value`. Fields Go does not parse (`stop_sequences`, `tool_choice`, `temperature`, `top_p`, `metadata`, …) are deliberately NOT read (Go drops them; see §7.2).
- `parse_anthropic_request(body: &[u8]) -> Option<AnthropicRequest>` — Go's `json.Unmarshal` into `anthropicRequest`; invalid JSON → `None` → handler answers 400 `"request is not valid JSON"` (Go's exact message).
- `AnthropicMessage { role: String, content: JsonValue }`, `AnthropicTool { name: String, description: String, input_schema: Option<JsonValue> }`.

### Block normalisation (Go `anthropicBlocks`, `anthropicToolResultText`)
- `anthropic_blocks(raw: &JsonValue) -> Result<Vec<AnthropicBlock>, String>` — empty/whitespace → empty vec; JSON string → one `text` block (empty string → empty vec); array → the blocks; anything else → Err (Go: `"content: %w"`).
- `anthropic_tool_result_text(raw: &JsonValue) -> Result<String, String>` — string → as-is; array → join non-empty `block.text` with `"\n"`; empty → `""`. Go IGNORES this error at the call site (`body, _ :=`): on error the port proceeds with an empty body, same as Go.
- `AnthropicBlock { block_type, text, id, name, input: Option<JsonValue>, tool_use_id, content: Option<JsonValue>, source: Option<AnthropicImageSource> }`, `AnthropicImageSource { source_type, media_type, data, url }`.

### Request translation (Go `anthropicToOpenAI`, `anthropicToolsToOpenAI`)
- `anthropic_to_chat(request: &AnthropicRequest, stream: bool) -> Result<String, String>` — §4.1.
- `anthropic_tools_to_openai(tools: &[AnthropicTool]) -> Vec<JsonValue>` — §4.1.

### Response translation (Go `openAIToAnthropic`, `anthropicArgsObject`)
- `openai_to_anthropic(body: &[u8], model: &str) -> String` — §4.2.
- `anthropic_args_object(raw: &JsonValue) -> JsonValue` — §4.2.

### Streaming (Go `streamAnthropic`)
- `StreamAnthropic { lines: SseLines<Box<dyn Read + Send>>, out: VecDeque<u8>, finished: bool, model: String, message_id: String, next_block: usize, text_block: Option<usize>, tool_blocks: BTreeMap<usize, usize>, open_order: Vec<usize>, output_tokens: i64, stop_reason: String }` — modelled on `StreamResponses`.
- `StreamAnthropic::new(reader, model, message_id)` — emits `message_start` immediately (as `StreamResponses::new` emits `response.created`/`response.in_progress`).
- `pump()` — one upstream frame → translated events; `emit(event, &JsonValue)` — writes `event: <name>\ndata: <json>\n\n` into the buffer (same helper as `StreamResponses::emit`); `finish_loop()` — the closing sequence (§4.3); `impl Read` — drains `out`, pumping while empty and returning `Ok(0)` when finished (exactly `StreamResponses`'s Read impl).

### Error surface (Go `anthropicStatus`, `anthropicErrorType`, `writeAnthropicError`)
- `anthropic_status(status: u16) -> u16` — 400/401/403/404/429 pass through; 503 → 502; any other ≥500 → 502; otherwise pass through.
- `anthropic_error_type(status: u16) -> &'static str` — 400 → `invalid_request_error`, 401 → `authentication_error`, 403 → `permission_error`, 404 → `not_found_error`, 429 → `rate_limit_error`, default → `api_error`.
- The envelope renderer is the existing `anthropic_error` (gemini.rs; move recommended).

### Handler
- `impl Server { fn handle_messages(&self, request: &Request) -> Response }` — §4.4.

### Edits to existing files
- `server.rs` — `route` arm split; import change if `anthropic_error` moves; test `a_get_on_messages_answers_405_with_allow` body assertion updated to the Anthropic envelope (still 405 + `Allow: POST`).
- `lib.rs` — `pub mod anthropic_surface;`.
- `routes_json` already lists `/v1/messages` — no change.

## 4. Field-by-field mapping

### 4.1 Request: Anthropic Messages → OpenAI chat completions (`anthropic_to_chat`)

**system** (top-level; string or block array):
- Empty/whitespace → no system message.
- JSON string, non-empty → `{"role":"system","content":<text>}` — one message.
- Array of blocks → one system message PER non-empty `block.text` (multiple allowed).
- Unparseable as either → Err (Go: `"system content: %w"`) → handler 400.

**messages** (each):
- Role other than `user`/`assistant` → Err `unsupported role "<role>"` → 400 (Go rejects before translation; Anthropic only allows these two roles anyway).
- Content normalised by `anthropic_blocks` (string → one text block).
- `text` block → collected into a `texts` list.
- `image` block → `source` required (nil → block skipped); url = `source.url`; if empty and `source.data` non-empty → `"data:<media_type>;base64,<data>"`; if still empty → skipped. Emits `{"type":"image_url","image_url":{"url":<url>}}` into an `images` list.
- `tool_use` → `{"id":<id>,"type":"function","function":{"name":<name>,"arguments":<input as RAW JSON STRING>}}`; empty/absent `input` → the string `"{}"`. NOTE: `arguments` is a JSON *string* on the OpenAI wire even though Anthropic `input` is an object — the raw JSON bytes are stringified, never re-encoded.
- `tool_result` → appended IMMEDIATELY as its own message (not batched with the message assembly): `{"role":"tool","tool_call_id":<tool_use_id>,"content":<anthropic_tool_result_text>}`. `tool_call_id` falls back to the block's own `id` when `tool_use_id` is absent (hand-written blocks).

**Per-message assembly:**
- assistant: `{"role":"assistant"}` + `content` = concatenation of `texts` (omitted when empty) + `tool_calls` (omitted when none); the message is appended ONLY if content or tool_calls are present.
- user: if there are no images and texts are non-empty → `{"role":"user","content":<concatenated texts>}` (fast path); otherwise `content` = array: IMAGES FIRST, then each text as `{"type":"text","text":…}`; appended only when non-empty.

**After all messages:**
- Zero messages → Err `"no messages"` → 400.

**Payload:**
- `{"model":<asked model id>,"messages":[…]}` (asked id; `rewrite_model` swaps the provider id upstream — §2).
- `max_tokens` only when > 0.
- When stream: `"stream":true` + `"stream_options":{"include_usage":true}`.
- `tools` only when non-empty after translation.

**tools** (`anthropic_tools_to_openai`):
- Tools with empty `name` are skipped.
- `input_schema` empty/absent → default `{"type":"object","properties":{}}`.
- Emits `{"type":"function","function":{"name":…,"description":…,"parameters":<schema>}}` — `description` is ALWAYS present (empty string when absent), matching Go's unconditional map entry.

### 4.2 Buffered response: OpenAI chat → Messages envelope (`openai_to_anthropic`)

- Parse LENIENTLY (Go ignores unmarshal errors → empty content, `end_turn`): `choices[0].message.content`, `choices[0].message.tool_calls[]` (`id`, `function.name`, `function.arguments` as JSON string), `choices[0].finish_reason`, `usage.prompt_tokens`, `usage.completion_tokens`.
- Content blocks: one `{"type":"text","text":…}` when content non-empty; one `{"type":"tool_use","id":…,"name":…,"input":<anthropic_args_object>}` per tool call.
- `anthropic_args_object`: if raw is a JSON string → unquote one layer, trim; empty → `{}`; not a valid JSON value → `{}`; otherwise pass the raw bytes through. (OpenAI carries arguments as a JSON-encoded string; Anthropic `input` must be an object.)
- `stop_reason`: default `end_turn`; `length` → `max_tokens`; `tool_calls` → `tool_use`; `content_filter` → `stop_sequence`. NOTE: the buffered map has NO `stop` case — `stop` keeps the default `end_turn`.
- Envelope: `{"id":"msg_"+random_token(),"type":"message","role":"assistant","model":<asked id>,"content":[…],"stop_reason":…,"stop_sequence":null,"usage":{"input_tokens":<prompt_tokens>,"output_tokens":<completion_tokens>}}`.

### 4.3 Streaming: upstream SSE → Anthropic events (`StreamAnthropic`)

**State and block-index allocation** (the fix Go's comment documents — ONE counter for all blocks, text and tool alike):
- `next_block: usize` starts at 0; allocates every block. (Go's defect being fixed: text pinned to 0 while tool blocks also counted from 0 opened a second index 0 while another block was still open — a protocol violation.)
- `text_block: Option<usize>` (Go: `-1` sentinel) — AT MOST ONE text block per stream; the first non-empty `delta.content` opens it. Text arriving after a tool call opens a NEW block at the next index.
- `tool_blocks: BTreeMap<usize, usize>` — upstream tool-call `index` → allocated Anthropic block index; later fragments of the same index reuse the open block (no second `content_block_start`).
- `open_order: Vec<usize>` — every block in the order it opened; `content_block_stop` events are emitted in THIS order (Go: map iteration order is random; a client that renders incrementally cannot have events shuffled).

**finish_reason map** (streaming; Go's `finishReasonMap`): `stop`→`end_turn`, `tool_calls`→`tool_use`, `length`→`max_tokens`, `content_filter`→`refusal`; an unmapped reason keeps the current value (default `end_turn`).

**Frame handling:**
- `[DONE]` → `finish_loop`, stop. EOF (`SseLines::next_data()` → `Ok(None)`) → `finish_loop`, stop. (Go: read error → `finishLoop`; same.)
- Other payloads → `ChatChunk::parse` (the existing decoder in server.rs; an unparseable payload reads as nothing and is skipped — mirrors Go's `json.Unmarshal(...) == nil` guard).
- `chunk.usage` present → `output_tokens = completion_tokens` (ASSIGNMENT, not accumulation; Go: `outputTokens = chunk.Usage.CompletionTokens`).
- Per choice:
  - Non-empty `delta.content`: if the text block is not open → allocate `text_block`, push to `open_order`, emit `content_block_start` `{"type":"content_block_start","index":<i>,"content_block":{"type":"text","text":""}}`; then emit `content_block_delta` `{"type":"content_block_delta","index":<i>,"delta":{"type":"text_delta","text":<chunk>}}`.
  - Per `delta.tool_calls` fragment: resolve the block via `tool_blocks[index]`, allocating (`next_block++`, push to `open_order`) on first sight; emit `content_block_start` `{"type":"content_block_start","index":<b>,"content_block":{"type":"tool_use","id":<id>,"name":<name>,"input":{}}}` (id/name may be empty on later fragments — start fires only on first sighting of the index); when `arguments` is non-empty emit `content_block_delta` `{"type":"content_block_delta","index":<b>,"delta":{"type":"input_json_delta","partial_json":<arguments>}}`.
  - Non-empty `finish_reason` → map; set `stop_reason` when the reason is in the map.

**`finish_loop`** (exact order):
1. `content_block_stop` `{"type":"content_block_stop","index":<b>}` for each b in `open_order`.
2. `message_delta` `{"type":"message_delta","delta":{"stop_reason":<stop_reason>},"usage":{"output_tokens":<output_tokens>}}`.
3. `message_stop` `{"type":"message_stop"}`.

NO trailing `data: [DONE]` — the Anthropic vocabulary ends at `message_stop` (unlike the Responses surface, which terminates with `[DONE]`).

**`message_start`** (emitted by `new`, before any upstream read):
`{"type":"message_start","message":{"id":<message_id>,"type":"message","role":"assistant","model":<asked id>,"content":[],"usage":{"input_tokens":0,"output_tokens":0}}}`
(Go hardcodes zero usage here; faithful port.)

**Wire format** per event: `event: <name>\ndata: <json>\n\n` (the `emit` helper, same as `StreamResponses`).

### 4.4 Handler flow (`handle_messages`, mirrors `handleAnthropicMessages`)

1. Method != POST → 405, `Allow: POST`, envelope `invalid_request_error` `"POST required"`.
2. Body over `self.max_request_body()` → 413 `invalid_request_error` `"request body too large"` (same check as `handle_responses`; Rust default 128 MiB, data-driven — §7.3).
3. Body whitespace-only → 400 `"request body is empty"`.
4. Invalid JSON → 400 `"request is not valid JSON"`.
5. Empty model → 400 `"model is required"`.
6. Empty messages → 400 `"messages are required"`.
7. `anthropic_to_chat` Err → 400 `invalid_request_error` with the error string.
8. `self.prepare_chat(&chat_body)` — Err renders per failure:
   - `ChatFailure::invalid` (400) → `invalid_request_error` (via `anthropic_error_type`).
   - Roster-gated (status 503, `code == "model_unavailable"`) → 503 `overloaded_error` — Go's explicit special case; `anthropic_error_type(503)` would give `api_error`, so the renderer special-cases this failure by code.
   - Unknown model (404) → `not_found_error`.
9. `self.forward_chat(&call, &request.headers)`:
   - `ForwardError::Limited { retry_after, reason }` → 429 `rate_limit_error`, message `limit_message_with_reason(retry_after, &reason)`, `Retry-After` via `retry_after_header`.
   - `ForwardError::Blocked { account, reason, action, .. }` → 503 `overloaded_error`, message `blocked_message(...)`, NO Retry-After.
   - `ForwardError::Caller(reason)` → 400 `invalid_request_error`, reason.
   - `ForwardError::Unavailable(message)` → 503 `overloaded_error`, message.
   (Go's anthropic handler predates the `ForwardError` taxonomy; these arms follow the Responses surface's mapping with Anthropic's type vocabulary — §7.5.)
10. `note_success(&account, &call.model)` when the account id is non-empty.
11. Upstream non-2xx → `relayable_body(upstream.status, take_body(upstream.body)).0` → `upstream_error_message(&body, status)` → set `Retry-After` when `retry_after_header(upstream.retry_after())` is Some → envelope at `anthropic_status(status)` / `anthropic_error_type(anthropic_status(status))`.
12. `streaming = call.stream || upstream.is_event_stream()`:
    - Streaming: headers `Content-Type: text/event-stream`, `Cache-Control: no-cache, no-store` (Go's exact value — §7.8), `X-Accel-Buffering: no`; status 200; `message_id = format!("msg_{}", random_token())`; body = `StreamAnthropic::new(Box::new(StreamTap::new(reader_of(upstream.body), self.stream_outcome_watch(&account, &call.model))), &call.model, message_id)` via `Response::streaming`.
    - Buffered: `openai_to_anthropic(&take_body(upstream.body), &call.model)` via `Response::json(200, …)`.

**Tap placement:** the record-only `StreamTap` rides UNDER the translator (exactly as in `handle_responses`: "the record-only tap rides UNDER the translator") — it inspects the provider's own OpenAI-shaped frames as they pass (never rewritten, never delayed), so a mid-stream `finish_reason: "error"` frame or a stream that produced no frame at all reaches `stream_outcome_watch` → pair bench + `RecordKind::StreamFailure` record. The translator emits Anthropic events on top.

## 5. Reuse list (existing Rust pieces)

- **`verdict.rs`:** `StreamTap<R>` + `StreamOutcome` (`Healthy`/`Failed(&'static str)`/`NoFrames`) — wrap the upstream reader; `degraded_answer`/`truncated_answer`/`body_shape` feed the record path (no surface-side changes needed). `StreamTap` is record-only: it learns from frames and changes nothing.
- **`server.rs`:** `stream_outcome_watch` (bench on stream failure + `RecordKind::StreamFailure` record), `note_success`, `prepare_chat`, `forward_chat`, `resolve`, `roster_entry`, `ChatCall`/`ChatFailure`/`ForwardError`, `ChatChunk`/`ChatChoice`/`ChatToolCallFragment`/`ChatUsage` (the shared SSE decoder — "It is the shape every provider sends, and the Responses and Gemini surfaces both translate it"), `take_body`, `reader_of`, `rewrite_model` (inside `forward_chat`), `limit_message_with_reason`, `blocked_message`, `retry_after_header`, `unknown_model_message`, `elapsed_since`, `post_only` (chat route unchanged), `Loopback` test harness (`json`/`status`/`event_stream`/`retry_after`).
- **`upstream.rs`:** `SseLines` (1 MiB `SSE_LINE_CAP` per line, `[DONE]` passed through verbatim), `relayable_body` (empty-body substitution for relayed provider errors), `upstream_error_message` (extracts `error.message`/`message`, falls back to `"upstream HTTP <status>"`), `random_token`, `UpstreamResponse::is_event_stream`/`retry_after`, `MAX_BUFFERED_BODY`.
- **`catalog.rs`:** `JsonValue` (`obj`/`str`/`num`/`Array`/`Null`/`get`/`set`/`as_string`/`as_i64`/`as_bool`/`to_json`), `parse_json_value`, `CatalogEntry`, `served_id`.
- **`gemini.rs`:** `anthropic_error` (envelope renderer; move recommended — §2).
- **`http.rs`:** `Request`/`Response` (`Response::json`, `Response::streaming` with chunked framing), `MAX_PROVIDER_REQUEST_BODY`.
- **`sanitize.rs`:** `sanitize_tool_call_arguments` — runs inside `prepare_chat` over the TRANSLATED body; the translation emits OpenAI-shaped `tool_calls[].function.arguments` strings, so sanitisation applies correctly after translation (it never saw Anthropic blocks before — ANTHROPIC-TOOLS.md finding 1).

## 6. Test plan

### Go suite cases that MUST be matched (`TestAnthropicMessagesSurface`, `anthropic_test.go`)
1. POST `/v1/messages` with `model`, `max_tokens`, messages = [user text `"weather?"`, assistant `tool_use` block `{id:"call_0",name:"get_weather",input:{city:"Lagos"}}`, user `tool_result` block `{tool_use_id:"call_0",content:"31C"}`], and `tools` with `input_schema`.
2. Upstream receives `POST /v1/chat/completions` (the test asserts the path) and the forwarded body CONTAINS `"tools"` (the test fails with "tools were dropped in translation" otherwise).
3. Response 200; `content[0].type == "tool_use"`; `content[0].name == "get_weather"`; `content[0].input == {"city":"Lagos"}` (decoded from the arguments STRING by `anthropicArgsObject`).
4. `stop_reason == "tool_use"` (upstream `finish_reason:"tool_calls"` mapped).
(The Go test parses `usage.input_tokens` but does not assert it; the port maps usage regardless.)

### New Rust tests (`anthropic_surface.rs` `mod tests`, modelled on `responses_surface.rs` tests: `bridge()`/`account()`/`request()`/`post()` helpers + `Loopback`)
1. `a_messages_request_becomes_a_chat_body` — assert the captured upstream body: system message (string and block forms), image → `image_url` data URI, `tool_use` → `tool_calls` with string arguments, `tool_result` → `role:"tool"` message with `tool_call_id`, tools → `parameters` schema + the default schema when `input_schema` absent, `max_tokens`, `stream_options` when stream.
2. `the_tool_round_trip_returns_tool_use_blocks` — direct port of `TestAnthropicMessagesSurface` (including the "tools were dropped" guard).
3. `a_messages_answer_comes_back_in_the_messages_shape` — buffered envelope: `id` prefixed `msg_`, `type:"message"`, `role:"assistant"`, asked model id, text+tool_use blocks, `stop_sequence:null`, usage mapping; the buffered stop_reason table: `stop`→end_turn (default), `length`→max_tokens, `tool_calls`→tool_use, `content_filter`→stop_sequence.
4. `a_stream_speaks_the_anthropic_vocabulary` — `Loopback::event_stream` with text deltas + final usage chunk + `[DONE]`; assert event order `[message_start, content_block_start, content_block_delta…, content_block_stop, message_delta, message_stop]`, `text_delta` payloads, `output_tokens` taken from the usage chunk, NO trailing `data: [DONE]`, `X-Accel-Buffering: no`, `Cache-Control: no-cache, no-store`.
5. `interleaved_tool_and_text_blocks_get_distinct_indices` — a tool fragment first, text after: the text must open a NEW index (never a second index 0), and `content_block_stop` events must follow open order (the defect Go's comment documents).
6. `a_truncated_stream_still_finishes` — no `[DONE]`: `finish_loop` still emits stops + `message_delta` + `message_stop` (Go: read error → finishLoop).
7. Error envelopes: 405 (UPDATE `a_get_on_messages_answers_405_with_allow` in server.rs to the Anthropic envelope), 413 oversized, 400 empty body / invalid JSON / missing model / missing messages, 404 `not_found_error` unknown model, 503 `overloaded_error` roster-gated model, unauthenticated 401 `authentication_error` (the existing `route` arm; assert the envelope), upstream 429 with `Retry-After` + `rate_limit_error`, upstream 500 → 502 `api_error` (the `anthropic_status` fold).
8. Rotation arms: limited → 429 `rate_limit_error` + Retry-After (mirror `the_rotation_tries_the_next_account_after_a_limit` in responses_surface.rs); blocked → 503 (mirror the blocked tests in scenario_tests.rs).
9. Streaming failure tap: a 200 SSE stream carrying a degraded frame still records a `StreamFailure` and benches the pair (mirror the existing StreamTap tests) — proves the tap rides UNDER the translator.

### Existing tests to update
- `a_get_on_messages_answers_405_with_allow` (server.rs): body assertion changes from `{"error":"POST required"}` to `{"type":"error","error":{"type":"invalid_request_error","message":"POST required"}}` (still 405 + `Allow: POST`).
- `scenario_tests.rs`: no change expected — nothing there pins `/v1/messages` behaviour (its "anthropic" tests are the Anthropic PROVIDER family on the chat surface).

## 7. Decisions and deltas from Go (flag for the operator)

1. **`content_filter` maps to `stop_sequence` buffered but `refusal` streaming** — an inconsistency INSIDE Go itself (`openAIToAnthropic`'s switch vs `finishReasonMap`). Go is the authority: reproduce BOTH exactly; do not "fix" the divergence without an operator ruling.
2. **Fields Go does not parse are dropped:** `stop_sequences`, `tool_choice`, `temperature`, `top_p`, `metadata`, … Claude Code does send `stop_sequences` (per `rust/docs/software/claude-code/`). The faithful port drops it like Go. Mapping `stop_sequences` → OpenAI `stop` (and `tool_choice` → OpenAI's vocabulary) is a trivial, strictly-better extension, but it IS a deviation — flag, do not silently add. Note: building a fresh body (instead of forwarding verbatim) already closes the `tool_choice` poisoning ANTHROPIC-TOOLS.md finding 3 describes.
3. **Body cap:** Go hardcodes 32 MiB (`maxRequestBodyBytes`) for `/v1/messages`; the Rust surfaces use the data-driven `max_request_body()` (default 128 MiB, `MAX_PROVIDER_REQUEST_BODY`, justified by `rust/docs/providers/ANTHROPIC/status-codes.md` — the comment in `handle_responses` says exactly this). Follow the Rust precedent.
4. **Roster message wording:** Go rounds `since` to the minute ("last served 5m ago"); Rust's `ChatFailure` message uses `elapsed_since` in seconds. Keep the Rust wording (the port standardised it on the chat surface); the envelope TYPE stays Go's `overloaded_error`.
5. **`ForwardError` arms** (Limited/Blocked/Caller/Unavailable) and the rate-limit queue have NO Go anthropic-handler precedent (Go's handler predates them); the mapping in §4.4 step 9 follows the Responses surface with Anthropic's type vocabulary. `Blocked`/`Unavailable` → 503 `overloaded_error` is a judgment call (Go's vocabulary has no blocked name; `anthropic_error_type(503)` would give `api_error`); the alternative is `api_error`.
6. **Stream line cap:** Go's `streamAnthropic` reads with an unbounded `bufio.ReadString`; Rust's `SseLines` caps lines at 1 MiB (`SSE_LINE_CAP`). Stricter — keep.
7. **Buffered read cap:** Go's `openAIToAnthropic` caps the read at 64 MiB; Rust's `take_body` caps the stream arm at 32 MiB and relays the buffered arm as the upstream client read it. Keep the Rust behaviour.
8. **`Cache-Control`:** Go's anthropic handler sets `no-cache, no-store`; the Responses surface sets bare `no-cache`. Use Go's value on this surface.
9. **Tool `description`** is always present in the translated tool (empty string when absent) — Go marshals the map entry unconditionally; match it.
10. **Go's "request body could not be read" arm** (read error distinct from too-large) has no Rust counterpart: the HTTP layer owns body reading, and `handle_responses` has no such arm either. Drop it.

## 8. Out of scope

- No changes to rotation, benches, records, warmup, catalog, or the upstream client.
- No Anthropic token counting, prompt caching, thinking/reasoning blocks, or `service_tier` (Go implements none).
- `stop_sequences`/`tool_choice` mapping deferred pending an operator ruling (§7.2).
