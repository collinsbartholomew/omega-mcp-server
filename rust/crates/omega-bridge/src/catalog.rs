//! Rust port of Go file `internal/bridge/catalog.go` - the served catalog and
//! the state files the daemon writes.
//!
//! Two properties are load-bearing here and both were bugs in the Go code
//! before this commit series: the parsed state is cached per path and validated
//! by mtime+size (re-reading 23 files of ~19 KB per request was the bridge's
//! largest hidden IO cost), and the free marker is decided before the dedup
//! check, so the map key and the advertised id never disagree and a model is
//! not served twice with conflicting capabilities. The marker itself is
//! per-family data ([`FreeMarker`]), not a constant: no two providers spell a
//! free id the same way.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// One entry from a provider's GET /v1/models response, the shape the Go
/// bridge's `fetchModels` consumes. The id is the provider's own id in full
/// (it may itself be a nested path such as "moonshotai/kimi-k3.1-pro"); the
/// served id is family + "/" + that whole path, so nested ids keep every
/// segment verbatim.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpstreamEntry {
    pub id: String,
    pub label: String,
    pub name: String,
    pub endpoint: String,
    pub context_length: i64,
    pub context_window: i64,
    pub max_output_tokens: i64,
    pub pricing: Option<UpstreamPricing>,
}

/// Pricing block from a model-list response. A price arrives as a JSON number
/// or a quoted string; absent or unreadable means "unknown", not free.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpstreamPricing {
    pub input: PriceValue,
    pub output: PriceValue,
    pub cache_read: PriceValue,
    pub cache_write: PriceValue,
    pub prompt: PriceValue,
    pub completion: PriceValue,
    pub cache_input: PriceValue,
}

/// A price that arrives as a JSON number or a JSON string. Absent or
/// unreadable means unknown (not zero); numerically zero means free.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PriceValue {
    pub set: bool,
    pub value: f64,
}

impl PriceValue {
    /// Whether this price is KNOWN to be zero — that is, free.
    ///
    /// An absent price is UNKNOWN, not free, and the two must not be confused.
    /// The struct's own doc says so: "Absent or unreadable means unknown (not
    /// zero); numerically zero means free." This method did the opposite, so a
    /// paid model whose pricing block used a key this parser does not read came
    /// out with every price unset, `all_zero()` returned true, and the entry was
    /// advertised as free and served on the free tier.
    ///
    /// `parse_pricing` reads seven key names. A block spelling its prices
    /// differently — `input_token_cost`, `per_request`, a nested object, a string
    /// that fails to parse — yields seven unset prices, and treating that as free
    /// is the difference between serving a paid model on a free grant and
    /// exhausting it.
    pub fn zero(&self) -> bool {
        self.set && self.value == 0.0
    }

    /// Whether the provider stated this price at all.
    pub fn known(&self) -> bool {
        self.set
    }
}

impl UpstreamPricing {
    /// Whether every price the provider PUBLISHED is zero.
    ///
    /// A price the provider did not publish is unknown and does not block: a
    /// gateway that states only `prompt` and `completion` says nothing about cache
    /// pricing, and treating four unpublished prices as evidence against "free"
    /// made every such entry paid — the catalog came out empty under a `free_only`
    /// policy.
    ///
    /// At least one published price is required, because a block that states
    /// nothing has said nothing. `zero()` above is what keeps an unrecognised key
    /// from reading as free: a block whose prices are all spelled in a way this
    /// parser does not read publishes nothing, so it is not free either.
    pub fn all_zero(&self) -> bool {
        let published = [
            &self.input,
            &self.output,
            &self.cache_read,
            &self.cache_write,
            &self.prompt,
            &self.completion,
            &self.cache_input,
        ];
        let stated: Vec<&PriceValue> = published.iter().copied().filter(|p| p.known()).collect();
        !stated.is_empty() && stated.iter().all(|price| price.zero())
    }
}

impl UpstreamEntry {
    /// Whether the entry is served from the free tier: a ":free" or "-free"
    /// id, or a catalog entry whose every price is zero. A missing pricing
    /// block is not treated as free.
    ///
    /// Both spellings are accepted here on purpose. This is the *upstream's*
    /// id, which is provider data, and one provider publishes both: the
    /// TokenRouter sitemap carries `deepseek/deepseek-v4.1-flash-1017-free`
    /// and `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free`. Which spelling
    /// a family uses is a separate datum — [`FreeMarker`] — and it governs what
    /// the bridge writes and what it accepts for the *served* id, not what a
    /// provider reports.
    pub fn free(&self) -> bool {
        self.id.ends_with(FREE_MARKER_COLON)
            || self.id.ends_with(FREE_MARKER_HYPHEN)
            || self.pricing.as_ref().is_some_and(|p| p.all_zero())
    }
}

/// Reports whether an endpoint route is a chat-completions route. A model the
/// provider serves from any other route cannot be spoken by a chat client, so
/// the catalog must not advertise it.
pub fn is_chat_route(route: &str) -> bool {
    matches!(
        route.trim_end_matches('/'),
        "/v1/chat/completions" | "/chat/completions" | "/v1/completions"
    )
}

/// Reports whether an id names a model whose own surface is not chat.
///
/// The route check above is necessary and not sufficient. A family publishes its
/// whole model list, and a list carries embeddings, a reranker, a PII detector
/// and a video classifier beside the chat models — because all of them are
/// models. NVIDIA's carries nine, and every one was being advertised to clients
/// as something to send a message to.
///
/// Those nine carry **no endpoint at all**, which is a different absence from
/// being served on a non-chat route: `is_chat_route` has nothing to test, so an
/// empty route passes and the model is offered. The id is the only signal left,
/// and it is the one the provider published — reading its own words rather than
/// consulting a table of model names keeps this data rather than code (rules 6
/// and 39).
///
/// The words are the ones the corpus documents across the families that serve a
/// non-chat surface: an embedding model says `embed`, a reranker says `rerank`,
/// a 3D generator says `trellis`, a text-to-speech model says `tts` or
/// `speech`, and an image generator says `flux`, `cosmos` or `image-`. A model
/// whose id carries none of them is treated as chat, because the alternative —
/// refusing everything unrecognised — would take offline every model a family
/// serves under a name this list does not anticipate.
pub fn declares_non_chat_surface(id: &str) -> bool {
    const NON_CHAT_WORDS: [&str; 17] = [
        "embed",
        "rerank",
        "trellis",
        "cosmos",
        "flux",
        "-tts",
        "tts-",
        "speech",
        "audio-generation",
        "videogen",
        "video-detector",
        "image-gen",
        "img2img",
        "txt2img",
        "sd-",
        "stable-diffusion",
        // A PII or NER detector answers a classification, not a message. NVIDIA
        // publishes `fastino/gliner2-pii`, whose id carries none of the words
        // above — the signal is what it detects.
        "pii",
    ];
    let lower = id.to_lowercase();
    NON_CHAT_WORDS.iter().any(|word| lower.contains(word))
}

#[cfg(test)]
mod non_chat_surface_tests {
    use super::declares_non_chat_surface;

    /// Nine of NVIDIA's published models are not things a chat client can speak
    /// to, and every one of them was being advertised.
    #[test]
    fn an_id_naming_a_different_surface_is_not_offered_as_chat() {
        for id in [
            "nvidia/nemotron-3.5-embed-8b",
            "nvidia/embed-qa-4",
            "nvidia/nv-embedqa-mistral-7b-v2",
            "nvidia/llama-3.2-nemoretriever-1b-vlm-embed-v1",
            "nvidia/snowflake/arctic-embed-l",
            "nvidia/ai-synthetic-video-detector",
            "fastino/gliner2-pii",
            "bigcode/starcoder2-15b",
        ] {
            // The last one is a chat model whose id happens to carry no
            // non-chat word, so it must NOT be caught by this predicate; the
            // loop above lists the eight that are.
            let expected = !id.contains("starcoder2");
            assert_eq!(
                declares_non_chat_surface(id),
                expected,
                "{id} must be judged from its own published id"
            );
        }
    }

