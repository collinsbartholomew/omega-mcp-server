//! The streamable HTTP transport: the Rust port of the Go binary's
//! `mcp_transport == "http"` branch, served on `127.0.0.1:<port>` behind
//! `/mcp` with the bearer-token and origin checks.
//!
//! The HTTP layer is the std-only reader/writer the bridge crate already
//! provides, so this crate takes no new dependencies for it.

use std::net::{TcpListener, TcpStream};

use omega_bridge::http::{self, Request, Response};
use omega_mcp::McpServer;

/// Serves the MCP surface over HTTP until the listener is closed.
pub fn serve(
    server: &McpServer,
    bind: &str,
    port: u16,
    api_keys: &str,
    cors_origins: &str,
) -> std::io::Result<()> {
    let listener = TcpListener::bind((bind, port))?;
    for stream in listener.incoming() {
        match stream {
            Ok(mut stream) => handle(server, &mut stream, api_keys, cors_origins),
            Err(_) => break,
        }
    }
    Ok(())
}

/// Answers one HTTP request: the transport's own errors (an unauthorised
/// caller, a disallowed origin) are answered here, and a JSON-RPC frame is
/// dispatched to the server and answered with its response.
fn handle(server: &McpServer, stream: &mut TcpStream, api_keys: &str, cors_origins: &str) {
    let request = match http::read_request(stream) {
        Ok(request) => request,
        Err(_) => {
            let _ = Response::json(400, r#"{"error":"invalid request"}"#).write_to(stream);
            return;
        }
    };

    if !origin_allowed(&request, cors_origins) {
        let _ = Response::json(403, r#"{"error":"origin not allowed"}"#).write_to(stream);
        return;
    }
    if !api_key_allowed(&request, api_keys) {
        let _ = Response::json(401, r#"{"error":"unauthorized"}"#).write_to(stream);
        return;
    }

    match (request.method.as_str(), request.route.as_str()) {
        ("POST", "/mcp") => {
            let frame = String::from_utf8_lossy(&request.body).into_owned();
            match server.dispatch(&frame) {
                Some(answer) => {
                    let body = answer.into_bytes();
                    let _ = Response::json(200, &String::from_utf8_lossy(&body)).write_to(stream);
                }
                None => {
                    // A notification carries no answer: 202 Accepted says the
                    // frame was taken without inventing a response body.
                    let _ = Response::json(202, "").write_to(stream);
                }
            }
        }
        ("GET", "/mcp") => {
            let _ = Response::json(405, r#"{"error":"method not allowed"}"#).write_to(stream);
        }
        _ => {
            let _ = Response::json(404, r#"{"error":"not found"}"#).write_to(stream);
        }
    }
}

/// True when the request's origin is one the operator allows. A request with
/// no Origin header is not a browser cross-site call and is let through.
fn origin_allowed(request: &Request, allowed: &str) -> bool {
    let Some(origin) = request.header("Origin") else {
        return true;
    };
    let allowed = if allowed.is_empty() {
        "http://localhost:3000,http://localhost:8080"
    } else {
        allowed
    };
    allowed
        .split(',')
        .map(str::trim)
        .any(|candidate| candidate == origin)
}

/// True when the request carries the bearer token the operator configured. An
/// operator with no keys configured serves without authentication.
fn api_key_allowed(request: &Request, api_keys: &str) -> bool {
    if api_keys.is_empty() {
        return true;
    }
    request
        .header("Authorization")
        .map(|token| token == format!("Bearer {}", api_keys))
        .unwrap_or(false)
}
