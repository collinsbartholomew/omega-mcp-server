//! Model-data loading: the file the registry is built from, and the notes a
//! load produces when it has to fix an entry.
//!
//! The file is **data, not code** (AGENTS.md rule 39). Adding a model is an
//! edit to the data file, never a branch in this crate, and a provider family
//! is a settings entry (rule 8): this loader never invents a family.
//!
//! The file is a JSON document holding a list of entries, either bare or under
//! a `models` key:
//!
//! ```json
//! {
//!   "models": [
//!     {
//!       "id": "nvidia/moonshotai/kimi-k3.1-pro",
//!       "upstream_id": "moonshotai/kimi-k3.1-pro",
//!       "category": "chat",
//!       "context_window": 262144,
//!       "input": {"image": "yes", "max_attachments": 8},
//!       "free": "yes"
//!     }
//!   ]
//! }
//! ```
//!
//! Anything the loader had to change is reported in a [`LoadNote`] rather than
//! silently applied: an operator reading the notes learns that their file had
//! a repeated prefix, a duplicate, or an entry whose family the settings do
//! not know. A note is a diagnostic, never a reason to drop an entry unless
//! the entry genuinely cannot be placed.

use std::path::Path;

use serde::Deserialize;

use crate::served::{family_of, normalize_served_id};
use crate::types::{
    AccessType, Capability, EndpointInfo, HealthInfo, InputSupport, LoadNote, LoadNoteKind,
    ModelCategory, ModelEntry, ModelLimits, OutputInfo, ProductionInfo, ReasoningInfo, Registry,
    Support,
};

/// The whole document: entries under a `models` key, or a bare list (a bare
/// list is the natural way to write the file by hand, and YAML reads a
/// sequence as the whole document rather than as a struct).
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Document {
    Wrapped { models: Vec<Entry> },
    Bare(Vec<Entry>),
}

impl Document {
    /// The entries either shape holds.
    fn entries(&self) -> &[Entry] {
        match self {
            Document::Wrapped { models } => models,
            Document::Bare(entries) => entries,
        }
    }
}

/// One entry as the file spells it. Only the id is required: a data file is
/// written by hand, and a missing optional field must read as "unknown" rather
/// than as a zero the tool would then report as fact.
#[derive(Debug, Deserialize)]
struct Entry {
    id: String,
    #[serde(default)]
    upstream_id: String,
    #[serde(default)]
    provider: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    capabilities: Vec<String>,
    #[serde(default)]
    context_window: i64,
    #[serde(default)]
    max_output_tokens: i64,
    #[serde(default)]
    input: InputFile,
    #[serde(default)]
    reasoning: ReasoningFile,
    #[serde(default)]
    free: String,
    #[serde(default)]
    base_url: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    auth_type: String,
    #[serde(default)]
    max_input_tokens: Option<i64>,
    #[serde(default)]
    max_duration_sec: Option<i64>,
    #[serde(default)]
    max_resolution: String,
    #[serde(default)]
    rate_limit_rpm: Option<i64>,
    #[serde(default)]
    approved: bool,
}

/// The input modalities and attachment count, from the file.
#[derive(Debug, Deserialize, Default)]
struct InputFile {
    #[serde(default)]
    image: String,
    #[serde(default)]
    video: String,
    #[serde(default)]
    audio: String,
    #[serde(default)]
    max_attachments: Option<u32>,
}

/// The reasoning-effort surface, from the file.
#[derive(Debug, Deserialize, Default)]
struct ReasoningFile {
    #[serde(default)]
    supported: bool,
    #[serde(default)]
    efforts: Vec<String>,
    #[serde(default)]
    default_effort: String,
}

/// Loads the model-data file into a registry, returning the registry and every
/// note the load produced.
///
/// A missing file is an error (the caller asked for a registry) and a
/// malformed one names the parse failure. An entry that cannot be placed is
/// reported as a note while the rest of the file still loads, so one bad row
/// never takes the whole catalogue down.
pub fn load_registry(path: &Path) -> Result<(Registry, Vec<LoadNote>), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("read model data {}: {}", path.display(), error))?;
    load_registry_text(&text)
}

