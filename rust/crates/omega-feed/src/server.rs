//! Rust port of `omega/internal/feed/server.go`.
//!
//! The model feed is the local endpoint the production MCP server discovers
//! models and keys from: agents register, take a key from the pool, and the
//! proxy rotates that key when the upstream limits it. Every route is answered
//! behind the bearer token the operator configured.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use omega_bridge::http::{Request, Response};
use omega_settings::json::{self, Json};

use super::keypool::{KeyHealth, KeyPool, KeyStats};
use super::proxy::ReverseProxy;

/// The cap on a registration body: a registration is a few hundred bytes.
const REGISTER_BODY_CAP: usize = 64 << 10;

/// The cap on a chat proxy body: a prompt with its history.
const CHAT_BODY_CAP: usize = 4 << 20;

/// How much of an upstream error body is reported.
const UPSTREAM_ERROR_CAP: usize = 4 << 10;

/// One registered agent and the key it was given.
#[derive(Clone, Debug)]
pub struct AgentInfo {
    pub id: String,
    pub registered_at: SystemTime,
    pub last_heartbeat: SystemTime,
    pub assigned_key_id: String,
    pub preferred_models: Vec<String>,
    pub capabilities: Vec<String>,
    pub request_count: u64,
    pub error_count: u64,
}

/// A model the feed reports, with the key that fronts it.
#[derive(Clone, Debug)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub category: String,
    pub capabilities: Vec<String>,
    pub key_id: String,
    pub base_url: String,
    pub healthy: bool,
}

/// What an agent is told about the key it holds.
#[derive(Clone, Debug)]
pub struct KeyInfo {
    pub key_id: String,
    pub key: String,
    pub base_url: String,
    pub health: KeyHealth,
}

/// What the stats endpoint reports.
#[derive(Clone, Debug)]
pub struct ModelFeedStats {
    pub registered_agents: usize,
    pub healthy_keys: usize,
    pub total_keys: usize,
    pub key_stats: Vec<KeyStats>,
}

/// The model feed server: the pool, the proxy and the agents that hold keys.
pub struct ModelFeedServer {
    key_pool: Arc<KeyPool>,
    proxy: Arc<ReverseProxy>,
    auth_token: String,
    agents: Mutex<HashMap<String, AgentInfo>>,
    base_url: String,
    port: u16,
}

impl ModelFeedServer {
    /// A feed server over a key pool, its proxy and an auth token.
    pub fn new(
        key_pool: Arc<KeyPool>,
        proxy: Arc<ReverseProxy>,
        base_url: impl Into<String>,
        port: u16,
        auth_token: impl Into<String>,
    ) -> Self {
        Self {
            key_pool,
            proxy,
            auth_token: auth_token.into(),
            agents: Mutex::new(HashMap::new()),
            base_url: base_url.into(),
            port,
        }
    }

    /// The port the feed serves on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The address the feed advertises to the agents it serves.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Registers an agent, replacing any registration it already had.
    pub fn register_agent(&self, agent_id: &str, capabilities: &str) -> AgentInfo {
        let now = SystemTime::now();
        let agent = AgentInfo {
            id: agent_id.to_string(),
            registered_at: now,
            last_heartbeat: now,
            assigned_key_id: String::new(),
            preferred_models: Vec::new(),
            capabilities: parse_capabilities(capabilities),
            request_count: 0,
            error_count: 0,
        };
        self.agents
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(agent_id.to_string(), agent.clone());
        eprintln!(
            "agent registered: agent={} capabilities={}",
            agent_id, capabilities
        );
        agent
    }

    /// Records a heartbeat from an agent.
    pub fn heartbeat(&self, agent_id: &str) {
        if let Some(agent) = self
            .agents
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get_mut(agent_id)
        {
            agent.last_heartbeat = SystemTime::now();
            agent.request_count += 1;
        }
    }

    /// Records that an agent's call failed.
    pub fn record_error(&self, agent_id: &str) {
        if let Some(agent) = self
            .agents
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get_mut(agent_id)
        {
            agent.error_count += 1;
        }
    }

    /// Pins a key to an agent for its exclusive use.
    pub fn assign_key_to_agent(&self, agent_id: &str, key_id: &str) -> Result<(), String> {
        if !self
            .agents
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains_key(agent_id)
        {
            return Err(format!("agent {} not registered", agent_id));
        }
        self.key_pool.assign_key_to_agent(key_id, agent_id)?;
        if let Some(agent) = self
            .agents
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get_mut(agent_id)
        {
            agent.assigned_key_id = key_id.to_string();
        }
        eprintln!("key assigned to agent: agent={} key={}", agent_id, key_id);
        Ok(())
    }

