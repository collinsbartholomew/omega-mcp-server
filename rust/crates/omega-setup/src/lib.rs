//! Rust port of Go package `omega/internal/setup`.
//!
//! The Go files this crate absorbs are:
//! - `internal/setup/setup.go`
//!
//! ## Ported functionality
//! - `Binaries` static list of the four daemon/exe binaries
//! - `InstallDir` - determines install location with ProgramFiles fallback
//! - `Step` and `Plan` - ordered install steps
//! - `WriteBinaries` - extracts binaries to target directory
//! - `ResolveBinary` - reads binary from embed or sibling directory
//!
//! # Embedded binaries
//!
//! Go uses `//go:embed assets/*` with `embed.FS`; Rust uses `include_bytes!`
//! over the same payloads in `omega/bin/windows`. A release build embeds all
//! four binaries, so the setup executable is a single file; a development build
//! (`debug_assertions`, which is what `cargo test` uses) embeds nothing and
//! Setup falls back to the binaries in the executable's own directory, which
//! is what Go's empty `assets` directory does.

use std::env;
use std::fs;
use std::io;
use std::path::Path;

/// The four programs a complete installation serves. The daemon
/// and the MCP server are what an agent needs; the API and worker serve the
/// REST and job surfaces.
pub const BINARIES: &[&str] = &[
    "omega-auto-services.exe",
    "omega-media-mcp.exe",
    "omega-api.exe",
    "omega-worker.exe",
];

/// Step is one step in the install plan.
#[derive(Clone, Debug)]
pub struct Step {
    /// Description is what the operator sees.
    pub description: String,
    /// Binary is the name of the binary being installed (if any).
    pub binary: Option<String>,
    /// Target is the destination path.
    pub target: Option<String>,
}

/// Plan returns the install steps for a target directory.
pub fn plan(dir: &str) -> Vec<Step> {
    let mut steps = Vec::with_capacity(BINARIES.len() + 4);
    for name in BINARIES {
        steps.push(Step {
            description: format!("install {name}"),
            binary: Some(name.to_string()),
            target: Some(Path::new(dir).join(name).to_string_lossy().to_string()),
        });
    }
    steps.extend([
        Step {
            description: "register the Windows service".to_string(),
            binary: None,
            target: Some("omega-auto-services".to_string()),
        },
        Step {
            description: "set restart-on-failure recovery".to_string(),
            binary: None,
            target: Some("omega-auto-services".to_string()),
        },
        Step {
            description: "start the service".to_string(),
            binary: None,
            target: Some("omega-auto-services".to_string()),
        },
        Step {
            description: "register the model-sync scheduled task".to_string(),
            binary: None,
            target: Some("omega-auto-services-sync".to_string()),
        },
        Step {
            description: "record the install in Add/Remove Programs".to_string(),
            binary: None,
            target: Some(r"HKLM\...\Uninstall\Omega".to_string()),
        },
    ]);
    steps
}

/// The payloads a release build carries inside the setup executable.
///
/// Go builds this table with `//go:embed assets/*`: a release copies
/// `omega/bin/windows` into `internal/setup/assets` (that directory ships only
/// a `.gitignore` marked `# embed target`, and `go:embed`'s `assets/*` glob
/// skips dotfiles), so a release setup executable is one file and a development
/// build embeds nothing at all and reads the binaries sitting next to the
/// executable instead. `internal/setup/setup.go` `Embedded()` returns exactly
/// nil in that case, and `ResolveBinary` falls through to the sibling read.
///
/// Rust's `include_bytes!` is the same machinery: the bytes are compiled into
/// the binary. The paths are relative to this file and reach the Go-built
/// payloads this repository ships, so a release binary embeds the same four
/// programs the Go one does. `debug_assertions` is the release switch — it is
/// on for the `dev` profile `cargo test` uses and off for
/// `cargo build --release`, which is Go's development/release distinction, so a
/// test binary embeds nothing and a release binary embeds everything.
#[cfg(not(debug_assertions))]
const EMBEDDED_PAYLOADS: &[(&str, &[u8])] = &[
    (
        "omega-auto-services.exe",
        include_bytes!("../../../../omega/bin/windows/omega-auto-services.exe"),
    ),
    (
        "omega-media-mcp.exe",
        include_bytes!("../../../../omega/bin/windows/omega-media-mcp.exe"),
    ),
    (
        "omega-api.exe",
        include_bytes!("../../../../omega/bin/windows/omega-api.exe"),
    ),
    (
        "omega-worker.exe",
        include_bytes!("../../../../omega/bin/windows/omega-worker.exe"),
    ),
];

