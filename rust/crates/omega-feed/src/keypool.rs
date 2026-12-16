//! Rust port of `omega/internal/feed/keypool.go`.
//!
//! The key pool holds the provider keys the feed serves: their health, the
//! rate-limit cooldowns, and the round-robin selection that spreads the load.
//! Every key carries its own lock, as in Go, so a report on one key never
//! blocks a selection over the others.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime};

/// What a key's last answers say about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyHealth {
    Healthy,
    Degraded,
    RateLimited,
    AuthFailed,
    Dead,
}

impl KeyHealth {
    /// The spelling the JSON endpoints report.
    pub fn as_str(self) -> &'static str {
        match self {
            KeyHealth::Healthy => "healthy",
            KeyHealth::Degraded => "degraded",
            KeyHealth::RateLimited => "rate_limited",
            KeyHealth::AuthFailed => "auth_failed",
            KeyHealth::Dead => "dead",
        }
    }

    /// True when the key still takes traffic: healthy and degraded keys do,
    /// everything else does not.
    pub fn takes_traffic(self) -> bool {
        matches!(self, KeyHealth::Healthy | KeyHealth::Degraded)
    }
}

impl std::fmt::Display for KeyHealth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One key in the pool. The secret is never serialised.
#[derive(Clone, Debug)]
pub struct KeyEntry {
    pub id: String,
    pub key: String,
    pub health: KeyHealth,
    pub base_url: String,
    pub failure_count: i32,
    pub success_count: i32,
    /// When a rate limit lifts. A zero value means "not rate limited".
    pub rate_limit_until: Option<SystemTime>,
    pub last_used_at: Option<SystemTime>,
    pub last_error: String,
    /// The agents this key is assigned to, and when each was assigned.
    pub agent_assignments: HashMap<String, SystemTime>,
}

/// The pool's map, its insert order and its rotation counters.
#[derive(Default)]
struct PoolInner {
    keys: HashMap<String, Arc<Mutex<KeyEntry>>>,
    order: Vec<String>,
    round_robin_index: usize,
    cooldown: Duration,
    max_failures: i32,
}

/// The default cooldown a rate-limited key sits out.
const DEFAULT_COOLDOWN: Duration = Duration::from_secs(5 * 60);

/// The default number of failures before a key is marked dead.
const DEFAULT_MAX_FAILURES: i32 = 3;

/// The pool of provider keys the feed hands out.
#[derive(Default)]
pub struct KeyPool {
    inner: RwLock<PoolInner>,
}

/// A key as the pool is built.
#[derive(Clone, Debug)]
pub struct KeyConfig {
    pub id: String,
    pub key: String,
    pub base_url: String,
}

impl KeyConfig {
    pub fn new(id: impl Into<String>, key: impl Into<String>, base_url: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            key: key.into(),
            base_url: base_url.into(),
        }
    }
}

impl KeyPool {
    /// A pool over the given keys, every one healthy to begin with.
    pub fn new(keys: &[KeyConfig]) -> Self {
        let mut inner = PoolInner {
            cooldown: DEFAULT_COOLDOWN,
            max_failures: DEFAULT_MAX_FAILURES,
            ..Default::default()
        };
        for config in keys {
            inner.keys.insert(
                config.id.clone(),
                Arc::new(Mutex::new(KeyEntry {
                    id: config.id.clone(),
                    key: config.key.clone(),
                    health: KeyHealth::Healthy,
                    base_url: config.base_url.clone(),
                    failure_count: 0,
                    success_count: 0,
                    rate_limit_until: None,
                    last_used_at: None,
                    last_error: String::new(),
                    agent_assignments: HashMap::new(),
                })),
            );
            inner.order.push(config.id.clone());
        }
        Self {
            inner: RwLock::new(inner),
        }
    }

    /// The entry with the given id, keyed under its own lock.
    fn entry(&self, key_id: &str) -> Option<Arc<Mutex<KeyEntry>>> {
        self.inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .keys
            .get(key_id)
            .cloned()
    }

    /// Every entry, in insert order.
    fn entries(&self) -> Vec<Arc<Mutex<KeyEntry>>> {
        let inner = self
            .inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner
            .order
            .iter()
            .filter_map(|id| inner.keys.get(id).cloned())
            .collect()
    }

