//! The per-family probe-shape data, and the classification that reads a
//! provider's *answer* rather than only its status.
//!
//! ## Why this exists
//!
//! Account discovery used to trust an HTTP 200 as evidence that a provider
//! serves models. The documentation wave proved that a status alone cannot
//! carry that verdict: two families answer 200 on every route while serving
//! nothing, and a third answers a rate limit *before* the credential check.
//!
//! * `rust/docs/providers/GITHUBMODELS/status-codes.md` — retired 2026-07-30;
//!   the 200 is a plain-text `OK` health answer on *every* route including
//!   `POST /chat/completions`, with or without a credential.
//! * `rust/docs/providers/HYPERBOLIC/status-codes.md` — the inference
//!   endpoint is decommissioned: every inference request answers `404` code
//!   `40401` while `GET /` answers `200`, so a host-liveness probe reports
//!   the slot healthy.
//! * `rust/docs/providers/QIANFAN/status-codes.md` — `GET /models` answers
//!   `429` before auth, so a probe that expects `401` first reads a rate
//!   limit and would mis-conclude the key is bad.
//!
//! So the daemon now classifies the answer (status *and* body) and the
//! consequence follows the verdict: a family whose liveness answer carries no
//! usable model data serves nothing, and a limit that arrives before the auth
//! answer is a limit. Both are waited out — the account is benched — rather
//! than being marked failed.
//!
//! ## Where the data lives
//!
//! The rows are **data, not code** (AGENTS.md rules 8, 38 and 39: a provider
//! family is a settings entry, a capability is probed rather than hardcoded,
//! and nothing here carries a literal provider value). The shipped rows are
//! read from `provider-probes.json` beside this crate's manifest
//! ([`SHIPPED_PROBE_SHAPES`]), the operator's own
//! `<config dir>/provider-probes.json` replaces a row by family, and the
//! daemon's settings (`settings.probes`, as
//! [`ProbesShapesConfig`](crate::config::ProbesShapesConfig)) does the
//! same — so a new family opts in by adding a row to that file, never by a
//! branch in this module, and an operator changes a shipped row either way.
//! The precedence is the shipped data, then the operator's file, then the
//! settings row: the last one written is the one the probe engine reads.
//!
//! ```json
//! {
//!   "families": [
//!     {
//!       "family": "somefamily",
//!       "liveness_route": "/v1/api/models",
//!       "liveness_is_health_answer": true,
//!       "rate_limit_before_auth": true,
//!       "note": "the consequence an operator reads in the log line"
//!     }
//!   ]
//! }
//! ```
//!
//! A bare array of rows is accepted as well, because that is how such a file
//! is written by hand.
//!
//! ## What the classification is not
//!
//! It is not a per-family branch: [`classify_liveness`] is one function, and
//! a row only states what *this* family's answer means. A family with no row
//! keeps the status-only behaviour the daemon has always had, which is what
//! keeps an unrelated provider's classification unchanged.

use std::collections::BTreeMap;

use omega_settings::json::{self, Json};

use crate::paths;

/// The data file an operator drops in the daemon's config directory to
/// override or extend the shipped rows.
pub const PROBE_SHAPES_FILE: &str = "provider-probes.json";

/// The rows the port ships, read from the data file beside this crate's
/// manifest. An absent file is not possible (it is embedded), so the shipped
/// rows are always a floor: an operator can only add to them or replace one
/// row, never lose the whole set.
pub const SHIPPED_PROBE_SHAPES: &str = include_str!("../provider-probes.json");

/// The context-window field names read from every family's model-list
/// entry, in order, when the family's row does not name its own
/// ([`FamilyProbe::context_fields`]).
///
/// This is a read policy, not a per-family table (AGENTS.md rule 39): every
/// name is applied to every family, a family that publishes none of them
/// simply learns nothing from its list and falls to its row's
/// `context_route` or to `Source::Unknown`. Each name is one the corpus
/// documents a family publishing, and each is read only as a positive
/// integer — a value a provider never states is never invented:
///
/// * `context_window` — DeepSeek's `GET /models` (`rust/docs/providers/
///   DEEPSEEK/behaviours.md`), Vercel AI Gateway's catalog probe, Requesty's
///   unauthenticated catalogue;
/// * `context_length` — OpenRouter's Models API, SambaNova's catalog,
///   ZenMux's `/api/v1/models`;
/// * `context_window.tokens` — LLM7 spells the window as an object
///   (`{"tokens": 976000, "chars": null}`), documented in its catalogue and
///   model-detail bodies;
/// * `max_model_len` — Wafer's catalogue carries it at the top level of
///   every entry.
///
/// A hand-written table of window VALUES is the bug rule 38 names; a list of
/// field NAMES read from the provider's own answer is how the value is
/// discovered, and a family whose spelling is none of these opts in with a
/// data row.
pub const DEFAULT_CONTEXT_FIELDS: &[&str] = &[
    "context_window",
    "context_length",
    "context_window.tokens",
    "max_model_len",
];

/// Reads the context window one model-list entry carries, from the candidate
/// paths in order: the first that resolves to a positive integer wins.
///
/// A path is dot-separated (`context_window.tokens` walks into the object),
/// and only a JSON number counts — a string or an object at the path is not
/// a window the provider stated, so it reads as nothing rather than as zero.
pub fn window_from_entry(entry: &Json, fields: &[String]) -> Option<i64> {
    fields
        .iter()
        .find_map(|field| read_int_path(entry, field).filter(|value| *value > 0))
}

