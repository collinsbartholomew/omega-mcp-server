//! capability.rs — what a probe learned about one model, and whether that is
//! enough to register it.
//!
//! AGENTS.md rule 38: "Capability is probed, never hardcoded. Whether a model
//! accepts image, video or audio input, whether it is free, what its context
//! window is and what reasoning effort it supports are all discovered by
//! probing before registration. A hand-written table of model names,
//! categories or capabilities is a bug, not a shortcut."
//!
//! The gap this closed (D-013): `service.rs` learns `context_windows`,
//! `thinking` and `free` — but nothing gated registration on what was
//! learned, and `gate` had zero callers: a model was written into a client's
//! config whether or not it was ever probed. The probe learned the things;
//! nothing acted on them. The registration path now builds one
//! [`Capability`] per catalog model (`service.rs —
//! capability_for_catalog_entry`) and consults [`gate`] per model
//! (`service.rs — gate_catalog`): a model whose context window nothing
//! established is registered — the daemon's contract has always been to
//! serve what the provider lists — but its fact stays [`Source::Unknown`],
//! and the daemon says so in the provider's log line, because a missing
//! window makes the bridge's over-context refusal silent.
//!
//! Every field carries its SOURCE. "The tool decided" is not an answer an
//! operator can act on, and rule 38's whole point is that a hand-written value
//! is a bug — so a value with no provenance is exactly the bug this module
//! exists to prevent.
//!
//! Contract: `rust/verify/research/REGISTRATION-PATTERNS.md` §"the probe-before-
//! register requirements", which names each fact and the one honest source it
//! may come from.

use std::collections::BTreeMap;

use crate::service::ProbeResult;

/// Where one fact came from. A fact with no source is the defect rule 38 names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The provider's own model metadata — `/v1/models`, or the family's
    /// catalog route. The strongest source, and the one most clients expect.
    ProviderMetadata,
    /// A probe the tool ran: a request the provider answered.
    Probed,
    /// The operator stated it. Honest, but weaker than either above, and the
    /// report must say so.
    Operator,
    /// Nothing established it. The gate refuses on this, and the report names
    /// it rather than guessing.
    Unknown,
}

impl Source {
    /// The word a report shows.
    pub fn label(self) -> &'static str {
        match self {
            Source::ProviderMetadata => "provider metadata",
            Source::Probed => "probed",
            Source::Operator => "operator-stated",
            Source::Unknown => "not established",
        }
    }
}

/// One fact about one model, with where it came from.
#[derive(Clone, Debug)]
pub struct Fact<T> {
    pub value: Option<T>,
    pub source: Source,
}

/// An unestablished fact is the default, and it defaults to `Unknown` on
/// purpose: a `Capability` built by `Default` must not accidentally claim a
/// source. `Option<T>` is `None` for every `T`, so this needs no bound.
impl<T> Default for Fact<T> {
    fn default() -> Self {
        Fact {
            value: None,
            source: Source::Unknown,
        }
    }
}

impl<T> Fact<T> {
    /// A fact nothing established. The gate refuses on these.
    pub fn unknown() -> Self {
        Fact {
            value: None,
            source: Source::Unknown,
        }
    }

    /// A fact the provider's own metadata carries.
    pub fn from_provider(value: T) -> Self {
        Fact {
            value: Some(value),
            source: Source::ProviderMetadata,
        }
    }

    /// A fact a probe established.
    pub fn from_probe(value: T) -> Self {
        Fact {
            value: Some(value),
            source: Source::Probed,
        }
    }

    /// A fact the operator stated. Weaker than the two above, and the report
    /// must be able to tell them apart.
    pub fn from_operator(value: T) -> Self {
        Fact {
            value: Some(value),
            source: Source::Operator,
        }
    }

    /// Whether this fact is established well enough to register on.
    pub fn established(&self) -> bool {
        self.value.is_some() && self.source != Source::Unknown
    }
}

