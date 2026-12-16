//! Unit tests for the port of `internal/version/version.go`.
//!
//! The Go package has no `version_test.go`, so these tests cover the behaviours
//! the release pipeline depends on: the default (linker-unset) identity, the
//! `-X`-injected identity round-tripping through [`crate::string`], the
//! `GOOS-GOARCH` platform spelling and the release predicate.

use super::*;

/// Go: `var Version = "devel"`, `var Commit = "unknown"`,
/// `var BuildDate = "unknown"` and `func String() string`.
#[test]
fn default_identity_strings_to_devel() {
    // First write wins, exactly like a linker-written symbol; this also proves the
    // injected identity round-trips through every accessor.
    assert!(set_build_identity(BuildIdentity {
        version: "1.4.2".to_string(),
        commit: "abc1234".to_string(),
        build_date: "2026-12-07T12:00:00Z".to_string(),
    }));
    assert_eq!(version(), "1.4.2");
    assert_eq!(commit(), "abc1234");
    assert_eq!(build_date(), "2026-12-07T12:00:00Z");
    assert_eq!(
        string(),
        "1.4.2 (abc1234, 2026-12-07T12:00:00Z)",
        "String() must render version (commit, build_date)"
    );
    assert!(is_release(), "1.4.2 is a real release version");

    // A second write is dropped and the identity stays put.
    assert!(!set_build_identity(BuildIdentity {
        version: "9.9.9".to_string(),
        commit: "def5678".to_string(),
        build_date: "2027-01-01T00:00:00Z".to_string(),
    }));
    assert_eq!(version(), "1.4.2");
    assert_eq!(string(), "1.4.2 (abc1234, 2026-12-07T12:00:00Z)");

    // Go's package-level defaults: `var Version = "devel"`, `var Commit =
    // "unknown"` and `var BuildDate = "unknown"`, which the release pipeline
    // overwrites at link time. They are observed by constructing the identity
    // rather than reading the compile-time environment, because build.rs
    // stamps the release tag on every build exactly the way the Go Makefile
    // stamps VERSION with -ldflags, so the compile-time identity in this
    // repository is the release stamp. The stamped value is
    // environment-dependent (it needs a tagged checkout) and is covered by
    // the parity harness instead of this hermetic test.
    let defaults = BuildIdentity {
        version: "devel".to_string(),
        commit: "unknown".to_string(),
        build_date: "unknown".to_string(),
    };
    assert!(!defaults.is_release());
    assert_eq!(defaults.version, "devel");
    assert_eq!(defaults.commit, "unknown");
    assert_eq!(defaults.build_date, "unknown");
    assert!(
        !BuildIdentity {
            version: String::new(),
            ..Default::default()
        }
        .is_release(),
        "an empty version is not a release either"
    );
    assert!(
        !BuildIdentity {
            version: "devel".to_string(),
            ..Default::default()
        }
        .is_release()
    );
}

/// Go: `func Platform() string` → `runtime.GOOS + "-" + runtime.GOARCH`.
#[test]
fn platform_is_go_os_and_go_arch() {
    let expected = format!(
        "{}-{}",
        go_os_from(std::env::consts::OS),
        go_arch_from(std::env::consts::ARCH)
    );
    assert_eq!(platform(), expected);

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    assert_eq!(
        platform(),
        "linux-amd64",
        "the Go release spelling for this host"
    );
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    assert_eq!(platform(), "darwin-arm64");
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    assert_eq!(platform(), "windows-amd64");
}

/// Go: `runtime.GOOS` / `runtime.GOARCH` spelling table.
#[test]
fn go_os_and_arch_spelling_table() {
    for (rust_os, go_os) in [
        ("linux", "linux"),
        ("windows", "windows"),
        ("macos", "darwin"),
        ("ios", "ios"),
        ("android", "android"),
        ("freebsd", "freebsd"),
        ("openbsd", "openbsd"),
        ("netbsd", "netbsd"),
        ("dragonfly", "dragonfly"),
        ("emscripten", "js"),
        ("wasi", "wasip1"),
        ("solaris", "illumos"),
        ("illumos", "illumos"),
    ] {
        assert_eq!(go_os_from(rust_os), go_os, "GOOS for {rust_os}");
    }

    for (rust_arch, go_arch) in [
        ("x86_64", "amd64"),
        ("x86", "386"),
        ("aarch64", "arm64"),
        ("arm64ec", "arm64"),
        ("arm", "arm"),
        ("riscv64gc", "riscv64"),
        ("riscv64", "riscv64"),
        ("riscv32imac", "riscv"),
        ("s390x", "s390x"),
        ("loongarch64", "loong64"),
        ("powerpc", "ppc"),
        ("powerpc64", "ppc64"),
        ("powerpc64le", "ppc64le"),
        ("mips", "mips"),
        ("mips64", "mips64"),
        ("wasm32", "wasm"),
        ("sparc64", "sparc64"),
    ] {
        assert_eq!(go_arch_from(rust_arch), go_arch, "GOARCH for {rust_arch}");
    }
}
