//! Reads, merges and writes the settings overlay.
//!
//! Ported from `omega/internal/settings/overlay.go` (`ReadOverlay`,
//! `Settings.MergeOverlay`, `restoreFamilyIdentity`, `WriteOverlay`,
//! `writeFileAtomic`).
//!
//! The overlay is the file exactly as the user wrote it: it is not merged
//! with the defaults, so a key that is absent from the file is simply
//! absent. That is what makes `config unset` able to remove a key (the
//! default applies again) without baking the other defaults into the file.
//!
//! A missing file yields an empty document and no error; a malformed file is
//! an error, because the caller must not overwrite something it cannot read.
//!
//! The Go file imports `omega/internal/fsx` for `fsx.Replace`; the Rust port
//! uses `std::fs::rename`, which has the same replace semantics on Unix and
//! Windows (this crate is dependency-free, `omega-fsx` is a later
//! milestone's crate and adding the edge now would create a cycle between
//! two M1/M2 crates).

use std::fs;

use crate::decode::decode_settings;
use crate::duration::Duration;
use crate::json::{self, Json};
use crate::load::{normalize, write_file_atomic};
use crate::settings::{Family, Settings};

/// Reads the settings file as a generic JSON document.
///
/// Ported from `omega/internal/settings/overlay.go` (`ReadOverlay`).
pub fn read_overlay(path: &str) -> Result<Json, String> {
    let data = match fs::read(path) {
        Ok(data) => data,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Json::Object(Vec::new()));
        }
        Err(error) => return Err(format!("read settings {}: {}", path, error)),
    };
    if data.iter().all(u8::is_ascii_whitespace) {
        return Ok(Json::Object(Vec::new()));
    }
    let document = json::parse(&data).map_err(|error| format!("settings {}: {}", path, error))?;
    match document {
        Json::Object(_) => Ok(document),
        Json::Null => Ok(Json::Object(Vec::new())),
        _ => Err(format!("settings {}: not a JSON object", path)),
    }
}

impl Settings {
    /// Decodes an overlay document on top of the receiver and returns the
    /// effective settings: the file's values win over the base, the result
    /// is normalized and validated.
    ///
    /// The decoder rejects unknown fields, so a typo in the file fails
    /// loudly instead of being silently ignored.
    ///
    /// Ported from `omega/internal/settings/overlay.go`
    /// (`Settings.MergeOverlay`).
    pub fn merge_overlay(&self, document: &Json) -> Result<Settings, String> {
        let document = match document {
            Json::Object(entries) if entries.is_empty() => Json::Object(Vec::new()),
            other => other.clone(),
        };
        // The incoming families were resolved by prefix at Load time; keep
        // them so the positional array decode below cannot hand one family
        // another family's endpoint.
        let incoming = self.providers.families.clone();
        let mut merged = self.clone();
        if let Json::Object(_) = document {
            decode_settings(&mut merged, &document)
                .map_err(|error| format!("settings overlay: {}", error))?;
        }
        restore_family_identity(&mut merged, &incoming);
        normalize(&mut merged);
        if let Some(problems) = merged.validate() {
            return Err(problems);
        }
        Ok(merged)
    }
}

/// Re-anchors every decoded family on the family with the same prefix from
/// the pre-overlay settings: the decoded entry keeps the overlay's explicit
/// values, and the anchor supplies whatever the overlay left at its zero
/// value, so an untouched field never falls back to another family's value
/// or to zero.
///
/// Ported from `omega/internal/settings/overlay.go`
/// (`restoreFamilyIdentity`).
fn restore_family_identity(settings: &mut Settings, incoming: &[Family]) {
    let mut by_prefix: std::collections::BTreeMap<String, Family> =
        std::collections::BTreeMap::new();
    for family in incoming {
        by_prefix.insert(
            crate::load::normalized_prefix(&family.prefix),
            family.clone(),
        );
    }
    let count = settings.providers.families.len();
    for index in 0..count {
        let key = crate::load::normalized_prefix(&settings.providers.families[index].prefix);
        let Some(anchor) = by_prefix.get(&key).cloned() else {
            continue;
        };
        let mut merged = settings.providers.families[index].clone();
        if merged.display_name.is_empty() {
            merged.display_name = anchor.display_name.clone();
        }
        if merged.key_prefix.is_empty() {
            merged.key_prefix = anchor.key_prefix.clone();
        }
        if merged.base_url.is_empty() {
            merged.base_url = anchor.base_url.clone();
        }
        if merged.client_base_url.is_empty() {
            merged.client_base_url = anchor.client_base_url.clone();
        }
        if merged.primary.is_empty() {
            merged.primary = anchor.primary.clone();
        }
        if merged.small.is_empty() {
            merged.small = anchor.small.clone();
        }
        if merged.legacy_glob.is_empty() {
            merged.legacy_glob = anchor.legacy_glob.clone();
        }
        if merged.reasoning_effort.is_empty() {
            merged.reasoning_effort = anchor.reasoning_effort.clone();
        }
        if merged.tier_url.is_empty() {
            merged.tier_url = anchor.tier_url.clone();
        }
        if merged.wire_api.is_empty() {
            merged.wire_api = anchor.wire_api.clone();
        }
        if !merged.free_only {
            merged.free_only = anchor.free_only;
        }
        if !merged.enabled {
            merged.enabled = anchor.enabled;
        }
        if !merged.bare_first_id {
            merged.bare_first_id = anchor.bare_first_id;
        }
        if !merged.use_global_base_url {
            merged.use_global_base_url = anchor.use_global_base_url;
        }
        if !merged.free_suffix {
            merged.free_suffix = anchor.free_suffix;
        }
        if !merged.has_pricing {
            merged.has_pricing = anchor.has_pricing;
        }
        if !merged.free_models_field {
            merged.free_models_field = anchor.free_models_field;
        }
        if merged.default_max_tokens == 0 {
            merged.default_max_tokens = anchor.default_max_tokens;
        }
        settings.providers.families[index] = merged;
    }
    let _ = Duration(0);
}