/// Resolves one dot-separated path in a JSON value and reads it as an
/// integer. A path that does not resolve, or resolves to anything other than
/// a number, reads as `None`.
pub fn read_int_path(value: &Json, path: &str) -> Option<i64> {
    let mut current = value;
    for key in path.split('.').filter(|key| !key.is_empty()) {
        current = current.get(key)?;
    }
    current.as_i64()
}

/// The shipped read policy as an owned list, for a family with no row (or a
/// row that names no fields of its own).
pub fn default_context_fields() -> Vec<String> {
    DEFAULT_CONTEXT_FIELDS
        .iter()
        .map(|field| (*field).to_string())
        .collect()
}

/// One family's row: what this family's liveness answer looks like, and what
/// the daemon must conclude from it.
///
/// Go has no counterpart: the rows are the Rust port's answer to the docs
/// wave, and they are a settings-shaped datum rather than code.
///
/// An unknown key is an error, at the row as at the document: a row that spells
/// `liveness_is_health_anwsers` would otherwise deserialize to a row whose flag
/// is `false` — the one flag that benches an account read as absent — and the
/// operator would never learn their typo took effect.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyProbe {
    /// The family the row governs, as the account id spells it minus its
    /// trailing digits (`githubmodels` for `githubmodels1`). Any spelling
    /// resolves to the same key, because [`paths::family_of`] normalises it.
    pub family: String,
    /// The route this family's liveness answer is read from. Empty keeps the
    /// daemon's own catalog route (`/models`), which is what every family whose
    /// list lives on the default route carries.
    ///
    /// The route goes through the same normalisation every probe route does
    /// ([`api_url`](crate::service::api_url)), so a family whose list lives at
    /// `<base>/v1/models` names `/v1/models` — or names nothing and keeps the
    /// default.
    #[serde(default)]
    pub liveness_route: String,
    /// The family's liveness answer is a health answer that carries no model
    /// data, so neither a 200 nor a 404 on that route is evidence that the
    /// account serves anything. Documented for the two families whose 200
    /// answers every route while serving nothing.
    #[serde(default)]
    pub liveness_is_health_answer: bool,
    /// The gateway answers a rate limit before the credential check, so a
    /// discovery probe that expects `401` first reads a limit. With this set,
    /// a 429 on the liveness route is a limit and a rate-limit body on a
    /// `401`/`403` is a limit too — never a verdict on the key.
    #[serde(default)]
    pub rate_limit_before_auth: bool,
    /// The JSON paths (dot-separated) that carry this family's context
    /// window inside each model-list entry, tried in order; the first that
    /// resolves to a positive integer wins. Empty keeps
    /// [`DEFAULT_CONTEXT_FIELDS`], the shipped read policy every family runs
    /// through. A family whose window lives under a spelling no other family
    /// uses — a nested card key, an object with the number under `tokens` —
    /// opts in with a row here, never with a branch in the reader (rule 39:
    /// the endpoint shape is data).
    #[serde(default)]
    pub context_fields: Vec<String>,
    /// The documented route a window is fetched from when the model list
    /// does not carry one — the model-detail fetch the family's own docs
    /// describe (`rust/docs/providers/XINFERENCE/behaviours.md`:
    /// `GET /v1/models/{model_uid}/runtime` answers `runtime_context_length`).
    ///
    /// A route carrying `{id}` is fetched once per model, the placeholder
    /// replaced by the catalog entry's id. A route without `{id}` is
    /// fetched once per catalog cycle — an account-level answer about the
    /// family's one model (`rust/docs/providers/HMS/status-codes.md`: the
    /// keyless `/api/status` feed carries `model.context_length`), which is
    /// attributed only when the family's list holds exactly one model; a
    /// multi-model answer cannot be attributed to one model and is skipped.
    ///
    /// The route is spelled exactly as the family's docs spell it and
    /// resolved against the base's origin with the base's `/v1` segment
    /// dropped, so `/v1/models/{id}/runtime` reaches a base that already
    /// carries `/v1` without doubling it.
    #[serde(default)]
    pub context_route: String,
    /// Where in the secondary answer the window lives, as a dot-separated
    /// path from the answer root (`runtime_context_length`,
    /// `model.context_length`). Required when [`Self::context_route`] names a
    /// route; a route without a path names an answer nothing can be read
    /// from, and the fetch is skipped rather than guessed at.
    #[serde(default)]
    pub context_path: String,
    /// The consequence the operator reads in the log line, and the evidence
    /// behind it. A row without a note still benches the account; the note is
    /// what makes the log line actionable.
    #[serde(default)]
    pub note: String,
}

impl FamilyProbe {
    /// The candidate field paths this family's model-list entries are read
    /// with: the row's own list when it names one, the shipped
    /// [`DEFAULT_CONTEXT_FIELDS`] otherwise. A row may also name nothing and
    /// keep the policy — the two are the same reading.
    pub fn effective_context_fields(&self) -> Vec<String> {
        let own: Vec<String> = self
            .context_fields
            .iter()
            .map(|field| field.trim().to_string())
            .filter(|field| !field.is_empty())
            .collect();
        if own.is_empty() {
            return default_context_fields();
        }
        own
    }

    /// Whether the row names a documented secondary route worth fetching a
    /// missing window from: a route and the path to read the answer with,
    /// both non-empty. A half-row (a route with no path, or a path with no
    /// route) is refused rather than half-applied.
    pub fn has_context_route(&self) -> bool {
        !self.context_route.trim().is_empty() && !self.context_path.trim().is_empty()
    }
}

/// The per-family rows, keyed by the family id they govern.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProbeShapes {
    rows: BTreeMap<String, FamilyProbe>,
}

