//! Rust port of Go file `internal/bridge/anthropic.go` - the Anthropic
//! Messages API surface Claude Code speaks.
//!
//! Claude Code's own custom-provider support is limited to
//! ANTHROPIC_BASE_URL/ANTHROPIC_AUTH_TOKEN, which requires an
//! Anthropic-compatible endpoint: this is it. Requests are translated into
//! the same chat-completions path the OpenAI, Responses and Gemini surfaces
//! already share, and answers are translated back - buffered in the Messages
//! envelope, streamed in Anthropic's SSE vocabulary (`message_start` …
//! `message_stop`) - with the same account rotation, cooldowns and limit
//! awareness as the OpenAI surface.
//!
//! The shape mirrors [`crate::responses_surface`]: translate the surface
//! request, feed [`Server::prepare_chat`] (model resolution, conversation
//! validation, argument sanitisation, payload measurement) and
//! [`Server::forward_chat`] (rotation, limits, benches), then translate the
//! answer back. The translated chat body keeps the CLIENT-ASKED model id -
//! exactly what `responses_to_chat` does - and `forward_chat`'s
//! `rewrite_model` swaps in the provider id for the upstream call.

use std::collections::{BTreeMap, VecDeque};
use std::io::Read;

use crate::catalog::{JsonValue, object_get, parse_json_value};
use crate::http::{Request, Response};
use crate::server::{
    ChatChunk, ForwardError, Server, blocked_message, limit_message_with_reason, reader_of,
    retry_after_header, take_body,
};
use crate::upstream::{random_token, relayable_body, upstream_error_message};
use crate::verdict::StreamTap;

/// The subset of POST /v1/messages the bridge needs. The fields Go does not
/// parse (`stop_sequences`, `tool_choice`, `temperature`, `top_p`,
/// `metadata`, …) are deliberately NOT read: Go drops them, and the port
/// drops them the same way (ANTHROPIC-PORT-PLAN.md §7.2). Unknown fields are
/// ignored by the reader rather than rejected, so newer clients keep working.
struct AnthropicRequest {
    model: String,
    /// The top-level system prompt: a plain string or an array of text
    /// blocks. Absent and explicit null are the same thing: no system.
    system: Option<JsonValue>,
    messages: Vec<AnthropicMessage>,
    max_tokens: i64,
    stream: bool,
    tools: Vec<AnthropicTool>,
}

struct AnthropicMessage {
    role: String,
    /// A plain string or an array of blocks; kept raw for [`anthropic_blocks`].
    content: JsonValue,
}

struct AnthropicTool {
    name: String,
    description: String,
    /// Raw, like Go's `json.RawMessage`: absent differs from an explicit
    /// null, and an empty schema reads as the default object schema.
    input_schema: Option<JsonValue>,
}

/// One block of a message's content. The content field accepts either a
/// plain string or an array of blocks, which is why every shape lives here.
#[derive(Default)]
struct AnthropicBlock {
    block_type: String,
    text: String,
    /// tool_use / tool_result carry these.
    id: String,
    name: String,
    input: Option<JsonValue>,
    tool_use_id: String,
    /// tool_result carries a nested content (string or block array).
    content: Option<JsonValue>,
    /// image blocks.
    source: Option<AnthropicImageSource>,
}

struct AnthropicImageSource {
    #[allow(dead_code)]
    source_type: String,
    media_type: String,
    data: String,
    url: String,
}

/// parse_anthropic_request decodes the Messages body. Go's `json.Unmarshal`
/// into `anthropicRequest` is strict about the types it reads: a field of
/// the wrong type fails the WHOLE parse, and the handler answers its
/// "request is not valid JSON" for it. The same strictness is kept here so
/// both surfaces refuse the same body the same way.
fn parse_anthropic_request(body: &[u8]) -> Option<AnthropicRequest> {
    let root = parse_json_value(body)?;
    let object = root.as_object()?;
    let model = match object_get(object, "model") {
        None | Some(JsonValue::Null) => String::new(),
        Some(JsonValue::String(text)) => text.clone(),
        Some(_) => return None,
    };
    let system = match object_get(object, "system") {
        None | Some(JsonValue::Null) => None,
        Some(value) => Some(value.clone()),
    };
    let messages = match object_get(object, "messages") {
        None => Vec::new(),
        Some(JsonValue::Array(items)) => {
            let mut messages = Vec::with_capacity(items.len());
            for item in items {
                let entries = item.as_object()?;
                messages.push(AnthropicMessage {
                    role: string_field(entries, "role")?,
                    content: object_get(entries, "content").cloned().unwrap_or(JsonValue::Null),
                });
            }
            messages
        }
        Some(_) => return None,
    };
    let max_tokens = match object_get(object, "max_tokens") {
        None | Some(JsonValue::Null) => 0,
        Some(value @ JsonValue::Number(_)) => value.as_i64().unwrap_or_default(),
        Some(_) => return None,
    };
    let stream = match object_get(object, "stream") {
        None | Some(JsonValue::Null) => false,
        Some(JsonValue::Bool(value)) => *value,
        Some(_) => return None,
    };
    let tools = match object_get(object, "tools") {
        None => Vec::new(),
        Some(JsonValue::Array(items)) => {
            let mut tools = Vec::with_capacity(items.len());
            for item in items {
                let entries = item.as_object()?;
                tools.push(AnthropicTool {
                    name: string_field(entries, "name")?,
                    description: string_field(entries, "description")?,
                    input_schema: object_get(entries, "input_schema").cloned(),
                });
            }
            tools
        }
        Some(_) => return None,
    };
    Some(AnthropicRequest {
        model,
        system,
        messages,
        max_tokens,
        stream,
        tools,
    })
}

/// string_field reads a string field the way Go's decoder reads one into a
/// string: absent and null are the empty string, a string is its own value,
/// anything else fails the parse.
fn string_field(
    entries: &[(String, JsonValue)],
    key: &str,
) -> Option<String> {
    match object_get(entries, key) {
        None | Some(JsonValue::Null) => Some(String::new()),
        Some(JsonValue::String(text)) => Some(text.clone()),
        Some(_) => None,
    }
}

/// anthropic_blocks normalises a message content: an absent field or an
/// explicit null reads as no blocks, a JSON string is one text block (the
/// empty string is no blocks), and an array is the blocks. Anything else is
/// the caller's bug and reads as Go's "content: %w" error.
fn anthropic_blocks(raw: &JsonValue) -> Result<Vec<AnthropicBlock>, String> {
    match raw {
        JsonValue::Null => Ok(Vec::new()),
        JsonValue::String(text) => {
            if text.is_empty() {
                Ok(Vec::new())
            } else {
                Ok(vec![AnthropicBlock {
                    block_type: "text".to_string(),
                    text: text.clone(),
                    ..Default::default()
                }])
            }
        }
        JsonValue::Array(items) => {
            let mut blocks = Vec::with_capacity(items.len());
            for item in items {
                blocks.push(parse_block(item).map_err(|reason| format!("content: {reason}"))?);
            }
            Ok(blocks)
        }
        other => Err(format!(
            "content: a message content is neither a string nor an array of blocks: {}",
            other.to_json()
        )),
    }
}

/// parse_block decodes one content block. Go unmarshals into
/// `anthropicContentBlock`, so a field of the wrong type fails the whole
/// content; the same strictness is kept, with the error text left for the
/// caller to wrap ("content: %w" / "system content: %w").
fn parse_block(value: &JsonValue) -> Result<AnthropicBlock, String> {
    let entries = value.as_object().ok_or_else(|| {
        format!(
            "a content block is not an object: {}",
            value.to_json()
        )
    })?;
    let mut block = AnthropicBlock::default();
    block.block_type = string_field(entries, "type").ok_or("a block type is not a string")?;
    block.text = string_field(entries, "text").ok_or("a block text is not a string")?;
    block.id = string_field(entries, "id").ok_or("a block id is not a string")?;
    block.name = string_field(entries, "name").ok_or("a block name is not a string")?;
    block.input = object_get(entries, "input").cloned();
    block.tool_use_id =
        string_field(entries, "tool_use_id").ok_or("a block tool_use_id is not a string")?;
    block.content = object_get(entries, "content").cloned();
    block.source = match object_get(entries, "source") {
        None | Some(JsonValue::Null) => None,
        Some(JsonValue::Object(source)) => Some(AnthropicImageSource {
            source_type: string_field(source, "type").ok_or("a source type is not a string")?,
            media_type: string_field(source, "media_type")
                .ok_or("a source media_type is not a string")?,
            data: string_field(source, "data").ok_or("a source data is not a string")?,
            url: string_field(source, "url").ok_or("a source url is not a string")?,
        }),
        Some(other) => {
            return Err(format!(
                "a block source is not an object: {}",
                other.to_json()
            ))
        }
    };
    Ok(block)
}

/// anthropic_tool_result_text flattens a tool_result's content to the tool
/// message body: a string is itself, a block array joins its non-empty texts
/// with newlines, and nothing reads as the empty string.
fn anthropic_tool_result_text(raw: &JsonValue) -> Result<String, String> {
    match raw {
        JsonValue::Null => Ok(String::new()),
        JsonValue::String(text) => Ok(text.clone()),
        JsonValue::Array(items) => {
            let mut parts: Vec<String> = Vec::new();
            for item in items {
                let block = parse_block(item).map_err(|reason| format!("content: {reason}"))?;
                if !block.text.is_empty() {
                    parts.push(block.text);
                }
            }
            Ok(parts.join("\n"))
        }
        other => Err(format!("content: {}", other.to_json())),
    }
}

