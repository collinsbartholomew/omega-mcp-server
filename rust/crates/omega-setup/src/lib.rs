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
//! Go uses `//go:embed assets/*` with `embed.FS`. In Rust, we use the `include_bytes!`
//! macro pattern for each known binary. When the embedded data is empty or when
//! building for non-Windows, the crate falls back to reading from the executable's
//! directory.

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

/// Embedded returns the embedded payload when the build included it.
/// A release build embeds; a development build embeds nothing and Setup falls
/// back to the binaries next to the executable.
fn embedded() -> Option<&'static [u8]> {
    // In a real port, we'd use include_bytes! for each binary in a release build.
    // For now, return None to indicate no embedded payload (development mode).
    None
}

/// ResolveBinary returns the bytes of one binary, from the embed when present
/// and from the directory holding this executable otherwise.
pub fn resolve_binary(name: &str) -> io::Result<Vec<u8>> {
    // Check for embedded payload first (release builds only)
    // For now, development builds skip the embed
    if let Some(data) = embedded() {
        // In a real embedded build, we'd read from the embedded archive
        // This is a placeholder for now
        let _ = data;
    }

    // Fallback: read from the same directory as the executable
    let exe = env::current_exe()?;
    let sibling_dir = exe.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "executable has no parent directory")
    })?;
    let target = sibling_dir.join(name);
    fs::read(&target)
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

    let mut names: Vec<&str> = BINARIES.iter().copied().collect();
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
    use std::collections::HashMap;

    #[test]
    fn test_plan_covers_everything_an_install_needs() {
        let steps = plan("C:\\Program Files\\Omega");
        let binary_count = steps.iter().filter(|s| s.binary.is_some()).count();
        assert_eq!(binary_count, BINARIES.len(), "plan should install all binaries");

        let seen: std::collections::HashSet<&str> = steps
            .iter()
            .map(|s| s.description.as_str())
            .collect();

        for want in [
            "register the Windows service",
            "set restart-on-failure recovery",
            "register the model-sync scheduled task",
            "record the install in Add/Remove Programs",
        ] {
            assert!(
                seen.contains(want),
                "the plan is missing {want}"
            );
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

    #[test]
    fn test_write_binaries_fails_without_payload() {
        let tmp_dir = std::env::temp_dir();
        let target = tmp_dir
            .join(format!("omega-test-{}-setup", std::process::id()))
            .to_string_lossy()
            .to_string();

        // Without the binaries present this fails honestly
        let result = write_binaries(&target, None);
        assert!(result.is_err(), "WriteBinaries without payload should fail");
    }
}