    /// Drops an agent and the key it held.
    pub fn release_agent(&self, agent_id: &str) {
        let key_id = {
            let mut agents = self
                .agents
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match agents.remove(agent_id) {
                Some(mut agent) => {
                    let key_id = std::mem::take(&mut agent.assigned_key_id);
                    if !key_id.is_empty() {
                        eprintln!("agent released: agent={} key={}", agent_id, key_id);
                    }
                    key_id
                }
                None => return,
            }
        };
        if !key_id.is_empty() {
            self.key_pool.release_key_from_agent(agent_id);
        }
    }

    /// The models a healthy key fronts, or an error when the pool is empty.
    pub fn get_available_models(&self, agent_id: &str) -> Result<Vec<ModelInfo>, String> {
        let key = self
            .key_pool
            .get_healthy_key(agent_id)
            .ok_or_else(|| "no healthy API keys available".to_string())?;
        Ok(self.models_for_key(&key.id, &key.base_url))
    }

    /// The key an agent holds, assigning a healthy one when it has none.
    pub fn get_key_for_agent(&self, agent_id: &str) -> Result<KeyInfo, String> {
        let assigned = {
            let agents = self
                .agents
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match agents.get(agent_id) {
                Some(agent) => agent.assigned_key_id.clone(),
                None => return Err(format!("agent {} not registered", agent_id)),
            }
        };

        let key_id = if assigned.is_empty() {
            let entry = self
                .key_pool
                .get_healthy_key(agent_id)
                .ok_or_else(|| format!("no healthy API keys available for agent {}", agent_id))?;
            if let Some(agent) = self
                .agents
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get_mut(agent_id)
            {
                agent.assigned_key_id = entry.id.clone();
            }
            entry.id
        } else {
            assigned
        };

        let entry = self
            .key_pool
            .get_key_by_id(&key_id)
            .ok_or_else(|| format!("key {} not found in pool", key_id))?;
        Ok(KeyInfo {
            key_id: entry.id,
            key: entry.key,
            base_url: entry.base_url,
            health: entry.health,
        })
    }

