//! Rust port of Go package `omega/internal/mcp`.
//!
//! This crate provides the core MCP (Model Context Protocol) infrastructure
//! including JSON-RPC framing, stdio transport, tool registry, and sanitization.

pub mod sanitize;
pub mod types;
pub mod deps;
pub mod tools;

// Re-export sanitize module items for convenience
pub use sanitize::{sanitize_text, strip_controls, is_control, DEFAULT_TOOL_OUTPUT_CAP};

// Re-export types module items
pub use types::{Value, KNOWN_ASSET_TYPES, MAX_PROMPT_LENGTH, MAX_DIMENSION, MAX_DURATION_SECS};

// Re-export deps module items
pub use deps::{err_unavailable, new_id, parse_metadata};

// Re-export tools module items
pub use tools::{
    is_known_asset_type,
    validate_generation_input, Tool, ToolHandler, ToolRegistry, JsonSchema,
};

/// Placeholder until full ToolServer port lands.
#[allow(dead_code)]
pub fn placeholder() {}