impl ProbeShapes {
    /// The shipped rows alone, with no operator file read.
    ///
    /// A malformed embedded file is reported, never swallowed: the rows are the
    /// floor every install runs on, and `unwrap_or_default()` here left an
    /// empty set with no diagnostic — the daemon quietly returned to trusting a
    /// 200 while the operator believes the rows are live. The failure goes to
    /// the process logger (this function has no logger to thread, and
    /// [`from_context`](omega_logging::from_context) is the port's stand-in for
    /// exactly that), and [`shipped_error`] returns it for a caller that has
    /// somewhere of its own to put it.
    pub fn shipped() -> Self {
        match parse_rows(SHIPPED_PROBE_SHAPES) {
            Ok(shapes) => shapes,
            Err(error) => {
                omega_logging::from_context().warn(
                    "the embedded provider-probes.json did not parse, so no probe-shape row is in force and every family keeps the status-only reading",
                    &[omega_logging::Attr::string("error", error)],
                );
                ProbeShapes::default()
            }
        }
    }

    /// Reads the data: the shipped rows, then the operator's file over them.
    ///
    /// A missing operator file is the normal case, not an error: most
    /// installs run the shipped rows as they are.
    ///
    /// # Errors
    ///
    /// The error of an operator file that exists but cannot be read or
    /// parsed, so a typo in it is reported instead of being silently ignored
    /// while the daemon runs on rows the operator believes are live.
    pub fn load(config_dir: &str) -> Result<Self, String> {
        let mut shapes = Self::shipped();
        let path = probe_shapes_path(config_dir);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(shapes),
            Err(error) => return Err(format!("read {path}: {error}")),
        };
        let over = parse_rows(&text).map_err(|error| format!("parse {path}: {error}"))?;
        for row in over.rows.into_values() {
            shapes.rows.insert(row.family.clone(), row);
        }
        Ok(shapes)
    }

    /// The row governing `family`, when the family has one.
    pub fn row(&self, family: &str) -> Option<&FamilyProbe> {
        self.rows.get(&paths::family_of(family))
    }

    /// The families the rows cover, sorted, which is the accepted set a
    /// settings row is checked against: an operator row for a family no
    /// shipped row covers is a typo rather than an opt-in, and a new family
    /// opts in by adding a row to the data file.
    pub fn families(&self) -> Vec<String> {
        self.rows.keys().cloned().collect()
    }

    /// Applies the operator's settings rows
    /// ([`ProbesShapesConfig`](crate::config::ProbesShapesConfig)) over the
    /// rows already in force — the shipped data and the operator's own file.
    ///
    /// A settings row replaces that family's row wholesale, exactly like a
    /// row in the operator's file does: the flags the row does not set fall
    /// back to their zero value and the note goes with them, so a row is
    /// read as the whole statement the operator made about that family.
    /// The family is the settings key, any spelling of it, so
    /// `"QIANFAN2"` and `"qianfan"` reach the same row.
    pub fn override_with_settings(&mut self, section: &crate::config::ProbesShapesConfig) {
        for (key, row) in section.settings_rows() {
            let family = paths::family_of(key);
            self.rows.insert(
                family.clone(),
                FamilyProbe {
                    family,
                    liveness_route: row.liveness_route.clone().unwrap_or_default(),
                    liveness_is_health_answer: row.liveness_is_health_answer,
                    rate_limit_before_auth: row.rate_limit_before_auth,
                    context_fields: row.context_fields.clone(),
                    context_route: row.context_route.clone().unwrap_or_default(),
                    context_path: row.context_path.clone().unwrap_or_default(),
                    note: row.note.clone(),
                },
            );
        }
    }

    /// Reports whether any family opted in, which is what the daemon logs at
    /// startup so an operator can see the data is in force.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// How many families opted in, for the startup log line.
    pub fn len(&self) -> usize {
        self.rows.len()
    }
}

/// Why the embedded rows did not parse, when they did not.
///
/// [`SHIPPED_PROBE_SHAPES`] is compiled into the binary, so this is a property
/// of the build rather than of the machine: an error here is a defect in the
/// shipped data file, and it is worth reading at startup or in the crate's own
/// suite instead of inferring one from an empty row set. `None` means the
/// embedded rows are what the daemon runs on.
pub fn shipped_error() -> Option<String> {
    parse_rows(SHIPPED_PROBE_SHAPES).err()
}

/// Where the operator's file lives, beside the allowlists the daemon writes.
pub fn probe_shapes_path(config_dir: &str) -> String {
    paths::join(&[config_dir, PROBE_SHAPES_FILE])
}

/// What a family's liveness answer says about the account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Liveness {
    /// The answer carries usable model data: this account serves models.
    Serves,
    /// The answer is a health answer that carries no model data: the account
    /// serves nothing, whatever its status said.
    NotServing,
    /// The gateway rate-limited the request, before the credential check or
    /// after it.
    RateLimited,
    /// The credential was refused.
    Rejected,
    /// The answer says nothing about service.
    Unknown,
}

impl Liveness {
    /// The name the log line and the provider report carry.
    pub fn as_str(self) -> &'static str {
        match self {
            Liveness::Serves => "serves",
            Liveness::NotServing => "not_serving",
            Liveness::RateLimited => "rate_limited",
            Liveness::Rejected => "rejected",
            Liveness::Unknown => "unknown",
        }
    }

    /// Whether the answer waits the account out instead of failing it.
    ///
    /// AGENTS.md rule 42: a busy or overloaded provider is waited out, not
    /// propagated. A family whose liveness answer carries no model data is
    /// benched the same way, because the alternative — marking every account
    /// of a retired provider failed forever — reports a defect where the
    /// documented fact is a removed surface.
    pub fn is_benched(self) -> bool {
        matches!(self, Liveness::NotServing | Liveness::RateLimited)
    }
}