/// The pure part of [`load_registry`], so a test needs no file at all.
pub fn load_registry_text(text: &str) -> Result<(Registry, Vec<LoadNote>), String> {
    let document: Document = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let registry = Registry::default();
    let mut notes: Vec<LoadNote> = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    for entry in document.entries() {
        // The family the entry claims, from its own id: the loader never
        // guesses a family the settings do not declare.
        let Some(family) = family_of(&entry.id) else {
            notes.push(LoadNote {
                id: entry.id.clone(),
                kind: LoadNoteKind::UnknownFamily,
                detail: format!(
                    "{id} carries no <family>/<model> prefix",
                    id = entry.id.trim()
                ),
            });
            continue;
        };
        let family = family.to_string();

        // The served id, normalised: a repeated prefix, stray slashes and
        // surrounding whitespace are fixed, and the fix is reported.
        let claimed = entry.id.trim().to_string();
        let normalised = normalize_served_id(&claimed);
        if normalised != claimed {
            notes.push(LoadNote {
                id: claimed.clone(),
                kind: LoadNoteKind::NormalisedId,
                detail: format!("served id normalised from {claimed} to {normalised}"),
            });
        }

        // A duplicate is the second entry's problem: the first one wins, so a
        // client config never carries the same model twice.
        if seen.contains(&normalised) {
            notes.push(LoadNote {
                id: normalised.clone(),
                kind: LoadNoteKind::Duplicate,
                detail: format!("{normalised} is already registered; this entry was dropped"),
            });
            continue;
        }
        seen.push(normalised.clone());

        // The upstream id is the family prefix removed, unless the file states
        // one explicitly (which is what a nested upstream needs).
        let upstream_id = if entry.upstream_id.trim().is_empty() {
            crate::served::upstream_of(&normalised).to_string()
        } else {
            entry.upstream_id.trim().to_string()
        };

        // `register` normalises the id again and keys by it, so the stored id
        // is already the canonical spelling.
        registry.register(ModelEntry {
            id: normalised,
            provider: if entry.provider.trim().is_empty() {
                family
            } else {
                entry.provider.trim().to_string()
            },
            upstream_id,
            category: ModelCategory::from(entry.category.trim()),
            capabilities: entry
                .capabilities
                .iter()
                .map(|name| Capability::from(name.trim().to_string()))
                .collect(),
            access: crate::types::AccessInfo {
                r#type: AccessType::hosted(),
                ..Default::default()
            },
            endpoint: EndpointInfo {
                base_url: entry.base_url.trim().to_string(),
                path: entry.path.trim().to_string(),
                auth_type: entry.auth_type.trim().to_string(),
                ..Default::default()
            },
            limits: ModelLimits {
                max_input_tokens: entry.max_input_tokens,
                max_duration_sec: entry.max_duration_sec,
                max_resolution: entry.max_resolution.trim().to_string(),
                rate_limit_rpm: entry.rate_limit_rpm,
                ..Default::default()
            },
            output: OutputInfo::default(),
            production: ProductionInfo {
                approved: entry.approved,
                ..Default::default()
            },
            health_status: HealthInfo::default(),
            input: InputSupport {
                image: support_of(&entry.input.image),
                video: support_of(&entry.input.video),
                audio: support_of(&entry.input.audio),
                max_attachments: entry.input.max_attachments,
            },
            context_window: entry.context_window,
            max_output_tokens: entry.max_output_tokens,
            reasoning: ReasoningInfo {
                supported: entry.reasoning.supported,
                efforts: entry.reasoning.efforts.clone(),
                default_effort: entry.reasoning.default_effort.clone(),
            },
            free: support_of(&entry.free),
        });
    }

    Ok((registry, notes))
}

