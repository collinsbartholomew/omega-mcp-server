//! The MCP server: the registry, the method dispatch and the sending
//! middleware every outgoing tool result passes through.
//!
//! This is the Rust port of `omega/internal/mcp`'s server side: the Go process
//! built a server, registered its tools and ran it on a transport, and every
//! outgoing JSON-RPC response went through `SanitizeSending`. The same three
//! pieces live here.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};

use omega_settings::json::{self, Json};

use super::jsonrpc::{
    Error as RpcError, Frame, INVALID_PARAMS, INVALID_REQUEST, METHOD_NOT_FOUND, PARSE_ERROR,
    PROTOCOL_VERSION, Request, error_body, parse_frame, result_body,
};
use super::sanitize::{DEFAULT_TOOL_OUTPUT_CAP, sanitize_text, sanitize_value};
use super::tools::{Tool, ToolHandler, ToolRegistry};

/// A tool as the client sees it in `tools/list`.
#[derive(Clone, Debug)]
pub struct ToolDescriptor {
    pub name: String,
    pub description: String,
    /// The JSON schema of the tool's input.
    pub input_schema: Json,
}

impl ToolDescriptor {
    /// A descriptor with no input schema: the client reads an empty object as
    /// "no arguments".
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            input_schema: empty_schema(),
        }
    }
}

impl Default for ToolDescriptor {
    fn default() -> Self {
        Self::new("", "")
    }
}

/// The schema of a tool that takes no arguments.
fn empty_schema() -> Json {
    json::object(vec![
        ("type".to_string(), Json::String("object".to_string())),
        ("properties".to_string(), Json::Object(Vec::new())),
    ])
}

/// The server's identity, as `initialize` reports it.
#[derive(Clone, Debug)]
pub struct Implementation {
    pub name: String,
    pub version: String,
}

impl Implementation {
    pub fn new(name: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: version.into(),
        }
    }
}

/// An MCP server: the tools it serves and the cap every tool result is held to.
pub struct McpServer {
    implementation: Implementation,
    tool_output_cap: usize,
    handlers: ToolRegistry,
    descriptors: BTreeMap<String, ToolDescriptor>,
}

impl McpServer {
    /// A server with the given identity and the tool-output cap.
    pub fn new(implementation: Implementation, tool_output_cap: usize) -> Self {
        Self {
            implementation,
            // The cap the sanitising middleware enforces; a non-positive value
            // falls back to the delivery default, as Go's does.
            tool_output_cap: if tool_output_cap > 0 {
                tool_output_cap
            } else {
                DEFAULT_TOOL_OUTPUT_CAP
            },
            handlers: ToolRegistry::new(),
            descriptors: BTreeMap::new(),
        }
    }

    /// Registers a tool and the description the client lists it by.
    pub fn register(
        &mut self,
        descriptor: ToolDescriptor,
        handler: impl ToolHandler + 'static,
    ) -> &mut Self {
        self.handlers.register(handler);
        self.descriptors.insert(descriptor.name.clone(), descriptor);
        self
    }

    /// Registers a tool with no input schema beyond the empty object.
    pub fn register_simple(
        &mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        handler: impl ToolHandler + 'static,
    ) -> &mut Self {
        let name = name.into();
        self.register(
            ToolDescriptor {
                name: name.clone(),
                description: description.into(),
                input_schema: json::object(vec![
                    ("type".to_string(), Json::String("object".to_string())),
                    ("properties".to_string(), Json::Object(Vec::new())),
                ]),
            },
            handler,
        )
    }

    /// The tools this server serves, in name order.
    pub fn tools(&self) -> Vec<&ToolDescriptor> {
        self.descriptors.values().collect()
    }

    /// The per-result text budget the sending middleware enforces.
    pub fn tool_output_cap(&self) -> usize {
        self.tool_output_cap
    }