/// The catalog entries an answer carries, from either spelling a family uses
/// for its model list: `data` (the OpenAI-compatible one), or `models`.
///
/// The entries are returned as the file spells them, so the caller reads the
/// per-model metadata out of them exactly as before; an answer that carries
/// neither shape returns an empty list.
///
/// This is the narrow reader: it returns the entries the catalog fold can act
/// on, so it knows the two keyed spellings and nothing else.
/// [`carries_model_data`] reads wider on purpose, because it answers a
/// different question — see there.
pub fn model_list_entries(body: &[u8]) -> Vec<Json> {
    let Ok(document) = json::parse(body) else {
        return Vec::new();
    };
    for key in ["data", "models"] {
        if let Some(Json::Array(items)) = document.get(key) {
            return items.clone();
        }
    }
    Vec::new()
}

/// Whether an answer carries usable model data at all: at least one entry that
/// names a model.
///
/// A plain-text health answer carries none, which is precisely the case the
/// docs wave recorded: a 200 whose body is `OK` is not evidence of service, and
/// reading it as one is how a retired provider ends up marked healthy.
///
/// The spellings accepted are the ones the corpus documents, because this is
/// the question "is this a catalog", asked to keep a real one from being read
/// as a health answer and the account benched for an hour on the misreading:
///
/// * an `id` on the entry — the OpenAI-compatible spelling, under `data` or
///   `models`;
/// * a `name` on the entry — Ollama's `/api/tags` lists its models under
///   `models[].name` with no `id` at all;
/// * the answer being a bare top-level array — the list IS the answer, which a
///   hand-rolled gateway writes and `data`/`models` cannot express.
///
/// An empty list is still nothing to serve, and a plain-text or HTML answer is
/// still nothing: what widened is the vocabulary of a catalog, not the
/// tolerance for an answer that carries none.
///
/// The asymmetry with [`model_list_entries`] is deliberate: that one returns
/// what the fold can register, this one decides whether the account is being
/// benched, and a family the fold cannot read yet is still serving.
pub fn carries_model_data(body: &[u8]) -> bool {
    let Ok(document) = json::parse(body) else {
        return false;
    };
    let entries: Vec<&Json> = match &document {
        Json::Array(items) => items.iter().collect(),
        _ => {
            let mut found: Vec<&Json> = Vec::new();
            for key in ["data", "models"] {
                if let Some(Json::Array(items)) = document.get(key) {
                    found = items.iter().collect();
                    break;
                }
            }
            found
        }
    };
    entries.iter().any(|entry| entry_names_a_model(entry))
}

/// Whether one catalog entry names a model, under either spelling a family
/// writes it in: `id` (the OpenAI-compatible one) or `name` (Ollama's).
fn entry_names_a_model(entry: &Json) -> bool {
    ["id", "name"].iter().any(|key| {
        entry
            .get(key)
            .and_then(Json::as_str)
            .is_some_and(|value| !value.trim().is_empty())
    })
}

/// Classifies one answer on a family's liveness route.
///
/// The status is the primary signal and the body is consulted where the
/// status cannot carry the verdict: a 200 that carries no model data is a
/// health answer rather than a catalog *for the family whose row says it is
/// one*, and a rate limit that arrives before the auth answer is not a verdict
/// on the key. A family's row is what lets the reader tell those apart — and a
/// row that names only a context route claims nothing about the 200, so an
/// answer this reader cannot see into stays [`Liveness::Unknown`] rather than
/// becoming a bench. A 429 is a limit whatever the family; every other reading
/// of a family with no row is the status-only one the daemon has always given.
pub fn classify_liveness(row: Option<&FamilyProbe>, status: u16, body: &[u8]) -> Liveness {
    // The row's statement about its own route: when the docs prove the
    // family's liveness answer is a health answer, the status is not evidence
    // of service — only an answer that carries a catalog is.
    let health_only = row.is_some_and(|row| row.liveness_is_health_answer);
    match status {
        200 | 202 => {
            if carries_model_data(body) {
                Liveness::Serves
            } else if health_only {
                // Only a family whose row SAYS its liveness answer is a health
                // answer may be read as serving nothing: the row's own
                // statement is what makes the missing catalog a verdict rather
                // than a gap in this reader.
                //
                // [`Option::is_some`] is not that statement. A row exists for
                // reasons that say nothing about the 200 — `xinference` and
                // `hms` ship one only to name a `context_route`, and both
                // serve a real catalog. Benching those on a body this reader
                // cannot see into (an empty-but-valid `{"data":[]}`, a
                // paginated answer, a gateway's HTML error page returned with
                // a 200) is an hour-long bench bought with a guess.
                Liveness::NotServing
            } else {
                Liveness::Unknown
            }
        }
        // A family whose liveness answer is a health answer: the removed
        // inference surface answers 404, and that is the removed surface
        // rather than a mis-typed route.
        404 | 410 if health_only => Liveness::NotServing,
        // A gateway that rate-limits before it authenticates answers the
        // discovery probe with a limit, never with a credential verdict.
        429 => Liveness::RateLimited,
        401 | 403 => {
            if row.is_some_and(|row| row.rate_limit_before_auth) && names_a_rate_limit(body) {
                return Liveness::RateLimited;
            }
            Liveness::Rejected
        }
        _ => Liveness::Unknown,
    }
}

