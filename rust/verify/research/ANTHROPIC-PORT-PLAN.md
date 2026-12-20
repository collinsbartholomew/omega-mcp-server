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