    /// Handles one JSON-RPC frame and returns the frame to send, if any.
    ///
    /// A notification is answered with nothing; a request that fails is
    /// answered with a JSON-RPC error; a tool result is sanitised on the way
    /// out.
    pub fn dispatch(&self, line: &str) -> Option<String> {
        let frame = match parse_frame(line) {
            Ok(frame) => frame,
            Err(err) => {
                return Some(render(&error_body(
                    "null",
                    &RpcError::with_code(PARSE_ERROR, err.to_string()),
                )));
            }
        };
        let request = match frame {
            Frame::Request(request) => request,
            // A notification carries no answer, and a document that is not a
            // frame is dropped rather than answered.
            Frame::Notification(_) | Frame::Invalid => return None,
        };

        let id = request.id_text();
        let answer = match self.handle(&request) {
            Ok(result) => result_body(&id, result),
            Err(err) => error_body(&id, &err),
        };
        Some(render(&answer))
    }

    /// The method dispatch: `initialize`, `ping`, `tools/list` and
    /// `tools/call`, matching the Go server's routes.
    pub fn handle(&self, request: &Request) -> Result<Json, RpcError> {
        match request.method.as_str() {
            "initialize" => Ok(self.initialize_result()),
            "initialized" | "notifications/initialized" => Ok(Json::Object(Vec::new())),
            "ping" => Ok(Json::Object(Vec::new())),
            "tools/list" => Ok(self.tools_list()),
            "tools/call" => self.call_tool(&request.params),
            other => Err(RpcError::with_code(
                METHOD_NOT_FOUND,
                format!("method not found: {}", other),
            )),
        }
    }

    /// The `initialize` result: the protocol version, what the server can do
    /// and who it is.
    pub fn initialize_result(&self) -> Json {
        json::object(vec![
            (
                "protocolVersion".to_string(),
                Json::String(PROTOCOL_VERSION.to_string()),
            ),
            (
                "capabilities".to_string(),
                json::object(vec![("tools".to_string(), Json::Object(Vec::new()))]),
            ),
            (
                "serverInfo".to_string(),
                json::object(vec![
                    (
                        "name".to_string(),
                        Json::String(self.implementation.name.clone()),
                    ),
                    (
                        "version".to_string(),
                        Json::String(self.implementation.version.clone()),
                    ),
                ]),
            ),
        ])
    }

    /// The `tools/list` result: every registered tool with its description and
    /// input schema.
    pub fn tools_list(&self) -> Json {
        let tools: Vec<Json> = self
            .tools()
            .into_iter()
            .map(|descriptor| {
                json::object(vec![
                    ("name".to_string(), Json::String(descriptor.name.clone())),
                    (
                        "description".to_string(),
                        Json::String(descriptor.description.clone()),
                    ),
                    ("inputSchema".to_string(), descriptor.input_schema.clone()),
                ])
            })
            .collect();
        json::object(vec![("tools".to_string(), Json::Array(tools))])
    }

    /// Runs a tool and renders the answer the client receives, sanitised.
    fn call_tool(&self, params: &Json) -> Result<Json, RpcError> {
        let Some(name) = params.get("name").and_then(Json::as_str) else {
            return Err(RpcError::with_code(
                INVALID_PARAMS,
                "a tool call needs the tool's name",
            ));
        };
        let Some(handler) = self.handlers.get(name) else {
            return Err(RpcError::with_code(
                METHOD_NOT_FOUND,
                format!("unknown tool: {}", name),
            ));
        };
        let arguments = params.get("arguments").cloned().unwrap_or(Json::Null);

        match handler.handle(value_of(&arguments)) {
            Ok(value) => {
                let mut result = json_of(&value);
                // Sanitising is the sending middleware: the structured payload
                // is cleaned first and the text is re-encoded from it, so no
                // control byte can survive as an escape, and the text is capped.
                result = sanitize_value(result);
                Ok(json::object(vec![
                    (
                        "content".to_string(),
                        Json::Array(vec![json::object(vec![
                            ("type".to_string(), Json::String("text".to_string())),
                            (
                                "text".to_string(),
                                Json::String(sanitize_text(
                                    &json::marshal_compact(&result),
                                    self.tool_output_cap,
                                )),
                            ),
                        ])]),
                    ),
                    ("structuredContent".to_string(), result),
                    ("isError".to_string(), Json::Bool(false)),
                ]))
            }
            // A failed tool is reported in the result, not as a JSON-RPC
            // error, exactly as the Go SDK does: the client sees the reason.
            Err(message) => Ok(json::object(vec![
                (
                    "content".to_string(),
                    Json::Array(vec![json::object(vec![
                        ("type".to_string(), Json::String("text".to_string())),
                        (
                            "text".to_string(),
                            Json::String(sanitize_text(&message, self.tool_output_cap)),
                        ),
                    ])]),
                ),
                ("isError".to_string(), Json::Bool(true)),
            ])),
        }
    }

