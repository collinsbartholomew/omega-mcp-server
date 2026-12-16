//! Rust port of `omega/internal/omega/limits.go` — the cross-binary runtime
//! guard every entry point (`cmd/auto-services`, `cmd/media-mcp`) calls at
//! startup with `OMEGA_MEMORY_LIMIT_MIB`.
//!
//! Go's `debug.SetMemoryLimit` sets the GC soft limit. Rust's std has no
//! equivalent knob, so the parsed limit is published through
//! [`memory_limit_bytes`] for the process's allocator/entry point to honour;
//! the observable contract — "zero or garbage leaves the 512 MiB default" —
//! is preserved exactly.

use std::sync::atomic::{AtomicI64, Ordering};

/// The default soft memory limit in MiB (the systemd unit's
/// `MemoryHigh`+`MemoryMax` budget gives the daemon headroom).
pub const DEFAULT_MEMORY_LIMIT_MIB: i64 = 512;

/// The last value passed to [`apply_memory_limit`], in bytes (Go's
/// `debug.SetMemoryLimit` argument).
static MEMORY_LIMIT_BYTES: AtomicI64 = AtomicI64::new(0);

/// Sets the soft memory limit from `OMEGA_MEMORY_LIMIT_MIB` and returns the
/// effective limit in MiB. Zero or a nonsense value leaves the 512 default.
///
/// Port of `ApplyMemoryLimit(rawMiB string) int`.
pub fn apply_memory_limit(raw_mib: &str) -> i64 {
    let trimmed = raw_mib.trim();
    let mib = match trimmed.parse::<i64>() {
        Ok(v) if v > 0 => v,
        _ => DEFAULT_MEMORY_LIMIT_MIB,
    };
    // Go: total := int64(mib) << 20 (wraps on overflow); Rust must wrap too.
    let total = mib.wrapping_shl(20);
    if total <= 0 {
        return 0;
    }
    MEMORY_LIMIT_BYTES.store(total, Ordering::Relaxed);
    mib
}

/// The Go-spelling alias of [`apply_memory_limit`] (`ApplyMemoryLimit` in
/// the Go source).
#[allow(non_snake_case)]
pub fn ApplyMemoryLimit(raw_mib: &str) -> i64 {
    apply_memory_limit(raw_mib)
}

/// The byte limit most recently applied by [`apply_memory_limit`] (0 until the
/// first call). This is the value Go handed to `debug.SetMemoryLimit`.
pub fn memory_limit_bytes() -> i64 {
    MEMORY_LIMIT_BYTES.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    // 1:1 translation of `omega/internal/omega/limits_test.go`
    // (TestApplyMemoryLimit).
    #[test]
    fn test_apply_memory_limit() {
        assert_eq!(apply_memory_limit(""), 512, "empty = 512 default");
        assert_eq!(apply_memory_limit("nonsense"), 512, "nonsense = 512 default");
        assert_eq!(apply_memory_limit("256"), 256, "256 = 256");
        assert_eq!(apply_memory_limit("0"), 512, "zero falls back to the default");
        assert_eq!(apply_memory_limit("-5"), 512, "negative falls back to the default");
    }

    #[test]
    fn applied_limit_is_published_in_bytes() {
        assert_eq!(apply_memory_limit("256"), 256);
        assert_eq!(memory_limit_bytes(), 256i64 << 20);
    }
}
