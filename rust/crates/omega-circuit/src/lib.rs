//! Rust port of Go package `omega/internal/circuit` (breaker.go).
//!
//! The circuit breaker with the same three states and the same arithmetic:
//! closed counts the failure ratio over a window, any failure in half-open
//! reopens, and the counters reset on each transition. A std-only port has no
//! slog, so the transition logs are events a caller can observe rather than
//! log lines.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A snapshot of a breaker's state, the analogue of the Go stats the
/// daemon exposes for every circuit.
#[derive(Clone, Debug, Default)]
pub struct BreakerStats {
    pub name: String,
    pub state: State,
    pub failures: usize,
    pub successes: usize,
    pub total_requests: usize,
}

/// The breaker states, in the Go spelling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Normal operation, requests pass through.
    #[default]
    Closed,
    /// The circuit is open, requests fail fast.
    Open,
    /// Testing whether the service recovered.
    HalfOpen,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Closed => "closed",
            State::Open => "open",
            State::HalfOpen => "half_open",
        }
    }
}

/// The breaker configuration.
#[derive(Clone, Debug)]
pub struct Config {
    pub name: String,
    /// The number of failures before the circuit opens.
    pub max_failures: usize,
    /// The time to wait before trying half-open.
    pub reset_timeout: Duration,
    /// The requests allowed in half-open state.
    pub max_requests: usize,
    /// The failure ratio threshold (0.0 to 1.0).
    pub failure_threshold: f64,
    /// The requests required before the ratio is evaluated.
    pub min_requests: usize,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            name: "circuit".to_string(),
            max_failures: 5,
            reset_timeout: Duration::from_secs(30),
            max_requests: 3,
            failure_threshold: 0.5,
            min_requests: 10,
        }
    }
}

impl Config {
    /// The default configuration for a named circuit.
    pub fn named(name: impl Into<String>) -> Self {
        Config {
            name: name.into(),
            ..Config::default()
        }
    }
}

/// A transition the breaker made, so a host can log it the way the Go code
/// did (the Go side logged these at Info/Warn).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    HalfOpen,
    OpenedByHalfOpenFailure,
    OpenedByFailureRatio { failures: usize, total: usize },
    Closed,
}

impl Event {
    pub fn level(&self) -> &'static str {
        match self {
            Event::HalfOpen | Event::Closed => "INFO",
            Event::OpenedByHalfOpenFailure | Event::OpenedByFailureRatio { .. } => "WARN",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Event::HalfOpen => "circuit breaker half-open".to_string(),
            Event::OpenedByHalfOpenFailure => {
                "circuit breaker opened (half-open failure)".to_string()
            }
            Event::OpenedByFailureRatio { failures, total } => {
                format!("circuit breaker opened (failure ratio): failures={failures} total={total}")
            }
            Event::Closed => "circuit breaker closed".to_string(),
        }
    }
}

/// The circuit breaker.
pub struct Breaker {
    mu: Mutex<Inner>,
    config: Config,
}

struct Inner {
    state: State,
    failures: usize,
    successes: usize,
    total_requests: usize,
    next_attempt: Option<Instant>,
    events: Vec<Event>,
}

impl Breaker {
    pub fn new(config: Config) -> Self {
        Breaker {
            mu: Mutex::new(Inner {
                state: State::Closed,
                failures: 0,
                successes: 0,
                total_requests: 0,
                next_attempt: Some(Instant::now()),
                events: Vec::new(),
            }),
            config,
        }
    }