    /// Refusing everything unrecognised would take offline every model a family
    /// serves under a name this list does not anticipate.
    #[test]
    fn an_unrecognised_id_is_left_alone_rather_than_refused() {
        for id in [
            "nvidia/moonshotai/kimi-k3.1-pro",
            "nvidia/z-ai/glm-5.3-flash",
            "qwen/qwen4-35b-a3b",
            "some/family-brand-new-model",
        ] {
            assert!(
                !declares_non_chat_surface(id),
                "{id} says nothing about its surface, so it stays offered"
            );
        }
    }
}

/// The served id for one upstream entry: family + "/" + the provider's own id
/// in full, with any leading family prefix already on it stripped so the
/// prefix appears exactly once. Nested ids (moonshotai/kimi-k3.1-pro) keep
/// every segment.
pub fn served_id(family: &str, upstream_id: &str) -> String {
    let prefix = format!("{family}/");
    let id = upstream_id.strip_prefix(&prefix).unwrap_or(upstream_id);
    format!("{prefix}{id}")
}

/// The two free-marker spellings any provider has been observed to publish.
/// Both are named so a family that marks free ids can be recognised even
/// before its row is carried below.
pub const FREE_MARKER_COLON: &str = ":free";
pub const FREE_MARKER_HYPHEN: &str = "-free";

/// The free-marker suffix a provider family writes into a model id.
///
/// The suffix is NOT universal, so it cannot be a constant in code:
/// - OpenRouter and Token Harbor mark a free id with `:free`
///   (`nvidia/model:free`; 11 of OpenRouter's 466 probed catalog ids carried
///   it on 2026-12-14).
/// - ZenMux marks it with `-free` (`z-ai/glm-4.7-flash-free`, two of 233
///   probed models).
/// - TokenRouter publishes both spellings in one catalog:
///   `deepseek/deepseek-v4.1-flash-1017-free` and
///   `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free`, both at $0.0000
///   per 1M tokens.
///
/// Evidence: rust/docs/providers/OPENROUTER/, TOKENHARBOR/, ZENMUX/ and
/// TOKENROUTER/ (probes dated 2026-12-14).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FreeMarker {
    /// The family's ids carry no free marker: every model it serves is free
    /// by definition (NVIDIA), so there is nothing to distinguish.
    #[default]
    None,
    /// `:free` — OpenRouter, Token Harbor.
    Colon,
    /// `-free` — ZenMux.
    Hyphen,
    /// Both spellings appear in the family's own catalog (TokenRouter), so a
    /// client may name a free model either way.
    Both,
}

impl FreeMarker {
    /// The suffix the bridge writes when it marks a served id free.
    pub fn as_str(self) -> &'static str {
        match self {
            FreeMarker::None => "",
            FreeMarker::Colon => FREE_MARKER_COLON,
            // A family that publishes both spellings is marked with the hyphen
            // one: a `:free` id collides with the method separator the Gemini
            // surface splits a model id on (models/<id>:generateContent), so
            // the spelling that needs no colon is the safer one to write.
            FreeMarker::Hyphen | FreeMarker::Both => FREE_MARKER_HYPHEN,
        }
    }

    /// Whether marking an id does anything at all for this family.
    pub fn writes_marker(self) -> bool {
        !self.as_str().is_empty()
    }

    /// The spellings a client may use for a free id of this family, in
    /// resolution order. Empty for a family that marks nothing.
    pub fn spellings(self) -> &'static [&'static str] {
        match self {
            FreeMarker::None => &[],
            FreeMarker::Colon => &[FREE_MARKER_COLON],
            FreeMarker::Hyphen => &[FREE_MARKER_HYPHEN],
            FreeMarker::Both => &[FREE_MARKER_COLON, FREE_MARKER_HYPHEN],
        }
    }

    /// The marker a settings row names. The empty value and "none" read as
    /// [FreeMarker::None]; an unrecognised spelling reads as None rather than
    /// as a guess (AGENTS.md rule 38).
    pub fn from_name(name: &str) -> Option<FreeMarker> {
        match name.trim().to_ascii_lowercase().as_str() {
            "" | "none" => Some(FreeMarker::None),
            ":free" | "colon" => Some(FreeMarker::Colon),
            "-free" | "hyphen" => Some(FreeMarker::Hyphen),
            "both" | "any" => Some(FreeMarker::Both),
            _ => None,
        }
    }
}

/// The per-family marker rows. A row is data (AGENTS.md rule 50): a family is
/// added here and its marker becomes a row rather than a branch in the code
/// that builds and recognises a free id.
///
/// The real home for this table is a settings datum (`Family.free_marker`),
/// which the bridge cannot read today — omega-bridge deliberately imports no
/// settings crate — so this is the interim source of truth, with
/// [FreeMarker::from_name] ready to take a settings row without touching a
/// call site.
const FREE_MARKERS: &[(&str, FreeMarker)] = &[
    // 11 of 466 probed catalog ids carry `:free`.
    ("openrouter", FreeMarker::Colon),
    // Shipped family: the allowance endpoint's free-model list carries the
    // `:free` ids (defaults.rs, free_suffix: true).
    ("tokenharbor", FreeMarker::Colon),
    // Shipped family (defaults.rs, free_suffix: true) whose docs publish no
    // free-marked id. The row keeps the bridge's historical `:free` spelling
    // until that family's own docs name a different one; an unrowed family
    // resolves to the same value.
    ("hms", FreeMarker::Colon),
    // The public sitemap carries both spellings, each at $0.0000.
    ("tokenrouter", FreeMarker::Both),
    // Two of 233 probed models carry `-free`.
    ("zenmux", FreeMarker::Hyphen),
    // Every model the family serves is free (free_suffix: false in
    // defaults.rs), so an id needs no marker at all.
    ("nvidia", FreeMarker::None),
];

/// The free marker a family's ids use. A family without a row keeps the
/// historical `:free` spelling, which is what the settings `free_suffix`
/// boolean has always meant.
pub fn free_marker(family: &str) -> FreeMarker {
    FREE_MARKERS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(family))
        .map(|(_, marker)| *marker)
        .unwrap_or(FreeMarker::Colon)
}

/// Whether the family marks free ids at all. False for a family that serves
/// every model free.
pub fn marks_free(family: &str) -> bool {
    free_marker(family).writes_marker()
}

/// The family a served id belongs to: the segment before the first slash.
pub fn family_of(served_id: &str) -> &str {
    match served_id.split_once('/') {
        Some((family, _)) => family,
        None => served_id,
    }
}

/// Whether an id already carries this family's own free spelling.
pub fn is_marked(family: &str, id: &str) -> bool {
    let spellings = free_marker(family).spellings();
    !spellings.is_empty() && spellings.iter().any(|spelling| id.ends_with(spelling))
}

/// Marks a served id free in the family's own convention. An id that already
/// carries one of the family's spellings is returned unchanged, so a provider
/// that publishes `...-free` is never served as `...-free:free`.
pub fn mark_free(family: &str, id: &str) -> String {
    if is_marked(family, id) {
        return id.to_string();
    }
    let marker = free_marker(family);
    if !marker.writes_marker() {
        return id.to_string();
    }
    format!("{id}{}", marker.as_str())
}

