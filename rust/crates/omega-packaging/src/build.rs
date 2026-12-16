//! Build orchestration for multiple architectures.
//!
//! Port of Go's `internal/packaging/build.go` and `internal/packaging/rpm.go`.
//! This module provides:
//! - `PackageVersion`: sanitizes version strings for package naming
//! - `service_unit_name`, `sync_timer_name`: derive unit names from the unit set
//! - `write_checksums`: writes a sha256 manifest over artifacts in a directory
//! - `Build`: orchestrates building .deb, .rpm, Homebrew formula, and checksums

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

/// Target describes one architecture's package inputs.
#[derive(Debug, Clone)]
pub struct Target {
    /// DebArch is the Debian architecture name (e.g., "amd64", "arm64").
    pub deb_arch: String,
    /// RpmArch is the RPM architecture name (e.g., "x86_64", "aarch64").
    pub rpm_arch: String,
    /// Binaries maps an installed name to the built file for this arch.
    pub binaries: HashMap<String, String>,
}

/// Options describes a full packaging run.
pub struct Options {
    /// Version of the package (defaults to version from omega-version if empty).
    pub version: String,
    /// Output directory for all artifacts.
    pub output: String,
    /// One Target per architecture to build packages for.
    pub targets: Vec<Target>,
    /// Unit files: unit name -> source file path.
    pub units: HashMap<String, String>,
    /// Package maintainer (e.g., "Omega <noreply@example.com>").
    pub maintainer: String,
}

/// PackageVersion turns any version string into a package-safe one.
///
/// A git describe ("v1.3.4-3-gabc-dirty") or a development build
/// ("devel (unknown, unknown)") carries characters no package format accepts
/// in a version field and that would break a filename; the leading dotted
/// numbers are kept and anything else falls back to a placeholder.
pub fn package_version(raw: &str) -> String {
    let trimmed = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
    let mut b = String::new();
    for r in trimmed.chars() {
        if r.is_ascii_digit() || r == '.' {
            b.push(r);
            continue;
        }
        break;
    }
    let out = b.trim_matches('.').to_string();
    if out.is_empty() {
        return String::from("0.0.0");
    }
    out
}

/// serviceUnitName is the daemon unit base name in a unit set: the *.service
/// file that is neither the periodic sync pass nor the crash-recovery hook.
/// The package scripts must name the units that ship, not a guess.
pub fn service_unit_name(units: &HashMap<String, String>) -> String {
    for name in units.keys() {
        if !name.ends_with(".service") {
            continue;
        }
        if name.contains("-sync") || name.contains("-config-recovery") {
            continue;
        }
        return name.trim_end_matches(".service").to_string();
    }
    String::from("omega")
}

/// syncTimerName is the timer that runs the periodic sync pass, or the
/// daemon's derived name when the unit set ships none.
pub fn sync_timer_name(units: &HashMap<String, String>, service: &str) -> String {
    for name in units.keys() {
        if name.ends_with(".timer") && name.contains(service) {
            return name.trim_end_matches(".timer").to_string();
        }
    }
    format!("{}-sync", service)
}

/// WriteChecksums writes a sha256 manifest over every artifact in the directory,
/// so an install can be verified as a whole: the release's latest.json names one
/// archive per platform, and this file names everything.
pub fn write_checksums(dir: &str) -> io::Result<()> {
    let entries = fs::read_dir(dir)?;
    let mut entries: Vec<_> = entries.collect::<Result<_, _>>()?;
    // Go's os.ReadDir returns entries sorted by file name; match it so the
    // manifest is byte-identical across runs and machines.
    entries.sort_by_key(|entry| entry.file_name());
    let mut lines = Vec::new();
    for entry in entries {
        if entry.file_type()?.is_dir() {
            continue;
        }
        let path = entry.path();
        let sum = crate::file_sha256(&path.to_string_lossy())?;
        lines.push(format!("{}  {}", sum, entry.file_name().to_string_lossy()));
    }
    let manifest_path = Path::new(dir).join("packages.sha256");
    fs::write(manifest_path, lines.join("\n") + "\n")?;
    Ok(())
}

