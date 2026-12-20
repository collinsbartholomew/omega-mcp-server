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
        restore_family_identity(&mut merged, &incoming, &overlay_family_rows(&document));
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
/// "Left at its zero value" is decided by whether the overlay ROW carries
/// the key, never by the decoded value: `decode_family` starts every entry
/// from a zero `Family`, so a row that writes `"enabled": false` and a row
/// that writes no `enabled` at all both decode to `false`, and only the row
/// tells an operator who is disabling a family apart from one who never
/// mentioned it. [`load::apply_family_defaults`] resolves the file the same
/// way, so the two paths agree.
///
/// Ported from `omega/internal/settings/overlay.go`
/// (`restoreFamilyIdentity`).
fn restore_family_identity(
    settings: &mut Settings,
    incoming: &[Family],
    rows: &[&[(String, Json)]],
) {
    let mut by_prefix: std::collections::BTreeMap<String, Family> =
        std::collections::BTreeMap::new();
    for family in incoming {
        by_prefix.insert(
            crate::load::normalized_prefix(&family.prefix),
            family.clone(),
        );
    }
    let mut merged_all = std::mem::take(&mut settings.providers.families);
    for (index, family) in merged_all.iter_mut().enumerate() {
        let key = crate::load::normalized_prefix(&family.prefix);
        let Some(anchor) = by_prefix.get(&key).cloned() else {
            continue;
        };
        // The decoder replaces the array as a whole unit and keeps the
        // document's order, so the row at this index is this family's; a row
        // that names a different prefix is not this family's and is not
        // trusted, leaving the zero test as the only evidence.
        let row = rows.get(index).copied().filter(|row| {
            row.iter().any(|(name, value)| {
                name == "prefix" && value.as_str() == Some(family.prefix.as_str())
            })
        });
        let mut merged = family.clone();
        if !names_key(row, "display_name") && merged.display_name.is_empty() {
            merged.display_name = anchor.display_name.clone();
        }
        if !names_key(row, "key_prefix") && merged.key_prefix.is_empty() {
            merged.key_prefix = anchor.key_prefix.clone();
        }
        if !names_key(row, "base_url") && merged.base_url.is_empty() {
            merged.base_url = anchor.base_url.clone();
        }
        if !names_key(row, "client_base_url") && merged.client_base_url.is_empty() {
            merged.client_base_url = anchor.client_base_url.clone();
        }
        if !names_key(row, "primary") && merged.primary.is_empty() {
            merged.primary = anchor.primary.clone();
        }
        if !names_key(row, "small") && merged.small.is_empty() {
            merged.small = anchor.small.clone();
        }
        if !names_key(row, "legacy_glob") && merged.legacy_glob.is_empty() {
            merged.legacy_glob = anchor.legacy_glob.clone();
        }
        if !names_key(row, "reasoning_effort") && merged.reasoning_effort.is_empty() {
            merged.reasoning_effort = anchor.reasoning_effort.clone();
        }
        if !names_key(row, "tier_url") && merged.tier_url.is_empty() {
            merged.tier_url = anchor.tier_url.clone();
        }
        if !names_key(row, "wire_api") && merged.wire_api.is_empty() {
            merged.wire_api = anchor.wire_api.clone();
        }
        if !names_key(row, "free_marker") && merged.free_marker.is_empty() {
            merged.free_marker = anchor.free_marker.clone();
        }
        // An empty key header means the default `Authorization: Bearer`, so
        // an overlay row that leaves it out must not wipe the family's own
        // header name: the anchor supplies it, and the headers map anchors
        // the same way (an absent map means "the family's own", never
        // "no headers at all").
        if !names_key(row, "api_key_header") && merged.api_key_header.is_empty() {
            merged.api_key_header = anchor.api_key_header.clone();
        }
        if !names_key(row, "extra_headers") && merged.extra_headers.is_empty() {
            merged.extra_headers = anchor.extra_headers.clone();
        }
        if !names_key(row, "free_only") && !merged.free_only {
            merged.free_only = anchor.free_only;
        }
        if !names_key(row, "enabled") && !merged.enabled {
            merged.enabled = anchor.enabled;
        }
        if !names_key(row, "bare_first_id") && !merged.bare_first_id {
            merged.bare_first_id = anchor.bare_first_id;
        }
        if !names_key(row, "use_global_base_url") && !merged.use_global_base_url {
            merged.use_global_base_url = anchor.use_global_base_url;
        }
        if !names_key(row, "free_suffix") && !merged.free_suffix {
            merged.free_suffix = anchor.free_suffix;
        }
        if !names_key(row, "has_pricing") && !merged.has_pricing {
            merged.has_pricing = anchor.has_pricing;
        }
        if !names_key(row, "free_models_field") && !merged.free_models_field {
            merged.free_models_field = anchor.free_models_field;
        }
        if !names_key(row, "default_max_tokens") && merged.default_max_tokens == 0 {
            merged.default_max_tokens = anchor.default_max_tokens;
        }
        *family = merged;
    }
    settings.providers.families = merged_all;
    let _ = Duration(0);
}

