//! Rust port of `omega/internal/feed/proxy.go`.
//!
//! The proxy holds a key per agent and rotates it when the upstream answers
//! with a limit or a failure: a body is replayed on every attempt, an agent
//! keeps its key across requests, and a transport error degrades the key
//! instead of killing it.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use super::keypool::{KeyEntry, KeyPool, KeyStats};

/// How long an upstream call may take before it is abandoned.
const CALL_TIMEOUT: Duration = Duration::from_secs(120);

/// What the proxy says about the pool it fronts.
#[derive(Clone, Debug)]
pub struct ProxyStats {
    pub healthy_keys: usize,
    pub total_keys: usize,
    pub agent_count: usize,
    pub key_stats: Vec<KeyStats>,
}

/// An upstream response the proxy relays to its caller.
#[derive(Clone, Debug)]
pub struct UpstreamResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// The reverse proxy: one key per agent, rotating across the pool.
pub struct ReverseProxy {
    key_pool: std::sync::Arc<KeyPool>,
    base_url: String,
    agent_keys: Mutex<HashMap<String, String>>,
}

impl ReverseProxy {
    /// A proxy over a key pool and an upstream base URL.
    pub fn new(key_pool: std::sync::Arc<KeyPool>, base_url: impl Into<String>) -> Self {
        Self {
            key_pool,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            agent_keys: Mutex::new(HashMap::new()),
        }
    }

    /// Sends one request upstream with the agent's key, rotating it on a limit
    /// or a failure.
    pub fn proxy_request(
        &self,
        agent_id: &str,
        method: &str,
        path: &str,
        body: &[u8],
        headers: &[(String, String)],
    ) -> Result<UpstreamResponse, String> {
        // An agent keeps the key it was given unless that key stops taking
        // traffic, in which case a fresh healthy one is assigned.
        let mut key_entry = match self.agent_key(agent_id) {
            Some(assigned) => match self.key_pool.get_key_by_id(&assigned) {
                Some(entry) if entry.health.takes_traffic() => entry,
                _ => self.assign_fresh_key(agent_id)?,
            },
            None => self.assign_fresh_key(agent_id)?,
        };

        let target_url = format!("{}{}", self.base_url, path);
        let max_attempts = self.key_pool.get_total_count().max(1);
        let mut last_err = String::from("no attempt was made");

        for attempt in 0..max_attempts {
            if attempt > 0 {
                let Some(new_key) = self.key_pool.get_healthy_key(agent_id) else {
                    break;
                };
                if new_key.id == key_entry.id {
                    break;
                }
                key_entry = new_key;
                self.set_agent_key(agent_id, &key_entry.id);
            }

            let mut request_headers: Vec<(String, String)> = vec![
                (
                    "Authorization".to_string(),
                    format!("Bearer {}", key_entry.key),
                ),
                ("Accept".to_string(), "application/json".to_string()),
                (
                    "User-Agent".to_string(),
                    "omega-auto-services-proxy/1.0".to_string(),
                ),
                (
                    "X-Forwarded-For".to_string(),
                    "omega-auto-services".to_string(),
                ),
            ];
            // The caller's headers, minus the ones the proxy owns.
            for (name, value) in headers {
                if matches!(name.as_str(), "Authorization" | "Host" | "Content-Length") {
                    continue;
                }
                request_headers.push((name.clone(), value.clone()));
            }

            let response =
                self.send_attempt(method, &target_url, body, &request_headers, &key_entry.id);
            let response = match response {
                Ok(response) => response,
                Err(err) => {
                    last_err = format!("request failed: {}", err);
                    self.key_pool.report_failure(&key_entry.id, 0, &err);
                    continue;
                }
            };

            let status = response.status;
            if (200..300).contains(&status) {
                self.key_pool.report_success(&key_entry.id);
                return Ok(response);
            }

            if status == 429 {
                self.key_pool
                    .report_rate_limited(&key_entry.id, Duration::from_secs(10));
            } else {
                self.key_pool
                    .report_failure(&key_entry.id, status, &format!("HTTP {}", status));
            }
            last_err = format!("HTTP {} from {}", status, key_entry.id);

            // A rejected key is not retried on another: the caller's credential
            // is wrong, not exhausted.
            if status == 401 || status == 403 {
                break;
            }
        }

        Err(format!(
            "all keys exhausted for agent {}: {}",
            agent_id, last_err
        ))
    }