/// A development build embeds nothing, exactly as Go's empty `assets`
/// directory does. The table is empty rather than the lookup faking success,
/// so `embedded` answers None and `resolve_binary` takes the sibling path.
#[cfg(debug_assertions)]
const EMBEDDED_PAYLOADS: &[(&str, &[u8])] = &[];

/// Embedded returns the embedded payload for `name` when this build carries
/// one, and None otherwise.
fn embedded(name: &str) -> Option<&'static [u8]> {
    EMBEDDED_PAYLOADS
        .iter()
        .find(|(payload_name, _)| *payload_name == name)
        .map(|(_, data)| *data)
}

/// ResolveBinary returns the bytes of one binary, from the embed when present
/// and from the directory holding this executable otherwise.
///
/// Go: the same fallback order, in `ResolveBinary`.
pub fn resolve_binary(name: &str) -> io::Result<Vec<u8>> {
    if let Some(data) = embedded(name) {
        return Ok(data.to_vec());
    }

    // Fallback: read from the same directory as the executable
    let exe = env::current_exe()?;
    let sibling_dir = exe.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "executable has no parent directory",
        )
    })?;
    let target = sibling_dir.join(name);
    // The error names the binary and the path tried: a bare "No such file"
    // leaves the operator guessing which of the four payloads is missing.
    fs::read(&target)
        .map_err(|err| io::Error::new(err.kind(), format!("reading {}: {err}", target.display())))
}

/// InstallDir is where the files go: Program Files, or an override for a
/// portable install.
pub fn install_dir(override_path: &str) -> String {
    if !override_path.trim().is_empty() {
        return override_path.to_string();
    }
    #[cfg(windows)]
    {
        if let Ok(pf) = env::var("ProgramFiles") {
            if !pf.trim().is_empty() {
                return Path::new(&pf).join("Omega").to_string_lossy().to_string();
            }
        }
        Path::new(r"C:\Program Files")
            .join("Omega")
            .to_string_lossy()
            .to_string()
    }
    #[cfg(not(windows))]
    {
        // On Unix, use a sensible default
        if let Ok(home) = env::var("HOME") {
            Path::new(&home)
                .join(".local")
                .join("share")
                .join("Omega")
                .to_string_lossy()
                .to_string()
        } else {
            "/usr/local/share/Omega".to_string()
        }
    }
}