    /// Hands a healthy key to an agent, round-robin across the healthy ones.
    ///
    /// A rate-limited key whose cooldown has passed is recovered first, so the
    /// next selection sees it. Returns `None` when no key takes traffic.
    pub fn get_healthy_key(&self, agent_id: &str) -> Option<KeyEntry> {
        let now = SystemTime::now();

        // Recover the keys whose cooldown has passed.
        for entry in self.entries() {
            let mut entry = entry
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let recovered = entry.health == KeyHealth::RateLimited
                && entry.rate_limit_until.is_some_and(|until| now >= until);
            if recovered {
                entry.health = KeyHealth::Healthy;
                entry.failure_count = 0;
                eprintln!("key recovered from rate limit: key={}", entry.id);
            }
        }

        let healthy: Vec<Arc<Mutex<KeyEntry>>> = self
            .entries()
            .into_iter()
            .filter(|entry| {
                entry
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .health
                    .takes_traffic()
            })
            .collect();

        if healthy.is_empty() {
            // A "no keys" answer that does not say which key is in which
            // state, and for a rate-limited key until when, leaves an
            // operator unable to tell a pool to wait out from a pool whose
            // keys must be rotated.
            let states: Vec<String> = self
                .entries()
                .into_iter()
                .map(|entry| {
                    let entry = entry
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    match (entry.health, entry.rate_limit_until) {
                        (KeyHealth::RateLimited, Some(until)) => {
                            let left = until
                                .duration_since(now)
                                .map(|waited| waited.as_secs())
                                .unwrap_or(0);
                            format!("{} (rate_limited, {left}s left)", entry.id)
                        }
                        (health, _) => format!("{} ({})", entry.id, health.as_str()),
                    }
                })
                .collect();
            if states.is_empty() {
                eprintln!("no healthy keys available in pool: the pool holds no keys");
            } else {
                eprintln!("no healthy keys available in pool: {}", states.join(", "));
            }
            return None;
        }

        let selected = {
            let mut inner = self
                .inner
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let start = inner.round_robin_index % healthy.len();
            let selected = healthy[start].clone();
            inner.round_robin_index = (inner.round_robin_index + 1) % healthy.len();
            selected
        };

        let mut entry = selected
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        entry.last_used_at = Some(now);
        if !agent_id.is_empty() {
            entry
                .agent_assignments
                .insert(agent_id.to_string(), SystemTime::now());
        }
        Some(entry.clone())
    }

    /// The key with the given id, whether or not it is healthy.
    pub fn get_key_by_id(&self, key_id: &str) -> Option<KeyEntry> {
        self.entry(key_id).map(|entry| {
            entry
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone()
        })
    }

    /// Records a successful call: the failure count resets and a degraded key
    /// recovers.
    pub fn report_success(&self, key_id: &str) {
        let Some(entry) = self.entry(key_id) else {
            return;
        };
        let mut entry = entry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        entry.failure_count = 0;
        if entry.health == KeyHealth::Degraded {
            entry.health = KeyHealth::Healthy;
            eprintln!("key recovered to healthy: key={}", entry.id);
        }
        entry.success_count += 1;
    }

    /// Records a failed call and moves the key's health accordingly.
    ///
    /// A status of zero is a transport error: it may degrade the key but must
    /// never take it out of rotation permanently.
    pub fn report_failure(&self, key_id: &str, status_code: u16, detail: &str) {
        let Some(entry) = self.entry(key_id) else {
            return;
        };
        let max_failures = self
            .inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .max_failures;
        let cooldown = self
            .inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .cooldown;
        let mut entry = entry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        entry.failure_count += 1;
        entry.last_error = format!("HTTP {}: {}", status_code, detail);

        match status_code {
            401 | 403 => {
                entry.health = KeyHealth::AuthFailed;
                eprintln!("key auth failed: key={} status={}", entry.id, status_code);
            }
            429 => {
                entry.health = KeyHealth::RateLimited;
                entry.rate_limit_until = Some(SystemTime::now() + cooldown);
                eprintln!("key rate limited: key={} cooldown={:?}", entry.id, cooldown);
            }
            0 => {
                // A transport error says nothing about the key itself.
                if entry.health != KeyHealth::Degraded {
                    entry.health = KeyHealth::Degraded;
                }
            }
            code if code >= 500 => {
                if entry.failure_count >= max_failures {
                    entry.health = KeyHealth::Dead;
                    eprintln!(
                        "key marked dead after repeated server errors: key={} failures={}",
                        entry.id, entry.failure_count
                    );
                } else {
                    entry.health = KeyHealth::Degraded;
                    eprintln!(
                        "key degraded: key={} failures={}",
                        entry.id, entry.failure_count
                    );
                }
            }
            _ => {
                if entry.failure_count >= max_failures {
                    entry.health = KeyHealth::Dead;
                    eprintln!(
                        "key marked dead after repeated failures: key={} failures={}",
                        entry.id, entry.failure_count
                    );
                } else {
                    entry.health = KeyHealth::Degraded;
                }
            }
        }
    }