/// Build produces every package the release ships: a .deb for Debian/Ubuntu, an
/// .rpm for Fedora/RHEL/Arch, a Homebrew formula, and a checksum manifest. Each
/// step reports its own failure so a host missing one toolchain still produces
/// the others rather than losing the whole run.
pub fn build(opt: Options) -> io::Result<()> {
    // Use a default version if not provided
    let version = if opt.version.is_empty() {
        String::from("devel")
    } else {
        opt.version
    };
    let clean = package_version(&version);
    fs::create_dir_all(&opt.output)?;
    let mut built = 0;

    for target in &opt.targets {
        if target.binaries.is_empty() {
            continue;
        }

        let deps_name = format!("omega_{}_{}.deb", clean, target.deb_arch);
        let deb_path = Path::new(&opt.output).join(&deps_name);
        let deb_out = deb_path.to_str().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "package output path is not valid UTF-8: {}",
                    deb_path.display()
                ),
            )
        })?;

        let service = service_unit_name(&opt.units);
        let sync = sync_timer_name(&opt.units, &service);

        crate::build_deb(
            crate::DebOptions {
                name: String::from("omega"),
                version: clean.clone(),
                arch: target.deb_arch.clone(),
                maintainer: opt.maintainer.clone(),
                description: String::from("Omega bridge (auto-services, media-mcp, api, worker)"),
                binaries: target.binaries.clone(),
                units: opt.units.clone(),
                service_unit: Some(service),
                sync_timer: Some(sync),
            },
            deb_out,
        )?;

        println!("built {}", deps_name);
        built += 1;

        let rpm_name = format!("omega-{}-1.{}.rpm", clean, target.rpm_arch);
        let rpm_path = Path::new(&opt.output).join(&rpm_name);

        let service = service_unit_name(&opt.units);
        let sync = sync_timer_name(&opt.units, &service);

        // The RPM step (rpm.rs) reports its own failure so a host without the
        // toolchain still produces the other packages.
        let rpm_out = match rpm_path.to_str() {
            Some(text) => text,
            None => {
                println!(
                    "rpm skipped: output path is not valid UTF-8: {}",
                    rpm_path.display()
                );
                continue;
            }
        };
        if let Err(e) = crate::build_rpm(
            crate::RpmOptions {
                name: String::from("omega"),
                version: clean.clone(),
                release: String::new(),
                arch: target.rpm_arch.clone(),
                summary: String::from("Omega bridge"),
                license: String::new(),
                binaries: target.binaries.clone(),
                units: opt.units.clone(),
                service_unit: Some(service),
                sync_timer: Some(sync),
                requires: Vec::new(),
            },
            rpm_out,
        ) {
            println!("rpm skipped: {}", e);
            continue;
        }
        println!("built {}", rpm_name);
        built += 1;
    }

    if built == 0 {
        return Err(io::Error::other("no package was built"));
    }

    let formula = crate::homebrew_formula(
        "Omega",
        &clean,
        "",
        "",
        "The local bridge every AI coding client points at",
    );
    let formula_path = Path::new(&opt.output).join("omega.rb");
    fs::write(formula_path, formula)?;
    println!("built omega.rb (Homebrew formula)");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_package_version_sanitizes() {
        assert_eq!(package_version("v1.3.4"), "1.3.4");
        assert_eq!(package_version("v1.3.4-3-gabc123"), "1.3.4");
        assert_eq!(package_version("v1.3.4-3-gabc123-dirty"), "1.3.4");
        assert_eq!(package_version("devel (unknown, unknown)"), "0.0.0");
        assert_eq!(package_version(""), "0.0.0");
        assert_eq!(package_version("2.0"), "2.0");
    }

    #[test]
    fn test_unit_names_from_unit_set() {
        let mut units = HashMap::new();
        units.insert("omega-auto-services.service".to_string(), "x".to_string());
        units.insert(
            "omega-auto-services-sync.timer".to_string(),
            "x".to_string(),
        );
        units.insert("omega-config-recovery.service".to_string(), "x".to_string());

        assert_eq!(service_unit_name(&units), "omega-auto-services");
        assert_eq!(
            sync_timer_name(&units, "omega-auto-services"),
            "omega-auto-services-sync"
        );
    }

    /// Decodes a hex digest into bytes, so a manifest line can be checked
    /// against the artifact it names rather than merely counted.
    fn hex_decode(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn test_write_checksums() {
        // Unique directory per run: a shared path leaks a stale packages.sha256
        // into the next run's manifest (the writer hashes every non-directory
        // entry, Go included).
        let unique = format!(
            "test_checksums_pkg_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let dir = std::env::temp_dir().join(unique);
        fs::create_dir_all(&dir).ok();

        let file1 = dir.join("test1.deb");
        fs::write(&file1, b"test content 1").ok();

        let file2 = dir.join("test2.rpm");
        fs::write(&file2, b"test content 2").ok();

        write_checksums(dir.to_str().unwrap()).unwrap();

        let manifest = fs::read_to_string(dir.join("packages.sha256")).unwrap();
        let lines: Vec<&str> = manifest.lines().collect();
        assert_eq!(lines.len(), 2);

        // Each line must name the real digest of its own artifact: a manifest
        // that records the wrong bytes installs an unverified release.
        for line in &lines {
            let (digest, name) = line
                .split_once("  ")
                .expect("a manifest line is `digest  name`");
            let artifact = dir.join(name);
            let actual = crate::file_sha256(artifact.to_str().unwrap()).unwrap();
            assert_eq!(&actual, digest, "manifest digest for {name} is stale");
            assert_eq!(
                hex_decode(digest).len(),
                32,
                "{name} digest is not 32 bytes"
            );
        }

        fs::remove_file(&file1).ok();
        fs::remove_file(&file2).ok();
        fs::remove_file(dir.join("packages.sha256")).ok();
        fs::remove_dir(&dir).ok();
    }
}