/// anthropic_tools_to_openai converts Anthropic function tools to the chat
/// shape. The description is ALWAYS present (empty string when absent),
/// matching Go's unconditional map entry; an absent input_schema reads as the
/// default object schema.
fn anthropic_tools_to_openai(tools: &[AnthropicTool]) -> Vec<JsonValue> {
    let mut out = Vec::new();
    for tool in tools {
        if tool.name.is_empty() {
            continue;
        }
        let schema = match &tool.input_schema {
            None => JsonValue::obj(vec![
                ("type", JsonValue::str("object")),
                ("properties", JsonValue::obj(vec![])),
            ]),
            Some(value) => value.clone(),
        };
        out.push(JsonValue::obj(vec![
            ("type", JsonValue::str("function")),
            (
                "function",
                JsonValue::obj(vec![
                    ("name", JsonValue::str(tool.name.as_str())),
                    (
                        "description",
                        JsonValue::str(tool.description.as_str()),
                    ),
                    ("parameters", schema),
                ]),
            ),
        ]));
    }
    out
}

/// append_system turns the top-level system prompt (a string or a block
/// array) into leading system messages: one per non-empty text.
fn append_system(request: &AnthropicRequest, messages: &mut Vec<JsonValue>) -> Result<(), String> {
    let Some(raw) = request.system.as_ref() else {
        return Ok(());
    };
    match raw {
        // Go unmarshals null into no blocks, which appends nothing.
        JsonValue::Null => Ok(()),
        JsonValue::String(text) => {
            if !text.is_empty() {
                messages.push(JsonValue::obj(vec![
                    ("role", JsonValue::str("system")),
                    ("content", JsonValue::str(text.as_str())),
                ]));
            }
            Ok(())
        }
        JsonValue::Array(items) => {
            for item in items {
                let block =
                    parse_block(item).map_err(|reason| format!("system content: {reason}"))?;
                if !block.text.is_empty() {
                    messages.push(JsonValue::obj(vec![
                        ("role", JsonValue::str("system")),
                        ("content", JsonValue::str(block.text.as_str())),
                    ]));
                }
            }
            Ok(())
        }
        other => Err(format!("system content: {}", other.to_json())),
    }
}

/// anthropic_to_chat converts a Messages request into an OpenAI
/// chat-completions body. The model field keeps the id the client ASKED
/// for - `prepare_chat` resolves it and `forward_chat`'s `rewrite_model`
/// swaps in the provider id - exactly the path `responses_to_chat` takes.
fn anthropic_to_chat(request: &AnthropicRequest, stream: bool) -> Result<String, String> {
    let mut messages: Vec<JsonValue> = Vec::new();
    append_system(request, &mut messages)?;
    for message in &request.messages {
        let role = message.role.as_str();
        if role != "user" && role != "assistant" {
            return Err(format!("unsupported role \"{role}\""));
        }
        let blocks = anthropic_blocks(&message.content)?;
        let mut texts: Vec<String> = Vec::new();
        let mut images: Vec<JsonValue> = Vec::new();
        let mut tool_calls: Vec<JsonValue> = Vec::new();
        for block in &blocks {
            match block.block_type.as_str() {
                "text" => texts.push(block.text.clone()),
                "image" => {
                    let Some(source) = block.source.as_ref() else {
                        continue;
                    };
                    let mut url = source.url.clone();
                    if url.is_empty() && !source.data.is_empty() {
                        url = format!("data:{};base64,{}", source.media_type, source.data);
                    }
                    if url.is_empty() {
                        continue;
                    }
                    images.push(JsonValue::obj(vec![
                        ("type", JsonValue::str("image_url")),
                        ("image_url", JsonValue::obj(vec![("url", JsonValue::str(url))])),
                    ]));
                }
                "tool_use" => {
                    // The arguments are a JSON *string* on the OpenAI wire
                    // even though Anthropic carries an object: the raw JSON
                    // is stringified, never re-encoded. An empty or absent
                    // input reads as the empty object.
                    let arguments = match &block.input {
                        None => "{}".to_string(),
                        Some(value) => value.to_json(),
                    };
                    tool_calls.push(JsonValue::obj(vec![
                        ("id", JsonValue::str(block.id.as_str())),
                        ("type", JsonValue::str("function")),
                        (
                            "function",
                            JsonValue::obj(vec![
                                ("name", JsonValue::str(block.name.as_str())),
                                ("arguments", JsonValue::str(arguments)),
                            ]),
                        ),
                    ]));
                }
                "tool_result" => {
                    // Anthropic names the answered call tool_use_id; fall
                    // back to the block's own id for a hand-written block.
                    // The error is ignored exactly as Go ignores it at the
                    // call site: an unreadable content reads as an empty
                    // body, and the turn still travels.
                    let call_id = if block.tool_use_id.is_empty() {
                        block.id.as_str()
                    } else {
                        block.tool_use_id.as_str()
                    };
                    let body = anthropic_tool_result_text(
                        block.content.as_ref().unwrap_or(&JsonValue::Null),
                    )
                    .unwrap_or_default();
                    // Appended IMMEDIATELY as its own message, not batched
                    // with the message assembly.
                    messages.push(JsonValue::obj(vec![
                        ("role", JsonValue::str("tool")),
                        ("tool_call_id", JsonValue::str(call_id)),
                        ("content", JsonValue::str(body)),
                    ]));
                }
                // Unknown block types ride through as nothing, as in Go.
                _ => {}
            }
        }
        if role == "assistant" {
            let mut fields: Vec<(&str, JsonValue)> =
                vec![("role", JsonValue::str("assistant"))];
            let joined = texts.join("");
            if !joined.is_empty() {
                fields.push(("content", JsonValue::str(joined)));
            }
            if !tool_calls.is_empty() {
                fields.push(("tool_calls", JsonValue::Array(tool_calls)));
            }
            // An assistant message with neither content nor tool calls is
            // dropped: the providers refuse the empty shape.
            if fields.len() > 1 {
                messages.push(JsonValue::obj(fields));
            }
        } else if images.is_empty() && !texts.is_empty() {
            // The fast path: text only, no image parts to carry.
            messages.push(JsonValue::obj(vec![
                ("role", JsonValue::str("user")),
                ("content", JsonValue::str(texts.join(""))),
            ]));
        } else {
            let mut content: Vec<JsonValue> = images;
            for text in &texts {
                content.push(JsonValue::obj(vec![
                    ("type", JsonValue::str("text")),
                    ("text", JsonValue::str(text)),
                ]));
            }
            if !content.is_empty() {
                messages.push(JsonValue::obj(vec![
                    ("role", JsonValue::str("user")),
                    ("content", JsonValue::Array(content)),
                ]));
            }
        }
    }
    if messages.is_empty() {
        return Err("no messages".to_string());
    }
    let mut payload: Vec<(&str, JsonValue)> = vec![
        ("model", JsonValue::str(request.model.as_str())),
        ("messages", JsonValue::Array(messages)),
    ];
    if request.max_tokens > 0 {
        payload.push(("max_tokens", JsonValue::num(request.max_tokens)));
    }
    if stream {
        payload.push(("stream", JsonValue::Bool(true)));
        payload.push((
            "stream_options",
            JsonValue::obj(vec![("include_usage", JsonValue::Bool(true))]),
        ));
    }
    let tools = anthropic_tools_to_openai(&request.tools);
    if !tools.is_empty() {
        payload.push(("tools", JsonValue::Array(tools)));
    }
    Ok(JsonValue::Object(
        payload
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
    .to_json())
}

/// anthropic_error renders the Anthropic error envelope so Claude Code can
/// parse auth failures, invalid requests, and other errors. It is Go's
/// `writeAnthropicError` shape: `{"type":"error","error":{"type":…,"message":…}}`.
/// This surface owns it now (it was the crate's only Anthropic-specific
/// function, and it belongs with the surface that renders it).
pub(crate) fn anthropic_error(status: u16, err_type: &str, message: &str) -> Response {
    Response::json(
        status,
        &JsonValue::obj(vec![
            ("type", JsonValue::str("error")),
            (
                "error",
                JsonValue::obj(vec![
                    ("type", JsonValue::str(err_type)),
                    ("message", JsonValue::str(message)),
                ]),
            ),
        ])
        .to_json(),
    )
}

/// anthropic_args_object unwraps the OpenAI arguments string into the JSON
/// object Anthropic's tool_use.input expects, defaulting to `{}` for an empty
/// or invalid payload.
fn anthropic_args_object(raw: Option<&JsonValue>) -> JsonValue {
    match raw {
        // Absent, and an explicit null: Go reads null as a no-op on the
        // string unmarshal, leaving the raw bytes empty, which is the {}.
        None | Some(JsonValue::Null) => JsonValue::obj(vec![]),
        // The OpenAI wire format carries the arguments as a JSON string, so
        // the value is the quoted form: decode one layer to reach the object.
        Some(JsonValue::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return JsonValue::obj(vec![]);
            }
            parse_json_value(trimmed.as_bytes()).unwrap_or_else(|| JsonValue::obj(vec![]))
        }
        // A provider that already sent an object passes it through.
        Some(other) => other.clone(),
    }
}