/// What the tool learned about one model before it may be registered.
#[derive(Clone, Debug, Default)]
pub struct Capability {
    /// The model id this record is about.
    pub model: String,
    /// Whether the provider serves it at all. A 200 is not automatically this:
    /// see `is_health_answer`.
    pub active: Fact<bool>,
    /// The context window. `REGISTRATION-PATTERNS.md` establishes that nine
    /// clients cannot be told one at all, and that a guessed window written
    /// into the other fifteen is a truncation defect.
    pub context_window: Fact<i64>,
    /// The reasoning-effort levels the model advertises. codex's own schema
    /// states the value is "advertised by the model", so an absent set is a
    /// fact, not a default.
    pub effort_levels: Fact<Vec<String>>,
    /// The capabilities the model carries.
    pub capabilities: Fact<Vec<String>>,
    /// Whether the model is free. Decided by the family's `:free` rule, not by
    /// a name table.
    pub free: Fact<bool>,
    /// Whether this family's 200 is a health answer. GitHub Models and
    /// Hyperbolic answer 200 on every route while serving nothing, so for them
    /// a 200 proves nothing and the gate must not read it as alive.
    /// `probeshape.rs` carries `liveness_is_health_answer` for exactly this.
    pub is_health_answer: bool,
    /// Every source this record drew on, for a report that can be audited.
    pub provenance: BTreeMap<String, String>,
}

impl Capability {
    /// A record for a model nothing has been learned about.
    ///
    /// The liveness flag is left at `Default`'s `false` on purpose, so this
    /// constructor and [`Default`](Capability::default) agree: a model nothing
    /// has probed belongs to no family known to answer a lying 200, and the
    /// flag is set from the family's row
    /// (`probeshape.rs — FamilyProbe::liveness_is_health_answer`) when there
    /// is one. Claiming `true` here would make every unprobed model read as
    /// though its family's status were worthless.
    pub fn unprobed(model: &str) -> Self {
        Capability {
            model: model.to_string(),
            ..Capability::default()
        }
    }

    /// Whether the provider's answer means the model is served.
    ///
    /// This is the whole reason `is_health_answer` exists: for a family whose
    /// health answer lies, a 200 is not evidence of anything, and reading it as
    /// aliveness is how a dead model gets registered. The flag reads exactly
    /// the way it is named: `true` is the family whose 200 proves nothing (so
    /// only the answer's own content proves it), and `false` is the ordinary
    /// family whose 200 is the 200 it looks like.
    pub fn provider_says_active(&self, status: u16, had_content: bool) -> bool {
        if self.is_health_answer {
            // A family whose 200 means nothing: only actual content proves it.
            return had_content;
        }
        (200..300).contains(&status)
    }
}

/// Why a model may or may not be registered. Four reasons, each distinct,
/// because "it failed" tells an operator nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Registration {
    /// Never attempted. The most common state and the one a hand-written table
    /// would hide.
    NotProbed,
    /// Probed, and the provider refused or returned nothing.
    Inactive(String),
    /// Probed and answered, but the modes or the context window are not
    /// established — so the client would guess, and a guess is a defect.
    ShapeUnknown(Vec<String>),
    /// Known well enough to register.
    MayRegister,
}

impl Registration {
    /// Whether this model may be registered.
    pub fn may_register(&self) -> bool {
        matches!(self, Registration::MayRegister)
    }

    /// The reason a report shows. A bare refusal is a rule-43 defect.
    pub fn reason(&self) -> String {
        match self {
            Registration::NotProbed => {
                "not probed: no probe has established this model, and rule 38 forbids \
                 registering an unprobed capability"
                    .to_string()
            }
            Registration::Inactive(why) => {
                format!("the provider refused or returned nothing: {why}")
            }
            Registration::ShapeUnknown(missing) => format!(
                "probed and answered, but these are not established: {}. The client would \
                 guess, and a guessed context window is a truncation defect.",
                missing.join(", ")
            ),
            Registration::MayRegister => "known well enough to register".to_string(),
        }
    }
}

