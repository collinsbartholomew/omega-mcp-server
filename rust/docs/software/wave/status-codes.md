# Wave — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Wave Terminal is an open-source app whose AI chat runs
through its own Go HTTP clients. This table records (a) the config-file error
statuses (`ConfigError`) it accumulates while parsing `settings.json` and friends,
(b) the HTTP statuses its three provider backends (OpenAI Responses, OpenAI Chat,
Anthropic, Gemini) consume and how each maps to an error string, and (c) the stop
/error taxonomies the chat runtime exposes to the UI. Read from the source
(`pkg/wconfig`, `pkg/aiusechat`, `schema/`).

## Status codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `json syntax error at line %d, col %d: %v` | A config part (settings.json, waveai.json, presets/ai.json, connections.json, backgrounds.json, widgets.json) failed to parse; collected into `FullConfigType.ConfigErrors` | Error | Fix the file; unparseable parts are skipped, not fatal | waveterm `pkg/wconfig/settingsconfig.go` (`readConfigHelper`). The parts are the JSON tags on `FullConfigType`; `schema/aipresets.json` exists in the repo but no field carries the `aipresets` tag, so the Go loader never reads that path |
| `json syntax error at line %d, col %d: probably an extra trailing comma: %v` | Same, when the byte before the error offset is `,` after `}` | Error | Remove the trailing comma (JSON, not JSONC) | waveterm `pkg/wconfig/settingsconfig.go` (`isTrailingCommaError`) |
| `ENOENT` on a config file | Missing file is *not* an error — `readConfigHelper` only records non-`IsNotExist` read errors | Info | Do not treat absence as failure | waveterm `pkg/wconfig/settingsconfig.go` (`readConfigHelper`) |
| HTTP 200 + `Content-Type: text/event-stream` | The only accepted streaming response from the OpenAI/Anthropic backends | Info | Proceed to SSE decode | waveterm `pkg/aiusechat/openai/openai-backend.go`, `anthropic/anthropic-backend.go` |
| HTTP 200 but not `text/event-stream` | Treated as an error before decoding | Error | The endpoint is not a streaming endpoint — check `ai:endpoint`/`ai:apitype` | waveterm `pkg/aiusechat/openai/openai-backend.go` (line 550) |
| Any non-200 (OpenAI) | `openai <status-line>: <error.message>` when the body parses as `{error:{message}}`, else `openai <status-line>: <body truncated to 120>` | Error | Read the code after "openai " | waveterm `pkg/aiusechat/openai/openai-backend.go` (`parseOpenAIHTTPError`) |
| HTTP 400 on OpenAI with a reasoning summary | One automatic retry with the summary removed, when `isReasoningSummaryError(body)`; the model key is remembered in `reasoningSummaryDisabled` so later requests skip it | Info (self-healing) | Do not yourself retry — the client already did | waveterm `pkg/aiusechat/openai/openai-backend.go` (`sendOpenAIRequest`) |
| Any non-200 (Anthropic) | `anthropic <status-line>: <error.message>`, else `anthropic <status-line>: <trimmed body>` or the literal `unknown error` when the body is empty | Error | Same shape, "anthropic" prefix | waveterm `pkg/aiusechat/anthropic/anthropic-backend.go` (`parseAnthropicHTTPError`, lines 381-398) |
| Any non-200 (Gemini) | `Gemini API error (<code>): <message>` when the body parses as `{error:{code,message}}`, else `API returned status <code>: <body truncated to 120>` | Error | Two different shapes — distinguish by prefix | waveterm `pkg/aiusechat/gemini/gemini-backend.go` (lines 245-255) |
| `StopKindError` / `ErrorType "protocol"` | SSE ended (EOF) without a completion event → `stream ended unexpectedly without completion` | Error | Re-run the turn; the stream was truncated | waveterm `pkg/aiusechat/openai/openai-backend.go`; kinds in `pkg/aiusechat/uctypes/uctypes.go` |
| `StopKindError` / `ErrorType "stream"` | Transport error mid-stream (decode failure after bytes flowed) | Error | Do not replay tokens already shown | waveterm `pkg/aiusechat/openai/openai-backend.go`, `gemini/gemini-backend.go` |
| `StopKindCanceled` / `ErrorType "client_disconnect"` | The SSE connection (browser side) broke; partial text is kept | Warning | Keep partial output; do not retry automatically | waveterm `pkg/aiusechat/openai/openai-backend.go`, `gemini/gemini-backend.go` |
| `StopKindCanceled` / `ErrorType "cancelled"` | Context cancelled (`request cancelled`) | Warning | Normal on user cancel | waveterm `pkg/aiusechat/gemini/gemini-backend.go` |
| `StopKindContent` / `ErrorType "blocked"` | Gemini `promptFeedback.blockReason` set → `Content blocked: <reason>` | Error | Rephrase; the request never produced content | waveterm `pkg/aiusechat/gemini/gemini-backend.go` |
| Stop reason kinds | `done`, `tool_use`, `max_tokens`, `content_filter`, `canceled`, `error`, `pause_turn` (string constants) | Info | Map to UI state; `tool_use` means the loop continues | waveterm `pkg/aiusechat/uctypes/uctypes.go` (lines 212-218) |
| `unsupported API type: %s` | `GetBackendByAPIType` got an `ai:apitype` outside `openai-responses`, `openai-chat`, `anthropic` (messages) and Google Gemini | Error | Valid values are constrained by `schema/waveai.json` | waveterm `pkg/aiusechat/usechat-backend.go` |
| `invalid AI mode: %s` | `ai:preset`/`waveai:defaultmode` names a mode absent from the merged `waveai.json` | Error | Fix the preset name; config is re-watched live | waveterm `pkg/aiusechat/usechat-mode.go` (line 225) |
| `ai:model is required` / `ai:apitoken is required` / `ai:endpoint is required` | Gemini backend pre-flight validation of the resolved AI mode config | Error | Populate the mode; Gemini needs all three | waveterm `pkg/aiusechat/gemini/gemini-backend.go` (lines 62-68) |
| `invalid ai:endpoint URL: %w` | The resolved endpoint is not a parseable URL | Error | Fix `ai:endpoint` | waveterm `pkg/aiusechat/gemini/gemini-backend.go` (line 32) |
| `invalid proxy URL: %w` | `ai:proxyurl` failed to parse when building the HTTP client | Error | Fix `ai:proxyurl` | waveterm `pkg/aiusechat/aiutil/aiutil.go` (`MakeHTTPClient`) |
| `file part missing both url and data` / `unsupported URL protocol in file part: %s` / `text/plain file part missing data` / `dropping text/plain file with URL (must be fetched and converted to data)` | Attachment validation for images/text in a request | Error | Attachments must be data: or http(s) URLs, or raw bytes | waveterm `pkg/aiusechat/aiutil/aiutil.go` |
| `tool not found` (ToolUseStatusError) | A model called a tool name with no registered definition | Error | Register the tool or the call fails visibly | waveterm `pkg/aiusechat/aiutil/aiutil.go` (`CreateToolUseData`) |
| `failed to parse tool arguments: %v` | Tool call arguments were not valid JSON | Error | The model emitted malformed JSON | waveterm `pkg/aiusechat/aiutil/aiutil.go` |
| `chat not found: %s` | `RunChatStep` (all backends) was given an unknown chat id | Error | Session lookup failed; start a new chat | waveterm `pkg/aiusechat/openai/openai-backend.go` (line 426), `anthropic` (412), `gemini` (193) |
| `API type mismatch: chat has %s, chatOpts has %s` | A continue/cont request was sent to a different backend API type than the chat was created with | Error | Do not resume across API types | waveterm `pkg/aiusechat/openai/openai-backend.go` (line 493) |
| `model mismatch: chat has %s, chatOpts has %s` | Continuation used a different model than the original chat | Error | Resume with the same model | waveterm `pkg/aiusechat/openai/openai-backend.go` (line 496) |
| `API version mismatch: chat has %s, chatOpts has %s` | Continuation used a different `ai:apiversion` (Azure-style) | Error | Keep the API version stable across a conversation | waveterm `pkg/aiusechat/openai/openai-backend.go` (line 499) |
| `cannot continue with a different model, model:%q, cont-model:%q` | A `cont` response tried to switch models mid-continuation | Error | Keep the model stable | waveterm `pkg/aiusechat/openai/openai-backend.go` (line 512) |
| `function call with callId %s not found in chat %s` | Update/remove targeted a call id the chat does not have | Error | Internal bookkeeping error | waveterm `pkg/aiusechat/openai/openai-backend.go` (line 451) |
| `expected OpenAIChatMessage, got %T` / `expected anthropicChatMessage, got %T` / `expected GeminiChatMessage, got %T` | A stored message was not the backend's native type when converting tool results | Error | Session corruption; backend mismatch | waveterm `pkg/aiusechat/openai/openai-backend.go` (522), `anthropic` (446), `gemini` (216) |
| `sse handler is nil` | `RunChatStep` called without an SSE handler (all backends) | Error | Programming error | waveterm `pkg/aiusechat/openai/openai-backend.go` (482), `anthropic` (406), `gemini` (187) |

## Not established

- **The `schema/settings.json` file validates the app's settings shape**, but the
  Go code shown (`pkg/wconfig`) unmarshals with `encoding/json` and collects parse
  errors; no schema-validation error surface (e.g. a validator rejecting unknown
  keys) was found in the paths read. Whether the frontend validates against the
  JSON schema is not established.
- **Cody/Wave "Wave AI" HTTP status codes for the OpenAI Chat Completions backend
  (`pkg/aiusechat/openaichat`)** were not fetched separately — the shared shapes
  above come from the Responses backend and the two other backends.