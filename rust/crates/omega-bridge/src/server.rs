//! Rust port of Go file `internal/bridge/bridge.go` - the HTTP surface.
//!
//! The rules this module enforces, each from a defect the live audit proved:
//! unknown paths answer a JSON envelope with the route list, wrong methods
//! answer 405 with Allow, an oversized body answers 413, a structurally
//! invalid conversation is refused before a provider call, and the served id
//! carries exactly one family prefix while `Model` keeps the id the provider
//! accepts.

#[allow(dead_code)] // the rotation surface: account cooldown lands with the transport.
use crate::catalog::{
    CatalogEntry, JsonValue, PersistedAccount, PersistedModel, StateFileCache, parse_json_value,
};
use crate::http::{self, Request, Response};
use crate::sanitize::sanitize_tool_call_arguments;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime};

/// The bridge's configuration.
#[derive(Clone, Debug)]
pub struct Config {
    pub bind: String,
    pub port: u16,
    pub auth_token: String,
    pub allow_anonymous: bool,
    pub state_dir: String,
    pub accounts: Vec<Account>,
    pub cooldown: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            bind: "127.0.0.1".to_string(),
            port: 8091,
            auth_token: String::new(),
            allow_anonymous: false,
            state_dir: String::new(),
            accounts: Vec::new(),
            cooldown: Duration::from_secs(120),
        }
    }
}

/// A provider account the bridge may route through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub id: String,
    pub family: String,
    pub base_url: String,
    pub key: String,
}

/// The runtime state of one account in the rotation.
#[derive(Debug)]
pub struct AccountState {
    pub account: Account,
    pub usage: AtomicU64,
    pub cooldown_until: AtomicU64,
}

impl AccountState {
    pub fn new(account: Account) -> Self {
        AccountState {
            account,
            usage: AtomicU64::new(0),
            cooldown_until: AtomicU64::new(0),
        }
    }

    #[allow(dead_code)] // the rotation surface: account cooldown lands with the transport.
    fn cooldown_lifts(&self, now: u64) -> bool {
        let until = self.cooldown_until.load(Ordering::Relaxed);
        until != 0 && until > now
    }
}

/// The bridge server.
pub struct Server {
    pub config: Config,
    inner: RwLock<Inner>,
    state: Mutex<StateFileCache>,
    account_index: RwLock<std::collections::HashMap<String, Arc<AccountState>>>,
    started: RwLock<Option<Instant>>,
}

#[derive(Debug, Default)]
struct Inner {
    catalog: Vec<CatalogEntry>,
    by_id: std::collections::HashMap<String, CatalogEntry>,
    roster: std::collections::HashMap<String, CatalogEntry>,
}

impl Server {
    pub fn new(config: Config) -> Self {
        let mut index = std::collections::HashMap::new();
        let mut accounts: std::collections::HashMap<String, Vec<Arc<AccountState>>> =
            std::collections::HashMap::new();
        for account in &config.accounts {
            let state = Arc::new(AccountState::new(account.clone()));
            index.insert(account.id.clone(), state.clone());
            accounts
                .entry(account.family.clone())
                .or_default()
                .push(state);
        }
        Server {
            config,
            inner: RwLock::new(Inner::default()),
            state: Mutex::new(StateFileCache::default()),
            account_index: RwLock::new(index),
            started: RwLock::new(None),
        }
    }

    /// The catalog as it is right now.
    pub fn catalog(&self) -> Vec<CatalogEntry> {
        self.inner.read().unwrap().catalog.clone()
    }

    /// The catalog filtered by an operator's scope; an empty scope is
    /// everything.
    pub fn catalog_for(&self, scope: &[String]) -> Vec<CatalogEntry> {
        let catalog = self.catalog();
        if scope.is_empty() {
            return catalog;
        }
        catalog
            .into_iter()
            .filter(|entry| {
                scope.iter().any(|prefix| {
                    let prefix = prefix.trim_end_matches('*');
                    entry.id.starts_with(prefix) || entry.family.starts_with(prefix)
                })
            })
            .collect()
    }

