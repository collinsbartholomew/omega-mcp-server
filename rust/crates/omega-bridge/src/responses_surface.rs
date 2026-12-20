//! Rust port of Go file `internal/bridge/responses.go` - the OpenAI Responses
//! API surface Codex CLI uses.
//!
//! Codex (0.174.0+) refuses the retired `chat` wire API and speaks
//! `/v1/responses` only, so requests are translated into the same
//! chat-completions path the OpenAI and Gemini surfaces already share, and
//! answers are translated back — including the SSE vocabulary a streaming
//! client reads event by event.

use std::collections::{BTreeMap, VecDeque};
use std::io::Read;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::catalog::{JsonValue, object_get, parse_json_value};
use crate::gemini::responses_error;
use crate::http::{Request, Response};
use crate::server::{
    ChatChunk, ChatUsage, ForwardError, Server, blocked_message, limit_message_with_reason,
    reader_of, retry_after_header, take_body,
};
use crate::upstream::{random_token, relayable_body, upstream_error_message};
use crate::verdict::StreamTap;

/// The subset of POST /v1/responses the bridge translates. Unknown fields
/// (store details, include, prompt_cache_key, text, ...) are ignored by the
/// reader rather than rejected, so newer clients keep working.
#[derive(Default)]
struct ResponsesRequest {
    model: String,
    input: Option<JsonValue>,
    instructions: String,
    tools: Vec<ResponsesTool>,
    tool_choice: Option<JsonValue>,
    max_output_tokens: Option<i64>,
    temperature: Option<f64>,
    top_p: Option<f64>,
    stream: bool,
    store: Option<bool>,
    metadata: Vec<(String, JsonValue)>,
    previous_response_id: String,
}

/// responsesTool accepts both the flat Responses function shape
/// {type,function?} and an already-nested chat shape.
struct ResponsesTool {
    kind: String,
    name: String,
    description: String,
    parameters: Option<JsonValue>,
    strict: Option<bool>,
    function: Option<ResponsesFunction>,
}

struct ResponsesFunction {
    name: String,
    description: String,
    parameters: Option<JsonValue>,
    strict: Option<bool>,
}

fn parse_tool(value: &JsonValue) -> Option<ResponsesTool> {
    let entries = value.as_object()?;
    Some(ResponsesTool {
        kind: str_at(entries, "type"),
        name: str_at(entries, "name"),
        description: str_at(entries, "description"),
        parameters: object_get(entries, "parameters").cloned(),
        strict: object_get(entries, "strict").and_then(|v| v.as_bool()),
        function: object_get(entries, "function")
            .and_then(|function| function.as_object())
            .map(|function| ResponsesFunction {
                name: str_at(function, "name"),
                description: str_at(function, "description"),
                parameters: object_get(function, "parameters").cloned(),
                strict: object_get(function, "strict").and_then(|v| v.as_bool()),
            }),
    })
}

fn parse_request(body: &[u8]) -> Option<ResponsesRequest> {
    let root = parse_json_value(body)?;
    let object = root.as_object()?;
    // An absent input and a literal null are the same thing: no input yet.
    let input = match object_get(object, "input") {
        None | Some(JsonValue::Null) => None,
        Some(value) => Some(value.clone()),
    };
    Some(ResponsesRequest {
        model: str_at(object, "model"),
        input,
        instructions: str_at(object, "instructions"),
        tools: object_get(object, "tools")
            .and_then(|tools| tools.as_array())
            .map(|tools| tools.iter().filter_map(parse_tool).collect())
            .unwrap_or_default(),
        tool_choice: object_get(object, "tool_choice").cloned(),
        max_output_tokens: object_get(object, "max_output_tokens").and_then(|v| v.as_i64()),
        temperature: object_get(object, "temperature").and_then(|v| v.as_f64()),
        top_p: object_get(object, "top_p").and_then(|v| v.as_f64()),
        stream: object_get(object, "stream")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        store: object_get(object, "store").and_then(|v| v.as_bool()),
        metadata: object_get(object, "metadata")
            .and_then(|metadata| metadata.as_object())
            .cloned()
            .unwrap_or_default(),
        previous_response_id: str_at(object, "previous_response_id"),
    })
}

fn str_at(entries: &[(String, JsonValue)], key: &str) -> String {
    object_get(entries, key)
        .and_then(|value| value.as_string())
        .unwrap_or_default()
        .to_string()
}

/// argumentsString normalises a tool-call arguments value to the JSON string
/// the Responses wire shape requires.
fn arguments_string(raw: Option<&JsonValue>) -> String {
    match raw {
        None | Some(JsonValue::Null) => "{}".to_string(),
        Some(JsonValue::String(text)) => {
            if text.is_empty() {
                "{}".to_string()
            } else {
                text.clone()
            }
        }
        Some(other) => other.to_json(),
    }
}

/// toolOutputText flattens a function_call_output value to a chat tool message.
fn tool_output_text(raw: Option<&JsonValue>) -> String {
    match raw {
        None | Some(JsonValue::Null) => String::new(),
        Some(JsonValue::String(text)) => text.clone(),
        Some(JsonValue::Array(parts)) => {
            let texts: Vec<String> = parts
                .iter()
                .filter(|part| !str_at(part.as_object().unwrap_or(&Vec::new()), "text").is_empty())
                .map(|part| str_at(part.as_object().unwrap_or(&Vec::new()), "text"))
                .collect();
            if texts.is_empty() {
                raw.map(|value| value.to_json()).unwrap_or_default()
            } else {
                texts.join("")
            }
        }
        Some(other) => other.to_json(),
    }
}

/// responsesImage maps a Responses input_image to a chat image_url part.
fn responses_image(part: &JsonValue) -> Option<JsonValue> {
    let entries = part.as_object()?;
    let mut url = String::new();
    let mut detail = str_at(entries, "detail");
    match object_get(entries, "image_url") {
        Some(JsonValue::String(text)) => url = text.clone(),
        Some(JsonValue::Object(fields)) => {
            url = str_at(fields, "url");
            let nested = str_at(fields, "detail");
            if !nested.is_empty() {
                detail = nested;
            }
        }
        _ => {}
    }
    if url.is_empty() {
        return None;
    }
    let mut image_url = vec![("url", JsonValue::str(url.as_str()))];
    if !detail.is_empty() {
        image_url.push(("detail", JsonValue::str(detail.as_str())));
    }
    Some(JsonValue::obj(vec![
        ("type", JsonValue::str("image_url")),
        ("image_url", JsonValue::obj(image_url)),
    ]))
}