/// The other ids a client may have used for the same model, in resolution
/// order. A family that publishes nothing yields none; an id spelled in a
/// convention this family does not publish is NOT rewritten into one it does,
/// because neither provider serves the translated id — the `-free` of a
/// ZenMux catalog is not the `:free` of a Token Harbor catalog.
pub fn free_variants(family: &str, id: &str) -> Vec<String> {
    let spellings = free_marker(family).spellings();
    if spellings.is_empty() {
        return Vec::new();
    }
    let foreign = [FREE_MARKER_COLON, FREE_MARKER_HYPHEN]
        .into_iter()
        .any(|spelling| !spellings.contains(&spelling) && id.ends_with(spelling));
    if foreign {
        return Vec::new();
    }
    spellings
        .iter()
        .copied()
        .filter(|spelling| !id.ends_with(spelling))
        .map(|spelling| format!("{id}{spelling}"))
        .collect()
}

/// Picks the catalog entry a client's id names: the id as given, then the
/// family's own free spelling of it. A bare id with no family segment falls
/// back to the historical `:free` spelling.
pub fn entry_for<'a>(
    entries: &'a HashMap<String, CatalogEntry>,
    id: &str,
) -> Option<&'a CatalogEntry> {
    if let Some(entry) = entries.get(id) {
        return Some(entry);
    }
    free_variants(family_of(id), id)
        .iter()
        .find_map(|variant| entries.get(variant.as_str()))
}

/// Parse one provider model-list body ("{"data": [..]}") into upstream entries.
pub(crate) fn parse_model_list(value: &JsonValue) -> Vec<UpstreamEntry> {
    let Some(list) = value.get("data").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|item| {
            let model = item.as_object()?;
            let pricing = object_get(&model[..], "pricing")
                .and_then(|v| v.as_object())
                .map(|v| parse_pricing(&v[..]));
            Some(UpstreamEntry {
                id: str_field(model, "id"),
                label: str_field(model, "label"),
                name: str_field(model, "name"),
                endpoint: str_field(model, "endpoint"),
                context_length: int_field(model, "context_length"),
                context_window: int_field(model, "context_window"),
                max_output_tokens: int_field(model, "max_output_tokens"),
                pricing,
            })
        })
        .collect()
}

fn str_field(model: &[(String, JsonValue)], key: &str) -> String {
    object_get(model, key)
        .and_then(|v| v.as_string())
        .unwrap_or_default()
        .to_string()
}

fn int_field(model: &[(String, JsonValue)], key: &str) -> i64 {
    object_get(model, key).and_then(|v| v.as_i64()).unwrap_or(0)
}

fn parse_pricing(value: &[(String, JsonValue)]) -> UpstreamPricing {
    let price = |key: &str| -> PriceValue {
        let (set, value) = match object_get(value, key) {
            Some(JsonValue::Number(v)) => (true, *v),
            Some(JsonValue::String(text)) => match text.trim().parse::<f64>() {
                Ok(v) => (true, v),
                Err(_) => (false, 0.0),
            },
            _ => (false, 0.0),
        };
        PriceValue { set, value }
    };
    UpstreamPricing {
        input: price("input_usd_per_1m"),
        output: price("output_usd_per_1m"),
        cache_read: price("cache_read_usd_per_1m"),
        cache_write: price("cache_write_usd_per_1m"),
        prompt: price("prompt"),
        completion: price("completion"),
        cache_input: price("input_cache_write"),
    }
}

/// A served model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogEntry {
    /// SeenAt records when the entry last served, so the roster can age a
    /// model out after it stops being served.
    pub seen_at: Option<SystemTime>,
    /// ID is the served id, exactly one family prefix: "<family>/<model>".
    pub id: String,
    pub family: String,
    /// Model keeps the full id the provider accepts.
    pub model: String,
    pub free: bool,
    pub label: String,
    pub context: i64,
    pub max_output: i64,
    /// Modalities lists the input types the model accepts.
    pub modalities: Vec<String>,
    /// The probe's own verdict for the image modality, carried beside the
    /// derived list rather than folded into it.
    ///
    /// `modalities` can only say yes or not-yes, and "not-yes" covers two
    /// different facts: the probe sent bytes and the model refused, versus the
    /// probe never reached the model at all. The preflight needs to tell them
    /// apart, because one is a proven refusal worth screening on and the other
    /// is an absence that must not be.
    ///
    /// `"yes"`, `"no"`, `"unclear"`, or `None` when the probe established
    /// nothing.
    pub image_verdict: Option<String>,
}

impl CatalogEntry {
    /// The JSON shape /v1/models serves, in the Go field order.
    pub fn to_json(&self) -> String {
        let mut out = String::from("{");
        out.push_str("\"id\":");
        push_string(&mut out, &self.id);
        out.push_str(",\"family\":");
        push_string(&mut out, &self.family);
        out.push_str(",\"model\":");
        push_string(&mut out, &self.model);
        out.push_str(&format!(",\"free\":{}", self.free));
        if !self.label.is_empty() {
            out.push_str(",\"label\":");
            push_string(&mut out, &self.label);
        }
        if self.context > 0 {
            out.push_str(&format!(",\"context_window\":{}", self.context));
        }
        if self.max_output > 0 {
            out.push_str(&format!(",\"max_output_tokens\":{}", self.max_output));
        }
        if !self.modalities.is_empty() {
            out.push_str(",\"modalities\":[");
            for (index, modality) in self.modalities.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                push_string(&mut out, modality);
            }
            out.push(']');
        }
        out.push('}');
        out
    }
}

/// The daemon's persisted tier/limit state for one account. The JSON shapes are
/// declared here because the bridge reads them without importing the daemon
/// (which imports the bridge).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersistedAccount {
    pub tier: String,
    pub plan_name: String,
    pub on_plan: bool,
    pub plan_exhausted: bool,
    pub free_exhausted: bool,
    pub models_enabled: bool,
    pub models_enabled_known: bool,
    pub used_pct: i64,
    pub plan_used_pct: i64,
    pub free_models: Vec<String>,
    pub reset_at: Option<SystemTime>,
    pub limit_kind: String,
    pub limit_until: Option<SystemTime>,
}

/// The daemon's persisted state for one model of one account.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersistedModel {
    pub limit_kind: String,
    pub limit_until: Option<SystemTime>,
    /// The daemon's verdict that this model must not be offered. Without this
    /// field the daemon's `excluded: true` was **silently dropped on parse** —
    /// the daemon marked a model dead, wrote it correctly, and the bridge went
    /// on serving it because the one fact that would have stopped it was not a
    /// field the bridge could read. NVIDIA's catalog lists 33 models and 16 of
    /// them 404 on `/chat/completions`; the daemon excluded every one and the
    /// bridge registered them regardless.
    ///
    /// Read with the bool helper rather than a serde attribute: this crate
    /// carries no serde, and its parser already reads an absent field as false.
    pub excluded: bool,
    /// The daemon's own status word for this model: `"Ok"` or `"Fail"`.
    ///
    /// Read so a catalog seeded from disk offers only what the daemon recorded as
    /// answering. The bridge's own fold never needed it — it decides from a live
    /// fetch — but a seed has nothing else to go on, and offering a model the
    /// daemon probed and refused is the defect rule 38a exists to prevent.
    pub status: String,
    pub free: bool,
    pub image_support: String,
    pub audio_support: String,
    pub video_support: String,
    pub context_window: i64,
    pub max_output_tokens: i64,
    /// The display name the daemon gave the model, when it learned one.
    pub label: String,
}

impl PersistedModel {
    /// Whether the daemon recorded this model as answering.
    pub fn servable(&self) -> bool {
        !self.excluded && self.status.eq_ignore_ascii_case("ok")
    }
}

/// The daemon's persisted state for one account's whole catalog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersistedProvider {
    pub models: HashMap<String, PersistedModel>,
}

