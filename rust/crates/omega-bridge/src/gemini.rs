//! Rust port of Go file `internal/bridge/gemini.go` - the Gemini-compatible
//! surface, so Gemini-only clients (Antigravity CLI) can use the managed
//! accounts by pointing GOOGLE_GEMINI_BASE_URL at the bridge.
//!
//! Requests are translated to the chat wire the rest of the bridge already
//! speaks, and answers (SSE streams included) are translated back into the
//! Gemini shape incrementally, so a client sees the answer as it forms.
//!
//! The one Responses-envelope piece the router needs lives here as well: the
//! router answers an unauthorized or wrong-method Responses request before the
//! Responses module is reached, and the envelope both mounts share is one
//! function rather than two spellings of it.

use std::collections::{BTreeMap, VecDeque};
use std::io::Read;

use crate::catalog::{CatalogEntry, JsonValue, object_get, parse_json_value};
use crate::http::{Request, Response};
use crate::server::{
    ChatCall, ChatChunk, ChatUsage, ForwardError, Server, blocked_message,
    limit_message_with_reason, measure_payload, reader_of, retry_after_header, take_body,
};
use crate::upstream::{relayable_body, upstream_error_message};
use crate::verdict::StreamTap;

/// responses_error renders the Responses error envelope. Retry-After is kept
/// for the 429s so a client backs off through the rotation instead of
/// hammering a benched account.
pub(crate) fn responses_error(
    status: u16,
    message: &str,
    kind: &str,
    code: &str,
    retry: u64,
) -> Response {
    let mut response = Response::json(
        status,
        &JsonValue::obj(vec![(
            "error",
            JsonValue::obj(vec![
                ("message", JsonValue::str(message)),
                ("type", JsonValue::str(kind)),
                ("param", JsonValue::Null),
                ("code", JsonValue::str(code)),
            ]),
        )])
        .to_json(),
    );
    if retry > 0 {
        response
            .headers
            .push(("Retry-After".to_string(), retry.to_string()));
    }
    response
}

/// gemini_error mirrors the Gemini error envelope so client SDKs can parse it.
fn gemini_error(status: u16, message: &str, code: &str) -> Response {
    Response::json(
        status,
        &JsonValue::obj(vec![(
            "error",
            JsonValue::obj(vec![
                ("code", JsonValue::num(status as i64)),
                ("message", JsonValue::str(message)),
                ("status", JsonValue::str(code)),
            ]),
        )])
        .to_json(),
    )
}

/// gemini_code maps an upstream status onto a Gemini error status string.
fn gemini_code(status: u16) -> &'static str {
    match status {
        429 => "RESOURCE_EXHAUSTED",
        404 => "NOT_FOUND",
        400..500 => "INVALID_ARGUMENT",
        _ => "INTERNAL",
    }
}

fn str_at(entries: &[(String, JsonValue)], key: &str) -> String {
    object_get(entries, key)
        .and_then(|value| value.as_string())
        .unwrap_or_default()
        .to_string()
}

/// One part of a Gemini content turn. The Go shape keeps raw JSON for the
/// structured fields, so a part is exactly one of these; `Unknown` is the Go
/// switch's default branch, which is refused rather than dropped.
enum Part {
    Text(String),
    /// mimeType, base64 data.
    Inline(String, String),
    /// name, arguments.
    Call(String, Option<JsonValue>),
    /// name, response payload.
    Reply(String, Option<JsonValue>),
    Unknown,
}

fn parse_part(value: &JsonValue) -> Part {
    let Some(object) = value.as_object() else {
        return Part::Unknown;
    };
    if let Some(text) = object_get(object, "text")
        .and_then(|v| v.as_string())
        .filter(|text| !text.is_empty())
    {
        return Part::Text(text.to_string());
    }
    if let Some(data) = object_get(object, "inlineData").and_then(|v| v.as_object()) {
        return Part::Inline(str_at(data, "mimeType"), str_at(data, "data"));
    }
    if let Some(call) = object_get(object, "functionCall").and_then(|v| v.as_object()) {
        return Part::Call(str_at(call, "name"), object_get(call, "args").cloned());
    }
    if let Some(reply) = object_get(object, "functionResponse").and_then(|v| v.as_object()) {
        return Part::Reply(
            str_at(reply, "name"),
            object_get(reply, "response").cloned(),
        );
    }
    Part::Unknown
}

struct Content {
    role: String,
    parts: Vec<Part>,
}

struct Sampling {
    max_output_tokens: Option<i64>,
    temperature: Option<f64>,
    top_p: Option<f64>,
    stop_sequences: Vec<String>,
}

/// The generateContent body, in the fields the bridge translates. Unknown
/// fields are ignored by the reader rather than rejected, so newer clients
/// keep working.
struct Gemini {
    contents: Vec<Content>,
    system: Option<Content>,
    sampling: Option<Sampling>,
    /// tools[].functionDeclarations.
    tools: Vec<Vec<(String, String, Option<JsonValue>)>>,
    tool_mode: String,
}

fn parse_gemini(body: &[u8]) -> Option<Gemini> {
    let root = parse_json_value(body)?;
    let object = root.as_object()?;
    let parts_of = |field: Option<&JsonValue>| -> Vec<Part> {
        field
            .and_then(|value| value.as_array())
            .map(|items| items.iter().map(parse_part).collect())
            .unwrap_or_default()
    };
    let content = |value: &JsonValue| -> Option<Content> {
        Some(Content {
            role: str_at(value.as_object()?, "role"),
            parts: parts_of(
                value
                    .as_object()
                    .and_then(|entries| object_get(entries, "parts")),
            ),
        })
    };
    let tool_mode = tool_config_mode(object);
    Some(Gemini {
        contents: object_get(object, "contents")
            .and_then(|value| value.as_array())
            .map(|items| items.iter().filter_map(content).collect())
            .unwrap_or_default(),
        system: object_get(object, "systemInstruction").and_then(content),
        sampling: object_get(object, "generationConfig").and_then(|value| {
            let entries = value.as_object()?;
            Some(Sampling {
                max_output_tokens: object_get(entries, "maxOutputTokens").and_then(|v| v.as_i64()),
                temperature: object_get(entries, "temperature").and_then(|v| v.as_f64()),
                top_p: object_get(entries, "topP").and_then(|v| v.as_f64()),
                stop_sequences: object_get(entries, "stopSequences")
                    .and_then(|v| v.as_array())
                    .map(|items| {
                        items
                            .iter()
                            .map(|item| item.as_string().unwrap_or_default().to_string())
                            .collect()
                    })
                    .unwrap_or_default(),
            })
        }),
        tools: object_get(object, "tools")
            .and_then(|value| value.as_array())
            .map(|tools| {
                tools
                    .iter()
                    .filter_map(|tool| tool.as_object())
                    .filter_map(|entries| {
                        object_get(entries, "functionDeclarations")?
                            .as_array()
                            .cloned()
                    })
                    .map(|declarations| {
                        declarations
                            .iter()
                            .filter_map(|declaration| declaration.as_object())
                            .map(|entries| {
                                (
                                    str_at(entries, "name"),
                                    str_at(entries, "description"),
                                    object_get(entries, "parameters").cloned(),
                                )
                            })
                            .collect()
                    })
                    .collect()
            })
            .unwrap_or_default(),
        tool_mode,
    })
}