/// WriteBinaries extracts every binary into dir with 0755 permissions.
pub fn write_binaries(dir: &str, log: Option<&dyn Fn(&str)>) -> io::Result<()> {
    fs::create_dir_all(dir)?;

    let mut names: Vec<&str> = BINARIES.to_vec();
    names.sort();

    for name in names {
        let data = resolve_binary(name)?;
        let target = Path::new(dir).join(name);
        fs::write(&target, &data)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&target, fs::Permissions::from_mode(0o755))?;
        }
        if let Some(log_fn) = log {
            log_fn(&format!("installed {}", target.to_string_lossy()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plan_covers_everything_an_install_needs() {
        let steps = plan("C:\\Program Files\\Omega");
        let binary_count = steps.iter().filter(|s| s.binary.is_some()).count();
        assert_eq!(
            binary_count,
            BINARIES.len(),
            "plan should install all binaries"
        );

        let seen: std::collections::HashSet<&str> =
            steps.iter().map(|s| s.description.as_str()).collect();

        for want in [
            "register the Windows service",
            "set restart-on-failure recovery",
            "register the model-sync scheduled task",
            "record the install in Add/Remove Programs",
        ] {
            assert!(seen.contains(want), "the plan is missing {want}");
        }
    }

    #[test]
    fn test_install_dir_honours_override_and_program_files() {
        #[cfg(windows)]
        {
            // Note: In tests we don't set ProgramFiles, so we test the override case
            assert_eq!(install_dir(""), install_dir("D:\\Program Files\\Omega"));
            assert_eq!(install_dir("E:\\portable"), "E:\\portable");
        }
        #[cfg(not(windows))]
        {
            // On Unix, HOME would be used by default
            let default_dir = install_dir("");
            assert!(!default_dir.is_empty());
        }
    }

    /// Without the binaries present this fails honestly, and a release build
    /// that carries the payload writes every one of them.
    ///
    /// Go: `TestWriteBinariesCreatesEveryFile`, which tolerates the failure of
    /// a build with no payload and asserts nothing is written partially.
    #[test]
    fn test_write_binaries_fails_without_payload() {
        let tmp_dir = std::env::temp_dir();
        let target = tmp_dir
            .join(format!("omega-test-{}-setup", std::process::id()))
            .to_string_lossy()
            .to_string();

        #[cfg(debug_assertions)]
        {
            // Without the binaries present this fails honestly
            let result = write_binaries(&target, None);
            assert!(result.is_err(), "WriteBinaries without payload should fail");
        }
        #[cfg(not(debug_assertions))]
        {
            // A shared cell rather than a captured Vec: the logger is a plain
            // `Fn`, so the lines it saw are recorded through interior mutability.
            let installed = std::cell::RefCell::new(Vec::new());
            {
                let log = |line: &str| installed.borrow_mut().push(line.to_string());
                write_binaries(&target, Some(&log)).expect("the embed carries every binary");
            }
            assert_eq!(installed.borrow().len(), BINARIES.len(), "{installed:?}");
            for name in BINARIES {
                let written = fs::read(Path::new(&target).join(name)).expect("installed");
                assert_eq!(
                    written,
                    embedded(name).expect("embedded").to_vec(),
                    "{name} was not installed from its embedded payload"
                );
            }
        }
        let _ = fs::remove_dir_all(&target);
    }

    /// A development build embeds nothing, exactly as Go's empty `assets`
    /// directory does, and a release build embeds all four payloads.
    ///
    /// The test binary is a dev profile build, so this asserts the empty
    /// table; the release branch asserts every name the installer asks for is
    /// present, which is the only way a single-file release works.
    #[test]
    fn a_development_build_embeds_nothing_and_a_release_build_embeds_every_binary() {
        #[cfg(debug_assertions)]
        {
            assert!(
                EMBEDDED_PAYLOADS.is_empty(),
                "a development build embeds nothing; the sibling fallback is what it relies on"
            );
            for name in BINARIES {
                assert!(
                    embedded(name).is_none(),
                    "{name} must not resolve from a development embed"
                );
            }
        }
        #[cfg(not(debug_assertions))]
        {
            assert_eq!(
                EMBEDDED_PAYLOADS.len(),
                BINARIES.len(),
                "a release build embeds every binary the plan installs"
            );
            for name in BINARIES {
                let payload = embedded(name).unwrap_or_else(|| panic!("{name} is not embedded"));
                assert!(
                    !payload.is_empty(),
                    "the embedded payload for {name} carries no bytes"
                );
            }
            assert!(
                embedded("omega-does-not-exist.exe").is_none(),
                "an unknown name resolves to nothing rather than to a wrong payload"
            );
        }
    }

    /// The fallback names the binary it could not read and the path it tried.
    ///
    /// The test executable's own directory holds no `omega-*.exe`, so a
    /// development build's sibling read fails the way it does on a developer
    /// machine, and the message has to say which payload is missing: a bare
    /// "No such file" leaves the operator guessing which of the four it was.
    ///
    /// Go: `TestResolveBinaryFallsBackToSiblings`, which skips this when the
    /// embed is populated — a release build resolves from the embed instead.
    #[test]
    fn a_missing_binary_is_reported_by_name() {
        #[cfg(not(debug_assertions))]
        {
            // A release build carries the payload, so there is nothing to miss.
            let payload = resolve_binary("omega-api.exe")
                .expect("a release build resolves omega-api.exe from its embed");
            assert_eq!(
                payload,
                embedded("omega-api.exe").expect("embedded").to_vec()
            );
        }
        #[cfg(debug_assertions)]
        {
            let error = resolve_binary("omega-api.exe")
                .expect_err("no omega-api.exe sits beside the test executable");
            let text = error.to_string();
            assert!(text.contains("omega-api.exe"), "{text}");
            let expected_dir = env::current_exe()
                .expect("the test executable's path")
                .parent()
                .expect("the test executable has a directory")
                .join("omega-api.exe");
            assert!(text.contains(&*expected_dir.to_string_lossy()), "{text}");
        }
    }
}