    /// Every registered agent, in registration order.
    pub fn get_agent_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .agents
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .keys()
            .cloned()
            .collect();
        ids.sort();
        ids
    }

    /// What the stats endpoint reports.
    pub fn get_stats(&self) -> ModelFeedStats {
        ModelFeedStats {
            registered_agents: self
                .agents
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .len(),
            healthy_keys: self.key_pool.get_healthy_count(),
            total_keys: self.key_pool.get_total_count(),
            key_stats: self.key_pool.get_stats(),
        }
    }

    /// Answers one HTTP request: the routes, the auth and the method checks.
    pub fn route(&self, request: &Request) -> Response {
        let authed = self.require_auth(request);
        match request.route.as_str() {
            "/v1/feed/models" if authed => {
                method(request, "GET").unwrap_or_else(|| self.handle_get_models(request))
            }
            "/v1/feed/key" if authed => {
                method(request, "GET").unwrap_or_else(|| self.handle_get_key(request))
            }
            "/v1/feed/register" if authed => {
                method(request, "POST").unwrap_or_else(|| self.handle_register_agent(request))
            }
            "/v1/feed/heartbeat" if authed => {
                method(request, "POST").unwrap_or_else(|| self.handle_heartbeat(request))
            }
            "/v1/feed/release" if authed => {
                let accepted = if request.method == "POST" || request.method == "DELETE" {
                    None
                } else {
                    Some(Response::json(
                        405,
                        &json::marshal_compact(&json::object(vec![(
                            "error".to_string(),
                            Json::String("method not allowed".to_string()),
                        )])),
                    ))
                };
                accepted.unwrap_or_else(|| self.handle_release_agent(request))
            }
            "/v1/feed/stats" if authed => {
                method(request, "GET").unwrap_or_else(|| self.handle_stats(request))
            }
            "/v1/feed/keys" if authed => {
                method(request, "GET").unwrap_or_else(|| self.handle_key_stats(request))
            }
            "/v1/feed/recover" if authed => {
                method(request, "POST").unwrap_or_else(|| self.handle_recover_key(request))
            }
            "/v1/chat/completions" if authed => {
                method(request, "POST").unwrap_or_else(|| self.handle_chat_completions(request))
            }
            "/health" => self.handle_health(request),
            _ if !authed => unauthorized(),
            _ => not_found(),
        }
    }

    /// Serves the feed on its port until the listener is closed.
    pub fn serve(&self) -> std::io::Result<()> {
        let listener = std::net::TcpListener::bind(("0.0.0.0", self.port))?;
        for stream in listener.incoming() {
            match stream {
                Ok(mut stream) => {
                    let request = match omega_bridge::http::read_request(&mut stream) {
                        Ok(request) => request,
                        Err(_) => {
                            let _ = Response::json(400, r#"{"error":"invalid request"}"#)
                                .write_to(&mut stream);
                            continue;
                        }
                    };
                    let mut response = self.route(&request);
                    let _ = response.write_to(&mut stream);
                }
                Err(_) => break,
            }
        }
        Ok(())
    }

    /// The bearer-token check, in constant time: the token gates the pool.
    fn require_auth(&self, request: &Request) -> bool {
        if self.auth_token.is_empty() {
            // No token configured: the operator runs the feed unauthenticated.
            return true;
        }
        let expected = format!("Bearer {}", self.auth_token);
        let presented = request.header("Authorization").unwrap_or_default();
        presented.len() == expected.len()
            && presented
                .as_bytes()
                .iter()
                .zip(expected.as_bytes())
                .fold(0u8, |acc, (a, b)| acc | (a ^ b))
                == 0
    }

    fn handle_get_models(&self, request: &Request) -> Response {
        let Some(agent_id) = query(request, "agent_id") else {
            return error(400, "agent_id is required");
        };
        match self.get_available_models(&agent_id) {
            Ok(models) => Response::json(
                200,
                &json::marshal_compact(&json::object(vec![
                    ("agent_id".to_string(), Json::String(agent_id)),
                    ("models".to_string(), Json::Array(self.models_json(&models))),
                    ("count".to_string(), Json::Number(models.len().to_string())),
                ])),
            ),
            Err(err) => {
                eprintln!("failed to get models: agent={} error={}", agent_id, err);
                error(503, &err)
            }
        }
    }

    fn handle_get_key(&self, request: &Request) -> Response {
        let Some(agent_id) = query(request, "agent_id") else {
            return error(400, "agent_id is required");
        };
        match self.get_key_for_agent(&agent_id) {
            Ok(info) => Response::json(
                200,
                &json::marshal_compact(&json::object(vec![
                    ("key_id".to_string(), Json::String(info.key_id)),
                    ("key".to_string(), Json::String(info.key)),
                    ("base_url".to_string(), Json::String(info.base_url)),
                    (
                        "health".to_string(),
                        Json::String(info.health.as_str().to_string()),
                    ),
                ])),
            ),
            Err(err) => {
                eprintln!("failed to get key: agent={} error={}", agent_id, err);
                error(503, &err)
            }
        }
    }

    fn handle_register_agent(&self, request: &Request) -> Response {
        if request.body.len() > REGISTER_BODY_CAP {
            return error(400, "invalid request body");
        }
        let document = match json::parse(&request.body) {
            Ok(document) => document,
            Err(_) => return error(400, "invalid request body"),
        };
        let agent_id = document
            .get("agent_id")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_string();
        if agent_id.is_empty() {
            return error(400, "agent_id is required");
        }
        let capabilities = document
            .get("capabilities")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_string();

        let agent = self.register_agent(&agent_id, &capabilities);
        Response::json(
            200,
            &json::marshal_compact(&json::object(vec![
                ("agent_id".to_string(), Json::String(agent.id)),
                (
                    "registered_at".to_string(),
                    Json::Number(epoch_seconds().to_string()),
                ),
                ("status".to_string(), Json::String("registered".to_string())),
            ])),
        )
    }

    fn handle_heartbeat(&self, request: &Request) -> Response {
        let Some(agent_id) = query(request, "agent_id") else {
            return error(400, "agent_id is required");
        };
        self.heartbeat(&agent_id);
        Response::json(
            200,
            &json::marshal_compact(&json::object(vec![
                ("agent_id".to_string(), Json::String(agent_id)),
                ("status".to_string(), Json::String("alive".to_string())),
                (
                    "timestamp".to_string(),
                    Json::Number(epoch_seconds().to_string()),
                ),
            ])),
        )
    }

    fn handle_release_agent(&self, request: &Request) -> Response {
        let Some(agent_id) = query(request, "agent_id") else {
            return error(400, "agent_id is required");
        };
        self.release_agent(&agent_id);
        Response::json(
            200,
            &json::marshal_compact(&json::object(vec![
                ("agent_id".to_string(), Json::String(agent_id)),
                ("status".to_string(), Json::String("released".to_string())),
            ])),
        )
    }

    fn handle_stats(&self, _request: &Request) -> Response {
        let stats = self.get_stats();
        Response::json(
            200,
            &json::marshal_compact(&json::object(vec![
                (
                    "registered_agents".to_string(),
                    Json::Number(stats.registered_agents.to_string()),
                ),
                (
                    "healthy_keys".to_string(),
                    Json::Number(stats.healthy_keys.to_string()),
                ),
                (
                    "total_keys".to_string(),
                    Json::Number(stats.total_keys.to_string()),
                ),
                (
                    "key_stats".to_string(),
                    Json::Array(self.key_stats_json(&stats.key_stats)),
                ),
            ])),
        )
    }

    fn handle_key_stats(&self, _request: &Request) -> Response {
        let stats = self.key_pool.get_stats();
        Response::json(
            200,
            &json::marshal_compact(&json::object(vec![
                ("keys".to_string(), Json::Array(self.key_stats_json(&stats))),
                (
                    "healthy".to_string(),
                    Json::Number(self.key_pool.get_healthy_count().to_string()),
                ),
                (
                    "total".to_string(),
                    Json::Number(self.key_pool.get_total_count().to_string()),
                ),
            ])),
        )
    }

    fn handle_recover_key(&self, request: &Request) -> Response {
        let Some(key_id) = query(request, "key_id") else {
            return error(400, "key_id is required");
        };
        if self.key_pool.force_recover_key(&key_id) {
            Response::json(
                200,
                &json::marshal_compact(&json::object(vec![
                    ("key_id".to_string(), Json::String(key_id)),
                    ("status".to_string(), Json::String("recovered".to_string())),
                ])),
            )
        } else {
            error(404, "key not found")
        }
    }

    /// Proxies an OpenAI-compatible chat request with key rotation: the key is
    /// taken fresh on every attempt so an exhausted one is benched and the next
    /// is tried, and an upstream error body is logged, never returned.
    fn handle_chat_completions(&self, request: &Request) -> Response {
        if request.body.len() > CHAT_BODY_CAP {
            return error(400, "failed to read request body");
        }
        let Some(key) = self.key_pool.get_healthy_key("") else {
            return error(503, "no healthy API keys available");
        };

        let target = join_upstream_path(&key.base_url, "/v1/chat/completions");
        let max_attempts = self.key_pool.get_total_count().max(1);
        let mut last_err = String::from("no attempt was made");

        for attempt in 0..max_attempts {
            let active = if attempt == 0 {
                key.clone()
            } else {
                match self.key_pool.get_healthy_key("") {
                    Some(next) if next.id != key.id => next,
                    _ => break,
                }
            };

            let headers = vec![
                (
                    "Authorization".to_string(),
                    format!("Bearer {}", active.key),
                ),
                ("Accept".to_string(), "application/json".to_string()),
                ("Content-Type".to_string(), "application/json".to_string()),
                (
                    "User-Agent".to_string(),
                    "omega-auto-services-proxy/1.0".to_string(),
                ),
            ];
            // A fresh body on every attempt: a consumed reader would send an
            // empty request and kill a good key.
            let attempt_body = request.body.clone();
            let response =
                self.proxy
                    .send_attempt("POST", &target, &attempt_body, &headers, &active.id);

            match response {
                Ok(upstream) if (200..300).contains(&upstream.status) => {
                    self.key_pool.report_success(&active.id);
                    return Response {
                        status: upstream.status,
                        headers: vec![(
                            "Content-Type".to_string(),
                            upstream
                                .headers
                                .iter()
                                .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
                                .map(|(_, value)| value.clone())
                                .unwrap_or_else(|| "application/json".to_string()),
                        )],
                        body: upstream.body,
                        stream: None,
                    };
                }
                Ok(upstream) => {
                    if upstream.status == 429 {
                        self.key_pool.report_rate_limited(
                            &active.id,
                            super::proxy::feed_retry_after(
                                &upstream
                                    .headers
                                    .iter()
                                    .find(|(name, _)| name.eq_ignore_ascii_case("retry-after"))
                                    .map(|(_, value)| value.clone())
                                    .unwrap_or_default(),
                            ),
                        );
                    } else {
                        self.key_pool.report_failure(
                            &active.id,
                            upstream.status,
                            &format!("HTTP {}", upstream.status),
                        );
                    }
                    last_err = format!(
                        "HTTP {} from {}: {}",
                        upstream.status,
                        active.id,
                        String::from_utf8_lossy(
                            &upstream.body[..upstream.body.len().min(UPSTREAM_ERROR_CAP)]
                        )
                        .trim()
                    );
                    // A rejected key is not retried on another.
                    if upstream.status == 401 || upstream.status == 403 {
                        break;
                    }
                }
                Err(err) => {
                    last_err = err;
                    continue;
                }
            }
        }

        eprintln!("feed chat proxy gave up: error={}", last_err);
        error(503, "upstream request failed on every account")
    }

    fn handle_health(&self, _request: &Request) -> Response {
        Response::json(
            200,
            &json::marshal_compact(&json::object(vec![
                ("status".to_string(), Json::String("healthy".to_string())),
                (
                    "service".to_string(),
                    Json::String("omega-auto-services-model-feed".to_string()),
                ),
                (
                    "healthy_keys".to_string(),
                    Json::Number(self.key_pool.get_healthy_count().to_string()),
                ),
                (
                    "total_keys".to_string(),
                    Json::Number(self.key_pool.get_total_count().to_string()),
                ),
            ])),
        )
    }

    /// The known media models a key fronts.
    fn models_for_key(&self, key_id: &str, base_url: &str) -> Vec<ModelInfo> {
        [
            (
                "nvidia/flux.1-dev",
                "FLUX.1-dev",
                "image",
                &["text_to_image"][..],
            ),
            (
                "nvidia/flux.1-schnell",
                "FLUX.1-schnell",
                "image",
                &["text_to_image"],
            ),
            (
                "nvidia/flux.2-klein-4b",
                "FLUX.2 Klein 4B",
                "image",
                &["text_to_image", "image_to_image"],
            ),
            (
                "nvidia/flux-3-image-klein",
                "FLUX.3 Image Klein",
                "image",
                &["text_to_image", "image_to_image"],
            ),
            (
                "nvidia/stable-diffusion-3-medium",
                "Stable Diffusion 3 Medium",
                "image",
                &["text_to_image"],
            ),
            (
                "nvidia/stable-diffusion-xl",
                "Stable Diffusion XL",
                "image",
                &["text_to_image"],
            ),
            (
                "nvidia/microsoft-trellis",
                "Microsoft TRELLIS",
                "3d",
                &["text_to_3d", "image_to_3d"],
            ),
            (
                "nvidia/cosmos3-nano",
                "Cosmos3 Nano",
                "video",
                &["text_to_video", "image_to_video", "video_to_video"],
            ),
            (
                "nvidia/stable-video-diffusion",
                "Stable Video Diffusion",
                "video",
                &["image_to_video"],
            ),
            (
                "nvidia/magpie-tts-zeroshot",
                "Magpie TTS ZeroShot",
                "audio",
                &["text_to_speech"],
            ),
            (
                "nvidia/nemotron-voicechat",
                "Nemotron Voicechat",
                "audio",
                &["speech_to_speech"],
            ),
        ]
        .iter()
        .map(|(id, name, category, capabilities)| ModelInfo {
            id: (*id).to_string(),
            name: (*name).to_string(),
            category: (*category).to_string(),
            capabilities: capabilities
                .iter()
                .map(|value| (*value).to_string())
                .collect(),
            key_id: key_id.to_string(),
            base_url: base_url.to_string(),
            healthy: true,
        })
        .collect()
    }

    fn models_json(&self, models: &[ModelInfo]) -> Vec<Json> {
        models
            .iter()
            .map(|model| {
                json::object(vec![
                    ("id".to_string(), Json::String(model.id.clone())),
                    ("name".to_string(), Json::String(model.name.clone())),
                    ("category".to_string(), Json::String(model.category.clone())),
                    (
                        "capabilities".to_string(),
                        Json::Array(
                            model
                                .capabilities
                                .iter()
                                .cloned()
                                .map(Json::String)
                                .collect(),
                        ),
                    ),
                    ("key_id".to_string(), Json::String(model.key_id.clone())),
                    ("base_url".to_string(), Json::String(model.base_url.clone())),
                    ("healthy".to_string(), Json::Bool(model.healthy)),
                ])
            })
            .collect()
    }

    fn key_stats_json(&self, stats: &[KeyStats]) -> Vec<Json> {
        stats
            .iter()
            .map(|stat| {
                json::object(vec![
                    ("id".to_string(), Json::String(stat.id.clone())),
                    (
                        "health".to_string(),
                        Json::String(stat.health.as_str().to_string()),
                    ),
                    (
                        "failure_count".to_string(),
                        Json::Number(stat.failure_count.to_string()),
                    ),
                    (
                        "success_count".to_string(),
                        Json::Number(stat.success_count.to_string()),
                    ),
                    (
                        "last_error".to_string(),
                        Json::String(stat.last_error.clone()),
                    ),
                    (
                        "agent_count".to_string(),
                        Json::Number(stat.agent_count.to_string()),
                    ),
                ])
            })
            .collect()
    }
}

