//! Rust port of the `release-manifest` binary (Go: `omega/cmd/release-manifest/main.go`).
//!
//! Builds latest.json: the document the self-updater reads to decide whether a
//! newer release exists and which archive to fetch. Every archive gets its
//! `.sha256` beside it and an entry in the manifest with the size and digest
//! the updater checks before it installs anything.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::Path;

use omega_packaging::file_sha256;
use omega_updater::manifest::{Artifact, Manifest};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut dir = String::new();
    let mut version = String::new();
    let mut notes = String::new();
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "-dir" | "--dir" if index + 1 < args.len() => {
                dir = args[index + 1].clone();
                index += 2;
            }
            flag if flag.starts_with("-dir=") => {
                dir = flag.trim_start_matches("-dir=").to_string();
                index += 1;
            }
            "-version" | "--version" if index + 1 < args.len() => {
                version = args[index + 1].clone();
                index += 2;
            }
            flag if flag.starts_with("-version=") => {
                version = flag.trim_start_matches("-version=").to_string();
                index += 1;
            }
            "-notes" | "--notes" if index + 1 < args.len() => {
                notes = args[index + 1].clone();
                index += 2;
            }
            flag if flag.starts_with("-notes=") => {
                notes = flag.trim_start_matches("-notes=").to_string();
                index += 1;
            }
            _ => index += 1,
        }
    }
    if dir.is_empty() || version.is_empty() {
        eprintln!("usage: release-manifest -dir <dir> -version <version> [-notes text]");
        std::process::exit(2);
    }
    match run(&dir, &version, &notes) {
        Ok(path) => println!("{path}"),
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    }
}

fn run(dir: &str, version: &str, notes: &str) -> Result<String, String> {
    let mut names: Vec<String> = Vec::new();
    let entries = fs::read_dir(dir).map_err(|e| format!("read dir: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("read dir: {e}"))?;
        let name = entry.file_name().to_string_lossy().to_string();
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        names.push(name);
    }
    names.sort();

    // The platforms keep their sorted order in the manifest: a map's random
    // order would make the file differ between two builds of one release.
    let mut platforms: BTreeMap<String, Artifact> = BTreeMap::new();
    for name in &names {
        if name == "latest.json" || name.ends_with(".sha256") {
            continue;
        }
        let Some(platform) = platform_from_archive(name) else {
            continue;
        };
        let path = Path::new(dir).join(name);
        let info = fs::metadata(&path).map_err(|e| format!("stat {name}: {e}"))?;
        let sum =
            file_sha256(path.to_string_lossy().as_ref()).map_err(|e| format!("read {name}: {e}"))?;
        let sidecar = format!("{}  {}\n", sum, name);
        let sidecar_path = format!("{}.sha256", path.display());
        let mut file =
            fs::File::create(&sidecar_path).map_err(|e| format!("write checksum: {e}"))?;
        file.write_all(sidecar.as_bytes())
            .map_err(|e| format!("write checksum: {e}"))?;
        platforms.insert(
            platform,
            Artifact {
                name: name.clone(),
                sha256: Some(sum),
                size: Some(info.len() as i64),
                url: None,
                signature_url: None,
            },
        );
    }
    if platforms.is_empty() {
        return Err("no archives found".to_string());
    }
    let manifest = Manifest {
        artifact_base: String::new(),
        version: version.to_string(),
        published_at: Some(now_rfc3339()),
        notes: if notes.is_empty() {
            None
        } else {
            Some(notes.to_string())
        },
        built_by: Some(version.to_string()),
        platforms: platforms.into_iter().collect(),
    };
    let out = manifest_to_pretty(&manifest);
    let path = Path::new(dir).join("latest.json");
    let mut file = fs::File::create(&path).map_err(|e| format!("write manifest: {e}"))?;
    file.write_all(out.as_bytes())
        .and_then(|_| file.write_all(b"\n"))
        .map_err(|e| format!("write manifest: {e}"))?;
    Ok(path.display().to_string())
}

// platform_from_archive maps an archive name to the platform key the updater
// looks up ("linux-amd64"), which is the `omega_<version>_<os>_<arch>` shape
// the release archives use.
fn platform_from_archive(name: &str) -> Option<String> {
    let stem = name
        .strip_suffix(".tar.gz")
        .or_else(|| name.strip_suffix(".zip"))?;
    let parts: Vec<&str> = stem.split('_').collect();
    let last_two = parts.get(parts.len().checked_sub(2)?..)?;
    Some(format!("{}-{}", last_two[0], last_two[1]))
}

// now_rfc3339 is the UTC timestamp in the Go spelling (second precision).
fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    let (year, month, day, hour, minute, second) = civil_from_secs(secs as i64);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, month, day, hour, minute, second
    )
}