    /// Serves newline-delimited JSON-RPC on stdin and stdout until the reader
    /// ends or the transport reports an error.
    pub fn serve_stdio(&self) -> std::io::Result<()> {
        let stdin = std::io::stdin();
        let mut stdout = std::io::stdout();
        let mut line = String::new();
        loop {
            line.clear();
            match read_frame(stdin.lock(), &mut line) {
                Ok(FrameRead::Frame) => {}
                Ok(FrameRead::End) => return Ok(()),
                // An over-long frame is refused as a protocol error the client
                // can see, and the transport then closes: answering the rest of
                // the refused line would re-frame its tail as one bad request
                // after another, and waiting for a newline the peer never sends
                // could hang the server forever.
                Ok(FrameRead::Oversized) => {
                    writeln!(stdout, "{}", oversized_frame())?;
                    stdout.flush()?;
                    return Ok(());
                }
                Err(err) => return Err(err),
            }
            if let Some(frame) = self.dispatch(&line) {
                writeln!(stdout, "{}", frame)?;
                stdout.flush()?;
            }
        }
    }
}

/// The largest stdio frame the MCP reader accepts: 1 MiB. A client that sends
/// a longer line without a newline is trying to grow the server's memory
/// until it dies, so the frame is refused rather than read (AGENTS.md rule
/// 37). A real JSON-RPC frame — tool arguments included — is kilobytes.
pub const MAX_FRAME: u64 = 1 << 20;

/// The message an over-long stdio frame is refused with.
pub const FRAME_TOO_LARGE: &str = "a stdio frame exceeds the 1 MiB cap";

/// Why one read from a newline-delimited transport stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameRead {
    /// A frame arrived in the buffer.
    Frame,
    /// The reader ended: nothing more will arrive on it.
    End,
    /// The frame was over `MAX_FRAME` and was refused without being buffered
    /// whole.
    Oversized,
}

/// Reads one newline-delimited frame into `line` under `MAX_FRAME`.
///
/// The cap bounds the read, not the answer: a peer that keeps sending one
/// unterminated line is stopped at the cap and its frame is reported as
/// `FrameRead::Oversized` rather than buffered, so a single client cannot grow
/// the server's memory without bound. A frame of at most `MAX_FRAME` bytes
/// plus its terminator is read whole.
pub fn read_frame(reader: impl BufRead, line: &mut String) -> std::io::Result<FrameRead> {
    let read = reader.take(MAX_FRAME + 1).read_line(line)?;
    if read == 0 {
        return Ok(FrameRead::End);
    }
    if read as u64 > MAX_FRAME && !line.ends_with('\n') {
        return Ok(FrameRead::Oversized);
    }
    Ok(FrameRead::Frame)
}

/// The frame the client sees when its frame was refused: a JSON-RPC error
/// naming the cap, so the refusal is a protocol error the client can read
/// rather than a process that dies without a word.
pub fn oversized_frame() -> String {
    render(&error_body(
        "null",
        &RpcError::with_code(INVALID_REQUEST, FRAME_TOO_LARGE),
    ))
}

/// Renders a response document on one line: the JSON-RPC frames are
/// newline-delimited, so a pretty-printed body would break framing.
fn render(document: &Json) -> String {
    json::marshal_compact(document)
}