/// openai_to_anthropic converts a buffered chat-completions answer into the
/// Messages envelope, including tool_use blocks. The parse is LENIENT, as
/// Go's is: a body that reads as nothing answers an empty envelope with
/// `end_turn` rather than an error — the Messages shape is still the shape.
fn openai_to_anthropic(body: &[u8], model: &str) -> String {
    let mut content: Vec<JsonValue> = Vec::new();
    let mut stop_reason = "end_turn";
    let mut input_tokens = 0i64;
    let mut output_tokens = 0i64;
    if let Some(root) = parse_json_value(body) {
        if let Some(choice) = root
            .get("choices")
            .and_then(|choices| choices.as_array())
            .and_then(|choices| choices.first())
        {
            let message = choice.get("message");
            let text = message
                .and_then(|message| message.get("content"))
                .and_then(|content| content.as_string())
                .unwrap_or_default()
                .to_string();
            if !text.is_empty() {
                content.push(JsonValue::obj(vec![
                    ("type", JsonValue::str("text")),
                    ("text", JsonValue::str(text)),
                ]));
            }
            if let Some(calls) = message
                .and_then(|message| message.get("tool_calls"))
                .and_then(|calls| calls.as_array())
            {
                for call in calls {
                    let function = call.get("function");
                    // The tool arguments arrive as a JSON *string*; Anthropic
                    // expects input to be an object.
                    content.push(JsonValue::obj(vec![
                        ("type", JsonValue::str("tool_use")),
                        (
                            "id",
                            JsonValue::str(
                                call.get("id")
                                    .and_then(|id| id.as_string())
                                    .unwrap_or_default(),
                            ),
                        ),
                        (
                            "name",
                            JsonValue::str(
                                function
                                    .and_then(|function| function.get("name"))
                                    .and_then(|name| name.as_string())
                                    .unwrap_or_default(),
                            ),
                        ),
                        (
                            "input",
                            anthropic_args_object(function.and_then(|f| f.get("arguments"))),
                        ),
                    ]));
                }
            }
            // The buffered map has NO `stop` case — `stop` keeps the default
            // `end_turn`, and `content_filter` says `stop_sequence` here
            // while the streaming map says `refusal`. The divergence is Go's
            // own (its switch vs its finishReasonMap); the port reproduces
            // both exactly (ANTHROPIC-PORT-PLAN.md §7.1).
            match choice
                .get("finish_reason")
                .and_then(|reason| reason.as_string())
                .unwrap_or_default()
            {
                "length" => stop_reason = "max_tokens",
                "tool_calls" => stop_reason = "tool_use",
                "content_filter" => stop_reason = "stop_sequence",
                _ => {}
            }
        }
        if let Some(usage) = root.get("usage") {
            input_tokens = usage
                .get("prompt_tokens")
                .and_then(|v| v.as_i64())
                .unwrap_or_default();
            output_tokens = usage
                .get("completion_tokens")
                .and_then(|v| v.as_i64())
                .unwrap_or_default();
        }
    }
    JsonValue::obj(vec![
        ("id", JsonValue::str(format!("msg_{}", random_token()))),
        ("type", JsonValue::str("message")),
        ("role", JsonValue::str("assistant")),
        ("model", JsonValue::str(model)),
        ("content", JsonValue::Array(content)),
        ("stop_reason", JsonValue::str(stop_reason)),
        ("stop_sequence", JsonValue::Null),
        (
            "usage",
            JsonValue::obj(vec![
                ("input_tokens", JsonValue::num(input_tokens)),
                ("output_tokens", JsonValue::num(output_tokens)),
            ]),
        ),
    ])
    .to_json()
}

/// anthropic_status keeps a provider-side status that the Messages API has a
/// name for and folds everything else into 502.
fn anthropic_status(status: u16) -> u16 {
    match status {
        400 | 401 | 403 | 404 | 429 => status,
        503 => 502,
        status if status >= 500 => 502,
        _ => status,
    }
}

/// anthropic_error_type names the Anthropic error classes.
fn anthropic_error_type(status: u16) -> &'static str {
    match status {
        400 => "invalid_request_error",
        401 => "authentication_error",
        403 => "permission_error",
        404 => "not_found_error",
        429 => "rate_limit_error",
        _ => "api_error",
    }
}

/// finishReasonMap translates the upstream finish reason to Anthropic's
/// stop_reason vocabulary; an unmapped reason keeps the current value. Note
/// the divergence from the buffered map: `content_filter` is `refusal` here
/// but `stop_sequence` buffered — Go's own inconsistency, reproduced exactly
/// (ANTHROPIC-PORT-PLAN.md §7.1).
fn finish_reason_map(reason: &str) -> Option<&'static str> {
    match reason {
        "stop" => Some("end_turn"),
        "tool_calls" => Some("tool_use"),
        "length" => Some("max_tokens"),
        "content_filter" => Some("refusal"),
        _ => None,
    }
}

/// StreamAnthropic translates the upstream chat-completions SSE stream into
/// Anthropic's event protocol: message_start, content_block_start/delta/stop,
/// message_delta and message_stop. There is NO trailing `data: [DONE]` — the
/// Anthropic vocabulary ends at message_stop (unlike the Responses surface).
///
/// One counter allocates every block index, text and tool alike. The text
/// block used to be pinned to 0 while tool blocks counted from 0 too, so text
/// arriving after a tool call opened a second index 0 while another block was
/// still open — a protocol violation the client cannot parse. Blocks are
/// stopped in OPEN order: map iteration order is random, and a client that
/// renders incrementally cannot have the events arrive shuffled.
struct StreamAnthropic {
    lines: crate::upstream::SseLines<Box<dyn Read + Send>>,
    out: VecDeque<u8>,
    finished: bool,
    model: String,
    message_id: String,
    /// The single counter every block index comes from, text and tool alike.
    next_block: usize,
    /// At most one text block per stream; the first non-empty delta.content
    /// opens it, later text rides the same block.
    text_block: Option<usize>,
    /// Upstream tool-call index -> allocated Anthropic block index; later
    /// fragments of the same index reuse the open block (no second
    /// content_block_start).
    tool_blocks: BTreeMap<usize, usize>,
    /// Every block in the order it opened; content_block_stop follows this.
    open_order: Vec<usize>,
    output_tokens: i64,
    stop_reason: String,
}

impl StreamAnthropic {
    fn new(reader: Box<dyn Read + Send>, model: String, message_id: String) -> Self {
        let mut stream = StreamAnthropic {
            lines: crate::upstream::SseLines::new(reader),
            out: VecDeque::new(),
            finished: false,
            model: model.clone(),
            message_id: message_id.clone(),
            next_block: 0,
            text_block: None,
            tool_blocks: BTreeMap::new(),
            open_order: Vec::new(),
            output_tokens: 0,
            stop_reason: "end_turn".to_string(),
        };
        // The stream opens by telling the client the message exists: an
        // Anthropic client reads message_start before any block arrives. Go
        // hardcodes zero usage here; faithful port.
        stream.emit(
            "message_start",
            &JsonValue::obj(vec![
                ("type", JsonValue::str("message_start")),
                (
                    "message",
                    JsonValue::obj(vec![
                        ("id", JsonValue::str(message_id.as_str())),
                        ("type", JsonValue::str("message")),
                        ("role", JsonValue::str("assistant")),
                        ("model", JsonValue::str(model.as_str())),
                        ("content", JsonValue::Array(Vec::new())),
                        (
                            "usage",
                            JsonValue::obj(vec![
                                ("input_tokens", JsonValue::num(0)),
                                ("output_tokens", JsonValue::num(0)),
                            ]),
                        ),
                    ]),
                ),
            ]),
        );
        stream
    }

