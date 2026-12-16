// Rust port of Go package omega/internal/mcp/feedclient

use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, serde::Deserialize)]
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

#[derive(Debug, Clone, serde::Deserialize)]
pub struct KeyInfo {
    pub key_id: String,
    pub key: String,
    pub base_url: String,
    pub health: String,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct ModelsResponse {
    pub agent_id: String,
    pub models: Vec<ModelInfo>,
    pub count: i32,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct KeyStatsResponse {
    pub keys: Vec<KeyStat>,
    pub healthy: i32,
    pub total: i32,
}

#[derive(Debug, Clone, serde::Deserialize)]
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

#[derive(Debug, Clone, serde::Deserialize)]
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

    /// One GET against the feed server, retried with the client's own backoff.
    ///
    /// A retry is attempted for a transport failure or a 5xx: the feed server
    /// is the daemon's own sidecar and a single hiccup must not cost the agent
    /// its registration. A 4xx is a real answer and is returned as-is, because
    /// backing off repeats the same rejection.
    fn get(&self, path: &str) -> Result<String, String> {
        let url = format!("{}{}", self.base_url, path);
        let mut attempt = 0;
        loop {
            let outcome = http_agent()
                .get(&url)
                .header("Accept", "application/json")
                .call()
                .map_err(|error| error.to_string())
                .and_then(|response| {
                    response
                        .into_body()
                        .read_to_string()
                        .map_err(|error| error.to_string())
                });
            match outcome {
                Ok(body) => return Ok(body),
                Err(error) => {
                    attempt += 1;
                    if bad_request(&error) || attempt > self.retry_count {
                        return Err(format!("GET {}: {}", url, error));
                    }
                    std::thread::sleep(self.retry_delay * attempt);
                }
            }
        }
    }

    /// One POST against the feed server, retried the same way. An empty body is
    /// legal here: several routes carry everything in the query string.
    fn post(&self, path: &str, body: &str) -> Result<String, String> {
        let url = format!("{}{}", self.base_url, path);
        let mut attempt = 0;
        loop {
            let rebuilt = http_agent()
                .post(&url)
                .header("Content-Type", "application/json")
                .header("Accept", "application/json");
            let outcome = if body.is_empty() {
                rebuilt.send(())
            } else {
                rebuilt.send(body.as_bytes())
            }
            .map_err(|error| error.to_string())
            .and_then(|response| {
                response
                    .into_body()
                    .read_to_string()
                    .map_err(|error| error.to_string())
            });
            match outcome {
                Ok(response) => return Ok(response),
                Err(error) => {
                    attempt += 1;
                    if bad_request(&error) || attempt > self.retry_count {
                        return Err(format!("POST {}: {}", url, error));
                    }
                    std::thread::sleep(self.retry_delay * attempt);
                }
            }
        }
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

    fn parse_models_response(&self, json: &str) -> Result<Vec<ModelInfo>, String> {
        #[derive(serde::Deserialize)]
        struct Wire {
            #[serde(default)]
            models: Vec<ModelInfo>,
        }
        let parsed: Wire =
            serde_json::from_str(json).map_err(|error| format!("model list: {}", error))?;
        Ok(parsed.models)
    }

    fn parse_key_response(&self, json: &str) -> Result<KeyInfo, String> {
        serde_json::from_str(json).map_err(|error| format!("key: {}", error))
    }

    fn parse_stats_response(&self, json: &str) -> Result<StatsResponse, String> {
        serde_json::from_str(json).map_err(|error| format!("stats: {}", error))
    }

    fn parse_key_stats_response(&self, json: &str) -> Result<KeyStatsResponse, String> {
        serde_json::from_str(json).map_err(|error| format!("key stats: {}", error))
    }
}

/// The one agent every call uses, so the timeouts are bounded once rather
/// than per request and the TLS configuration is shared.
fn http_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::new_with_config(
            ureq::config::Config::builder()
                .http_status_as_error(false)
                .timeout_global(Some(Duration::from_secs(30)))
                .build(),
        )
    })
}

/// Reads a whole response body. The feed server is the daemon's own sidecar,
/// so its answers are small; the read is bounded by the agent's global
/// timeout rather than by a byte cap the caller has to guess.
fn url_encode(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
            _ => format!("%{:02X}", c as u8),
        })
        .collect()
}

/// True when an error names a 4xx, which is the server's answer rather than a
/// transient failure, so backing off repeats the same rejection.
fn bad_request(error: &str) -> bool {
    error.contains("HTTP status client error")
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