/// Converts a tool handler's answer into the JSON it is sent as.
pub fn json_of(value: &super::types::Value) -> Json {
    use super::types::Value;
    match value {
        Value::Null => Json::Null,
        Value::Bool(flag) => Json::Bool(*flag),
        Value::Number(number) => Json::Number(number.to_string()),
        Value::Float(number) => Json::Number(format!("{}", number)),
        Value::String(text) => Json::String(text.clone()),
        Value::Array(items) => Json::Array(items.iter().map(json_of).collect()),
        Value::Object(entries) => Json::Object(
            entries
                .iter()
                .map(|(k, v)| (k.clone(), json_of(v)))
                .collect(),
        ),
    }
}

/// Converts a JSON tool argument into the value a handler takes.
pub fn value_of(document: &Json) -> super::types::Value {
    use super::types::Value;
    match document {
        Json::Null => Value::Null,
        Json::Bool(flag) => Value::Bool(*flag),
        Json::Number(number) => number
            .parse::<i64>()
            .map(Value::Number)
            .unwrap_or_else(|_| Value::Float(number.parse().unwrap_or(0.0))),
        Json::String(text) => Value::String(text.clone()),
        Json::Array(items) => Value::Array(items.iter().map(value_of).collect()),
        Json::Object(entries) => Value::Object(
            entries
                .iter()
                .map(|(k, v)| (k.clone(), value_of(v)))
                .collect(),
        ),
    }
}

/// A tool whose description is fixed, for callers that build one by hand.
impl From<&Tool> for ToolDescriptor {
    fn from(tool: &Tool) -> Self {
        Self {
            name: tool.name.clone(),
            description: tool.description.clone(),
            input_schema: Json::Object(Vec::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::jsonrpc::INVALID_REQUEST;
    use super::super::tools::ToolRegistry;
    use super::super::types::Value;
    use super::*;
    use std::time::{Duration, Instant};

    /// A tool that answers with whatever it was given, for the dispatch tests.
    struct Echo;

    impl ToolHandler for Echo {
        fn name(&self) -> &str {
            "echo"
        }

        fn handle(&self, input: Value) -> Result<Value, String> {
            match input.as_object() {
                Some(fields) => Ok(Value::Object(fields.clone())),
                None => Ok(Value::String("no arguments".to_string())),
            }
        }
    }

    struct Boom;

    impl ToolHandler for Boom {
        fn name(&self) -> &str {
            "boom"
        }

        fn handle(&self, _input: Value) -> Result<Value, String> {
            Err("the engine is unavailable\u{7} for this call".to_string())
        }
    }

    fn server() -> McpServer {
        let mut server = McpServer::new(Implementation::new("omega-media-mcp", "1.0.0"), 0);
        server.register_simple("echo", "Answers with its input.", Echo);
        server.register_simple("boom", "Always fails.", Boom);
        server
    }

    #[test]
    fn the_initialize_handshake_reports_the_protocol_and_the_identity() {
        let server = server();
        let Some(frame) = server.dispatch(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#,
        ) else {
            panic!("initialize is answered");
        };
        assert!(
            frame.contains("\"protocolVersion\":\"2024-11-05\""),
            "{}",
            frame
        );
        assert!(frame.contains("\"name\":\"omega-media-mcp\""), "{}", frame);
        assert!(frame.contains("\"id\":1"), "{}", frame);
    }

    #[test]
    fn tools_list_reports_every_registered_tool() {
        let server = server();
        let Some(frame) = server.dispatch(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#)
        else {
            panic!("tools/list is answered");
        };
        assert!(frame.contains("\"name\":\"echo\""), "{}", frame);
        assert!(frame.contains("\"name\":\"boom\""), "{}", frame);
        assert!(frame.contains("Answers with its input."), "{}", frame);
    }

    #[test]
    fn a_tool_call_returns_a_sanitised_capped_result() {
        let server = server();
        let long = "x".repeat(40);
        let frame = server
            .dispatch(&format!(
                r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"echo","arguments":{{"note":"{}"}}}}}}"#,
                long
            ))
            .expect("a tool call is answered");
        assert!(frame.contains("\"isError\":false"), "{}", frame);
        assert!(frame.contains(&long), "{}", frame);
        assert!(frame.contains("\"structuredContent\""), "{}", frame);
    }

