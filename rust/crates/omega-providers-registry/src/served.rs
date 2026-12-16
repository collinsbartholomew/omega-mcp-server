//! Served-id resolution: the one implementation the bridge and the config
//! writers share.
//!
//! ## The rule (AGENTS.md rule 13)
//!
//! * The served id carries **exactly one family prefix**, and the rest of it is
//!   the upstream id **in full**. A nested upstream keeps every segment, so an
//!   NVIDIA-hosted third-party model is `nvidia/moonshotai/kimi-k3.1-pro` (two
//!   slashes) while a plain upstream id keeps one (`nvidia/nemotron-...`).
//! * `Model` keeps the full id the provider accepts, so the upstream call
//!   carries the provider's own id, never the collapsed last segment.
//! * Resolution accepts the full served id **and** the upstream's full provider
//!   id, because a client is configured with the id the provider itself reports.
//! * A collapsed last segment (`kimi-k3.1-pro`) is not an id anything emits, so
//!   it resolves to nothing and the caller answers 404 with the served list.
//!
//! Every function here is pure and family-agnostic: the family prefix comes
//! from the settings' `providers.families` table as data, so a new family does
//! not add a branch (rules 8 and 39).

/// The nested-provider form: `family/upstream-provider/model`.
///
/// Returned when the id has at least two segments after the family prefix,
/// which is what "the upstream genuinely hosts another provider's models"
/// looks like. A single extra segment is a plain upstream id, and the prefix is
/// the family's alone.
pub fn nested_provider<'a>(family: &str, upstream_id: &'a str) -> Option<&'a str> {
    let remainder = strip_family(family, upstream_id)?;
    let (provider, _) = remainder.split_once('/')?;
    (!provider.is_empty()).then_some(provider)
}

/// The upstream id with one leading family prefix removed.
pub fn strip_family<'a>(family: &str, upstream_id: &'a str) -> Option<&'a str> {
    let prefix = format!("{family}/");
    let trimmed = upstream_id.trim().trim_matches('/');
    match trimmed.strip_prefix(prefix.as_str()) {
        Some(rest) => Some(rest),
        None => Some(trimmed).filter(|id| !id.is_empty()),
    }
}

/// The family prefix a served id carries, or `None` when the id has no slash.
pub fn family_of(served_id: &str) -> Option<&str> {
    let (family, rest) = served_id.split_once('/')?;
    (!family.is_empty() && !rest.is_empty()).then_some(family)
}

/// Everything after the family prefix, in full.
pub fn upstream_of(served_id: &str) -> &str {
    match served_id.split_once('/') {
        Some((_, rest)) if !rest.is_empty() => rest,
        _ => served_id,
    }
}

/// The served id for one upstream entry: `family/` over the upstream id in
/// full, with a leading family prefix already present on it stripped so the
/// prefix appears exactly once.
pub fn served_id(family: &str, upstream_id: &str) -> String {
    let Some(rest) = strip_family(family, upstream_id) else {
        return String::new();
    };
    format!("{family}/{rest}")
}

/// Normalises a client-facing id into the served form: trimmed, no repeated
/// family prefix, no empty segments. A `nvidia/nvidia/x` entry becomes
/// `nvidia/x`; a plainly wrong extra prefix is left alone for the caller's
/// normalisation notes rather than being guessed at here.
pub fn normalize_served_id(id: &str) -> String {
    let trimmed = id.trim().trim_matches('/');
    if trimmed.is_empty() {
        return String::new();
    }
    let Some((first, rest)) = trimmed.split_once('/') else {
        return trimmed.to_string();
    };
    // Collapse a family prefix repeated directly after itself, the
    // `nvidia/nvidia/...` shape. Only the immediate repeat is collapsed: a
    // second repetition means the upstream really nests, and that is data.
    let rest = match rest.strip_prefix(&format!("{first}/")) {
        Some(inner) if !inner.is_empty() => inner,
        _ => rest,
    };
    format!("{first}/{rest}")
}

/// One entry a served id can be resolved against. The bridge's catalog entry
/// and the registry's [`crate::types::ModelEntry`] both implement it, so the
/// resolution rule exists once.
pub trait ServedEntry {
    /// The full served id the entry advertises.
    fn served_id(&self) -> &str;
    /// The upstream id in full, which is what the provider accepts.
    fn upstream_id(&self) -> &str;
}

impl ServedEntry for crate::types::ModelEntry {
    fn served_id(&self) -> &str {
        &self.id
    }

    fn upstream_id(&self) -> &str {
        &self.upstream_id
    }
}

/// The index of the entry a client-facing id resolves to.
///
/// The accepted forms, in order: the served id, the `:free` spelling of the
/// served id, the upstream's full provider id, and the `:free` spelling of
/// that. Anything else — a collapsed last segment, an unknown family prefix,
/// an empty id — resolves to no entry at all, which is the caller's 404.
pub fn resolve<E: ServedEntry>(entries: &[E], id: &str) -> Option<usize> {
    let wanted = normalize_served_id(id);
    if wanted.is_empty() {
        return None;
    }
    let wanted_bare = wanted.strip_suffix(":free").unwrap_or(&wanted);
    entries.iter().position(|entry| {
        let served = normalize_served_id(entry.served_id());
        if served == wanted || served == wanted_bare {
            return true;
        }
        let upstream = entry.upstream_id();
        upstream == wanted_bare || upstream == wanted
    })
}

