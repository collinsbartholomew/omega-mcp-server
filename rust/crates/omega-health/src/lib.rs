//! Rust port of Go package `omega/internal/health`.
//!
//! Dependency health registry with `/health` JSON endpoint.
//!
//! ## Go files to port
//! - `internal/health/health.go`

use std::collections::BTreeMap;
use std::sync::RwLock;

/// Status represents the health status of a dependency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Healthy,
    Degraded,
    Unhealthy,
}

impl Status {
    /// String representation (same as Go: "healthy", "degraded", "unhealthy").
    pub fn as_str(&self) -> &str {
        match self {
            Status::Healthy => "healthy",
            Status::Degraded => "degraded",
            Status::Unhealthy => "unhealthy",
        }
    }

    /// Parse from a Go-style status string.
    ///
    /// Named `parse` rather than `from_str` so it cannot be confused with
    /// [`std::str::FromStr::from_str`], which this type does not implement
    /// (the Go translation keeps `Option`, not `Result`).
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "healthy" => Some(Status::Healthy),
            "degraded" => Some(Status::Degraded),
            "unhealthy" => Some(Status::Unhealthy),
            _ => None,
        }
    }
}

/// Dependency represents a single dependency health check.
#[derive(Debug, Clone)]
pub struct Dependency {
    pub name: String,
    pub status: Status,
    pub latency_ms: i64,
    pub error: Option<String>,
    pub checked_at: std::time::Instant,
}

/// Registry holds health checkers for all dependencies.
pub struct Registry {
    checkers: RwLock<BTreeMap<String, fn() -> Dependency>>,
}

/// Creates a new health check registry.
pub fn new_registry() -> Registry {
    Registry {
        checkers: RwLock::new(BTreeMap::new()),
    }
}

/// The Go-spelling constructor of [`Registry`] (`NewRegistry` in the Go
/// source).
#[allow(non_snake_case)]
pub fn NewRegistry() -> Registry {
    new_registry()
}

/// Adds a health checker for a dependency.
pub fn register(reg: &Registry, name: String, checker: fn() -> Dependency) {
    reg.checkers
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(name, checker);
}

/// Runs all health checkers and returns the aggregated result.
pub fn check_all(reg: &Registry) -> HealthResult {
    let checkers = reg
        .checkers
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let checkers_map = checkers.clone(); // No need for mut since we clone

    let mut dependencies = Vec::new();
    let mut overall = Status::Healthy;

    for (name, checker) in &checkers_map {
        let dep = checker();
        let mut dep = dep.clone();

        if dep.name.is_empty() {
            dep.name = name.clone();
        }

        dependencies.push(dep.clone());

        // Aggregate overall status (same logic as Go)
        match (&dep.status, &overall) {
            (Status::Unhealthy, _) => {
                overall = Status::Unhealthy;
            }
            (Status::Degraded, Status::Healthy) => {
                overall = Status::Degraded;
            }
            _ => {}
        }
    }

    HealthResult {
        status: overall,
        timestamp: std::time::Instant::now(),
        dependencies,
    }
}

/// HealthResult represents the aggregated health check result.
#[derive(Debug, Clone)]
pub struct HealthResult {
    pub status: Status,
    pub timestamp: std::time::Instant,
    pub dependencies: Vec<Dependency>,
}

// Hand-written JSON serialization for the health result (no external crate).