/// responsesContent converts string or part-array content into chat content.
/// Nothing (an absent field) reads as no content at all, which skips the item.
fn responses_content(raw: Option<&JsonValue>) -> Option<JsonValue> {
    match raw? {
        JsonValue::String(text) => Some(JsonValue::str(text.as_str())),
        JsonValue::Array(parts) => {
            let mut texts: Vec<String> = Vec::new();
            let mut images: Vec<JsonValue> = Vec::new();
            for part in parts {
                let Some(entries) = part.as_object() else {
                    continue;
                };
                match str_at(entries, "type").as_str() {
                    "input_text" | "output_text" | "text" => {
                        let text = str_at(entries, "text");
                        if !text.is_empty() {
                            texts.push(text);
                        }
                    }
                    "input_image" | "image_url" => {
                        if let Some(image) = responses_image(part) {
                            images.push(image);
                        }
                    }
                    // Unknown part types are dropped; they have no chat
                    // equivalent.
                    _ => {}
                }
            }
            if images.is_empty() {
                return Some(JsonValue::str(texts.join("")));
            }
            let mut content = Vec::new();
            let text = texts.join("");
            if !text.is_empty() {
                content.push(JsonValue::obj(vec![
                    ("type", JsonValue::str("text")),
                    ("text", JsonValue::str(text)),
                ]));
            }
            content.extend(images);
            Some(JsonValue::Array(content))
        }
        // Tolerate an unexpected scalar/object by passing it through.
        other => Some(other.clone()),
    }
}

/// responsesMessages flattens input (string or items) and instructions into
/// chat messages. Responses-only items (reasoning, item_reference) are skipped.
fn responses_messages(request: &ResponsesRequest) -> Result<Vec<JsonValue>, String> {
    let mut messages: Vec<JsonValue> = Vec::new();
    if !request.instructions.trim().is_empty() {
        messages.push(JsonValue::obj(vec![
            ("role", JsonValue::str("system")),
            ("content", JsonValue::str(request.instructions.as_str())),
        ]));
    }
    let Some(input) = request.input.as_ref() else {
        if messages.is_empty() {
            return Err("input is required".to_string());
        }
        return Ok(messages);
    };
    if let JsonValue::String(text) = input {
        messages.push(JsonValue::obj(vec![
            ("role", JsonValue::str("user")),
            ("content", JsonValue::str(text.as_str())),
        ]));
        return Ok(messages);
    }
    let JsonValue::Array(items) = input else {
        return Err(format!("invalid input: {}", input.to_json()));
    };
    let mut pending: Vec<JsonValue> = Vec::new();
    for item in items {
        let Some(entries) = item.as_object() else {
            continue;
        };
        match str_at(entries, "type").as_str() {
            "function_call" => pending.push(JsonValue::obj(vec![
                ("id", JsonValue::str(str_at(entries, "call_id").as_str())),
                ("type", JsonValue::str("function")),
                (
                    "function",
                    JsonValue::obj(vec![
                        ("name", JsonValue::str(str_at(entries, "name").as_str())),
                        (
                            "arguments",
                            JsonValue::str(
                                arguments_string(object_get(entries, "arguments")).as_str(),
                            ),
                        ),
                    ]),
                ),
            ])),
            "function_call_output" => {
                flush(&mut messages, &mut pending);
                messages.push(JsonValue::obj(vec![
                    ("role", JsonValue::str("tool")),
                    (
                        "tool_call_id",
                        JsonValue::str(str_at(entries, "call_id").as_str()),
                    ),
                    (
                        "content",
                        JsonValue::str(tool_output_text(object_get(entries, "output")).as_str()),
                    ),
                ]));
            }
            // Responses-only history items have no chat equivalent.
            "reasoning" | "item_reference" => {}
            "" | "message" => {
                flush(&mut messages, &mut pending);
                let raw = str_at(entries, "role");
                let role = match raw.as_str() {
                    "" | "user" => "user",
                    "developer" => "system",
                    "system" | "assistant" => raw.as_str(),
                    _ => "user",
                };
                let Some(content) = responses_content(object_get(entries, "content")) else {
                    continue;
                };
                messages.push(JsonValue::obj(vec![
                    ("role", JsonValue::str(role)),
                    ("content", content),
                ]));
            }
            // Unknown item types are ignored rather than rejected.
            _ => {}
        }
    }
    flush(&mut messages, &mut pending);
    if messages.is_empty() {
        return Err("input is required".to_string());
    }
    Ok(messages)
}

fn flush(messages: &mut Vec<JsonValue>, pending: &mut Vec<JsonValue>) {
    if pending.is_empty() {
        return;
    }
    messages.push(JsonValue::obj(vec![
        ("role", JsonValue::str("assistant")),
        ("content", JsonValue::str("")),
        ("tool_calls", JsonValue::Array(std::mem::take(pending))),
    ]));
}

/// responsesTools converts flat Responses function tools to the chat shape;
/// built-in tools have no chat equivalent and are omitted.
fn responses_tools(tools: &[ResponsesTool]) -> Vec<JsonValue> {
    let mut out = Vec::new();
    for tool in tools {
        if tool.function.is_none() && tool.kind != "function" {
            continue;
        }
        // The nested chat shape wins; a flat declaration is lifted into it.
        let flat = ResponsesFunction {
            name: tool.name.clone(),
            description: tool.description.clone(),
            parameters: tool.parameters.clone(),
            strict: tool.strict,
        };
        let function = tool.function.as_ref().unwrap_or(&flat);
        if function.name.is_empty() {
            continue;
        }
        let mut payload = vec![
            ("name", JsonValue::str(function.name.as_str())),
            ("description", JsonValue::str(function.description.as_str())),
        ];
        if let Some(parameters) = function
            .parameters
            .as_ref()
            .filter(|parameters| !matches!(parameters, JsonValue::Null))
        {
            payload.push(("parameters", parameters.clone()));
        }
        if let Some(strict) = function.strict {
            payload.push(("strict", JsonValue::Bool(strict)));
        }
        out.push(JsonValue::obj(vec![
            ("type", JsonValue::str("function")),
            ("function", JsonValue::obj(payload)),
        ]));
    }
    out
}

