//! JSON-RPC 2.0 framing for the MCP surface: the Rust port of the request and
//! response shapes the Go SDK moves over its transports.
//!
//! The crate is std-only, so the documents are read and written with the
//! shared JSON reader from `omega-settings` rather than `serde_json`.

use omega_settings::json::{self, Json};

/// The protocol revision this server speaks.
pub const PROTOCOL_VERSION: &str = "2024-11-05";

/// The JSON-RPC version every frame carries.
pub const JSONRPC_VERSION: &str = "2.0";

/// The JSON-RPC error codes the protocol defines.
pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const INTERNAL_ERROR: i64 = -32603;

/// A parsed JSON-RPC frame: a request, a notification, or a response.
#[derive(Clone, Debug)]
pub enum Frame {
    /// A call that expects an answer.
    Request(Request),
    /// A call that expects none, such as `notifications/initialized`.
    Notification(Request),
    /// Anything that is not a call this server understands.
    Invalid,
}

/// A JSON-RPC request or notification.
#[derive(Clone, Debug)]
pub struct Request {
    /// The id, when the frame is a request. A notification carries none.
    pub id: Option<Json>,
    pub method: String,
    pub params: Json,
}

impl Default for Request {
    fn default() -> Self {
        Self {
            id: None,
            method: String::new(),
            params: Json::Null,
        }
    }
}

impl Request {
    /// The id as text, the way a JSON-RPC id is echoed back.
    pub fn id_text(&self) -> String {
        match &self.id {
            Some(Json::String(text)) => json::quote(text),
            Some(Json::Number(number)) => number.clone(),
            Some(other) => json::marshal_compact(other),
            None => "null".to_string(),
        }
    }
}

/// Parses one JSON-RPC frame. A blank line is not a frame at all, and a
/// document that is not a JSON object is an invalid request.
pub fn parse_frame(line: &str) -> Result<Frame, Error> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Err(Error::new("empty frame"));
    }
    let document: Json = json::parse(trimmed.as_bytes())
        .map_err(|err| Error::new(format!("parse error: {}", err)))?;
    if !matches!(document, Json::Object(_)) {
        return Ok(Frame::Invalid);
    }

    let Some(method) = document.get("method").and_then(Json::as_str) else {
        return Ok(Frame::Invalid);
    };
    if method.is_empty() {
        return Ok(Frame::Invalid);
    }
    let request = Request {
        id: document.get("id").cloned(),
        method: method.to_string(),
        params: document.get("params").cloned().unwrap_or(Json::Null),
    };

    // A frame without an id is a notification: it is answered with nothing.
    if document.get("id").is_none() {
        return Ok(Frame::Notification(request));
    }
    Ok(Frame::Request(request))
}

/// A JSON-RPC error, carried in a response's `error` member.
#[derive(Clone, Debug)]
pub struct Error {
    pub code: i64,
    pub message: String,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            code: INTERNAL_ERROR,
            message: message.into(),
        }
    }

    pub fn with_code(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for Error {}

/// Builds a JSON-RPC error body for the given request id.
pub fn error_body(id: &str, error: &Error) -> Json {
    json::object(vec![
        (
            "jsonrpc".to_string(),
            Json::String(JSONRPC_VERSION.to_string()),
        ),
        ("id".to_string(), id_value(id)),
        (
            "error".to_string(),
            json::object(vec![
                ("code".to_string(), Json::Number(error.code.to_string())),
                ("message".to_string(), Json::String(error.message.clone())),
            ]),
        ),
    ])
}

/// Builds a JSON-RPC success body for the given request id.
pub fn result_body(id: &str, result: Json) -> Json {
    json::object(vec![
        (
            "jsonrpc".to_string(),
            Json::String(JSONRPC_VERSION.to_string()),
        ),
        ("id".to_string(), id_value(id)),
        ("result".to_string(), result),
    ])
}

/// Renders an id back to the JSON it arrived as.
fn id_value(id: &str) -> Json {
    match id {
        "null" => Json::Null,
        other if other.starts_with('"') && other.ends_with('"') => {
            json::unquote(other).map(Json::String).unwrap_or(Json::Null)
        }
        other => match other.parse::<i64>() {
            Ok(number) => Json::Number(number.to_string()),
            Err(_) => Json::String(other.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_carries_its_id() {
        let frame = parse_frame(r#"{"jsonrpc":"2.0","id":7,"method":"tools/list"}"#)
            .expect("a valid frame parses");
        let Frame::Request(request) = frame else {
            panic!("expected a request");
        };
        assert_eq!(request.method, "tools/list");
        assert_eq!(request.id_text(), "7");
    }

    #[test]
    fn a_frame_without_an_id_is_a_notification() {
        let frame = parse_frame(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .expect("a valid frame parses");
        assert!(matches!(frame, Frame::Notification(_)));
    }

    #[test]
    fn a_document_without_a_method_is_invalid() {
        let frame = parse_frame(r#"{"jsonrpc":"2.0","id":1,"params":{}}"#)
            .expect("a valid document parses");
        assert!(matches!(frame, Frame::Invalid));
    }

    #[test]
    fn a_document_that_is_not_json_reports_a_parse_error() {
        assert!(parse_frame("{not json").is_err());
        assert!(parse_frame("   ").is_err());
    }

    #[test]
    fn a_result_body_echoes_the_id_and_carries_the_result() {
        let body = result_body(
            "3",
            json::object(vec![("ok".to_string(), Json::Bool(true))]),
        );
        let text = json::marshal_compact(&body);
        assert!(text.contains("\"jsonrpc\":\"2.0\""), "{}", text);
        assert!(text.contains("\"id\":3"), "{}", text);
        assert!(text.contains("\"result\":{\"ok\":true}"), "{}", text);
    }

    #[test]
    fn an_error_body_carries_the_code_and_the_message() {
        let body = error_body(
            "\"abc\"",
            &Error::with_code(METHOD_NOT_FOUND, "no such tool"),
        );
        let text = json::marshal_compact(&body);
        assert!(text.contains("\"code\":-32601"), "{}", text);
        assert!(text.contains("no such tool"), "{}", text);
        assert!(text.contains("\"id\":\"abc\""), "{}", text);
    }
}