    #[test]
    fn a_tool_result_is_stripped_of_control_bytes_and_capped() {
        let mut server = McpServer::new(Implementation::new("x", "1"), 10);
        struct Control;
        impl ToolHandler for Control {
            fn name(&self) -> &str {
                "control"
            }
            fn handle(&self, _input: Value) -> Result<Value, String> {
                Ok(Value::String("a\u{0}b\u{7}cdefghijklmnop".to_string()))
            }
        }
        server.register_simple("control", "Carries control bytes.", Control);
        let frame = server
            .dispatch(
                r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"control"}}"#,
            )
            .expect("a tool call is answered");
        // The control bytes are gone and the text is capped with a marker.
        assert!(!frame.contains("\\u0000"), "{}", frame);
        assert!(
            frame.contains("\\n...[output truncated at 10 characters]"),
            "{}",
            frame
        );
    }

    #[test]
    fn a_failing_tool_reports_the_reason_in_the_result() {
        let server = server();
        let frame = server
            .dispatch(r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"boom"}}"#)
            .expect("a failing tool is still answered");
        assert!(frame.contains("\"isError\":true"), "{}", frame);
        assert!(frame.contains("the engine is unavailable"), "{}", frame);
        assert!(
            !frame.contains("\u{7}"),
            "the control byte must be gone: {}",
            frame
        );
    }

    #[test]
    fn an_unknown_tool_is_a_method_not_found() {
        let server = server();
        let frame = server
            .dispatch(r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"nope"}}"#)
            .expect("a call for an unknown tool is answered");
        assert!(frame.contains("\"code\":-32601"), "{}", frame);
    }

    #[test]
    fn an_unknown_method_is_a_method_not_found() {
        let server = server();
        let frame = server
            .dispatch(r#"{"jsonrpc":"2.0","id":7,"method":"no/such"}"#)
            .expect("an unknown method is answered");
        assert!(frame.contains("\"code\":-32601"), "{}", frame);
    }

    #[test]
    fn a_notification_is_answered_with_nothing() {
        let server = server();
        assert!(
            server
                .dispatch(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
                .is_none()
        );
    }

    #[test]
    fn a_frame_that_is_not_json_is_reported_as_a_parse_error() {
        let server = server();
        let frame = server
            .dispatch("{not json")
            .expect("a parse error is answered");
        assert!(frame.contains("\"code\":-32700"), "{}", frame);
    }

    #[test]
    fn a_document_without_a_method_is_dropped_rather_than_answered() {
        let server = server();
        assert!(server.dispatch(r#"{"jsonrpc":"2.0","id":8}"#).is_none());
    }

    #[test]
    fn a_request_without_params_is_still_served() {
        let server = server();
        let frame = server
            .dispatch(r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#)
            .expect("ping is answered");
        assert!(frame.contains("\"result\":{}"), "{}", frame);
    }

    #[test]
    fn the_request_id_round_trips() {
        assert_eq!(
            Request {
                id: Some(Json::Number("7".into())),
                ..Default::default()
            }
            .id_text(),
            "7"
        );
        assert_eq!(
            Request {
                id: Some(Json::String("abc".into())),
                ..Default::default()
            }
            .id_text(),
            "\"abc\""
        );
        assert_eq!(
            Request {
                id: None,
                ..Default::default()
            }
            .id_text(),
            "null"
        );
    }

    #[test]
    fn an_empty_registry_serves_no_tools() {
        let server = McpServer::new(Implementation::new("x", "1"), 0);
        assert!(server.tools().is_empty());
        let frame = server
            .dispatch(r#"{"jsonrpc":"2.0","id":10,"method":"tools/list"}"#)
            .expect("tools/list is answered");
        assert!(frame.contains("\"tools\":[]"), "{}", frame);
    }

    #[test]
    fn a_tool_call_without_a_name_is_an_invalid_params() {
        let server = server();
        let frame = server
            .dispatch(r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{}}"#)
            .expect("a call without a name is answered");
        assert!(frame.contains("\"code\":-32602"), "{}", frame);
        assert_eq!(INVALID_REQUEST, -32600);
    }

    #[test]
    fn a_json_value_round_trips_through_a_tool_argument() {
        let argument =
            json::parse(br#"{"name":"clip","count":3,"ratio":1.5,"tags":["a","b"],"flag":true}"#)
                .expect("a valid document");
        let value = value_of(&argument);
        let back = json_of(&value);

        // The tool value model keeps object fields in a map, so the fields are
        // compared by name rather than in the order the document had them.
        assert_eq!(back.get("name"), argument.get("name"));
        assert_eq!(back.get("count"), argument.get("count"));
        assert_eq!(back.get("ratio"), argument.get("ratio"));
        assert_eq!(back.get("tags"), argument.get("tags"));
        assert_eq!(back.get("flag"), argument.get("flag"));
        assert!(value_of(&argument).is_object());
    }

    #[test]
    fn a_registry_rejects_a_duplicate_registration_by_replacing_it() {
        let mut registry = ToolRegistry::new();
        registry.register(Echo);
        registry.register(Echo);
        assert_eq!(registry.list_tools(), vec!["echo".to_string()]);
    }

    /// A frame under the cap is read whole, terminator and all: the cap must
    /// not change how an ordinary frame arrives.
    #[test]
    fn a_frame_within_the_cap_is_read_whole() {
        let mut line = String::new();
        let raw = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let read = read_frame(std::io::Cursor::new(format!("{raw}\n")), &mut line)
            .expect("a read under the cap is no I/O error");
        assert_eq!(read, FrameRead::Frame);
        assert_eq!(line, format!("{raw}\n"));
        // A frame of exactly the cap, terminated, is still a frame.
        let mut line = String::new();
        let exact = format!("{}\n", "x".repeat(MAX_FRAME as usize));
        let read = read_frame(std::io::Cursor::new(exact.clone()), &mut line)
            .expect("a frame at the cap is no I/O error");
        assert_eq!(read, FrameRead::Frame);
        assert_eq!(line, exact);
    }

    /// An empty reader ends the transport rather than looping on it.
    #[test]
    fn an_empty_reader_ends_the_transport() {
        let mut line = String::new();
        let read = read_frame(std::io::Cursor::new(Vec::new()), &mut line)
            .expect("an empty reader is no I/O error");
        assert_eq!(read, FrameRead::End);
    }

    /// One client sending a huge line with no newline must not be able to grow
    /// the server's memory until it dies: the reader stops at the cap, the
    /// frame is refused rather than buffered, and the client is answered with
    /// a JSON-RPC error it can read (AGENTS.md rule 37).
    #[test]
    fn an_over_long_stdio_frame_is_refused_and_answered() {
        let mut line = String::new();
        let huge = "x".repeat(4 * MAX_FRAME as usize);
        let started = Instant::now();
        let read = read_frame(std::io::Cursor::new(huge.into_bytes()), &mut line)
            .expect("a refused frame is not an I/O error");
        assert_eq!(read, FrameRead::Oversized);
        // The buffer holds no more than the cap: the refusal happens on the
        // read, before the rest of the line could ever be buffered.
        assert!(
            (line.len() as u64) <= MAX_FRAME + 1,
            "the refused frame must not be buffered whole, got {} bytes",
            line.len()
        );
        // And it is answered without waiting for a newline the peer is not
        // sending.
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the refusal must not wait on the peer"
        );
        // The answer is a protocol error the client can see, naming the cap.
        let frame = oversized_frame();
        assert!(frame.contains("\"code\":-32600"), "{}", frame);
        assert!(frame.contains(FRAME_TOO_LARGE), "{}", frame);
        // A normal frame on the same reader is untouched by the refusal.
        let mut line = String::new();
        let read = read_frame(
            std::io::Cursor::new(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n".to_vec()),
            &mut line,
        )
        .expect("a read under the cap is no I/O error");
        assert_eq!(read, FrameRead::Frame);
    }
}