/// responsesToolChoice maps a Responses tool_choice to the chat shape.
fn responses_tool_choice(raw: Option<&JsonValue>) -> Option<JsonValue> {
    let raw = raw?;
    if let JsonValue::String(choice) = raw {
        return Some(JsonValue::str(choice.as_str()));
    }
    let entries = raw.as_object()?;
    let kind = str_at(entries, "type");
    let mut name = str_at(entries, "name");
    if let Some(function) = object_get(entries, "function")
        .and_then(|function| function.as_object())
        .map(|function| str_at(function, "name"))
        .filter(|name| !name.is_empty())
    {
        name = function;
    }
    if kind != "function" || name.is_empty() {
        return None;
    }
    Some(JsonValue::obj(vec![
        ("type", JsonValue::str("function")),
        (
            "function",
            JsonValue::obj(vec![("name", JsonValue::str(name.as_str()))]),
        ),
    ]))
}

/// responses_to_chat converts a Responses request to an OpenAI chat-completions
/// body: instructions become a leading system message, flat function tools
/// become chat tools, and generation knobs map onto their chat equivalents.
fn responses_to_chat(request: &ResponsesRequest) -> Result<String, String> {
    let messages = responses_messages(request)?;
    let mut payload = vec![
        ("model", JsonValue::str(request.model.as_str())),
        ("messages", JsonValue::Array(messages)),
    ];
    if let Some(max) = request.max_output_tokens {
        payload.push(("max_tokens", JsonValue::num(max)));
    }
    if let Some(temperature) = request.temperature {
        payload.push(("temperature", JsonValue::Number(temperature)));
    }
    if let Some(top_p) = request.top_p {
        payload.push(("top_p", JsonValue::Number(top_p)));
    }
    if request.stream {
        payload.push(("stream", JsonValue::Bool(true)));
        payload.push((
            "stream_options",
            JsonValue::obj(vec![("include_usage", JsonValue::Bool(true))]),
        ));
    }
    if let Some(store) = request.store {
        payload.push(("store", JsonValue::Bool(store)));
    }
    if !request.metadata.is_empty() {
        payload.push(("metadata", JsonValue::Object(request.metadata.clone())));
    }
    let tools = responses_tools(&request.tools);
    if !tools.is_empty() {
        payload.push(("tools", JsonValue::Array(tools)));
        if let Some(choice) = responses_tool_choice(request.tool_choice.as_ref()) {
            payload.push(("tool_choice", choice));
        }
    }
    Ok(JsonValue::Object(
        payload
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
    .to_json())
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

fn usage_from_chat(usage: ChatUsage) -> JsonValue {
    JsonValue::obj(vec![
        ("input_tokens", JsonValue::num(usage.prompt_tokens)),
        ("output_tokens", JsonValue::num(usage.completion_tokens)),
        ("total_tokens", JsonValue::num(usage.total_tokens)),
    ])
}

/// responsesEnvelope is the response object every non-streaming answer and
/// every streamed event carries.
fn responses_envelope(
    model: &str,
    id: &str,
    created: i64,
    status: &str,
    output: Vec<JsonValue>,
    text: &str,
    usage: ChatUsage,
) -> JsonValue {
    JsonValue::obj(vec![
        ("id", JsonValue::str(id)),
        ("object", JsonValue::str("response")),
        ("created_at", JsonValue::num(created)),
        ("status", JsonValue::str(status)),
        ("model", JsonValue::str(model)),
        ("output", JsonValue::Array(output)),
        ("output_text", JsonValue::str(text)),
        ("usage", usage_from_chat(usage)),
        ("incomplete_details", JsonValue::Null),
        ("error", JsonValue::Null),
    ])
}

fn responses_message_item(id: &str, text: &str, status: &str) -> JsonValue {
    JsonValue::obj(vec![
        ("type", JsonValue::str("message")),
        ("id", JsonValue::str(id)),
        ("role", JsonValue::str("assistant")),
        ("status", JsonValue::str(status)),
        (
            "content",
            JsonValue::Array(vec![JsonValue::obj(vec![
                ("type", JsonValue::str("output_text")),
                ("text", JsonValue::str(text)),
                ("annotations", JsonValue::Array(Vec::new())),
            ])]),
        ),
    ])
}

fn responses_empty_message_item(id: &str, status: &str) -> JsonValue {
    JsonValue::obj(vec![
        ("type", JsonValue::str("message")),
        ("id", JsonValue::str(id)),
        ("role", JsonValue::str("assistant")),
        ("status", JsonValue::str(status)),
        ("content", JsonValue::Array(Vec::new())),
    ])
}

/// responsesItemStatus maps the response status onto an output item status.
fn responses_item_status(status: &str) -> &str {
    if status == "incomplete" {
        "incomplete"
    } else {
        "completed"
    }
}

/// responses_from_chat converts a non-streaming chat completion to the
/// Responses response shape.
fn responses_from_chat(body: &[u8], model: &str) -> String {
    let parsed = parse_json_value(body);
    let choice = parsed.as_ref().and_then(|value| {
        value
            .get("choices")
            .and_then(|choices| choices.as_array())
            .and_then(|choices| choices.first())
    });
    let text = choice
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("content"))
        .and_then(|content| content.as_string())
        .unwrap_or_default()
        .to_string();
    let calls = choice
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("tool_calls"))
        .and_then(|calls| calls.as_array())
        .cloned()
        .unwrap_or_default();
    let mut output: Vec<JsonValue> = Vec::new();
    if !text.is_empty() || calls.is_empty() {
        output.push(responses_message_item(
            &format!("msg_{}", random_token()),
            &text,
            "completed",
        ));
    }
    for call in &calls {
        let function = call.get("function");
        output.push(JsonValue::obj(vec![
            ("type", JsonValue::str("function_call")),
            (
                "id",
                JsonValue::str(format!("fc_{}", random_token()).as_str()),
            ),
            (
                "call_id",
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
                "arguments",
                JsonValue::str(
                    arguments_string(function.and_then(|f| f.get("arguments"))).as_str(),
                ),
            ),
            ("status", JsonValue::str("completed")),
        ]));
    }
    let usage = parsed
        .as_ref()
        .and_then(|value| value.get("usage"))
        .map(ChatUsage::from_value)
        .unwrap_or_default();
    responses_envelope(
        model,
        &format!("resp_{}", random_token()),
        now_secs(),
        "completed",
        output,
        &text,
        usage,
    )
    .to_json()
}

/// responses_error_for_status maps a status onto the Responses error type/code
/// pair, so a provider's own answer keeps its meaning in the envelope.
fn responses_error_for_status(status: u16) -> (&'static str, &'static str) {
    match status {
        429 => ("rate_limit_error", "rate_limit_exceeded"),
        402 => ("insufficient_quota", "insufficient_quota"),
        401 => ("invalid_request_error", "invalid_api_key"),
        403 => ("permission_error", "permission_denied"),
        404 => ("invalid_request_error", "model_not_found"),
        413 => ("invalid_request_error", "request_too_large"),
        status if status >= 500 => ("server_error", "server_error"),
        _ => ("invalid_request_error", "invalid_request"),
    }
}

