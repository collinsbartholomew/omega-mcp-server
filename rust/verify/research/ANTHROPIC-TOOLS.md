# ANTHROPIC-TOOLS.md — the Anthropic tool-use translation in the bridge

**Status:** research only. No source file edited, no build, no tests, no network.
**Scope:** the Anthropic Messages surface (`/v1/messages`, Claude Code's surface) and its tool-use translation, read against the Go original (`omega/internal/bridge/anthropic.go`). Three mappings only: `tool_use` → OpenAI tool_calls, `tool_result` → tool message, `tool_choice`.

## Bottom line

The Rust port has **no Anthropic tool-use translation at all**. In the Go bridge, `/v1/messages` is served by `handleAnthropicMessages` and goes through `anthropicToOpenAI` (request) and `openAIToAnthropic` / `streamAnthropic` (response), with `anthropic_test.go` covering a full tool_use round trip. In the Rust port, `/v1/messages` is dispatched to the plain OpenAI chat surface (`handle_chat`), and the only Anthropic-specific function in the whole crate is the 401 error envelope (`anthropic_error` in `gemini.rs`). Every other piece of the Anthropic surface — request translation, response envelope, streaming — is absent. An Anthropic Messages request is validated as an OpenAI chat body, sanitized for OpenAI `tool_calls` arguments only, and forwarded **verbatim** to the upstream (only the model field is rewritten).

Evidence: `rust/crates/omega-bridge/src/server.rs:1941-1944` — `"/v1/chat/completions" | "/v1/messages" => { post_only(request, || self.handle_chat(request), false) }`. `rust/crates/omega-bridge/src/gemini.rs:60-75` defines `anthropic_error`, used only for the 401 auth envelope (`server.rs:1923-1927`). The Gemini surface (`gemini.rs`) does translate tools (see below) — that is the analog that shows where the translation is missing, and it is the only tool-use translation in the crate.

---

## Finding 1 — `tool_use` → OpenAI `tool_calls`: broken, the mapping does not exist

**What the Go original does** (`omega/internal/bridge/anthropic.go`):
- Assistant message with an Anthropic `tool_use` block (`id`, `name`, `input`) is converted into an OpenAI `tool_calls` entry: `{"id": block.ID, "type":"function", "function": {"name": block.Name, "arguments": <the raw input bytes as a string>}}` — the block's own id is preserved so the matching `tool_result` can name it (`anthropic.go`, `anthropicToOpenAI`, the `case "tool_use":` arm).
- The answer comes back the other way: `tool_calls` in the chat answer become Anthropic `tool_use` content blocks with `input` decoded from the arguments string (`anthropicArgsObject`), `stop_reason` mapped from the finish reason (`tool_calls` → `tool_use`), and `id` carried through — the Go test asserts `content[0].type == "tool_use"`, `name == "get_weather"`, and `input` == `{"city":"Lagos"}`.

**What the Rust port does:** nothing. `/v1/messages` → `handle_chat` → `prepare_chat` (`server.rs:2295-2363`): model is read, `invalid_conversation` accepts roles `system/user/assistant/tool/developer` (`server.rs:4501-4541`), and `sanitize_tool_call_arguments` (`server.rs:2322`, `sanitize.rs`) is applied. `sanitize_tool_call_arguments` only rewrites OpenAI `tool_calls[].function.arguments` in an already-OpenAI body (`sanitize.rs:34-74`, `sanitize_messages` looks for the literal key `"tool_calls"`). An Anthropic assistant message carrying `[{"type":"tool_use","id":...,"name":...,"input":{...}}]` has no `tool_calls` key, so it is left byte-for-byte alone — and forwarded verbatim to the upstream.

**What breaks:** the OpenAI chat endpoint never sees `tool_calls`. The `tool_use` block rides through as raw content — the provider either rejects the body (400) or answers with text, and the entire tool-calling round trip silently fails. In the response direction, the chat answer is relayed raw (buffered: `server.rs:2097-2102` with `annotate_upstream_model`; streamed: `server.rs:2073-2095`) — never wrapped into the Messages envelope with `tool_use` blocks, `input` as an object, `stop_reason: "tool_use"`, or `id` (the clients in Go's test verify content[0].type == "tool_use"). In the Rust port, a tool-calling round trip silently fails/breaks.

`sanitize_tool_call_arguments` also never re-encodes Anthropic's `tool_use.input` (an object in the body) — it only normalizes OpenAI's string-arguments form.

## Finding 2 — `tool_result` → tool message: broken, the mapping does not exist

**What the Go original does:** an Anthropic user message with a `tool_result` block (`tool_use_id`, `content` as string or text blocks) becomes `{"role":"tool","tool_call_id": callID, "content": body}` (`anthropic.go`, `case "tool_result":`, which also falls back to the block's own `id` for hand-written blocks and joins nested text blocks with `\n` via `anthropicToolResultText`).

**What the Rust port does:** nothing. The block is not parsed, not converted, and not placed in a separate message: an Anthropic user message `[{"type":"tool_result","tool_use_id":"call_0","content":"31C"}]` rides along untouched in the `messages` array. `invalid_conversation` checks only the `role` field, so the raw block passes validation and the upstream sees a user message whose content contains raw Anthropic tool_result blocks (type: "tool_result") — no OpenAI tool message; the provider either rejects or sees garbage; the tool result never reaches the model.

**What breaks:** exactly the second half of the round trip that finding 1's request side skips — the model never learns the tool's answer. (Note the Gemini surface in `gemini.rs` does have the analog: `functionResponse` parts become `role:"tool"` messages with `tool_call_id` (gemini.rs:306-321), but that mapping keys its synthetic `tool_call_id` by tool *name* and is only for the Gemini surface, not `/v1/messages`.)

## Finding 3 — `tool_choice`: never translated; worse, it is forwarded verbatim and poisons the request

**What the Go original does:** no tool_choice handling either — the Go `anthropicRequest` has no `tool_choice` field and `anthropicToOpenAI` builds the payload from scratch, so the field is silently dropped. The constraint is lost but the request still goes out in a valid shape (and the Gemini surface translates its knob: `functionCallingConfig.mode` → `tool_choice`, AUTO→`auto`, ANY→`required`, NONE→`none`, gemini.rs:509-516; the Responses surface maps its own vocabulary in `responses_surface.rs:377-383`).

**What the Rust port does:** the body is forwarded verbatim (only `rewrite_model` rewrites the model field, `server.rs:2415`, in `forward_chat`), so an Anthropic `tool_choice` field — `{"type":"auto"}`, `{"type":"any"}`, `{"type":"tool","name":"get_weather"}`, `{"type":"none"}` — reaches the OpenAI chat endpoint unchanged. That vocabulary does not exist there: the OpenAI chat shape is the string `"auto"` / `"required"` / `"none"`, or `{"type":"function","function":{"name":"x"}}`.

**What breaks:** the tool_choice contract is not translated (nor dropped, like Go — which silently keeps the request valid); the provider receives an unknown shape and answers 400 / an invalid_request_error the caller never intended, or ignores the constraint. Claude Code's "must call this tool" semantics — the whole point of the Anthropic `tool_choice` — never survive the bridge.

---

## Contrast: what the Rust port does get right elsewhere

- The Gemini surface translates tools correctly in both directions (functionCall/functionResponse → tool_calls/tool messages, `toolConfig` → `tool_choice`, `tools` → OpenAI function tools, `openai_to_gemini` + `StreamGemini` for answers), so the crate demonstrably has the machinery and the discipline for tool-use translation. The Anthropic surface is the one surface that has none of it.
- `/v1/messages` does get one Anthropic-specific piece: the 401 envelope (`anthropic_error`, gemini.rs:60-75, used at server.rs:1923-1927). Nothing else.