/// tool_config_mode reads toolConfig.functionCallingConfig.mode, the knob that
/// decides whether the model must call a function.
fn tool_config_mode(object: &[(String, JsonValue)]) -> String {
    object_get(object, "toolConfig")
        .and_then(|tool| tool.as_object())
        .and_then(|tool| object_get(tool, "functionCallingConfig"))
        .and_then(|config| config.as_object())
        .map(|config| str_at(config, "mode"))
        .unwrap_or_default()
}
/// The chat body under construction: the messages, plus the synthetic call ids
/// a Gemini function call received so the matching functionResponse becomes a
/// tool message naming the right tool_call_id.
#[derive(Default)]
struct ChatBody {
    messages: Vec<JsonValue>,
    /// A FIFO queue of the calls made to each name, consumed one per response.
    ///
    /// This was a `HashMap<String, String>` keyed by function NAME, so a second
    /// call to the same name OVERWROTE the first id and every response for that
    /// name got the LAST id issued. Two parallel calls to one tool — reading
    /// several files, which is routine — then produced an assistant message
    /// carrying `call_read-file_1` and `call_read-file_2` followed by two tool
    /// messages BOTH claiming `call_read-file_2`: one id unanswered, the other
    /// answered twice.
    ///
    /// That is a documented 400 across the provider corpus — "an assistant
    /// message with `tool_calls` must be followed by tool messages responding to
    /// each `tool_call_id`" — and it is PERMANENT, because the Gemini wire shape
    /// carries no id at all: `functionCall` parts hold only name and args, so the
    /// client has nothing to echo back and replays the same history every turn.
    /// Every replay reproduced the same duplicate, and a 400 is non-retryable for
    /// these clients, so the session was simply dead.
    ///
    /// A per-name queue pairs them in order. Correlation can only use name plus
    /// order, because the protocol carries no id; a client answering out of order
    /// would put content under the wrong call, but the layout stays valid — each
    /// id exactly once — so the provider still accepts it, which is strictly
    /// better than a guaranteed duplicate-plus-missing.
    call_ids: std::collections::HashMap<String, VecDeque<String>>,
    call_seq: usize,
}

impl ChatBody {
    fn append(&mut self, role: &str, parts: &[Part]) -> Result<(), String> {
        let mut texts: Vec<String> = Vec::new();
        let mut images: Vec<JsonValue> = Vec::new();
        let mut calls: Vec<JsonValue> = Vec::new();
        for part in parts {
            match part {
                Part::Text(text) => texts.push(text.clone()),
                Part::Inline(mime, data) => {
                    if !mime.starts_with("image/") {
                        return Err(format!("unsupported inline mime type {mime:?}"));
                    }
                    images.push(JsonValue::obj(vec![
                        ("type", JsonValue::str("image_url")),
                        (
                            "image_url",
                            JsonValue::obj(vec![(
                                "url",
                                JsonValue::str(format!("data:{mime};base64,{data}")),
                            )]),
                        ),
                    ]));
                }
                Part::Call(name, args) => {
                    self.call_seq += 1;
                    let id = format!("call_{}_{}", slug(name), self.call_seq);
                    self.call_ids
                        .entry(name.clone())
                        .or_default()
                        .push_back(id.clone());
                    calls.push(JsonValue::obj(vec![
                        ("id", JsonValue::str(id)),
                        ("type", JsonValue::str("function")),
                        (
                            "function",
                            JsonValue::obj(vec![
                                ("name", JsonValue::str(name.as_str())),
                                ("arguments", JsonValue::str(arguments(args.as_ref()))),
                            ]),
                        ),
                    ]));
                }
                Part::Reply(name, payload) => {
                    // A tool result becomes a tool message naming the call it
                    // answers; without one the upstream would see the JSON as a
                    // user message.
                    let id = self
                        .call_ids
                        .get_mut(name)
                        .and_then(|pending| pending.pop_front())
                        .unwrap_or_else(|| "call_unknown".to_string());
                    self.messages.push(JsonValue::obj(vec![
                        ("role", JsonValue::str("tool")),
                        ("tool_call_id", JsonValue::str(id)),
                        ("name", JsonValue::str(name.as_str())),
                        ("content", JsonValue::str(arguments(payload.as_ref()))),
                    ]));
                }
                Part::Unknown => {
                    return Err(
                        "unsupported part: no text, inlineData, functionCall or functionResponse"
                            .to_string(),
                    );
                }
            }
        }
        let text = texts.join("");
        if !calls.is_empty() {
            let mut message = vec![
                ("role", JsonValue::str(role)),
                ("tool_calls", JsonValue::Array(calls)),
            ];
            if !text.is_empty() {
                message.push(("content", JsonValue::str(text)));
            }
            self.messages.push(JsonValue::obj(message));
            return Ok(());
        }
        if text.is_empty() && images.is_empty() {
            return Ok(());
        }
        if images.is_empty() {
            self.messages.push(JsonValue::obj(vec![
                ("role", JsonValue::str(role)),
                ("content", JsonValue::str(text)),
            ]));
            return Ok(());
        }
        let mut content = images;
        if !text.is_empty() {
            content.push(JsonValue::obj(vec![
                ("type", JsonValue::str("text")),
                ("text", JsonValue::str(text)),
            ]));
        }
        self.messages.push(JsonValue::obj(vec![
            ("role", JsonValue::str(role)),
            ("content", JsonValue::Array(content)),
        ]));
        Ok(())
    }
}

/// arguments is the JSON text a function payload travels as: the chat wire
/// carries it as a string, and an absent payload is an empty object.
fn arguments(payload: Option<&JsonValue>) -> String {
    match payload {
        None | Some(JsonValue::Null) => "{}".to_string(),
        Some(value) => {
            if let Some(text) = value.as_string() {
                if text.is_empty() {
                    return "{}".to_string();
                }
                return text.to_string();
            }
            value.to_json()
        }
    }
}