/// A tool call accumulated across stream chunks: a provider streams the name
/// and the arguments as they arrive, so the whole call is only complete at the
/// end of the stream.
#[derive(Clone, Default)]
struct StreamedToolCall {
    id: String,
    name: String,
    arguments: String,
}

/// StreamResponses translates the upstream chat-completions SSE stream into the
/// Responses SSE vocabulary. Every event is written through the flushing
/// writer, so Codex sees deltas as the model produces them.
struct StreamResponses {
    lines: crate::upstream::SseLines<Box<dyn Read + Send>>,
    out: VecDeque<u8>,
    finished: bool,
    model: String,
    response_id: String,
    message_id: String,
    created: i64,
    text: String,
    text_started: bool,
    usage: ChatUsage,
    tool_calls: BTreeMap<usize, StreamedToolCall>,
    /// How the upstream stream ended: a truncated response is reported
    /// incomplete instead of completed, so a strict client retries rather than
    /// committing a partial answer.
    saw_done: bool,
    finish_reason: String,
}

impl StreamResponses {
    fn new(reader: Box<dyn Read + Send>, model: String) -> Self {
        let mut stream = StreamResponses {
            lines: crate::upstream::SseLines::new(reader),
            out: VecDeque::new(),
            finished: false,
            model,
            response_id: format!("resp_{}", random_token()),
            message_id: format!("msg_{}", random_token()),
            created: now_secs(),
            text: String::new(),
            text_started: false,
            usage: ChatUsage::default(),
            tool_calls: BTreeMap::new(),
            saw_done: false,
            finish_reason: String::new(),
        };
        // The stream opens by telling the client it exists: a Responses client
        // reads the created/in_progress pair before any delta arrives.
        let base = responses_envelope(
            &stream.model,
            &stream.response_id,
            stream.created,
            "in_progress",
            Vec::new(),
            "",
            ChatUsage::default(),
        );
        stream.emit(
            "response.created",
            &JsonValue::obj(vec![
                ("type", JsonValue::str("response.created")),
                ("response", base.clone()),
            ]),
        );
        stream.emit(
            "response.in_progress",
            &JsonValue::obj(vec![
                ("type", JsonValue::str("response.in_progress")),
                ("response", base),
            ]),
        );
        stream
    }

    fn pump(&mut self) -> std::io::Result<()> {
        let Some(payload) = self.lines.next_data()? else {
            self.finish_stream();
            self.finished = true;
            return Ok(());
        };
        if payload == "[DONE]" {
            self.saw_done = true;
            self.finish_stream();
            self.finished = true;
            return Ok(());
        }
        if let Some(chunk) = ChatChunk::parse(&payload) {
            if let Some(usage) = chunk.usage {
                self.usage = usage;
            }
            for choice in &chunk.choices {
                if !choice.finish_reason.is_empty() {
                    self.finish_reason = choice.finish_reason.clone();
                }
                if !choice.content.is_empty() {
                    if !self.text_started {
                        let item = responses_empty_message_item(&self.message_id, "in_progress");
                        self.emit(
                            "response.output_item.added",
                            &JsonValue::obj(vec![
                                ("type", JsonValue::str("response.output_item.added")),
                                ("output_index", JsonValue::num(0)),
                                ("item", item),
                            ]),
                        );
                        let part = JsonValue::obj(vec![
                            ("type", JsonValue::str("output_text")),
                            ("text", JsonValue::str("")),
                            ("annotations", JsonValue::Array(Vec::new())),
                        ]);
                        self.emit(
                            "response.content_part.added",
                            &JsonValue::obj(vec![
                                ("type", JsonValue::str("response.content_part.added")),
                                ("item_id", JsonValue::str(self.message_id.as_str())),
                                ("output_index", JsonValue::num(0)),
                                ("content_index", JsonValue::num(0)),
                                ("part", part),
                            ]),
                        );
                        self.text_started = true;
                    }
                    self.text.push_str(&choice.content);
                    self.emit(
                        "response.output_text.delta",
                        &JsonValue::obj(vec![
                            ("type", JsonValue::str("response.output_text.delta")),
                            ("item_id", JsonValue::str(self.message_id.as_str())),
                            ("output_index", JsonValue::num(0)),
                            ("content_index", JsonValue::num(0)),
                            ("delta", JsonValue::str(choice.content.as_str())),
                            ("logprobs", JsonValue::Array(Vec::new())),
                        ]),
                    );
                }
                for call in &choice.tool_calls {
                    let entry = self.tool_calls.entry(call.index).or_default();
                    if !call.id.is_empty() {
                        entry.id = call.id.clone();
                    }
                    if !call.name.is_empty() {
                        entry.name = call.name.clone();
                    }
                    entry.arguments.push_str(&call.arguments);
                }
            }
        }
        Ok(())
    }

    fn emit(&mut self, event: &str, payload: &JsonValue) {
        self.out
            .extend(format!("event: {event}\ndata: {}\n\n", payload.to_json()).into_bytes());
    }

