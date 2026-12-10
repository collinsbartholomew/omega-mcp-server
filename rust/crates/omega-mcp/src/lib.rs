//! Rust port of Go package `omega/internal/mcp`.
//!
//! This crate provides the MCP (Model Context Protocol) surface:
//! - the JSON-RPC framing (`jsonrpc`),
//! - the tool registry, the method dispatch and the sending middleware
//!   (`server`), including the newline-delimited stdio transport,
//! - the tool types and input validators (`tools`),
//! - the sanitising middleware that keeps a control byte or an unbounded
//!   result from poisoning a client's session (`sanitize`).

pub mod deps;
pub mod jsonrpc;
pub mod sanitize;
pub mod server;
pub mod tools;
pub mod types;

// Re-export sanitize module items for convenience
pub use sanitize::{DEFAULT_TOOL_OUTPUT_CAP, is_control, sanitize_text, strip_controls};

// Re-export types module items
pub use types::{KNOWN_ASSET_TYPES, MAX_DIMENSION, MAX_DURATION_SECS, MAX_PROMPT_LENGTH, Value};

// Re-export deps module items
pub use deps::{err_unavailable, new_id, parse_metadata};

// Re-export tools module items
pub use tools::{
    JsonSchema, Tool, ToolHandler, ToolRegistry, is_known_asset_type, validate_generation_input,
};

// Re-export the framing and the server, which is what a binary builds.
pub use jsonrpc::{
    Frame, INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST, METHOD_NOT_FOUND, PARSE_ERROR,
    PROTOCOL_VERSION, Request, error_body, parse_frame, result_body,
};
pub use server::{Implementation, McpServer, ToolDescriptor, json_of, value_of};