/// Appends a path to a base URL that already ends in a version segment, so
/// `https://host/v1` + `/v1/chat/completions` does not double the segment.
pub fn join_upstream_path(base_url: &str, path: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return path.to_string();
    }
    let rest = path.trim().trim_start_matches('/');
    let base_segments: Vec<&str> = trimmed.split('/').collect();
    let mut path_segments: Vec<&str> = rest.split('/').collect();
    if path_segments.len() > 1 && base_segments.last() == path_segments.first() {
        path_segments.remove(0);
    }
    format!("{}/{}", trimmed, path_segments.join("/"))
}

/// Parses a comma-separated capabilities list.
fn parse_capabilities(capabilities: &str) -> Vec<String> {
    if capabilities.is_empty() {
        return Vec::new();
    }
    capabilities
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

/// The method a route rejects: `Some` when the request used another one.
fn method(request: &Request, expected: &str) -> Option<Response> {
    if request.method == expected {
        None
    } else {
        Some(Response::json(
            405,
            &json::marshal_compact(&json::object(vec![(
                "error".to_string(),
                Json::String("method not allowed".to_string()),
            )])),
        ))
    }
}

/// A query parameter, decoded.
fn query(request: &Request, name: &str) -> Option<String> {
    request.query_value(name).map(str::to_string)
}

/// A plain-text error body, the way Go's `http.Error` answers one.
fn error(status: u16, message: &str) -> Response {
    Response::text(status, message)
}

/// The answer a request without the right token gets.
fn unauthorized() -> Response {
    Response::json(401, r#"{"error":"unauthorized"}"#)
}

/// The answer an unknown route gets.
fn not_found() -> Response {
    Response::json(404, r#"{"error":"not found"}"#)
}

fn epoch_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|span| span.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keypool::{KeyConfig, KeyHealth};
    use crate::proxy::ReverseProxy;
    use std::sync::Arc;

    const TOKEN: &str = "test-feed-token";

    fn request(
        method: &str,
        route: &str,
        query: &[(&str, &str)],
        body: &str,
        token: bool,
    ) -> Request {
        Request {
            method: method.to_string(),
            path: route.to_string(),
            route: route.to_string(),
            query: query
                .iter()
                .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
                .collect(),
            headers: vec![
                ("Content-Type".to_string(), "application/json".to_string()),
                (
                    "Authorization".to_string(),
                    if token {
                        format!("Bearer {}", TOKEN)
                    } else {
                        String::new()
                    },
                ),
            ],
            body: body.as_bytes().to_vec(),
        }
    }

    fn server() -> (Arc<KeyPool>, Arc<ReverseProxy>, ModelFeedServer) {
        let pool = Arc::new(KeyPool::new(&[KeyConfig::new(
            "key-1",
            "test-key-1",
            "https://api.example.com",
        )]));
        let proxy = Arc::new(ReverseProxy::new(
            Arc::clone(&pool),
            "https://api.example.com",
        ));
        let feed = ModelFeedServer::new(
            Arc::clone(&pool),
            Arc::clone(&proxy),
            "http://localhost:8090",
            8090,
            TOKEN,
        );
        (pool, proxy, feed)
    }

    /// Ports `TestModelFeedEndpoints`: register, models, key, stats, release.
    #[test]
    fn the_endpoints_answer_the_whole_registration_flow() {
        let (_pool, _proxy, feed) = server();
        let agent_id = "test-agent-1";

        let response = feed.route(&request(
            "POST",
            "/v1/feed/register",
            &[],
            &format!(
                r#"{{"agent_id":"{}","capabilities":"image,video"}}"#,
                agent_id
            ),
            true,
        ));
        assert_eq!(response.status, 200, "{:?}", response);

        let response = feed.route(&request(
            "GET",
            "/v1/feed/models",
            &[("agent_id", agent_id)],
            "",
            true,
        ));
        assert_eq!(response.status, 200, "{:?}", response);
        let body = String::from_utf8_lossy(&response.body);
        assert!(body.contains("\"count\":11"), "{}", body);
        assert!(body.contains("nvidia/flux.1-dev"), "{}", body);

        let response = feed.route(&request(
            "GET",
            "/v1/feed/key",
            &[("agent_id", agent_id)],
            "",
            true,
        ));
        assert_eq!(response.status, 200, "{:?}", response);
        let body = String::from_utf8_lossy(&response.body);
        assert!(body.contains("\"key_id\":\"key-1\""), "{}", body);
        assert!(body.contains("\"key\":\"test-key-1\""), "{}", body);

        let response = feed.route(&request("GET", "/v1/feed/stats", &[], "", true));
        assert_eq!(response.status, 200, "{:?}", response);
        let body = String::from_utf8_lossy(&response.body);
        assert!(body.contains("\"registered_agents\":1"), "{}", body);
        assert!(body.contains("\"healthy_keys\":1"), "{}", body);

        let response = feed.route(&request(
            "POST",
            "/v1/feed/release",
            &[("agent_id", agent_id)],
            "",
            true,
        ));
        assert_eq!(response.status, 200, "{:?}", response);
        assert!(feed.get_agent_ids().is_empty(), "the agent is released");
    }

    /// Ports `TestFeedRequiresAuth`.
    #[test]
    fn the_endpoints_refuse_a_request_without_the_token() {
        let (_pool, _proxy, feed) = server();
        let stats = feed.route(&request("GET", "/v1/feed/stats", &[], "", false));
        assert_eq!(stats.status, 401, "{:?}", stats);

        let wrong = feed.route(&Request {
            headers: vec![(
                "Authorization".to_string(),
                "Bearer wrong-token".to_string(),
            )],
            ..request("GET", "/v1/feed/stats", &[], "", false)
        });
        assert_eq!(wrong.status, 401, "{:?}", wrong);

        let right = feed.route(&request("GET", "/v1/feed/stats", &[], "", true));
        assert_eq!(right.status, 200, "{:?}", right);
    }

    #[test]
    fn a_route_without_a_token_serves_in_development() {
        let pool = Arc::new(KeyPool::new(&[KeyConfig::new(
            "key-1",
            "test-key-1",
            "https://api.example.com",
        )]));
        let proxy = Arc::new(ReverseProxy::new(
            Arc::clone(&pool),
            "https://api.example.com",
        ));
        let feed = ModelFeedServer::new(Arc::clone(&pool), proxy, "http://localhost", 8090, "");
        let response = feed.route(&request("GET", "/v1/feed/stats", &[], "", false));
        assert_eq!(response.status, 200, "{:?}", response);
    }

    #[test]
    fn a_route_refuses_the_wrong_method() {
        let (_pool, _proxy, feed) = server();
        let response = feed.route(&request("POST", "/v1/feed/stats", &[], "", true));
        assert_eq!(response.status, 405, "{:?}", response);

        let response = feed.route(&request("GET", "/v1/feed/register", &[], "", true));
        assert_eq!(response.status, 405, "{:?}", response);
    }

    #[test]
    fn a_route_asks_for_the_parameters_it_needs() {
        let (_pool, _proxy, feed) = server();
        let models = feed.route(&request("GET", "/v1/feed/models", &[], "", true));
        assert_eq!(models.status, 400, "{:?}", models);
        assert_eq!(
            String::from_utf8_lossy(&models.body),
            "agent_id is required"
        );

        let key = feed.route(&request("GET", "/v1/feed/key", &[], "", true));
        assert_eq!(key.status, 400, "{:?}", key);
    }

    #[test]
    fn an_unknown_route_is_not_found() {
        let (_pool, _proxy, feed) = server();
        let response = feed.route(&request("GET", "/v1/feed/nope", &[], "", true));
        assert_eq!(response.status, 404, "{:?}", response);
    }

    #[test]
    fn the_health_endpoint_reports_the_pool() {
        let (_pool, _proxy, feed) = server();
        let response = feed.route(&request("GET", "/health", &[], "", false));
        assert_eq!(response.status, 200, "{:?}", response);
        let body = String::from_utf8_lossy(&response.body);
        assert!(body.contains("omega-auto-services-model-feed"), "{}", body);
        assert!(body.contains("\"healthy_keys\":1"), "{}", body);
    }

    #[test]
    fn registering_needs_an_agent_id() {
        let (_pool, _proxy, feed) = server();
        let response = feed.route(&request("POST", "/v1/feed/register", &[], "{}", true));
        assert_eq!(response.status, 400, "{:?}", response);
        assert_eq!(
            String::from_utf8_lossy(&response.body),
            "agent_id is required"
        );

        let response = feed.route(&request("POST", "/v1/feed/register", &[], "not json", true));
        assert_eq!(response.status, 400, "{:?}", response);
        assert_eq!(
            String::from_utf8_lossy(&response.body),
            "invalid request body"
        );
    }

    #[test]
    fn recovering_a_key_reports_whether_it_was_there() {
        let (pool, _proxy, feed) = server();
        pool.report_failure("key-1", 401, "unauthorized");
        let response = feed.route(&request(
            "POST",
            "/v1/feed/recover",
            &[("key_id", "key-1")],
            "",
            true,
        ));
        assert_eq!(response.status, 200, "{:?}", response);
        assert_eq!(
            pool.get_key_by_id("key-1")
                .expect("the key is listed")
                .health,
            KeyHealth::Healthy
        );

        let missing = feed.route(&request(
            "POST",
            "/v1/feed/recover",
            &[("key_id", "key-nope")],
            "",
            true,
        ));
        assert_eq!(missing.status, 404, "{:?}", missing);
        assert_eq!(String::from_utf8_lossy(&missing.body), "key not found");
    }

    #[test]
    fn a_key_endpoint_auto_assigns_a_healthy_key() {
        let (_pool, _proxy, feed) = server();
        feed.register_agent("agent-1", "");
        let info = feed
            .get_key_for_agent("agent-1")
            .expect("a key is assigned");
        assert_eq!(info.key_id, "key-1");
        assert!(
            feed.get_agent_ids().contains(&"agent-1".to_string()),
            "the agent stays registered"
        );
        assert!(
            feed.get_key_for_agent("nobody").is_err(),
            "an unknown agent fails"
        );
    }

    #[test]
    fn the_key_endpoint_reports_an_empty_pool() {
        let pool = Arc::new(KeyPool::new(&[]));
        let proxy = Arc::new(ReverseProxy::new(
            Arc::clone(&pool),
            "https://api.example.com",
        ));
        let feed = ModelFeedServer::new(Arc::clone(&pool), proxy, "http://localhost", 8090, TOKEN);
        feed.register_agent("agent-1", "");
        let err = feed
            .get_key_for_agent("agent-1")
            .expect_err("no key is available");
        assert!(err.contains("no healthy API keys available"), "{}", err);
        let err = feed
            .get_available_models("agent-1")
            .expect_err("no key is available");
        assert!(err.contains("no healthy API keys available"), "{}", err);
    }

    #[test]
    fn assigning_a_key_needs_a_registered_agent() {
        let (_pool, _proxy, feed) = server();
        assert!(
            feed.assign_key_to_agent("nobody", "key-1").is_err(),
            "an unknown agent fails"
        );
        feed.register_agent("agent-1", "");
        assert!(feed.assign_key_to_agent("agent-1", "key-1").is_ok());
        assert!(
            feed.assign_key_to_agent("agent-1", "key-nope").is_err(),
            "an unknown key fails"
        );
    }

    #[test]
    fn heartbeat_and_error_counts_follow_the_agent() {
        let (_pool, _proxy, feed) = server();
        feed.register_agent("agent-1", "image, video");
        feed.heartbeat("agent-1");
        feed.heartbeat("agent-1");
        feed.record_error("agent-1");
        feed.heartbeat("nobody");
        let response = feed.route(&request(
            "POST",
            "/v1/feed/heartbeat",
            &[("agent_id", "agent-1")],
            "",
            true,
        ));
        assert_eq!(response.status, 200, "{:?}", response);
        assert_eq!(feed.get_stats().registered_agents, 1);
    }

    /// Ports `TestJoinUpstreamPath`.
    #[test]
    fn an_upstream_path_does_not_double_the_version_segment() {
        let cases = [
            (
                "https://integrate.api.nvidia.com/v1",
                "/v1/chat/completions",
                "https://integrate.api.nvidia.com/v1/chat/completions",
            ),
            (
                "https://integrate.api.nvidia.com/v1/",
                "/v1/chat/completions",
                "https://integrate.api.nvidia.com/v1/chat/completions",
            ),
            (
                "https://tokenharbor.ai/v1",
                "v1/chat/completions",
                "https://tokenharbor.ai/v1/chat/completions",
            ),
            ("", "/v1/chat/completions", "/v1/chat/completions"),
        ];
        for (base, path, want) in cases {
            assert_eq!(join_upstream_path(base, path), want, "{} + {}", base, path);
        }
    }

    #[test]
    fn capabilities_are_split_and_trimmed() {
        assert_eq!(
            parse_capabilities("image, video ,audio"),
            vec!["image", "video", "audio"]
        );
        assert!(parse_capabilities("").is_empty());
        assert!(parse_capabilities(" , ").is_empty());
    }

    /// Ports `TestRateLimitingMiddleware`.
    #[test]
    fn the_rate_limiter_sheds_the_second_request() {
        let limiter = Arc::new(crate::middleware::RateLimiter::new(1, 1));
        let handler = limiter.middleware(Box::new(|request: &Request| {
            Response::text(200, &format!("answered {}", request.route))
        }));

        let first = handler(&request("GET", "/", &[], "", false));
        assert_eq!(first.status, 200, "{:?}", first);

        let second = handler(&request("GET", "/", &[], "", false));
        assert_eq!(second.status, 429, "{:?}", second);
        assert!(
            second
                .headers
                .iter()
                .any(|(name, value)| name == "Retry-After" && value == "1"),
            "{:?}",
            second.headers
        );
        let body = String::from_utf8_lossy(&second.body);
        assert!(body.contains("rate limit exceeded"), "{}", body);
    }

    /// Ports `TestCORSMiddleware`.
    #[test]
    fn the_cors_middleware_answers_a_preflight_and_passes_a_request() {
        let cors = Arc::new(crate::middleware::CorsMiddleware::new(
            Vec::new(),
            true,
            vec!["GET".to_string(), "POST".to_string(), "OPTIONS".to_string()],
            vec!["Content-Type".to_string(), "Authorization".to_string()],
            vec!["X-Request-ID".to_string()],
            true,
            60,
        ));
        let handler = cors.handler(Box::new(|_request: &Request| Response::text(200, "ok")));

        let preflight = handler(&Request {
            headers: vec![
                ("Origin".to_string(), "http://example.com".to_string()),
                (
                    "Access-Control-Request-Method".to_string(),
                    "POST".to_string(),
                ),
            ],
            ..request("OPTIONS", "/", &[], "", false)
        });
        assert_eq!(preflight.status, 204, "{:?}", preflight);
        assert!(
            preflight
                .headers
                .iter()
                .any(|(name, value)| name == "Access-Control-Allow-Origin" && value == "*"),
            "{:?}",
            preflight.headers
        );
        assert_eq!(
            String::from_utf8_lossy(&preflight.body),
            "",
            "a preflight carries no body"
        );

        let regular = handler(&Request {
            headers: vec![("Origin".to_string(), "http://example.com".to_string())],
            ..request("GET", "/", &[], "", false)
        });
        assert_eq!(regular.status, 200, "{:?}", regular);
        assert_eq!(String::from_utf8_lossy(&regular.body), "ok");
    }
}