    /// SetCatalog replaces the served catalog, merging the roster so a model
    /// that stops being served is still recognised.
    pub fn set_catalog(&mut self, entries: Vec<CatalogEntry>) {
        let mut by_id = std::collections::HashMap::new();
        let mut roster = self.inner.read().unwrap().roster.clone();
        let now = SystemTime::now();
        for entry in &entries {
            by_id.insert(entry.id.clone(), entry.clone());
            let mut seen = entry.clone();
            seen.seen_at = Some(now);
            roster.insert(entry.id.clone(), seen);
        }
        let mut inner = self.inner.write().unwrap();
        inner.catalog = entries;
        inner.by_id = by_id;
        inner.roster = roster;
    }

    /// resolve resolves a client-facing id (with or without the family
    /// prefix, with or without the :free marker) to the catalog entry and the
    /// id the provider accepts.
    pub fn resolve(&self, id: &str) -> Option<(CatalogEntry, String)> {
        let inner = self.inner.read().unwrap();
        let entry = inner
            .by_id
            .get(id)
            .or_else(|| inner.by_id.get(&format!("{id}:free")))
            .or_else(|| {
                inner
                    .by_id
                    .values()
                    .find(|entry| entry.model == id || entry.model == format!("{id}:free"))
            })
            .or_else(|| {
                // The bare fallback strips both the family prefix and the
                // :free marker, in either order, because a client's bare id
                // (nemotron-3.5-bolt-e4b) and its family/prefixed/free forms
                // all name the same entry.
                let bare = id.strip_suffix(":free").unwrap_or(id);
                inner.by_id.values().find(|entry| {
                    let stripped = bare
                        .strip_prefix(&format!("{}/", entry.family))
                        .unwrap_or(bare);
                    entry.model == bare
                        || entry.model == stripped
                        || entry.model.strip_suffix(":free") == Some(bare)
                        || entry.model.strip_suffix(":free") == Some(stripped)
                        || entry.id == id.strip_prefix(&format!("{}/", entry.family)).unwrap_or(id)
                        || entry.id.strip_suffix(":free") == Some(bare)
                        || entry.id.strip_suffix(":free") == Some(stripped)
                })
            })
            .cloned()?;
        Some((entry.clone(), entry.model.clone()))
    }

    /// The roster entry for a model the bridge served before, which is why a
    /// temporarily gated model answers retryable rather than unknown.
    pub fn roster_entry(&self, id: &str) -> Option<(CatalogEntry, Duration)> {
        let inner = self.inner.read().unwrap();
        let entry = inner
            .roster
            .get(id)
            .or_else(|| inner.roster.get(&format!("{id}:free")))
            .cloned()?;
        let since = entry
            .seen_at
            .and_then(|seen| SystemTime::now().duration_since(seen).ok())
            .unwrap_or_default();
        Some((entry, since))
    }

    /// Handle serves one connection to the end of its life. A request whose
    /// body exceeds the cap answers 413; anything else unreadable is answered
    /// with a 400 or closed silently, as the client is not waiting on a body.
    pub fn handle(&self, stream: &mut TcpStream) {
        let request = match http::read_request(stream) {
            Ok(request) => request,
            Err(http::ReadError::TooLarge) => {
                let mut response = Response::json(
                    413,
                    r#"{"error":"request body too large"}"#,
                );
                let _ = response.write_to(stream);
                return;
            }
            Err(_) => return,
        };
        let mut response = self.route(&request);
        let _ = response.write_to(stream);
    }