    /// Records a rate limit with the retry delay the upstream asked for.
    pub fn report_rate_limited(&self, key_id: &str, retry_after: Duration) {
        let Some(entry) = self.entry(key_id) else {
            return;
        };
        let mut entry = entry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        entry.health = KeyHealth::RateLimited;
        entry.rate_limit_until = Some(SystemTime::now() + retry_after);
        entry.failure_count += 1;
        eprintln!(
            "key rate limited (retry-after): key={} retry_after={:?}",
            entry.id, retry_after
        );
    }

    /// The pool's keys in insert order, for the stats endpoints.
    pub fn get_stats(&self) -> Vec<KeyStats> {
        self.entries()
            .iter()
            .map(|entry| {
                let entry = entry
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                KeyStats {
                    id: entry.id.clone(),
                    health: entry.health,
                    failure_count: entry.failure_count,
                    success_count: entry.success_count,
                    last_used_at: entry.last_used_at,
                    last_error: entry.last_error.clone(),
                    rate_limit_until: entry.rate_limit_until,
                    agent_count: entry.agent_assignments.len(),
                }
            })
            .collect()
    }

    /// How many keys still take traffic.
    pub fn get_healthy_count(&self) -> usize {
        self.entries()
            .iter()
            .filter(|entry| {
                entry
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .health
                    .takes_traffic()
            })
            .count()
    }

    /// How many keys the pool holds.
    pub fn get_total_count(&self) -> usize {
        self.inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .order
            .len()
    }

    /// Forces a key back to healthy: the operator's escape hatch.
    pub fn force_recover_key(&self, key_id: &str) -> bool {
        let Some(entry) = self.entry(key_id) else {
            return false;
        };
        let mut entry = entry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        entry.health = KeyHealth::Healthy;
        entry.failure_count = 0;
        entry.rate_limit_until = None;
        entry.last_error = String::new();
        eprintln!("key force-recovered: key={}", entry.id);
        true
    }

    /// Assigns a key to an agent for its exclusive use.
    pub fn assign_key_to_agent(&self, key_id: &str, agent_id: &str) -> Result<(), String> {
        let Some(entry) = self.entry(key_id) else {
            return Err(format!("key {} not found in pool", key_id));
        };
        let mut entry = entry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let now = SystemTime::now();
        entry.last_used_at = Some(now);
        entry.agent_assignments.insert(agent_id.to_string(), now);
        eprintln!("key assigned to agent: key={} agent={}", key_id, agent_id);
        Ok(())
    }

    /// Drops an agent's assignments from every key.
    pub fn release_key_from_agent(&self, agent_id: &str) {
        for entry in self.entries() {
            let mut entry = entry
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            entry.agent_assignments.remove(agent_id);
        }
    }

    /// The keys assigned to an agent, in insert order.
    pub fn get_keys_for_agent(&self, agent_id: &str) -> Vec<KeyEntry> {
        self.entries()
            .iter()
            .map(|entry| {
                entry
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .clone()
            })
            .filter(|entry| entry.agent_assignments.contains_key(agent_id))
            .collect()
    }

    /// Drops every agent assignment older than `max_age`.
    pub fn cleanup_old_assignments(&self, max_age: Duration) {
        let cutoff = SystemTime::now() - max_age;
        for entry in self.entries() {
            let mut entry = entry
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            entry
                .agent_assignments
                .retain(|_, assigned_at| *assigned_at >= cutoff);
        }
    }

    /// Sets the cooldown a rate-limited key sits out.
    pub fn set_cooldown_duration(&self, cooldown: Duration) {
        self.inner
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .cooldown = cooldown;
    }

    /// Sets the number of failures before a key is marked dead.
    pub fn set_max_failures(&self, max_failures: i32) {
        self.inner
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .max_failures = max_failures;
    }
}

/// What the stats endpoints report about one key.
#[derive(Clone, Debug)]
pub struct KeyStats {
    pub id: String,
    pub health: KeyHealth,
    pub failure_count: i32,
    pub success_count: i32,
    pub last_used_at: Option<SystemTime>,
    pub last_error: String,
    pub rate_limit_until: Option<SystemTime>,
    pub agent_count: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool() -> KeyPool {
        KeyPool::new(&[
            KeyConfig::new("key-1", "key1-value", "https://api.example.com"),
            KeyConfig::new("key-2", "key2-value", "https://api.example.com"),
            KeyConfig::new("key-3", "key3-value", "https://api.example.com"),
        ])
    }