    fn pump(&mut self) -> std::io::Result<()> {
        let Some(payload) = self.lines.next_data()? else {
            self.finish_loop();
            self.finished = true;
            return Ok(());
        };
        if payload == "[DONE]" {
            self.finish_loop();
            self.finished = true;
            return Ok(());
        }
        // An unparseable payload reads as nothing and is skipped, the way Go
        // ignores an unmarshalable event rather than tearing the stream down.
        let Some(chunk) = ChatChunk::parse(&payload) else {
            return Ok(());
        };
        // The usage chunk carries the TOTAL: assignment, not accumulation.
        if let Some(usage) = chunk.usage {
            self.output_tokens = usage.completion_tokens;
        }
        for choice in &chunk.choices {
            if !choice.content.is_empty() {
                if self.text_block.is_none() {
                    let index = self.next_block;
                    self.next_block += 1;
                    self.text_block = Some(index);
                    self.open_order.push(index);
                    self.emit(
                        "content_block_start",
                        &JsonValue::obj(vec![
                            ("type", JsonValue::str("content_block_start")),
                            ("index", JsonValue::num(index as i64)),
                            (
                                "content_block",
                                JsonValue::obj(vec![
                                    ("type", JsonValue::str("text")),
                                    ("text", JsonValue::str("")),
                                ]),
                            ),
                        ]),
                    );
                }
                let index = self.text_block.expect("opened above");
                self.emit(
                    "content_block_delta",
                    &JsonValue::obj(vec![
                        ("type", JsonValue::str("content_block_delta")),
                        ("index", JsonValue::num(index as i64)),
                        (
                            "delta",
                            JsonValue::obj(vec![
                                ("type", JsonValue::str("text_delta")),
                                ("text", JsonValue::str(choice.content.as_str())),
                            ]),
                        ),
                    ]),
                );
            }
            for call in &choice.tool_calls {
                // The block for this upstream index is allocated on first
                // sight; later fragments reuse it (no second start).
                let block = match self.tool_blocks.get(&call.index) {
                    Some(block) => *block,
                    None => {
                        let index = self.next_block;
                        self.next_block += 1;
                        self.tool_blocks.insert(call.index, index);
                        self.open_order.push(index);
                        // The id and name may be empty on later fragments;
                        // the start fires only on the first sighting.
                        self.emit(
                            "content_block_start",
                            &JsonValue::obj(vec![
                                ("type", JsonValue::str("content_block_start")),
                                ("index", JsonValue::num(index as i64)),
                                (
                                    "content_block",
                                    JsonValue::obj(vec![
                                        ("type", JsonValue::str("tool_use")),
                                        ("id", JsonValue::str(call.id.as_str())),
                                        ("name", JsonValue::str(call.name.as_str())),
                                        ("input", JsonValue::obj(vec![])),
                                    ]),
                                ),
                            ]),
                        );
                        index
                    }
                };
                if !call.arguments.is_empty() {
                    self.emit(
                        "content_block_delta",
                        &JsonValue::obj(vec![
                            ("type", JsonValue::str("content_block_delta")),
                            ("index", JsonValue::num(block as i64)),
                            (
                                "delta",
                                JsonValue::obj(vec![
                                    ("type", JsonValue::str("input_json_delta")),
                                    (
                                        "partial_json",
                                        JsonValue::str(call.arguments.as_str()),
                                    ),
                                ]),
                            ),
                        ]),
                    );
                }
            }
            if !choice.finish_reason.is_empty()
                && let Some(mapped) = finish_reason_map(&choice.finish_reason)
            {
                // The reason travels with the message delta, in Anthropic's
                // vocabulary: a tool turn is not an ordinary end of turn. An
                // unmapped reason keeps the current value.
                self.stop_reason = mapped.to_string();
            }
        }
        Ok(())
    }

    fn emit(&mut self, event: &str, payload: &JsonValue) {
        self.out
            .extend(format!("event: {event}\ndata: {}\n\n", payload.to_json()).into_bytes());
    }

    /// finish_loop is the closing sequence, in the exact order: every block
    /// stopped in open order, then the message_delta carrying the stop reason
    /// and the usage, then message_stop. No trailing `data: [DONE]`.
    fn finish_loop(&mut self) {
        // Taken out so the emit calls below can borrow `self` mutably while
        // the stops are written in open order.
        let open_order = std::mem::take(&mut self.open_order);
        for block in &open_order {
            self.emit(
                "content_block_stop",
                &JsonValue::obj(vec![
                    ("type", JsonValue::str("content_block_stop")),
                    ("index", JsonValue::num(*block as i64)),
                ]),
            );
        }
        let stop_reason = std::mem::take(&mut self.stop_reason);
        let output_tokens = self.output_tokens;
        self.emit(
            "message_delta",
            &JsonValue::obj(vec![
                ("type", JsonValue::str("message_delta")),
                (
                    "delta",
                    JsonValue::obj(vec![(
                        "stop_reason",
                        JsonValue::str(stop_reason),
                    )]),
                ),
                (
                    "usage",
                    JsonValue::obj(vec![(
                        "output_tokens",
                        JsonValue::num(output_tokens),
                    )]),
                ),
            ]),
        );
        self.emit(
            "message_stop",
            &JsonValue::obj(vec![(
                "type",
                JsonValue::str("message_stop"),
            )]),
        );
    }
}

impl Read for StreamAnthropic {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        while self.out.is_empty() {
            if self.finished {
                return Ok(0);
            }
            self.pump()?;
        }
        let count = buf.len().min(self.out.len());
        for (slot, byte) in buf.iter_mut().zip(self.out.drain(..count)) {
            *slot = byte;
        }
        Ok(count)
    }
}