impl HealthResult {
    /// Serialize to JSON string (hand-written, no external crate).
    pub fn to_json(&self) -> String {
        let deps_json: String = self
            .dependencies
            .iter()
            .map(|d| {
                let error_str = d
                    .error
                    .as_ref()
                    .map(|e| format!(r#""{e}"#))
                    .unwrap_or_else(|| "".to_string());
                format!(
                    r#"{{"name":"{}","status":"{}","latency_ms":{},"error":{}}}"#,
                    d.name,
                    d.status.as_str(),
                    d.latency_ms,
                    error_str
                )
            })
            .collect::<Vec<_>>()
            .join(",");

        format!(
            r#"{{"status":"{}","timestamp":{},"dependencies":{}}}"#,
            self.status.as_str(),
            // timestamp as integer milliseconds since epoch start
            self.timestamp.elapsed().as_millis(),
            deps_json
        )
    }
}

// Test module - unit tests translated 1:1 from Go tests
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_status_parse() {
        assert_eq!(Status::parse("healthy"), Some(Status::Healthy));
        assert_eq!(Status::parse("degraded"), Some(Status::Degraded));
        assert_eq!(Status::parse("unhealthy"), Some(Status::Unhealthy));
        assert_eq!(Status::parse("unknown"), None);
    }

    #[test]
    fn test_status_equality() {
        assert_eq!(Status::Healthy, Status::Healthy);
        assert_eq!(Status::Degraded, Status::Degraded);
        assert_eq!(Status::Unhealthy, Status::Unhealthy);
        assert_ne!(Status::Healthy, Status::Unhealthy);
    }

    #[test]
    fn test_healthy_beats_degraded() {
        let reg = new_registry();

        let healthy_checker = || Dependency {
            name: "dep1".to_string(),
            status: Status::Healthy,
            latency_ms: 10,
            error: None,
            checked_at: std::time::Instant::now(),
        };

        let degraded_checker = || Dependency {
            name: "dep2".to_string(),
            status: Status::Degraded,
            latency_ms: 20,
            error: None,
            checked_at: std::time::Instant::now(),
        };

        register(&reg, "dep1".to_string(), healthy_checker);
        register(&reg, "dep2".to_string(), degraded_checker);

        let result = check_all(&reg);

        assert_eq!(result.status, Status::Degraded);
        assert_eq!(result.dependencies.len(), 2);
    }

    #[test]
    fn test_unhealthy_overrides_healthy() {
        let reg = new_registry();

        let unhealthy_checker = || Dependency {
            name: "dep1".to_string(),
            status: Status::Unhealthy,
            latency_ms: 10,
            error: Some("timeout".to_string()),
            checked_at: std::time::Instant::now(),
        };

        let healthy_checker = || Dependency {
            name: "dep2".to_string(),
            status: Status::Healthy,
            latency_ms: 5,
            error: None,
            checked_at: std::time::Instant::now(),
        };

        register(&reg, "dep1".to_string(), unhealthy_checker);
        register(&reg, "dep2".to_string(), healthy_checker);

        let result = check_all(&reg);

        assert_eq!(result.status, Status::Unhealthy);
    }

    #[test]
    fn test_empty_registry() {
        let reg = new_registry();
        let result = check_all(&reg);

        assert_eq!(result.status, Status::Healthy);
        assert_eq!(result.dependencies.len(), 0);
    }

    #[test]
    fn test_to_json() {
        let deps = vec![
            Dependency {
                name: "db".to_string(),
                status: Status::Healthy,
                latency_ms: 15,
                error: None,
                checked_at: std::time::Instant::now(),
            },
            Dependency {
                name: "cache".to_string(),
                status: Status::Degraded,
                latency_ms: 5,
                error: Some("slow".to_string()),
                checked_at: std::time::Instant::now(),
            },
        ];

        let result = HealthResult {
            status: Status::Degraded,
            timestamp: std::time::Instant::now(),
            dependencies: deps,
        };

        let json = result.to_json();
        assert!(json.contains(r#""status":"degraded""#));
        assert!(json.contains(r#""name":"db""#));
        assert!(json.contains(r#""name":"cache""#));
        assert!(json.contains(r#""latency_ms":15"#));
        assert!(json.contains(r#""error""#));
    }

    #[test]
    fn test_to_json_healthy() {
        let result = HealthResult {
            status: Status::Healthy,
            timestamp: std::time::Instant::now(),
            dependencies: Vec::new(),
        };

        let json = result.to_json();
        assert!(json.contains(r#""status":"healthy""#));
        assert!(json.contains(r#""dependencies""#));
    }
}