/// The support level a file spells. [`Support::Unknown`] is the default and the
/// honest answer for anything the file leaves blank, and it is the only value a
/// model may carry before it has been probed (AGENTS.md rule 38).
fn support_of(text: &str) -> Support {
    match text.trim().to_ascii_lowercase().as_str() {
        "yes" | "true" | "probed" | "supported" | "free" | "pro" => Support::Yes,
        "no" | "false" | "absent" | "unsupported" => Support::No,
        _ => Support::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(registry: &Registry) -> Vec<ModelEntry> {
        registry.list()
    }

    #[test]
    fn a_bare_list_loads_every_entry() {
        let (registry, notes) = load_registry_text(
            r#"[
              {
                "id": "nvidia/moonshotai/kimi-k3.1-pro",
                "upstream_id": "moonshotai/kimi-k3.1-pro",
                "category": "chat",
                "context_window": 262144,
                "input": {"image": "yes", "max_attachments": 8},
                "free": "yes"
              },
              {"id": "nvidia/nemotron-3.5-super"}
            ]"#,
        )
        .expect("load");
        assert_eq!(entries(&registry).len(), 2);
        let first = &entries(&registry)[0];
        // The served id keeps the upstream id in full, nested.
        assert_eq!(first.id, "nvidia/moonshotai/kimi-k3.1-pro");
        assert_eq!(first.upstream_id, "moonshotai/kimi-k3.1-pro");
        assert_eq!(first.category.as_str(), "chat");
        assert_eq!(first.input.image, Support::Yes);
        assert_eq!(first.input.max_attachments, Some(8));
        assert_eq!(first.free, Support::Yes);
        assert_eq!(first.effective_context_window(), Some(262_144));
        assert!(notes.is_empty(), "{notes:?}");
    }

    #[test]
    fn the_family_comes_from_the_id_and_the_upstream_id_is_derived() {
        let (registry, _) =
            load_registry_text(r#"[{"id": "nvidia/nemotron-3.5-super"}]"#).expect("load");
        let entry = &entries(&registry)[0];
        assert_eq!(entry.provider, "nvidia");
        assert_eq!(entry.upstream_id, "nemotron-3.5-super");
        assert_eq!(entry.id, "nvidia/nemotron-3.5-super");
    }

    #[test]
    fn a_repeated_prefix_is_normalised_and_reported() {
        let (registry, notes) =
            load_registry_text(r#"[{"id": "nvidia/nvidia/nemotron"}]"#).expect("load");
        assert_eq!(entries(&registry)[0].id, "nvidia/nemotron");
        assert_eq!(entries(&registry)[0].upstream_id, "nemotron");
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].kind, LoadNoteKind::NormalisedId);
    }

    #[test]
    fn a_duplicate_entry_is_dropped_and_reported() {
        let (registry, notes) =
            load_registry_text(r#"[{"id": "nvidia/nemotron"}, {"id": "nvidia/nemotron"}]"#)
                .expect("load");
        assert_eq!(entries(&registry).len(), 1);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].kind, LoadNoteKind::Duplicate);
    }

    #[test]
    fn an_entry_without_a_family_is_reported_not_dropped_silently() {
        let (registry, notes) = load_registry_text(r#"[{"id": "bare-model"}]"#).expect("load");
        assert!(entries(&registry).is_empty());
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].kind, LoadNoteKind::UnknownFamily);
    }

    #[test]
    fn an_unprobed_capability_is_unknown_not_no() {
        // The operator's bug: a writer told a client the model takes no image
        // because nobody had probed it. The loader must not invent that.
        let (registry, _) = load_registry_text(r#"[{"id": "nvidia/something"}]"#).expect("load");
        let entry = &entries(&registry)[0];
        assert_eq!(entry.input.image, Support::Unknown);
        assert_eq!(entry.input.max_attachments, None);
        assert!(
            entry.advertised_modalities().is_empty(),
            "nothing may be advertised for an unprobed model"
        );
        assert_eq!(entry.effective_context_window(), None);
        assert_eq!(entry.free, Support::Unknown);
    }

    #[test]
    fn a_loaded_entry_resolves_by_served_and_upstream_id() {
        let (registry, _) =
            load_registry_text(r#"[{"id": "nvidia/moonshotai/kimi-k3.1-pro"}]"#).expect("load");
        // Both forms the registry must accept reach the same entry.
        assert!(
            registry
                .resolve("nvidia/moonshotai/kimi-k3.1-pro")
                .is_some()
        );
        assert!(
            registry
                .resolve("moonshotai/kimi-k3.1-pro")
                .is_some_and(|entry| entry.id == "nvidia/moonshotai/kimi-k3.1-pro")
        );
        // A collapsed last segment is not an id anything emits.
        assert!(registry.resolve("kimi-k3.1-pro").is_none());
    }

    #[test]
    fn a_malformed_file_names_the_failure() {
        let error = load_registry_text("[{\"id\": ").expect_err("must fail");
        assert!(!error.is_empty(), "{error}");
    }
}
