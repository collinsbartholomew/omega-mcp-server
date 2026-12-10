//! RPM package builder.
//!
//! Delegates to `rpmbuild` via std::process::Command with the same defines
//! and spec template as the Go implementation.
//!
//! ## Dependency-free note
//!
//! This module uses only std for most operations. The glob functionality
//! is implemented inline using std::fs operations, avoiding external crates.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

/// Options for building an RPM package.
pub struct RpmOptions {
    pub name: String,
    pub version: String,
    pub release: String,
    pub arch: String,
    pub summary: String,
    pub license: String,
    pub binaries: HashMap<String, String>,
    pub units: HashMap<String, String>,
    pub service_unit: Option<String>,
    pub sync_timer: Option<String>,
    pub requires: Vec<String>,
}

impl Default for RpmOptions {
    fn default() -> Self {
        Self {
            name: String::new(),
            version: String::new(),
            release: String::new(),
            arch: String::new(),
            summary: String::new(),
            license: String::new(),
            binaries: HashMap::new(),
            units: HashMap::new(),
            service_unit: None,
            sync_timer: None,
            requires: Vec::new(),
        }
    }
}

/// rpmbuild path lookup - find the executable in PATH.
fn find_rpmbuild() -> io::Result<String> {
    // Use which to find rpmbuild in PATH
    let output = std::process::Command::new("which")
        .arg("rpmbuild")
        .output()
        .map_err(|e| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("failed to find rpmbuild: {}", e),
            )
        })?;

    if !output.status.success() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "rpmbuild not found in PATH",
        ));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Find all files matching a glob pattern within a directory.
/// Simple glob implementation for * and ? patterns.
fn simple_glob(pattern: &str) -> Vec<String> {
    let path = Path::new(pattern);
    let parent = path.parent().unwrap_or(Path::new(""));
    let file_pattern = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();

    let mut matches = Vec::new();

    let parent_str: String = if parent.as_os_str().is_empty() {
        ".".to_string()
    } else {
        parent.to_string_lossy().into_owned()
    };

    if let Ok(entries) = fs::read_dir(&parent_str) {
        for entry in entries {
            if let Ok(entry) = entry {
                let file_name = entry.file_name().to_string_lossy().to_string();

                let pattern_check = if file_pattern == "*" {
                    file_name.ends_with(".rpm")
                } else if file_pattern.contains('*') {
                    let parts: Vec<&str> = file_pattern.split('*').collect();
                    if parts.len() == 2 {
                        file_name.starts_with(parts[0]) && file_name.ends_with(parts[1])
                    } else {
                        file_name.contains(parts.get(1).copied().unwrap_or(""))
                    }
                } else {
                    file_name == file_pattern
                };

                if pattern_check {
                    matches.push(entry.path().to_string_lossy().to_string());
                }
            }
        }
    }

    matches
}

