//! Build-time stamp for the release identity.
//!
//! The port stamps the release with the TAG the release pipeline cut, not
//! with `git describe --tags` output such as `v1.4.0-70-g4d8b559`: the Go
//! binary is built from the tag itself, and rust/parity-check.sh compares the
//! two binaries byte for byte, so a commit-suffixed version would fail the
//! gate. A repository without tags falls back to the crate version; a
//! repository without git falls back to the same crate version, so the build
//! never fails over a missing git binary.

use std::env;
use std::process::Command;

fn run(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    // The release pipeline stamps the tag the release was cut from, never a
    // commit-distance suffix; stripping one leading 'v' matches Go's
    // 1.4.0 release version.
    let version = run("git", &["describe", "--tags", "--abbrev=0"])
        .map(|v| v.strip_prefix('v').map(str::to_string).unwrap_or(v))
        .or_else(|| env::var("CARGO_PKG_VERSION").ok())
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=OMEGA_VERSION={version}");

    let commit =
        run("git", &["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=OMEGA_COMMIT={commit}");

    let build_date =
        run("date", &["-u", "+%Y-%m-%dT%H:%M:%SZ"]).unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=OMEGA_BUILD_DATE={build_date}");
}
