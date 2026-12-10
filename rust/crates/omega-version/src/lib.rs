//! Rust port of Go package `omega/internal/version`.
//!
//! ## Go files ported here
//! - `internal/version/version.go`
//!
//! The Go package carries its build identity as three package-level `var`s that
//! the release pipeline overwrites at link time with `-ldflags
//! -X omega/internal/version.Version=...`. Rust has no link-time variable
//! injection, so the equivalent hook is the `OMEGA_VERSION`, `OMEGA_COMMIT` and
//! `OMEGA_BUILD_DATE` environment variables read by [`option_env`] when `rustc`
//! runs (i.e. `OMEGA_VERSION=1.4.2 cargo build` behaves like the Go `-ldflags`
//! invocation) plus [`set_build_identity`], which mirrors a programmatic override
//! exactly once, the way a linker-written symbol could only be written once.

/// Reads `$name` at compile time, falling back to `fallback`.
///
/// Go's `-ldflags -X` writes the symbol unconditionally; this env hook keeps the
/// "unset means default" behaviour.
macro_rules! compile_time_var {
    ($name:literal, $fallback:literal) => {
        match core::option_env!($name) {
            Some(value) => value,
            None => $fallback,
        }
    };
}

/// Build identity of this binary.
///
/// Go: the package-level `Version`, `Commit` and `BuildDate` variables of
/// `internal/version/version.go` (defaults `"devel"`, `"unknown"`, `"unknown"`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BuildIdentity {
    /// Go: `var Version = "devel"` — the semantic version of the binary.
    pub version: String,
    /// Go: `var Commit = "unknown"` — the git revision the binary was built from.
    pub commit: String,
    /// Go: `var BuildDate = "unknown"` — the RFC3339 build timestamp.
    pub build_date: String,
}

impl BuildIdentity {
    /// Builds the identity injected at compile time through the `OMEGA_VERSION`,
    /// `OMEGA_COMMIT` and `OMEGA_BUILD_DATE` environment variables.
    ///
    /// This is the Rust equivalent of Go's `-ldflags -X` injection; when no
    /// variable is set the defaults are `"devel"`/`"unknown"`/`"unknown"`.
    #[must_use]
    pub fn from_compile_time_env() -> Self {
        Self {
            version: compile_time_var!("OMEGA_VERSION", "devel").to_string(),
            commit: compile_time_var!("OMEGA_COMMIT", "unknown").to_string(),
            build_date: compile_time_var!("OMEGA_BUILD_DATE", "unknown").to_string(),
        }
    }

    /// Go: `func IsRelease() bool` applied to this identity.
    #[must_use]
    pub fn is_release(&self) -> bool {
        !self.version.is_empty() && self.version != "devel"
    }
}

/// Process-wide build identity, mirroring Go's package-level variables.
static IDENTITY: std::sync::OnceLock<BuildIdentity> = std::sync::OnceLock::new();

/// Overrides the build identity once.
///
/// Go's variables are written by the linker before `main` runs, so the first
/// write wins and later writes are silently dropped. This returns `true` when
/// the identity was installed and `false` when one was already present, which is
/// what makes the identity testable without rebuilds.
pub fn set_build_identity(identity: BuildIdentity) -> bool {
    IDENTITY.set(identity).is_ok()
}

/// Returns the build identity of this binary.
///
/// Go: reads of `version.Version`, `version.Commit`, `version.BuildDate`.
#[must_use]
pub fn build_identity() -> &'static BuildIdentity {
    IDENTITY.get_or_init(BuildIdentity::from_compile_time_env)
}

/// Go: `var Version` — the semantic version of the binary.
#[must_use]
pub fn version() -> &'static str {
    &build_identity().version
}

/// Go: `var Commit` — the git revision the binary was built from.
#[must_use]
pub fn commit() -> &'static str {
    &build_identity().commit
}

/// Go: `var BuildDate` — the RFC3339 build timestamp.
#[must_use]
pub fn build_date() -> &'static str {
    &build_identity().build_date
}

/// Go: `func String() string` — renders `"1.4.2 (abc1234, 2026-12-07T12:00:00Z)"`.
#[must_use]
pub fn string() -> String {
    format!("{} ({}, {})", version(), commit(), build_date())
}

/// Go: `func Platform() string` — renders `"linux-amd64"`.
///
/// Go spells the pair `runtime.GOOS + "-" + runtime.GOARCH`; [`go_os`] and
/// [`go_arch`] map Rust's [`std::env::consts::OS`]/[`std::env::consts::ARCH`]
/// onto the Go spellings.
#[must_use]
pub fn platform() -> String {
    format!("{}-{}", go_os(), go_arch())
}

/// Go: `runtime.GOOS`.
///
/// Rust and Go disagree on a few spellings (`macos`/`darwin`, `wasi`/`wasip1`,
/// `emscripten`/`js`, `solaris`/`illumos`); anything unknown is passed through
/// unchanged, so an unsupported target still round-trips.
#[must_use]
pub fn go_os() -> String {
    go_os_from(std::env::consts::OS)
}

/// Go: `runtime.GOARCH`.
///
/// Notable mappings: `x86_64`→`amd64`, `x86`→`386`, `aarch64`/`arm64ec`→`arm64`,
/// `loongarch64`→`loong64`, `riscv32*`→`riscv`, `wasm32`/`wasm64`→`wasm`,
/// `powerpc`→`ppc`, `powerpc64`→`ppc64`, `powerpc64le`→`ppc64le`,
/// `mips*`→`mips`/`mipsle`/`mips64`/`mips64le`. Anything unknown is passed
/// through unchanged.
#[must_use]
pub fn go_arch() -> String {
    go_arch_from(std::env::consts::ARCH)
}

/// Maps a Rust `target_os` spelling onto Go's `GOOS` spelling.
///
/// Go: `runtime.GOOS` for the `linux`, `darwin` and `windows` release targets.
#[must_use]
pub fn go_os_from(rust_os: &str) -> String {
    let go_os = match rust_os {
        "macos" => "darwin",
        "emscripten" => "js",
        "wasi" => "wasip1",
        "solaris" => "illumos",
        other => other,
    };
    go_os.to_string()
}

/// Maps a Rust `target_arch` spelling onto Go's `GOARCH` spelling.
#[must_use]
pub fn go_arch_from(rust_arch: &str) -> String {
    let go_arch = match rust_arch {
        "x86" => "386",
        "x86_64" | "x86_64h" => "amd64",
        "aarch64" | "arm64ec" => "arm64",
        "loongarch64" => "loong64",
        "mips" | "mips32r6" | "mipsisa32r6" => "mips",
        "mipsel" | "mipsisa32r6el" | "mips32r6el" => "mipsle",
        "mips64" | "mips64r6" | "mipsisa64r6" => "mips64",
        "mips64el" | "mipsisa64r6el" => "mips64le",
        "powerpc" => "ppc",
        "powerpc64" => "ppc64",
        "powerpc64le" => "ppc64le",
        "riscv32" | "riscv32gc" | "riscv32i" | "riscv32im" | "riscv32imac" | "riscv32imc"
        | "riscv32imfc" | "riscv32imafc" | "riscv32em" | "riscv32emc" => "riscv",
        "riscv64" | "riscv64gc" | "riscv64imac" => "riscv64",
        "wasm32" | "wasm64" | "le32" | "le64" | "asmjs" => "wasm",
        other => other,
    };
    go_arch.to_string()
}

/// Go: `func IsRelease() bool` — `Version != "" && Version != "devel"`.
#[must_use]
pub fn is_release() -> bool {
    build_identity().is_release()
}

#[cfg(test)]
mod tests;
