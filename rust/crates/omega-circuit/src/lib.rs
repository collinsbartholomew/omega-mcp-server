//! Rust port of Go package `omega/internal/circuit` (breaker.go).
//!
//! The circuit breaker with the same three states and the same arithmetic:
//! closed counts the failure ratio over a window, any failure in half-open
//! reopens, and the counters reset on each transition. A std-only port has no
//! slog, so the transition logs are events a caller can observe rather than
//! log lines.

use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The breaker states, in the Go spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Normal operation, requests pass through.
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
            let mut inner = self.mu.lock().unwrap();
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

        let mut inner = self.mu.lock().unwrap();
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
        self.mu.lock().unwrap().state
    }

    /// The transitions since the last drain, in order.
    pub fn take_events(&self) -> Vec<Event> {
        std::mem::take(&mut self.mu.lock().unwrap().events)
    }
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
}