    /// Ports `TestKeyPoolHealthyKeySelection`: the keys come back in order and
    /// then wrap around.
    #[test]
    fn healthy_keys_are_selected_round_robin() {
        let pool = pool();
        let ids: Vec<String> = (0..4)
            .map(|agent| {
                pool.get_healthy_key(&format!("agent-{}", agent))
                    .expect("a healthy key")
                    .id
            })
            .collect();
        assert_eq!(
            ids,
            vec!["key-1", "key-2", "key-3", "key-1"],
            "round robin wraps around"
        );
    }

    /// Ports `TestKeyPoolFailureMarksKeyDead`.
    #[test]
    fn repeated_failures_mark_a_key_dead() {
        let pool = KeyPool::new(&[KeyConfig::new(
            "key-1",
            "key1-value",
            "https://api.example.com",
        )]);
        pool.set_max_failures(3);
        for _ in 0..3 {
            pool.report_failure("key-1", 500, "server error");
        }
        let entry = pool
            .get_key_by_id("key-1")
            .expect("the key is still listed");
        assert_eq!(entry.health, KeyHealth::Dead, "{:?}", entry.health);
        assert!(
            pool.get_healthy_key("agent-1").is_none(),
            "a dead pool hands out nothing"
        );
    }

    /// Ports `TestKeyPoolRateLimitCooldown`.
    #[test]
    fn a_rate_limited_key_recovers_after_its_cooldown() {
        let pool = KeyPool::new(&[KeyConfig::new(
            "key-1",
            "key1-value",
            "https://api.example.com",
        )]);
        pool.set_cooldown_duration(Duration::from_millis(50));
        pool.report_rate_limited("key-1", Duration::from_millis(50));

        assert!(
            pool.get_healthy_key("agent-1").is_none(),
            "the key sits out its cooldown"
        );

        std::thread::sleep(Duration::from_millis(100));
        assert!(
            pool.get_healthy_key("agent-1").is_some(),
            "the key is healthy again afterwards"
        );
    }

    #[test]
    fn an_auth_failure_takes_the_key_out_of_rotation() {
        let pool = pool();
        pool.report_failure("key-1", 401, "unauthorized");
        let entry = pool.get_key_by_id("key-1").expect("the key is listed");
        assert_eq!(entry.health, KeyHealth::AuthFailed);
        assert!(
            entry.last_error.contains("HTTP 401"),
            "{}",
            entry.last_error
        );
    }

    /// The revocation scenario, end to end: a key that has been serving
    /// traffic is revoked provider-side, so the next request on it is
    /// refused. The refusal must take the key OUT of rotation — not kill
    /// the pool, not degrade the key into still serving — while every
    /// other key keeps carrying traffic. Then, when the operator reissues
    /// the credential, the key is back. This is the shape Novita, Sarvam,
    /// Scaleway and OVH present (an auth failure is `403`, not `401`), and
    /// the shape every provider presents when a key is deleted mid-flight:
    /// the pool must neither keep offering a dead credential nor panic the
    /// whole pool over one revoked key.
    #[test]
    fn a_key_revoked_mid_flight_leaves_rotation_and_returns_when_reissued() {
        let pool = pool();
        // The key has been serving: it is healthy and selectable.
        assert!(pool.get_healthy_key("agent-1").is_some());

        // The provider revokes it: the in-flight request is refused. The
        // refusal status is the one these providers use for auth failure.
        pool.report_failure("key-1", 403, "API Key not provided");
        assert_eq!(
            pool.get_key_by_id("key-1")
                .expect("the key is listed")
                .health,
            KeyHealth::AuthFailed,
            "a revoked key is an auth failure, not a transient one"
        );

        // The revoked key is never offered again, and the survivors keep
        // carrying traffic: the pool is not dead over one revoked key.
        for round in 0..6 {
            let picked = pool
                .get_healthy_key(&format!("agent-{}", round))
                .expect("the surviving keys still serve");
            assert_ne!(
                picked.id, "key-1",
                "a revoked key was offered to traffic again"
            );
        }
        assert_eq!(
            pool.get_key_by_id("key-2").expect("listed").health,
            KeyHealth::Healthy,
            "one revoked key must not drag a healthy one down"
        );

        // The operator reissues the credential: the key is healthy again
        // and selectable once more.
        assert!(pool.force_recover_key("key-1"));
        assert_eq!(
            pool.get_key_by_id("key-1")
                .expect("the key is listed")
                .health,
            KeyHealth::Healthy,
            "a reissued key is back in rotation"
        );
        // One full round of the rotation offers the reissued key: with
        // three healthy keys, three selections visit every position.
        let offered: Vec<String> = (0..3)
            .filter_map(|_| pool.get_healthy_key("agent-after-reissue").map(|k| k.id))
            .collect();
        assert!(
            offered.contains(&"key-1".to_string()),
            "the reissued key must be offered within one round of the rotation: {offered:?}"
        );
    }