    /// Sends one attempt upstream and reads its answer. The key that fronted it
    /// is reported back so the caller can record what happened to it.
    pub fn send_attempt(
        &self,
        method: &str,
        url: &str,
        body: &[u8],
        headers: &[(String, String)],
        key_id: &str,
    ) -> Result<UpstreamResponse, String> {
        let _ = key_id;
        let config = ureq::config::Config::builder()
            .http_status_as_error(false)
            .timeout_global(Some(CALL_TIMEOUT))
            .build();
        let agent = ureq::Agent::new_with_config(config);

        // A consumed body cannot be replayed, so every attempt sends the bytes
        // it was given rather than a drained reader; a method that carries no
        // body sends none at all.
        let method_upper = method.to_ascii_uppercase();
        let response = if matches!(method_upper.as_str(), "GET" | "HEAD" | "DELETE" | "OPTIONS") {
            let mut request = match method_upper.as_str() {
                "DELETE" => agent.delete(url),
                "OPTIONS" => agent.options(url),
                "HEAD" => agent.head(url),
                _ => agent.get(url),
            };
            for (name, value) in headers {
                request = request.header(name.as_str(), value.as_str());
            }
            request.call()
        } else {
            let mut request = match method_upper.as_str() {
                "PUT" => agent.put(url),
                "PATCH" => agent.patch(url),
                _ => agent.post(url),
            };
            for (name, value) in headers {
                request = request.header(name.as_str(), value.as_str());
            }
            request.send(body)
        }
        .map_err(|err| err.to_string())?;

        let status = response.status().as_u16();
        let headers: Vec<(String, String)> = response
            .headers()
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_str().unwrap_or("").to_string()))
            .collect();
        let mut reader = response.into_body().into_reader();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut reader, &mut bytes).map_err(|err| err.to_string())?;
        Ok(UpstreamResponse {
            status,
            headers,
            body: bytes,
        })
    }

    /// The key an agent was given, if it still has one.
    fn agent_key(&self, agent_id: &str) -> Option<String> {
        self.agent_keys
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(agent_id)
            .cloned()
    }

    /// Pins a key to an agent.
    fn set_agent_key(&self, agent_id: &str, key_id: &str) {
        self.agent_keys
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(agent_id.to_string(), key_id.to_string());
    }

    /// Hands the agent a fresh healthy key, or reports that none is available.
    fn assign_fresh_key(&self, agent_id: &str) -> Result<KeyEntry, String> {
        let entry = self
            .key_pool
            .get_healthy_key(agent_id)
            .ok_or_else(|| format!("no healthy API keys available for agent {}", agent_id))?;
        self.set_agent_key(agent_id, &entry.id);
        Ok(entry)
    }

    /// Drops an agent's pinned key and its pool assignments.
    pub fn release_agent(&self, agent_id: &str) {
        self.agent_keys
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(agent_id);
        self.key_pool.release_key_from_agent(agent_id);
        eprintln!("agent released: agent={}", agent_id);
    }

    /// What the proxy's stats endpoint reports.
    pub fn get_stats(&self) -> ProxyStats {
        let agent_count = self
            .agent_keys
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len();
        ProxyStats {
            healthy_keys: self.key_pool.get_healthy_count(),
            total_keys: self.key_pool.get_total_count(),
            agent_count,
            key_stats: self.key_pool.get_stats(),
        }
    }

    /// The key an agent would use next, for a caller that asks first.
    pub fn peek_agent_key(&self, agent_id: &str) -> Option<KeyEntry> {
        let assigned = self.agent_key(agent_id)?;
        let entry = self.key_pool.get_key_by_id(&assigned)?;
        entry.health.takes_traffic().then_some(entry)
    }
}

/// Reads the query parameters of a URL the way Go's `url.Values` does.
pub fn url_query_params(raw_url: &str) -> Result<Vec<(String, String)>, String> {
    let query = raw_url
        .split_once('?')
        .map(|(_, query)| query)
        .unwrap_or_default();
    let mut params = Vec::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (name, value) = match pair.split_once('=') {
            Some((name, value)) => (name, value),
            None => (pair, ""),
        };
        params.push((url_decode(name), url_decode(value)));
    }
    Ok(params)
}