/// The 404 message for an id that resolved to nothing: the id asked about plus
/// the served list, because an error that does not say what *is* served leaves
/// the operator guessing (AGENTS.md rule 43).
pub fn unknown_model_message<E: ServedEntry>(id: &str, entries: &[E]) -> String {
    let mut served: Vec<String> = entries
        .iter()
        .map(|entry| normalize_served_id(entry.served_id()))
        .collect();
    served.sort();
    served.dedup();
    format!(
        "unknown model {}; served models: {}",
        id.trim(),
        served.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Entry {
        id: String,
        model: String,
    }
    impl ServedEntry for Entry {
        fn served_id(&self) -> &str {
            &self.id
        }
        fn upstream_id(&self) -> &str {
            &self.model
        }
    }

    fn nested() -> Entry {
        Entry {
            id: "nvidia/moonshotai/kimi-k3.1-pro".to_string(),
            model: "moonshotai/kimi-k3.1-pro".to_string(),
        }
    }

    #[test]
    fn served_id_keeps_the_upstream_id_in_full_and_nested() {
        assert_eq!(
            served_id("nvidia", "nemotron-3.5-super"),
            "nvidia/nemotron-3.5-super"
        );
        assert_eq!(
            served_id("nvidia", "moonshotai/kimi-k3.1-pro"),
            "nvidia/moonshotai/kimi-k3.1-pro"
        );
    }

    #[test]
    fn served_id_carries_the_prefix_exactly_once() {
        assert_eq!(served_id("nvidia", "nvidia/nemotron"), "nvidia/nemotron");
        assert_eq!(
            normalize_served_id("nvidia/nvidia/nemotron"),
            "nvidia/nemotron"
        );
        assert_eq!(
            normalize_served_id("  nvidia/nemotron/  "),
            "nvidia/nemotron"
        );
    }

    #[test]
    fn a_deeply_nested_upstream_keeps_only_its_own_segments() {
        // `nvidia/nvidia/nvidia/x` is an id no upstream emits; collapsing the
        // immediate repeat is the only defensible reading.
        assert_eq!(
            normalize_served_id("nvidia/nvidia/nvidia/x"),
            "nvidia/nvidia/x"
        );
    }

    #[test]
    fn nested_provider_is_only_reported_for_a_real_nest() {
        assert_eq!(
            nested_provider("nvidia", "moonshotai/kimi-k3.1-pro"),
            Some("moonshotai")
        );
        assert_eq!(nested_provider("nvidia", "nemotron-3.5-super"), None);
        assert_eq!(nested_provider("nvidia", "nvidia/nemotron"), None);
    }

    #[test]
    fn family_and_upstream_round_trip() {
        let served = served_id("tokenharbor", "deepseek-v4.1-flash:free");
        assert_eq!(family_of(&served), Some("tokenharbor"));
        assert_eq!(upstream_of(&served), "deepseek-v4.1-flash:free");
        assert_eq!(
            served_id(family_of(&served).unwrap(), upstream_of(&served)),
            served
        );
    }

    #[test]
    fn resolution_accepts_the_served_id_and_the_upstream_id() {
        let entries = vec![nested()];
        assert_eq!(
            resolve(&entries, "nvidia/moonshotai/kimi-k3.1-pro"),
            Some(0)
        );
        assert_eq!(resolve(&entries, "moonshotai/kimi-k3.1-pro"), Some(0));
        assert_eq!(
            resolve(&entries, "nvidia/moonshotai/kimi-k3.1-pro:free"),
            Some(0)
        );
        assert_eq!(resolve(&entries, "moonshotai/kimi-k3.1-pro:free"), Some(0));
    }

    #[test]
    fn a_collapsed_last_segment_resolves_to_nothing_and_names_the_served_list() {
        let entries = vec![nested()];
        assert_eq!(resolve(&entries, "kimi-k3.1-pro"), None);
        assert_eq!(resolve(&entries, ""), None);
        assert_eq!(resolve(&entries, "/"), None);
        assert_eq!(resolve(&entries, "gemini/gemini-2.5-pro"), None);
        let message = unknown_model_message("kimi-k3.1-pro", &entries);
        assert!(message.contains("unknown model kimi-k3.1-pro"), "{message}");
        assert!(
            message.contains("nvidia/moonshotai/kimi-k3.1-pro"),
            "{message}"
        );
    }

    #[test]
    fn a_wrongly_prefixed_name_is_normalised_before_resolution() {
        let entries = vec![Entry {
            id: "nvidia/nemotron".to_string(),
            model: "nemotron".to_string(),
        }];
        assert_eq!(resolve(&entries, "nvidia/nvidia/nemotron"), Some(0));
        assert_eq!(resolve(&entries, "  nvidia/nemotron  "), Some(0));
    }

    #[test]
    fn every_family_uses_the_same_rule() {
        for (family, upstream) in [
            ("hms", "hms-systemone-judge"),
            ("tokenharbor", "deepseek-v4.1-flash"),
            ("coarena", "coa-1"),
            ("nvidia", "moonshotai/kimi-k3.1-pro"),
        ] {
            let expected = format!("{family}/{upstream}");
            assert_eq!(served_id(family, upstream), expected);
            let entry = Entry {
                id: expected.clone(),
                model: upstream.to_string(),
            };
            assert_eq!(resolve(&[entry], &expected), Some(0));
        }
    }
}
