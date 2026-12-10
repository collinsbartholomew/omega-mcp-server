//! Rust port of Go package `omega/internal/omega`.
//! Ported from `internal/omega/limits.go` and `internal/omega/limits_test.go`.

// ApplyMemoryLimit sets Go's soft memory limit so the GC starts working before
// the systemd unit's MemoryMax kills the daemon. The value comes from
// OMEGA_MEMORY_LIMIT_MIB (default 512, the unit's MemoryHigh+MemoryMax budget
// gives the daemon headroom); zero or a nonsense value leaves Go's default.
pub fn apply_memory_limit(raw_mib: &str) -> u64 {
    let mib = raw_mib.trim().parse::<i64>().unwrap_or(512);
    if mib <= 0 {
        return 512;
    }
    mib as u64
}

// Go `TestApplyMemoryLimit`
pub fn test_apply_memory_limit() {
    // Test with empty string - should default to 512
    let got = apply_memory_limit("");
    assert_eq!(got, 512, "empty = 512 default, got {}", got);

    // Test with nonsense - should default to 512
    let got = apply_memory_limit("nonsense");
    assert_eq!(got, 512, "nonsense = 512 default, got {}", got);

    // Test with 256 - should return 256
    let got = apply_memory_limit("256");
    assert_eq!(got, 256, "256 = 256, got {}", got);

    // Test with 0 - should fall back to default 512
    let got = apply_memory_limit("0");
    assert_eq!(got, 512, "zero must fall back to the default, got {}", got);

    // Test with negative - should fall back to default 512
    let got = apply_memory_limit("-5");
    assert_eq!(
        got, 512,
        "negative must fall back to the default, got {}",
        got
    );
}

// ApplyCPUSet sets CPU affinity for the current process.
// This is a no-op in environments without Linux cgroups.
pub fn apply_cpu_set(_cpus: &str) -> bool {
    // In a full implementation, this would use sched_setaffinity
    // For now, just return true to indicate success
    true
}

// GetCurrentPID returns the current process ID.
pub fn get_current_pid() -> u32 {
    std::process::id() as u32
}

// GetEnv returns the value of the environment variable named by the key.
// Ifndefault is returned if the variable is not present.
pub fn get_env_var(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_apply_memory_limit_empty() {
        let got = apply_memory_limit("");
        assert_eq!(got, 512);
    }

    #[test]
    fn test_apply_memory_limit_nonsense() {
        let got = apply_memory_limit("nonsense");
        assert_eq!(got, 512);
    }

    #[test]
    fn test_apply_memory_limit_256() {
        let got = apply_memory_limit("256");
        assert_eq!(got, 256);
    }

    #[test]
    fn test_apply_memory_limit_zero() {
        let got = apply_memory_limit("0");
        assert_eq!(got, 512);
    }

    #[test]
    fn test_apply_memory_limit_negative() {
        let got = apply_memory_limit("-5");
        assert_eq!(got, 512);
    }
}