/// Writes an overlay document to path with the same guarantees as `save`:
/// atomic replacement, 0600 file mode and a 0700 parent directory.
///
/// Unlike `save` it does not add the defaults: the document is written
/// exactly as given, so editing one key never materializes the rest of the
/// surface.
///
/// Ported from `omega/internal/settings/overlay.go` (`WriteOverlay`).
pub fn write_overlay(path: &str, document: &Json) -> Result<(), String> {
    let mut out = json::marshal_indent_sorted(document).into_bytes();
    out.push(b'\n');
    write_file_atomic(path, &out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defaults::defaults_for;
    use crate::duration::Duration;

    fn lookup_from<'a>(pairs: &'a [(&str, &str)]) -> impl Fn(&str) -> String + 'a {
        move |key: &str| {
            pairs
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value.to_string())
                .unwrap_or_default()
        }
    }

    #[test]
    fn read_overlay_reports_a_missing_file_as_empty() {
        let overlay = read_overlay("/nonexistent/omega/settings.json").expect("overlay");
        assert_eq!(overlay, Json::Object(Vec::new()));
    }

    #[test]
    fn merge_overlay_keeps_the_absent_keys() {
        let base = defaults_for("/home/test", &|_: &str| String::new());
        let document = json::parse(br#"{"logging":{"level":"debug"}}"#).expect("parse");
        let merged = base.merge_overlay(&document).expect("merge");
        assert_eq!(merged.logging.level, "debug");
        // A key the file does not carry stays at the base value.
        assert_eq!(merged.auto_services.concurrency, 3);
        assert_eq!(merged.media_fix.threshold, 2);
        assert!(
            base.merge_overlay(&json::parse(br#"{"autoservices":{"nope":1}}"#).unwrap())
                .is_err()
        );
    }

    #[test]
    fn merge_overlay_restores_family_identity() {
        let base = defaults_for("/home/test", &|_: &str| String::new());
        // A partial TOKENHARBOR entry must not inherit NVIDIA's fields.
        let document = json::parse(
            br#"{"providers":{"families":[{"prefix":"TOKENHARBOR","display_name":"Token Harbor","key_prefix":"thk_"}]}}"#,
        )
        .expect("parse");
        let merged = base.merge_overlay(&document).expect("merge");
        assert_eq!(merged.providers.families.len(), 1);
        let family = &merged.providers.families[0];
        assert_eq!(family.base_url, "https://tokenharbor.ai/v1");
        assert!(family.has_pricing);
        assert_eq!(family.wire_api, "responses");
        assert_eq!(family.default_max_tokens, 128000);
        assert_eq!(family.tier_url, "https://tokenharbor.ai/api/cli/free-tier");
    }

    #[test]
    fn write_overlay_is_sorted_and_atomic() {
        let dir =
            std::env::temp_dir().join(format!("omega-settings-overlay-{}", std::process::id()));
        let path = dir.join("settings.json");
        let document = json::parse(br#"{"b":1,"a":{"z":true}}"#).expect("parse");
        write_overlay(path.to_str().expect("path"), &document).expect("write");
        let text = fs::read_to_string(&path).expect("read");
        // Go marshals a map with sorted keys.
        assert!(
            text.find("\"a\"").unwrap() < text.find("\"b\"").unwrap(),
            "{text}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn merge_overlay_validates_the_result() {
        let base = defaults_for("/home/test", &|_: &str| String::new());
        let document = json::parse(br#"{"logging":{"level":"loud"}}"#).expect("parse");
        let error = base.merge_overlay(&document).expect_err("must fail");
        assert!(error.contains("logging.level"), "{error}");
        let document = json::parse(br#"{"update":{"enable":true}}"#).expect("parse");
        assert!(base.merge_overlay(&document).is_err());
        let _ = lookup_from(&[("HOME", "/home/test")]);
        let _ = Duration(0);
    }
}