    fn finish_stream(&mut self) {
        // A stream that ended without a [DONE] sentinel or with a truncating
        // finish reason is reported incomplete, with the partial output still
        // attached.
        let status = if !self.saw_done
            || self.finish_reason == "length"
            || self.finish_reason == "max_tokens"
        {
            "incomplete"
        } else {
            "completed"
        };
        let incomplete_reason = if status == "incomplete" {
            if self.finish_reason == "length" || self.finish_reason == "max_tokens" {
                "max_output_tokens"
            } else {
                "upstream_stream_truncated"
            }
        } else {
            ""
        };
        let message_id = self.message_id.clone();
        let model = self.model.clone();
        let response_id = self.response_id.clone();
        let created = self.created;
        let mut final_output: Vec<JsonValue> = Vec::new();
        if self.text_started {
            let item =
                responses_message_item(&message_id, &self.text, responses_item_status(status));
            let text = self.text.clone();
            self.emit(
                "response.content_part.done",
                &JsonValue::obj(vec![
                    ("type", JsonValue::str("response.content_part.done")),
                    ("item_id", JsonValue::str(message_id.as_str())),
                    ("output_index", JsonValue::num(0)),
                    ("content_index", JsonValue::num(0)),
                    (
                        "part",
                        JsonValue::obj(vec![
                            ("type", JsonValue::str("output_text")),
                            ("text", JsonValue::str(text.as_str())),
                            ("annotations", JsonValue::Array(Vec::new())),
                        ]),
                    ),
                ]),
            );
            self.emit(
                "response.output_text.done",
                &JsonValue::obj(vec![
                    ("type", JsonValue::str("response.output_text.done")),
                    ("item_id", JsonValue::str(message_id.as_str())),
                    ("output_index", JsonValue::num(0)),
                    ("content_index", JsonValue::num(0)),
                    ("text", JsonValue::str(text.as_str())),
                    ("logprobs", JsonValue::Array(Vec::new())),
                ]),
            );
            self.emit(
                "response.output_item.done",
                &JsonValue::obj(vec![
                    ("type", JsonValue::str("response.output_item.done")),
                    ("output_index", JsonValue::num(0)),
                    ("item", item.clone()),
                ]),
            );
            final_output.push(item);
        } else if self.tool_calls.is_empty() {
            // Keep the response shape even when a model answers with nothing.
            let item = responses_empty_message_item(&message_id, "in_progress");
            self.emit(
                "response.output_item.added",
                &JsonValue::obj(vec![
                    ("type", JsonValue::str("response.output_item.added")),
                    ("output_index", JsonValue::num(0)),
                    ("item", item),
                ]),
            );
            let part = JsonValue::obj(vec![
                ("type", JsonValue::str("output_text")),
                ("text", JsonValue::str("")),
                ("annotations", JsonValue::Array(Vec::new())),
            ]);
            self.emit(
                "response.content_part.added",
                &JsonValue::obj(vec![
                    ("type", JsonValue::str("response.content_part.added")),
                    ("item_id", JsonValue::str(message_id.as_str())),
                    ("output_index", JsonValue::num(0)),
                    ("content_index", JsonValue::num(0)),
                    ("part", part),
                ]),
            );
            let item = responses_message_item(&message_id, "", "completed");
            self.emit(
                "response.output_item.done",
                &JsonValue::obj(vec![
                    ("type", JsonValue::str("response.output_item.done")),
                    ("output_index", JsonValue::num(0)),
                    ("item", item),
                ]),
            );
        }
        let calls: Vec<StreamedToolCall> = self.tool_calls.values().cloned().collect();
        for call in &calls {
            let item_id = format!("fc_{}", random_token());
            let output_index = final_output.len();
            let arguments = if call.arguments.trim().is_empty() {
                "{}".to_string()
            } else {
                call.arguments.trim().to_string()
            };
            // The arguments are streamed in chunks as they arrive, not once at
            // the end: Codex and other strict Responses clients render
            // function-call arguments from the delta events, and some refuse to
            // render anything without the terminal done event.
            let item = JsonValue::obj(vec![
                ("type", JsonValue::str("function_call")),
                ("id", JsonValue::str(item_id.as_str())),
                ("call_id", JsonValue::str(call.id.as_str())),
                ("name", JsonValue::str(call.name.as_str())),
                ("arguments", JsonValue::str("")),
                ("status", JsonValue::str("in_progress")),
            ]);
            self.emit(
                "response.output_item.added",
                &JsonValue::obj(vec![
                    ("type", JsonValue::str("response.output_item.added")),
                    ("output_index", JsonValue::num(output_index as i64)),
                    ("item", item),
                ]),
            );
            self.emit(
                "response.function_call_arguments.delta",
                &JsonValue::obj(vec![
                    (
                        "type",
                        JsonValue::str("response.function_call_arguments.delta"),
                    ),
                    ("item_id", JsonValue::str(item_id.as_str())),
                    ("output_index", JsonValue::num(output_index as i64)),
                    ("delta", JsonValue::str(arguments.as_str())),
                ]),
            );
            self.emit(
                "response.function_call_arguments.done",
                &JsonValue::obj(vec![
                    (
                        "type",
                        JsonValue::str("response.function_call_arguments.done"),
                    ),
                    ("item_id", JsonValue::str(item_id.as_str())),
                    ("output_index", JsonValue::num(output_index as i64)),
                    ("arguments", JsonValue::str(arguments.as_str())),
                ]),
            );
            let item = JsonValue::obj(vec![
                ("type", JsonValue::str("function_call")),
                ("id", JsonValue::str(item_id.as_str())),
                ("call_id", JsonValue::str(call.id.as_str())),
                ("name", JsonValue::str(call.name.as_str())),
                ("arguments", JsonValue::str(arguments.as_str())),
                ("status", JsonValue::str("completed")),
            ]);
            self.emit(
                "response.output_item.done",
                &JsonValue::obj(vec![
                    ("type", JsonValue::str("response.output_item.done")),
                    ("output_index", JsonValue::num(output_index as i64)),
                    ("item", item.clone()),
                ]),
            );
            final_output.push(item);
        }
        let text = self.text.clone();
        let mut done = responses_envelope(
            &model,
            &response_id,
            created,
            status,
            final_output,
            &text,
            self.usage,
        );
        if !incomplete_reason.is_empty() {
            done.set(
                "incomplete_details",
                JsonValue::obj(vec![("reason", JsonValue::str(incomplete_reason))]),
            );
        }
        self.emit(
            "response.completed",
            &JsonValue::obj(vec![
                ("type", JsonValue::str("response.completed")),
                ("response", done),
            ]),
        );
        self.out.extend(b"data: [DONE]\n\n");
    }
}