    #[test]
    fn a_transport_error_degrades_but_never_kills_a_key() {
        let pool = pool();
        for _ in 0..10 {
            pool.report_failure("key-1", 0, "connection reset");
        }
        let entry = pool.get_key_by_id("key-1").expect("the key is listed");
        assert_eq!(entry.health, KeyHealth::Degraded);
    }

    #[test]
    fn a_success_heals_a_degraded_key_and_counts_up() {
        let pool = pool();
        pool.report_failure("key-1", 503, "unavailable");
        assert_eq!(
            pool.get_key_by_id("key-1")
                .expect("the key is listed")
                .health,
            KeyHealth::Degraded
        );
        pool.report_success("key-1");
        let entry = pool.get_key_by_id("key-1").expect("the key is listed");
        assert_eq!(entry.health, KeyHealth::Healthy);
        assert_eq!(entry.success_count, 1);
        assert_eq!(entry.failure_count, 0);
    }

    #[test]
    fn a_force_recovered_key_answers_true_once() {
        let pool = pool();
        pool.report_failure("key-1", 401, "unauthorized");
        assert!(pool.force_recover_key("key-1"));
        assert_eq!(
            pool.get_key_by_id("key-1")
                .expect("the key is listed")
                .health,
            KeyHealth::Healthy
        );
        assert!(!pool.force_recover_key("key-nope"), "an unknown key fails");
    }

    #[test]
    fn assignments_follow_the_agent_that_was_given_them() {
        let pool = pool();
        pool.assign_key_to_agent("key-1", "agent-1")
            .expect("assigned");
        pool.assign_key_to_agent("key-2", "agent-1")
            .expect("assigned");
        assert_eq!(pool.get_keys_for_agent("agent-1").len(), 2);
        pool.release_key_from_agent("agent-1");
        assert!(pool.get_keys_for_agent("agent-1").is_empty());
        assert!(
            pool.assign_key_to_agent("key-nope", "agent-1").is_err(),
            "an unknown key is an error"
        );
    }

    #[test]
    fn stale_assignments_are_cleaned_up() {
        let pool = pool();
        pool.assign_key_to_agent("key-1", "agent-1")
            .expect("assigned");
        assert_eq!(pool.get_keys_for_agent("agent-1").len(), 1);
        std::thread::sleep(Duration::from_millis(10));
        // A max age shorter than the assignment's age drops it.
        pool.cleanup_old_assignments(Duration::from_millis(1));
        assert!(
            pool.get_keys_for_agent("agent-1").is_empty(),
            "an assignment from before the cutoff is dropped"
        );

        // A max age longer than the assignment's age keeps it.
        pool.assign_key_to_agent("key-1", "agent-1")
            .expect("assigned");
        pool.cleanup_old_assignments(Duration::from_secs(60));
        assert_eq!(pool.get_keys_for_agent("agent-1").len(), 1);
    }

    #[test]
    fn stats_report_the_pool_in_insert_order() {
        let pool = pool();
        pool.report_success("key-2");
        let stats = pool.get_stats();
        assert_eq!(stats.len(), 3);
        assert_eq!(stats[0].id, "key-1");
        assert_eq!(stats[1].id, "key-2");
        assert_eq!(stats[1].success_count, 1);
        assert_eq!(pool.get_healthy_count(), 3);
        assert_eq!(pool.get_total_count(), 3);
    }

    #[test]
    fn an_unknown_key_is_invisible_to_the_pool() {
        let pool = pool();
        assert!(pool.get_key_by_id("key-nope").is_none());
        // Reporting on a key that is not there changes nothing.
        pool.report_success("key-nope");
        pool.report_failure("key-nope", 500, "boom");
        pool.report_rate_limited("key-nope", Duration::from_secs(1));
        assert_eq!(pool.get_stats().len(), 3);
    }
}