/// Percent-decodes a query component.
fn url_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => out.push(byte),
                    Err(_) => out.extend_from_slice(&bytes[index..index + 3]),
                }
                index += 3;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Reads a `Retry-After` header as delta-seconds, bounded so a sick upstream
/// cannot bench a key forever.
pub fn feed_retry_after(header: &str) -> Duration {
    let raw = header.trim();
    if raw.is_empty() {
        return Duration::ZERO;
    }
    match raw.parse::<u64>() {
        Ok(seconds) if seconds > 0 => Duration::from_secs(seconds.min(30 * 60)),
        _ => Duration::ZERO,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keypool::{KeyConfig, KeyHealth};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::thread;

    /// A scripted upstream: each connection gets the next status in the list.
    struct ScriptedUpstream {
        statuses: Vec<u16>,
    }

    impl ScriptedUpstream {
        /// Serves one request per connection, answering with the next status.
        fn serve(self, listener: TcpListener) {
            thread::spawn(move || {
                let mut statuses = self.statuses.into_iter();
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { break };
                    let Some(status) = statuses.next() else { break };
                    let mut buffer = [0u8; 8192];
                    let _ = stream.read(&mut buffer);
                    let body = format!("{{\"status\":{}}}", status);
                    let response = format!(
                        "HTTP/1.1 {} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        status,
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(response.as_bytes());
                    let _ = stream.flush();
                }
            });
        }
    }

    fn pool_with(keys: &[(&str, &str)]) -> Arc<KeyPool> {
        Arc::new(KeyPool::new(
            &keys
                .iter()
                .map(|(id, key)| KeyConfig::new(*id, *key, "http://127.0.0.1:1"))
                .collect::<Vec<_>>(),
        ))
    }

    #[test]
    fn an_agent_without_a_healthy_key_is_told_why() {
        let pool = pool_with(&[("key-1", "key1-value")]);
        pool.report_failure("key-1", 401, "unauthorized");
        let proxy = ReverseProxy::new(Arc::clone(&pool), "http://127.0.0.1:1");
        let err = proxy
            .proxy_request("agent-1", "POST", "/v1/chat/completions", b"{}", &[])
            .expect_err("an exhausted pool fails");
        assert!(
            err.contains("no healthy API keys available for agent agent-1"),
            "{}",
            err
        );
    }

    #[test]
    fn a_successful_call_reports_the_upstreams_answer() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port is bound");
        let address = listener.local_addr().expect("an address");
        ScriptedUpstream {
            statuses: vec![200],
        }
        .serve(listener);

        let pool = pool_with(&[("key-1", "key1-value")]);
        let proxy = ReverseProxy::new(Arc::clone(&pool), format!("http://{}", address));
        let response = proxy
            .proxy_request(
                "agent-1",
                "POST",
                "/v1/chat/completions",
                br#"{"prompt":"hi"}"#,
                &[("Content-Type".to_string(), "application/json".to_string())],
            )
            .expect("the upstream answers");

        assert_eq!(response.status, 200);
        assert!(String::from_utf8_lossy(&response.body).contains("\"status\":200"));
        assert_eq!(
            pool.get_key_by_id("key-1")
                .expect("the key is listed")
                .success_count,
            1
        );
    }

    #[test]
    fn a_rate_limited_upstream_fails_over_to_the_next_key() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port is bound");
        let address = listener.local_addr().expect("an address");
        // The first key is limited, the second answers.
        ScriptedUpstream {
            statuses: vec![429, 200],
        }
        .serve(listener);

        let pool = pool_with(&[("key-1", "key1-value"), ("key-2", "key2-value")]);
        let proxy = ReverseProxy::new(Arc::clone(&pool), format!("http://{}", address));
        let response = proxy
            .proxy_request(
                "agent-1",
                "POST",
                "/v1/chat/completions",
                br#"{"prompt":"hi"}"#,
                &[],
            )
            .expect("the failover answers");

        assert_eq!(response.status, 200);
        // The limited key is benched and the answering one is the agent's now.
        assert_eq!(
            pool.get_key_by_id("key-1")
                .expect("the key is listed")
                .health,
            KeyHealth::RateLimited
        );
        assert_eq!(
            pool.get_key_by_id("key-2")
                .expect("the key is listed")
                .success_count,
            1
        );
        assert_eq!(
            proxy.peek_agent_key("agent-1").map(|key| key.id),
            Some("key-2".to_string())
        );
    }

    #[test]
    fn a_rejected_key_is_not_retried_on_another() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port is bound");
        let address = listener.local_addr().expect("an address");
        // Every key answers 401: the caller's credential is wrong, so the
        // proxy must stop rather than burn the pool.
        ScriptedUpstream {
            statuses: vec![401],
        }
        .serve(listener);

        let pool = pool_with(&[("key-1", "key1-value"), ("key-2", "key2-value")]);
        let proxy = ReverseProxy::new(Arc::clone(&pool), format!("http://{}", address));
        let err = proxy
            .proxy_request("agent-1", "POST", "/v1/chat/completions", br#"{}"#, &[])
            .expect_err("a rejected key fails the call");
        assert!(err.contains("all keys exhausted"), "{}", err);
    }

    #[test]
    fn releasing_an_agent_drops_its_key() {
        let pool = pool_with(&[("key-1", "key1-value")]);
        let proxy = ReverseProxy::new(Arc::clone(&pool), "http://127.0.0.1:1");
        proxy.set_agent_key("agent-1", "key-1");
        assert!(proxy.peek_agent_key("agent-1").is_some());
        proxy.release_agent("agent-1");
        assert!(proxy.peek_agent_key("agent-1").is_none());
        assert!(pool.get_keys_for_agent("agent-1").is_empty());
    }

    #[test]
    fn the_proxy_stats_report_the_pool_it_fronts() {
        let pool = pool_with(&[("key-1", "key1-value"), ("key-2", "key2-value")]);
        let proxy = ReverseProxy::new(Arc::clone(&pool), "http://127.0.0.1:1");
        proxy.set_agent_key("agent-1", "key-1");
        let stats = proxy.get_stats();
        assert_eq!(stats.total_keys, 2);
        assert_eq!(stats.healthy_keys, 2);
        assert_eq!(stats.agent_count, 1);
        assert_eq!(stats.key_stats.len(), 2);
    }

    #[test]
    fn a_query_url_is_read_the_way_go_reads_it() {
        assert_eq!(
            url_query_params("/v1/feed/models?agent_id=a-1&type=image").expect("parsed"),
            vec![
                ("agent_id".to_string(), "a-1".to_string()),
                ("type".to_string(), "image".to_string())
            ]
        );
        assert_eq!(
            url_query_params("/v1/feed/models?agent_id=a%2D1").expect("parsed"),
            vec![("agent_id".to_string(), "a-1".to_string())]
        );
        assert!(
            url_query_params("/v1/feed/models")
                .expect("parsed")
                .is_empty()
        );
    }

    /// Ports `TestFeedRetryAfter`.
    #[test]
    fn retry_after_is_bounded() {
        assert_eq!(feed_retry_after(""), Duration::ZERO);
        assert_eq!(feed_retry_after("12"), Duration::from_secs(12));
        assert_eq!(feed_retry_after("999999"), Duration::from_secs(30 * 60));
        assert_eq!(feed_retry_after("garbage"), Duration::ZERO);
    }

    #[test]
    fn a_connection_refusal_is_reported_as_a_failure() {
        let pool = pool_with(&[("key-1", "key1-value")]);
        // Bind and drop the listener so the port is closed.
        let address = {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a port is bound");
            let address = listener.local_addr().expect("an address");
            drop(listener);
            address
        };
        let proxy = ReverseProxy::new(Arc::clone(&pool), format!("http://{}", address));
        let err = proxy
            .proxy_request("agent-1", "POST", "/v1/chat/completions", br#"{}"#, &[])
            .expect_err("a closed port fails");
        assert!(err.contains("all keys exhausted"), "{}", err);
        // A transport error degrades the key, it does not kill it.
        assert_eq!(
            pool.get_key_by_id("key-1")
                .expect("the key is listed")
                .health,
            KeyHealth::Degraded
        );
    }
}