/// The raw `providers.families` rows of an overlay document, in document
/// order — the only place the difference between an explicit zero and an
/// absent key survives the decode. An overlay that does not carry the array
/// (or carries it as something else) yields no rows, and every family keeps
/// the value-based anchoring it had.
fn overlay_family_rows(document: &Json) -> Vec<&[(String, Json)]> {
    match child(document, "providers").and_then(|providers| child(providers, "families")) {
        Some(Json::Array(items)) => items.iter().filter_map(Json::as_object).collect(),
        _ => Vec::new(),
    }
}

/// Reports whether the overlay row names this key. A family with no row
/// names nothing, so the zero test still supplies the anchor.
fn names_key(row: Option<&[(String, Json)]>, name: &str) -> bool {
    row.is_some_and(|entries| has_key(entries, name))
}

/// Reports whether an object carries this key. The decoder matches a key
/// exactly and then case-insensitively, because Go's `encoding/json` does,
/// so the presence test has to accept both spellings: a row written
/// `"Enabled": false` is a key the decoder read, and calling it absent would
/// put the operator's `false` straight back.
fn has_key(entries: &[(String, Json)], name: &str) -> bool {
    entries
        .iter()
        .any(|(key, _)| key == name || key.eq_ignore_ascii_case(name))
}

/// The value of `name` inside an object, with the decoder's spelling rule.
fn child<'a>(value: &'a Json, name: &str) -> Option<&'a Json> {
    let entries = value.as_object()?;
    entries
        .iter()
        .find(|(key, _)| key == name)
        .or_else(|| entries.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)))
        .map(|(_, value)| value)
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

    /// An operator who writes `"enabled": false` is turning a family off,
    /// and the overlay must not quietly turn it back on. A decoded zero and
    /// an absent key are the same value, so the row is the only evidence
    /// that distinguishes the two.
    #[test]
    fn merge_overlay_keeps_the_explicit_zeroes() {
        let base = defaults_for("/home/test", &|_: &str| String::new());
        let merged = base
            .merge_overlay(&json_doc(
                r#"{"providers":{"families":[{"prefix":"TOKENHARBOR","enabled":false,"free_only":false,"default_max_tokens":0}]}}"#,
            ))
            .expect("merge");
        let family = &merged.providers.families[0];
        assert!(
            !family.enabled,
            "an explicit false must not be re-anchored to true"
        );
        assert_eq!(family.default_max_tokens, 0, "an explicit 0 must hold");
        // Every key the row leaves out still anchors on the family itself.
        assert_eq!(family.base_url, "https://tokenharbor.ai/v1");
        assert!(family.has_pricing);

        // The spelling the decoder reads counts as naming the key: Go's
        // `encoding/json` matches a field case-insensitively, so a hand-edited
        // `"Enabled": false` is a `false` the operator wrote.
        let merged = base
            .merge_overlay(&json_doc(
                r#"{"providers":{"families":[{"prefix":"TOKENHARBOR","Enabled":false}]}}"#,
            ))
            .expect("merge");
        assert!(!merged.providers.families[0].enabled);
    }

    /// The marker merges like every other family field: an overlay row that
    /// names one takes that value, and a row that leaves it out keeps the
    /// value the base settings carry (NVIDIA's "" above all).
    #[test]
    fn merge_overlay_merges_the_free_marker() {
        let base = defaults_for("/home/test", &|_: &str| String::new());
        let nvidia = |settings: &Settings| {
            settings
                .providers
                .families
                .iter()
                .find(|family| family.prefix == "NVIDIA")
                .expect("nvidia family")
                .free_marker
                .clone()
        };

        // An explicit value wins.
        let merged = base
            .merge_overlay(&json_doc(
                r#"{"providers":{"families":[{"prefix":"NVIDIA","free_marker":"-free"}]}}"#,
            ))
            .expect("merge");
        assert_eq!(nvidia(&merged), "-free");

        // A row that leaves the marker out keeps the base value.
        let merged = base
            .merge_overlay(&json_doc(
                r#"{"providers":{"families":[{"prefix":"NVIDIA","enabled":true}]}}"#,
            ))
            .expect("merge");
        assert_eq!(nvidia(&merged), "");

        // The default family's marker survives a merge that does not
        // mention it at all.
        let merged = base
            .merge_overlay(&json_doc(r#"{"logging":{"level":"debug"}}"#))
            .expect("merge");
        assert_eq!(
            merged
                .providers
                .families
                .iter()
                .find(|family| family.prefix == "TOKENHARBOR")
                .expect("tokenharbor family")
                .free_marker,
            ":free"
        );
    }

    /// The key header and the extra headers merge like every other family
    /// field: an overlay row that leaves them out keeps the base family's
    /// auth shape, and a row that names its own wins over the anchor's.
    #[test]
    fn merge_overlay_merges_the_key_header_and_extra_headers() {
        let mut base = defaults_for("/home/test", &|_: &str| String::new());
        let anchor = base
            .providers
            .families
            .iter_mut()
            .find(|family| family.prefix == "NVIDIA")
            .expect("nvidia family");
        anchor.api_key_header = "x-api-key".to_string();
        anchor.extra_headers.insert(
            "User-Agent".to_string(),
            "claude-cli/2.1.258 (external, sdk-cli)".to_string(),
        );

        let nvidia = |settings: &Settings| {
            settings
                .providers
                .families
                .iter()
                .find(|family| family.prefix == "NVIDIA")
                .expect("nvidia family")
                .clone()
        };

        // An explicit value wins over the anchor's.
        let merged = base
            .merge_overlay(&json_doc(
                r#"{"providers":{"families":[{"prefix":"NVIDIA","api_key_header":"x-goog-api-key"}]}}"#,
            ))
            .expect("merge");
        let family = nvidia(&merged);
        assert_eq!(family.api_key_header, "x-goog-api-key");
        assert_eq!(family.extra_headers.len(), 1);

        // A row that leaves both out keeps the anchor's: an empty key header
        // means the default, so the family must not lose its own header.
        let merged = base
            .merge_overlay(&json_doc(
                r#"{"providers":{"families":[{"prefix":"NVIDIA","enabled":true}]}}"#,
            ))
            .expect("merge");
        let family = nvidia(&merged);
        assert_eq!(family.api_key_header, "x-api-key");
        assert_eq!(
            family.extra_headers["User-Agent"],
            "claude-cli/2.1.258 (external, sdk-cli)"
        );

        // A merge that does not mention the family at all keeps it whole.
        let merged = base
            .merge_overlay(&json_doc(r#"{"logging":{"level":"debug"}}"#))
            .expect("merge");
        let family = nvidia(&merged);
        assert_eq!(family.api_key_header, "x-api-key");
        assert_eq!(family.extra_headers.len(), 1);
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

    /// Removes a dotted key from a nested document, modelling `config unset`.
    /// Missing keys are a no-op: unsetting something that was never set must
    /// not be an error.
    fn delete_dotted(doc: &mut Json, dotted: &str) {
        let parts: Vec<&str> = dotted.split('.').collect();
        let mut current = doc;
        for (i, part) in parts.iter().enumerate() {
            let Json::Object(entries) = current else {
                return;
            };
            if i == parts.len() - 1 {
                entries.retain(|(key, _)| key != part);
                return;
            }
            let Some((_, value)) = entries.iter_mut().find(|(key, _)| key == part) else {
                return;
            };
            current = value;
        }
    }

    fn json_doc(text: &str) -> Json {
        json::parse(text.as_bytes()).expect("parse")
    }

    /// The set/unset matrix from `overlay_test.go`: the whole surface of
    /// `config set` and `config unset` in one table.
    #[test]
    fn overlay_set_unset_table() {
        let base = defaults_for("/home/test", &|_: &str| String::new());
        let default_interval = base.auto_services.interval;

        let overlaid = |doc: Json| base.merge_overlay(&doc).expect("merge");

        // set a known path
        let merged = overlaid(json_doc(r#"{"autoservices":{"interval":"5m"}}"#));
        assert_eq!(
            merged.auto_services.interval,
            Duration(5 * 60 * 1_000_000_000)
        );

        // set a list element path
        let merged = overlaid(json_doc(
            r#"{"media_fix":{"db_roots":["/sessions/one","/sessions/two"]}}"#,
        ));
        assert_eq!(
            merged.media_fix.db_roots,
            vec!["/sessions/one", "/sessions/two"]
        );

        // set a free-form providers.accounts key
        let merged = overlaid(json_doc(
            r#"{"providers":{"accounts":{"NVIDIA_AGENT_1":"nvapi-1=sk-live"}}}"#,
        ));
        assert_eq!(
            merged
                .providers
                .accounts
                .get("NVIDIA_AGENT_1")
                .map(String::as_str),
            Some("nvapi-1=sk-live")
        );

        // unset an existing key: the default applies again
        let mut doc = json_doc(r#"{"autoservices":{"interval":"5m"}}"#);
        delete_dotted(&mut doc, "autoservices.interval");
        let merged = overlaid(doc);
        assert_eq!(merged.auto_services.interval, default_interval);

        // unset a missing key is a no-op
        let mut doc = json_doc(r#"{"autoservices":{"interval":"5m"}}"#);
        delete_dotted(&mut doc, "media_fix.threshold");
        let merged = overlaid(doc);
        assert_eq!(
            merged.auto_services.interval,
            Duration(5 * 60 * 1_000_000_000)
        );
        assert_eq!(merged.media_fix.threshold, 2);

        // restoreFamilyIdentity keeps the overlaid identity fields and anchors
        // the rest on the default family with the same prefix.
        let merged = overlaid(json_doc(
            r#"{"providers":{"families":[{"prefix":"NVIDIA","primary":"nvidia/custom-model","display_name":"Overlaid"}]}}"#,
        ));
        let nvidia = merged
            .providers
            .families
            .iter()
            .find(|family| family.prefix == "NVIDIA")
            .expect("NVIDIA family");
        let anchor = &base.providers.families[0];
        assert_eq!(nvidia.primary, "nvidia/custom-model");
        assert_eq!(nvidia.display_name, "Overlaid");
        assert_eq!(nvidia.base_url, anchor.base_url);
        assert_eq!(nvidia.key_prefix, anchor.key_prefix);
        assert!(nvidia.enabled, "enabled should remain anchored true");
    }

    #[test]
    fn read_overlay_reports_malformed_and_empty() {
        let dir = crate::testutil::temp_dir("overlay-read");
        let malformed = dir.join("malformed.json");
        std::fs::write(&malformed, b"{not valid json").expect("write malformed");
        assert!(read_overlay(malformed.to_str().expect("path")).is_err());

        let empty = dir.join("empty.json");
        std::fs::write(&empty, b"   \n").expect("write empty");
        let doc = read_overlay(empty.to_str().expect("path")).expect("whitespace file is empty");
        assert_eq!(doc, Json::Object(Vec::new()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_overlay_then_read_round_trip() {
        let dir = crate::testutil::temp_dir("overlay-roundtrip");
        let path = dir.join("settings.json");
        let doc = json::parse(
            br#"{"autoservices":{"interval":"5m","concurrency":4},"media_fix":{"threshold":3},"providers":{"accounts":{"NVIDIA_AGENT_1":"nvapi-1=sk-live"}}}"#,
        )
        .expect("parse");
        write_overlay(path.to_str().expect("path"), &doc).expect("write");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("stat").permissions().mode();
            assert_eq!(mode & 0o077, 0, "overlay file is readable by group/others");
        }
        let got = read_overlay(path.to_str().expect("path")).expect("read back");
        assert_eq!(
            json::marshal_indent_sorted(&got),
            json::marshal_indent_sorted(&doc)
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