/// slug makes a function name safe for a synthetic tool_call id.
fn slug(name: &str) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|ch| {
            if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
                ch
            } else {
                '-'
            }
        })
        .collect();
    if slug.is_empty() {
        "fn".to_string()
    } else {
        slug
    }
}

/// gemini_to_openai converts a Gemini generateContent body to an OpenAI chat
/// body, mapping explicit generation config (including zero values), inline
/// images and tool-role turns.
fn gemini_to_openai(model: &str, request: &Gemini, stream: bool) -> Result<String, String> {
    let mut body = ChatBody::default();
    if let Some(system) = &request.system {
        body.append("system", &system.parts)?;
    }
    for content in &request.contents {
        let role = match content.role.as_str() {
            "" | "user" => "user",
            "model" => "assistant",
            // Function results already became tool messages inside append;
            // anything left is a plain tool answer.
            "tool" => "user",
            other => other,
        };
        body.append(role, &content.parts)?;
    }
    if body.messages.is_empty() {
        return Err("no contents".to_string());
    }
    let mut payload = vec![
        ("model", JsonValue::str(model)),
        ("messages", JsonValue::Array(body.messages)),
    ];
    if stream {
        payload.push(("stream", JsonValue::Bool(true)));
        payload.push((
            "stream_options",
            JsonValue::obj(vec![("include_usage", JsonValue::Bool(true))]),
        ));
    }
    if let Some(sampling) = &request.sampling {
        if let Some(max) = sampling.max_output_tokens {
            payload.push(("max_tokens", JsonValue::num(max)));
        }
        if let Some(temperature) = sampling.temperature {
            payload.push(("temperature", JsonValue::Number(temperature)));
        }
        if let Some(top_p) = sampling.top_p {
            payload.push(("top_p", JsonValue::Number(top_p)));
        }
        if !sampling.stop_sequences.is_empty() {
            payload.push((
                "stop",
                JsonValue::Array(
                    sampling
                        .stop_sequences
                        .iter()
                        .map(|stop| JsonValue::str(stop.as_str()))
                        .collect(),
                ),
            ));
        }
    }
    let tools = gemini_tools(&request.tools);
    if !tools.is_empty() {
        payload.push(("tools", JsonValue::Array(tools)));
    }
    if let Some(choice) = gemini_tool_choice(&request.tool_mode) {
        payload.push(("tool_choice", JsonValue::str(choice)));
    }
    Ok(JsonValue::Object(
        payload
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
    .to_json())
}

/// gemini_tools maps tools[].functionDeclarations onto the OpenAI function-tool
/// shape. A declaration whose parameters are absent is passed through with an
/// empty object schema, which every provider accepts.
fn gemini_tools(groups: &[Vec<(String, String, Option<JsonValue>)>]) -> Vec<JsonValue> {
    groups
        .iter()
        .flatten()
        .filter(|(name, _, _)| !name.is_empty())
        .map(|(name, description, parameters)| {
            let mut function = vec![
                ("name", JsonValue::str(name.as_str())),
                ("description", JsonValue::str(description.as_str())),
            ];
            match parameters {
                Some(parameters) if !matches!(parameters, JsonValue::Null) => {
                    function.push(("parameters", parameters.clone()))
                }
                _ => function.push((
                    "parameters",
                    JsonValue::obj(vec![
                        ("type", JsonValue::str("object")),
                        ("properties", JsonValue::Object(Vec::new())),
                    ]),
                )),
            }
            JsonValue::obj(vec![
                ("type", JsonValue::str("function")),
                ("function", JsonValue::obj(function)),
            ])
        })
        .collect()
}

fn gemini_tool_choice(mode: &str) -> Option<&'static str> {
    match mode.trim().to_uppercase().as_str() {
        "AUTO" => Some("auto"),
        "ANY" => Some("required"),
        "NONE" => Some("none"),
        _ => None,
    }
}

/// gemini_finish maps a chat finish reason onto the Gemini vocabulary.
fn gemini_finish(reason: &str) -> &'static str {
    match reason {
        "length" => "MAX_TOKENS",
        "content_filter" => "SAFETY",
        _ => "STOP",
    }
}

/// gemini_args turns the OpenAI tool-call arguments (a JSON *string* on the
/// wire) into the JSON *object* Gemini's functionCall.args expects. A provider
/// that emits invalid JSON yields {} rather than a broken candidate.
fn gemini_args(value: Option<&JsonValue>) -> JsonValue {
    let text = match value {
        None | Some(JsonValue::Null) => return JsonValue::Object(Vec::new()),
        Some(JsonValue::String(text)) => text.trim().to_string(),
        Some(other) => return other.clone(),
    };
    if text.is_empty() {
        return JsonValue::Object(Vec::new());
    }
    parse_json_value(text.as_bytes()).unwrap_or(JsonValue::Object(Vec::new()))
}

fn usage_metadata(usage: ChatUsage) -> JsonValue {
    JsonValue::obj(vec![
        ("promptTokenCount", JsonValue::num(usage.prompt_tokens)),
        (
            "candidatesTokenCount",
            JsonValue::num(usage.completion_tokens),
        ),
        ("totalTokenCount", JsonValue::num(usage.total_tokens)),
    ])
}

/// openai_to_gemini converts a non-streaming OpenAI response to a Gemini
/// response.
fn openai_to_gemini(body: &[u8], model: &str) -> String {
    let parsed = parse_json_value(body);
    let choice = parsed.as_ref().and_then(|value| first_of(value, "choices"));
    let text = choice
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("content"))
        .and_then(|content| content.as_string())
        .unwrap_or_default()
        .to_string();
    let mut parts: Vec<JsonValue> = Vec::new();
    if !text.is_empty() {
        parts.push(JsonValue::obj(vec![(
            "text",
            JsonValue::str(text.as_str()),
        )]));
    }
    // tool_calls become functionCall parts; dropping them made Gemini clients
    // see a tool-using model answer with plain text only.
    if let Some(calls) = choice
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("tool_calls"))
        .and_then(|calls| calls.as_array())
    {
        for call in calls {
            let function = call.get("function");
            parts.push(JsonValue::obj(vec![(
                "functionCall",
                JsonValue::obj(vec![
                    (
                        "name",
                        JsonValue::str(
                            function
                                .and_then(|f| f.get("name"))
                                .and_then(|n| n.as_string())
                                .unwrap_or_default(),
                        ),
                    ),
                    (
                        "args",
                        gemini_args(function.and_then(|f| f.get("arguments"))),
                    ),
                ]),
            )]));
        }
    }
    let finish = gemini_finish(
        choice
            .and_then(|choice| choice.get("finish_reason"))
            .and_then(|reason| reason.as_string())
            .unwrap_or_default(),
    );
    let usage = parsed
        .as_ref()
        .and_then(|value| value.get("usage"))
        .map(ChatUsage::from_value)
        .unwrap_or_default();
    JsonValue::obj(vec![
        (
            "candidates",
            JsonValue::Array(vec![JsonValue::obj(vec![
                (
                    "content",
                    JsonValue::obj(vec![
                        ("role", JsonValue::str("model")),
                        ("parts", JsonValue::Array(parts)),
                    ]),
                ),
                ("finishReason", JsonValue::str(finish)),
                ("index", JsonValue::num(0)),
            ])]),
        ),
        ("usageMetadata", usage_metadata(usage)),
        ("modelVersion", JsonValue::str(model)),
    ])
    .to_json()
}