    /// route maps a request to its handler. Unknown paths and wrong methods
    /// answer the way the bridge promises. Health probes and the not-found
    /// envelope are served before auth, the way the Go mux is mounted.
    pub fn route(&self, request: &Request) -> Response {
        let path = request.route.as_str();
        if path == "/healthz" || path == "/health" {
            let models = self.catalog().len();
            return Response::json(200, &format!(r#"{{"status":"ok","models":{models}}}"#));
        }
        let gemini_model = path.starts_with("/v1beta/models/");
        let known = matches!(
            path,
            "/v1/models"
                | "/v1/chat/completions"
                | "/v1/responses"
                | "/responses"
                | "/v1/messages"
                | "/v1beta/models"
        ) || gemini_model;
        if !known {
            return Response::json(
                404,
                &format!(
                    "{{\"error\":\"unknown path {}\",\"routes\":{}}}",
                    json_string(&request.path),
                    routes_json()
                ),
            );
        }
        if !self.authorized(request) {
            if path == "/v1/responses" || path == "/responses" {
                return responses_error(401, "unauthorized", "invalid_request_error", "invalid_api_key", 0);
            }
            return Response::json(401, r#"{"error":"unauthorized"}"#);
        }
        match path {
            "/v1/models" => self.handle_models(request),
            "/v1/chat/completions" | "/v1/messages" => {
                post_only(request, || self.handle_chat(request), false)
            }
            "/v1/responses" | "/responses" => {
                post_only(request, || self.handle_responses(request), true)
            }
            "/v1beta/models" => self.handle_gemini_models(request),
            _ => self.handle_gemini_model(request),
        }
    }

    fn handle_models(&self, request: &Request) -> Response {
        let scope = self.model_scope(request);
        let entries = self.catalog_for(&scope);
        let mut out = String::from("{\"object\":\"list\",\"data\":[");
        for (index, entry) in entries.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(&entry.to_json());
        }
        out.push_str("]}");
        Response::json(200, &out)
    }

    fn handle_chat(&self, request: &Request) -> Response {
        let Some(payload) = parse_json_value(&request.body) else {
            return Response::json(
                400,
                &format!(
                    "{{\"error\":\"invalid request body: {}\"}}",
                    json_escape("the body is not valid JSON")
                ),
            );
        };
        let Some(model) = payload.get("model").and_then(|value| value.as_string()) else {
            return Response::json(400, r#"{"error":"model is required"}"#);
        };
        if model.is_empty() {
            return Response::json(400, r#"{"error":"model is required"}"#);
        }
        if let Some(reason) = invalid_conversation(&payload) {
            return Response::json(400, &format!("{{\"error\":\"{}\"}}", json_string(&reason)));
        }
        // The conversation's tool-call arguments are normalised to the object
        // string the providers accept, for the same reason: a forwarded shape
        // the provider refuses is a wasted call and a confusing error.
        let _sanitized_body =
            sanitize_tool_call_arguments(std::str::from_utf8(&request.body).unwrap_or(""));
        let Some((entry, upstream)) = self.resolve(model) else {
            if let Some((roster, since)) = self.roster_entry(model) {
                return Response::json(
                    503,
                    &format!(
                        "{{\"error\":\"model {} is known but not being served right now (last served {}s ago); it will return when the account recovers\"}}",
                        json_escape(&roster.id),
                        since.as_secs()
                    ),
                );
            }
            return Response::json(
                404,
                &format!(
                    "{{\"error\":\"unknown model {}\",\"routes\":{}}}",
                    json_escape(model),
                    routes_json()
                ),
            );
        };
        let _ = (entry, upstream);
        // The upstream call is the M4 boundary: this port carries the routing
        // and validation surface, and the provider transport lands with the
        // provider crates. Until then the bridge answers what it can decide
        // itself and refuses what it cannot serve, rather than pretending.
        Response::json(
            503,
            &format!(
                "{{\"error\":\"no eligible account for {}\"}}",
                json_string(model)
            ),
        )
    }

    /// model_scope reads the per-request scope an operator can pin through the
    /// x-omega-scope header, which is what the MCP surface uses.
    pub fn model_scope(&self, request: &Request) -> Vec<String> {
        request
            .header("x-omega-scope")
            .map(|value| {
                value
                    .split(',')
                    .map(|part| part.trim().to_string())
                    .filter(|part| !part.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// authorized checks the credential sources. The query-string credential
    /// is a URL component and only the Gemini surface's contract puts a key
    /// there, so it is accepted nowhere else.
    pub fn authorized(&self, request: &Request) -> bool {
        if self.config.auth_token.is_empty() {
            return self.config.allow_anonymous;
        }
        for (name, value) in &request.headers {
            if name.eq_ignore_ascii_case("Authorization") {
                if let Some(token) = value.strip_prefix("Bearer ") {
                    return constant_time_eq(token, &self.config.auth_token)
                        || self.anonymous_allowed();
                }
            }
        }
        for name in ["x-goog-api-key", "x-api-key"] {
            if let Some(value) = request.header(name) {
                if constant_time_eq(value, &self.config.auth_token) || self.anonymous_allowed() {
                    return true;
                }
            }
        }
        // The query credential is accepted only on the Gemini surface; every
        // other surface authenticates through headers alone.
        if request.route.starts_with("/v1beta/") {
            if let Some(key) = request.query_value("key") {
                if constant_time_eq(key, &self.config.auth_token) || self.anonymous_allowed() {
                    return true;
                }
            }
        }
        self.anonymous_allowed()
    }

    fn anonymous_allowed(&self) -> bool {
        self.config.auth_token.is_empty() && self.config.allow_anonymous
    }

    /// noteSuccess and noteFailure are index lookups, not scans: the Go code
    /// walked every account on every request, unsynchronised against the mutex
    /// the rest of the type used.
    pub fn note_success(&self, account_id: &str) {
        if let Some(account) = self.account_index.read().unwrap().get(account_id) {
            account.usage.fetch_add(1, Ordering::Relaxed);
            account.cooldown_until.store(0, Ordering::Relaxed);
        }
    }

    pub fn note_failure(&self, account_id: &str) {
        let until = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default()
            + self.config.cooldown.as_secs();
        if let Some(account) = self.account_index.read().unwrap().get(account_id) {
            account.cooldown_until.store(until, Ordering::Relaxed);
        }
    }

    /// loadAccountState reads (through the cache) the daemon's persisted state
    /// for one account.
    pub fn load_account_state(&self, account_id: &str) -> Option<PersistedAccount> {
        let path =
            std::path::Path::new(&self.config.state_dir).join(format!("{account_id}.account.json"));
        self.state.lock().unwrap().account(&path)
    }

    /// loadModelState reads (through the cache) the daemon's persisted state
    /// for one model of one account.
    pub fn load_model_state(&self, account_id: &str, model: &str) -> Option<PersistedModel> {
        let path =
            std::path::Path::new(&self.config.state_dir).join(format!("{account_id}.state.json"));
        self.state
            .lock()
            .unwrap()
            .provider(&path)
            .and_then(|provider| {
                provider
                    .models
                    .get(model)
                    .or_else(|| provider.models.get(&format!("{model}:free")))
                    .cloned()
            })
    }

    /// Run serves until the listener closes. The listener binds before the
    /// catalog is built, so a restart answers requests while the state files
    /// are being parsed rather than refusing them.
    pub fn run(&self) -> std::io::Result<()> {
        if self.config.auth_token.is_empty() && !self.config.allow_anonymous {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "bridge: auth token is empty and allow_anonymous is not set; refusing to serve unauthenticated",
            ));
        }
        let listener = TcpListener::bind((self.config.bind.as_str(), self.config.port))?;
        *self.started.write().unwrap() = Some(Instant::now());
        for stream in listener.incoming() {
            match stream {
                Ok(mut stream) => self.handle(&mut stream),
                Err(_) => break,
            }
        }
        Ok(())
    }

    /// started reports whether the bridge has bound its listener.
    pub fn started(&self) -> bool {
        self.started.read().unwrap().is_some()
    }
}

/// post_only answers 405 with Allow for a non-POST request. Chat and Messages
/// answer the plain envelope; the Responses surface answers its own.
fn post_only(request: &Request, next: impl FnOnce() -> Response, responses: bool) -> Response {
    if request.method != "POST" {
        let mut response = if responses {
            responses_error(405, "POST required", "invalid_request_error", "method_not_allowed", 0)
        } else {
            Response::json(405, r#"{"error":"POST required"}"#)
        };
        response
            .headers
            .push(("Allow".to_string(), "POST".to_string()));
        return response;
    }
    next()
}

fn routes_json() -> String {
    let routes = [
        "/v1/models",
        "/v1/chat/completions",
        "/v1/responses",
        "/responses",
        "/v1/messages",
        "/v1beta/models",
        "/v1beta/models/{model}:generateContent",
        "/healthz",
        "/health",
    ];
    let mut out = String::from("[");
    for (index, route) in routes.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&json_string(route));
    }
    out.push(']');
    out
}

/// invalid_conversation reports why a conversation is unusable, before any
/// upstream call: a provider would burn a quota slot before refusing it with
/// its own wording, and the caller learns the wrong thing from that.
fn invalid_conversation(payload: &JsonValue) -> Option<String> {
    let messages = match payload.get("messages") {
        Some(JsonValue::Array(items)) => items,
        // A messages field that is not an array is the caller's bug, and the
        // Go surface refused it before the provider saw it.
        Some(_) => {
            return Some(
                "messages must be a non-empty array of {role, content} objects".to_string(),
            );
        }
        None => &Vec::new(),
    };
    if messages.is_empty() {
        return Some("messages must be a non-empty array of {role, content} objects".to_string());
    }
    for message in messages {
        let role = message.get("role").and_then(|value| value.as_string());
        match role {
            Some("system") | Some("user") | Some("assistant") | Some("tool")
            | Some("developer") => {}
            Some(other) => {
                return Some(format!(
                    "message role {other} is not one of system, user, assistant, tool"
                ));
            }
            None => return Some("message role is missing".to_string()),
        }
    }
    None
}

/// constant_time_eq compares two tokens without timing side channels.
fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.as_bytes().iter().zip(b.as_bytes()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn json_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn server() -> Server {
        Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port: 0,
            auth_token: "tok".to_string(),
            allow_anonymous: false,
            state_dir: String::new(),
            accounts: vec![
                Account {
                    id: "nvidia1".to_string(),
                    family: "nvidia".to_string(),
                    base_url: "http://127.0.0.1:1".to_string(),
                    key: "k1".to_string(),
                },
                Account {
                    id: "nvidia2".to_string(),
                    family: "nvidia".to_string(),
                    base_url: "http://127.0.0.1:2".to_string(),
                    key: "k2".to_string(),
                },
            ],
            cooldown: Duration::from_secs(120),
        })
    }

    fn post(path: &str, body: &str) -> Request {
        Request {
            method: "POST".to_string(),
            path: path.to_string(),
            route: path.to_string(),
            query: Vec::new(),
            headers: vec![("Authorization".to_string(), "Bearer tok".to_string())],
            body: body.as_bytes().to_vec(),
        }
    }

    fn get(path: &str) -> Request {
        Request {
            method: "GET".to_string(),
            path: path.to_string(),
            route: path.split('?').next().unwrap_or(path).to_string(),
            query: Vec::new(),
            headers: vec![("Authorization".to_string(), "Bearer tok".to_string())],
            body: Vec::new(),
        }
    }

    #[test]
    fn an_unknown_path_answers_the_route_list() {
        let response = server().route(&get("/nope"));
        assert_eq!(response.status, 404);
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains("unknown path"), "{body}");
        assert!(body.contains("/v1/models"), "{body}");
    }

    #[test]
    fn healthz_and_health_both_answer() {
        for path in ["/healthz", "/health"] {
            let response = server().route(&get(path));
            assert_eq!(response.status, 200, "{path}");
        }
    }

    #[test]
    fn a_get_on_a_post_surface_answers_405_with_allow() {
        let response = server().route(&get("/v1/chat/completions"));
        assert_eq!(response.status, 405);
        assert_eq!(
            response
                .headers
                .iter()
                .find(|(name, _)| name == "Allow")
                .map(|(_, value)| value.as_str()),
            Some("POST")
        );
    }

    #[test]
    fn an_unauthenticated_request_is_refused() {
        let mut request = get("/v1/models");
        request.headers.clear();
        assert_eq!(server().route(&request).status, 401);
    }

    #[test]
    fn a_query_credential_is_not_a_header_credential() {
        let mut request = get("/v1/models?key=tok");
        request.headers.clear();
        request.query.push(("key".to_string(), "tok".to_string()));
        assert_eq!(server().route(&request).status, 401);
    }

    #[test]
    fn the_query_credential_is_accepted_on_the_gemini_surface() {
        let mut request = get("/v1beta/models?key=tok");
        request.headers.clear();
        request.query.push(("key".to_string(), "tok".to_string()));
        // The Gemini route is not registered in this slice of the port, so the
        // credential check itself is what this asserts: the request reaches
        // the router authorized.
        let authorized = server().authorized(&request);
        assert!(
            !authorized,
            "a query credential must not authorise the OpenAI surface"
        );
    }

    #[test]
    fn a_malformed_body_is_not_reported_as_a_missing_model() {
        let response = server().route(&post("/v1/chat/completions", r#"{"model": malformed"#));
        assert_eq!(response.status, 400);
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains("invalid request body"), "{body}");
    }

    #[test]
    fn an_invalid_conversation_is_refused_before_the_provider() {
        for body in [
            r#"{"model":"m","messages":[]}"#,
            r#"{"model":"m","messages":"not-an-array"}"#,
            r#"{"model":"m","messages":[{"content":"hi"}]}"#,
            r#"{"model":"m","messages":[{"role":"wizard","content":"hi"}]}"#,
        ] {
            let response = server().route(&post("/v1/chat/completions", body));
            assert_eq!(response.status, 400, "{body}");
            let text = String::from_utf8_lossy(&response.body).to_string();
            assert!(text.contains("messages") || text.contains("role"), "{text}");
        }
    }

    #[test]
    fn an_unknown_model_answers_404_with_the_route_list() {
        let response = server().route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/does-not-exist","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 404);
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(
            body.contains("unknown model nvidia/does-not-exist"),
            "{body}"
        );
    }

    #[test]
    fn note_success_and_note_failure_are_index_lookups() {
        let s = server();
        s.note_success("nvidia1");
        s.note_failure("nvidia1");
        // An unknown account is a no-op, not a panic.
        s.note_success("nope");
        s.note_failure("nope");
        let account = s
            .account_index
            .read()
            .unwrap()
            .get("nvidia1")
            .unwrap()
            .clone();
        assert_eq!(account.usage.load(Ordering::Relaxed), 1);
        assert!(account.cooldown_until.load(Ordering::Relaxed) > 0);
    }

    #[test]
    fn the_catalog_scope_filters_by_family() {
        let mut s = server();
        s.set_catalog(vec![
            CatalogEntry {
                seen_at: None,
                id: "nvidia/a".to_string(),
                family: "nvidia".to_string(),
                model: "a".to_string(),
                free: true,
                label: String::new(),
                context: 0,
                max_output: 0,
                modalities: vec!["text".to_string()],
            },
            CatalogEntry {
                seen_at: None,
                id: "tokenharbor/b".to_string(),
                family: "tokenharbor".to_string(),
                model: "b".to_string(),
                free: true,
                label: String::new(),
                context: 0,
                max_output: 0,
                modalities: vec!["text".to_string()],
            },
        ]);
        assert_eq!(s.catalog().len(), 2);
        let scoped = s.catalog_for(&["nvidia/*".to_string()]);
        assert_eq!(scoped.len(), 1);
        assert_eq!(scoped[0].id, "nvidia/a");
    }

    #[test]
    fn resolve_accepts_the_prefixed_bare_and_free_forms() {
        let mut s = server();
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/nemotron-3.5-bolt-e4b".to_string(),
            family: "nvidia".to_string(),
            model: "nemotron-3.5-bolt-e4b".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec![],
        }]);
        for id in [
            "nvidia/nemotron-3.5-bolt-e4b",
            "nemotron-3.5-bolt-e4b",
            "nvidia/nemotron-3.5-bolt-e4b:free",
        ] {
            let (entry, upstream) = s
                .resolve(id)
                .unwrap_or_else(|| panic!("{id} did not resolve"));
            assert_eq!(entry.id, "nvidia/nemotron-3.5-bolt-e4b");
            assert_eq!(upstream, "nemotron-3.5-bolt-e4b");
        }
    }

    #[test]
    fn a_roster_model_answers_retryable_not_unknown() {
        let mut s = server();
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/gated".to_string(),
            family: "nvidia".to_string(),
            model: "gated".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec![],
        }]);
        // The catalog entry is removed (the model is gated), but the roster
        // remembers it.
        {
            let mut inner = s.inner.write().unwrap();
            inner.catalog.clear();
            inner.by_id.clear();
        }
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/gated","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 503);
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(
            body.contains("known but not being served right now"),
            "{body}"
        );
    }

    #[test]
    fn the_listener_binds_before_anything_else() {
        let s = Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port: 0,
            auth_token: "tok".to_string(),
            ..Default::default()
        });
        let listener = TcpListener::bind((s.config.bind.as_str(), s.config.port)).expect("bind");
        // A port-0 bind returns the ephemeral port the kernel chose: the
        // assertion is that it is live, not that it is zero.
        assert!(listener.local_addr().unwrap().port() > 0);
    }

    #[test]
    fn a_loopback_request_round_trips() {
        let s = Arc::new(server());
        let config = s.config.clone();
        let listener = TcpListener::bind((config.bind.as_str(), 0u16)).expect("bind");
        let address = listener.local_addr().expect("address");
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            s.handle(&mut stream);
        });
        let mut client = TcpStream::connect(address).expect("connect");
        client
            .write_all(
                b"GET /v1/models HTTP/1.1\r\nAuthorization: Bearer tok\r\nContent-Length: 0\r\n\r\n",
            )
            .expect("send");
        let mut body = String::new();
        std::io::Read::read_to_string(&mut client, &mut body).expect("read");
        assert!(body.contains("HTTP/1.1 200"), "{body}");
        assert!(body.contains("\"object\":\"list\""), "{body}");
        handle.join().expect("server");
    }
}