/// StateFileCache memoises the parsed state files, keyed by path and validated
/// by mtime+size. A file that cannot be read keeps its previous parse instead
/// of reading as "no models": a transient read error must not empty the roster.
#[derive(Debug, Default)]
pub struct StateFileCache {
    entries: HashMap<PathBuf, CachedState>,
}

#[derive(Clone, Debug)]
struct CachedState {
    mod_time: Option<SystemTime>,
    size: u64,
    account: Option<PersistedAccount>,
    provider: Option<PersistedProvider>,
}

impl StateFileCache {
    /// The parsed account state at path.
    pub fn account(&mut self, path: &Path) -> Option<PersistedAccount> {
        self.load(path).and_then(|state| state.account)
    }

    /// The parsed provider state at path.
    pub fn provider(&mut self, path: &Path) -> Option<PersistedProvider> {
        self.load(path).and_then(|state| state.provider)
    }

    fn load(&mut self, path: &Path) -> Option<CachedState> {
        // A file that cannot be read keeps its PREVIOUS parse.
        //
        // The cache's own documentation promised this: "a transient read error must
        // not empty the roster." The code did the opposite — both `fs::metadata` and
        // `fs::read` returned `None` on failure, so a momentary stat or read error
        // yielded the empty roster the doc says must never happen, and the fold then
        // treated every model on that account as absent.
        //
        // The cached copy is only consulted on the mtime-and-size hit path; it was
        // never used as a fallback.
        let read_attempted = |path: &Path| -> Option<(Option<std::time::SystemTime>, u64, Vec<u8>)> {
            let metadata = fs::metadata(path).ok()?;
            let modified = metadata.modified().ok();
            let size = metadata.len();
            let body = fs::read(path).ok()?;
            Some((modified, size, body))
        };

        if let Some((modified, size, body)) = read_attempted(path) {
            if let Some(cached) = self
                .entries
                .get(path)
                .filter(|cached| cached.size == size && cached.mod_time == modified)
            {
                return Some(cached.clone());
            }
            let parsed = parse_json_value(&body);
            // A body that does not parse is not cached as a successful empty read.
            //
            // Storing `account: None, provider: None` under valid metadata means a
            // half-written state file reads as "no models" for as long as that
            // mtime and size hold — and the writers do write in two steps, so a
            // torn read is a real case rather than a hypothetical one. The previous
            // parse stays instead.
            let account = parsed.as_ref().and_then(parse_account);
            let provider = parsed.as_ref().and_then(parse_provider);
            if account.is_none() && provider.is_none() {
                return self.entries.get(path).cloned();
            }
            let entry = CachedState {
                mod_time: modified,
                size,
                account,
                provider,
            };
            self.entries.insert(path.to_path_buf(), entry.clone());
            return Some(entry);
        }

        // The file could not be read at all. Serve what was last parsed.
        self.entries.get(path).cloned()
    }
}

// The parsers below map the daemon's JSON onto the declared shapes. They are
// deliberately hand-written: the bridge must not pull a JSON crate for the
// files it reads from disk, and the shapes are fixed enough that a typed
// reader is clearer than a generic one.

/// object_get reads one key from a parsed object entry list.
pub(crate) fn object_get<'a>(
    entries: &'a [(String, JsonValue)],
    key: &str,
) -> Option<&'a JsonValue> {
    entries
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