fn first_of<'a>(value: &'a JsonValue, key: &str) -> Option<&'a JsonValue> {
    value.get(key)?.as_array()?.first()
}

/// The model metadata the Gemini model list and the model route both serve.
fn model_envelope(entry: &CatalogEntry) -> JsonValue {
    let methods = || {
        JsonValue::Array(vec![
            JsonValue::str("generateContent"),
            JsonValue::str("streamGenerateContent"),
        ])
    };
    JsonValue::obj(vec![
        ("name", JsonValue::str(format!("models/{}", entry.id))),
        (
            "displayName",
            JsonValue::str(if entry.label.is_empty() {
                entry.model.as_str()
            } else {
                entry.label.as_str()
            }),
        ),
        ("inputTokenLimit", JsonValue::num(entry.context)),
        ("outputTokenLimit", JsonValue::num(8192)),
        ("supportedGenerationMethods", methods()),
    ])
}

/// StreamGemini translates an OpenAI SSE stream into Gemini events as they
/// arrive. It writes each event as it is read (never buffering the whole
/// answer), emits usageMetadata on the chunk that carries it, and ends on the
/// finish reason per the Gemini streaming contract (no [DONE] sentinel).
struct StreamGemini {
    lines: crate::upstream::SseLines<Box<dyn Read + Send>>,
    out: VecDeque<u8>,
    finished: bool,
    model: String,
    tool_parts: BTreeMap<usize, (String, String)>,
    tool_seen: bool,
    finish_reason: String,
}

impl StreamGemini {
    fn new(reader: Box<dyn Read + Send>, model: String) -> Self {
        StreamGemini {
            lines: crate::upstream::SseLines::new(reader),
            out: VecDeque::new(),
            finished: false,
            model,
            tool_parts: BTreeMap::new(),
            tool_seen: false,
            finish_reason: String::new(),
        }
    }

    /// pump reads one upstream event and queues whatever Gemini events it
    /// becomes.
    fn pump(&mut self) -> std::io::Result<()> {
        let Some(payload) = self.lines.next_data()? else {
            self.write_finish();
            self.finished = true;
            return Ok(());
        };
        if payload == "[DONE]" {
            self.write_finish();
            self.finished = true;
            return Ok(());
        }
        let Some(chunk) = ChatChunk::parse(&payload) else {
            return Ok(());
        };
        for choice in &chunk.choices {
            // Tool-call fragments are accumulated across chunks and emitted as
            // one complete functionCall part at the end of the stream; text
            // flushes per chunk so clients see the answer as it forms.
            for call in &choice.tool_calls {
                let part = self
                    .tool_parts
                    .entry(call.index)
                    .or_insert_with(|| (String::new(), String::new()));
                if !call.name.is_empty() {
                    part.0.push_str(&call.name);
                }
                if !call.arguments.is_empty() {
                    part.1.push_str(&call.arguments);
                }
                self.tool_seen = true;
            }
            if !choice.content.is_empty() {
                let content = JsonValue::obj(vec![
                    ("role", JsonValue::str("model")),
                    (
                        "parts",
                        JsonValue::Array(vec![JsonValue::obj(vec![(
                            "text",
                            JsonValue::str(choice.content.as_str()),
                        )])]),
                    ),
                ]);
                self.emit(
                    &JsonValue::obj(vec![("content", content), ("index", JsonValue::num(0))]),
                    None,
                );
            }
            if !choice.finish_reason.is_empty() {
                self.finish_reason = choice.finish_reason.clone();
            }
        }
        // The usage-only chunk (stream_options.include_usage) has no choices:
        // emitting it is the only way a Gemini client ever sees usageMetadata
        // on a streamed answer.
        if let (Some(usage), true) = (chunk.usage, chunk.choices.is_empty()) {
            let finish = gemini_finish(&self.finish_reason).to_string();
            let candidate = JsonValue::obj(vec![
                ("index", JsonValue::num(0)),
                ("finishReason", JsonValue::str(finish.as_str())),
                (
                    "content",
                    JsonValue::obj(vec![
                        ("role", JsonValue::str("model")),
                        ("parts", JsonValue::Array(Vec::new())),
                    ]),
                ),
            ]);
            self.emit(&candidate, Some(usage));
        }
        Ok(())
    }

    fn emit(&mut self, candidate: &JsonValue, usage: Option<ChatUsage>) {
        let model = self.model.clone();
        let mut event = vec![
            ("candidates", JsonValue::Array(vec![candidate.clone()])),
            ("modelVersion", JsonValue::str(model.as_str())),
        ];
        if let Some(usage) = usage {
            event.push(("usageMetadata", usage_metadata(usage)));
        }
        self.out.extend(
            format!(
                "data: {}\n\n",
                JsonValue::Object(event.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
                    .to_json()
            )
            .into_bytes(),
        );
    }

    fn write_finish(&mut self) {
        let candidate = if self.tool_seen {
            let parts: Vec<JsonValue> = self
                .tool_parts
                .iter()
                .map(|(_, (name, args))| {
                    JsonValue::obj(vec![(
                        "functionCall",
                        JsonValue::obj(vec![
                            ("name", JsonValue::str(name.as_str())),
                            ("args", gemini_args(Some(&JsonValue::str(args.as_str())))),
                        ]),
                    )])
                })
                .collect();
            JsonValue::obj(vec![
                ("index", JsonValue::num(0)),
                (
                    "content",
                    JsonValue::obj(vec![
                        ("role", JsonValue::str("model")),
                        ("parts", JsonValue::Array(parts)),
                    ]),
                ),
                ("finishReason", JsonValue::str("STOP")),
            ])
        } else {
            // An empty finish chunk: the content part arrived with the finish
            // reason, so a bare role part keeps the candidate well-formed.
            let finish = gemini_finish(&self.finish_reason).to_string();
            JsonValue::obj(vec![
                ("index", JsonValue::num(0)),
                (
                    "content",
                    JsonValue::obj(vec![
                        ("role", JsonValue::str("model")),
                        ("parts", JsonValue::Array(Vec::new())),
                    ]),
                ),
                ("finishReason", JsonValue::str(finish.as_str())),
            ])
        };
        self.emit(&candidate, None);
    }
}

impl Read for StreamGemini {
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
    /// handle_gemini_models serves GET /v1beta/models.
    pub fn handle_gemini_models(&self, request: &Request) -> Response {
        let entries = self.catalog_for(&self.model_scope(request));
        Response::json(
            200,
            &JsonValue::obj(vec![(
                "models",
                JsonValue::Array(entries.iter().map(model_envelope).collect()),
            )])
            .to_json(),
        )
    }