/// Build an RPM package using rpmbuild.
/// Returns an error naming the missing tool when rpmbuild is not installed.
pub fn build_rpm(opt: RpmOptions, dest: &str) -> io::Result<()> {
    let rpmbuild = find_rpmbuild()?;

    let _release = if opt.release.is_empty() {
        "1".to_string()
    } else {
        opt.release.clone()
    };
    let _license = if opt.license.is_empty() {
        "MIT".to_string()
    } else {
        opt.license.clone()
    };

    // Make binary paths absolute
    let mut binaries = HashMap::new();
    for (installed, src) in &opt.binaries {
        if let Ok(abs) = fs::canonicalize(src) {
            binaries.insert(installed.clone(), abs.to_string_lossy().to_string());
        } else {
            binaries.insert(installed.clone(), src.clone());
        }
    }

    let mut units = HashMap::new();
    for (unit, src) in &opt.units {
        if let Ok(abs) = fs::canonicalize(src) {
            units.insert(unit.clone(), abs.to_string_lossy().to_string());
        } else {
            units.insert(unit.clone(), src.clone());
        }
    }

    // Create temp directory using a simple approach
    let tmp_dir = std::env::temp_dir().join(format!("omega-rpm-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir); // Clean up any previous
    fs::create_dir_all(&tmp_dir)?;

    let buildroot = tmp_dir.join("BUILD");
    let rpmdir = tmp_dir.join("RPMS");
    fs::create_dir_all(&buildroot)?;
    fs::create_dir_all(&rpmdir)?;

    let service = opt.service_unit.as_deref().unwrap_or(&opt.name);
    let sync_timer = opt
        .sync_timer
        .as_deref()
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("{}-sync", service));
    let sync_timer_ref = sync_timer.as_str();

    let spec = generate_rpm_spec(&opt, &binaries, &units, service, sync_timer_ref);
    let spec_path = tmp_dir.join(format!("{}.spec", opt.name));
    fs::write(&spec_path, spec)?;

    let status = std::process::Command::new(&rpmbuild)
        .args([
            "-bb",
            "--define",
            &format!("_topdir {}", tmp_dir.to_string_lossy()),
        ])
        .args(["--define", &format!("_rpmdir {}", rpmdir.to_string_lossy())])
        .arg(&spec_path)
        .status()?;

    if !status.success() {
        // Clean up
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(io::Error::new(io::ErrorKind::Other, "rpmbuild failed"));
    }

    // Find the output .rpm file
    let rpm_glob = rpmdir.join("*").join(format!("{}-*.rpm", opt.name));
    let rpm_matches: Vec<_> = simple_glob(&rpm_glob.to_string_lossy())
        .into_iter()
        .collect();

    if rpm_matches.is_empty() {
        // Try direct directory
        let direct_glob = rpmdir.join(format!("{}-*.rpm", opt.name));
        let rpm_matches2: Vec<_> = simple_glob(&direct_glob.to_string_lossy())
            .into_iter()
            .collect();

        if rpm_matches2.is_empty() {
            let _ = fs::remove_dir_all(&tmp_dir);
            return Err(io::Error::new(
                io::ErrorKind::Other,
                "rpmbuild produced no rpm",
            ));
        }

        fs::copy(&rpm_matches2[0], dest)?;
        let _ = fs::remove_dir_all(&tmp_dir);
        return Ok(());
    }

    fs::copy(&rpm_matches[0], dest)?;
    let _ = fs::remove_dir_all(&tmp_dir);
    Ok(())
}

fn generate_rpm_spec(
    opt: &RpmOptions,
    binaries: &HashMap<String, String>,
    units: &HashMap<String, String>,
    service: &str,
    sync: &str,
) -> String {
    let release_str = if opt.release.is_empty() {
        "1"
    } else {
        &opt.release
    };

    let requires_section = if !opt.requires.is_empty() {
        format!("\nRequires:       {}\n", opt.requires.join(" "))
    } else {
        String::new()
    };

    let mut spec = format!(
        "Name:           {}
Version:        {}
Release:        {}
Summary:        {}
License:        {}
BuildArch:      {}{}
",
        opt.name, opt.version, release_str, opt.summary, opt.license, opt.arch, requires_section
    );

    spec.push_str("%description\n");
    spec.push_str("Omega runs the local bridge that every AI coding client points at, holds the\n");
    spec.push_str("provider account keys on its own side, and rotates them on limit reached.\n");
    spec.push_str("\n%install\n");

    let buildroot = "%{buildroot}";
    spec.push_str(&format!("mkdir -p {buildroot}/usr/bin\n"));
    spec.push_str(&format!("mkdir -p {buildroot}/lib/systemd/system\n"));

    for (installed, src) in binaries {
        spec.push_str(&format!(
            "install -m 0755 {} {buildroot}/usr/bin/{}\n",
            src, installed
        ));
    }
    for (unit, src) in units {
        spec.push_str(&format!(
            "install -m 0644 {} {buildroot}/lib/systemd/system/{}\n",
            src, unit
        ));
    }

    spec.push_str("%files\n");
    spec.push_str("/usr/bin/*\n");
    spec.push_str("/lib/systemd/system/*\n");

    spec.push_str("\n%post\n");
    spec.push_str("systemctl daemon-reload\n");
    spec.push_str(&format!("systemctl enable --now {}.service\n", service));
    spec.push_str(&format!("systemctl enable --now {}.timer\n", sync));

    spec.push_str("\n%preun\n");
    spec.push_str(&format!("systemctl disable --now {}.timer || true\n", sync));
    spec.push_str(&format!(
        "systemctl disable --now {}-{}-config-recovery.service || true\n",
        service, service
    ));
    spec.push_str(&format!(
        "systemctl disable --now {}.service || true\n",
        service
    ));

    spec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rpm_spec_contains_required_sections() {
        let opt = RpmOptions {
            name: "omega".to_string(),
            version: "1.0.0".to_string(),
            release: "1".to_string(),
            arch: "x86_64".to_string(),
            summary: "Omega bridge".to_string(),
            license: "MIT".to_string(),
            binaries: HashMap::new(),
            units: HashMap::new(),
            service_unit: Some("omega".to_string()),
            sync_timer: Some("omega-sync".to_string()),
            requires: Vec::new(),
        };

        let spec = generate_rpm_spec(&opt, &opt.binaries, &opt.units, "omega", "omega-sync");

        assert!(spec.contains("Name:           omega"), "missing Name");
        assert!(spec.contains("Version:        1.0.0"), "missing Version");
        assert!(spec.contains("BuildArch:      x86_64"), "missing BuildArch");
        assert!(spec.contains("%description"), "missing %description");
        assert!(spec.contains("%install"), "missing %install");
        assert!(spec.contains("%files"), "missing %files");
        assert!(spec.contains("%post"), "missing %post");
        assert!(spec.contains("%preun"), "missing %preun");
        assert!(
            spec.contains("systemctl enable --now omega.service"),
            "missing service enable"
        );
        assert!(
            spec.contains("systemctl enable --now omega-sync.timer"),
            "missing timer enable"
        );
    }

    #[test]
    fn test_rpm_spec_service_unit_and_sync_timer() {
        let opt = RpmOptions {
            name: "testpkg".to_string(),
            version: "2.0.0".to_string(),
            release: String::new(),
            arch: "aarch64".to_string(),
            summary: "Test".to_string(),
            license: "Apache-2.0".to_string(),
            binaries: HashMap::new(),
            units: HashMap::new(),
            service_unit: Some("testsvc".to_string()),
            sync_timer: Some("testsvc-sync".to_string()),
            requires: vec!["python3".to_string()],
            ..Default::default()
        };

        let spec = generate_rpm_spec(&opt, &opt.binaries, &opt.units, "testsvc", "testsvc-sync");

        assert!(
            spec.contains("systemctl enable --now testsvc.service"),
            "service unit not used"
        );
        assert!(
            spec.contains("systemctl enable --now testsvc-sync.timer"),
            "sync timer not used"
        );
        assert!(
            spec.contains("systemctl disable --now testsvc-config-recovery.service"),
            "config-recovery in preun"
        );
    }
}
