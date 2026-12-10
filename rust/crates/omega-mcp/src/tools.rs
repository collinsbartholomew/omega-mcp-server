//! Rust port of `omega/internal/mcp/tools.go`.
//!
//! This module provides:
//! - Tool registry and tool set structure
//! - Input/Output types for MCP tools
//! - Tool handler trait

use std::collections::HashMap;

use super::types::{KNOWN_ASSET_TYPES, Value};

/// Validates generation input parameters against limits.
pub fn validate_generation_input(
    model_id: &str,
    prompt: &str,
    width: i32,
    height: i32,
    duration: i32,
) -> Result<(), String> {
    let max_prompt = super::types::MAX_PROMPT_LENGTH;
    if model_id.is_empty() {
        return Err("model_id is required".to_string());
    }
    if prompt.is_empty() {
        return Err("prompt is required".to_string());
    }
    if prompt.len() > max_prompt {
        return Err(format!(
            "prompt exceeds maximum length of {} characters",
            max_prompt
        ));
    }
    let max_dim = super::types::MAX_DIMENSION;
    if width < 0 || width > max_dim {
        return Err(format!("width must be between 0 and {}", max_dim));
    }
    if height < 0 || height > max_dim {
        return Err(format!("height must be between 0 and {}", max_dim));
    }
    let max_dur = super::types::MAX_DURATION_SECS;
    if duration < 0 || duration > max_dur {
        return Err(format!(
            "duration must be between 0 and {} seconds",
            max_dur
        ));
    }
    Ok(())
}

/// Checks if an asset type is known/supported.
pub fn is_known_asset_type(asset_type: &str) -> bool {
    KNOWN_ASSET_TYPES.contains(&asset_type)
}

/// A tool definition with name, description, and input schema.
#[derive(Clone, Debug)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub input_schema: Option<JsonSchema>,
}

impl Tool {
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Tool {
            name: name.into(),
            description: description.into(),
            input_schema: None,
        }
    }
}

/// A placeholder for JSON Schema representation.
#[derive(Clone, Debug)]
pub struct JsonSchema {
    pub schema: HashMap<String, Value>,
}

impl JsonSchema {
    pub fn new() -> Self {
        JsonSchema {
            schema: HashMap::new(),
        }
    }
}

impl Default for JsonSchema {
    fn default() -> Self {
        Self::new()
    }
}

/// A tool handler that processes tool calls.
pub trait ToolHandler: Send + Sync {
    fn name(&self) -> &str;
    /// Handle a tool call and return the result.
    /// Returns Ok(Value) on success, Err(String) on failure.
    fn handle(&self, input: Value) -> Result<Value, String>;
}

/// A registry of tools that can be registered with an MCP server.
pub struct ToolRegistry {
    tools: HashMap<String, Box<dyn ToolHandler>>,
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolRegistry {
    pub fn new() -> Self {
        ToolRegistry {
            tools: HashMap::new(),
        }
    }

    /// Register a tool with the registry.
    pub fn register<T: ToolHandler + 'static>(&mut self, handler: T) {
        self.tools
            .insert(handler.name().to_string(), Box::new(handler));
    }

    /// Get a tool by name.
    pub fn get(&self, name: &str) -> Option<&dyn ToolHandler> {
        self.tools.get(name).map(AsRef::as_ref)
    }

    /// List all registered tool names.
    pub fn list_tools(&self) -> Vec<String> {
        self.tools.keys().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_generation_input_empty_model_id() {
        let result = validate_generation_input("", "test", 0, 0, 0);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("model_id"));
    }

    #[test]
    fn test_validate_generation_input_empty_prompt() {
        let result = validate_generation_input("model", "", 0, 0, 0);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("prompt"));
    }

    #[test]
    fn test_validate_generation_input_long_prompt() {
        let long_prompt = "x".repeat(super::super::types::MAX_PROMPT_LENGTH + 1);
        let result = validate_generation_input("model", &long_prompt, 0, 0, 0);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("maximum length"));
    }

    #[test]
    fn test_validate_generation_input_valid() {
        let result = validate_generation_input("model", "test prompt", 512, 512, 10);
        assert!(result.is_ok());
    }

    #[test]
    fn test_validate_generation_input_invalid_width() {
        let result = validate_generation_input("model", "test", 10000, 0, 0);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("width"));
    }

    #[test]
    fn test_validate_generation_input_negative_dimension() {
        let result = validate_generation_input("model", "test", -1, 0, 0);
        assert!(result.is_err());
    }

    #[test]
    fn test_validate_generation_input_invalid_duration() {
        let result = validate_generation_input("model", "test", 0, 0, 1000);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("duration"));
    }

    #[test]
    fn test_is_known_asset_type() {
        assert!(is_known_asset_type("image"));
        assert!(is_known_asset_type("video"));
        assert!(is_known_asset_type("audio"));
        assert!(is_known_asset_type("3d"));
        assert!(!is_known_asset_type("unknown"));
    }

    #[test]
    fn test_tool_registry_works() {
        let registry: ToolRegistry = ToolRegistry::new();
        assert!(registry.list_tools().is_empty());
    }

    #[test]
    fn test_value_is_string() {
        let v = Value::String("hello".to_string());
        assert!(v.is_string());
        assert!(!v.is_object());
        assert_eq!(v.as_str(), Some("hello"));
    }

    #[test]
    fn test_value_is_object() {
        let mut map = HashMap::new();
        map.insert("key".to_string(), Value::String("value".to_string()));
        let v = Value::Object(map);
        assert!(v.is_object());
        assert!(v.as_object().is_some());
    }
}