/// Whether the body names itself a rate limit, from the code or the type of
/// either envelope a provider writes (`error.code`, or a top-level `code`).
///
/// The vocabulary is the documented one — Qianfan's `OverRateLimit` and
/// `rpm_rate_limit_exceeded` both name a limit — so a limit never matches the
/// credential names and a credential failure never matches a limit.
fn names_a_rate_limit(body: &[u8]) -> bool {
    let Ok(document) = json::parse(body) else {
        return false;
    };
    ["code", "type", "message"]
        .into_iter()
        .filter_map(|key| {
            document
                .get(key)
                .or_else(|| document.get("error").and_then(|error| error.get(key)))
                .and_then(Json::as_str)
        })
        .any(is_rate_limit_label)
}

/// Whether one label reads as a rate limit, ignoring the separators the
/// providers spell it with: `rpm_rate_limit_exceeded`, `OverRateLimit` and
/// `rate-limit-exceeded` are the same words to a reader.
fn is_rate_limit_label(label: &str) -> bool {
    let normalised: String = label
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_lowercase())
        .collect();
    normalised.contains("ratelimit")
}

/// Parses a data document: rows under a `families` key, or a bare array,
/// which is how the file is written by hand.
///
/// Neither shape tolerates a key it does not know. `{"familes":[...]}` used to
/// deserialize into an empty row set and read as success — the operator's whole
/// file ignored, and the daemon running on rows they believe are not live. The
/// document and every row deny unknown fields, so the typo is the error the
/// caller reports.
fn parse_rows(text: &str) -> Result<ProbeShapes, String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Document {
        #[serde(default)]
        families: Vec<FamilyProbe>,
    }

    let mut shapes = ProbeShapes::default();
    // The shape is told by the first non-space byte rather than by trying one
    // parse and falling back: a file that opens `{` and fails the `families`
    // reading must report THAT error — the one naming the misspelled key —
    // and not the bare array's "expected a sequence".
    let is_object = text.trim_start().starts_with('{');
    let mut rows: Vec<FamilyProbe> = if is_object {
        serde_json::from_str::<Document>(text)
            .map_err(|error| error.to_string())?
            .families
    } else {
        serde_json::from_str::<Vec<FamilyProbe>>(text).map_err(|error| error.to_string())?
    };
    for mut row in rows.drain(..) {
        let family = row.family.trim().to_string();
        if family.is_empty() {
            continue;
        }
        // Any spelling resolves to the same key, because the row is keyed the
        // way an account id spells its family: "GITHUBMODELS" in the data
        // file and "githubmodels1" as the account id reach the same row.
        row.family = paths::family_of(&family);
        shapes.rows.insert(row.family.clone(), row);
    }
    Ok(shapes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn the_shipped_rows_parse_and_cover_the_documented_families() {
        let shapes = ProbeShapes::shipped();
        assert!(!shapes.is_empty(), "the shipped data file did not parse");
        // The floor is checkable, not assumed: a malformed embedded file used
        // to read as an empty row set with nothing to show for it.
        assert_eq!(
            shipped_error(),
            None,
            "the embedded rows are the floor, so they must parse"
        );
        let github = shapes
            .row("githubmodels1")
            .expect("the retired family's row");
        assert!(
            github.liveness_is_health_answer,
            "githubmodels' 200 answers every route while serving nothing"
        );
        assert!(
            github.note.contains("rust/docs/providers/GITHUBMODELS"),
            "the row carries its evidence: {}",
            github.note
        );
        let hyperbolic = shapes
            .row("hyperbolic")
            .expect("the decommissioned family's row");
        assert!(hyperbolic.liveness_is_health_answer);
        let qianfan = shapes
            .row("qianfan2")
            .expect("the rate-limited-first family's row");
        assert!(qianfan.rate_limit_before_auth);
        // The context-window rows: the family's own docs name the route and
        // the path the answer carries the window under.
        let xinference = shapes
            .row("xinference1")
            .expect("the model-detail route's family");
        assert_eq!(xinference.context_route, "/v1/models/{id}/runtime");
        assert_eq!(xinference.context_path, "runtime_context_length");
        assert!(xinference.has_context_route());
        let hms = shapes.row("hms1").expect("the status feed's family");
        assert_eq!(hms.context_route, "/api/status");
        assert_eq!(hms.context_path, "model.context_length");
        assert!(hms.has_context_route());
        // A family that serves normally has no row at all, which is what
        // keeps an unrelated provider's classification unchanged.
        assert!(shapes.row("nvidia1").is_none());
    }

    #[test]
    fn a_row_is_data_a_new_family_opts_in_without_a_code_change() {
        let text = r#"{"families":[{"family":"SomeFamily","liveness_is_health_answer":true}]}"#;
        let shapes = parse_rows(text).unwrap();
        let row = shapes.row("somefamily7").expect("the row opted in");
        assert!(row.liveness_is_health_answer);
    }

    /// The window reader takes the field spellings the corpus documents,
    /// reads only positive integers, and never invents a value a provider
    /// did not state (rule 38).
    #[test]
    fn the_window_reader_reads_the_documented_spellings() {
        let fields: Vec<String> = DEFAULT_CONTEXT_FIELDS
            .iter()
            .map(|field| (*field).to_string())
            .collect();
        let parse = |body: &str| json::parse(body.as_bytes()).unwrap();

        // DeepSeek's spelling: a plain `context_window` integer.
        let entry = parse(r#"{"id":"deepseek-chat","context_window":163840}"#);
        assert_eq!(window_from_entry(&entry, &fields), Some(163840));

        // OpenRouter's spelling: `context_length`.
        let entry = parse(r#"{"id":"openai/gpt-6","context_length":1048576}"#);
        assert_eq!(window_from_entry(&entry, &fields), Some(1048576));

        // LLM7's spelling: the window is an object, the number under `tokens`.
        let entry =
            parse(r#"{"id":"qwen3-8-flash","context_window":{"tokens":976000,"chars":null}}"#);
        assert_eq!(window_from_entry(&entry, &fields), Some(976000));

        // Wafer's spelling: `max_model_len` at the top of the entry.
        let entry = parse(r#"{"id":"GLM-5.3","max_model_len":1048576}"#);
        assert_eq!(window_from_entry(&entry, &fields), Some(1048576));

        // A zero, a negative, a string or an absent field is nothing: the
        // window stays unestablished rather than reading as zero.
        let entry = parse(r#"{"id":"a","context_window":0}"#);
        assert_eq!(window_from_entry(&entry, &fields), None);
        let entry = parse(r#"{"id":"b","context_window":"128000"}"#);
        assert_eq!(window_from_entry(&entry, &fields), None);
        let entry = parse(r#"{"id":"c","owned_by":"system"}"#);
        assert_eq!(window_from_entry(&entry, &fields), None);

        // A nested path that does not resolve reads as nothing, not as an
        // error: a family with a different shape simply learns nothing.
        assert_eq!(read_int_path(&parse(r#"{"a":{}}"#), "a.b"), None);
    }

    /// A row's field list is data; an empty list keeps the shipped read
    /// policy, and a row may also narrow it to the family's own spelling.
    #[test]
    fn a_rows_field_list_is_the_policy_or_the_default() {
        let row = FamilyProbe {
            family: "bespoke".to_string(),
            ..FamilyProbe::default()
        };
        assert_eq!(
            row.effective_context_fields(),
            DEFAULT_CONTEXT_FIELDS
                .iter()
                .map(|field| (*field).to_string())
                .collect::<Vec<String>>()
        );
        let row = FamilyProbe {
            family: "bespoke".to_string(),
            context_fields: vec!["card.window".to_string(), "  ".to_string()],
            ..FamilyProbe::default()
        };
        assert_eq!(
            row.effective_context_fields(),
            vec!["card.window".to_string()],
            "blank entries are dropped, the row's own list is what remains"
        );
        // A half-row names a route with no path (or the reverse) and is
        // refused rather than half-applied.
        let half = FamilyProbe {
            family: "bespoke".to_string(),
            context_route: "/v1/models/{id}/runtime".to_string(),
            ..FamilyProbe::default()
        };
        assert!(!half.has_context_route());
    }

    #[test]
    fn an_operator_file_replaces_one_row_and_keeps_the_rest() {
        let dir = temp_dir();
        std::fs::write(
            probe_shapes_path(dir.path().to_string_lossy().as_ref()),
            r#"[{"family":"githubmodels","note":"came back; status-only again"}]"#,
        )
        .unwrap();
        let shapes = ProbeShapes::load(dir.path().to_string_lossy().as_ref()).unwrap();
        let replaced = shapes.row("githubmodels1").unwrap();
        assert!(
            !replaced.liveness_is_health_answer,
            "the operator's row is the one in force"
        );
        assert_eq!(replaced.note, "came back; status-only again");
        assert!(
            shapes.row("hyperbolic1").unwrap().liveness_is_health_answer,
            "the rows the operator did not write are still in force"
        );
    }

    #[test]
    fn a_missing_operator_file_keeps_the_shipped_rows() {
        let shapes = ProbeShapes::load(temp_dir().path().to_string_lossy().as_ref()).unwrap();
        assert!(shapes.row("qianfan1").is_some());
    }

    #[test]
    fn a_malformed_operator_file_is_reported_not_ignored() {
        let dir = temp_dir();
        std::fs::write(
            probe_shapes_path(dir.path().to_string_lossy().as_ref()),
            "{not json",
        )
        .unwrap();
        let error = ProbeShapes::load(dir.path().to_string_lossy().as_ref())
            .expect_err("a typo in the operator's file must not pass silently");
        assert!(error.contains("provider-probes.json"), "{error}");
    }

    #[test]
    fn the_accepted_families_are_the_ones_the_rows_cover() {
        assert_eq!(
            ProbeShapes::shipped().families(),
            vec!["githubmodels", "hms", "hyperbolic", "qianfan", "xinference"],
            "the set a settings row is checked against"
        );
    }

    /// The `probes` section of a settings document, shape for shape: rows
    /// keyed by family prefix, each with the flags and the note.
    const SETTINGS_ROWS: &str = r#"{"probes":{
      "qianfan":{"rate_limit_before_auth":true,"note":"operator row: the gateway answers a limit first"},
      "hyperbolic":{"liveness_route":"/v1/models"}
    }}"#;

    #[test]
    fn a_settings_row_overrides_the_shipped_row_for_its_family() {
        let section = crate::config::ProbesShapesConfig::from_document(SETTINGS_ROWS).unwrap();
        let mut shapes = ProbeShapes::shipped();
        shapes.override_with_settings(&section);

        let qianfan = shapes.row("qianfan2").expect("the operator's row");
        assert!(qianfan.rate_limit_before_auth);
        assert_eq!(
            qianfan.note,
            "operator row: the gateway answers a limit first"
        );
        // The row is the operator's whole statement: the flag it does not
        // set falls back to its zero value, exactly like a data-file row.
        assert!(!qianfan.liveness_is_health_answer);
        let hyperbolic = shapes.row("hyperbolic").expect("the operator's row");
        assert_eq!(hyperbolic.liveness_route, "/v1/models");
        // Any spelling of the key reaches the same row.
        assert!(
            shapes.row("HYPERBOLIC3").is_some(),
            "the key is the family, whatever it is spelled"
        );
    }

    /// A misspelled key is a typo, not an empty file: `{"familes":[...]}` used
    /// to deserialize into no rows at all and read as success, so every row the
    /// operator wrote was ignored while they believed them live.
    #[test]
    fn a_misspelled_key_is_an_error_rather_than_an_empty_row_set() {
        let document = parse_rows(r#"{"familes":[{"family":"qianfan"}]}"#)
            .expect_err("a misspelled document key must not read as an empty file");
        assert!(
            document.contains("familes"),
            "the error names the key it does not know: {document}"
        );

        // The same holds inside a row, where a typo would quietly clear the one
        // flag the benching verdict rests on.
        let field = parse_rows(r#"[{"family":"qianfan","liveness_is_health_anwsers":true}]"#)
            .expect_err("a misspelled row field must not read as a row without it");
        assert!(field.contains("liveness_is_health_anwsers"), "{field}");

        // The document under the right key still reads, and so does the bare
        // array a hand-written file uses.
        assert_eq!(
            parse_rows(r#"{"families":[{"family":"qianfan"}]}"#)
                .unwrap()
                .families(),
            vec!["qianfan".to_string()]
        );
        assert_eq!(
            parse_rows(r#"[{"family":"qianfan"}]"#).unwrap().families(),
            vec!["qianfan".to_string()]
        );
    }

    #[test]
    fn the_settings_rows_win_over_the_operators_own_file() {
        let dir = temp_dir();
        std::fs::write(
            probe_shapes_path(dir.path().to_string_lossy().as_ref()),
            r#"[{"family":"qianfan","rate_limit_before_auth":false,"note":"the file's row"}]"#,
        )
        .unwrap();
        let section = crate::config::ProbesShapesConfig::from_document(SETTINGS_ROWS).unwrap();
        let mut shapes = ProbeShapes::load(dir.path().to_string_lossy().as_ref()).unwrap();
        shapes.override_with_settings(&section);
        let qianfan = shapes.row("qianfan1").expect("the row in force");
        assert!(
            qianfan.rate_limit_before_auth,
            "the settings row is the last one written"
        );
        assert_eq!(
            qianfan.note,
            "operator row: the gateway answers a limit first"
        );
    }

    #[test]
    fn an_empty_settings_section_changes_nothing() {
        let dir = temp_dir();
        let mut shapes = ProbeShapes::load(dir.path().to_string_lossy().as_ref()).unwrap();
        shapes.override_with_settings(&crate::config::ProbesShapesConfig::default());
        assert_eq!(
            shapes,
            ProbeShapes::shipped(),
            "a fresh install's rows are the shipped ones"
        );
    }

    #[test]
    fn a_two_hundred_that_carries_no_model_data_is_not_evidence_of_service() {
        // GITHUBMODELS answers a plain-text OK on every route.
        let health = b"OK";
        assert!(!carries_model_data(health));
        assert_eq!(
            classify_liveness(None, 200, health),
            Liveness::Unknown,
            "a family with no row keeps the status-only reading"
        );
        let row = FamilyProbe {
            family: "githubmodels".to_string(),
            liveness_is_health_answer: true,
            ..FamilyProbe::default()
        };
        assert_eq!(
            classify_liveness(Some(&row), 200, health),
            Liveness::NotServing
        );
        // The same answer on POST /chat/completions is still not a catalog.
        assert_eq!(
            classify_liveness(Some(&row), 200, b"{}"),
            Liveness::NotServing
        );
        // A real catalog reads as service.
        assert_eq!(
            classify_liveness(Some(&row), 200, br#"{"data":[{"id":"org/model"}]}"#),
            Liveness::Serves
        );
    }

    /// A row exists for more reasons than "its 200 lies": `xinference` and
    /// `hms` ship one only to name a `context_route`. Their 200s are real
    /// catalogs, so a body this reader cannot see into is `Unknown` — the
    /// row's mere presence is not a claim about the status, and reading it as
    /// one benches an account for an hour on a guess.
    #[test]
    fn a_row_that_only_names_a_route_never_benches_on_a_body_it_cannot_read() {
        let shapes = ProbeShapes::shipped();
        for family in ["xinference", "hms"] {
            let row = shapes
                .row(family)
                .unwrap_or_else(|| panic!("{family} ships a row"));
            assert!(row.has_context_route(), "{family}'s row names its route");
            assert!(
                !row.liveness_is_health_answer,
                "{family} never claimed a lying 200"
            );
            // A list keyed by `name` is not in this set: it is model data
            // (`carries_model_data` reads it), so it classifies as service
            // rather than as an unreadable body.
            let bodies: &[&[u8]] = &[
                br#"{"data":[]}"#,
                br#"{"models":{"a":{}}}"#,
                br#"{"data":{"page":1,"items":[{"id":"a"}]}}"#,
                b"<html><head><title>502</title></head></html>",
            ];
            for body in bodies {
                assert_eq!(
                    classify_liveness(Some(row), 200, body),
                    Liveness::Unknown,
                    "a 200 this reader cannot read into is not a verdict: {body:?}"
                );
            }
        }
        // The family whose row DOES say its 200 is a health answer is still
        // benched on the very same bodies: the flag, not the row's presence,
        // is what the verdict rests on.
        let lying = shapes.row("githubmodels1").expect("the health-answer row");
        assert_eq!(
            classify_liveness(Some(lying), 200, br#"{"data":[]}"#),
            Liveness::NotServing
        );
    }

    #[test]
    fn a_rate_limit_that_arrives_before_auth_is_never_a_credential_failure() {
        let row = FamilyProbe {
            family: "qianfan".to_string(),
            rate_limit_before_auth: true,
            ..FamilyProbe::default()
        };
        // Qianfan's GET /models answers 429 before auth, in the gateway
        // envelope with no `error` object at all.
        let gateway =
            br#"{"message":"Over rate limit.","code":"OverRateLimit","requestId":"5ca9"}"#;
        assert_eq!(
            classify_liveness(Some(&row), 429, gateway),
            Liveness::RateLimited
        );
        // ... and the documented envelope reads the same way.
        let documented =
            br#"{"error":{"code":"rpm_rate_limit_exceeded","type":"rate_limit_exceeded"}}"#;
        assert_eq!(
            classify_liveness(Some(&row), 429, documented),
            Liveness::RateLimited
        );
        // A limit that arrives on a credential status is a limit for a family
        // that says it rate-limits first, and still a credential refusal for
        // one that does not: the row is what tells the two apart.
        assert_eq!(
            classify_liveness(Some(&row), 401, gateway),
            Liveness::RateLimited
        );
        assert_eq!(classify_liveness(None, 401, gateway), Liveness::Rejected);
        // Qianfan's own 401 body is the credential verdict and stays one.
        let credential =
            br#"{"error":{"code":"invalid_iam_token","type":"invalid_request_error"}}"#;
        assert_eq!(
            classify_liveness(Some(&row), 401, credential),
            Liveness::Rejected
        );
        // A 429 benches the account either way: what the row adds is that the
        // key is never implicated.
        assert!(classify_liveness(Some(&row), 429, gateway).is_benched());
        assert!(classify_liveness(None, 429, gateway).is_benched());
        assert!(!classify_liveness(Some(&row), 401, credential).is_benched());
    }

    #[test]
    fn a_decommissioned_surface_is_not_serving_whatever_the_status() {
        let row = FamilyProbe {
            family: "hyperbolic".to_string(),
            liveness_is_health_answer: true,
            ..FamilyProbe::default()
        };
        // Every inference request answers 404 code 40401 while GET / answers
        // 200: neither answer is evidence of service.
        let decommissioned =
            br#"{"code":40401,"message":"This inference endpoint has been decommissioned"}"#;
        assert_eq!(
            classify_liveness(Some(&row), 404, decommissioned),
            Liveness::NotServing
        );
        assert_eq!(
            classify_liveness(Some(&row), 200, decommissioned),
            Liveness::NotServing
        );
        // Without the row a 404 is the ordinary route verdict the daemon has
        // always reported.
        assert_eq!(
            classify_liveness(None, 404, decommissioned),
            Liveness::Unknown
        );
    }

    #[test]
    fn the_rows_route_is_read_not_guessed() {
        let row = FamilyProbe {
            family: "bespoke".to_string(),
            liveness_route: "/api/models".to_string(),
            ..FamilyProbe::default()
        };
        assert_eq!(row.liveness_route.trim(), "/api/models");
        // A row without one keeps the daemon's own catalog route.
        assert!(
            FamilyProbe::default().liveness_route.is_empty(),
            "an empty route is the default, not a literal"
        );
    }

    /// The catalog vocabulary: every spelling the corpus documents reads as a
    /// catalog, and an answer that carries no models still reads as nothing.
    /// The test once pinned the single `id`-in-`data`/`models` spelling, which
    /// is how Ollama's `models[].name` list and a bare top-level array came to
    /// read as "not a catalog" — a real catalog the classifier then had no
    /// reason to believe in.
    #[test]
    fn either_list_spelling_is_a_catalog() {
        assert!(carries_model_data(br#"{"data":[{"id":"a"}]}"#));
        assert!(carries_model_data(br#"{"models":[{"id":"a"}]}"#));
        // Ollama's `/api/tags`: the entry is named, not identified.
        assert!(carries_model_data(br#"{"models":[{"name":"llama3"}]}"#));
        // A bare top-level array: the answer IS the list.
        assert!(carries_model_data(br#"[{"name":"llama3"}]"#));
        assert!(carries_model_data(br#"[{"id":"a"}]"#));
        // An empty list answers the route but carries nothing to serve.
        assert!(!carries_model_data(br#"{"data":[]}"#));
        assert!(!carries_model_data(br#"[]"#));
        // A map under `models` is not a list.
        assert!(!carries_model_data(br#"{"models":{"a":{}}}"#));
        // A health answer, an HTML error page and an unparsable body carry
        // nothing whatever the vocabulary grows.
        assert!(!carries_model_data(b"OK"));
        assert!(!carries_model_data(
            b"<html><body>bad gateway</body></html>"
        ));
        assert!(!carries_model_data(b"{not json"));
        // An entry with neither spelling names no model.
        assert!(!carries_model_data(br#"{"data":[{"owned_by":"system"}]}"#));
    }

    /// The widened vocabulary is what keeps a real catalog out of the bench:
    /// a family whose list is spelled `name`, or bare, still reads as serving.
    #[test]
    fn a_catalog_in_another_spelling_is_service_not_a_bench() {
        let row = FamilyProbe {
            family: "ollama".to_string(),
            ..FamilyProbe::default()
        };
        assert_eq!(
            classify_liveness(Some(&row), 200, br#"{"models":[{"name":"llama3"}]}"#),
            Liveness::Serves
        );
        assert_eq!(
            classify_liveness(Some(&row), 200, br#"[{"name":"llama3"}]"#),
            Liveness::Serves
        );
    }
}
