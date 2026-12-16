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
use omega_updater::manifest::{Artifact, Manifest, platform_from_archive};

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
        let sum = file_sha256(path.to_string_lossy().as_ref())
            .map_err(|e| format!("read {name}: {e}"))?;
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
        // Go tags the field `json:"notes,omitempty"`, so a release built
        // without -notes carries no notes key at all; built_by is
        // version.String() ("<version> (<commit>, <rfc3339>)"), never the raw
        // -version flag. The omitempty rule is applied by the renderer below,
        // where Go's json tag applies it.
        notes: Some(notes.to_string()),
        built_by: Some(omega_version::string()),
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

// platform_from_archive comes from omega_updater: the release tool must name
// the platforms the updater looks up, with the same rules, or a release
// builds a manifest no updater can consume.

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
    out.push_str(&format!(
        "  \"version\": {},\n",
        json_string(&manifest.version)
    ));
    if let Some(published_at) = &manifest.published_at {
        out.push_str(&format!(
            "  \"published_at\": {},\n",
            json_string(published_at)
        ));
    }
    // Go tags notes `json:"notes,omitempty"`, so a release that had no notes
    // omits the key entirely: never an empty string, which an updater would
    // then show as a blank release-notes block.
    if let Some(notes) = manifest.notes.as_deref().filter(|notes| !notes.is_empty()) {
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
        out.push_str(&format!(
            "      \"name\": {},\n",
            json_string(&artifact.name)
        ));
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
        let built_by = "1.4.0 (abc1234, 2026-12-07T12:00:00Z)".to_string();
        let manifest = Manifest {
            artifact_base: String::new(),
            version: "1.4.0".to_string(),
            published_at: Some("2026-12-10T00:00:00Z".to_string()),
            // Go tags notes omitempty, so None means no key at all.
            notes: None,
            built_by: Some(built_by.clone()),
            platforms,
        };
        let rendered = manifest_to_pretty(&manifest);
        assert!(rendered.starts_with("{\n  \"version\": \"1.4.0\","));
        assert!(
            rendered.contains("\"published_at\": \"2026-12-10T00:00:00Z\","),
            "published_at shape: {rendered}"
        );
        // The release had no notes, so the key is absent, not empty.
        assert!(
            field(&rendered, "notes").is_none(),
            "notes must be omitted when the release had none: {rendered}"
        );
        assert!(
            rendered.contains(&format!("\"built_by\": {},\n", json_string(&built_by))),
            "built_by must be version.String(), not the raw flag: {rendered}"
        );
        assert!(
            rendered.contains("\"linux-amd64\": {\n"),
            "platform entry shape: {rendered}"
        );
        assert!(rendered.contains("\"sha256\": \"ab\","));
        assert!(rendered.contains("\"size\": 12\n"));
    }

    // ---- reading the emitted document -------------------------------------
    //
    // The manifest is assembled by hand, so a test has to read it the way a
    // consumer does: parse the outer object and ask it for a field. Matching a
    // substring would pass on a `notes`-shaped string inside a platform entry,
    // and would never notice a field that is missing altogether.

    /// The top-level fields of an emitted manifest, in order. A string value
    /// arrives decoded (without its quotes); anything else keeps its raw JSON
    /// text, which is enough to tell a field that is present from a field the
    /// document does not have.
    fn top_level_fields(emitted: &str) -> Vec<(String, String)> {
        let mut fields: Vec<(String, String)> = Vec::new();
        let mut index = 0usize;
        skip_space(emitted, &mut index);
        if !emitted[index..].starts_with('{') {
            return fields;
        }
        index += 1;
        loop {
            skip_space(emitted, &mut index);
            match emitted[index..].chars().next() {
                None | Some('}') => return fields,
                Some(',') => index += 1,
                Some('"') => {
                    let Some(key) = read_string(emitted, &mut index) else {
                        return fields;
                    };
                    skip_space(emitted, &mut index);
                    if !emitted[index..].starts_with(':') {
                        return fields;
                    }
                    index += 1;
                    let start = index;
                    if skip_value(emitted, &mut index).is_none() {
                        return fields;
                    }
                    fields.push((key, read_value(&emitted[start..index])));
                }
                Some(_) => return fields,
            }
        }
    }

    /// One field of an emitted manifest, or None when the document has no such
    /// key.
    fn field(emitted: &str, key: &str) -> Option<String> {
        top_level_fields(emitted)
            .into_iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    fn next_char(text: &str, index: &mut usize) -> Option<char> {
        let ch = text[*index..].chars().next()?;
        *index += ch.len_utf8();
        Some(ch)
    }

    fn skip_space(text: &str, index: &mut usize) {
        while let Some(ch) = text[*index..].chars().next() {
            if !ch.is_whitespace() {
                return;
            }
            *index += ch.len_utf8();
        }
    }

    /// Reads a JSON string starting at `index`, which must sit on the opening
    /// quote, and leaves `index` just past the closing one.
    fn read_string(text: &str, index: &mut usize) -> Option<String> {
        if !text[*index..].starts_with('"') {
            return None;
        }
        *index += 1;
        let mut out = String::new();
        loop {
            let ch = next_char(text, index)?;
            match ch {
                '"' => return Some(out),
                '\\' => {
                    let escaped = next_char(text, index)?;
                    match escaped {
                        '"' | '\\' | '/' => out.push(escaped),
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'r' => out.push('\r'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'u' => {
                            let code = text.get(*index..*index + 4)?;
                            *index += 4;
                            out.push(char::from_u32(u32::from_str_radix(code, 16).ok()?)?);
                        }
                        _ => return None,
                    }
                }
                ch => out.push(ch),
            }
        }
    }

    /// Steps over one JSON value, leaving `index` just past it.
    fn skip_value(text: &str, index: &mut usize) -> Option<()> {
        skip_space(text, index);
        match text[*index..].chars().next()? {
            '"' => {
                read_string(text, index)?;
            }
            '{' | '[' => {
                *index += 1;
                let mut depth = 1usize;
                while depth > 0 {
                    match text[*index..].chars().next()? {
                        // A brace or bracket inside a string is text, not
                        // structure, so the string is read whole.
                        '"' => {
                            read_string(text, index)?;
                        }
                        '{' | '[' => {
                            *index += 1;
                            depth += 1;
                        }
                        '}' | ']' => {
                            *index += 1;
                            depth -= 1;
                        }
                        ch => *index += ch.len_utf8(),
                    }
                }
            }
            't' | 'f' | 'n' => {
                while let Some(ch) = text[*index..].chars().next() {
                    if !ch.is_ascii_alphabetic() {
                        break;
                    }
                    *index += 1;
                }
            }
            ch if ch.is_ascii_digit() || ch == '-' => {
                while let Some(ch) = text[*index..].chars().next() {
                    if ch.is_ascii_digit() || matches!(ch, '-' | '+' | '.' | 'e' | 'E') {
                        *index += ch.len_utf8();
                    } else {
                        break;
                    }
                }
            }
            _ => return None,
        }
        Some(())
    }

    fn read_value(raw: &str) -> String {
        let mut index = 0usize;
        skip_space(raw, &mut index);
        match read_string(raw, &mut index) {
            Some(text) if index == raw.len() => text,
            _ => raw.to_string(),
        }
    }

    #[test]
    fn a_manifest_with_notes_renders_them() {
        let manifest = Manifest {
            artifact_base: String::new(),
            version: "1.4.0".to_string(),
            published_at: None,
            notes: Some("- hardened the updater".to_string()),
            built_by: None,
            platforms: std::collections::HashMap::new(),
        };
        let rendered = manifest_to_pretty(&manifest);
        assert_eq!(
            field(&rendered, "notes").as_deref(),
            Some("- hardened the updater"),
            "the notes the release carried must render: {rendered}"
        );
    }

    #[test]
    fn an_empty_notes_string_is_omitted_like_an_absent_one() {
        // Go's omitempty treats "" and a missing value alike, so `-notes ""`
        // is a release without notes.
        let manifest = Manifest {
            artifact_base: String::new(),
            version: "1.4.0".to_string(),
            published_at: None,
            notes: Some(String::new()),
            built_by: None,
            platforms: std::collections::HashMap::new(),
        };
        let rendered = manifest_to_pretty(&manifest);
        assert!(
            field(&rendered, "notes").is_none(),
            "an empty notes must not render as an empty string: {rendered}"
        );
    }

    // ---- the release end to end -------------------------------------------
    //
    // The flag decides what the document carries, so the flag is exercised
    // through `run`: a release directory with one archive in it, then the
    // latest.json it wrote, read back the way a consumer reads it.

    /// A release directory holding one archive, so `run` has something to
    /// checksum; the caller removes it when it is done.
    fn release_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("omega-manifest-{tag}-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("release dir");
        fs::write(
            dir.join("omega_v1.4.0_linux_amd64.tar.gz"),
            b"archive bytes",
        )
        .expect("the archive");
        dir
    }

    #[test]
    fn a_release_without_notes_carries_no_notes_key() {
        // The flag absent, and the flag given an empty value, read the same to
        // the manifest: Go's omitempty drops both.
        for (tag, notes) in [("absent", ""), ("empty", "")] {
            let dir = release_dir(tag);
            let path = run(dir.to_str().expect("release dir"), "1.4.0", notes).expect("manifest");
            let emitted = fs::read_to_string(&path).expect("the emitted manifest");
            assert!(
                field(&emitted, "notes").is_none(),
                "-notes {tag} must leave the key out: {emitted}"
            );
            assert_eq!(field(&emitted, "version").as_deref(), Some("1.4.0"));
            assert!(
                field(&emitted, "platforms").is_some(),
                "the platform entries must still render: {emitted}"
            );
            fs::remove_dir_all(&dir).expect("release dir removed");
        }
    }

    #[test]
    fn a_release_with_notes_carries_them() {
        let dir = release_dir("with-notes");
        let path = run(
            dir.to_str().expect("release dir"),
            "1.4.0",
            "- fixed a crash",
        )
        .expect("manifest");
        let emitted = fs::read_to_string(&path).expect("the emitted manifest");
        assert_eq!(
            field(&emitted, "notes").as_deref(),
            Some("- fixed a crash"),
            "the notes the release carried must be written: {emitted}"
        );
        fs::remove_dir_all(&dir).expect("release dir removed");
    }

    #[test]
    fn json_string_escapes() {
        assert_eq!(json_string("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    }
}