/// The gate: may this model be registered, and if not, why.
///
/// The four reasons are the point. `NotProbed` is the state a hand-written
/// capability table hides; `Inactive` is the state a 200-that-means-nothing
/// hides; `ShapeUnknown` is the state a guessed context window hides.
pub fn gate(capability: &Capability) -> Registration {
    // Never attempted is its own answer, and it comes first: everything below
    // presupposes a probe happened.
    if capability.active.source == Source::Unknown
        && capability.context_window.source == Source::Unknown
        && capability.effort_levels.source == Source::Unknown
        && capability.capabilities.source == Source::Unknown
    {
        return Registration::NotProbed;
    }

    // Probed, and the provider says no.
    if let Some(false) = capability.active.value {
        return Registration::Inactive(
            capability
                .provenance
                .get("active")
                .cloned()
                .unwrap_or_else(|| "the provider did not serve it".to_string()),
        );
    }

    // Probed and answered, but the facts a client needs are missing.
    let mut missing: Vec<String> = Vec::new();
    if !capability.context_window.established() {
        missing.push("context window".to_string());
    }
    if !capability.effort_levels.established() && !capability.effort_levels.value.is_some() {
        // An absent effort set is only a gap when the client needs one; the
        // caller passes that in through the provenance rather than this gate
        // guessing which clients do.
        if capability.provenance.contains_key("needs_effort_levels") {
            missing.push("reasoning-effort levels".to_string());
        }
    }
    if !missing.is_empty() {
        return Registration::ShapeUnknown(missing);
    }

    Registration::MayRegister
}