impl Read for StreamResponses {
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
    /// handle_responses serves the Responses API for Codex CLI: it decodes the
    /// Responses request, reuses the chat-completions executor (rotation,
    /// limits, cooldowns, auth, body cap) and translates the answer back.
    pub fn handle_responses(&self, request: &Request) -> Response {
        if request.method != "POST" {
            // 405 with Allow, not a body decode that answers 400 for what is a
            // method mistake.
            let mut response = responses_error(
                405,
                "POST required",
                "invalid_request_error",
                "method_not_allowed",
                0,
            );
            response
                .headers
                .push(("Allow".to_string(), "POST".to_string()));
            return response;
        }
        // Check body size before parsing JSON, matching Go's readChatBody.
        // The cap is DATA (the corpus documents Anthropic's Messages API at
        // 128 MB — rust/docs/providers/ANTHROPIC/status-codes.md), not the
        // compiled mirror of the Go constant.
        if request.body.len() as u64 > self.max_request_body() {
            return responses_error(
                413,
                "request body too large",
                "invalid_request_error",
                "request_too_large",
                0,
            );
        }
        let Some(parsed) = parse_request(&request.body) else {
            return responses_error(
                400,
                "invalid request body: the body is not valid JSON",
                "invalid_request_error",
                "invalid_request",
                0,
            );
        };
        if parsed.model.is_empty() {
            return responses_error(
                400,
                "model is required",
                "invalid_request_error",
                "invalid_request",
                0,
            );
        }
        if !parsed.previous_response_id.is_empty() {
            // The bridge is stateless; conversation history is replayed in
            // input.
        }
        let chat_body = match responses_to_chat(&parsed) {
            Ok(body) => body,
            Err(message) => {
                return responses_error(
                    400,
                    &message,
                    "invalid_request_error",
                    "invalid_request",
                    0,
                );
            }
        };
        let call = match self.prepare_chat(chat_body.as_bytes()) {
            Ok(call) => call,
            Err(failure) => {
                return responses_error(
                    failure.status,
                    &failure.message,
                    &failure.err_type,
                    &failure.code,
                    0,
                );
            }
        };
        let (account, upstream) = match self.forward_chat(&call, &request.headers) {
            Ok(forwarded) => forwarded,
            Err(ForwardError::Limited {
                retry_after,
                reason,
            }) => {
                return responses_error(
                    429,
                    &limit_message_with_reason(retry_after, &reason),
                    "rate_limit_error",
                    "rate_limit_exceeded",
                    retry_after_header(retry_after).unwrap_or_default(),
                );
            }
            Err(ForwardError::Blocked {
                account,
                reason,
                action,
                ..
            }) => {
                // A hard block never wears a retryable shape: 503, no
                // Retry-After, the operator's action named in the message.
                return responses_error(
                    503,
                    &blocked_message(&call.model, &account, &reason, action.as_deref(), None),
                    "server_error",
                    "hard_block",
                    0,
                );
            }
            Err(ForwardError::Caller(reason)) => {
                return responses_error(
                    400,
                    &reason,
                    "invalid_request_error",
                    "payload_rejected",
                    0,
                );
            }
            Err(ForwardError::Unavailable(message)) => {
                return responses_error(503, &message, "server_error", "service_unavailable", 0);
            }
        };
        if !(200..300).contains(&upstream.status) {
            // The provider's own status reaches the client, Retry-After
            // included: an overload the client can wait out must not read as a
            // dead endpoint.
            let after = retry_after_header(upstream.retry_after());
            let body = relayable_body(upstream.status, take_body(upstream.body)).0;
            let (kind, code) = responses_error_for_status(upstream.status);
            return responses_error(
                upstream.status,
                &upstream_error_message(&body, upstream.status),
                kind,
                code,
                after.unwrap_or_default(),
            );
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
            // instead of being invisible to every defence.
            // The frameless-body verdict only describes a real event stream;
            // a buffered fallback completion must never bench the pair
            // (REAL-WORLD-CHAT D2).
            let event_stream = upstream.is_event_stream();
            let tapped = StreamTap::new(
                reader_of(upstream.body),
                self.stream_outcome_watch(&account, &call.model),
                event_stream,
            );
            return Response::streaming(
                200,
                vec![
                    ("Content-Type".to_string(), "text/event-stream".to_string()),
                    ("Cache-Control".to_string(), "no-cache".to_string()),
                    // Stop proxies (nginx and friends) from buffering the SSE
                    // stream.
                    ("X-Accel-Buffering".to_string(), "no".to_string()),
                ],
                Box::new(StreamResponses::new(Box::new(tapped), parsed.model.clone())),
            );
        }
        Response::json(
            200,
            &responses_from_chat(&take_body(upstream.body), &parsed.model),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::CatalogEntry;
    use crate::http::Request;
    use crate::server::{Account, Config, Loopback, Server};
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
            id: "thresp/a:free".to_string(),
            family: "thresp".to_string(),
            model: "a:free".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            // The request this test sends carries an image part, and the
            // bridge now checks a model's advertised modalities before it
            // spends a provider call on a payload the provider would refuse
            // ("image sent to a model without multimodal support" — every
            // family that documents the check). A catalog entry that serves
            // images must say so.
            modalities: vec!["text".to_string(), "image".to_string()],
            image_verdict: None,
        }]);
        server
    }

    fn account(id: &str, url: &str) -> Account {
        Account {
            id: id.to_string(),
            family: "thresp".to_string(),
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
        request("POST", "/v1/responses", body)
    }

    fn entry() -> JsonValue {
        parse_json_value(br#"{"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":1,"total_tokens":4}}"#)
            .expect("a chat answer")
    }

    #[test]
    fn a_responses_request_becomes_a_chat_body() {
        let upstream = Loopback::json(
            r#"{"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":1,"total_tokens":4}}"#,
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let body = r#"{
            "model":"thresp/a:free",
            "instructions":"be brief",
            "input":[{"type":"message","role":"user","content":[
                {"type":"input_text","text":"hi"},
                {"type":"input_image","image_url":"data:image/png;base64,AA"}]}],
            "tools":[
                {"type":"function","name":"shell","description":"run a command","parameters":{"type":"object","properties":{"cmd":{"type":"string"}}}},
                {"type":"web_search"}],
            "tool_choice":{"type":"function","name":"shell"},
            "max_output_tokens":64,
            "temperature":0.2,
            "top_p":0.9,
            "store":false,
            "metadata":{"trace":"abc"},
            "previous_response_id":"resp_old",
            "reasoning":{"effort":"low"},
            "verbosity":"low",
            "unknown_field":{"x":1}
        }"#;
        let response = server.route(&post(body));
        assert_eq!(response.status, 200, "{}", body_of(&response));
        let sent = upstream.captured();
        // The account's key replaces the client's, which must not leak.
        assert_eq!(sent.header("Authorization"), Some("Bearer k1"));
        let chat = String::from_utf8_lossy(&sent.body).to_string();
        assert!(chat.contains(r#""model":"a:free""#), "{chat}");
        assert!(chat.contains(r#""max_tokens":64"#), "{chat}");
        assert!(chat.contains(r#""temperature":0.2"#), "{chat}");
        assert!(chat.contains(r#""top_p":0.9"#), "{chat}");
        assert!(chat.contains(r#""store":false"#), "{chat}");
        assert!(chat.contains(r#""metadata":{"trace":"abc"}"#), "{chat}");
        assert!(
            chat.contains(r#""messages":[{"role":"system","content":"be brief"}"#),
            "{chat}"
        );
        assert!(chat.contains(r#""type":"image_url""#), "{chat}");
        assert!(
            chat.contains(r#""url":"data:image/png;base64,AA""#),
            "{chat}"
        );
        // Only the function tool has a chat equivalent; the built-in is dropped.
        // The built-in tool has no chat equivalent, so it is dropped; the function
        // tool keeps its schema.
        assert!(!chat.contains("web_search"), "{chat}");
        assert!(
            chat.contains(
                r#""parameters":{"type":"object","properties":{"cmd":{"type":"string"}}}"#
            ),
            "{chat}"
        );
        assert!(
            chat.contains(r#""tool_choice":{"type":"function","function":{"name":"shell"}}"#),
            "{chat}"
        );
    }

    #[test]
    fn the_input_shapes_flatten_into_chat_messages() {
        // A string input is one user message.
        let body = responses_to_chat(&ResponsesRequest {
            model: "m".to_string(),
            input: Some(JsonValue::str("hello")),
            ..Default::default()
        })
        .expect("translates");
        assert!(
            body.contains(r#""messages":[{"role":"user","content":"hello"}]"#),
            "{body}"
        );

        // The history items Codex replays: a developer message, a function call
        // and its output.
        let body = responses_to_chat(&ResponsesRequest {
            model: "m".to_string(),
            input: Some(parse_json_value(
                br#"[{"type":"message","role":"developer","content":"rules"},
                     {"type":"function_call","call_id":"call_1","name":"shell","arguments":"{\"cmd\":\"ls\"}"},
                     {"type":"function_call_output","call_id":"call_1","output":"ok"},
                     {"type":"reasoning","summary":[]}]"#,
            )
            .expect("input")),
            ..Default::default()
        })
        .expect("translates");
        assert!(
            body.contains(r#"{"role":"system","content":"rules"}"#),
            "{body}"
        );
        assert!(
            body.contains(r#"{"role":"assistant","content":"","tool_calls":[{"id":"call_1","type":"function","function":{"name":"shell","arguments":"{\"cmd\":\"ls\"}"}}]}"#),
            "{body}"
        );
        assert!(
            body.contains(r#"{"role":"tool","tool_call_id":"call_1","content":"ok"}"#),
            "{body}"
        );
    }

    #[test]
    fn a_non_stream_answer_carries_the_response_envelope() {
        let upstream = Loopback::json(
            r#"{"choices":[{"message":{"content":"hello world"},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":2,"total_tokens":12}}"#,
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&post(r#"{"model":"thresp/a:free","input":"hi"}"#));
        assert_eq!(response.status, 200, "{}", body_of(&response));
        let body = body_of(&response);
        assert!(body.contains(r#""object":"response""#), "{body}");
        assert!(body.contains(r#""status":"completed""#), "{body}");
        assert!(body.contains(r#""model":"thresp/a:free""#), "{body}");
        assert!(body.contains(r#""output_text":"hello world""#), "{body}");
        assert!(
            body.contains(r#""type":"output_text","text":"hello world""#),
            "{body}"
        );
        assert!(body.contains(r#""input_tokens":10"#), "{body}");
        assert!(body.contains(r#""incomplete_details":null"#), "{body}");
        assert!(body.contains(r#""error":null"#), "{body}");
        assert!(body.contains(r#""id":"resp_"#), "{body}");
    }

    #[test]
    fn a_function_call_answer_is_a_function_call_item() {
        let upstream = Loopback::json(
            r#"{"choices":[{"message":{"content":null,"tool_calls":[{"id":"call_9","type":"function","function":{"name":"shell","arguments":"{\"cmd\":\"pwd\"}"}}]},"finish_reason":"tool_calls"}]}"#,
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&post(r#"{"model":"thresp/a:free","input":"run pwd"}"#));
        assert_eq!(response.status, 200, "{}", body_of(&response));
        let body = body_of(&response);
        assert!(body.contains(r#""output_text":"""#), "{body}");
        assert!(
            body.contains(r#""type":"function_call","id":"fc_"#),
            "{body}"
        );
        assert!(
            body.contains(
                r#""call_id":"call_9","name":"shell","arguments":"{\"cmd\":\"pwd\"}","status":"completed""#
            ),
            "{body}"
        );
    }

    #[test]
    fn a_stream_speaks_the_responses_vocabulary() {
        let upstream = Loopback::event_stream(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":2,\"completion_tokens\":1,\"total_tokens\":3}}\n\n\
             data: [DONE]\n\n",
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let mut response = server.route(&post(
            r#"{"model":"thresp/a:free","input":"hi","stream":true}"#,
        ));
        assert_eq!(response.status, 200);
        assert!(
            response
                .headers
                .iter()
                .any(|(name, value)| name == "X-Accel-Buffering" && value == "no")
        );
        let mut raw = Vec::new();
        response
            .stream
            .take()
            .expect("a stream")
            .0
            .read_to_end(&mut raw)
            .expect("drain the stream");
        let text = String::from_utf8_lossy(&raw).to_string();
        let events: Vec<&str> = text
            .lines()
            .filter_map(|line| line.strip_prefix("event: "))
            .collect();
        assert_eq!(
            events,
            vec![
                "response.created",
                "response.in_progress",
                "response.output_item.added",
                "response.content_part.added",
                "response.output_text.delta",
                "response.output_text.delta",
                "response.content_part.done",
                "response.output_text.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{text}"
        );
        assert!(text.contains(r#""delta":"Hel""#), "{text}");
        assert!(text.contains(r#""delta":"lo""#), "{text}");
        assert!(text.contains(r#""status":"completed""#), "{text}");
        assert!(text.contains(r#""output_text":"Hello""#), "{text}");
        assert!(text.contains(r#""output_tokens":1"#), "{text}");
        assert!(text.ends_with("data: [DONE]\n\n"), "{text}");
    }

    #[test]
    fn a_tool_call_stream_renders_the_arguments_it_streamed() {
        let upstream = Loopback::event_stream(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_7\",\"function\":{\"name\":\"shell\",\"arguments\":\"{\\\"cmd\\\":\"}}]}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"ls\\\"}\"}}]}}]}\n\n\
             data: [DONE]\n\n",
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let mut response = server.route(&post(
            r#"{"model":"thresp/a:free","input":"run ls","stream":true}"#,
        ));
        let mut raw = Vec::new();
        response
            .stream
            .take()
            .expect("a stream")
            .0
            .read_to_end(&mut raw)
            .expect("drain the stream");
        let text = String::from_utf8_lossy(&raw).to_string();
        assert!(
            text.contains("response.function_call_arguments.delta"),
            "{text}"
        );
        assert!(
            text.contains("response.function_call_arguments.done"),
            "{text}"
        );
        assert!(
            text.contains(r#""arguments":"{\"cmd\":\"ls\"}","status":"completed""#),
            "{text}"
        );
        assert!(text.contains(r#""call_id":"call_7""#), "{text}");
    }

    #[test]
    fn a_truncated_stream_is_reported_incomplete() {
        // Intentionally no data: [DONE]: the stream is cut.
        let upstream = Loopback::event_stream(
            "data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"length\"}]}\n\n",
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let mut response = server.route(&post(
            r#"{"model":"thresp/a:free","input":"hi","stream":true}"#,
        ));
        let mut raw = Vec::new();
        response
            .stream
            .take()
            .expect("a stream")
            .0
            .read_to_end(&mut raw)
            .expect("drain the stream");
        let text = String::from_utf8_lossy(&raw).to_string();
        assert!(text.contains(r#""status":"incomplete""#), "{text}");
        assert!(text.contains(r#""reason":"max_output_tokens""#), "{text}");
        // The partial output is still attached, so a strict client can retry
        // rather than commit the answer.
        assert!(text.contains("partial"), "{text}");
    }

    #[test]
    fn a_missing_model_is_refused_before_the_provider() {
        let upstream = Loopback::json("{}");
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&post(r#"{"input":"hi"}"#));
        assert_eq!(response.status, 400);
        assert!(body_of(&response).contains(r#""code":"invalid_request""#));
    }

    #[test]
    fn an_unknown_model_is_a_responses_error() {
        let upstream = Loopback::json("{}");
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&post(r#"{"model":"thresp/nope","input":"hi"}"#));
        assert_eq!(response.status, 404);
        let body = body_of(&response);
        assert!(body.contains("unknown model thresp/nope"), "{body}");
        assert!(body.contains(r#""code":"model_not_found""#), "{body}");
    }

    #[test]
    fn a_roster_model_answers_retryable_not_unknown() {
        let server = bridge(vec![account("1", Loopback::json("{}").url())]);
        // An empty catalog leaves the roster remembering the model it served,
        // so a gated model answers retryable rather than unknown.
        server.set_catalog(Vec::new());
        let response = server.route(&post(r#"{"model":"thresp/a:free","input":"hi"}"#));
        assert_eq!(response.status, 503);
        let body = body_of(&response);
        assert!(
            body.contains("known but not being served right now"),
            "{body}"
        );
        assert!(body.contains(r#""code":"model_unavailable""#), "{body}");
    }

    #[test]
    fn a_get_on_responses_answers_405_with_allow() {
        let server = bridge(Vec::new());
        let response = server.route(&request("GET", "/v1/responses", ""));
        assert_eq!(response.status, 405);
        assert_eq!(
            response
                .headers
                .iter()
                .find(|(name, _)| name == "Allow")
                .map(|(_, value)| value.as_str()),
            Some("POST")
        );
        assert!(body_of(&response).contains(r#""code":"method_not_allowed""#));
    }

    #[test]
    fn a_body_that_is_not_json_is_reported_as_the_body() {
        let upstream = Loopback::json("{}");
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&post("not json"));
        assert_eq!(response.status, 400);
        assert!(body_of(&response).contains("invalid request body"));
        assert!(body_of(&response).contains(r#""type":"invalid_request_error""#));
    }

    #[test]
    fn an_unauthenticated_request_is_refused_in_the_responses_envelope() {
        let mut request = post(r#"{"model":"thresp/a:free","input":"hi"}"#);
        request.headers.clear();
        let response = bridge(Vec::new()).route(&request);
        assert_eq!(response.status, 401);
        let body = body_of(&response);
        assert!(body.contains(r#""type":"invalid_request_error""#), "{body}");
        assert!(body.contains(r#""code":"invalid_api_key""#), "{body}");
    }

    #[test]
    fn an_upstream_client_error_keeps_its_status_and_envelope() {
        let upstream =
            Loopback::status(400, r#"{"error":{"message":"bad request from provider"}}"#);
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&post(r#"{"model":"thresp/a:free","input":"hi"}"#));
        assert_eq!(response.status, 400, "{}", body_of(&response));
        let body = body_of(&response);
        assert!(
            body.contains(r#""message":"bad request from provider""#),
            "{body}"
        );
        assert!(body.contains(r#""type":"invalid_request_error""#), "{body}");
    }

    #[test]
    fn a_limit_error_envelope_carries_retry_after() {
        let upstream = Loopback::status(429, r#"{"error":{"message":"slow down"}}"#);
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&post(r#"{"model":"thresp/a:free","input":"hi"}"#));
        assert_eq!(response.status, 429, "{}", body_of(&response));
        assert_eq!(
            response
                .headers
                .iter()
                .find(|(name, _)| name == "Retry-After")
                .map(|(_, value)| value.as_str()),
            None,
            "a limited account with no hint sends no Retry-After"
        );
        let body = body_of(&response);
        assert!(body.contains(r#""type":"rate_limit_error""#), "{body}");
        assert!(body.contains(r#""code":"rate_limit_exceeded""#), "{body}");
        assert!(body.contains(r#""param":null"#), "{body}");
    }

    #[test]
    fn the_rotation_tries_the_next_account_after_a_limit() {
        let first = Loopback::status(402, r#"{"error":{"message":"payment required"}}"#);
        let second = Loopback::json(
            r#"{"choices":[{"message":{"content":"rotated"},"finish_reason":"stop"}]}"#,
        );
        let server = bridge(vec![account("1", first.url()), account("2", second.url())]);
        let response = server.route(&post(r#"{"model":"thresp/a:free","input":"hi"}"#));
        assert_eq!(response.status, 200, "{}", body_of(&response));
        assert!(body_of(&response).contains(r#""output_text":"rotated""#));
        // The benched account is out of the rotation for that model until its cooldown lifts.
        assert!(server.account_cooling("1", "thresp/a:free"));
        assert!(!server.account_cooling("2", "thresp/a:free"));
    }

    #[test]
    fn an_empty_input_is_refused_before_the_provider() {
        let upstream = Loopback::json("{}");
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&post(
            r#"{"model":"thresp/a:free","input":[{"type":"reasoning","summary":[]}]}"#,
        ));
        assert_eq!(response.status, 400);
        assert!(body_of(&response).contains("input is required"));
    }

    #[test]
    fn a_chat_answer_without_a_choice_still_answers_the_envelope() {
        let upstream = Loopback::json("{}");
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&post(r#"{"model":"thresp/a:free","input":"hi"}"#));
        assert_eq!(response.status, 200, "{}", body_of(&response));
        let body = body_of(&response);
        assert!(body.contains(r#""object":"response""#), "{body}");
        assert!(
            body.contains(r#""output":[{},{},{}]"#) || body.contains(r#""output_text":"""#),
            "{body}"
        );
        let _ = entry();
    }
}