    /// Execute runs fn through the breaker, failing fast when the circuit is
    /// open. The function's own error is returned unchanged.
    pub fn execute(&self, f: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        {
            let mut inner = self
                .mu
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            // An open circuit whose timeout has passed becomes half-open, with
            // the counters reset exactly as the Go code does.
            if inner.state == State::Open
                && inner
                    .next_attempt
                    .map(|at| Instant::now() >= at)
                    .unwrap_or(false)
            {
                inner.state = State::HalfOpen;
                inner.total_requests = 0;
                inner.successes = 0;
                inner.failures = 0;
                inner.events.push(Event::HalfOpen);
            }
            if inner.state == State::Open {
                return Err(format!("circuit breaker {} is open", self.config.name));
            }
            if inner.state == State::HalfOpen && inner.total_requests >= self.config.max_requests {
                return Err(format!(
                    "circuit breaker {} is half-open (max requests reached)",
                    self.config.name
                ));
            }
            inner.total_requests += 1;
        }

        let result = f();

        let mut inner = self
            .mu
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match &result {
            Err(_) => {
                inner.failures += 1;
                if inner.state == State::HalfOpen {
                    Self::open(&mut inner, self.config.reset_timeout);
                    inner.events.push(Event::OpenedByHalfOpenFailure);
                } else if inner.total_requests >= self.config.min_requests {
                    let ratio = inner.failures as f64 / inner.total_requests as f64;
                    if ratio >= self.config.failure_threshold {
                        let (failures, total) = (inner.failures, inner.total_requests);
                        Self::open(&mut inner, self.config.reset_timeout);
                        inner
                            .events
                            .push(Event::OpenedByFailureRatio { failures, total });
                    }
                }
            }
            Ok(()) => {
                inner.successes += 1;
                if inner.state == State::HalfOpen && inner.successes >= self.config.max_requests {
                    inner.state = State::Closed;
                    inner.failures = 0;
                    inner.total_requests = 0;
                    inner.successes = 0;
                    inner.events.push(Event::Closed);
                }
            }
        }
        result
    }

    fn open(inner: &mut Inner, reset_timeout: Duration) {
        inner.state = State::Open;
        inner.next_attempt = Some(Instant::now() + reset_timeout);
    }

    /// The state right now.
    pub fn state(&self) -> State {
        self.mu
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .state
    }

    /// The transitions since the last drain, in order.
    pub fn take_events(&self) -> Vec<Event> {
        std::mem::take(
            &mut self
                .mu
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .events,
        )
    }

    /// A point-in-time snapshot of this breaker.
    pub fn stats(&self) -> BreakerStats {
        let inner = self
            .mu
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        BreakerStats {
            name: self.config.name.clone(),
            state: inner.state,
            failures: inner.failures,
            successes: inner.successes,
            total_requests: inner.total_requests,
        }
    }
}

/// A registry of named breakers, the Go `DefaultConfig`/`GetOrCreateBreaker`
/// surface: look up an existing circuit by name or create it with the default
/// configuration on first use.
pub struct Registry {
    breakers: std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<Breaker>>>,
}

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}

impl Registry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self {
            breakers: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// Returns the breaker for `name`, creating it with [`DefaultConfig`]
    /// (named after `name`) when it does not exist yet.
    pub fn get_or_create_breaker(&self, name: &str) -> std::sync::Arc<Breaker> {
        let mut breakers = self
            .breakers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(breaker) = breakers.get(name) {
            return Arc::clone(breaker);
        }
        let breaker = std::sync::Arc::new(Breaker::new(Config::named(name)));
        breakers.insert(name.to_string(), Arc::clone(&breaker));
        breaker
    }

    /// A snapshot of every registered breaker.
    pub fn get_all_stats(&self) -> Vec<BreakerStats> {
        let breakers = self
            .breakers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        breakers.values().map(|breaker| breaker.stats()).collect()
    }
}

/// The Go-spelling constructor of a breaker (`NewBreaker` in the Go source).
#[allow(non_snake_case)]
pub fn NewBreaker(config: Config) -> Breaker {
    Breaker::new(config)
}

/// The default configuration for a circuit (`DefaultConfig` in the Go
/// source).
#[allow(non_snake_case)]
pub fn DefaultConfig() -> Config {
    Config::default()
}