// civil_from_secs converts a Unix timestamp to UTC calendar fields (Howard
// Hinnant's algorithm), so the crate does not need chrono.
fn civil_from_secs(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let seconds_of_day = secs.rem_euclid(86_400);
    let hour = (seconds_of_day / 3600) as u32;
    let minute = ((seconds_of_day % 3600) / 60) as u32;
    let second = (seconds_of_day % 60) as u32;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    // The era-year starts on March 1, so January and February belong to the
    // year after the one the day-of-year arithmetic produced.
    let year = year + if month <= 2 { 1 } else { 0 };
    (year, month, day, hour, minute, second)
}

// manifest_to_pretty renders the manifest the way Go's MarshalIndent does:
// two-space indent, keys in the struct's order, and the platform entries
// alphabetically (the BTreeMap above keeps that stable).
fn manifest_to_pretty(manifest: &Manifest) -> String {
    let mut out = String::from("{\n");
    out.push_str(&format!("  \"version\": {},\n", json_string(&manifest.version)));
    if let Some(published_at) = &manifest.published_at {
        out.push_str(&format!("  \"published_at\": {},\n", json_string(published_at)));
    }
    if let Some(notes) = &manifest.notes {
        out.push_str(&format!("  \"notes\": {},\n", json_string(notes)));
    }
    if let Some(built_by) = &manifest.built_by {
        out.push_str(&format!("  \"built_by\": {},\n", json_string(built_by)));
    }
    out.push_str("  \"platforms\": {");
    let entries: Vec<(&String, &Artifact)> = manifest.platforms.iter().collect();
    if entries.is_empty() {
        out.push_str("}\n}");
        return out;
    }
    out.push('\n');
    for (index, (platform, artifact)) in entries.iter().enumerate() {
        out.push_str(&format!("    {}: {{\n", json_string(platform)));
        out.push_str(&format!("      \"name\": {},\n", json_string(&artifact.name)));
        if let Some(sha256) = &artifact.sha256 {
            out.push_str(&format!("      \"sha256\": {},\n", json_string(sha256)));
        }
        if let Some(size) = artifact.size {
            out.push_str(&format!("      \"size\": {}\n", size));
        }
        out.push_str("    }");
        if index + 1 < entries.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("  }\n}");
    out
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_from_archive_reads_the_release_naming() {
        assert_eq!(
            platform_from_archive("omega_v1.4.0_linux_amd64.tar.gz").as_deref(),
            Some("linux-amd64")
        );
        assert_eq!(
            platform_from_archive("omega_v1.4.0_windows_arm64.zip").as_deref(),
            Some("windows-arm64")
        );
        assert_eq!(platform_from_archive("checksums.txt"), None);
        assert_eq!(platform_from_archive("latest.json"), None);
    }

    #[test]
    fn civil_from_secs_matches_the_calendar() {
        // 2026-12-10T00:00:00Z is 1796860800.
        let (year, month, day, hour, minute, second) = civil_from_secs(1_796_860_800);
        assert_eq!(year, 2026);
        assert_eq!(month, 12);
        assert_eq!(day, 10);
        assert_eq!((hour, minute, second), (0, 0, 0));
        // The epoch itself.
        assert_eq!(civil_from_secs(0), (1970, 1, 1, 0, 0, 0));
        // A leap day.
        assert_eq!(civil_from_secs(1_709_164_800).1, 2);
        assert_eq!(civil_from_secs(1_709_164_800).2, 29);
    }

    #[test]
    fn the_manifest_renders_in_the_go_shape() {
        let mut platforms = std::collections::HashMap::new();
        platforms.insert(
            "linux-amd64".to_string(),
            Artifact {
                name: "omega_v1.4.0_linux_amd64.tar.gz".to_string(),
                sha256: Some("ab".to_string()),
                size: Some(12),
                url: None,
                signature_url: None,
            },
        );
        let manifest = Manifest {
            artifact_base: String::new(),
            version: "1.4.0".to_string(),
            published_at: Some("2026-12-10T00:00:00Z".to_string()),
            notes: None,
            built_by: Some("1.4.0".to_string()),
            platforms,
        };
        let rendered = manifest_to_pretty(&manifest);
        assert!(rendered.starts_with("{\n  \"version\": \"1.4.0\","));
        assert!(rendered.contains("\"linux-amd64\": {\n"), "platform entry shape: {rendered}");
        assert!(rendered.contains("\"sha256\": \"ab\","));
        assert!(rendered.contains("\"size\": 12\n"));
        assert!(!rendered.contains("\"notes\""), "an absent notes must not render");
    }

    #[test]
    fn json_string_escapes() {
        assert_eq!(json_string("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    }
}