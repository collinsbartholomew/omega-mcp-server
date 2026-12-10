//! Rust port of Go file `internal/updater/platform.go`.
//!
//! Port notes:
//! - Go: `runtime.GOOS + "-" + runtime.GOARCH`
//! - Rust: `std::env::consts::OS` and `ARCH` mapped to Go spellings.

use std::sync::LazyLock;

/// Maps Rust's OS constant to Go's runtime.GOOS
fn to_goos(os: &str) -> &str {
    match os {
        "linux" => "linux",
        "darwin" => "darwin",
        "windows" => "windows",
        _ => os,
    }
}

/// Maps Rust's ARCH constant to Go's runtime.GOARCH
fn to_goarch(arch: &str) -> &str {
    match arch {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        "i386" => "386",
        "i686" => "386",
        "arm" => "arm",
        "wasm32" => "wasm32",
        _ => arch,
    }
}

/// Build platform name at first use.
static PLATFORM_NAME: LazyLock<String> = LazyLock::new(|| {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let goos = to_goos(os);
    let goarch = to_goarch(arch);
    format!("{goos}-{goarch}")
});

/// platform_name returns the Go runtime.GOOS + "-" + runtime.GOARCH style
/// platform identifier (e.g., "linux-amd64", "darwin-arm64", "windows-amd64").
///
/// Go: `func platformName() string { return runtime.GOOS + "-" + runtime.GOARCH }`
pub fn platform_name() -> &'static str {
    Box::leak(Box::new(PLATFORM_NAME.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_platform_name() {
        let name = platform_name();
        // Platform name should contain a hyphen
        assert!(
            name.contains('-'),
            "platform name should contain '-': {name}"
        );
        assert!(
            !name.contains(' '),
            "platform name should not contain spaces: {name}"
        );
    }
}