/// now_unix is the timestamp the daemon records next to its state.
pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn breaker(min_requests: usize, threshold: f64) -> Breaker {
        Breaker::new(Config {
            name: "test".to_string(),
            max_failures: 3,
            reset_timeout: Duration::from_millis(50),
            max_requests: 2,
            failure_threshold: threshold,
            min_requests,
        })
    }

    #[test]
    fn the_states_are_the_go_spellings() {
        assert_eq!(State::Closed.as_str(), "closed");
        assert_eq!(State::Open.as_str(), "open");
        assert_eq!(State::HalfOpen.as_str(), "half_open");
    }

    #[test]
    fn successes_keep_it_closed() {
        let b = breaker(4, 0.5);
        for _ in 0..8 {
            b.execute(|| Ok(())).expect("pass");
        }
        assert_eq!(b.state(), State::Closed);
    }

    #[test]
    fn the_failure_ratio_opens_it() {
        let b = breaker(4, 0.5);
        for _ in 0..3 {
            let _ = b.execute(|| Err("nope".to_string()));
        }
        let _ = b.execute(|| Ok(()));
        let _ = b.execute(|| Err("nope".to_string()));
        assert_eq!(b.state(), State::Open, "4 of 5 failed");
        let events = b.take_events();
        assert!(events.contains(&Event::OpenedByFailureRatio {
            failures: 4,
            total: 5
        }));
    }

    #[test]
    fn an_open_circuit_fails_fast() {
        let b = breaker(1, 0.5);
        let _ = b.execute(|| Err("nope".to_string()));
        assert_eq!(b.state(), State::Open);
        let err = b.execute(|| Ok(())).unwrap_err();
        assert!(err.contains("is open"), "{err}");
    }

    #[test]
    fn a_half_open_failure_reopens() {
        let b = breaker(1, 0.5);
        let _ = b.execute(|| Err("nope".to_string()));
        assert_eq!(b.state(), State::Open);
        std::thread::sleep(Duration::from_millis(60));
        // The first call after the timeout transitions to half-open and runs.
        let _ = b.execute(|| Err("nope".to_string()));
        assert_eq!(
            b.state(),
            State::Open,
            "a half-open failure reopens immediately"
        );
        let events = b.take_events();
        assert!(events.contains(&Event::HalfOpen));
        assert!(events.contains(&Event::OpenedByHalfOpenFailure));
    }

    #[test]
    fn half_open_successes_close_it() {
        let b = breaker(1, 0.5);
        let _ = b.execute(|| Err("nope".to_string()));
        std::thread::sleep(Duration::from_millis(60));
        let _ = b.execute(|| Ok(()));
        let _ = b.execute(|| Ok(()));
        assert_eq!(b.state(), State::Closed);
        assert!(b.take_events().contains(&Event::Closed));
    }

    #[test]
    fn now_unix_is_a_plausible_timestamp() {
        assert!(now_unix() > 1_700_000_000);
    }

    #[test]
    fn new_breaker_is_the_default_constructor() {
        let breaker = NewBreaker(Config {
            name: "one".to_string(),
            ..DefaultConfig()
        });
        assert_eq!(breaker.state(), State::Closed);
        assert_eq!(breaker.stats().failures, 0);
    }

    #[test]
    fn default_config_has_the_go_defaults() {
        let cfg = DefaultConfig();
        assert_eq!(cfg.max_failures, 5);
        assert_eq!(cfg.max_requests, 3);
        assert_eq!(cfg.failure_threshold, 0.5);
        assert_eq!(cfg.min_requests, 10);
    }

    #[test]
    fn registry_creates_and_reuses_breakers() {
        let registry = Registry::new();
        let first = registry.get_or_create_breaker("alpha");
        let second = registry.get_or_create_breaker("alpha");
        let third = registry.get_or_create_breaker("beta");
        assert!(std::sync::Arc::ptr_eq(&first, &second));
        assert!(!std::sync::Arc::ptr_eq(&first, &third));

        let _ = first.execute(|| Err("nope".to_string()));
        let stats = registry.get_all_stats();
        let by_name: std::collections::BTreeMap<String, BreakerStats> =
            stats.into_iter().map(|s| (s.name.clone(), s)).collect();
        assert_eq!(by_name.get("alpha").unwrap().failures, 1);
        assert_eq!(by_name.get("beta").unwrap().failures, 0);
        assert_eq!(by_name.get("alpha").unwrap().state, State::Closed);
    }
}