/// Whether one cycle's probe verdict may write this model into a client's
/// config — the operator's rule, stated once: **a model is registered only
/// after it answers a probe with a valid message.**
///
/// The instruction this implements, verbatim: *"the probing of models before
/// registration needs work, a lot of nvidia models are not even working at
/// all, i did say something that before a model is ever registered that it
/// must respond to a probe with a valid message as a response."* The sweep it
/// came from found 33 listed NVIDIA models of which 16 answered 404, 10 a
/// limit and 7 a timeout — and the allowlist the tool wrote carried all of
/// them: a request to one failed at the provider instead of being routed
/// around. The live proof is in the state files: 84 listed models, 16 ever
/// `ok`, 59 failing models registered in `nvidia1-models.rc` anyway.
///
/// What counts as a valid message is the probe's own reading, already
/// implemented in `service.rs`'s `do_probe_once`: a **completion** — a 200
/// whose body carries choices, data or results and no error key. A
/// 200-with-an-error-body is NOT valid (that is `Transient` there, the
/// degraded-200 case); a 429, a 404, a silent 200, a 402 balance and a
/// transport failure are all "did not answer validly".
///
/// The stand-by rule: a model whose answer this cycle says nothing about the
/// MODEL — never probed (`None`), a credential refusal, a rate limit, a busy
/// queue — keeps its registration when an earlier cycle established one
/// (`previously_ok`). Those conditions are about the account or the endpoint
/// and clear on their own; a model the provider stopped serving (`Dead`, a
/// 400/422 after the max-tokens retry, or a 200 with no completion) or cannot
/// route (`NotRouted`, a 404/410) never registers, however often it is
/// offered again. That is the asymmetry the operator's rule asks for: entry
/// requires a valid answer, and only a valid answer re-opens it.
pub fn probe_registers(result: Option<ProbeResult>, previously_ok: bool) -> bool {
    match result {
        // A completion: the only fresh registration there is.
        Some(ProbeResult::Ok) => true,
        // The model itself is not servable on this key: no wait clears it and
        // no other cycle will either while it holds.
        Some(ProbeResult::Dead) | Some(ProbeResult::NotRouted) => false,
        // No answer this cycle, or an answer about the account or the
        // endpoint rather than the model: a fact an earlier probe paid for
        // stands until the recheck says otherwise.
        Some(ProbeResult::Auth)
        | Some(ProbeResult::Transient)
        | Some(ProbeResult::Overloaded)
        | None => previously_ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::ProbeResult;

    /// A model nothing has learned about is NotProbed — the state a hand-written
    /// capability table hides, and the first reason the gate gives.
    #[test]
    fn a_model_never_probed_is_not_probed() {
        let capability = Capability::unprobed("nvidia/stepfun-ai/step-5-preview");
        assert_eq!(gate(&capability), Registration::NotProbed);
        assert!(!gate(&capability).may_register());
        assert!(
            gate(&capability).reason().contains("not probed"),
            "{}",
            gate(&capability).reason()
        );
    }

    /// A model the provider refuses is Inactive, and the reason names it.
    #[test]
    fn a_model_the_provider_refuses_is_inactive() {
        let mut capability = Capability::unprobed("nvidia/refused");
        capability.active = Fact::from_probe(false);
        capability
            .provenance
            .insert("active".to_string(), "404 from /v1/models".to_string());
        match gate(&capability) {
            Registration::Inactive(why) => {
                assert!(why.contains("404"), "{why}");
            }
            other => panic!("expected Inactive, got {other:?}"),
        }
    }

    /// A model probed and alive but with no context window is ShapeUnknown —
    /// because nine clients cannot be told one and fifteen would trust a guess.
    #[test]
    fn a_model_with_no_context_window_is_shape_unknown() {
        let mut capability = Capability::unprobed("nvidia/no-window");
        capability.active = Fact::from_probe(true);
        capability.context_window = Fact::unknown();
        match gate(&capability) {
            Registration::ShapeUnknown(missing) => {
                assert!(missing.iter().any(|m| m == "context window"), "{missing:?}");
            }
            other => panic!("expected ShapeUnknown, got {other:?}"),
        }
    }

    /// A model with every fact established may register.
    #[test]
    fn a_fully_known_model_may_register() {
        let mut capability = Capability::unprobed("nvidia/known");
        capability.active = Fact::from_provider(true);
        capability.context_window = Fact::from_provider(1048576);
        capability.effort_levels = Fact::from_provider(vec!["low".to_string(), "high".to_string()]);
        capability.capabilities = Fact::from_provider(vec!["vision".to_string()]);
        assert_eq!(gate(&capability), Registration::MayRegister);
        assert!(gate(&capability).may_register());
    }

    /// The liveness caveat is the whole reason `is_health_answer` exists, and
    /// the flag reads the way its name and its field doc say it does: `true` is
    /// the family whose 200 lies, so only content proves the model is served.
    ///
    /// This test used to pin the inverted sense — it set the flag `false` for
    /// the lying family — because the code read the flag backwards. The
    /// assertions now follow the doc, and the two constructors that decide a
    /// model's starting flag are pinned against each other so they cannot
    /// disagree again.
    #[test]
    fn a_family_whose_health_answer_lies_is_not_cleared_by_a_200() {
        // A model nothing has probed belongs to no family known to answer a
        // lying 200, and `unprobed` agrees with `Default` about that.
        assert!(!Capability::unprobed("nvidia/unknown").is_health_answer);
        assert!(!Capability::default().is_health_answer);

        // The family whose 200 is a health answer: only content proves it.
        let mut lying = Capability::unprobed("githubmodels/some-model");
        lying.is_health_answer = true;
        // A 200 with no content: the family answers 200 on every route.
        assert!(
            !lying.provider_says_active(200, false),
            "a 200 with no content proves nothing here"
        );
        // A 200 with content: that does prove it.
        assert!(lying.provider_says_active(200, true));
        // A 500 proves nothing either way.
        assert!(!lying.provider_says_active(500, false));

        // The ordinary family, whose 200 is the status it looks like: the
        // status alone decides.
        let honest = Capability::unprobed("nvidia/some-model");
        assert!(honest.provider_says_active(200, false));
        assert!(!honest.provider_says_active(404, true));
    }

    /// Every fact carries its source, and "the tool decided" is not a source.
    #[test]
    fn every_fact_carries_its_source() {
        assert_eq!(Fact::from_provider(1).source, Source::ProviderMetadata);
        assert_eq!(Fact::from_probe(1).source, Source::Probed);
        assert_eq!(Fact::from_operator(1).source, Source::Operator);
        assert_eq!(Fact::<i64>::unknown().source, Source::Unknown);
        assert!(!Fact::<i64>::unknown().established());
        assert!(Fact::from_operator(1).established());
        assert_eq!(Source::Unknown.label(), "not established");
    }

    /// An operator-stated fact is weaker than a probed one, and a report must be
    /// able to tell them apart — so they are distinct sources, not one.
    #[test]
    fn an_operator_stated_fact_is_distinct_from_a_probed_one() {
        assert_ne!(Source::Operator, Source::Probed);
        assert_ne!(Source::Operator.label(), Source::Probed.label());
    }

    /// The reason a report shows names the real cause, which rule 43 requires.
    #[test]
    fn every_refusal_names_its_real_cause() {
        for registration in [
            Registration::NotProbed,
            Registration::Inactive("404".to_string()),
            Registration::ShapeUnknown(vec!["context window".to_string()]),
        ] {
            let reason = registration.reason();
            assert!(!reason.is_empty(), "a bare refusal is a defect");
            assert!(reason.len() > 20, "{reason}");
        }
    }

    /// The operator's rule, one assertion per verdict shape: a model is
    /// registered only after it answers a probe with a valid message.
    #[test]
    fn only_a_valid_answer_registers_a_model() {
        // A completion is the only fresh registration there is, whatever the
        // model's previous state was.
        for previously_ok in [true, false] {
            assert!(probe_registers(Some(ProbeResult::Ok), previously_ok));
        }
        // A 404/410 is not a route this key serves the model on, and no wait
        // clears it: never registered.
        assert!(!probe_registers(Some(ProbeResult::NotRouted), false));
        assert!(!probe_registers(Some(ProbeResult::NotRouted), true));
        // A 400/422 after the max-tokens retry, or a 200 with no completion:
        // the provider answered and did not serve the model. Never registered.
        assert!(!probe_registers(Some(ProbeResult::Dead), false));
        assert!(!probe_registers(Some(ProbeResult::Dead), true));
    }

    /// The stand-by rule: an answer that is about the ACCOUNT or the ENDPOINT
    /// — a rate limit, a busy queue, a credential refusal, or no answer at all
    /// because the recheck has not come due — keeps a registration an earlier
    /// probe established, and establishes nothing on its own.
    #[test]
    fn an_account_or_endpoint_condition_stands_a_fact_by() {
        for result in [
            Some(ProbeResult::Auth),
            Some(ProbeResult::Transient),
            Some(ProbeResult::Overloaded),
            None,
        ] {
            assert!(
                probe_registers(result, true),
                "a previously-ok model stays through {result:?}"
            );
            assert!(
                !probe_registers(result, false),
                "{result:?} establishes nothing on its own"
            );
        }
    }

    /// The NVIDIA shape that started this: a listed model that has never
    /// answered validly is not registered, however many cycles list it. The
    /// state files' 59 registered failures are the defect this names.
    #[test]
    fn a_never_answered_model_is_never_registered() {
        // Every cycle lists it; every cycle it answers 429 or 404 or times
        // out; the allowlist never carries it.
        for result in [
            Some(ProbeResult::Transient),
            Some(ProbeResult::Dead),
            Some(ProbeResult::NotRouted),
            Some(ProbeResult::Overloaded),
            Some(ProbeResult::Auth),
            None,
        ] {
            assert!(
                !probe_registers(result, false),
                "a never-answered model must not register on {result:?}"
            );
        }
    }
}