    /// handle_gemini_model serves the model metadata and the generateContent
    /// method, in its buffered and streamed forms.
    pub fn handle_gemini_model(&self, request: &Request) -> Response {
        let mut model = request
            .route
            .strip_prefix("/v1beta/models/")
            .unwrap_or(request.route.as_str())
            .to_string();
        let alt_sse = request.query_value("alt") == Some("sse");
        let mut method = "generateContent".to_string();
        if let Some(index) = model.rfind(':') {
            let tail = &model[index + 1..];
            // Only the two methods this surface advertises are method suffixes;
            // every other tail belongs to the model id.
            //
            // The split used to take the tail unconditionally, and served ids
            // legitimately contain a colon: OpenRouter and Token Harbor publish
            // `:free`, and ZenMux pins a provider with `model_slug:provider_slug`.
            // So `nvidia/g:free` lost its `:free` to the method reader.
            //
            // With `?alt=sse` the unknown-method guard was skipped, `method` was
            // forced to `streamGenerateContent`, and `resolve` then matched the
            // TRUNCATED PAID id — the client asked for the free model and was
            // served the paid one, at the paid price, with nothing logged. On a
            // metadata GET the same split answered 404 "unsupported method free",
            // and `model_envelope` advertises exactly that name, so the listing
            // pointed clients at the broken path itself.
            if matches!(tail, "generateContent" | "streamGenerateContent") {
                method = tail.to_string();
                model.truncate(index);
            } else if tail != "free"
                && self.resolve(&model).is_none()
                && self.resolve(&model[..index]).is_some()
            {
                // A genuinely foreign method, named against an id that resolves
                // without it. `free` is exempt because it is part of the id: an
                // uncataloged `nvidia/g:free` must answer "unknown model", not
                // "unsupported method free", which would send the operator looking
                // for a method that was never in the request.
                return gemini_error(404, &format!("unsupported method {tail}"), "NOT_FOUND");
            }
        }
        if alt_sse {
            method = "streamGenerateContent".to_string();
        }
        let Some((entry, bare)) = self.resolve(&model) else {
            // Rule 12: a model the bridge has served before is "known but not
            // served right now" — a retryable 503 — and only a never-served
            // model is a 404. The chat and responses surfaces consult the
            // roster here before answering unknown; this surface did not, so a
            // rostered model temporarily dropped from the catalog (a provider
            // de-listing, a tier or limit gate at refresh) answered 404 on
            // generateContent and streamed an agent's in-flight request into a
            // hard "unknown" instead of the retryable "not right now". The
            // roster is the same one prepare_chat uses, so the two surfaces now
            // agree on what "known" means.
            if self.roster_entry(&model).is_some() {
                return gemini_error(
                    503,
                    &format!(
                        "model {model} is known but not being served right now; \
                         it has been served before and may return shortly"
                    ),
                    "UNAVAILABLE",
                );
            }
            return gemini_error(404, &format!("unknown model {model}"), "NOT_FOUND");
        };
        if request.method == "GET" {
            return Response::json(200, &model_envelope(&entry).to_json());
        }
        if request.method != "POST" {
            return gemini_error(405, "method not allowed", "FAILED_PRECONDITION");
        }
        // The same cap the read layer enforced: the corpus documents
        // Anthropic's Messages API at 128 MB
        // (rust/docs/providers/ANTHROPIC/status-codes.md), so the number is
        // DATA — [Server::max_request_body] — rather than the compiled mirror
        // of the Go constant. This is the belt to that braces: the reader has
        // already refused anything over the cap.
        let cap = self.max_request_body();
        if request.body.len() as u64 > cap {
            return gemini_error(413, "request too large", "RESOURCE_EXHAUSTED");
        }
        let Some(gemini) = parse_gemini(&request.body) else {
            return gemini_error(
                400,
                "invalid Gemini request: the body is not valid JSON",
                "INVALID_ARGUMENT",
            );
        };
        let stream = method == "streamGenerateContent";
        let chat_body = match gemini_to_openai(&bare, &gemini, stream) {
            Ok(body) => body,
            Err(message) => return gemini_error(400, &message, "INVALID_ARGUMENT"),
        };
        let call = ChatCall {
            body: chat_body.clone().into_bytes(),
            model: entry.id.clone(),
            bare: bare.clone(),
            family: entry.family.clone(),
            stream,
            payload: measure_payload(
                &parse_json_value(chat_body.as_bytes()).unwrap_or(JsonValue::Object(Vec::new())),
            ),
        };
        let (account, upstream) = match self.forward_chat(&call, &request.headers) {
            Ok(forwarded) => forwarded,
            Err(ForwardError::Limited {
                retry_after,
                reason,
            }) => {
                let mut response = gemini_error(
                    429,
                    &limit_message_with_reason(retry_after, &reason),
                    "RESOURCE_EXHAUSTED",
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
                // No Retry-After: there is nothing to wait for, and the status
                // is the surface's own "known but not served" answer.
                return gemini_error(
                    503,
                    &blocked_message(&call.model, &account, &reason, action.as_deref(), None),
                    "RESOURCE_EXHAUSTED",
                );
            }
            Err(ForwardError::Caller(reason)) => {
                return gemini_error(400, &reason, "INVALID_ARGUMENT");
            }
            Err(ForwardError::Unavailable(message)) => {
                return gemini_error(503, &message, "INTERNAL");
            }
        };
        if !(200..300).contains(&upstream.status) {
            // The provider's own status and its Retry-After reach the client: an
            // overload it can wait out must not read as a dead endpoint.
            let after = retry_after_header(upstream.retry_after());
            let body = relayable_body(upstream.status, take_body(upstream.body)).0;
            let mut response = gemini_error(
                upstream.status,
                &upstream_error_message(&body, upstream.status),
                gemini_code(upstream.status),
            );
            if let Some(seconds) = after {
                response
                    .headers
                    .push(("Retry-After".to_string(), seconds.to_string()));
            }
            return response;
        }
        if !account.is_empty() {
            self.note_success(&account, &entry.id);
        }
        if stream {
            // The record-only tap rides UNDER the translator: it reads the
            // provider's own frames as they pass (never rewriting them) so a
            // mid-stream error frame — NanoGPT's `finish_reason: "error"`,
            // which keeps its 200 — reaches the record and the bench decision
            // instead of being invisible to every defence.
            // The frameless-body verdict only describes a real event stream;
            // a buffered fallback completion must never bench the pair
            // (REAL-WORLD-CHAT D2).
            let event_stream = upstream.is_event_stream();
            let tapped = StreamTap::new(
                reader_of(upstream.body),
                self.stream_outcome_watch(&account, &entry.id),
                event_stream,
            );
            return Response::streaming(
                200,
                vec![
                    ("Content-Type".to_string(), "text/event-stream".to_string()),
                    ("X-Accel-Buffering".to_string(), "no".to_string()),
                ],
                Box::new(StreamGemini::new(Box::new(tapped), entry.id.clone())),
            );
        }
        Response::json(200, &openai_to_gemini(&take_body(upstream.body), &entry.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Request;
    use crate::server::{Account, Config, Loopback, Server};
    use std::time::Duration;

    const BODY: &str = r#"{"contents":[{"role":"user","parts":[{"text":"ping"}]}]}"#;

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
        server.set_catalog(vec![
            CatalogEntry {
                seen_at: None,
                id: "nvidia/g:free".to_string(),
                family: "nvidia".to_string(),
                model: "g:free".to_string(),
                free: true,
                label: "G".to_string(),
                context: 1000,
                max_output: 0,
                modalities: vec!["text".to_string()],
                image_verdict: None,
            },
            // A model without the free marker, so the two spellings of one model
            // are both in the catalog and a substitution between them would be
            // observable rather than a 404.
            CatalogEntry {
                seen_at: None,
                id: "nvidia/plain".to_string(),
                family: "nvidia".to_string(),
                model: "plain".to_string(),
                free: false,
                label: String::new(),
                context: 512,
                max_output: 0,
                modalities: vec!["text".to_string()],
                image_verdict: None,
            },
        ]);
        server
    }

    fn account(id: &str, url: &str) -> Account {
        Account {
            id: id.to_string(),
            family: "nvidia".to_string(),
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

    #[test]
    fn the_models_list_is_the_gemini_envelope() {
        let response = bridge(Vec::new()).route(&request("GET", "/v1beta/models", ""));
        assert_eq!(response.status, 200);
        let body = body_of(&response);
        assert!(body.contains(r#""name":"models/nvidia/g:free""#), "{body}");
        assert!(body.contains(r#""displayName":"G""#), "{body}");
        assert!(body.contains(r#""inputTokenLimit":1000"#), "{body}");
        assert!(body.contains(r#""outputTokenLimit":8192"#), "{body}");
        assert!(
            body.contains(
                r#""supportedGenerationMethods":["generateContent","streamGenerateContent"]"#
            ),
            "{body}"
        );
    }

    #[test]
    fn a_generate_content_call_is_translated_and_back() {
        let upstream = Loopback::json(
            r#"{"choices":[{"message":{"content":"pong"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":2,"total_tokens":5}}"#,
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&request(
            "POST",
            "/v1beta/models/nvidia/g:free:generateContent",
            BODY,
        ));
        assert_eq!(response.status, 200, "{}", body_of(&response));
        let sent = upstream.captured();
        assert_eq!(sent.route, "/chat/completions");
        // The account's key replaces the client's, which must not leak.
        assert_eq!(sent.header("Authorization"), Some("Bearer k1"));
        assert_eq!(sent.header("x-goog-api-key"), None);
        let body = String::from_utf8_lossy(&sent.body).to_string();
        assert!(body.contains(r#""model":"g:free""#), "{body}");
        assert!(
            body.contains(r#""messages":[{"role":"user","content":"ping"}]"#),
            "{body}"
        );
        let answer = body_of(&response);
        assert!(answer.contains(r#""text":"pong""#), "{answer}");
        assert!(answer.contains(r#""finishReason":"STOP""#), "{answer}");
        assert!(answer.contains(r#""totalTokenCount":5"#), "{answer}");
        assert!(
            answer.contains(r#""modelVersion":"nvidia/g:free""#),
            "{answer}"
        );
    }

    #[test]
    fn an_unknown_gemini_model_answers_not_found() {
        let response = bridge(Vec::new()).route(&request(
            "POST",
            "/v1beta/models/nvidia/nope:generateContent",
            BODY,
        ));
        assert_eq!(response.status, 404);
        assert!(body_of(&response).contains(r#""status":"NOT_FOUND""#));
    }

    #[test]
    fn an_unsupported_method_answers_not_found() {
        let response = bridge(Vec::new()).route(&request(
            "POST",
            "/v1beta/models/nvidia/g:free:embedContent",
            BODY,
        ));
        assert_eq!(response.status, 404);
        assert!(body_of(&response).contains("unsupported method embedContent"));
    }

    #[test]
    fn a_get_on_a_model_answers_its_metadata() {
        let response = bridge(Vec::new()).route(&request("GET", "/v1beta/models/nvidia/plain", ""));
        assert_eq!(response.status, 200);
        let body = body_of(&response);
        assert!(body.contains(r#""name":"models/nvidia/plain""#), "{body}");
        assert!(body.contains(r#""supportedGenerationMethods""#), "{body}");
    }

    #[test]
    fn a_put_on_a_model_is_method_not_allowed() {
        let response = bridge(Vec::new()).route(&request("PUT", "/v1beta/models/nvidia/plain", ""));
        assert_eq!(response.status, 405);
        assert!(body_of(&response).contains(r#""status":"FAILED_PRECONDITION""#));
    }

    #[test]
    fn the_query_credential_authorises_the_gemini_route() {
        let mut request = request("GET", "/v1beta/models?key=tok", "");
        request.headers.clear();
        request.query.push(("key".to_string(), "tok".to_string()));
        let response = bridge(Vec::new()).route(&request);
        assert_eq!(response.status, 200, "{}", body_of(&response));
    }

    #[test]
    fn an_unparseable_gemini_body_is_invalid_argument() {
        let upstream = Loopback::json("{}");
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&request(
            "POST",
            "/v1beta/models/nvidia/g:free:generateContent",
            "not json",
        ));
        assert_eq!(response.status, 400);
        assert!(body_of(&response).contains("invalid Gemini request"));
        assert!(body_of(&response).contains(r#""status":"INVALID_ARGUMENT""#));
    }

    #[test]
    fn contents_are_required_before_the_provider() {
        let upstream = Loopback::json("{}");
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&request(
            "POST",
            "/v1beta/models/nvidia/g:free:generateContent",
            r#"{"contents":[]}"#,
        ));
        assert_eq!(response.status, 400);
        assert!(body_of(&response).contains("no contents"));
    }

    #[test]
    fn an_upstream_error_is_relayed_in_the_gemini_envelope() {
        let upstream =
            Loopback::status(400, r#"{"error":{"message":"bad request from provider"}}"#);
        let server = bridge(vec![account("1", upstream.url())]);
        let response = server.route(&request(
            "POST",
            "/v1beta/models/nvidia/g:free:generateContent",
            BODY,
        ));
        assert_eq!(response.status, 400, "{}", body_of(&response));
        let body = body_of(&response);
        assert!(
            body.contains(r#""message":"bad request from provider""#),
            "{body}"
        );
        assert!(body.contains(r#""status":"INVALID_ARGUMENT""#), "{body}");
    }

    #[test]
    fn the_rotation_tries_the_next_account_after_a_limit() {
        let first = Loopback::status(429, r#"{"error":{"message":"slow down"}}"#);
        let second = Loopback::json(
            r#"{"choices":[{"message":{"content":"rotated"},"finish_reason":"stop"}]}"#,
        );
        let server = bridge(vec![account("1", first.url()), account("2", second.url())]);
        let response = server.route(&request(
            "POST",
            "/v1beta/models/nvidia/g:free:generateContent",
            BODY,
        ));
        assert_eq!(response.status, 200, "{}", body_of(&response));
        assert!(body_of(&response).contains(r#""text":"rotated""#));
        // The limited account stood down for that model; the other one carries the next call.
        assert!(server.account_cooling("1", "nvidia/g:free"));
        assert!(!server.account_cooling("2", "nvidia/g:free"));
    }

    #[test]
    fn gemini_tools_and_tool_calls_survive_the_round_trip() {
        let request = parse_gemini(
            br#"{"contents":[
                {"role":"user","parts":[{"text":"weather in Lagos?"}]},
                {"role":"model","parts":[{"functionCall":{"name":"get_weather","args":{"city":"Lagos"}}}]},
                {"role":"tool","parts":[{"functionResponse":{"name":"get_weather","response":{"temp":31}}}]}],
              "tools":[{"functionDeclarations":[{"name":"get_weather","description":"current weather","parameters":{"type":"object","properties":{"city":{"type":"string"}}}}]}],
              "toolConfig":{"functionCallingConfig":{"mode":"AUTO"}}}"#,
        )
        .expect("the request parses");
        let chat = gemini_to_openai("m", &request, false).expect("translates");
        assert!(chat.contains(r#""tool_choice":"auto""#), "{chat}");
        assert!(
            chat.contains(
                r#""parameters":{"type":"object","properties":{"city":{"type":"string"}}}"#
            ),
            "{chat}"
        );
        assert!(
            chat.contains(r#""role":"assistant","tool_calls":[{"id":"call_get-weather_1","type":"function","function":{"name":"get_weather","arguments":"{\"city\":\"Lagos\"}"}}]"#),
            "{chat}"
        );
        assert!(
            chat.contains(r#""role":"tool","tool_call_id":"call_get-weather_1","name":"get_weather","content":"{\"temp\":31}""#),
            "{chat}"
        );

        // The response direction: tool_calls become functionCall parts.
        let gemini = openai_to_gemini(
            br#"{"choices":[{"message":{"tool_calls":[{"id":"call_1","function":{"name":"get_weather","arguments":"{\"city\":\"Lagos\"}"}}]},"finish_reason":"tool_calls"}]}"#,
            "m",
        );
        assert!(
            gemini.contains(r#""functionCall":{"name":"get_weather","args":{"city":"Lagos"}}"#),
            "{gemini}"
        );
    }

    /// Two calls to the SAME tool in one turn must each get their own id.
    ///
    /// Gemini models emit parallel function calls, and reading several files with
    /// one tool is routine. The id map used to be keyed by function NAME, so the
    /// second call overwrote the first and every response got the LAST id: the
    /// assistant message carried `call_read-file_1` and `call_read-file_2` while
    /// both tool messages claimed `call_read-file_2`. One id unanswered, the other
    /// answered twice.
    ///
    /// That is a documented 400 across the provider corpus, and it is PERMANENT,
    /// because the Gemini wire shape carries no id at all — `functionCall` parts
    /// hold only name and args — so the client has nothing to echo back and
    /// replays the same history every turn. A 400 is non-retryable for these
    /// clients, so the session was simply dead.
    #[test]
    fn parallel_calls_to_one_tool_each_keep_their_own_id() {
        let request = parse_gemini(
            br#"{"contents":[
                {"role":"user","parts":[{"text":"read both files"}]},
                {"role":"model","parts":[
                    {"functionCall":{"name":"read_file","args":{"path":"a"}}},
                    {"functionCall":{"name":"read_file","args":{"path":"b"}}}]},
                {"role":"tool","parts":[
                    {"functionResponse":{"name":"read_file","response":{"text":"A"}}},
                    {"functionResponse":{"name":"read_file","response":{"text":"B"}}}]}]}"#,
        )
        .expect("the request parses");
        let chat = gemini_to_openai("m", &request, false).expect("translates");

        // Both calls are announced, with distinct ids.
        assert!(
            chat.contains(r#""id":"call_read-file_1""#),
            "the first call keeps its id: {chat}"
        );
        assert!(
            chat.contains(r#""id":"call_read-file_2""#),
            "the second call keeps its own: {chat}"
        );
        // And each response is answered by the id it answers, in order — not both
        // by the last one.
        assert!(
            chat.contains(r#""tool_call_id":"call_read-file_1""#),
            "the first response answers the first call: {chat}"
        );
        assert!(
            chat.contains(r#""tool_call_id":"call_read-file_2""#),
            "the second response answers the second call: {chat}"
        );
        // Each id appears exactly once as an answer. A duplicate here is the
        // defect this replaces.
        let answered: Vec<&str> = chat
            .match_indices(r#""tool_call_id":"#)
            .map(|_| "x")
            .collect();
        assert_eq!(answered.len(), 2, "exactly two answers: {chat}");

        // And they pair IN ORDER. The wire carries no id — a Gemini functionCall
        // part holds only name and args — so order is the only correlation the
        // protocol allows. A LIFO queue would still emit each id exactly once,
        // just swapped, and every assertion above would still pass; this is the
        // one that catches it.
        let first_answer = chat
            .find(r#""tool_call_id":"#)
            .map(|at| &chat[at + r#""tool_call_id":""#.len()..])
            .and_then(|rest| rest.split('"').next())
            .expect("the first answer names an id");
        assert_eq!(
            first_answer, "call_read-file_1",
            "the first response must answer the first call, not the last: {chat}"
        );
    }

    /// A `:free` id keeps its suffix, and a genuinely foreign method is still
    /// named as one.
    ///
    /// The split took the tail after the last colon unconditionally, and a served
    /// id carries its own colon — `:free`, or ZenMux's `model_slug:provider_slug`.
    /// So `nvidia/g:free` lost its suffix to the method reader: with `?alt=sse` it
    /// truncated to the PAID model and served it, and on a metadata GET it answered
    /// 404 "unsupported method free" — a name `model_envelope` itself advertises,
    /// so the listing pointed clients at the broken path.
    #[test]
    fn a_free_suffix_is_part_of_the_id_and_a_foreign_method_is_still_named() {
        let server = bridge(Vec::new());

        // A metadata GET on the free id answers, where it used to 404
        // "unsupported method free" — a name `model_envelope` itself advertises,
        // so the listing pointed clients at the broken path.
        let meta = server.route(&request(
            "GET",
            "/v1beta/models/nvidia/g:free",
            "",
        ));
        assert_eq!(meta.status, 200, "the free model has metadata");
        assert!(
            body_of(&meta).contains(r#""name":"models/nvidia/g:free""#),
            "and names the free id: {}",
            body_of(&meta)
        );

        // A POST on the free id resolves the free model, not a truncation of it.
        let posted = server.route(&request(
            "POST",
            "/v1beta/models/nvidia/g:free:generateContent",
            BODY,
        ));
        assert_ne!(
            posted.status, 404,
            "the free model resolves rather than answering unknown model"
        );

        // A genuinely foreign method is still reported as one, because the id
        // resolves without it and the tail is not a method this surface
        // advertises.
        let foreign = server.route(&request(
            "POST",
            "/v1beta/models/nvidia/g:free:embedContent",
            BODY,
        ));
        assert_eq!(foreign.status, 404);
        assert!(
            body_of(&foreign).contains("unsupported method embedContent"),
            "a foreign method is named: {}",
            body_of(&foreign)
        );
    }

    #[test]
    fn a_gemini_stream_is_translated_as_it_arrives() {
        let upstream = Loopback::event_stream(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"content\":\"lo\"},\"finish_reason\":\"stop\"}]}\n\n\
             data: {\"choices\":[],\"usage\":{\"prompt_tokens\":2,\"completion_tokens\":1,\"total_tokens\":3}}\n\n\
             data: [DONE]\n\n",
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let mut response = server.route(&request(
            "POST",
            "/v1beta/models/nvidia/g:free:streamGenerateContent",
            BODY,
        ));
        assert_eq!(response.status, 200, "{}", body_of(&response));
        assert!(
            response
                .headers
                .iter()
                .any(|(name, value)| name == "Content-Type" && value == "text/event-stream")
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
        assert!(text.contains(r#""text":"Hel""#), "{text}");
        assert!(text.contains(r#""text":"lo""#), "{text}");
        assert!(text.contains(r#""totalTokenCount":3"#), "{text}");
        assert!(text.contains(r#""finishReason":"STOP""#), "{text}");
        // The Gemini streaming contract ends on the finish reason, not a
        // sentinel.
        assert!(!text.contains("[DONE]"), "{text}");
    }

    #[test]
    fn a_tool_call_stream_is_emitted_as_one_complete_part() {
        let upstream = Loopback::event_stream(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"get_\",\"arguments\":\"{\\\"city\\\":\"}}]}}]}\n\n\
             data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"weather\",\"arguments\":\"\\\"Lagos\\\"}\"}}]}}]}\n\n\
             data: [DONE]\n\n",
        );
        let server = bridge(vec![account("1", upstream.url())]);
        let mut response = server.route(&request(
            "POST",
            "/v1beta/models/nvidia/g:free:streamGenerateContent",
            BODY,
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
        // The fragments are accumulated and emitted once, as a whole call.
        assert!(
            text.contains(r#""functionCall":{"name":"get_weather","args":{"city":"Lagos"}}"#),
            "{text}"
        );
        assert!(!text.contains(r#""text":"get_"#), "{text}");
    }

    #[test]
    fn an_oversized_gemini_body_is_too_large() {
        let upstream = Loopback::json(r#"{"candidates":[]}"#);
        // The cap is DATA, not the compiled constant: the corpus documents
        // Anthropic's Messages API at 128 MB
        // (rust/docs/providers/ANTHROPIC/status-codes.md), so the default cap
        // is wider than the old Go mirror and this test lowers it rather than
        // spending 33 MiB to prove the same refusal.
        let server = bridge(vec![account("1", upstream.url())]);
        server.set_max_request_body(1024);
        let response = server.route(&request(
            "POST",
            "/v1beta/models/nvidia/g:free:generateContent",
            &"x".repeat(2048),
        ));
        assert_eq!(response.status, 413);
        assert!(
            body_of(&response).contains(r#""status":"RESOURCE_EXHAUSTED""#),
            "{body}",
            body = body_of(&response)
        );
        assert!(
            upstream.quiet(),
            "an oversized body never reaches a provider"
        );
    }

    #[test]
    fn the_gemini_405_envelope_is_exact() {
        let response = bridge(Vec::new()).route(&request(
            "PUT",
            "/v1beta/models/nvidia/plain:generateContent",
            BODY,
        ));
        assert_eq!(response.status, 405);
        assert_eq!(
            body_of(&response),
            r#"{"error":{"code":405,"message":"method not allowed","status":"FAILED_PRECONDITION"}}"#
        );
    }

    #[test]
    fn an_unknown_path_answers_the_route_list_without_credentials() {
        let mut request = request("GET", "/nope", "");
        request.headers.clear();
        let response = bridge(Vec::new()).route(&request);
        assert_eq!(response.status, 404);
        let body = body_of(&response);
        for route in [
            "/v1/models",
            "/v1/chat/completions",
            "/v1/responses",
            "/responses",
            "/v1/messages",
            "/v1beta/models",
            "/v1beta/models/{model}:generateContent",
            "/healthz",
            "/health",
        ] {
            assert!(body.contains(route), "{route} missing from {body}");
        }
    }
}