impl Server {
    /// handle_messages serves POST /v1/messages, the Anthropic Messages API
    /// surface Claude Code speaks: it decodes the Messages request, reuses
    /// the chat-completions executor (rotation, limits, cooldowns, auth, body
    /// cap) and translates the answer back — buffered in the Messages
    /// envelope, streamed in Anthropic's SSE vocabulary.
    pub fn handle_messages(&self, request: &Request) -> Response {
        if request.method != "POST" {
            // 405 with Allow AND the Anthropic envelope — Go's exact shape.
            let mut response = anthropic_error(405, "invalid_request_error", "POST required");
            response
                .headers
                .push(("Allow".to_string(), "POST".to_string()));
            return response;
        }
        // Check body size before parsing JSON. The cap is DATA (the corpus
        // documents Anthropic's Messages API at 128 MB —
        // rust/docs/providers/ANTHROPIC/status-codes.md), not the compiled
        // mirror of the Go constant; Go's separate "could not be read" arm
        // has no counterpart here — the HTTP layer owns body reading.
        if request.body.len() as u64 > self.max_request_body() {
            return anthropic_error(413, "invalid_request_error", "request body too large");
        }
        if request.body.iter().all(|byte| byte.is_ascii_whitespace()) {
            return anthropic_error(400, "invalid_request_error", "request body is empty");
        }
        let Some(parsed) = parse_anthropic_request(&request.body) else {
            return anthropic_error(400, "invalid_request_error", "request is not valid JSON");
        };
        if parsed.model.trim().is_empty() {
            return anthropic_error(400, "invalid_request_error", "model is required");
        }
        if parsed.messages.is_empty() {
            return anthropic_error(400, "invalid_request_error", "messages are required");
        }
        let chat_body = match anthropic_to_chat(&parsed, parsed.stream) {
            Ok(body) => body,
            Err(message) => {
                return anthropic_error(400, "invalid_request_error", &message);
            }
        };
        let call = match self.prepare_chat(chat_body.as_bytes()) {
            Ok(call) => call,
            Err(failure) => {
                // A model the bridge has served before is gated, not unknown,
                // and that is a retryable condition — Go's explicit special
                // case. anthropic_error_type(503) would say api_error, so
                // this failure is named by its code instead.
                if failure.status == 503 && failure.code == "model_unavailable" {
                    return anthropic_error(503, "overloaded_error", &failure.message);
                }
                let status = anthropic_status(failure.status);
                return anthropic_error(status, anthropic_error_type(status), &failure.message);
            }
        };
        let (account, upstream) = match self.forward_chat(&call, &request.headers) {
            Ok(forwarded) => forwarded,
            // Go's anthropic handler predates the ForwardError taxonomy;
            // these arms follow the Responses surface's mapping with
            // Anthropic's type vocabulary (ANTHROPIC-PORT-PLAN.md §4.4).
            Err(ForwardError::Limited {
                retry_after,
                reason,
            }) => {
                let mut response = anthropic_error(
                    429,
                    "rate_limit_error",
                    &limit_message_with_reason(retry_after, &reason),
                );
                if let Some(seconds) = retry_after_header(retry_after) {
                    response
                        .headers
                        .push(("Retry-After".to_string(), seconds.to_string()));
                }
                return response;
            }
            Err(ForwardError::Blocked {
                account,
                reason,
                action,
                ..
            }) => {
                // A hard block never wears a retryable shape: 503, no
                // Retry-After, the operator's action named in the message.
                return anthropic_error(
                    503,
                    "overloaded_error",
                    &blocked_message(&call.model, &account, &reason, action.as_deref(), None),
                );
            }
            Err(ForwardError::Caller(reason)) => {
                return anthropic_error(400, "invalid_request_error", &reason);
            }
            Err(ForwardError::Unavailable(message)) => {
                return anthropic_error(503, "overloaded_error", &message);
            }
        };
        if !(200..300).contains(&upstream.status) {
            // The provider's own answer is relayed in Anthropic's envelope,
            // with its Retry-After: an overload Claude Code can wait out must
            // not be translated into a message that says nothing happened.
            let after = retry_after_header(upstream.retry_after());
            let body = relayable_body(upstream.status, take_body(upstream.body)).0;
            let status = anthropic_status(upstream.status);
            let mut response = anthropic_error(
                status,
                anthropic_error_type(status),
                &upstream_error_message(&body, upstream.status),
            );
            if let Some(seconds) = after {
                response
                    .headers
                    .push(("Retry-After".to_string(), seconds.to_string()));
            }
            return response;
        }
        if !account.is_empty() {
            self.note_success(&account, &call.model);
        }
        // A client that asked for a stream, or a provider that answered with
        // one, gets the stream either way.
        let streaming = call.stream || upstream.is_event_stream();
        if streaming {
            // The record-only tap rides UNDER the translator: the provider's
            // own frames are read as they pass (never rewritten) so a
            // mid-stream error frame — NanoGPT's `finish_reason: "error"`,
            // which keeps its 200 — reaches the record and the bench decision
            // instead of being invisible to every defence. The Anthropic
            // event vocabulary is emitted on top of it.
            // The frameless-body verdict only describes a real event stream;
            // a buffered fallback completion must never bench the pair
            // (REAL-WORLD-CHAT D2).
            let event_stream = upstream.is_event_stream();
            let tapped = StreamTap::new(
                reader_of(upstream.body),
                self.stream_outcome_watch(&account, &call.model),
                event_stream,
            );
            let message_id = format!("msg_{}", random_token());
            return Response::streaming(
                200,
                vec![
                    ("Content-Type".to_string(), "text/event-stream".to_string()),
                    // Go's exact value on this surface (bare `no-cache` is
                    // the Responses surface's; ANTHROPIC-PORT-PLAN.md §7.8).
                    (
                        "Cache-Control".to_string(),
                        "no-cache, no-store".to_string(),
                    ),
                    // Stop proxies (nginx and friends) from buffering the SSE
                    // stream.
                    ("X-Accel-Buffering".to_string(), "no".to_string()),
                ],
                Box::new(StreamAnthropic::new(
                    Box::new(tapped),
                    call.model.clone(),
                    message_id,
                )),
            );
        }
        Response::json(
            200,
            &openai_to_anthropic(&take_body(upstream.body), &call.model),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::CatalogEntry;
    use crate::http::Request;
    use crate::server::{Account, Config, Loopback, Server};
    use std::io::Read;
    use std::time::Duration;

    fn bridge(accounts: Vec<Account>) -> Server {
        let server = Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port: 0,
            auth_token: "tok".to_string(),
            allow_anonymous: false,
            state_dir: String::new(),
            accounts,
            cooldown: Duration::from_secs(120),
            ..Default::default()
        });
        server.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "anth/a:free".to_string(),
            family: "anth".to_string(),
            model: "a:free".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            // The request these tests send carries an image part, and the
            // bridge checks a model's advertised modalities before it spends
            // a provider call on a payload the provider would refuse. A
            // catalog entry that serves images must say so.
            modalities: vec!["text".to_string(), "image".to_string()],
            image_verdict: None,
        }]);
        server
    }

    fn account(id: &str, url: &str) -> Account {
        Account {
            id: id.to_string(),
            family: "anth".to_string(),
            base_url: url.to_string(),
            key: format!("k{id}"),
            free_suffix: false,
            api_key_header: String::new(),
            extra_headers: Default::default(),
        }
    }

    fn request(method: &str, path: &str, body: &str) -> Request {
        Request {
            method: method.to_string(),
            path: path.to_string(),
            route: path.split('?').next().unwrap_or(path).to_string(),
            query: Vec::new(),
            headers: vec![("Authorization".to_string(), "Bearer tok".to_string())],
            body: body.as_bytes().to_vec(),
        }
    }

    fn body_of(response: &Response) -> String {
        String::from_utf8_lossy(&response.body).to_string()
    }

    fn post(body: &str) -> Request {
        request("POST", "/v1/messages", body)
    }

    fn request_body(body: &str) -> AnthropicRequest {
        parse_anthropic_request(body.as_bytes()).expect("a Messages request")
    }

    fn chat(body: &str) -> String {
        let parsed = request_body(body);
        let stream = parsed.stream;
        anthropic_to_chat(&parsed, stream).expect("translates")
    }

    #[test]
    fn a_string_system_prompt_becomes_one_system_message() {
        let body = chat(
            r#"{"model":"m","system":"be brief","messages":[{"role":"user","content":"hi"}]}"#,
        );
        assert!(
            body.contains(r#""messages":[{"role":"system","content":"be brief"},{"role":"user","content":"hi"}]"#),
            "{body}"
        );
    }

    #[test]
    fn a_block_system_prompt_becomes_one_system_message_per_text() {
        let body = chat(
            r#"{"model":"m","system":[{"type":"text","text":"first"},{"type":"text","text":""},{"type":"text","text":"second"}],"messages":[{"role":"user","content":"hi"}]}"#,
        );
        assert!(
            body.contains(r#""messages":[{"role":"system","content":"first"},{"role":"system","content":"second"},{"role":"user","content":"hi"}]"#),
            "{body}"
        );
    }

    #[test]
    fn an_image_block_becomes_an_image_url_part() {
        // A data source with no url builds the data: URI.
        let body = chat(
            r#"{"model":"m","messages":[{"role":"user","content":[{"type":"image","source":{"type":"base64","media_type":"image/png","data":"AA"}}]}]}"#,
        );
        assert!(
            body.contains(r#""type":"image_url","image_url":{"url":"data:image/png;base64,AA"}"#),
            "{body}"
        );
        // A url source keeps its url; the image rides FIRST in the array.
        let body = chat(
            r#"{"model":"m","messages":[{"role":"user","content":[{"type":"text","text":"look"},{"type":"image","source":{"type":"url","url":"https://example.com/a.png"}}]}]}"#,
        );
        assert!(
            body.contains(
                r#""content":[{"type":"image_url","image_url":{"url":"https://example.com/a.png"}},{"type":"text","text":"look"}]"#
            ),
            "{body}"
        );
        // A block with no source, and one whose source carries nothing, are
        // skipped rather than refused.
        let body = chat(
            r#"{"model":"m","messages":[{"role":"user","content":[{"type":"image"},{"type":"image","source":{"type":"base64","media_type":"image/png","data":""}},{"type":"text","text":"only text"}]}]}"#,
        );
        assert!(
            body.contains(r#""messages":[{"role":"user","content":"only text"}]"#),
            "{body}"
        );
    }

    #[test]
    fn a_tool_use_block_becomes_a_tool_call_with_string_arguments() {
        let body = chat(
            r#"{"model":"m","messages":[{"role":"assistant","content":[{"type":"tool_use","id":"call_0","name":"get_weather","input":{"city":"Lagos"}}]}]}"#,
        );
        assert!(
            body.contains(r#""role":"assistant","tool_calls":[{"id":"call_0","type":"function","function":{"name":"get_weather","arguments":"{\"city\":\"Lagos\"}"}}]"#),
            "{body}"
        );
        // An empty or absent input reads as the empty object.
        let body = chat(
            r#"{"model":"m","messages":[{"role":"assistant","content":[{"type":"tool_use","id":"c1","name":"f"}]}]}"#,
        );
        assert!(
            body.contains(r#""arguments":"{}""#),
            "{body}"
        );
    }

    #[test]
    fn a_tool_result_block_becomes_a_tool_message() {
        let body = chat(
            r#"{"model":"m","messages":[{"role":"user","content":[{"type":"tool_result","tool_use_id":"call_0","content":"31C"}]}]}"#,
        );
        assert!(
            body.contains(r#""messages":[{"role":"tool","tool_call_id":"call_0","content":"31C"}]"#),
            "{body}"
        );
        // A hand-written block with no tool_use_id falls back to its own id.
        let body = chat(
            r#"{"model":"m","messages":[{"role":"user","content":[{"type":"tool_result","id":"call_9","content":"ok"}]}]}"#,
        );
        assert!(
            body.contains(r#""tool_call_id":"call_9""#),
            "{body}"
        );
        // A block-array content joins its texts with newlines.
        let body = chat(
            r#"{"model":"m","messages":[{"role":"user","content":[{"type":"tool_result","tool_use_id":"c","content":[{"type":"text","text":"one"},{"type":"text","text":"two"}]}]}]}"#,
        );
        assert!(
            body.contains(r#""content":"one\ntwo""#),
            "{body}"
        );
    }

    #[test]
    fn the_tool_round_trip_shapes_the_assistant_message() {
        // The exact request the Go suite sends: user text, an assistant
        // tool_use, a user tool_result.
        let body = chat(
            r#"{"model":"m","max_tokens":64,"messages":[
                {"role":"user","content":"weather?"},
                {"role":"assistant","content":[{"type":"tool_use","id":"call_0","name":"get_weather","input":{"city":"Lagos"}}]},
                {"role":"user","content":[{"type":"tool_result","tool_use_id":"call_0","content":"31C"}]}],
                "tools":[{"name":"get_weather","input_schema":{"type":"object","properties":{"city":{"type":"string"}}}}]}"#,
        );
        assert!(body.contains(r#""model":"m""#), "{body}");
        assert!(body.contains(r#""max_tokens":64"#), "{body}");
        assert!(body.contains(r#""messages":[{"role":"user","content":"weather?"}"#), "{body}");
        assert!(
            body.contains(r#""tool_calls":[{"id":"call_0""#),
            "{body}"
        );
        assert!(
            body.contains(r#""role":"tool","tool_call_id":"call_0","content":"31C""#),
            "{body}"
        );
        assert!(
            body.contains(r#""parameters":{"type":"object","properties":{"city":{"type":"string"}}}"#),
            "{body}"
        );
    }

    #[test]
    fn tools_carry_a_default_schema_and_an_always_present_description() {
        let body = chat(
            r#"{"model":"m","messages":[{"role":"user","content":"hi"}],"tools":[{"name":"shell"},{"name":"","description":"dropped"}]}"#,
        );
        // The absent input_schema reads as the default object schema; the
        // description is present even when empty; the nameless tool is skipped.
        assert!(
            body.contains(r#""function":{"name":"shell","description":"","parameters":{"type":"object","properties":{}}}"#),
            "{body}"
        );
        assert!(!body.contains("dropped"), "{body}");
    }

    #[test]
    fn a_stream_request_carries_stream_options() {
        let body = chat(
            r#"{"model":"m","stream":true,"messages":[{"role":"user","content":"hi"}]}"#,
        );
        assert!(body.contains(r#""stream":true"#), "{body}");
        assert!(body.contains(r#""stream_options":{"include_usage":true}"#), "{body}");
        // A non-stream request carries neither.
        let body = chat(
            r#"{"model":"m","messages":[{"role":"user","content":"hi"}]}"#,
        );
        assert!(!body.contains("stream_options"), "{body}");
    }

    #[test]
    fn a_non_assistant_role_is_refused() {
        let parsed = request_body(
            r#"{"model":"m","messages":[{"role":"system","content":"hi"}]}"#,
        );
        let err = anthropic_to_chat(&parsed, false).expect_err("refused");
        assert_eq!(err, "unsupported role \"system\"");
    }

    #[test]
    fn a_conversation_that_translates_to_nothing_is_refused() {
        // A user message whose content is the empty string translates to no
        // blocks, so nothing is left to send.
        let parsed = request_body(
            r#"{"model":"m","messages":[{"role":"user","content":""}]}"#,
        );
        let err = anthropic_to_chat(&parsed, false).expect_err("refused");
        assert_eq!(err, "no messages");
    }

    #[test]
    fn malformed_bodies_are_refused_like_go_refuses_them() {
        // A body that is not JSON, a non-object body, a messages field that
        // is not an array, and a role that is not a string all read as the
        // parse failing - the handler answers "request is not valid JSON".
        assert!(parse_anthropic_request(b"not json").is_none());
        assert!(parse_anthropic_request(b"[1,2]").is_none());
        assert!(parse_anthropic_request(br#"{"model":"m","messages":{}}"#).is_none());
        assert!(parse_anthropic_request(br#"{"model":"m","messages":[{"role":5}]}"#).is_none());
        assert!(parse_anthropic_request(br#"{"model":"m","messages":[{"role":"user","content":"hi"}],"max_tokens":"64"}"#).is_none());
        // A message content of any shape is accepted here; the BLOCK check
        // happens in translation.
        assert!(parse_anthropic_request(br#"{"model":"m","messages":[{"role":"user","content":5}]}"#).is_some());
        let parsed = parse_anthropic_request(br#"{"model":"m","messages":[{"role":"user","content":5}]}"#).expect("parses");
        let err = anthropic_to_chat(&parsed, false).expect_err("refused");
        assert!(err.starts_with("content:"), "{err}");
    }

    // ---- Handler: the tool round trip, a direct port of Go's
    // TestAnthropicMessagesSurface. Claude Code sends a Messages request with
    // a tool_use and a tool_result; the bridge translates it to chat
    // completions (the forwarded body MUST keep the tools), and the tool-call
    // answer comes back as tool_use blocks with the arguments decoded from the
    // OpenAI string into an object.

    #[test]
    fn the_tool_round_trip_returns_tool_use_blocks() {
        let upstream = Loopback::json(
            r#"{"choices":[{"message":{"tool_calls":[{"id":"call_1","function":{"name":"get_weather","arguments":"{\"city\":\"Lagos\"}"}}]},"finish_reason":"tool_calls"}]}"#,
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let request_body = r#"{"model":"anth/a:free","max_tokens":64,"messages":[
            {"role":"user","content":"weather?"},
            {"role":"assistant","content":[{"type":"tool_use","id":"call_0","name":"get_weather","input":{"city":"Lagos"}}]},
            {"role":"user","content":[{"type":"tool_result","tool_use_id":"call_0","content":"31C"}]}],
            "tools":[{"name":"get_weather","input_schema":{"type":"object","properties":{"city":{"type":"string"}}}}]}"#;
        let response = server.route(&post(request_body));
        assert_eq!(response.status, 200, "{}", body_of(&response));
        // The Go suite's guard: the tools must survive translation, else the
        // provider never sees them and the model cannot call them.
        let sent = upstream.captured();
        let forwarded = String::from_utf8_lossy(&sent.body).to_string();
        assert!(
            forwarded.contains("\"tools\""),
            "tools were dropped in translation: {forwarded}"
        );
        // The answer: one tool_use block, the name, the input decoded from the
        // arguments STRING into an object, and stop_reason mapped from
        // finish_reason "tool_calls".
        let body = body_of(&response);
        assert!(body.contains(r#""type":"tool_use""#), "{body}");
        assert!(body.contains(r#""name":"get_weather""#), "{body}");
        assert!(body.contains(r#""input":{"city":"Lagos"}"#), "{body}");
        assert!(body.contains(r#""stop_reason":"tool_use""#), "{body}");
    }

    #[test]
    fn a_messages_answer_comes_back_in_the_messages_shape() {
        let upstream = Loopback::json(
            r#"{"choices":[{"message":{"content":"hello"},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":2,"total_tokens":12}}"#,
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&post(
            r#"{"model":"anth/a:free","max_tokens":64,"messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 200, "{}", body_of(&response));
        let body = body_of(&response);
        // The envelope: a msg_ id, the message type, the assistant role, the
        // ASKED model id, a text block, a null stop_sequence, and the usage
        // mapped to input/output tokens.
        assert!(body.contains(r#""id":"msg_"#), "{body}");
        assert!(body.contains(r#""type":"message""#), "{body}");
        assert!(body.contains(r#""role":"assistant""#), "{body}");
        assert!(body.contains(r#""model":"anth/a:free""#), "{body}");
        assert!(body.contains(r#""type":"text","text":"hello""#), "{body}");
        assert!(body.contains(r#""stop_sequence":null"#), "{body}");
        assert!(body.contains(r#""input_tokens":10"#), "{body}");
        assert!(body.contains(r#""output_tokens":2"#), "{body}");
        // `stop` keeps the default end_turn: the buffered map has no `stop`
        // case (Go's switch, reproduced exactly).
        assert!(body.contains(r#""stop_reason":"end_turn""#), "{body}");
    }

    #[test]
    fn the_buffered_stop_reason_table_maps_exactly() {
        // length -> max_tokens, tool_calls -> tool_use, content_filter ->
        // stop_sequence (NOT refusal: the buffered/streaming divergence is
        // Go's own, reproduced both ways), and everything else - `stop`
        // included - keeps the default end_turn.
        for (answer, want) in [
            (
                r#"{"choices":[{"message":{"content":"x"},"finish_reason":"stop"}]}"#,
                "end_turn",
            ),
            (
                r#"{"choices":[{"message":{"content":"x"},"finish_reason":"length"}]}"#,
                "max_tokens",
            ),
            (
                r#"{"choices":[{"message":{"content":"x"},"finish_reason":"tool_calls"}]}"#,
                "tool_use",
            ),
            (
                r#"{"choices":[{"message":{"content":"x"},"finish_reason":"content_filter"}]}"#,
                "stop_sequence",
            ),
            (
                r#"{"choices":[{"message":{"content":"x"}}]}"#,
                "end_turn",
            ),
        ] {
            let upstream = Loopback::json(answer);
            let server = bridge(vec![account("1", upstream.url())]);
            let response = server.route(&post(
                r#"{"model":"anth/a:free","messages":[{"role":"user","content":"hi"}]}"#,
            ));
            assert_eq!(response.status, 200, "{}", body_of(&response));
            let body = body_of(&response);
            assert!(
                body.contains(&format!(r#""stop_reason":"{want}""#)),
                "answer {answer}: {body}"
            );
        }
    }

    #[test]
    fn a_messages_request_becomes_a_chat_body() {
        let upstream = Loopback::json(
            r#"{"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":1,"total_tokens":4}}"#,
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let body = r#"{
            "model":"anth/a:free",
            "system":[{"type":"text","text":"be brief"},{"type":"text","text":"and shorter"}],
            "max_tokens":64,
            "messages":[
                {"role":"user","content":[
                    {"type":"text","text":"weather?"},
                    {"type":"image","source":{"type":"base64","media_type":"image/png","data":"AA"}}]},
                {"role":"assistant","content":[{"type":"tool_use","id":"call_0","name":"get_weather","input":{"city":"Lagos"}}]},
                {"role":"user","content":[{"type":"tool_result","tool_use_id":"call_0","content":"31C"}]}],
            "tools":[{"name":"get_weather","input_schema":{"type":"object","properties":{"city":{"type":"string"}}}},{"name":"plain"}]
        }"#;
        let response = server.route(&post(body));
        assert_eq!(response.status, 200, "{}", body_of(&response));
        let sent = upstream.captured();
        // The account's key replaces the client's, which must not leak.
        assert_eq!(sent.header("Authorization"), Some("Bearer k1"));
        let chat = String::from_utf8_lossy(&sent.body).to_string();
        // The asked id is rewritten to the provider id on the way out.
        assert!(chat.contains(r#""model":"a:free""#), "{chat}");
        assert!(chat.contains(r#""max_tokens":64"#), "{chat}");
        // Two system messages, one per non-empty block text.
        assert!(chat.contains(r#""role":"system","content":"be brief""#), "{chat}");
        assert!(chat.contains(r#""role":"system","content":"and shorter""#), "{chat}");
        // The image rides FIRST in the array, as a data: URI.
        assert!(
            chat.contains(
                r#""content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,AA"}},{"type":"text","text":"weather?"}]"#
            ),
            "{chat}"
        );
        // tool_use -> tool_calls with the arguments as a JSON string.
        assert!(
            chat.contains(
                r#""tool_calls":[{"id":"call_0","type":"function","function":{"name":"get_weather","arguments":"{\"city\":\"Lagos\"}"}}]"#
            ),
            "{chat}"
        );
        // tool_result -> its own tool message.
        assert!(
            chat.contains(r#""role":"tool","tool_call_id":"call_0","content":"31C""#),
            "{chat}"
        );
        // Both tools: the schema kept, the absent one defaulted, the
        // description always present.
        assert!(
            chat.contains(r#""parameters":{"type":"object","properties":{"city":{"type":"string"}}}"#),
            "{chat}"
        );
        assert!(
            chat.contains(r#""parameters":{"type":"object","properties":{}}"#),
            "{chat}"
        );
    }

    #[test]
    fn the_arguments_string_unwraps_into_an_object() {
        assert_eq!(anthropic_args_object(None), JsonValue::obj(vec![]));
        assert_eq!(anthropic_args_object(Some(&JsonValue::Null)), JsonValue::obj(vec![]));
        // The OpenAI wire carries a JSON string; one layer is decoded.
        assert_eq!(
            anthropic_args_object(Some(&JsonValue::str(r#"{"city":"Lagos"}"#))),
            parse_json_value(br#"{"city":"Lagos"}"#).expect("object")
        );
        // An empty or unparseable string reads as the empty object.
        assert_eq!(
            anthropic_args_object(Some(&JsonValue::str(""))),
            JsonValue::obj(vec![])
        );
        assert_eq!(
            anthropic_args_object(Some(&JsonValue::str("not json"))),
            JsonValue::obj(vec![])
        );
        // A provider that already sent an object passes it through.
        let object = parse_json_value(br#"{"a":1}"#).expect("object");
        assert_eq!(anthropic_args_object(Some(&object)), object);
    }

    #[test]
    fn an_unparseable_answer_still_answers_the_envelope() {
        // Go ignores the unmarshal error and answers an empty Messages
        // envelope with end_turn, not an error.
        let body = openai_to_anthropic(b"not json", "m");
        assert!(body.contains(r#""type":"message""#), "{body}");
        assert!(body.contains(r#""content":[]"#), "{body}");
        assert!(body.contains(r#""stop_reason":"end_turn""#), "{body}");
        assert!(body.contains(r#""stop_sequence":null"#), "{body}");
    }

    // ---- Handler: the streaming path. The upstream chat-completions SSE is
    // translated into Anthropic's event vocabulary: message_start,
    // content_block_start/delta/stop, message_delta, message_stop — with NO
    // trailing `data: [DONE]`.

    fn drain_stream(response: &mut Response) -> String {
        let mut raw = Vec::new();
        response
            .stream
            .take()
            .expect("a stream")
            .0
            .read_to_end(&mut raw)
            .expect("drain the stream");
        String::from_utf8_lossy(&raw).to_string()
    }

    fn event_names(text: &str) -> Vec<&str> {
        text.lines()
            .filter_map(|line| line.strip_prefix("event: "))
            .collect()
    }

    #[test]
    fn a_stream_speaks_the_anthropic_vocabulary() {
        let upstream = Loopback::event_stream(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":2,\"completion_tokens\":1,\"total_tokens\":3}}\n\n\
             data: [DONE]\n\n",
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let mut response = server.route(&post(
            r#"{"model":"anth/a:free","stream":true,"messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 200);
        // The headers Go sets on this surface.
        assert!(
            response
                .headers
                .iter()
                .any(|(name, value)| name == "X-Accel-Buffering" && value == "no")
        );
        assert!(
            response
                .headers
                .iter()
                .any(|(name, value)| name == "Cache-Control" && value == "no-cache, no-store")
        );
        let text = drain_stream(&mut response);
        // The event order: message_start, one content_block_start for the text
        // block, the two text deltas, its stop, then message_delta and
        // message_stop.
        assert_eq!(
            event_names(&text),
            vec![
                "message_start",
                "content_block_start",
                "content_block_delta",
                "content_block_delta",
                "content_block_stop",
                "message_delta",
                "message_stop",
            ],
            "{text}"
        );
        assert!(text.contains(r#""text_delta","text":"Hel""#), "{text}");
        assert!(text.contains(r#""text_delta","text":"lo""#), "{text}");
        // output_tokens taken from the usage chunk (completion_tokens: 1).
        assert!(text.contains(r#""output_tokens":1"#), "{text}");
        // The stop reason from finish_reason "stop" is end_turn.
        assert!(text.contains(r#""stop_reason":"end_turn""#), "{text}");
        // NO trailing [DONE]: the Anthropic vocabulary ends at message_stop.
        assert!(!text.contains("[DONE]"), "{text}");
        assert!(
            text.ends_with("data: {\"type\":\"message_stop\"}\n\n"),
            "{text}"
        );
    }

    #[test]
    fn interleaved_tool_and_text_blocks_get_distinct_indices() {
        // A tool fragment FIRST, then text: the text must open a NEW index
        // (never a second index 0), and the content_block_stop events must
        // follow open order — the defect Go's comment documents.
        let upstream = Loopback::event_stream(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_7\",\"function\":{\"name\":\"shell\",\"arguments\":\"{\\\"cmd\\\":\"}}]}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\"thinking\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"ls\\\"}\"}}]}}]}\n\n\
             data: [DONE]\n\n",
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let mut response = server.route(&post(
            r#"{"model":"anth/a:free","stream":true,"messages":[{"role":"user","content":"run ls"}]}"#,
        ));
        let text = drain_stream(&mut response);
        // The tool block opens at index 0; the text block opens at index 1 —
        // a distinct index, NOT a second index 0.
        assert!(
            text.contains(r#""content_block_start","index":0,"content_block":{"type":"tool_use""#),
            "{text}"
        );
        assert!(
            text.contains(r#""content_block_start","index":1,"content_block":{"type":"text""#),
            "{text}"
        );
        // The second tool fragment (arguments only) reuses index 0: the tool
        // block opens exactly once.
        assert_eq!(
            text.matches(r#""type":"tool_use""#).count(),
            1,
            "the tool block must open exactly once: {text}"
        );
        // The text delta rides index 1.
        assert!(
            text.contains(
                r#""content_block_delta","index":1,"delta":{"type":"text_delta","text":"thinking"}"#
            ),
            "{text}"
        );
        // The stops follow OPEN order: index 0 (tool) then index 1 (text).
        let stops: Vec<String> = text
            .lines()
            .filter_map(|line| {
                let value = line.strip_prefix("data: ")?;
                if value.starts_with(r#"{"type":"content_block_stop""#) {
                    Some(value.to_string())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(stops.len(), 2, "{text}");
        assert!(stops[0].contains(r#""index":0"#), "{text}");
        assert!(stops[1].contains(r#""index":1"#), "{text}");
    }

    #[test]
    fn a_truncated_stream_still_finishes() {
        // Intentionally no data: [DONE]: the stream is cut. finish_loop still
        // emits the stops, message_delta and message_stop (Go: read error ->
        // finishLoop).
        let upstream = Loopback::event_stream(
            "data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"length\"}]}\n\n",
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let mut response = server.route(&post(
            r#"{"model":"anth/a:free","stream":true,"messages":[{"role":"user","content":"hi"}]}"#,
        ));
        let text = drain_stream(&mut response);
        // The partial text is still delivered...
        assert!(text.contains(r#""text_delta","text":"partial""#), "{text}");
        // ...and the stream still closes cleanly.
        assert_eq!(
            event_names(&text),
            vec![
                "message_start",
                "content_block_start",
                "content_block_delta",
                "content_block_stop",
                "message_delta",
                "message_stop",
            ],
            "{text}"
        );
        // finish_reason "length" maps to max_tokens in the streaming map.
        assert!(text.contains(r#""stop_reason":"max_tokens""#), "{text}");
    }

    // ---- Handler: the error surface. The Anthropic envelope, the status
    // fold, and the rotation arms rendered in Anthropic's vocabulary.

    /// A server whose accounts and catalog entry share one family, for the
    /// arms that need a family rule (HMS's quota window, Anthropic's spend
    /// cap) rather than the generic table.
    fn server_for(family: &str, accounts: Vec<Account>, catalog_id: &str, model: &str) -> Server {
        let server = Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port: 0,
            auth_token: "tok".to_string(),
            allow_anonymous: false,
            state_dir: String::new(),
            accounts,
            cooldown: Duration::from_secs(120),
            ..Default::default()
        });
        server.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: catalog_id.to_string(),
            family: family.to_string(),
            model: model.to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string(), "image".to_string()],
            image_verdict: None,
        }]);
        server
    }

    fn family_account(id: &str, family: &str, url: &str) -> Account {
        Account {
            id: id.to_string(),
            family: family.to_string(),
            base_url: url.to_string(),
            key: format!("k{id}"),
            free_suffix: false,
            api_key_header: String::new(),
            extra_headers: Default::default(),
        }
    }

    #[test]
    fn an_oversized_body_is_refused() {
        let upstream = Loopback::json("{}");
        let server = bridge(vec![account("1", upstream.url())]);
        server.set_max_request_body(16);
        let response = server.route(&post(
            r#"{"model":"anth/a:free","messages":[{"role":"user","content":"this body is definitely longer than sixteen bytes"}]}"#,
        ));
        assert_eq!(response.status, 413, "{}", body_of(&response));
        let body = body_of(&response);
        assert!(body.contains(r#""type":"invalid_request_error""#), "{body}");
        assert!(body.contains("request body too large"), "{body}");
        // The bridge refuses it itself: the provider never sees the request.
        assert!(upstream.quiet(), "an oversized body is refused before the provider");
    }

    #[test]
    fn an_empty_body_is_refused() {
        let server = bridge(vec![account("1", Loopback::json("{}").url())]);
        let response = server.route(&post("   "));
        assert_eq!(response.status, 400);
        let body = body_of(&response);
        assert!(body.contains(r#""type":"invalid_request_error""#), "{body}");
        assert!(body.contains("request body is empty"), "{body}");
    }

    #[test]
    fn a_body_that_is_not_json_is_refused() {
        let server = bridge(vec![account("1", Loopback::json("{}").url())]);
        let response = server.route(&post("not json"));
        assert_eq!(response.status, 400);
        let body = body_of(&response);
        assert!(body.contains(r#""type":"invalid_request_error""#), "{body}");
        assert!(body.contains("request is not valid JSON"), "{body}");
    }

    #[test]
    fn a_missing_model_is_refused() {
        let server = bridge(vec![account("1", Loopback::json("{}").url())]);
        let response = server.route(&post(r#"{"messages":[{"role":"user","content":"hi"}]}"#));
        assert_eq!(response.status, 400);
        assert!(body_of(&response).contains("model is required"));
    }

    #[test]
    fn a_missing_messages_is_refused() {
        let server = bridge(vec![account("1", Loopback::json("{}").url())]);
        let response = server.route(&post(r#"{"model":"anth/a:free"}"#));
        assert_eq!(response.status, 400);
        assert!(body_of(&response).contains("messages are required"));
    }

    #[test]
    fn an_unknown_model_is_a_not_found_error() {
        let upstream = Loopback::json("{}");
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&post(
            r#"{"model":"anth/nope","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 404);
        let body = body_of(&response);
        assert!(body.contains(r#""type":"not_found_error""#), "{body}");
        assert!(body.contains("unknown model anth/nope"), "{body}");
        assert!(upstream.quiet(), "an unknown model is refused before the provider");
    }

    #[test]
    fn a_roster_model_answers_overloaded_not_unknown() {
        let server = bridge(vec![account("1", Loopback::json("{}").url())]);
        // An empty catalog leaves the roster remembering the model it served,
        // so a gated model answers retryable (overloaded) rather than unknown.
        server.set_catalog(Vec::new());
        let response = server.route(&post(
            r#"{"model":"anth/a:free","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 503);
        let body = body_of(&response);
        assert!(
            body.contains("known but not being served right now"),
            "{body}"
        );
        // The roster special case: 503 is overloaded_error, not the api_error
        // anthropic_error_type(503) would give.
        assert!(body.contains(r#""type":"overloaded_error""#), "{body}");
    }

    #[test]
    fn an_unauthenticated_request_is_refused_in_the_anthropic_envelope() {
        let mut request = post(
            r#"{"model":"anth/a:free","messages":[{"role":"user","content":"hi"}]}"#,
        );
        request.headers.clear();
        let response = bridge(Vec::new()).route(&request);
        assert_eq!(response.status, 401);
        let body = body_of(&response);
        assert!(body.contains(r#""type":"error""#), "{body}");
        assert!(body.contains(r#""type":"authentication_error""#), "{body}");
    }

    #[test]
    fn an_upstream_server_error_folds_to_502_api_error() {
        // A 500 the Messages API has no name for folds to 502 api_error
        // (anthropic_status), carrying the provider's own message.
        let upstream =
            Loopback::status(500, r#"{"error":{"message":"the provider fell over"}}"#);
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&post(
            r#"{"model":"anth/a:free","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 502, "{}", body_of(&response));
        let body = body_of(&response);
        assert!(body.contains(r#""type":"api_error""#), "{body}");
        assert!(body.contains("the provider fell over"), "{body}");
    }

    #[test]
    fn an_upstream_rate_limit_keeps_429_with_retry_after() {
        // A generic 429 is pair-scoped: the provider's own answer relays in
        // Anthropic's envelope (rate_limit_error) with its Retry-After.
        let upstream = Loopback::retry_after(429, r#"{"error":{"message":"slow down"}}"#, 30);
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&post(
            r#"{"model":"anth/a:free","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 429, "{}", body_of(&response));
        let body = body_of(&response);
        assert!(body.contains(r#""type":"rate_limit_error""#), "{body}");
        assert!(body.contains("slow down"), "{body}");
        assert_eq!(
            response
                .headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("Retry-After"))
                .map(|(_, value)| value.as_str()),
            Some("30"),
            "the provider's window rides on the wire"
        );
    }

    #[test]
    fn the_rotation_tries_the_next_account_after_a_limit() {
        // A 402 benches the first account whole; the second serves. The
        // Anthropic surface rides the rotation and translates the answer.
        let first = Loopback::status(402, r#"{"error":{"message":"payment required"}}"#);
        let second = Loopback::json(
            r#"{"choices":[{"message":{"content":"rotated"},"finish_reason":"stop"}]}"#,
        );
        let server = bridge(vec![account("1", first.url()), account("2", second.url())]);
        let response = server.route(&post(
            r#"{"model":"anth/a:free","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 200, "{}", body_of(&response));
        let body = body_of(&response);
        assert!(body.contains(r#""type":"text","text":"rotated""#), "{body}");
        // The benched account is out of the rotation for that model until its
        // cooldown lifts; the serving account is not.
        assert!(server.account_cooling("1", "anth/a:free"));
        assert!(!server.account_cooling("2", "anth/a:free"));
    }

    #[test]
    fn an_account_wide_limit_answers_the_bridges_own_429() {
        // HMS's `daily_quota_exceeded` is an ACCOUNT-wide limit the provider
        // timed: the rotation cannot relay a raw 429 a client would hammer on
        // a 30-second timer, so it answers the bridge's own 429 carrying the
        // provider's window. The Anthropic surface renders it rate_limit_error.
        let spent = Loopback::retry_after(
            429,
            r#"{"error":{"message":"You have used today's tokens","code":"daily_quota_exceeded","retry_after_s":30512}}"#,
            30512,
        );
        let server = server_for(
            "hms",
            vec![family_account("hms1", "hms", spent.url())],
            "hms/m",
            "m",
        );
        let response = server.route(&post(
            r#"{"model":"hms/m","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 429, "{}", body_of(&response));
        let body = body_of(&response);
        assert!(body.contains(r#""type":"rate_limit_error""#), "{body}");
        assert_eq!(
            response
                .headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("Retry-After"))
                .map(|(_, value)| value.as_str()),
            Some("30512"),
            "the provider's window is honoured: {body}"
        );
    }

    #[test]
    fn a_hard_block_answers_503_overloaded_without_retry_after() {
        // Anthropic's spend cap: a 429 whose error_code says the account hit
        // its monthly spend limit and must not be retried. The rotation
        // hard-blocks the account; the surface renders overloaded_error with
        // the operator's action, and NO Retry-After (nothing to wait for).
        let capped = Loopback::status(
            429,
            r#"{"error":{"type":"rate_limit_error","details":{"error_code":"enforced_spend_limit_reached"},"message":"your organization has reached its monthly spend limit"}}"#,
        );
        let server = server_for(
            "anthropic",
            vec![family_account("an1", "anthropic", capped.url())],
            "anthropic/m",
            "m",
        );
        let response = server.route(&post(
            r#"{"model":"anthropic/m","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 503, "{}", body_of(&response));
        let body = body_of(&response);
        assert!(body.contains(r#""type":"overloaded_error""#), "{body}");
        assert!(body.contains("hard-blocked"), "{body}");
        assert!(
            !response
                .headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("Retry-After")),
            "a hard block carries no Retry-After: {body}"
        );
    }

    #[test]
    fn a_degraded_stream_frame_is_recorded_under_the_translator() {
        // A 200 SSE stream carrying a degraded frame (finish_reason "error",
        // NanoGPT's shape, which keeps its 200). The tap rides UNDER the
        // translator: the provider's own OpenAI-shaped frame is read as it
        // passes, so the failure reaches the record and the bench decision
        // even though the client receives Anthropic events.
        let upstream = Loopback::event_stream(
            "data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"error\"}]}\n\n\
             data: [DONE]\n\n",
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let mut response = server.route(&post(
            r#"{"model":"anth/a:free","stream":true,"messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 200);
        // The client still receives the Anthropic event vocabulary.
        let text = drain_stream(&mut response);
        assert!(text.contains("event: message_start"), "{text}");
        assert!(text.contains("event: message_stop"), "{text}");
        // The degraded frame was seen by the tap under the translator: the
        // pair stands down and the record carries the failure.
        assert!(
            server.account_cooling("1", "anth/a:free"),
            "the degraded stream benched the pair"
        );
        let records = server.provider_records();
        assert!(
            records
                .iter()
                .any(|record| record.kind == crate::verdict::RecordKind::StreamFailure),
            "the stream failure is recorded"
        );
    }
}