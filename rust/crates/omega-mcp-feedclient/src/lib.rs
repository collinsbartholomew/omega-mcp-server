// Rust port of Go package omega/internal/mcp/feedclient

use std::time::{Duration, SystemTime};

#[derive(Debug, Clone)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub category: String,
    pub capabilities: Vec<String>,
    pub key_id: String,
    pub base_url: String,
    pub healthy: bool,
}

impl ModelInfo {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        category: impl Into<String>,
        capabilities: Vec<String>,
        key_id: impl Into<String>,
        base_url: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            category: category.into(),
            capabilities,
            key_id: key_id.into(),
            base_url: base_url.into(),
            healthy: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct KeyInfo {
    pub key_id: String,
    pub key: String,
    pub base_url: String,
    pub health: String,
}

#[derive(Debug, Clone)]
pub struct ModelsResponse {
    pub agent_id: String,
    pub models: Vec<ModelInfo>,
    pub count: i32,
}

#[derive(Debug, Clone)]
pub struct KeyStatsResponse {
    pub keys: Vec<KeyStat>,
    pub healthy: i32,
    pub total: i32,
}

#[derive(Debug, Clone)]
pub struct KeyStat {
    pub id: String,
    pub health: String,
    pub failure_count: i32,
    pub success_count: i32,
    pub last_used_at: SystemTime,
    pub last_error: Option<String>,
    pub rate_limit_until: Option<SystemTime>,
    pub agent_count: i32,
}

#[derive(Debug, Clone)]
pub struct StatsResponse {
    pub registered_agents: i32,
    pub healthy_keys: i32,
    pub total_keys: i32,
    pub key_stats: Vec<KeyStat>,
}

pub struct Client {
    base_url: String,
    agent_id: String,
    retry_count: u32,
    retry_delay: Duration,
}

impl Client {
    pub fn new(base_url: impl Into<String>, agent_id: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            agent_id: agent_id.into(),
            retry_count: 3,
            retry_delay: Duration::from_millis(100),
        }
    }

    pub fn with_retry(mut self, count: u32, delay: Duration) -> Self {
        self.retry_count = count;
        self.retry_delay = delay;
        self
    }

    fn get(&self, path: &str) -> Result<String, String> {
        let url = format!("{}{}", self.base_url, path);
        Err(format!("HTTP GET {} not implemented (std-only)", url))
    }

    fn post(&self, path: &str, _body: &str) -> Result<String, String> {
        let url = format!("{}{}", self.base_url, path);
        Err(format!("HTTP POST {} not implemented (std-only)", url))
    }

    pub fn get_models(&self) -> Result<Vec<ModelInfo>, String> {
        let path = format!("/v1/feed/models?agent_id={}", url_encode(&self.agent_id));
        let body = self.get(&path)?;
        self.parse_models_response(&body)
    }

    pub fn get_key(&self) -> Result<KeyInfo, String> {
        let path = format!("/v1/feed/key?agent_id={}", url_encode(&self.agent_id));
        let body = self.get(&path)?;
        self.parse_key_response(&body)
    }

    pub fn register_agent(&self, capabilities: &str) -> Result<(), String> {
        let body = format!(
            r#"{{"agent_id":"{}","capabilities":"{}"}}"#,
            self.agent_id, capabilities
        );
        self.post("/v1/feed/register", &body)?;
        Ok(())
    }

    pub fn heartbeat(&self) -> Result<(), String> {
        self.post(
            &format!("/v1/feed/heartbeat?agent_id={}", url_encode(&self.agent_id)),
            "",
        )?;
        Ok(())
    }

    pub fn release_agent(&self) -> Result<(), String> {
        let path = format!("/v1/feed/release?agent_id={}", url_encode(&self.agent_id));
        self.post(&path, "")?;
        Ok(())
    }

    pub fn get_stats(&self) -> Result<StatsResponse, String> {
        let body = self.get("/v1/feed/stats")?;
        self.parse_stats_response(&body)
    }

    pub fn get_key_stats(&self) -> Result<KeyStatsResponse, String> {
        let body = self.get("/v1/feed/keys")?;
        self.parse_key_stats_response(&body)
    }

    pub fn health(&self) -> Result<(), String> {
        self.get("/health")?;
        Ok(())
    }

    fn parse_models_response(&self, _json: &str) -> Result<Vec<ModelInfo>, String> {
        Err("JSON parsing not implemented (std-only)".to_string())
    }

    fn parse_key_response(&self, _json: &str) -> Result<KeyInfo, String> {
        Err("JSON parsing not implemented (std-only)".to_string())
    }

    fn parse_stats_response(&self, _json: &str) -> Result<StatsResponse, String> {
        Err("JSON parsing not implemented (std-only)".to_string())
    }

    fn parse_key_stats_response(&self, _json: &str) -> Result<KeyStatsResponse, String> {
        Err("JSON parsing not implemented (std-only)".to_string())
    }
}

fn url_encode(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
            _ => format!("%{:02X}", c as u8),
        })
        .collect()
}

pub const INSTRUCTIONS: &str = r#"Model Feed Client (Omega MCP):
- Register with feed server at startup.
- Fetch models and keys via HTTP.
- Retry with exponential backoff on failure.
- Health checks before critical operations."#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_url_encode() {
        assert_eq!(url_encode("hello"), "hello");
        assert_eq!(url_encode("hello world"), "hello%20world");
        assert_eq!(url_encode("agent_id-123"), "agent_id-123");
    }

    #[test]
    fn test_model_info_creation() {
        let m = ModelInfo::new(
            "nvidia/flux.1-dev",
            "FLUX.1-dev",
            "image",
            vec!["text_to_image".to_string()],
            "key-1",
            "https://api.example.com",
        );
        assert_eq!(m.id, "nvidia/flux.1-dev");
        assert_eq!(m.category, "image");
        assert!(m.healthy);
    }

    #[test]
    fn test_key_info_fields() {
        let k = KeyInfo {
            key_id: "key-1".to_string(),
            key: "secret".to_string(),
            base_url: "https://api.example.com".to_string(),
            health: "healthy".to_string(),
        };
        assert_eq!(k.key_id, "key-1");
        assert_eq!(k.health, "healthy");
    }

    #[test]
    fn test_client_creation() {
        let client = Client::new("http://localhost:8090", "test-agent");
        assert_eq!(client.agent_id, "test-agent");
    }

    #[test]
    fn test_client_with_retry() {
        let client = Client::new("http://localhost:8090", "test-agent")
            .with_retry(5, Duration::from_millis(500));
        assert_eq!(client.retry_count, 5);
    }

    #[test]
    fn test_instructions_defined() {
        assert!(INSTRUCTIONS.contains("Register with feed server"));
        assert!(INSTRUCTIONS.contains("Retry"));
    }
}