fn parse_account(value: &JsonValue) -> Option<PersistedAccount> {
    let map = value.as_object()?;
    let str_field = |key: &str| {
        object_get(map, key)
            .and_then(|v| v.as_string())
            .map(|s| s.to_string())
            .unwrap_or_default()
    };
    let bool_field = |key: &str| {
        object_get(map, key)
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    };
    let int_field = |key: &str| object_get(map, key).and_then(|v| v.as_i64()).unwrap_or(0);
    Some(PersistedAccount {
        tier: str_field("tier"),
        plan_name: str_field("plan_name"),
        on_plan: bool_field("on_plan"),
        plan_exhausted: bool_field("plan_exhausted"),
        free_exhausted: bool_field("free_exhausted"),
        models_enabled: bool_field("models_enabled"),
        models_enabled_known: bool_field("models_enabled_known"),
        used_pct: int_field("used_pct"),
        plan_used_pct: int_field("plan_used_pct"),
        free_models: object_get(map, "free_models")
            .and_then(|v| v.as_array())
            .map(|list| {
                list.iter()
                    .filter_map(|item| item.as_string().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default(),
        reset_at: object_get(map, "reset_at").and_then(parse_timestamp),
        limit_kind: str_field("limit_kind"),
        limit_until: object_get(map, "limit_until").and_then(parse_timestamp),
    })
}

fn parse_provider(value: &JsonValue) -> Option<PersistedProvider> {
    let models = value.get("models")?.as_object()?;
    let str_field = |map: &[(String, JsonValue)], key: &str| {
        object_get(map, key)
            .and_then(|v| v.as_string())
            .map(|s| s.to_string())
            .unwrap_or_default()
    };
    let mut parsed = HashMap::new();
    for (id, model) in models {
        let Some(model_map) = model.as_object() else {
            continue;
        };
        parsed.insert(
            id.clone(),
            PersistedModel {
                status: str_field(model_map, "status"),
                label: str_field(model_map, "label"),
                excluded: object_get(model_map, "excluded")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                limit_kind: str_field(model_map, "limit_kind"),
                // Both shapes, through the same helper the account path uses.
                //
                // The daemon serialises `ModelState.limit_until` as a JSON INTEGER
                // of Unix nanoseconds (`stamp_serde` calls `serialize_i64`), so
                // reading only `as_string()` returned `None` for every model limit
                // the daemon ever wrote. `model_gated` treats a non-empty
                // `limit_kind` with a `None` `limit_until` as STILL IN FORCE, so a
                // rate-limited model stayed gated until the daemon rewrote the file.
                //
                // The same defect was fixed here for `PersistedAccount`, which routes
                // through `parse_timestamp`; the model path was missed, and the
                // consequence is permanent over-blocking of exactly the models that
                // were limited.
                limit_until: object_get(model_map, "limit_until")
                    .and_then(parse_timestamp),
                free: object_get(model_map, "free")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                image_support: str_field(model_map, "image_support"),
                audio_support: str_field(model_map, "audio_support"),
                video_support: str_field(model_map, "video_support"),
                context_window: object_get(model_map, "context_window")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
                max_output_tokens: object_get(model_map, "max_output_tokens")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
            },
        );
    }
    Some(PersistedProvider { models: parsed })
}

/// parse_rfc3339 reads the subset Go's time.Time marshals: RFC3339Nano with
/// A timestamp field, in either of the two shapes the daemon and the Go
/// original write. The daemon serialises `Stamp` as a JSON **integer of Unix
/// nanoseconds** (`stamp_serde` in the daemon's `service.rs`,
/// `serializer.serialize_i64`); the Go original, and this file's own test
/// fixtures, use an **RFC3339 string**. Reading only the string form made
/// every limit the daemon wrote parse as `None`, and `account_gated` /
/// `model_gated` treat a non-empty `limit_kind` with a `None` `limit_until` as
/// *still in force* — so a rate-limited account or model stayed gated
/// indefinitely instead of expiring at its own `limit_until`. That is
/// over-blocking: the opposite of the contract, which is that a limit clears
/// when it says it clears.
///
/// A negative number is the daemon's `Stamp::zero()` — a cleared limit — and
/// reads as `None` here, which the gating treats as "no limit in force". That
/// is the correct reading of a cleared limit, and it also papers over the
/// daemon's own `i128`-does-not-fit-`i64` wrap for that sentinel.
fn parse_timestamp(value: &JsonValue) -> Option<SystemTime> {
    match value {
        JsonValue::Number(number) => {
            // The daemon writes Unix nanoseconds as an i64; this parser's JSON
            // value holds an f64, so the integer arrives as a float. Current
            // dates in nanoseconds (~1.7e18) exceed f64's exact-integer
            // range (2^53 ≈ 9e15), so the low-order digits are not guaranteed
            // — but a limit timestamp only needs second resolution to decide
            // "has this expired", and the sub-second loss is immaterial to
            // that question. A value that is not finite, or that lands at or
            // before the epoch, reads as None: the daemon's cleared-limit
            // sentinel is non-positive, and "no limit in force" is the right
            // reading of it.
            if !number.is_finite() || *number <= 0.0 {
                return None;
            }
            let nanos = *number as i128;
            let secs = nanos / 1_000_000_000;
            let subs = (nanos % 1_000_000_000) as u32;
            Some(SystemTime::UNIX_EPOCH + std::time::Duration::new(secs as u64, subs))
        }
        JsonValue::String(text) => parse_rfc3339(text),
        _ => None,
    }
}

/// the Z or an offset. Unparseable timestamps read as None rather than
/// poisoning the whole record.
fn parse_rfc3339(text: &str) -> Option<SystemTime> {
    let text = text.trim();
    if text.len() < 20 {
        return None;
    }
    let year: i64 = text.get(0..4)?.parse().ok()?;
    let month: u32 = text.get(5..7)?.parse().ok()?;
    let day: u32 = text.get(8..10)?.parse().ok()?;
    let hour: u32 = text.get(11..13)?.parse().ok()?;
    let minute: u32 = text.get(14..16)?.parse().ok()?;
    let second: u32 = text.get(17..19)?.parse().ok()?;
    let days = days_from_civil(year, month, day);
    let mut seconds = days * 86_400 + (hour as i64) * 3600 + (minute as i64) * 60 + second as i64;
    // A timezone offset shifts back to UTC.
    let offset = if text.len() > 19 {
        match &text[19..20] {
            "Z" => 0,
            "+" => parse_offset(&text[19..]),
            "-" => parse_offset(&text[19..]),
            "." => zone_offset(&text[20..]),
            _ => 0,
        }
    } else {
        0
    };
    seconds -= offset;
    Some(UNIX_EPOCH + std::time::Duration::from_secs(seconds.max(0) as u64))
}

fn parse_offset(text: &str) -> i64 {
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let rest = &text[1..];
    let hours: i64 = rest.get(0..2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let minutes: i64 = rest.get(3..5).and_then(|s| s.parse().ok()).unwrap_or(0);
    sign * (hours * 3600 + minutes * 60)
}

fn zone_offset(text: &str) -> i64 {
    // After the fractional seconds the offset begins at the zone marker.
    for (index, ch) in text.char_indices() {
        if ch == '+' || ch == '-' {
            return parse_offset(&text[index..]);
        }
        if ch == 'Z' {
            return 0;
        }
    }
    0
}

/// days_from_civil is the calendar inverse of the civil-from-days algorithm the
/// timestamp writer uses (so a round trip closes).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy as i64;
    era * 146_097 + doe - 719_468
}

fn push_string(out: &mut String, value: &str) {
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
}

/// The writer half of the reader above: the bridge parses provider bodies and
/// client requests into this value and has to put them back on a wire, so both
/// directions live beside each other rather than pulling a JSON crate for one.
impl JsonValue {
    /// to_json renders the value; an object keeps the order it was parsed with,
    /// which is the order the Go code marshals the same shape in.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }

    fn write_json(&self, out: &mut String) {
        match self {
            JsonValue::Null => out.push_str("null"),
            JsonValue::Bool(true) => out.push_str("true"),
            JsonValue::Bool(false) => out.push_str("false"),
            JsonValue::Number(value) => out.push_str(&format!("{value}")),
            JsonValue::String(value) => push_string(out, value),
            JsonValue::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write_json(out);
                }
                out.push(']');
            }
            JsonValue::Object(entries) => {
                out.push('{');
                for (index, (name, value)) in entries.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    push_string(out, name);
                    out.push(':');
                    value.write_json(out);
                }
                out.push('}');
            }
        }
    }

    /// set replaces (or inserts) one object key, so a body can be rewritten in
    /// place without rebuilding it field by field.
    pub fn set(&mut self, key: &str, value: JsonValue) {
        if let Some(entries) = self.as_object_mut() {
            if let Some(slot) = entries.iter_mut().find(|(name, _)| name == key) {
                slot.1 = value;
                return;
            }
            entries.push((key.to_string(), value));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Request;
    use crate::server::{Account, Config, Loopback, Server};
    use std::time::Duration;

    fn write_state(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, body).expect("write state");
        path
    }

    /// A server that routes one family to the loopback upstream, standing in
    /// for the real account rotation. The bridge talks to the provider over
    /// TCP, so a marker assertion is made against a real request rather than
    /// against a mocked resolve.
    fn chat_server_at(upstream: &Loopback, family: &str, free_suffix: bool) -> Server {
        Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port: 0,
            auth_token: "tok".to_string(),
            allow_anonymous: false,
            state_dir: String::new(),
            accounts: vec![Account {
                id: format!("{family}1"),
                family: family.to_string(),
                base_url: upstream.url().to_string(),
                key: "k1".to_string(),
                free_suffix,
                api_key_header: String::new(),
                extra_headers: Default::default(),
            }],
            cooldown: Duration::from_secs(120),
            ..Default::default()
        })
    }

    fn chat(id: &str) -> Request {
        Request {
            method: "POST".to_string(),
            path: "/v1/chat/completions".to_string(),
            route: "/v1/chat/completions".to_string(),
            query: Vec::new(),
            headers: vec![("Authorization".to_string(), "Bearer tok".to_string())],
            body: format!(r#"{{"model":"{id}","messages":[{{"role":"user","content":"hi"}}]}}"#)
                .into_bytes(),
        }
    }

    fn entry(id: &str, model: &str) -> CatalogEntry {
        CatalogEntry {
            seen_at: None,
            id: id.to_string(),
            family: family_of(id).to_string(),
            model: model.to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }
    }

    /// The free-marker suffix is per-family data, not one constant shared by
    /// every provider: `:free` for OpenRouter and Token Harbor, `-free` for
    /// ZenMux, both for TokenRouter, and none for a family that serves every
    /// model free.
    #[test]
    fn the_free_marker_is_per_family_data() {
        assert_eq!(free_marker("tokenharbor"), FreeMarker::Colon);
        assert_eq!(free_marker("openrouter"), FreeMarker::Colon);
        assert_eq!(
            free_marker("TOKENHARBOR"),
            FreeMarker::Colon,
            "the lookup is case-insensitive"
        );
        assert_eq!(free_marker("zenmux"), FreeMarker::Hyphen);
        assert_eq!(free_marker("tokenrouter"), FreeMarker::Both);
        assert_eq!(free_marker("nvidia"), FreeMarker::None);
        assert_eq!(
            free_marker("a-family-with-no-row"),
            FreeMarker::Colon,
            "an unrowed family keeps the historical spelling"
        );
        assert!(marks_free("tokenharbor"));
        assert!(marks_free("zenmux"));
        assert!(marks_free("tokenrouter"));
        assert!(!marks_free("nvidia"), "an all-free family marks nothing");
        assert_eq!(free_marker("tokenharbor").as_str(), ":free");
        assert_eq!(free_marker("zenmux").as_str(), "-free");
        // A settings row names the marker, and an unknown spelling is not a
        // guess.
        assert_eq!(FreeMarker::from_name("-free"), Some(FreeMarker::Hyphen));
        assert_eq!(FreeMarker::from_name(":free"), Some(FreeMarker::Colon));
        assert_eq!(FreeMarker::from_name("both"), Some(FreeMarker::Both));
        assert_eq!(FreeMarker::from_name("none"), Some(FreeMarker::None));
        assert_eq!(FreeMarker::from_name("perhaps"), None);
    }

    /// A `:free` family has its free ids marked with a colon suffix, and the
    /// marking is idempotent: a second marker is never appended.
    #[test]
    fn a_colon_family_marks_a_free_id_with_a_colon_suffix() {
        assert_eq!(mark_free("tokenharbor", "free-model"), "free-model:free");
        assert_eq!(
            mark_free("tokenharbor", "free-model:free"),
            "free-model:free"
        );
        // A nested upstream id keeps every segment; the marker is a suffix on
        // the whole id, never a new path segment.
        assert_eq!(
            mark_free("tokenharbor", "deepseek/deepseek-v4.1-flash"),
            "deepseek/deepseek-v4.1-flash:free"
        );
    }

    /// A `-free` family has its free ids marked with a hyphen suffix, in the
    /// spelling its own catalog publishes.
    #[test]
    fn a_hyphen_family_marks_a_free_id_with_a_hyphen_suffix() {
        assert_eq!(
            mark_free("zenmux", "z-ai/glm-4.7-flash"),
            "z-ai/glm-4.7-flash-free"
        );
        assert_eq!(
            mark_free("zenmux", "z-ai/glm-4.7-flash-free"),
            "z-ai/glm-4.7-flash-free"
        );
    }

    /// A family that publishes both spellings is never double-marked: the
    /// marker the provider already put in the id survives untouched.
    #[test]
    fn a_family_publishing_both_spellings_is_never_double_marked() {
        assert_eq!(
            mark_free("tokenrouter", "deepseek/deepseek-v4.1-flash-1017-free"),
            "deepseek/deepseek-v4.1-flash-1017-free"
        );
        assert_eq!(
            mark_free(
                "tokenrouter",
                "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free"
            ),
            "nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free"
        );
        // With no marker of its own to keep, the family is written in the
        // spelling that needs no colon.
        assert_eq!(
            mark_free("tokenrouter", "deepseek/deepseek-v4.1-flash"),
            "deepseek/deepseek-v4.1-flash-free"
        );
    }

    /// The served id carries the upstream id in full: nested stays nested, the
    /// marker is a suffix on it, and nothing collapses.
    #[test]
    fn the_served_id_keeps_every_nested_segment_around_a_free_suffix() {
        assert_eq!(
            served_id("tokenharbor", "deepseek/deepseek-v4.1-flash-1017-free"),
            "tokenharbor/deepseek/deepseek-v4.1-flash-1017-free"
        );
        assert_eq!(
            served_id("zenmux", "z-ai/glm-4.7-flash-free"),
            "zenmux/z-ai/glm-4.7-flash-free"
        );
        // A family prefix the upstream already carries is stripped exactly
        // once; the vendor segment behind it is not.
        assert_eq!(
            served_id("nvidia", "nvidia/moonshotai/kimi-k3.1-pro"),
            "nvidia/moonshotai/kimi-k3.1-pro"
        );
        assert_eq!(family_of("tokenharbor/deepseek/x-free"), "tokenharbor");
        assert_eq!(family_of("tokenharbor/"), "tokenharbor");
        assert_eq!(family_of("plain-id"), "plain-id");
    }

    /// A `-free` id resolves for the family that publishes it, and the
    /// upstream receives the provider's nested id in full.
    #[test]
    fn a_hyphen_free_id_resolves_and_relays_for_the_family_that_uses_it() {
        let upstream = Loopback::json(r#"{"choices":[{"message":{"content":"hi"}}]}"#);
        let s = chat_server_at(&upstream, "zenmux", false);
        s.set_catalog(vec![entry(
            "zenmux/z-ai/glm-4.7-flash-free",
            "z-ai/glm-4.7-flash-free",
        )]);
        let (resolved, bare) = s
            .resolve("zenmux/z-ai/glm-4.7-flash-free")
            .expect("the -free id resolves for the family that publishes it");
        assert_eq!(resolved.id, "zenmux/z-ai/glm-4.7-flash-free");
        assert_eq!(bare, "z-ai/glm-4.7-flash-free");
        let response = s.route(&chat("zenmux/z-ai/glm-4.7-flash-free"));
        assert_eq!(
            response.status,
            200,
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        let sent = String::from_utf8_lossy(&upstream.captured().body).to_string();
        assert!(
            sent.contains(r#""model":"z-ai/glm-4.7-flash-free""#),
            "the upstream receives the nested id in full: {sent}"
        );
        assert!(
            !sent.contains(r#""model":"glm-4.7-flash-free""#),
            "the last segment must not collapse: {sent}"
        );
    }

    /// The same `-free` id does NOT resolve for a `:free` family. The bridge
    /// does not translate one spelling into the other, because neither
    /// provider serves the translated id.
    ///
    /// This is asserted end to end through the rotation. Note the boundary:
    /// `Server::resolve` (rust/crates/omega-bridge/src/server.rs) still falls
    /// back to a hardcoded `format!("{id}:free")`, so a family whose catalog
    /// happens to carry a `-free`-suffixed upstream id is still answered by
    /// that fallback today. The rule this crate owns is asserted below in
    /// [`the_hyphen_convention_is_not_a_synonym_for_the_colon_one`], and
    /// switching resolve to [`entry_for`] is the change that closes it.
    #[test]
    fn a_hyphen_free_id_does_not_resolve_for_a_colon_family() {
        let upstream = Loopback::json(r#"{"choices":[{"message":{"content":"hi"}}]}"#);
        let s = chat_server_at(&upstream, "tokenharbor", true);
        s.set_catalog(vec![entry("tokenharbor/free-model:free", "free-model")]);
        // The hyphen spelling of the same model is a different id.
        assert!(
            s.resolve("tokenharbor/free-model-free").is_none(),
            "a -free id is not a synonym for a :free id"
        );
        let response = s.route(&chat("tokenharbor/free-model-free"));
        assert_eq!(
            response.status,
            404,
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(
            body.contains("tokenharbor/free-model:free"),
            "the 404 names the id the family actually serves: {body}"
        );
        assert!(
            upstream.quiet(),
            "the refusal is the bridge's own: no upstream call may be made"
        );
    }

    /// The rule resolve has to follow: a family's own spelling is the only one
    /// accepted, so a `-free` id is neither rewritten into `:free` nor found
    /// through a `:free` catalog entry of a family that does not publish it.
    #[test]
    fn the_hyphen_convention_is_not_a_synonym_for_the_colon_one() {
        let asked = "tokenharbor/deepseek/deepseek-v4.1-flash-1017-free";
        let marked = "tokenharbor/deepseek/deepseek-v4.1-flash-1017-free:free";
        // A colon family yields no variant for a hyphen-spelled id.
        assert!(
            free_variants("tokenharbor", asked).is_empty(),
            "the bridge must not invent a spelling the family does not publish"
        );
        let mut entries = HashMap::new();
        entries.insert(
            marked.to_string(),
            entry(marked, "deepseek/deepseek-v4.1-flash-1017-free"),
        );
        assert!(entry_for(&entries, asked).is_none());
        // The same id under a hyphen family, with the id the catalog carries.
        let hyphen = "zenmux/z-ai/glm-4.7-flash-free";
        let mut zenmux = HashMap::new();
        zenmux.insert(hyphen.to_string(), entry(hyphen, "z-ai/glm-4.7-flash-free"));
        assert!(entry_for(&zenmux, hyphen).is_some());
        // A family that publishes both accepts either spelling of the same
        // model, so the hyphen id reaches the colon-marked entry.
        let mut both = HashMap::new();
        let router_colon = "tokenrouter/deepseek/deepseek-v4.1-flash-1017-free:free";
        both.insert(
            router_colon.to_string(),
            entry(router_colon, "deepseek/deepseek-v4.1-flash-1017-free"),
        );
        let router_hyphen = "tokenrouter/deepseek/deepseek-v4.1-flash-1017-free";
        assert!(entry_for(&both, router_hyphen).is_some());
        // And a colon id of a different model of that family is not invented.
        assert!(entry_for(&both, "tokenrouter/paid-model").is_none());
    }

    /// A `:free` family resolves the id it advertises and the unmarked id that
    /// names the same model, exactly as Go's resolve did.
    #[test]
    fn a_colon_family_resolves_both_its_marked_and_unmarked_free_id() {
        let upstream = Loopback::json(r#"{"choices":[{"message":{"content":"hi"}}]}"#);
        let s = chat_server_at(&upstream, "tokenharbor", true);
        s.set_catalog(vec![entry("tokenharbor/free-model:free", "free-model")]);
        for asked in ["tokenharbor/free-model:free", "tokenharbor/free-model"] {
            let (resolved, bare) = s
                .resolve(asked)
                .unwrap_or_else(|| panic!("{asked} must resolve"));
            assert_eq!(resolved.id, "tokenharbor/free-model:free");
            assert_eq!(bare, "free-model");
        }
        // A hyphen spelling of the same model is a different id, not a synonym.
        assert!(
            s.resolve("tokenharbor/free-model-free").is_none(),
            "a family that publishes :free does not also answer -free"
        );
    }

    /// A fetched catalog for a `-free` family keeps the id the provider
    /// publishes: the marker is the provider's own, the bridge adds none of
    /// its own, and every nested segment survives.
    #[test]
    fn a_fetched_hyphen_catalog_keeps_the_published_free_id() {
        let dir =
            std::env::temp_dir().join(format!("omega-bridge-free-marker-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");
        let upstream = Loopback::json(
            r#"{"data":[
                {"id":"z-ai/glm-4.7-flash-free","endpoint":"/v1/chat/completions"},
                {"id":"z-ai/glm-4.6v-flash-free","endpoint":"/v1/chat/completions"}
            ]}"#,
        );
        let s = chat_server_at(&upstream, "zenmux", false);
        s.refresh_catalog().expect("refresh");
        let catalog = s.catalog();
        assert_eq!(catalog.len(), 2, "catalog = {catalog:?}");
        for entry in &catalog {
            assert!(entry.free, "both published ids are free: {entry:?}");
            assert_eq!(
                entry.id.matches('/').count(),
                2,
                "one family prefix plus the vendor segment: {entry:?}"
            );
            assert!(
                entry.id.ends_with("-free") && !entry.id.ends_with(":free"),
                "the provider's own marker survives and gains no second one: {entry:?}"
            );
        }
        assert!(
            catalog
                .iter()
                .any(|entry| entry.id == "zenmux/z-ai/glm-4.7-flash-free")
        );
        let (_, bare) = s
            .resolve("zenmux/z-ai/glm-4.7-flash-free")
            .expect("resolves");
        assert_eq!(bare, "z-ai/glm-4.7-flash-free");
        let _ = fs::remove_dir_all(&dir);
    }

    /// The doubling defect this datum fixes: a family whose ids already end in
    /// `-free` is never served with a second marker on top. Before the marker
    /// became per-family data, `refresh_catalog` appended a hardcoded `:free`
    /// to every free id, so this account served
    /// `zenmux/z-ai/glm-4.7-flash-free:free` — an id no client would type and
    /// no provider accepts.
    #[test]
    fn a_hyphen_family_is_never_double_marked_when_the_listing_is_mixed() {
        let dir =
            std::env::temp_dir().join(format!("omega-bridge-double-marker-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");
        // A listing that mixes free and paid ids, which is when a marked
        // family marks at all: the persisted state is the only source of
        // "mixed", so it is written rather than assumed.
        fs::write(
            dir.join("zenmux1.state.json"),
            r#"{"models":{"z-ai/glm-4.7-flash-free":{"free":true},"z-ai/glm-4.6v":{"free":false}}}"#,
        )
        .expect("write state");
        let upstream = Loopback::json(
            r#"{"data":[{"id":"z-ai/glm-4.7-flash-free","endpoint":"/v1/chat/completions"}]}"#,
        );
        let s = Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port: 0,
            auth_token: "tok".to_string(),
            allow_anonymous: false,
            state_dir: dir.to_string_lossy().to_string(),
            accounts: vec![Account {
                id: "zenmux1".to_string(),
                family: "zenmux".to_string(),
                base_url: upstream.url().to_string(),
                key: "k1".to_string(),
                free_suffix: true,
                api_key_header: String::new(),
                extra_headers: Default::default(),
            }],
            cooldown: Duration::from_secs(120),
            ..Default::default()
        });
        s.refresh_catalog().expect("refresh");
        let catalog = s.catalog();
        assert_eq!(catalog.len(), 1, "catalog = {catalog:?}");
        assert_eq!(catalog[0].id, "zenmux/z-ai/glm-4.7-flash-free");
        assert!(catalog[0].free);
        // One marker, not two: the provider's own `-free` survives and gains
        // no colon beside it.
        assert!(
            catalog[0].id.ends_with("-free") && !catalog[0].id.ends_with(":free"),
            "the id must not be double-marked: {}",
            catalog[0].id
        );
        assert_eq!(
            catalog[0].id.matches("-free").count(),
            1,
            "one marker only: {}",
            catalog[0].id
        );
        // And the model the provider accepts is the id it published, in full.
        assert_eq!(catalog[0].model, "z-ai/glm-4.7-flash-free");
        let _ = fs::remove_dir_all(&dir);
    }

    /// The served id never carries a collapsed last segment: a client that
    /// drops the vendor segment is answered 404 with the full nested id.
    #[test]
    fn the_served_id_never_drops_the_upstreams_nested_segment() {
        let upstream = Loopback::json(r#"{"choices":[{"message":{"content":"hi"}}]}"#);
        let s = chat_server_at(&upstream, "tokenharbor", true);
        s.set_catalog(vec![entry(
            "tokenharbor/deepseek/deepseek-v4.1-flash-1017-free:free",
            "deepseek/deepseek-v4.1-flash-1017-free",
        )]);
        let collapsed = "tokenharbor/deepseek-v4.1-flash-1017-free";
        assert!(
            !s.catalog().iter().any(|entry| entry.id == collapsed),
            "the catalog must not carry a collapsed id"
        );
        let response = s.route(&chat(collapsed));
        assert_eq!(
            response.status,
            404,
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(
            body.contains("tokenharbor/deepseek/deepseek-v4.1-flash-1017-free:free"),
            "the 404 must carry the full nested id: {body}"
        );
    }

    #[test]
    fn the_account_state_parses_from_the_daemons_shape() {
        let dir = std::env::temp_dir().join("omega-bridge-cache-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");
        let path = write_state(
            &dir,
            "nvidia1.account.json",
            r#"{"tier":"free","free_exhausted":false,"used_pct":42,"reset_at":"2026-12-10T00:00:00Z","limit_kind":"rate"}"#,
        );
        let mut cache = StateFileCache::default();
        let account = cache.account(&path).expect("parses");
        assert_eq!(account.tier, "free");
        assert_eq!(account.used_pct, 42);
        assert_eq!(account.limit_kind, "rate");
        assert!(account.reset_at.is_some());
        // A second read is the cached copy, and the cache is validated by
        // mtime+size rather than by identity.
        let again = cache.account(&path).expect("cached");
        assert_eq!(again, account);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_provider_state_parses_models_and_media_support() {
        let dir = std::env::temp_dir().join("omega-bridge-provider-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");
        let path = write_state(
            &dir,
            "hms1.state.json",
            r#"{"models":{"free-model:free":{"free":true,"image_support":"yes","context_window":128000},"paid-model":{"free":false}}}"#,
        );
        let mut cache = StateFileCache::default();
        let provider = cache.provider(&path).expect("parses");
        let free = provider
            .models
            .get("free-model:free")
            .expect("the free model");
        assert!(free.free);
        assert_eq!(free.image_support, "yes");
        assert_eq!(free.context_window, 128_000);
        let paid = provider.models.get("paid-model").expect("the paid model");
        assert!(!paid.free);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_changed_file_is_reparsed() {
        let dir = std::env::temp_dir().join("omega-bridge-invalidate-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");
        let path = write_state(&dir, "a.account.json", r#"{"tier":"free"}"#);
        let mut cache = StateFileCache::default();
        assert_eq!(cache.account(&path).expect("first").tier, "free");
        // A different size invalidates the entry; the mtime granularity is
        // bypassed because the size cannot match.
        fs::write(&path, r#"{"tier":"plan"}"#).expect("rewrite");
        assert_eq!(cache.account(&path).expect("second").tier, "plan");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rfc3339_round_trips() {
        let stamp = parse_rfc3339("1970-01-01T00:00:00Z").expect("epoch");
        assert_eq!(stamp, UNIX_EPOCH);
        let stamp = parse_rfc3339("2026-12-10T05:14:34Z").expect("today");
        let secs = stamp
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default();
        assert_eq!(secs, 1_796_879_674);
        let stamp = parse_rfc3339("2026-12-10T06:14:34+01:00").expect("offset");
        assert_eq!(
            stamp
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or_default(),
            1_796_879_674
        );
    }

    #[test]
    fn the_entry_json_is_the_shape_v1_models_serves() {
        let entry = CatalogEntry {
            seen_at: None,
            id: "nvidia/nemotron-3.5-bolt-e4b".to_string(),
            family: "nvidia".to_string(),
            model: "nemotron-3.5-bolt-e4b".to_string(),
            free: true,
            label: "Bolts".to_string(),
            context: 131_072,
            max_output: 0,
            modalities: vec!["text".to_string(), "image".to_string()],
            image_verdict: None,
        };
        let json = entry.to_json();
        assert!(json.contains("\"id\":\"nvidia/nemotron-3.5-bolt-e4b\""));
        assert!(json.contains("\"family\":\"nvidia\""));
        assert!(json.contains("\"free\":true"));
        assert!(json.contains("\"context_window\":131072"));
        assert!(!json.contains("max_output_tokens"), "a zero is omitted");
        assert!(json.contains("\"modalities\":[\"text\",\"image\"]"));
    }
}

/// A minimal JSON value, enough for the daemon's state files and the request
/// bodies the bridge reads. It lives here because the crate has no JSON
/// dependency and the shapes it parses are fixed.
impl JsonValue {
    /// Builds an object from (key, value) pairs, preserving order.
    pub(crate) fn obj(entries: Vec<(&str, JsonValue)>) -> JsonValue {
        JsonValue::Object(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    pub(crate) fn str(value: impl Into<String>) -> JsonValue {
        JsonValue::String(value.into())
    }

    pub(crate) fn num(value: i64) -> JsonValue {
        JsonValue::Number(value as f64)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn as_object(&self) -> Option<&Vec<(String, JsonValue)>> {
        match self {
            JsonValue::Object(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn as_object_mut(&mut self) -> Option<&mut Vec<(String, JsonValue)>> {
        match self {
            JsonValue::Object(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn as_array_mut(&mut self) -> Option<&mut Vec<JsonValue>> {
        match self {
            JsonValue::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&Vec<JsonValue>> {
        match self {
            JsonValue::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_string(&self) -> Option<&str> {
        match self {
            JsonValue::String(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            JsonValue::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            JsonValue::Number(value) => Some(*value as i64),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            JsonValue::Number(value) => Some(*value),
            _ => None,
        }
    }
}

impl JsonValue {
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        self.as_object()?
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }
}

/// parse_json_value reads one JSON document. It is not a general parser: it
/// covers the shapes this crate consumes and reports the offset of a failure.
pub fn parse_json_value(body: &[u8]) -> Option<JsonValue> {
    let text = std::str::from_utf8(body).ok()?.trim();
    let mut parser = JsonParser { text, pos: 0 };
    parser.skip_space();
    let value = parser.parse_value()?;
    parser.skip_space();
    if parser.pos == parser.text.len() {
        Some(value)
    } else {
        None
    }
}

struct JsonParser<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_space(&mut self) {
        while let Some(ch) = self.text[self.pos..].chars().next() {
            if ch.is_whitespace() {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn expect(&mut self, want: char) -> Option<()> {
        if self.peek() == Some(want) {
            self.pos += want.len_utf8();
            Some(())
        } else {
            None
        }
    }

    fn parse_value(&mut self) -> Option<JsonValue> {
        match self.peek()? {
            '{' => self.parse_object(),
            '[' => self.parse_array(),
            '"' => self.parse_string().map(JsonValue::String),
            't' => self.parse_literal("true", JsonValue::Bool(true)),
            'f' => self.parse_literal("false", JsonValue::Bool(false)),
            'n' => self.parse_literal("null", JsonValue::Null),
            '-' | '0'..='9' => self.parse_number(),
            _ => None,
        }
    }

    fn parse_literal(&mut self, text: &str, value: JsonValue) -> Option<JsonValue> {
        if self.text[self.pos..].starts_with(text) {
            self.pos += text.len();
            Some(value)
        } else {
            None
        }
    }

    fn parse_object(&mut self) -> Option<JsonValue> {
        self.expect('{')?;
        let mut entries = Vec::new();
        self.skip_space();
        if self.peek() == Some('}') {
            self.pos += 1;
            return Some(JsonValue::Object(entries));
        }
        loop {
            self.skip_space();
            let key = self.parse_string()?;
            self.skip_space();
            self.expect(':')?;
            self.skip_space();
            let value = self.parse_value()?;
            entries.push((key, value));
            self.skip_space();
            match self.bump()? {
                ',' => continue,
                '}' => return Some(JsonValue::Object(entries)),
                _ => return None,
            }
        }
    }

    fn parse_array(&mut self) -> Option<JsonValue> {
        self.expect('[')?;
        let mut items = Vec::new();
        self.skip_space();
        if self.peek() == Some(']') {
            self.pos += 1;
            return Some(JsonValue::Array(items));
        }
        loop {
            self.skip_space();
            items.push(self.parse_value()?);
            self.skip_space();
            match self.bump()? {
                ',' => continue,
                ']' => return Some(JsonValue::Array(items)),
                _ => return None,
            }
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            let ch = self.bump()?;
            match ch {
                '"' => return Some(out),
                '\\' => {
                    let escape = self.bump()?;
                    match escape {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'u' => {
                            let hex: String = (0..4).map(|_| self.bump().unwrap_or('\0')).collect();
                            let code = u32::from_str_radix(&hex, 16).ok()?;
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        _ => return None,
                    }
                }
                c if (c as u32) < 0x20 => return None,
                c => out.push(c),
            }
        }
    }

    fn parse_number(&mut self) -> Option<JsonValue> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.pos += 1;
        }
        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() || ch == '.' || ch == 'e' || ch == 'E' || ch == '+' || ch == '-'
            {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
        self.text[start..self.pos]
            .parse::<f64>()
            .ok()
            .map(JsonValue::Number)
    }
}
