//! The classification layer: **who clears the condition, not which status
//! arrived.**
//!
//! The bridge used to decide what to bench from an HTTP status alone
//! (`crate::upstream::limit_scope`). That input cannot carry what the corpus
//! documents: OpenRouter's `402` is a transient overload *or* a dead balance
//! and the discriminator is `error.metadata.limit_source`; Anthropic's spend
//! cap is a `429` with no `retry-after`; STABILITY's content-moderation `403`
//! is not a credential refusal at all. A status is also silent about **who can
//! clear the condition**, which is the question that decides whether the bridge
//! rotates, refuses, or writes an operator record.
//!
//! So the layer here answers three questions in one pass:
//!
//! 1. **What scope** does this bench (the existing [`LimitScope`] vocabulary)?
//! 2. **Who clears it** — [`Clearer`]: *Time* (rotate, bench the pair, wait it
//!    out), *Operator* (a hard block: the operator must act outside the tool,
//!    so no bench→rotate→wall cycle), or *Caller* (a payload violation: refuse
//!    at preflight where the constraint is known, relay untouched where it is
//!    not, and name the violated constraint)?
//! 3. **Who answered** — [`Provenance`]: `provider | edge | bridge | unknown`.
//!    ANTHROPIC/status-codes.md records that "Cloudflare returns the 413 before
//!    the request reaches the API servers", so an edge rejection must never
//!    bench an account for a provider that never answered.
//!
//! The per-provider facts are **data, not branches** (rule 39): a
//! [`FamilyStatusRule`] row is one fact, transcribed from the corpus, and
//! adding one never touches Rust. [`shipped_family_rules`] carries the rows
//! this port has transcribed so far; the rotation consults them **before** the
//! generic table, on every non-2xx, which closes the body-gating flaw D-018
//! recorded (the table resolved a status before any body was read).
//!
//! The design this implements: `rust/verify/research/PROVIDER-STATUS-ARCHITECTURE.md`
//! (Part I §3-4, Part II §8-9).

use std::io::Read;

use crate::catalog::{JsonValue, parse_json_value};
use crate::upstream::{LimitScope, error_code_of, error_message_of, limit_scope_with_body};

/// Who can clear the condition a verdict names. This is the axis the whole
/// classification turns on: it decides whether the bridge rotates and waits,
/// writes an operator record, or refuses the caller's request.
///
/// The corpus already had the vocabulary as verdict labels (`RETRYABLE`,
/// `TERMINAL`, `OPERATOR`, `NE`); this is their machine form, and it makes the
/// operator's line machine-checkable — a verdict whose clearer is `Operator`
/// must carry an action and a destination, and a verdict whose clearer is
/// `Time` must not wear a hard-block shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clearer {
    /// Time clears it: a rate limit, a busy queue, a lying-health answer.
    /// Rotate to the next account, bench the pair, wait it out (rules 41/42).
    /// The client is never interrupted for one.
    Time,
    /// The operator clears it, outside the tool: a spend cap, exhausted
    /// credits, a revoked key, a nonce that must be re-signed. A short
    /// bench-retry cycle is a lie about recoverability, so the pair/account is
    /// stood down until it is proven clear and the operator gets the exact
    /// action and destination.
    Operator,
    /// The caller clears it, with a different payload: too many images, an
    /// image over a cap, bad base64, a non-multimodal model, a context
    /// overflow. "More images than allowed" is Caller-clear, not an Operator
    /// hard block — the fix is a different request, not a console visit. So the
    /// account is NEVER benched for it (rule 14/41 extended).
    Caller,
}

impl Clearer {
    /// The stable machine spelling, for records and for the envelope fields a
    /// well-behaved client runtime can read.
    pub fn as_str(&self) -> &'static str {
        match self {
            Clearer::Time => "time",
            Clearer::Operator => "operator",
            Clearer::Caller => "caller",
        }
    }
}

impl std::fmt::Display for Clearer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Who answered. Derived from the answer itself, never assumed: a header
/// signature, a body shape, or the construction site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provenance {
    /// The provider's own API servers answered.
    Provider,
    /// Something in front of the provider answered: a CDN, a WAF, a gateway.
    /// ANTHROPIC/status-codes.md: "On the first-party API, Cloudflare returns
    /// the 413 before the request reaches the API servers."
    Edge,
    /// The bridge answered itself (`MAX_REQUEST_BODY`'s 413, the
    /// `upstream_empty_response` envelope, the silent-200 envelope). Every
    /// bridge-emitted answer is `Bridge` by construction — no detection needed.
    Bridge,
    /// No signal either way.
    Unknown,
}

impl Provenance {
    pub fn as_str(&self) -> &'static str {
        match self {
            Provenance::Provider => "provider",
            Provenance::Edge => "edge",
            Provenance::Bridge => "bridge",
            Provenance::Unknown => "unknown",
        }
    }
}

impl std::fmt::Display for Provenance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What the bridge decided about one upstream answer.
///
/// `scope` is the existing bench vocabulary; `clearer` is the new axis that
/// drives the bench length, the client answer and the operator record. A
/// `reason` is a machine code naming the condition; `action` and `destination`
/// are the operator's own words and the corpus-cited place to act, and they
/// are present **exactly when** the clearer is `Operator`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub scope: LimitScope,
    pub clearer: Clearer,
    pub reason: Option<String>,
    pub action: Option<String>,
    pub destination: Option<String>,
    pub provenance: Provenance,
}

impl Verdict {
    /// Whether this verdict benches anything at all.
    pub fn benches(&self) -> bool {
        self.scope != LimitScope::None
    }

    /// The kind axis as the client envelope spells it, so a well-behaved
    /// client runtime can stop retrying on a hard block instead of hammering a
    /// wall the tool already knows about.
    pub fn kind(&self) -> &'static str {
        match self.clearer {
            Clearer::Time => "retryable",
            Clearer::Operator => "hard_block",
            Clearer::Caller => "caller_error",
        }
    }
}

/// One upstream answer, assembled once where it arrives. It carries the body
/// and the headers because the corpus's discriminators live on both, and the
/// route because a fact that is only true on one route must be sayable (the
/// pre-auth 429 Qianfan answers on `/models` is not a chat-route fact).
pub struct Observation<'a> {
    /// The account's family, lowercased by the daemon's provider view.
    pub family: &'a str,
    pub status: u16,
    pub headers: &'a [(String, String)],
    pub body: &'a [u8],
    /// The upstream route the request was posted to, e.g. `/chat/completions`.
    pub route: &'a str,
}

// ---------------------------------------------------------------------------
// The rows: one row, one fact. Adding a row never touches Rust.
// ---------------------------------------------------------------------------

/// The channels a fact can live on. Every field is optional and the present
/// ones are ANDed, so a row states exactly what it needs and nothing else.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleMatch {
    /// The exact status, or any status when omitted.
    pub status: Option<u16>,
    /// A substring of the provider's own code, read out of the documented
    /// paths (`error.details.error_code`, `error.metadata.limit_source`,
    /// `error.code`, a top-level `code`, `error.type`).
    pub error_code: Option<String>,
    /// A substring of the provider's own message.
    pub message: Option<String>,
    /// A header name that must be PRESENT (its value is not read).
    pub header_present: Option<String>,
    /// A header name that must be ABSENT. Anthropic's spend cap is identified
    /// by the absence of `retry-after` as much as by its code.
    pub header_absent: Option<String>,
    /// A header that must carry this exact (name, value) pair —
    /// COARENA's `x-should-retry: false` is a value, not a presence.
    pub header_is: Option<(String, String)>,
    /// Who must have answered for the row to fire.
    pub provenance: Option<Provenance>,
    /// The upstream route the row is true on, as a prefix.
    pub route: Option<String>,
}

/// What the row decides. The vocabulary is fixed and small on purpose: it is
/// the operator's own distinction, made auditable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleOutcome {
    pub clearer: Clearer,
    /// The bench scope the row decides. ALWAYS state it: [`classify`] reads a
    /// missing scope as `LimitScope::None` — "bench nothing" — NOT as "defer to
    /// the generic table", so a row that refines only the *cause* must still
    /// name the scope the generic table would have given it (Model for a
    /// per-model limit), and a caller-clear row writes `Some(LimitScope::None)`
    /// to say outright that nothing is benched.
    pub scope: Option<LimitScope>,
    /// A machine code naming the condition, for the record and the envelope.
    pub reason: String,
    /// The operator's exact action, verbatim from the corpus row. Present
    /// exactly when the clearer is `Operator`.
    pub action: Option<String>,
    /// Where to act: the corpus-cited console or doc URL.
    pub destination: Option<String>,
}

/// One transcribed fact about one family — or about every family when
/// `family` is `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FamilyStatusRule {
    pub family: Option<String>,
    pub when: RuleMatch,
    pub then: RuleOutcome,
}

impl FamilyStatusRule {
    /// Whether this row's fact is true of the answer. Family rows are only
    /// offered to their own family; the caller filters those out first.
    fn matches(&self, observation: &Observation) -> bool {
        let when = &self.when;
        if let Some(status) = when.status {
            if status != observation.status {
                return false;
            }
        }
        if let Some(route) = &when.route {
            if !observation.route.starts_with(route.as_str()) {
                return false;
            }
        }
        if let Some(name) = &when.header_present {
            if !header_present(observation.headers, name) {
                return false;
            }
        }
        if let Some(name) = &when.header_absent {
            if header_present(observation.headers, name) {
                return false;
            }
        }
        if let Some((name, value)) = &when.header_is {
            match header_value(observation.headers, name) {
                Some(found) if found.eq_ignore_ascii_case(value) => {}
                _ => return false,
            }
        }
        if let Some(provenance) = when.provenance {
            if provenance != provenance_of(observation.headers) {
                return false;
            }
        }
        if let Some(code) = &when.error_code {
            // Tested against EVERY code the body carries, and against a whole
            // code rather than a substring.
            //
            // `error_code_of` collapsed the documented paths with `or_else`, so
            // only the first present one was read — a body carrying both
            // `error.metadata.limit_source` and `error.code` exposed only the
            // metadata value and a row keyed on `error.code` could not fire.
            //
            // The comparison stays a substring test, and it has to: a row uses
            // a suffix to cover the codes that share one — openai's
            // `spend_limit_exceeded` stands for `organization_spend_limit_exceeded`,
            // `project_spend_limit_exceeded` and `api_key_spend_limit_exceeded`
            // together. Equality would drop all three.
            let found = crate::upstream::error_codes_of(observation.body);
            if !found.iter().any(|seen| seen.contains(code.as_str())) {
                return false;
            }
        }
        if let Some(text) = &when.message {
            match message_of(observation.body) {
                Some(found)
                    if found
                        .to_ascii_lowercase()
                        .contains(&text.to_ascii_lowercase()) => {}
                _ => return false,
            }
        }
        true
    }
}

/// A header value read case-insensitively by name.
fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(header, _)| header.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// Whether a header is present at all, whatever it carries.
fn header_present(headers: &[(String, String)], name: &str) -> bool {
    header_value(headers, name).is_some()
}

/// The provider's own message, from whichever envelope carried it — or the
/// raw text when the body is not an object at all, because a plain-text
/// refusal still says what happened (Helicone's 401 answers `text/plain` with
/// nothing in it to parse).
fn message_of(body: &[u8]) -> Option<String> {
    if let Some(value) = parse_json_value(body) {
        if let Some(message) = error_message_of(&value) {
            return Some(message);
        }
        // A JSON body that parses but carries no `error.message` has NO message.
        //
        // Returning the whole document instead meant every message-keyed row —
        // Venice's "nonce", STABILITY's "flagged by content moderation", the
        // generic "moderation", Cloudflare's "daily free allocation", Helicone's
        // "insufficient credits" — could fire on a model name, a request id, a URL
        // or an echoed prompt appearing anywhere in the body. `classify` is
        // first-match-wins, so a row firing on a coincidence set the clearer,
        // scope, reason and operator action for the wrong condition.
        return None;
    }
    // A body that is not JSON at all — plain text — still carries the provider's
    // own words, and a row matches on them: Helicone's plain-text 401 is the same
    // idea, and Kimi Coding documents a prose form with no envelope at all.
    let text = String::from_utf8_lossy(body).trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// One audited fact, as data — the dense form of a [`FamilyStatusRule`] for
/// the transcriptions that need no hand-written comment block of their own.
/// Fields, in order:
///
/// 1. `family` — the family the fact is true of (lowercase, as the daemon's
///    provider view spells it; family rows are only ever offered to their own
///    family, so this is never `None`).
/// 2. `status` — the exact HTTP status, or `None` when the family's answer
///    carries the discriminator at any status (Hunyuan's cloud-API codes ship
///    without an established status mapping).
/// 3. `error_code` — a substring of the code [`error_code_of`] reads
///    (`error.details.error_code`, `error.metadata.limit_source`,
///    `error.metadata.error_type`, `error.error_code`, `error.error_type`,
///    `error.code`, `error.type`, a top-level `code` or `error_type`). Matched
///    case-insensitively (the reader lowercases), numeric codes included
///    (`"1314"` matches a body that writes the business code as a number).
/// 4. `message` — a substring of the provider's own message, matched
///    case-insensitively; for bodies the corpus documents only as prose or
///    plain text, the message is the only honest channel.
/// 5. `clearer` — who clears the condition: [`Clearer::Time`],
///    [`Clearer::Operator`], or [`Clearer::Caller`].
/// 6. `scope` — what the bench covers. ALWAYS stated (see [`RuleOutcome`]):
///    `LimitScope::None` means "bench nothing", which is the caller-clear
///    shape; a Time or Operator row states the scope its corpus fact scopes to.
/// 7. `reason` — the machine code the record and the envelope carry.
/// 8. `action` — the operator's exact action, present exactly when the clearer
///    is [`Clearer::Operator`] (rule 51: the exact action and destination).
/// 9. `destination` — where to act, when the corpus cites the place.
type AuditedFact = (
    &'static str,
    Option<u16>,
    Option<&'static str>,
    Option<&'static str>,
    Clearer,
    LimitScope,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
);

/// The rows shipped with the binary. They are the first transcriptions of the
/// corpus, not the whole inventory: benoit's family-by-family audit is what
/// fills the rest, and a count pin keeps the shipped rows and the audit from
/// drifting apart (the `PROVIDER_SEEDS` pattern).
///
/// Every row cites the file and the fact it transcribes. Every row is a
/// behaviour a test asserts, because a row nobody exercises is a row nobody
/// knows is wrong.
///
/// The audit transcriptions below the hand-written rows live in
/// [`AUDITED_FACTS`]: one tuple per documented fact, built into rows by
/// [`build_shipped_rows`]. Same mechanism, denser form — rule 39 asks that the
/// per-provider facts be DATA, and a table of facts is the densest data the
/// language has. A fact that needs more than the match language can state
/// (a bench length, a preflight check, a tunable) is NOT a row; it is reported
/// as code, never forced into one.
pub fn shipped_family_rules() -> &'static [FamilyStatusRule] {
    use std::sync::OnceLock;
    static ROWS: OnceLock<Vec<FamilyStatusRule>> = OnceLock::new();
    ROWS.get_or_init(build_shipped_rows)
}

fn build_shipped_rows() -> Vec<FamilyStatusRule> {
    let mut rows = Vec::new();
    // --- OpenRouter's 402 split, verbatim from OPENROUTER/status-codes.md.
    //
    // "402 is a rejection in every case *except* the in-flight-spending budget
    // one, which carries Retry-After and is explicitly transient", and the
    // discriminator is `error.metadata.limit_source`: `openrouter_in_flight_budget`
    // → "wait for Retry-After and retry"; `openrouter_key_limit` → "raise or
    // wait for the key's reset"; `openrouter_credits` → "add credits or shrink
    // the request". "A 402 without the header is not a wait-and-retry case."
    //
    // Before these rows, one busy in-flight-budget request darkened the whole
    // account for the full cooldown — the exact bug class rules 14/41 exist to
    // prevent, caused by `is_auth_failure`'s bare `401..=403` arm deciding a
    // status whose discriminator it cannot read.
    rows.push(FamilyStatusRule {
        family: Some("openrouter".to_string()),
        when: RuleMatch {
            status: Some(402),
            error_code: Some("openrouter_in_flight_budget".to_string()),
            ..Default::default()
        },
        then: RuleOutcome {
            clearer: Clearer::Time,
            scope: Some(LimitScope::Model),
            reason: "in_flight_budget".to_string(),
            action: None,
            destination: None,
        },
    });
    rows.push(FamilyStatusRule {
        family: Some("openrouter".to_string()),
        when: RuleMatch {
            status: Some(402),
            error_code: Some("openrouter_key_limit".to_string()),
            ..Default::default()
        },
        then: RuleOutcome {
            clearer: Clearer::Operator,
            scope: Some(LimitScope::Account),
            reason: "key_limit_reached".to_string(),
            action: Some("raise the key's spend limit or wait for its reset".to_string()),
            destination: Some(
                "https://openrouter.ai/docs/api_reference/limits.md#handling-402-errors"
                    .to_string(),
            ),
        },
    });
    rows.push(FamilyStatusRule {
        family: Some("openrouter".to_string()),
        when: RuleMatch {
            status: Some(402),
            error_code: Some("openrouter_credits".to_string()),
            ..Default::default()
        },
        then: RuleOutcome {
            clearer: Clearer::Operator,
            scope: Some(LimitScope::Account),
            reason: "credits_exhausted".to_string(),
            action: Some("add credits or shrink the request".to_string()),
            destination: Some(
                "https://openrouter.ai/docs/api_reference/limits.md#handling-402-errors"
                    .to_string(),
            ),
        },
    });
    // --- A 402 with no Retry-After, on any family: not a wait-and-retry case.
    //
    // The generic arm of `is_auth_failure` already scopes 402 to the account;
    // this row says WHO clears it, which the bare table cannot.
    rows.push(FamilyStatusRule {
        family: None,
        when: RuleMatch {
            status: Some(402),
            header_absent: Some("retry-after".to_string()),
            ..Default::default()
        },
        then: RuleOutcome {
            clearer: Clearer::Operator,
            scope: Some(LimitScope::Account),
            reason: "payment_required".to_string(),
            action: Some(
                "top up the account or fix the key; the provider documents no wait that clears it"
                    .to_string(),
            ),
            destination: None,
        },
    });
    // --- Venice's x402 401 is a SIGNED-MESSAGE problem, not a key problem.
    //
    // VENICE/status-codes.md: on the x402 path a 401 means "Reusing a message
    // returns 401 (nonce already used), as does a message issued more than 5
    // minutes ago" — "Sign a new message with a fresh nonce and send it within
    // 5 minutes of its issuedAt". Filing that as a credential refusal sends the
    // operator to the wrong console page (rule 43).
    rows.push(FamilyStatusRule {
        family: Some("venice".to_string()),
        when: RuleMatch {
            status: Some(401),
            message: Some("nonce".to_string()),
            ..Default::default()
        },
        then: RuleOutcome {
            clearer: Clearer::Operator,
            scope: Some(LimitScope::Account),
            reason: "nonce_expired".to_string(),
            action: Some(
                "sign a new message with a fresh nonce and send it within 5 minutes of its issuedAt"
                    .to_string(),
            ),
            destination: Some(
                "https://docs.venice.ai/guides/integrations/x402-venice-api.md".to_string(),
            ),
        },
    });
    // --- Venice's 402 is an x402 payment CHALLENGE, not an insufficient
    // balance.
    //
    // VENICE/status-codes.md: "402 on Venice is *not* an insufficient-balance
    // answer. It is an x402 payment challenge" — the answer carries a
    // PAYMENT-REQUIRED header with the payment options, and "the caller is
    // expected to sign a payment and retry the *same* request". The generic
    // 402 row tells the operator to "top up the account or fix the key"; the
    // corpus falsifies that: there is no account to top up and no key to fix
    // on the x402 path (PROVIDER-STATUS-CROSSCHECK.md finding 6). The family's
    // other row — the 401 nonce one above — is the same x402 path.
    rows.push(FamilyStatusRule {
        family: Some("venice".to_string()),
        when: RuleMatch {
            status: Some(402),
            ..Default::default()
        },
        then: RuleOutcome {
            clearer: Clearer::Operator,
            scope: Some(LimitScope::Account),
            reason: "x402_payment_challenge".to_string(),
            action: Some(
                "choose the Base or Solana payment option, build a PAYMENT-SIGNATURE header from the PAYMENT-REQUIRED challenge details, and retry the same request — there is no account to top up: sending USDC straight to the payTo address adds no credit"
                    .to_string(),
            ),
            destination: Some(
                "https://docs.venice.ai/guides/integrations/x402-venice-api.md".to_string(),
            ),
        },
    });
    // --- STABILITY's 403 is a moderation verdict, not a credential refusal.
    //
    // STABILITY/status-codes.md: "The request was flagged by content
    // moderation… PERMANENT REJECTION of the content, not a limit… not the 429
    // rate-limit path." The bare table's `401..=403` arm benched the account and
    // told the client "provider limit until X" — a false cause for a condition
    // the CALLER clears by changing the content.
    rows.push(FamilyStatusRule {
        family: Some("stability".to_string()),
        when: RuleMatch {
            status: Some(403),
            message: Some("flagged by content moderation".to_string()),
            ..Default::default()
        },
        then: RuleOutcome {
            clearer: Clearer::Caller,
            scope: Some(LimitScope::None),
            reason: "content_moderated".to_string(),
            action: None,
            destination: None,
        },
    });
    rows.push(FamilyStatusRule {
        family: None,
        when: RuleMatch {
            status: Some(403),
            message: Some("moderation".to_string()),
            ..Default::default()
        },
        then: RuleOutcome {
            clearer: Clearer::Caller,
            scope: Some(LimitScope::None),
            reason: "content_moderated".to_string(),
            action: None,
            destination: None,
        },
    });
    // --- Anthropic's spend-cap 429: "the one 429 that is not overload".
    //
    // ANTHROPIC/status-codes.md: `error.details.error_code`
    // `enforced_spend_limit_reached`, with NO `retry-after` header; retries
    // (including the SDK's automatic ones) fail until access resumes at 00:00
    // UTC on the first day of the next month, and the corpus says outright
    // "Do not bench the route." The old code benched the pair for 30 s and
    // offered it again, forever, while the agent's session burned.
    rows.push(FamilyStatusRule {
        family: Some("anthropic".to_string()),
        when: RuleMatch {
            status: Some(429),
            error_code: Some("enforced_spend_limit_reached".to_string()),
            header_absent: Some("retry-after".to_string()),
            ..Default::default()
        },
        then: RuleOutcome {
            clearer: Clearer::Operator,
            scope: Some(LimitScope::Account),
            reason: "spend_cap_reached".to_string(),
            action: Some(
                "raise or remove the spend limit, or move to a higher tier; access resumes at 00:00 UTC on the first day of the next month"
                    .to_string(),
            ),
            destination: Some("https://docs.anthropic.com/en/api/rate-limits".to_string()),
        },
    });
    // --- Anthropic's org/workspace spend limit arrives as a 400.
    //
    // Same corpus row: a 400 whose message is "You have reached your specified
    // API usage limits…" (org) or "You have reached your specified workspace
    // API usage limits…" (workspace) means raise or remove the spend limit.
    // The table files a 400 as the caller's to fix, so the agent "fixes" a
    // well-formed request and resends it into the same wall.
    //
    // The matcher is the phrase BOTH forms share — "api usage limits" — not the
    // org wording: the workspace form inserts "workspace" between "specified"
    // and "API", so the org substring never matches it, and the workspace cap
    // fell to the generic table as a caller error (PROVIDER-STATUS-CROSSCHECK.md
    // finding 1).
    rows.push(FamilyStatusRule {
        family: Some("anthropic".to_string()),
        when: RuleMatch {
            status: Some(400),
            message: Some("api usage limits".to_string()),
            ..Default::default()
        },
        then: RuleOutcome {
            clearer: Clearer::Operator,
            scope: Some(LimitScope::Account),
            reason: "org_spend_limit_reached".to_string(),
            action: Some(
                "raise or remove the organization or workspace spend limit; access resumes at the stated time"
                    .to_string(),
            ),
            destination: Some("https://docs.anthropic.com/en/api/rate-limits".to_string()),
        },
    });
    // --- HMS's spent daily allowance: a real limit whose window the PROVIDER
    // states, so the bridge honours it instead of re-offering every 30 s.
    //
    // HMS/status-codes.md: `429 daily_quota_exceeded` carries `reset_at` and
    // `retry_after_s` in the body and `Retry-After: 30512` on the wire — "Wait
    // until the time in reset_at (00:00 UTC)". This is Time-clear (the window
    // rolls) at Account scope, so the bridge answers with its own 429 carrying
    // the provider's own hint rather than a bench→rotate→wall cycle that burns
    // a thousand calls a day.
    rows.push(FamilyStatusRule {
        family: Some("hms".to_string()),
        when: RuleMatch {
            status: Some(429),
            error_code: Some("daily_quota_exceeded".to_string()),
            ..Default::default()
        },
        then: RuleOutcome {
            clearer: Clearer::Time,
            scope: Some(LimitScope::Account),
            reason: "daily_quota_exceeded".to_string(),
            action: None,
            destination: None,
        },
    });
    // --- COARENA's daily quota window: a stated reset that rolls on its own.
    //
    // COARENA/status-codes.md lists `insufficient_quota` ("Today's free usage
    // is used up") under TRANSIENT OVERLOAD ("retry after the stated wait"):
    // the daily free-usage allowance "resets at 00:00 UTC", and the answer adds
    // `x-should-retry: false` — "not retryable TODAY". The marker is a header
    // VALUE, which is why `header_is` exists in the match language: it separates
    // the daily-window refusal from the retryable 429. But it governs retrying
    // today, not who clears the condition — the window rolls on its own, so by
    // the table's own discipline (HMS `daily_quota_exceeded`, ZHIPU 1308/1310,
    // QIANFAN coding-plan quotas: stated window that rolls over → Time) this is
    // Time at Account scope. The action that shipped here — "top up the quota"
    // — was Coarena's *402* remedy, not a documented one for this code
    // (PROVIDER-STATUS-CROSSCHECK.md finding 3).
    rows.push(FamilyStatusRule {
        family: Some("coarena".to_string()),
        when: RuleMatch {
            status: Some(429),
            header_is: Some(("x-should-retry".to_string(), "false".to_string())),
            ..Default::default()
        },
        then: RuleOutcome {
            clearer: Clearer::Time,
            scope: Some(LimitScope::Account),
            reason: "insufficient_quota".to_string(),
            action: None,
            destination: None,
        },
    });
    // --- Fireworks' 412: a suspended account is an operator hard block, not
    // the caller's to fix.
    //
    // FIREWORKS/status-codes.md: `412` — "Account is suspended or there's an
    // issue with account status. This error also occurs when attempting to
    // invoke a LoRA model that failed to load." PERMANENT REJECTION with an
    // active remedy. No row existed and the bare table files 412 as
    // Clearer::Caller ("everything else is the caller's to fix"), so every
    // request to a dead account was told to "fix the payload". The requesty
    // 412 row is the precedent: the bare table misfiles an account block as
    // the caller's problem (PROVIDER-STATUS-CROSSCHECK.md finding 2).
    rows.push(FamilyStatusRule {
        family: Some("fireworks".to_string()),
        when: RuleMatch {
            status: Some(412),
            ..Default::default()
        },
        then: RuleOutcome {
            clearer: Clearer::Operator,
            scope: Some(LimitScope::Account),
            reason: "account_suspended".to_string(),
            action: Some(
                "check account status and billing; for a LoRA model, verify the upload and compatibility; contact Fireworks support if persistent"
                    .to_string(),
            ),
            destination: Some("https://docs.fireworks.ai/guides/inference-error-codes".to_string()),
        },
    });
    // --- The audited transcriptions (D-018 / D-019): one tuple per documented
    // fact, each built into a row exactly like the hand-written ones above.
    // Family rows are offered before generic rows and in table order, so a
    // family whose codes share a substring lists the specific code first
    // (Qianfan's input/output TPM before plain TPM/RPM).
    for (family, status, error_code, message, clearer, scope, reason, action, destination) in
        AUDITED_FACTS
    {
        rows.push(FamilyStatusRule {
            family: Some(family.to_string()),
            when: RuleMatch {
                status: *status,
                error_code: error_code.map(str::to_string),
                message: message.map(str::to_string),
                ..Default::default()
            },
            then: RuleOutcome {
                clearer: *clearer,
                scope: Some(*scope),
                reason: reason.to_string(),
                action: action.map(str::to_string),
                destination: destination.map(str::to_string),
            },
        });
    }
    rows
}

/// The transcriptions of benoit's provider-status audit (DISPUTED.MD D-018,
/// the status audit, and D-019, the payload-shape audit), one tuple per
/// documented fact. Each group below cites the corpus file it transcribes;
/// every fact keeps the corpus's own remedy wording for the action, because
/// rule 51 asks for the operator's exact action and destination.
///
/// The clearer discipline every row follows:
/// - `Time` — the corpus says TRANSIENT OVERLOAD, or the condition clears
///   passively (a window the provider states or that rolls on its own). The
///   pair/account stands down, the rotation continues, nobody is interrupted.
/// - `Operator` — the corpus says PERMANENT REJECTION with an ACTIVE remedy
///   (top up, renew, replace the key, activate, contact the administrator,
///   raise a cap): nothing the bridge does clears it, so the account is stood
///   down until proven clear and the operator gets the exact action.
/// - `Caller` — the payload violated a documented constraint (D-019's whole
///   axis): the fix is a different request, so NOTHING is benched (rules
///   14/41 extended — "more images than allowed" is the caller's to clear).
const AUDITED_FACTS: &[AuditedFact] = &[
    // --- OPENAI (rust/docs/providers/OPENAI/status-codes.md): "every 429
    // billing/quota variant … PERMANENT REJECTION until the account is fixed —
    // Retrying billing, spend, or quota errors won't restore API access … Do
    // not bench the route; fix billing." The transient pair (`rate_limit_exceeded`,
    // `slow_down`) is left to the generic table, which is exactly its verdict.
    (
        "openai",
        Some(429),
        Some("credit_balance_exhausted"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "credit_balance_exhausted",
        Some(
            "add prepaid credits to the organization — retrying billing, spend, or quota errors won't restore API access",
        ),
        Some("https://platform.openai.com/docs/guides/error-codes"),
    ),
    // One row covers all three spend scopes: the codes share the
    // `spend_limit_exceeded` suffix (`organization_`, `project_`, `api_key_`),
    // and the corpus scopes the fix to whichever limit was reached — the row
    // cannot tell the scopes apart, so it names all three in the action.
    (
        "openai",
        Some(429),
        Some("spend_limit_exceeded"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "spend_limit_exceeded",
        Some(
            "increase or remove the reached spend limit (organization, project, or API key), or wait for the monthly reset",
        ),
        Some("https://platform.openai.com/docs/guides/error-codes"),
    ),
    (
        "openai",
        Some(429),
        Some("organization_usage_limit_exceeded"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "organization_usage_limit_exceeded",
        Some("request a higher OpenAI-assigned usage limit or contact support"),
        Some("https://platform.openai.com/docs/guides/error-codes"),
    ),
    // --- KIMICODING (rust/docs/providers/KIMICODING/status-codes.md +
    // messages.md): "429 — Quota & Account Limits — the largest single class
    // on this platform, and the one that must be split… quota errors are
    // account usage issues — retrying is pointless." The nine documented
    // messages split six quota (do not retry) from three transient (retry);
    // no machine-readable code is documented for any of them, so the message
    // is the only honest channel (the corpus: the envelope shape itself is
    // unestablished, and `message_of` reads the envelope OR the plain text).
    (
        "kimicoding",
        Some(429),
        None,
        Some("5-hour usage limit"),
        Clearer::Operator,
        LimitScope::Account,
        "quota_5h_window",
        Some("wait for the 5-hour window to roll, purchase Extra Usage, or upgrade the plan"),
        Some("https://www.kimi.com/membership/subscription?tab=quota"),
    ),
    (
        "kimicoding",
        Some(429),
        None,
        Some("weekly (7-day) usage limit"),
        Clearer::Operator,
        LimitScope::Account,
        "quota_weekly_window",
        Some("wait for the 7-day refresh, buy Extra Usage, or upgrade"),
        Some("https://www.kimi.com/membership/subscription?tab=quota"),
    ),
    (
        "kimicoding",
        Some(429),
        None,
        Some("monthly usage limit"),
        Clearer::Operator,
        LimitScope::Account,
        "quota_monthly_cycle",
        Some(
            "wait for the next billing cycle or upgrade — all membership benefits share one monthly quota",
        ),
        Some("https://www.kimi.com/membership/subscription?tab=quota"),
    ),
    (
        "kimicoding",
        Some(429),
        None,
        Some("credit balance is insufficient"),
        Clearer::Operator,
        LimitScope::Account,
        "credit_balance_insufficient",
        Some("top up, then retry"),
        Some("https://www.kimi.com/membership/subscription?tab=quota"),
    ),
    (
        "kimicoding",
        Some(429),
        None,
        Some("extra usage balance has run out"),
        Clearer::Operator,
        LimitScope::Account,
        "org_extra_usage_exhausted",
        Some("contact the organization admin to add Extra Usage"),
        Some("https://www.kimi.com/membership/subscription?tab=quota"),
    ),
    (
        "kimicoding",
        Some(429),
        None,
        Some("extra usage limit set for your account"),
        Clearer::Operator,
        LimitScope::Account,
        "org_extra_usage_limit",
        Some("contact the organization admin to increase the limit"),
        Some("https://www.kimi.com/membership/subscription?tab=quota"),
    ),
    // The transient three: the generic table's verdict IS the corpus's
    // (TRANSIENT OVERLOAD), so these rows only name the class in the record.
    (
        "kimicoding",
        Some(429),
        None,
        Some("concurrent request limit"),
        Clearer::Time,
        LimitScope::Model,
        "concurrent_request_limit",
        None,
        None,
    ),
    (
        "kimicoding",
        Some(429),
        None,
        Some("too many requests at the moment"),
        Clearer::Time,
        LimitScope::Model,
        "too_many_requests",
        None,
        None,
    ),
    (
        "kimicoding",
        Some(429),
        None,
        Some("engine is currently overloaded"),
        Clearer::Time,
        LimitScope::Model,
        "engine_overloaded",
        None,
        None,
    ),
    // --- ZHIPU (rust/docs/providers/ZHIPU/status-codes.md): "the status alone
    // is therefore *not* sufficient to classify a Zhipu failure — `429` covers
    // six business codes from 'you are being throttled' to 'your enterprise
    // plan expired'". The business code rides in `error.code` (the corpus's
    // own live probe: `{"error":{"code":"1001","message":…}}`), which
    // `error_code_of` reads. The transient pair (1302 rate limit, 1305 platform
    // overload) is left to the generic table, whose verdict is the corpus's.
    //
    // The split: codes whose corpus remedy is ACTIVE (top up, renew, appeal,
    // contact the administrator, replace the key) are Operator hard blocks;
    // codes whose remedy is a stated reset that rolls on its own (1308/1310/
    // 1316/1317 — "Wait until ${next_flush_time}") are Time at Account scope,
    // the HMS precedent: no operator action is required for the condition to
    // clear, so a hard block would be a lie about recoverability.
    (
        "zhipu",
        Some(429),
        Some("1113"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "account_arrears",
        Some("top up the account — retrying will not clear it"),
        Some("https://docs.bigmodel.cn/cn/api/api-code"),
    ),
    (
        "zhipu",
        Some(429),
        Some("1308"),
        None,
        Clearer::Time,
        LimitScope::Account,
        "usage_cap_reset_scheduled",
        None,
        None,
    ),
    (
        "zhipu",
        Some(429),
        Some("1309"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "coding_plan_expired",
        Some("renew the GLM Coding Plan subscription"),
        Some("https://bigmodel.cn/claude-code"),
    ),
    (
        "zhipu",
        Some(429),
        Some("1310"),
        None,
        Clearer::Time,
        LimitScope::Account,
        "periodic_cap_reset_scheduled",
        None,
        None,
    ),
    // 1311 is the plan ceiling that excludes ONE model: the scope is the pair,
    // not the account — the rest of the plan's models still serve.
    (
        "zhipu",
        Some(429),
        Some("1311"),
        None,
        Clearer::Operator,
        LimitScope::Model,
        "plan_excludes_model",
        Some("upgrade the plan or use a model the plan includes"),
        Some("https://docs.bigmodel.cn/cn/api/api-code"),
    ),
    (
        "zhipu",
        Some(429),
        Some("1313"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "fair_use_restricted",
        Some(
            "apply to lift the restriction in the console (Personal Center → Coding Plan overview); a backoff will not help",
        ),
        Some("https://docs.bigmodel.cn/cn/api/api-code"),
    ),
    (
        "zhipu",
        Some(429),
        Some("1314"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "enterprise_plan_expired",
        Some("contact the enterprise administrator — the enterprise plan has lapsed"),
        Some("https://docs.bigmodel.cn/cn/api/api-code"),
    ),
    (
        "zhipu",
        Some(429),
        Some("1315"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "key_product_type_mismatch",
        Some(
            "replace the API key with one of the matching product type — the key is limited to enterprise coding-plan scenarios",
        ),
        Some("https://docs.bigmodel.cn/cn/api/api-code"),
    ),
    (
        "zhipu",
        Some(429),
        Some("1316"),
        None,
        Clearer::Time,
        LimitScope::Account,
        "usage_cap_balance_insufficient",
        None,
        None,
    ),
    (
        "zhipu",
        Some(429),
        Some("1317"),
        None,
        Clearer::Time,
        LimitScope::Account,
        "usage_cap_balance_insufficient_weekly",
        None,
        None,
    ),
    // 1318–1321 are monthly SPEND ceilings: the corpus's lead remedy is the
    // administrator ("请联系管理员调整"), D-018 files spend caps as hard blocks.
    (
        "zhipu",
        Some(429),
        Some("1318"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "subaccount_monthly_spend_cap",
        Some(
            "ask the administrator to raise the sub-account's monthly spend cap, or wait for the reset",
        ),
        Some("https://docs.bigmodel.cn/cn/api/api-code"),
    ),
    (
        "zhipu",
        Some(429),
        Some("1319"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "subaccount_monthly_spend_cap_weekly",
        Some(
            "ask the administrator to raise the sub-account's monthly spend cap, or wait for the reset",
        ),
        Some("https://docs.bigmodel.cn/cn/api/api-code"),
    ),
    (
        "zhipu",
        Some(429),
        Some("1320"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "enterprise_monthly_spend_cap",
        Some(
            "ask the enterprise administrator to raise the monthly spend cap, or wait for the reset",
        ),
        Some("https://docs.bigmodel.cn/cn/api/api-code"),
    ),
    (
        "zhipu",
        Some(429),
        Some("1321"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "enterprise_monthly_spend_cap_weekly",
        Some(
            "ask the enterprise administrator to raise the monthly spend cap, or wait for the reset",
        ),
        Some("https://docs.bigmodel.cn/cn/api/api-code"),
    ),
    // --- ZAI (rust/docs/providers/ZAI/status-codes.md): "the same two-layer
    // scheme as its China sibling ZHIPU" — the identical business-code set,
    // published in English. The same split applies; the destinations are Z.ai's.
    (
        "zai",
        Some(429),
        Some("1113"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "account_arrears",
        Some("recharge or acquire a resource package — retrying will not clear it"),
        Some("https://docs.z.ai/api-reference/api-code"),
    ),
    (
        "zai",
        Some(429),
        Some("1308"),
        None,
        Clearer::Time,
        LimitScope::Account,
        "usage_cap_reset_scheduled",
        None,
        None,
    ),
    (
        "zai",
        Some(429),
        Some("1309"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "coding_plan_expired",
        Some("renew the subscription"),
        Some("https://z.ai/subscribe"),
    ),
    (
        "zai",
        Some(429),
        Some("1310"),
        None,
        Clearer::Time,
        LimitScope::Account,
        "periodic_cap_reset_scheduled",
        None,
        None,
    ),
    (
        "zai",
        Some(429),
        Some("1311"),
        None,
        Clearer::Operator,
        LimitScope::Model,
        "plan_excludes_model",
        Some("upgrade the plan or use a model the plan includes"),
        Some("https://docs.z.ai/api-reference/api-code"),
    ),
    (
        "zai",
        Some(429),
        Some("1313"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "fair_use_restricted",
        Some("submit the appeal request; a backoff will not help"),
        Some("https://docs.z.ai/api-reference/api-code"),
    ),
    (
        "zai",
        Some(429),
        Some("1314"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "enterprise_plan_expired",
        Some("contact the enterprise administrator — the enterprise package has expired"),
        Some("https://docs.z.ai/api-reference/api-code"),
    ),
    (
        "zai",
        Some(429),
        Some("1315"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "key_product_type_mismatch",
        Some("replace the API key with one of the matching product type"),
        Some("https://docs.z.ai/api-reference/api-code"),
    ),
    (
        "zai",
        Some(429),
        Some("1316"),
        None,
        Clearer::Time,
        LimitScope::Account,
        "usage_cap_balance_insufficient",
        None,
        None,
    ),
    (
        "zai",
        Some(429),
        Some("1317"),
        None,
        Clearer::Time,
        LimitScope::Account,
        "usage_cap_balance_insufficient_weekly",
        None,
        None,
    ),
    // Z.ai's English table repeats one sentence for 1318–1321 ("Extra usage is
    // not available due to monthly spend limit"); ZHIPU's Chinese original
    // distinguishes sub-account (1318/1319) from enterprise (1320/1321) — the
    // more informative reading ships for both.
    (
        "zai",
        Some(429),
        Some("1318"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "subaccount_monthly_spend_cap",
        Some("ask the administrator to raise the monthly spend limit, or wait for the reset"),
        Some("https://docs.z.ai/api-reference/api-code"),
    ),
    (
        "zai",
        Some(429),
        Some("1319"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "subaccount_monthly_spend_cap_weekly",
        Some("ask the administrator to raise the monthly spend limit, or wait for the reset"),
        Some("https://docs.z.ai/api-reference/api-code"),
    ),
    (
        "zai",
        Some(429),
        Some("1320"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "enterprise_monthly_spend_cap",
        Some("ask the administrator to raise the monthly spend limit, or wait for the reset"),
        Some("https://docs.z.ai/api-reference/api-code"),
    ),
    (
        "zai",
        Some(429),
        Some("1321"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "enterprise_monthly_spend_cap_weekly",
        Some("ask the administrator to raise the monthly spend limit, or wait for the reset"),
        Some("https://docs.z.ai/api-reference/api-code"),
    ),
    // --- QIANFAN (rust/docs/providers/QIANFAN/status-codes.md): "`429` alone
    // carries eleven codes spread across RPM, TPM, *input* TPM, *output* TPM,
    // offline-batch, preemptible-QPS, app-QPS, cluster-QPS, cluster-RPM,
    // cluster-TPM and Coding Plan quota" — and the status is not sufficient to
    // classify. The three Coding Plan QUOTA codes are account-usage windows
    // that refresh on their own ("wait out or upgrade, not to retry"): Time at
    // Account scope, the HMS precedent — no operator action clears them sooner
    // than the window does. The rate-limit codes are the corpus's TRANSIENT
    // OVERLOAD: the generic table's verdict, named here so the record says
    // which of the eleven bit. Specific-first order: `input_tpm_rate_limit_exceeded`
    // CONTAINS `tpm_rate_limit_exceeded`, and rows fire in table order.
    (
        "qianfan",
        Some(429),
        Some("coding_plan_hour_quota_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Account,
        "coding_plan_hour_quota",
        None,
        None,
    ),
    (
        "qianfan",
        Some(429),
        Some("coding_plan_week_quota_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Account,
        "coding_plan_week_quota",
        None,
        None,
    ),
    (
        "qianfan",
        Some(429),
        Some("coding_plan_month_quota_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Account,
        "coding_plan_month_quota",
        None,
        None,
    ),
    (
        "qianfan",
        Some(429),
        Some("input_tpm_rate_limit_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "input_tpm_rate_limit",
        None,
        None,
    ),
    (
        "qianfan",
        Some(429),
        Some("output_tpm_rate_limit_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "output_tpm_rate_limit",
        None,
        None,
    ),
    (
        "qianfan",
        Some(429),
        Some("cluster_rpm_rate_limit_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "cluster_rpm_rate_limit",
        None,
        None,
    ),
    (
        "qianfan",
        Some(429),
        Some("cluster_tpm_rate_limit_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "cluster_tpm_rate_limit",
        None,
        None,
    ),
    (
        "qianfan",
        Some(429),
        Some("cluster_rate_limit_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "cluster_rate_limit",
        None,
        None,
    ),
    (
        "qianfan",
        Some(429),
        Some("rpm_rate_limit_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "rpm_rate_limit",
        None,
        None,
    ),
    (
        "qianfan",
        Some(429),
        Some("tpm_rate_limit_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "tpm_rate_limit",
        None,
        None,
    ),
    (
        "qianfan",
        Some(429),
        Some("offline_batch_reasoning_refused"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "offline_batch_refused",
        None,
        None,
    ),
    (
        "qianfan",
        Some(429),
        Some("preemptible_rate_limit_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "preemptible_rate_limit",
        None,
        None,
    ),
    (
        "qianfan",
        Some(429),
        Some("user_rate_limit_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "app_qps_rate_limit",
        None,
        None,
    ),
    (
        "qianfan",
        Some(429),
        Some("coding_plan_rate_limit_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "coding_plan_rate_limit",
        None,
        None,
    ),
    // The one 429 where the corpus's own remedy is to switch model ("the
    // current model is experiencing high demand"): transient, model-scoped.
    (
        "qianfan",
        Some(429),
        Some("coding_plan_cluster_rate_limited"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "coding_plan_model_demand",
        None,
        None,
    ),
    // --- CLOUDFLAREGATEWAY (rust/docs/providers/CLOUDFLAREGATEWAY/status-codes.md):
    // `429` `2018` is "gateway-scope, not model-scope — the limit is shared
    // across all gateways in the account… This error is a rate limit, not a
    // balance problem." D-018's under-scoping row: the bare table scoped 429 to
    // the PAIR, and the shared limit kept biting every other model on the
    // account. The scope fix is Account; the message is the corpus's verbatim
    // (the internal code's wire placement is not documented, so the message —
    // quoted in full — is the channel that cannot be a guess).
    (
        "cloudflaregateway",
        Some(429),
        None,
        Some("unified billing rate limit"),
        Clearer::Time,
        LimitScope::Account,
        "unified_billing_rate_limit",
        None,
        None,
    ),
    // --- CLOUDFLAREWORKERS (rust/docs/providers/CLOUDFLAREWORKERS/status-codes.md):
    // `429` `3036` — "You have used up your daily free allocation of 10,000
    // neurons… Treat as the free-tier boundary… Do not bench this as overload."
    // D-018 files it under hard blocks ("needs a plan upgrade"); the corpus's
    // own instruction is the tiebreaker: not a benchable overload. (3040, the
    // capacity signal, is left to the generic table — "this is the row a bench
    // should measure" is exactly what it does.)
    (
        "cloudflareworkers",
        Some(429),
        None,
        Some("daily free allocation"),
        Clearer::Operator,
        LimitScope::Account,
        "daily_free_allocation_exhausted",
        Some(
            "upgrade to Cloudflare's Workers Paid plan, or wait for the daily allocation window — retries do not restore service until then",
        ),
        Some("https://developers.cloudflare.com/workers-ai/platform/errors/"),
    ),
    // --- HELICONEGATEWAY (rust/docs/providers/HELICONEGATEWAY/status-codes.md):
    // "A `429` is not only a rate limit here. Helicone's table defines it as
    // 'Insufficient credits / No Helicone credits, no BYOK'… Read the body
    // before deciding whether to wait or to pay." The credits body's message is
    // the documented discriminator ("Insufficient credits"); the rate-limit
    // reading falls to the generic table, which is its verdict.
    (
        "heliconegateway",
        Some(429),
        None,
        Some("insufficient credits"),
        Clearer::Operator,
        LimitScope::Account,
        "insufficient_credits",
        Some("add credits at /credits or configure provider keys at /settings/providers"),
        Some("https://docs.helicone.ai/gateway/concepts/error-handling.md"),
    ),
    // --- TOKENHARBOR (rust/docs/providers/TOKENHARBOR/status-codes.md): the
    // per-key spend cap `spend_limit_exceeded` is a ROLLING window the corpus
    // classes TRANSIENT — "Wait for spend to age out of the window, raise the
    // cap, or use another key: other keys on the account are not affected" —
    // and it carries Retry-After, which the bench now honours. The bridge's
    // account IS the key, so the scope is Account. The 402 no-plan case is the
    // active-remedy counterpart: "Top up at the dashboard or use a key from the
    // account that holds the Pass."
    (
        "tokenharbor",
        Some(429),
        Some("spend_limit_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Account,
        "spend_limit_exceeded",
        None,
        None,
    ),
    (
        "tokenharbor",
        Some(402),
        None,
        Some("no active plan"),
        Clearer::Operator,
        LimitScope::Account,
        "no_active_plan",
        Some("top up at the dashboard or use a key from the account that holds the Pass"),
        Some("https://tokenharbor.ai/docs/integrations/claude-code-deepseek"),
    ),
    // --- UPSTAGE (rust/docs/providers/UPSTAGE/status-codes.md): `429` with
    // `usage_limit_exceeded` — "the organisation reached its monthly postpaid
    // billing limit… This is not a rate limit, so retrying alone does not help."
    (
        "upstage",
        Some(429),
        Some("usage_limit_exceeded"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "usage_limit_exceeded",
        Some(
            "purchase credits or have the Org Owner raise the monthly postpaid billing limit — this is not a rate limit, so retrying alone does not help",
        ),
        Some("https://console.upstage.ai/docs/resources/error-codes"),
    ),
    // --- SARVAM (rust/docs/providers/SARVAM/status-codes.md): `seat_budget_exhausted_error`
    // — "A seat in your organisation has used its spend budget for the period…
    // top up — retrying will not clear it." (The corpus's other three 429 codes
    // are capacity/rate and belong to the generic table.)
    (
        "sarvam",
        Some(429),
        Some("seat_budget_exhausted_error"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "seat_budget_exhausted",
        Some("top up the seat's spend budget — retrying will not clear it"),
        Some("https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md"),
    ),
    // --- FEATHERLESS (rust/docs/providers/FEATHERLESS/status-codes.md): "on
    // chat and text completions every 429 has `type: rate_limit_error`; the
    // `code` field tells four causes apart" — D-018: "two of Featherless's four
    // codes are plan ceilings." Both plan-ceiling codes carry PASSIVE clears in
    // the corpus's own remedies ("wait for in-flight requests"; "retry in up to
    // 60 s"), so Time at pair scope: nobody must act for them to clear, and a
    // hard block would be a lie about recoverability. (`capacity_exhausted` and
    // `request_throttled` are the corpus's transient pair — generic table.)
    (
        "featherless",
        Some(429),
        Some("concurrency_limit_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "concurrency_limit",
        None,
        None,
    ),
    (
        "featherless",
        Some(429),
        Some("model_switching_limit_exceeded"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "model_switching_limit",
        None,
        None,
    ),
    // --- REQUESTY (rust/docs/providers/REQUESTY/status-codes.md): `412` —
    // "Reached monthly spend limit for API key… a dated limit, not an
    // overload." A spend cap the bare table files as None (caller's to fix):
    // the classification filed an account block under "the caller's to fix".
    (
        "requesty",
        Some(412),
        None,
        None,
        Clearer::Operator,
        LimitScope::Account,
        "monthly_spend_limit_reached",
        Some("wait for the next billing cycle or have an admin increase the spend limit"),
        None,
    ),
    // --- LITELLM (rust/docs/providers/LITELLM/status-codes.md): the spend-cap
    // rejection arrives as `422 budget_exceeded` — "a budget, not a rate
    // window; retrying cannot help until the window/cap changes" — and the
    // guardrail tag-budget form answers with the verbatim message prefix
    // "Budget has been exceeded! Tag=". D-018's row: relayed as a caller error,
    // no escalation.
    (
        "litellm",
        Some(422),
        Some("budget_exceeded"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "budget_exceeded",
        Some(
            "raise the budget or wait for the budget window to reset — a budget, not a rate window; retrying cannot help",
        ),
        None,
    ),
    (
        "litellm",
        Some(422),
        None,
        Some("budget has been exceeded"),
        Clearer::Operator,
        LimitScope::Account,
        "budget_exceeded",
        Some(
            "raise the budget or wait for the budget window to reset — a budget, not a rate window; retrying cannot help",
        ),
        None,
    ),
    // --- OPENROUTER's typed 400s (rust/docs/providers/OPENROUTER/status-codes.md):
    // the canonical `error_type` — read from every skin by `error_code_of`.
    // `token_limit_exceeded` is a spend cap wearing a 400's clothes (D-018's
    // "LITELLM / OPENROUTER / ANTHROPIC (org)" row); `image_too_large` is D-019
    // class 2 — the caller's to clear, nothing benched.
    (
        "openrouter",
        Some(400),
        Some("token_limit_exceeded"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "token_limit_exceeded",
        Some("raise or remove OpenRouter's token budget (the credit-based cap)"),
        Some("https://openrouter.ai/docs/api_reference/errors-and-debugging.md"),
    ),
    (
        "openrouter",
        Some(400),
        Some("image_too_large"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "image_too_large",
        None,
        None,
    ),
    // --- ARK (rust/docs/providers/ARK/status-codes.md): D-019's unlisted class
    // 1 — `ModelAccountIpmRateLimitExceeded`, "IPM (Images Per Minute) limit of
    // the model is exceeded": a FIFTH limit dimension (images per minute)
    // beside RPM/TPM. Transient, model-scoped — the bench happens to work, the
    // row is what says WHY.
    (
        "ark",
        Some(429),
        Some("modelaccountipmratelimitexceeded"),
        None,
        Clearer::Time,
        LimitScope::Model,
        "ipm_rate_limit",
        None,
        None,
    ),
    // Unlisted class 2 — `OutofContextError`: "Total tokens of image and text
    // exceed max message tokens" — the image+text COMBINED count; a
    // text-only pre-check would miss it. The caller's to clear: shrink the
    // payload, bench nothing.
    (
        "ark",
        Some(400),
        Some("outofcontexterror"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "context_length_exceeded",
        None,
        None,
    ),
    // Class 8 / unlisted 5 — the moderation family, output side included:
    // `Input*/Output*SensitiveContentDetected` (with the `.DeepFake` and
    // `.PolicyViolation` suffixes) and the `*RiskDetection` codes. "Change the
    // input and retry" — an output rejection is fixed upstream, by different
    // content: the caller clears it, the account is never benched.
    (
        "ark",
        Some(400),
        Some("sensitivecontentdetected"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "content_moderated",
        None,
        None,
    ),
    (
        "ark",
        Some(400),
        Some("riskdetection"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "content_moderated",
        None,
        None,
    ),
    // Unlisted class 8 — activation state wearing a 404's clothes: `ModelNotOpen`
    // ("Your account has not activated the model… Please activate the model
    // service in the Ark Console"). The bare table scopes 404 to the pair as a
    // routing fault; the corpus says the operator must activate the service.
    (
        "ark",
        Some(404),
        Some("modelnotopen"),
        None,
        Clearer::Operator,
        LimitScope::Model,
        "model_not_activated",
        Some("activate the model service in the Volcano Ark console"),
        None,
    ),
    // The same activation state as a 403 (`OperationDenied.ServiceNotOpen`):
    // the generic table already says Operator for 403; the row names the
    // corpus's exact action and keeps the scope at the pair (per-model
    // activation).
    (
        "ark",
        Some(403),
        Some("servicenotopen"),
        None,
        Clearer::Operator,
        LimitScope::Model,
        "model_service_not_activated",
        Some("activate the model service in the Volcano Ark console activation management page"),
        None,
    ),
    // --- DASHSCOPE (rust/docs/providers/DASHSCOPE/status-codes.md): "the
    // largest class: 62 documented codes covering request format, parameter
    // ranges, image/audio/file validation, tool-call message layout,
    // thinking-mode constraints and model activation." The rows below are the
    // classes D-019 tabulates, with the corpus's own representative codes;
    // every one is a CALLER condition — the fix is a different request, so
    // nothing is benched (rules 14/41). The 429 Throttling family is the
    // corpus's TRANSIENT OVERLOAD and belongs to the generic table.
    //
    // Class 3 — the worst survivor: "an overflowed session can never succeed
    // as-is… no surface says 'trim the conversation'". The row names it.
    (
        "dashscope",
        Some(400),
        Some("context_length_exceeded"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "context_length_exceeded",
        None,
        None,
    ),
    // Class 2 — image over the size cap: `image_size_exceeded` and
    // `image_file_size_exceeded` share the `size_exceeded` suffix, so one row
    // states both facts' remedy ("reduce the payload").
    (
        "dashscope",
        Some(400),
        Some("size_exceeded"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "image_over_cap",
        None,
        None,
    ),
    // Classes 2/6 — the invalid-image family: `invalid_image_url`,
    // `invalid_image_format`, `invalid_image_base64` share the `invalid_image`
    // prefix. (`InvalidImage.NoHumanFace` and friends spell differently — no
    // underscore — and are not caught by this row.)
    (
        "dashscope",
        Some(400),
        Some("invalid_image"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "invalid_image",
        None,
        None,
    ),
    // Class 7 / unlisted 8 — "an operator action wearing a caller-error's
    // clothes": the model is not activated on the account. The corpus's action
    // is verbatim: "activate the model in the Model Square first". Activation
    // is per model, so the block scopes to the pair.
    (
        "dashscope",
        Some(400),
        None,
        Some("product is not activated"),
        Clearer::Operator,
        LimitScope::Model,
        "model_not_activated",
        Some("activate the model in the Model Square first, then retry"),
        None,
    ),
    // Class 12 / unlisted — thinking-mode × transport coupling, the corpus's
    // verbatim messages: "parameter.enable_thinking must be set to false for
    // non-streaming calls", "The value of the enable_thinking parameter is
    // restricted to True", "This model only support stream mode".
    (
        "dashscope",
        Some(400),
        None,
        Some("enable_thinking"),
        Clearer::Caller,
        LimitScope::None,
        "thinking_transport_coupling",
        None,
        None,
    ),
    (
        "dashscope",
        Some(400),
        None,
        Some("only support stream mode"),
        Clearer::Caller,
        LimitScope::None,
        "thinking_transport_coupling",
        None,
        None,
    ),
    // Class 4 — parameter ranges: `invalid_sampling_config` ("max_new_tokens
    // must be greater than 0", "Temperature should be in [0.0, 2.0)", …).
    (
        "dashscope",
        Some(400),
        Some("invalid_sampling_config"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "invalid_sampling_config",
        None,
        None,
    ),
    // Unlisted 11 — the audio/video/file input gates: `InvalidFile.*`
    // (DownloadFailed, AudioLengthError, NoHuman, FacePose, FPS, Resolution…)
    // and `Audio.*` (DurationLimitError, PreprocessError, DecoderError…).
    (
        "dashscope",
        Some(400),
        Some("invalidfile"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "media_input_gate",
        None,
        None,
    ),
    (
        "dashscope",
        Some(400),
        Some("audio."),
        None,
        Clearer::Caller,
        LimitScope::None,
        "media_input_gate",
        None,
        None,
    ),
    // --- DASHSCOPEINTL (rust/docs/providers/DASHSCOPEINTL/status-codes.md):
    // "the same 62-code class as the CN site" — D-019 names the pair together
    // ("DASHSCOPE+DASHSCOPEINTL"). The mirror of the rows above, fact for fact.
    (
        "dashscopeintl",
        Some(400),
        Some("context_length_exceeded"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "context_length_exceeded",
        None,
        None,
    ),
    (
        "dashscopeintl",
        Some(400),
        Some("size_exceeded"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "image_over_cap",
        None,
        None,
    ),
    (
        "dashscopeintl",
        Some(400),
        Some("invalid_image"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "invalid_image",
        None,
        None,
    ),
    (
        "dashscopeintl",
        Some(400),
        None,
        Some("product is not activated"),
        Clearer::Operator,
        LimitScope::Model,
        "model_not_activated",
        Some("activate the model in the Model Square first, then retry"),
        None,
    ),
    (
        "dashscopeintl",
        Some(400),
        None,
        Some("enable_thinking"),
        Clearer::Caller,
        LimitScope::None,
        "thinking_transport_coupling",
        None,
        None,
    ),
    (
        "dashscopeintl",
        Some(400),
        None,
        Some("only support stream mode"),
        Clearer::Caller,
        LimitScope::None,
        "thinking_transport_coupling",
        None,
        None,
    ),
    (
        "dashscopeintl",
        Some(400),
        Some("invalid_sampling_config"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "invalid_sampling_config",
        None,
        None,
    ),
    (
        "dashscopeintl",
        Some(400),
        Some("invalidfile"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "media_input_gate",
        None,
        None,
    ),
    (
        "dashscopeintl",
        Some(400),
        Some("audio."),
        None,
        Clearer::Caller,
        LimitScope::None,
        "media_input_gate",
        None,
        None,
    ),
    // --- NANOGPT (rust/docs/providers/NANOGPT/status-codes.md): the 400 class
    // carries the content and context codes D-019 names — `content_policy_violation`
    // ("needs different content, not a wait") and `context_length_exceeded`.
    (
        "nanogpt",
        Some(400),
        Some("context_length_exceeded"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "context_length_exceeded",
        None,
        None,
    ),
    (
        "nanogpt",
        Some(400),
        Some("content_policy_violation"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "content_moderated",
        None,
        None,
    ),
    // --- KILOCODE (rust/docs/providers/KILOCODE/status-codes.md): the 400 code
    // "carries the documented context-window overflow" verbatim: "This request
    // exceeds the model's context window of 200000 tokens. Your request contains
    // approximately 250000 tokens." (Its 413 — "most commonly… many large
    // inline images" — is the generic table's caller-shape already; the row
    // would only restate it.)
    (
        "kilocode",
        Some(400),
        None,
        Some("context window"),
        Clearer::Caller,
        LimitScope::None,
        "context_length_exceeded",
        None,
        None,
    ),
    // --- AIMLAPI (rust/docs/providers/AIMLAPI/status-codes.md): `400
    // invalid_image` — "An image in the latest message is refused by the
    // decision model… resize it on your side" (unlisted class 4: content-level
    // image rejection, distinct from format/size) — and `400
    // content_policy_violation`, "do not resend the same content to another
    // model". Both are the caller's to clear.
    (
        "aimlapi",
        Some(400),
        Some("invalid_image"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "invalid_image_decision_model",
        None,
        None,
    ),
    (
        "aimlapi",
        Some(400),
        Some("content_policy_violation"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "content_moderated",
        None,
        None,
    ),
    // --- CEREBRAS (rust/docs/providers/CEREBRAS/status-codes.md): the 413
    // `ContentTooLarge` messages D-019 class 1 and unlisted 3 name — image COUNT
    // ("Number of image inputs exceeds maximum", per-plan caps Free 2 /
    // Developer 10) and pixel DIMENSIONS ("exceed the 15000px per-side limit"),
    // which neither count nor bytes catch. The operator's own example — "more
    // images than allowed" — is Caller-clear: the corpus names the remedy
    // ("Reduce payload size/count or image dimensions"), nothing is benched.
    (
        "cerebras",
        Some(413),
        None,
        Some("image inputs exceeds"),
        Clearer::Caller,
        LimitScope::None,
        "image_count_exceeded",
        None,
        None,
    ),
    (
        "cerebras",
        Some(413),
        None,
        Some("per-side limit"),
        Clearer::Caller,
        LimitScope::None,
        "image_dimensions_exceeded",
        None,
        None,
    ),
    // --- STEPFUN (rust/docs/providers/STEPFUN/status-codes.md): the 400 class's
    // documented causes — "the image count exceeds the limit" and "the image
    // cannot be downloaded" (unlisted 10: the PROVIDER fetches the URL and
    // fails; the bridge cannot pre-validate, nor should it, but the row names
    // the class). The wire text follows the corpus's English rendering of the
    // Chinese catalogue; a miss falls to the generic caller-shape, same verdict.
    (
        "stepfun",
        Some(400),
        None,
        Some("image count exceeds"),
        Clearer::Caller,
        LimitScope::None,
        "image_count_exceeded",
        None,
        None,
    ),
    (
        "stepfun",
        Some(400),
        None,
        Some("cannot be downloaded"),
        Clearer::Caller,
        LimitScope::None,
        "image_url_undownloadable",
        None,
        None,
    ),
    // --- HUNYUAN (rust/docs/providers/HUNYUAN/status-codes.md): D-018 Q4 names
    // "Hunyuan's ten billing-state codes… a router that treats all of them as
    // auth failure will send the operator to the wrong console page." The
    // corpus's table is code-keyed WITHOUT an established HTTP-status mapping
    // (the cloud-API surface carries no status for them), so these rows match
    // the code at ANY status — family-scoped, the codes are distinctive, and
    // the alternative is facts no row can carry. D-019 class 1's
    // `InvalidParameter.ImageCountLimitExceededError` joins them.
    (
        "hunyuan",
        None,
        Some("lowbalance"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "balance_insufficient",
        Some("top up the account balance"),
        None,
    ),
    (
        "hunyuan",
        None,
        Some("chargeresourceexhaust"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "charge_resource_exhausted",
        Some("top up — the billing resources are exhausted"),
        None,
    ),
    (
        "hunyuan",
        None,
        Some("servicenotactivated"),
        None,
        Clearer::Operator,
        LimitScope::Account,
        "service_not_activated",
        Some("confirm the service is activated in the console"),
        None,
    ),
    (
        "hunyuan",
        None,
        Some("imagecountlimitexceeded"),
        None,
        Clearer::Caller,
        LimitScope::None,
        "image_count_exceeded",
        None,
        None,
    ),
];

// ---------------------------------------------------------------------------
// Provenance: who answered.
// ---------------------------------------------------------------------------

/// Whether the answer came from the provider's API servers, from something in
/// front of them, or from the bridge itself.
///
/// The signals are the corpus's own: ANTHROPIC/status-codes.md records that
/// "Cloudflare returns the 413 before the request reaches the API servers", so
/// a `cf-ray` or a `server: cloudflare` answer is the tunnel's, and DMXAPI's
/// 200-with-the-relay-panel's-HTML is a body shape no API envelope ever has.
///
/// Why it is load-bearing: benching an account for an edge rejection punishes
/// the provider for the tunnel, and the operator record must say "rejected at
/// edge" rather than attributing a proxy's words to the family.
pub fn provenance_of(headers: &[(String, String)]) -> Provenance {
    for (name, value) in headers {
        if name.eq_ignore_ascii_case("cf-ray") || name.eq_ignore_ascii_case("cf-cache-status") {
            return Provenance::Edge;
        }
        if name.eq_ignore_ascii_case("server") && value.to_ascii_lowercase().contains("cloudflare")
        {
            return Provenance::Edge;
        }
    }
    Provenance::Provider
}

/// Whether a 2xx body is the provider's API envelope at all, or an HTML panel
/// wearing a success status (DMXAPI answering the relay panel's HTML).
fn is_html_body(body: &[u8]) -> bool {
    let trimmed: &[u8] = {
        let mut start = 0;
        while start < body.len() && body[start].is_ascii_whitespace() {
            start += 1;
        }
        &body[start..]
    };
    trimmed.len() >= 5 && trimmed[..5].eq_ignore_ascii_case(b"<!doc")
        || trimmed.len() >= 4 && trimmed[..4].eq_ignore_ascii_case(b"<htm")
}

// ---------------------------------------------------------------------------
// The decision itself.
// ---------------------------------------------------------------------------

/// Decide what an upstream answer means: the family rows first (they carry the
/// facts the bare status cannot), then the generic rows, then the generic
/// table — and on EVERY non-2xx, not only where the table says `None`.
///
/// The body-gating flaw this closes: `limit_scope` decided 429, 401-403, 404,
/// 410, 423 and ≥500 without ever reading a body, and every documented
/// discriminator for those statuses lives in one.
pub fn classify(observation: &Observation, rows: &[FamilyStatusRule]) -> Verdict {
    let provenance = provenance_of(observation.headers);
    if provenance == Provenance::Provider && is_html_body(observation.body) {
        // A JSON envelope was expected and HTML arrived: that is the tunnel
        // answering, not the provider's API.
        return generic_verdict(observation, Provenance::Edge);
    }
    // 1. The family's own rows.
    for rule in rows.iter().filter(|rule| {
        rule.family
            .as_deref()
            .is_some_and(|family| family.eq_ignore_ascii_case(observation.family))
    }) {
        if rule.matches(observation) {
            return verdict_of(rule, provenance);
        }
    }
    // 2. Rows true of every family.
    for rule in rows.iter().filter(|rule| rule.family.is_none()) {
        if rule.matches(observation) {
            return verdict_of(rule, provenance);
        }
    }
    // 3. The generic table, unchanged in its default.
    let verdict = generic_verdict(observation, provenance);
    // An edge rejection never hard-blocks the account. This module's own rule
    // (the header above): "an edge rejection must never bench an account for a
    // provider that never answered." The generic `401..=403` -> Operator arm is
    // a heuristic for the provider's OWN credential refusal; when the answer
    // carries the tunnel's signature (cf-ray, server: cloudflare), that arm has
    // not read the provider — and a hard block on its word stands every account
    // of the family down for hours over a refusal the provider never gave, with
    // no request left that could prove the block clear (the deadlock the live
    // audit recorded on 2026-12-20: seven HMS accounts, edge 403s, five hours
    // dark, carried across a restart from the persisted record).
    //
    // The demotion is PAIR-scoped and Time-clear: the tunnel refused THIS
    // request, so this pair stands down for the cooldown and the rotation moves
    // on — the family keeps serving through its other accounts, and a gate that
    // was the tunnel's lifts with time like any other. The account is never
    // stood down "until proven clear", because with every account blocked no
    // request can ever be.
    //
    // Family rows are transcribed corpus facts and are consulted ABOVE this
    // line, untouched: a spend cap stays a hard block behind Cloudflare, and a
    // moderation 403 stays the caller's to fix.
    if provenance == Provenance::Edge && verdict.clearer == Clearer::Operator {
        // The reason names the answer's OWN code when the body carries one:
        // the tunnel's signature does not erase what the body says. A
        // suspension envelope read through Cloudflare (`account_suspended_
        // multi_account`, observed live 2026-12-20) records what the provider
        // actually stated; a bare Cloudflare page, which carries no code,
        // records `edge_rejected`. Rule 43: the record names the real cause
        // either way.
        let reason = error_code_of(observation.body).unwrap_or_else(|| "edge_rejected".to_string());
        return Verdict {
            scope: LimitScope::Model,
            clearer: Clearer::Time,
            reason: Some(reason),
            action: None,
            destination: None,
            provenance,
        };
    }
    verdict
}

fn verdict_of(rule: &FamilyStatusRule, provenance: Provenance) -> Verdict {
    Verdict {
        scope: rule.then.scope.unwrap_or(LimitScope::None),
        clearer: rule.then.clearer,
        reason: Some(rule.then.reason.clone()),
        action: rule.then.action.clone(),
        destination: rule.then.destination.clone(),
        provenance,
    }
}

/// The generic table's own answer, with the clearer axis added.
fn generic_verdict(observation: &Observation, provenance: Provenance) -> Verdict {
    let status = observation.status;
    if (200..300).contains(&status) {
        // A 2xx no row claimed. A degraded 200 (an `error` key, a choice-level
        // error, a `finish_reason: "error"`) is Time-clear at pair scope: the
        // provider said 200 and served a failure, so the pair stands down and
        // the answer still relays untouched (rule 17), but it is never counted
        // as the success that clears the bench.
        return match degraded_answer(observation.body) {
            Some(reason) => Verdict {
                scope: LimitScope::Model,
                clearer: Clearer::Time,
                reason: Some(reason.to_string()),
                action: None,
                destination: None,
                provenance,
            },
            None => Verdict {
                scope: LimitScope::None,
                clearer: Clearer::Time,
                reason: None,
                action: None,
                destination: None,
                provenance,
            },
        };
    }
    let scope = limit_scope_with_body(status, observation.body);
    let clearer = generic_clearer(status, observation.body);
    Verdict {
        scope,
        clearer,
        reason: None,
        action: None,
        destination: None,
        provenance,
    }
}

/// Who clears a condition the generic table decided. This is where the
/// `401..=403` arm's two false verdicts are repaired in the generic layer
/// itself: a 403 that names content moderation is the caller's to fix, not a
/// credential refusal (STABILITY/status-codes.md, and every family that
/// documents a moderation 403), and a credential-shaped refusal is the
/// operator's.
fn generic_clearer(status: u16, body: &[u8]) -> Clearer {
    // A credential refusal — in the status range, or in the body's own name for
    // the failure (AI21's missing credential arrives as a 400 with
    // `invalid_api_key` in the envelope) — is the OPERATOR's to clear: the key
    // must be replaced, which no wait and no different payload will do.
    if (401..=403).contains(&status) || crate::upstream::is_auth_failure(body, status) {
        return match message_of(body) {
            Some(message) if message.to_ascii_lowercase().contains("moderation") => Clearer::Caller,
            _ => Clearer::Operator,
        };
    }
    match status {
        // Everything the table scopes to a pair or the account is Time-clear:
        // a rate limit, a busy queue, an unroutable model, a locked model.
        0 | 404 | 410 | 423 | 429 | 500..=599 => Clearer::Time,
        // Everything else is the caller's to fix.
        _ => Clearer::Caller,
    }
}

// ---------------------------------------------------------------------------
// Depth 2 and 3: a 200 that is not a success.
// ---------------------------------------------------------------------------

/// Whether a 2xx body carries a failure the provider put there — the
/// depth-2 predicate. OPENROUTER/status-codes.md states it plainly: "Check the
/// body for an `error` field even on a 200, rather than relying on the status
/// alone." NANOGPT/status-codes.md adds the streamed form: "a stream that fails
/// mid-flight keeps 200 and carries an error frame with `finish_reason:
/// "error"`".
///
/// Returns the machine reason when the body is degraded.
pub fn degraded_answer(body: &[u8]) -> Option<&'static str> {
    let value = parse_json_value(body)?;
    if !matches!(value, JsonValue::Object(_)) {
        return None;
    }
    if value
        .get("error")
        .is_some_and(|error| !matches!(error, JsonValue::Null))
    {
        return Some("error_in_200_body");
    }
    for choice in value
        .get("choices")
        .and_then(|choices| choices.as_array())
        .into_iter()
        .flatten()
    {
        if choice
            .get("error")
            .is_some_and(|error| !matches!(error, JsonValue::Null))
        {
            return Some("error_in_200_choice");
        }
        if choice.get("finish_reason").and_then(|r| r.as_string()) == Some("error") {
            return Some("error_finish_reason");
        }
    }
    None
}

/// Whether a 2xx answer is TRUNCATED rather than failed: BEDROCK's output-TPM
/// cutoff stops generation with "a finish reason indicating the cutoff"
/// (`rust/docs/providers/BEDROCK/status-codes.md`: "Check the finish reason
/// before accepting the answer"). A truncated answer is not a bench-worthy
/// fault, but a relay that passes it on with no annotation hides the fact that
/// the answer is incomplete — so the rotation records it.
pub fn truncated_answer(body: &[u8]) -> bool {
    let Some(value) = parse_json_value(body) else {
        return false;
    };
    value
        .get("choices")
        .and_then(|choices| choices.as_array())
        .into_iter()
        .flatten()
        .filter_map(|choice| choice.get("finish_reason")?.as_string())
        .any(|reason| matches!(reason, "length" | "max_tokens"))
}

// ---------------------------------------------------------------------------
// Depth 3: the record-only stream tap.
// ---------------------------------------------------------------------------

/// What a relayed stream turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamOutcome {
    /// The stream carried at least one data frame and none of them was an
    /// error frame.
    Healthy,
    /// A frame carried a failure: the reason names which depth-2 predicate
    /// matched inside it.
    Failed(&'static str),
    /// The stream ended having carried no `data:` frame at all: the provider
    /// answered 200 and streamed nothing, which is the streamed shape of the
    /// silent-200 defence (`upstream.rs — carries_completion`). Only ever
    /// reached for a response that IS an event stream: a buffered completion
    /// relayed through the streaming branch — a provider that falls back to
    /// JSON for a `stream:true` request — carries no frames by nature and
    /// must never bench the pair for it.
    NoFrames,
}

/// A wrapper around a relayed upstream stream that LEARNS from the frames as
/// they pass and changes nothing about them.
///
/// The boundary, stated the way the design corrects it (PROVIDER-STATUS-
/// ARCHITECTURE.md §9.3): once bytes are on the wire they are the provider's
/// truth (rule 17), so the relay is never rewritten, delayed, or cut. But the
/// tool's learning — the record, the bench decision, the operator surface —
/// must still see a mid-stream failure, because a 200 stream carrying
/// `finish_reason: "error"` (NANOGPT/status-codes.md: "If an error happens
/// mid-stream, treat it as a failed request") was invisible to every defence
/// the bridge had.
///
/// The parse costs one line scan per chunk the relay was already going to
/// read, and the callback fires once — on the first error frame, or at end of
/// stream for a stream that never produced a frame.
pub struct StreamTap<R: Read> {
    inner: R,
    /// A partially-read line, carried across chunk boundaries.
    line: Vec<u8>,
    frames: usize,
    failure: Option<StreamOutcome>,
    reported: bool,
    /// Whether the response relayed through this tap IS an event stream
    /// (`upstream.is_event_stream()`). The `NoFrames` verdict — "the provider
    /// answered 200 and streamed nothing" — only describes a real stream: a
    /// buffered JSON completion routed through the streaming branch (a
    /// provider that falls back to JSON for a `stream:true` request) carries
    /// no `data:` frames by nature, and benching the pair for that would
    /// stand down an account that is serving perfectly well (REAL-WORLD-CHAT
    /// D2). The tap still learns mid-stream error frames either way, but with
    /// the flag false an ended body that carried no frames reads as Healthy,
    /// not NoFrames.
    event_stream: bool,
    on_outcome: Option<Box<dyn FnOnce(&StreamOutcome) + Send>>,
}

impl<R: Read> StreamTap<R> {
    pub fn new(
        inner: R,
        on_outcome: impl FnOnce(&StreamOutcome) + Send + 'static,
        event_stream: bool,
    ) -> Self {
        StreamTap {
            inner,
            line: Vec::new(),
            frames: 0,
            failure: None,
            reported: false,
            event_stream,
            on_outcome: Some(Box::new(on_outcome)),
        }
    }

    /// Inspect freshly-read bytes: complete `data:` lines are frames, and a
    /// frame carrying a failure is remembered (the first one wins — the stream
    /// is not torn down for it).
    fn inspect(&mut self, bytes: &[u8]) {
        let mut start = 0;
        for (index, byte) in bytes.iter().enumerate() {
            if *byte != b'\n' {
                continue;
            }
            let mut line = std::mem::take(&mut self.line);
            line.extend_from_slice(&bytes[start..index]);
            start = index + 1;
            self.check_frame(&line);
        }
        // Whatever follows the last newline is a partial line: keep it for the
        // next chunk (bounded by the relay's own chunk size; a provider that
        // never terminates a line is already refused by SSE_LINE_CAP before
        // it reaches a client).
        if start < bytes.len() {
            self.line.extend_from_slice(&bytes[start..]);
        }
    }

    fn check_frame(&mut self, line: &[u8]) {
        let mut end = line.len();
        while end > 0 && (line[end - 1] == b'\r' || line[end - 1] == b'\n') {
            end -= 1;
        }
        let Some(payload) = line[..end].strip_prefix(b"data:") else {
            return;
        };
        self.frames += 1;
        if self.failure.is_some() {
            return;
        }
        // `[DONE]` is the stream's own terminator, not a failure.
        let payload: &[u8] = {
            let mut start = 0;
            while start < payload.len() && payload[start].is_ascii_whitespace() {
                start += 1;
            }
            &payload[start..]
        };
        if payload.is_empty() || payload == b"[DONE]" {
            return;
        }
        if let Some(reason) = degraded_answer(payload) {
            self.failure = Some(StreamOutcome::Failed(reason));
        }
    }

    /// The end of the stream: report what it was, exactly once.
    fn finish(&mut self) {
        if self.reported {
            return;
        }
        self.reported = true;
        let outcome = self.failure.unwrap_or(if self.frames == 0 && self.event_stream {
            StreamOutcome::NoFrames
        } else {
            StreamOutcome::Healthy
        });
        if let Some(on_outcome) = self.on_outcome.take() {
            on_outcome(&outcome);
        }
    }
}

impl<R: Read> Read for StreamTap<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let read = self.inner.read(buf)?;
        if read > 0 {
            self.inspect(&buf[..read]);
        } else {
            self.finish();
        }
        Ok(read)
    }
}

impl<R: Read> Drop for StreamTap<R> {
    fn drop(&mut self) {
        // A client that walks away mid-stream ends the relay without an EOF
        // read; the frames already inspected are still what the stream was.
        self.finish();
    }
}

// ---------------------------------------------------------------------------
// What the rotation learned.
// ---------------------------------------------------------------------------

/// What a record is about, on the operator-truth axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordKind {
    /// A pair stood down for a real limit (Time-clear).
    Bench,
    /// A hard block: the operator must act outside the tool.
    Blocked,
    /// A caller-shaped refusal the relay passed through, or the bridge refused
    /// itself at preflight.
    Caller,
    /// A 200 the rows or the depth-2 predicate flagged as degraded.
    Degraded200,
    /// A stream that failed mid-flight or never produced a frame.
    StreamFailure,
    /// A truncated answer: complete but cut off by an output cap.
    Truncated,
    /// The bridge refused the request itself (over the body cap, an unparseable
    /// payload): provenance `bridge` by construction.
    BridgeRefusal,
    /// A non-2xx no row classified to the corpus's satisfaction: the discovery
    /// backlog, recorded SHAPE-only (keys and codes, never values — a 401 body
    /// can echo the key back).
    Unclassified,
}

impl RecordKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            RecordKind::Bench => "bench",
            RecordKind::Blocked => "blocked",
            RecordKind::Caller => "caller",
            RecordKind::Degraded200 => "degraded_200",
            RecordKind::StreamFailure => "stream_failure",
            RecordKind::Truncated => "truncated",
            RecordKind::BridgeRefusal => "bridge_refusal",
            RecordKind::Unclassified => "unclassified",
        }
    }
}

/// One structured record of something the rotation learned: the operator-truth
/// channel the `eprintln!` journal could never be (design §4.4).
///
/// It carries KEYS and CODES, never body VALUES. The redaction is not polish:
/// Hunyuan's own corpus example answers a 401 with the key echoed back inside
/// the message, and a message can carry user content. A record that is safe to
/// keep is a record that names what happened without quoting what was said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderRecord {
    /// Unix seconds.
    pub at: u64,
    pub family: String,
    /// The account id, or empty for a bridge-owned refusal.
    pub account: String,
    /// The served model id.
    pub model: String,
    pub status: u16,
    pub provenance: Provenance,
    pub clearer: Clearer,
    pub kind: RecordKind,
    /// The machine code naming the condition.
    pub reason: String,
    /// The operator's exact action, when the clear is Operator's.
    pub action: Option<String>,
    /// Where to act: the corpus-cited console or doc URL.
    pub destination: Option<String>,
    /// `"account"` or `"pair"` — what the bench (or block) actually covers.
    pub scope: String,
    /// The envelope's top-level keys and the error codes it carried: the
    /// discovery shape, safely redacted.
    pub shape: Vec<String>,
}

impl ProviderRecord {
    /// The persisted form: one JSON object per record, hand-written because the
    /// bridge is std + ureq and the shape is flat and stable. It carries keys
    /// and codes only — never a body value: Hunyuan's own corpus example answers
    /// a 401 with the key echoed back inside the message.
    pub(crate) fn to_json(&self) -> String {
        let quoted = |value: &str| format!("\"{}\"", crate::server::json_escape(value));
        let mut out = String::from("{");
        out.push_str(&format!("\"at\":{}", self.at));
        out.push_str(&format!(",\"family\":{}", quoted(&self.family)));
        out.push_str(&format!(",\"account\":{}", quoted(&self.account)));
        out.push_str(&format!(",\"model\":{}", quoted(&self.model)));
        out.push_str(&format!(",\"status\":{}", self.status));
        out.push_str(&format!(
            ",\"provenance\":{}",
            quoted(self.provenance.as_str())
        ));
        out.push_str(&format!(",\"clearer\":{}", quoted(self.clearer.as_str())));
        out.push_str(&format!(",\"kind\":{}", quoted(self.kind.as_str())));
        out.push_str(&format!(",\"reason\":{}", quoted(&self.reason)));
        out.push_str(&format!(
            ",\"action\":{}",
            self.action
                .as_deref()
                .map(quoted)
                .unwrap_or_else(|| "null".to_string())
        ));
        out.push_str(&format!(
            ",\"destination\":{}",
            self.destination
                .as_deref()
                .map(quoted)
                .unwrap_or_else(|| "null".to_string())
        ));
        out.push_str(&format!(",\"scope\":{}", quoted(self.scope.as_str())));
        out.push('}');
        out
    }

    /// The read side of [`ProviderRecord::to_json`]. A field that is missing or
    /// the wrong kind reads as the empty default rather than failing the whole
    /// file: one stale record must not cost the operator the others.
    pub(crate) fn from_json(value: &JsonValue) -> Option<Self> {
        let text = |key: &str| {
            value
                .get(key)
                .and_then(|field| field.as_string())
                .unwrap_or_default()
                .to_string()
        };
        let clearer = match text("clearer") {
            ref c if c == "operator" => Clearer::Operator,
            ref c if c == "caller" => Clearer::Caller,
            _ => Clearer::Time,
        };
        let kind = match text("kind").as_str() {
            "bench" => RecordKind::Bench,
            "caller" => RecordKind::Caller,
            "degraded_200" => RecordKind::Degraded200,
            "stream_failure" => RecordKind::StreamFailure,
            "truncated" => RecordKind::Truncated,
            "bridge_refusal" => RecordKind::BridgeRefusal,
            "unclassified" => RecordKind::Unclassified,
            _ => RecordKind::Blocked,
        };
        let provenance = match text("provenance") {
            ref p if p == "edge" => Provenance::Edge,
            ref p if p == "bridge" => Provenance::Bridge,
            ref p if p == "unknown" => Provenance::Unknown,
            _ => Provenance::Provider,
        };
        Some(ProviderRecord {
            at: value
                .get("at")
                .and_then(|field| field.as_i64())
                .unwrap_or(0) as u64,
            family: text("family"),
            account: text("account"),
            model: text("model"),
            status: value
                .get("status")
                .and_then(|field| field.as_i64())
                .unwrap_or(0) as u16,
            provenance,
            clearer,
            kind,
            reason: text("reason"),
            action: value
                .get("action")
                .and_then(|field| field.as_string())
                .map(|action| action.to_string()),
            destination: value
                .get("destination")
                .and_then(|field| field.as_string())
                .map(|destination| destination.to_string()),
            scope: text("scope"),
            shape: Vec::new(),
        })
    }
}

/// The redacted shape of a body: its top-level keys and its error codes, never
/// a value. This is what the discovery backlog records so a family whose facts
/// nobody has transcribed yet surfaces as data rather than staying invisible.
pub fn body_shape(body: &[u8]) -> Vec<String> {
    let mut shape = Vec::new();
    let Some(value) = parse_json_value(body) else {
        return shape;
    };
    if let JsonValue::Object(entries) = &value {
        for (key, _) in entries {
            shape.push(key.clone());
        }
    }
    if let Some(code) = error_code_of(body) {
        shape.push(format!("code:{code}"));
    }
    shape
}

#[cfg(test)]
mod tests {
    use super::*;
    // Explicit so the tests do not depend on whether the parent's private
    // import rides the glob: an explicit import shadows the glob's when both
    // resolve to the same item, and stands on its own when they do not.
    use crate::upstream::LimitScope;

    /// Classify one answer with the shipped rows — the same call the rotation
    /// makes, without the rotation.
    fn verdict(family: &str, status: u16, body: &[u8]) -> Verdict {
        let observation = Observation {
            family,
            status,
            headers: &[],
            body,
            route: "/chat/completions",
        };
        classify(&observation, shipped_family_rules())
    }

    /// Classify one answer that carries the tunnel's signature (`cf-ray`), so
    /// [`Provenance`] resolves to Edge — the shape the live audit recorded on
    /// 2026-12-20: seven HMS accounts answered 403 by Cloudflare, and the
    /// generic table's credential arm hard-blocked every one of them for hours.
    fn edge_verdict(family: &str, status: u16, body: &[u8]) -> Verdict {
        let headers = vec![("cf-ray".to_string(), "99999999999999-AMS".to_string())];
        let observation = Observation {
            family,
            status,
            headers: &headers,
            body,
            route: "/chat/completions",
        };
        classify(&observation, shipped_family_rules())
    }

    /// The live-audit regression: an edge rejection is NEVER an Operator hard
    /// block. The tunnel answered, not the provider, so the account cannot be
    /// stood down "until proven clear" — with every account blocked no request
    /// can ever be. The demotion is pair-scoped and Time-clear: the pair
    /// stands down for the cooldown, the rotation moves on, the gate lifts.
    #[test]
    fn an_edge_rejection_never_hard_blocks_the_account() {
        let v = edge_verdict("hms", 403, br#"{"error":"forbidden"}"#);
        assert_eq!(v.provenance, Provenance::Edge);
        assert_eq!(
            v.clearer,
            Clearer::Time,
            "an edge 403 must be Time-clear, not an Operator hard block: {:?}",
            v
        );
        assert_eq!(
            v.scope,
            LimitScope::Model,
            "the demotion is pair-scoped: the family keeps serving elsewhere"
        );
        assert_eq!(v.reason.as_deref(), Some("edge_rejected"));
        // The same answer WITHOUT the tunnel's signature is the provider's own
        // credential refusal and keeps its hard block — the demotion is Edge-only.
        let provider = verdict("hms", 403, br#"{"error":"forbidden"}"#);
        assert_eq!(provider.provenance, Provenance::Provider);
        assert_eq!(provider.clearer, Clearer::Operator);
    }

    /// The demoted verdict names the provider's OWN code when the body carries
    /// one: a suspension envelope answered through Cloudflare records
    /// `account_suspended_multi_account` — what the provider actually stated —
    /// not the tunnel's label. Observed live 2026-12-20.
    #[test]
    fn a_demoted_edge_verdict_names_the_providers_own_code() {
        let v = edge_verdict(
            "hms",
            403,
            br#"{"error":{"message":"This account is suspended for using multiple free accounts.","type":"permission_error","code":"account_suspended_multi_account","billing_url":"https://100milionseek.top/dashboard#billing"}}"#,
        );
        assert_eq!(v.provenance, Provenance::Edge);
        assert_eq!(v.clearer, Clearer::Time);
        assert_eq!(v.scope, LimitScope::Model);
        assert_eq!(
            v.reason.as_deref(),
            Some("account_suspended_multi_account"),
            "the record names the provider's own code: {:?}",
            v
        );
    }

    /// A family fact is consulted ABOVE the demotion: Anthropic's spend cap
    /// stays a hard block even behind Cloudflare, because the row is a
    /// transcribed corpus fact, not the generic status heuristic.
    #[test]
    fn a_family_fact_still_hard_blocks_behind_the_tunnel() {
        let v = edge_verdict(
            "anthropic",
            429,
            br#"{"error":{"type":"rate_limit_error","details":{"error_code":"enforced_spend_limit_reached"}}}"#,
        );
        assert_eq!(
            v.provenance,
            Provenance::Edge,
            "the answer is through Cloudflare"
        );
        assert_eq!(
            v.clearer,
            Clearer::Operator,
            "the spend cap is a transcribed fact and stays a hard block: {:?}",
            v
        );
        assert_eq!(v.scope, LimitScope::Account);
        assert_eq!(v.reason.as_deref(), Some("spend_cap_reached"));
    }

    /// Every fact in [`AUDITED_FACTS`] reaches the shipped table: the builder
    /// drops nothing. (The count pin the `shipped_family_rules` doc promises.)
    #[test]
    fn every_audited_fact_is_shipped() {
        let rows = shipped_family_rules();
        // The fact tuple is Copy, so the `&(...)` pattern binds its fields by
        // value — no reference-binding ambiguity to navigate.
        for &(family, _status, _code, _message, _clearer, _scope, reason, _action, _destination) in
            AUDITED_FACTS
        {
            assert!(
                rows.iter().any(|rule| rule
                    .family
                    .as_deref()
                    .is_some_and(|f| f.eq_ignore_ascii_case(family))
                    && rule.then.reason == reason),
                "the fact {family}/{reason} is in the table but not in the shipped rows"
            );
        }
        assert!(
            rows.len() >= 13 + AUDITED_FACTS.len(),
            "the shipped rows ({}) must carry the hand-written rows plus every audited fact",
            rows.len()
        );
    }

    /// OPENAI's billing/quota 429s are hard blocks — "Retrying billing, spend,
    /// or quota errors won't restore API access" — and the transient pair stays
    /// the generic table's retryable shape (negative control).
    #[test]
    fn openais_billing_429_variants_are_hard_blocks() {
        let credits = verdict(
            "openai",
            429,
            br#"{"error":{"code":"credit_balance_exhausted","message":"Your organization has no prepaid credits remaining."}}"#,
        );
        assert_eq!(credits.clearer, Clearer::Operator);
        assert_eq!(credits.scope, LimitScope::Account);
        assert_eq!(credits.reason.as_deref(), Some("credit_balance_exhausted"));
        assert!(credits.action.is_some() && credits.destination.is_some());

        // One pattern covers the three spend scopes the corpus documents.
        for code in [
            "organization_spend_limit_exceeded",
            "project_spend_limit_exceeded",
            "api_key_spend_limit_exceeded",
        ] {
            let body =
                format!(r#"{{"error":{{"code":"{code}","message":"spend limit reached"}}}}"#);
            let verdict = verdict("openai", 429, body.as_bytes());
            assert_eq!(verdict.clearer, Clearer::Operator, "{code}");
            assert_eq!(verdict.reason.as_deref(), Some("spend_limit_exceeded"));
        }

        let usage = verdict(
            "openai",
            429,
            br#"{"error":{"code":"organization_usage_limit_exceeded","message":"usage limit reached"}}"#,
        );
        assert_eq!(usage.clearer, Clearer::Operator);
        assert_eq!(
            usage.reason.as_deref(),
            Some("organization_usage_limit_exceeded")
        );

        // NEGATIVE CONTROLS: the transient pair is the generic table's, and
        // the generic table's verdict is the corpus's — retryable, pair scope,
        // no operator action.
        for code in ["rate_limit_exceeded", "slow_down"] {
            let body = format!(r#"{{"error":{{"code":"{code}","message":"too many requests"}}}}"#);
            let verdict = verdict("openai", 429, body.as_bytes());
            assert_eq!(verdict.clearer, Clearer::Time, "{code}");
            assert_eq!(verdict.scope, LimitScope::Model);
            assert!(verdict.action.is_none());
        }
    }

    /// KIMICODING's nine 429 messages split: six quota messages are hard blocks
    /// ("quota errors are account usage issues — retrying is pointless"), three
    /// transient ones keep the generic retryable shape (negative control).
    #[test]
    fn kimicodings_nine_429_messages_split_quota_from_transient() {
        let quota = [
            (
                r#"{"error":{"message":"You've reached your 5-hour usage limit. Your quota will reset when the current 5-hour window ends."}}"#,
                "quota_5h_window",
            ),
            (
                r#"{"error":{"message":"You've reached your weekly (7-day) usage limit. Your quota will reset when the current 7-day window ends."}}"#,
                "quota_weekly_window",
            ),
            (
                r#"{"error":{"message":"You've reached your monthly usage limit for this billing cycle. Your quota will be refreshed in the next cycle."}}"#,
                "quota_monthly_cycle",
            ),
            (
                r#"{"error":{"message":"Your credit balance is insufficient. To continue, purchase extra usage or upgrade your plan."}}"#,
                "credit_balance_insufficient",
            ),
            (
                r#"{"error":{"message":"Your organization's Extra Usage balance has run out. Please contact your organization admin to add more Extra Usage."}}"#,
                "org_extra_usage_exhausted",
            ),
            (
                r#"{"error":{"message":"You've reached the Extra Usage limit set for your account by your organization. Please contact your organization admin to increase your limit."}}"#,
                "org_extra_usage_limit",
            ),
        ];
        for (body, reason) in quota {
            let verdict = verdict("kimicoding", 429, body.as_bytes());
            assert_eq!(verdict.clearer, Clearer::Operator, "{reason}");
            assert_eq!(verdict.scope, LimitScope::Account);
            assert_eq!(verdict.reason.as_deref(), Some(reason));
            assert!(verdict.action.is_some(), "{reason} must carry the action");
        }
        // The prose form the corpus also documents (no JSON envelope) matches
        // the same way — `message_of` reads the raw text.
        let plain = verdict(
            "kimicoding",
            429,
            b"error, status code: 429, message: You've reached your 5-hour usage limit.",
        );
        assert_eq!(plain.clearer, Clearer::Operator);
        assert_eq!(plain.reason.as_deref(), Some("quota_5h_window"));

        // NEGATIVE CONTROLS: the transient three.
        let transient = [
            (
                r#"{"error":{"message":"You've reached your concurrent request limit. Please wait for your ongoing requests to finish and try again."}}"#,
                "concurrent_request_limit",
            ),
            (
                r#"{"error":{"message":"We're receiving too many requests at the moment. Please wait a moment and try again."}}"#,
                "too_many_requests",
            ),
            (
                r#"{"error":{"message":"The engine is currently overloaded, please try again later"}}"#,
                "engine_overloaded",
            ),
        ];
        for (body, reason) in transient {
            let verdict = verdict("kimicoding", 429, body.as_bytes());
            assert_eq!(verdict.clearer, Clearer::Time, "{reason}");
            assert_eq!(verdict.scope, LimitScope::Model);
            assert_eq!(verdict.reason.as_deref(), Some(reason));
            assert!(verdict.action.is_none());
        }
    }

    /// ZHIPU's two-layer codes: the audit's named facts (`1314` enterprise
    /// plan, `1315` key product type) plus the rest of the documented quota
    /// range, split into active-remedy hard blocks and stated-reset windows.
    /// ZAI carries the identical table in English.
    #[test]
    fn zhipu_and_zai_429_business_codes_are_classified() {
        // The audit's two named facts, verbatim from the corpus.
        for family in ["zhipu", "zai"] {
            let expired = verdict(
                family,
                429,
                r#"{"error":{"code":"1314","message":"您的企业套餐已失效，请联系企业管理员。"}}"#
                    .as_bytes(),
            );
            assert_eq!(expired.clearer, Clearer::Operator, "{family}/1314");
            assert_eq!(expired.scope, LimitScope::Account);
            assert_eq!(expired.reason.as_deref(), Some("enterprise_plan_expired"));
            assert!(
                expired
                    .action
                    .as_deref()
                    .is_some_and(|a| a.contains("enterprise administrator")),
                "{family}/1314 must carry the corpus's action"
            );

            let key = verdict(
                family,
                429,
                br#"{"error":{"code":"1315","message":"This API Key is limited to enterprise coding package scenarios."}}"#,
            );
            assert_eq!(key.clearer, Clearer::Operator, "{family}/1315");
            assert_eq!(key.reason.as_deref(), Some("key_product_type_mismatch"));
            assert!(
                key.action
                    .as_deref()
                    .is_some_and(|a| a.contains("replace the API key")),
                "{family}/1315 must carry the corpus's action"
            );
        }
        // The business code reads as a NUMBER too (the two-layer scheme writes
        // it either way; `error_code_of` renders numbers the way the provider
        // wrote them).
        let numeric = verdict(
            "zhipu",
            429,
            br#"{"error":{"code":1314,"message":"enterprise plan lapsed"}}"#,
        );
        assert_eq!(numeric.reason.as_deref(), Some("enterprise_plan_expired"));

        // Active-remedy codes: top up, renew, appeal.
        for (code, reason) in [
            ("1113", "account_arrears"),
            ("1309", "coding_plan_expired"),
            ("1313", "fair_use_restricted"),
        ] {
            let body = format!(r#"{{"error":{{"code":"{code}","message":"blocked"}}}}"#);
            let verdict = verdict("zhipu", 429, body.as_bytes());
            assert_eq!(verdict.clearer, Clearer::Operator, "{code}");
            assert_eq!(verdict.reason.as_deref(), Some(reason));
            assert!(verdict.action.is_some(), "{code}");
        }
        // 1311 is the plan ceiling that excludes ONE model: pair scope.
        let plan = verdict(
            "zhipu",
            429,
            br#"{"error":{"code":"1311","message":"subscription does not open the model"}}"#,
        );
        assert_eq!(plan.clearer, Clearer::Operator);
        assert_eq!(plan.scope, LimitScope::Model);
        // Monthly spend ceilings 1318–1321: the administrator is the remedy.
        for code in ["1318", "1319", "1320", "1321"] {
            let body = format!(r#"{{"error":{{"code":"{code}","message":"spend ceiling"}}}}"#);
            let verdict = verdict("zhipu", 429, body.as_bytes());
            assert_eq!(verdict.clearer, Clearer::Operator, "{code}");
            assert_eq!(verdict.scope, LimitScope::Account);
        }
        // Stated-reset windows: Time at Account scope — the window rolls on its
        // own, so a hard block would be a lie about recoverability.
        for (code, reason) in [
            ("1308", "usage_cap_reset_scheduled"),
            ("1310", "periodic_cap_reset_scheduled"),
            ("1316", "usage_cap_balance_insufficient"),
            ("1317", "usage_cap_balance_insufficient_weekly"),
        ] {
            let body = format!(
                r#"{{"error":{{"code":"{code}","message":"limit resets at next_flush_time"}}}}"#
            );
            let verdict = verdict("zhipu", 429, body.as_bytes());
            assert_eq!(verdict.clearer, Clearer::Time, "{code}");
            assert_eq!(verdict.scope, LimitScope::Account);
            assert_eq!(verdict.reason.as_deref(), Some(reason));
            assert!(verdict.action.is_none());
        }
        // NEGATIVE CONTROLS: the transient pair stays the generic table's.
        for code in ["1302", "1305"] {
            let body = format!(r#"{{"error":{{"code":"{code}","message":"rate limited"}}}}"#);
            let verdict = verdict("zhipu", 429, body.as_bytes());
            assert_eq!(verdict.clearer, Clearer::Time, "{code}");
            assert_eq!(verdict.scope, LimitScope::Model);
            assert_eq!(verdict.reason, None, "{code} stays the generic shape");
        }
        // The 400/401 business codes are NOT caught by the 429 rows.
        let auth = verdict(
            "zhipu",
            401,
            br#"{"error":{"code":"1001","message":"no Authorization parameter"}}"#,
        );
        assert_eq!(auth.reason, None);
        assert_eq!(auth.clearer, Clearer::Operator);
    }

    /// QIANFAN's eleven-code 429 set: the three Coding Plan quota windows are
    /// Time at Account scope, the rate-limit codes are the generic table's
    /// transient shape (named by the rows), and the specific-first table order
    /// keeps `input_tpm_...` from reading as `tpm_...`.
    #[test]
    fn qianfans_429_code_set_is_read() {
        for (code, reason) in [
            ("coding_plan_hour_quota_exceeded", "coding_plan_hour_quota"),
            ("coding_plan_week_quota_exceeded", "coding_plan_week_quota"),
            (
                "coding_plan_month_quota_exceeded",
                "coding_plan_month_quota",
            ),
        ] {
            let body = format!(
                r#"{{"error":{{"code":"{code}","message":"quota exceeded","type":"quota_exceeded"}}}}"#
            );
            let verdict = verdict("qianfan", 429, body.as_bytes());
            assert_eq!(verdict.clearer, Clearer::Time, "{code}");
            assert_eq!(verdict.scope, LimitScope::Account);
            assert_eq!(verdict.reason.as_deref(), Some(reason));
        }
        // The specific-first order: input/output TPM read as themselves, not as
        // plain TPM.
        for (code, reason) in [
            ("input_tpm_rate_limit_exceeded", "input_tpm_rate_limit"),
            ("output_tpm_rate_limit_exceeded", "output_tpm_rate_limit"),
            ("cluster_rpm_rate_limit_exceeded", "cluster_rpm_rate_limit"),
            ("cluster_tpm_rate_limit_exceeded", "cluster_tpm_rate_limit"),
            ("cluster_rate_limit_exceeded", "cluster_rate_limit"),
            ("rpm_rate_limit_exceeded", "rpm_rate_limit"),
            ("tpm_rate_limit_exceeded", "tpm_rate_limit"),
            ("offline_batch_reasoning_refused", "offline_batch_refused"),
            ("preemptible_rate_limit_exceeded", "preemptible_rate_limit"),
            ("user_rate_limit_exceeded", "app_qps_rate_limit"),
            ("coding_plan_rate_limit_exceeded", "coding_plan_rate_limit"),
            (
                "coding_plan_cluster_rate_limited",
                "coding_plan_model_demand",
            ),
        ] {
            let body = format!(r#"{{"error":{{"code":"{code}","message":"rate limit reached"}}}}"#);
            let verdict = verdict("qianfan", 429, body.as_bytes());
            assert_eq!(verdict.clearer, Clearer::Time, "{code}");
            assert_eq!(verdict.scope, LimitScope::Model);
            assert_eq!(verdict.reason.as_deref(), Some(reason));
        }
        // The gateway envelope that arrives BEFORE auth (the live probe's
        // `OverRateLimit`) is not a row's business: the generic shape holds.
        let gateway = verdict(
            "qianfan",
            429,
            br#"{"message":"Over rate limit.","code":"OverRateLimit","requestId":"5ca9dfa9"}"#,
        );
        assert_eq!(gateway.clearer, Clearer::Time);
        assert_eq!(gateway.scope, LimitScope::Model);
    }

    /// The gateway-scope and billing-429 facts of D-018's big row: Cloudflare
    /// Gateway's shared 2018 limit scopes to the ACCOUNT (the under-scoping
    /// fix), Cloudflare Workers' 3036 is a hard block ("do not bench this as
    /// overload"), Helicone's credits 429 is a hard block, TokenHarbor's
    /// per-key spend cap is a rolling window, Upstage's usage limit and Sarvam's
    /// seat budget are hard blocks.
    #[test]
    fn gateway_and_billing_429_facts() {
        // CLOUDFLAREGATEWAY 2018: "gateway-scope, not model-scope — the limit
        // is shared across all gateways in the account."
        let shared = verdict(
            "cloudflaregateway",
            429,
            br#"{"error":{"message":"Unified billing rate limit exceeded for this gateway. Please reduce request rate or use BYOK."}}"#,
        );
        assert_eq!(shared.clearer, Clearer::Time);
        assert_eq!(
            shared.scope,
            LimitScope::Account,
            "the shared limit bites every model on the account"
        );
        assert_eq!(shared.reason.as_deref(), Some("unified_billing_rate_limit"));

        // CLOUDFLAREWORKERS 3036: the free-tier boundary, not an overload.
        let neurons = verdict(
            "cloudflareworkers",
            429,
            br#"{"error":{"message":"You have used up your daily free allocation of 10,000 neurons. Please upgrade to Cloudflare's Workers Paid plan if you would like to continue usage."}}"#,
        );
        assert_eq!(neurons.clearer, Clearer::Operator);
        assert_eq!(neurons.scope, LimitScope::Account);
        assert_eq!(
            neurons.reason.as_deref(),
            Some("daily_free_allocation_exhausted")
        );
        assert!(neurons.action.is_some());
        // 3040 — the capacity signal — stays the generic table's.
        let capacity = verdict(
            "cloudflareworkers",
            429,
            br#"{"error":{"message":"Capacity temporarily exceeded, please try again."}}"#,
        );
        assert_eq!(capacity.clearer, Clearer::Time);
        assert_eq!(capacity.scope, LimitScope::Model);

        // HELICONEGATEWAY: "Read the body before deciding whether to wait or to
        // pay" — the credits body is the pay case.
        let credits = verdict(
            "heliconegateway",
            429,
            br#"{"error":{"message":"Insufficient credits","type":"request_failed","code":429}}"#,
        );
        assert_eq!(credits.clearer, Clearer::Operator);
        assert_eq!(credits.scope, LimitScope::Account);
        assert_eq!(credits.reason.as_deref(), Some("insufficient_credits"));
        assert!(
            credits
                .action
                .as_deref()
                .is_some_and(|a| a.contains("/credits")),
            "the action names the corpus's destination"
        );
        // A rate-limit 429 without the credits words stays retryable.
        let rate = verdict(
            "heliconegateway",
            429,
            br#"{"error":{"message":"Rate limit reached","type":"rate_limit"}}"#,
        );
        assert_eq!(rate.clearer, Clearer::Time);

        // TOKENHARBOR: the per-key spend cap is a rolling window with a
        // Retry-After — Time at Account scope; the no-plan 402 is active.
        let spend = verdict(
            "tokenharbor",
            429,
            br#"{"error":{"code":"spend_limit_exceeded","message":"spend cap reached"}}"#,
        );
        assert_eq!(spend.clearer, Clearer::Time);
        assert_eq!(spend.scope, LimitScope::Account);
        assert_eq!(spend.reason.as_deref(), Some("spend_limit_exceeded"));
        let no_plan = verdict(
            "tokenharbor",
            402,
            br#"{"error":{"message":"No active plan was found on this account and the wallet balance can't cover this model"}}"#,
        );
        assert_eq!(no_plan.clearer, Clearer::Operator);
        assert_eq!(no_plan.reason.as_deref(), Some("no_active_plan"));

        // UPSTAGE / SARVAM: billing ceilings wearing a 429's clothes.
        let upstage = verdict(
            "upstage",
            429,
            br#"{"error":{"code":"usage_limit_exceeded","message":"monthly postpaid billing limit reached"}}"#,
        );
        assert_eq!(upstage.clearer, Clearer::Operator);
        assert_eq!(upstage.reason.as_deref(), Some("usage_limit_exceeded"));
        let sarvam = verdict(
            "sarvam",
            429,
            br#"{"error":{"code":"seat_budget_exhausted_error","message":"a seat has used its spend budget"}}"#,
        );
        assert_eq!(sarvam.clearer, Clearer::Operator);
        assert_eq!(sarvam.reason.as_deref(), Some("seat_budget_exhausted"));
    }

    /// Featherless's two plan-ceiling codes (passive clears → Time), Requesty's
    /// 412 spend cap (the generic table filed it as the caller's), LiteLLM's
    /// 422 budget caps (both wire forms), and OpenRouter's typed 400s read from
    /// every `error_type` skin.
    #[test]
    fn ceiling_and_budget_429_422_400_facts() {
        // FEATHERLESS: the two plan ceilings carry passive clears in the
        // corpus's own remedies — Time at pair scope, not hard blocks.
        for (code, reason) in [
            ("concurrency_limit_exceeded", "concurrency_limit"),
            ("model_switching_limit_exceeded", "model_switching_limit"),
        ] {
            let body = format!(
                r#"{{"error":{{"type":"rate_limit_error","code":"{code}","message":"ceiling"}}}}"#
            );
            let verdict = verdict("featherless", 429, body.as_bytes());
            assert_eq!(verdict.clearer, Clearer::Time, "{code}");
            assert_eq!(verdict.scope, LimitScope::Model);
            assert_eq!(verdict.reason.as_deref(), Some(reason));
        }
        // The transient pair of the same status stays unnamed-generic.
        let capacity = verdict(
            "featherless",
            429,
            br#"{"error":{"type":"rate_limit_error","code":"capacity_exhausted","message":"busy"}}"#,
        );
        assert_eq!(capacity.clearer, Clearer::Time);
        assert_eq!(capacity.reason, None);

        // REQUESTY 412: "a dated limit, not an overload" — an account block the
        // bare table files as None.
        let spend = verdict(
            "requesty",
            412,
            br#"{"error":{"origin":"router","message":"Reached monthly spend limit for API key"}}"#,
        );
        assert_eq!(spend.clearer, Clearer::Operator);
        assert_eq!(spend.scope, LimitScope::Account);
        assert_eq!(spend.reason.as_deref(), Some("monthly_spend_limit_reached"));
        assert!(spend.action.is_some());

        // LITELLM: the spend-cap 422, both documented wire forms.
        for body in [
            r#"{"error":{"code":"budget_exceeded","message":"A key spend cap was reached"}}"#,
            r#"{"error":{"message":"Budget has been exceeded! Tag=guardrail","type":"api_error"}}"#,
        ] {
            let verdict = verdict("litellm", 422, body.as_bytes());
            assert_eq!(verdict.clearer, Clearer::Operator, "{body}");
            assert_eq!(verdict.scope, LimitScope::Account);
            assert_eq!(verdict.reason.as_deref(), Some("budget_exceeded"));
        }
        // A non-budget 422 stays the caller's.
        let plain = verdict(
            "litellm",
            422,
            br#"{"error":{"message":"unprocessable","type":"invalid_request_error"}}"#,
        );
        assert_eq!(plain.clearer, Clearer::Caller);

        // OPENROUTER's typed 400s: the spend cap is a hard block; the image cap
        // is the caller's. Both read the `error_type` skins.
        let budget = verdict(
            "openrouter",
            400,
            br#"{"error":{"message":"A token budget enforced by OpenRouter (e.g. credit-based cap) was exceeded.","metadata":{"error_type":"token_limit_exceeded"}}}"#,
        );
        assert_eq!(budget.clearer, Clearer::Operator);
        assert_eq!(budget.scope, LimitScope::Account);
        assert_eq!(budget.reason.as_deref(), Some("token_limit_exceeded"));
        let nested = verdict(
            "openrouter",
            400,
            br#"{"error":{"error_type":"token_limit_exceeded","message":"token budget exceeded"}}"#,
        );
        assert_eq!(nested.reason.as_deref(), Some("token_limit_exceeded"));
        let image = verdict(
            "openrouter",
            400,
            br#"{"error":{"message":"An image exceeds the provider's maximum file size or pixel dimensions.","metadata":{"error_type":"image_too_large"}}}"#,
        );
        assert_eq!(image.clearer, Clearer::Caller);
        assert_eq!(image.scope, LimitScope::None);
        assert_eq!(image.reason.as_deref(), Some("image_too_large"));
    }

    /// ARK's audited facts: the images-per-minute limit dimension (transient),
    /// the combined image+text context overflow and the moderation family
    /// (caller), and the activation states wearing 404/403's clothes (operator).
    #[test]
    fn ark_payload_and_activation_facts() {
        let ipm = verdict(
            "ark",
            429,
            br#"{"error":{"code":"ModelAccountIpmRateLimitExceeded","message":"IPM (Images Per Minute) limit of the model is exceeded."}}"#,
        );
        assert_eq!(ipm.clearer, Clearer::Time);
        assert_eq!(ipm.scope, LimitScope::Model);
        assert_eq!(ipm.reason.as_deref(), Some("ipm_rate_limit"));

        let overflow = verdict(
            "ark",
            400,
            br#"{"error":{"code":"OutofContextError","message":"Total tokens of image and text exceed max message tokens."}}"#,
        );
        assert_eq!(overflow.clearer, Clearer::Caller);
        assert_eq!(overflow.scope, LimitScope::None);
        assert_eq!(overflow.reason.as_deref(), Some("context_length_exceeded"));

        // The moderation family: input and output sides, suffixes included.
        for code in [
            "InputImageSensitiveContentDetected",
            "OutputImageSensitiveContentDetected.DeepFake",
            "OutputTextSensitiveContentDetected.PolicyViolation",
            "InputTextRiskDetection",
            "OutputImageRiskDetection",
        ] {
            let body = format!(r#"{{"error":{{"code":"{code}","message":"sensitive content"}}}}"#);
            let verdict = verdict("ark", 400, body.as_bytes());
            assert_eq!(verdict.clearer, Clearer::Caller, "{code}");
            assert_eq!(verdict.scope, LimitScope::None);
            assert_eq!(verdict.reason.as_deref(), Some("content_moderated"));
        }

        // Activation: a 404 the bare table scopes to the pair as routing, and a
        // 403 the generic table already calls Operator — both name the console.
        let not_open = verdict(
            "ark",
            404,
            br#"{"error":{"code":"ModelNotOpen","message":"Your account has not activated the model. Please activate the model service in the Ark Console."}}"#,
        );
        assert_eq!(not_open.clearer, Clearer::Operator);
        assert_eq!(not_open.scope, LimitScope::Model);
        assert_eq!(not_open.reason.as_deref(), Some("model_not_activated"));
        let service = verdict(
            "ark",
            403,
            br#"{"error":{"code":"OperationDenied.ServiceNotOpen","message":"go to the Volcano Ark console activation management page"}}"#,
        );
        assert_eq!(service.clearer, Clearer::Operator);
        assert_eq!(service.scope, LimitScope::Model);
        assert_eq!(
            service.reason.as_deref(),
            Some("model_service_not_activated")
        );
    }

    /// D-019's payload-shape rows: every class the audit tabulates classifies
    /// as the caller's to clear — NOTHING benched (rules 14/41) — except the
    /// activation state, which is an operator action wearing a 400's clothes.
    #[test]
    fn payload_shape_rows_bench_nothing() {
        // DASHSCOPE and its international twin, class for class.
        for family in ["dashscope", "dashscopeintl"] {
            let context = verdict(
                family,
                400,
                br#"{"code":"context_length_exceeded","message":"request->getInputTokenNum() must be smaller than max_model_seq_len_"}"#,
            );
            assert_eq!(context.clearer, Clearer::Caller, "{family}");
            assert_eq!(context.scope, LimitScope::None);
            assert_eq!(context.reason.as_deref(), Some("context_length_exceeded"));

            for (code, reason) in [
                ("image_size_exceeded", "image_over_cap"),
                ("image_file_size_exceeded", "image_over_cap"),
                ("invalid_image_base64", "invalid_image"),
                ("invalid_image_url", "invalid_image"),
                ("invalid_sampling_config", "invalid_sampling_config"),
                ("InvalidFile.DownloadFailed", "media_input_gate"),
                ("Audio.DurationLimitError", "media_input_gate"),
            ] {
                let body = format!(r#"{{"code":"{code}","message":"rejected"}}"#);
                let verdict = verdict(family, 400, body.as_bytes());
                assert_eq!(verdict.clearer, Clearer::Caller, "{family}/{code}");
                assert_eq!(verdict.scope, LimitScope::None);
                assert_eq!(verdict.reason.as_deref(), Some(reason), "{code}");
            }

            // The thinking-mode × transport coupling, both verbatim messages.
            for message in [
                "parameter.enable_thinking must be set to false for non-streaming calls",
                "This model only support stream mode",
            ] {
                let body = format!(r#"{{"code":"InvalidParameter","message":"{message}"}}"#);
                let verdict = verdict(family, 400, body.as_bytes());
                assert_eq!(verdict.clearer, Clearer::Caller, "{message}");
                assert_eq!(
                    verdict.reason.as_deref(),
                    Some("thinking_transport_coupling")
                );
            }

            // The activation state: the ONE payload-shape fact that is not the
            // caller's — the operator activates the model in the Model Square.
            let activated = verdict(
                family,
                400,
                br#"{"code":"InvalidParameter","message":"The product is not activated, please confirm that you have activated products and try again after activation."}"#,
            );
            assert_eq!(activated.clearer, Clearer::Operator, "{family}");
            assert_eq!(activated.scope, LimitScope::Model);
            assert_eq!(activated.reason.as_deref(), Some("model_not_activated"));
            assert!(
                activated
                    .action
                    .as_deref()
                    .is_some_and(|a| a.contains("Model Square")),
                "the corpus's action travels verbatim"
            );
        }

        // NANOGPT: the content policy verdict ("needs different content, not a
        // wait") and the context overflow.
        let policy = verdict(
            "nanogpt",
            400,
            br#"{"error":{"code":"content_policy_violation","message":"blocked"}}"#,
        );
        assert_eq!(policy.clearer, Clearer::Caller);
        assert_eq!(policy.reason.as_deref(), Some("content_moderated"));
        let nanogpt_context = verdict(
            "nanogpt",
            400,
            br#"{"error":{"code":"context_length_exceeded","message":"over the window"}}"#,
        );
        assert_eq!(
            nanogpt_context.reason.as_deref(),
            Some("context_length_exceeded")
        );

        // KILOCODE: the verbatim context-window overflow message.
        let kilo = verdict(
            "kilocode",
            400,
            br#"{"error":{"message":"This request exceeds the model's context window of 200000 tokens. Your request contains approximately 250000 tokens."}}"#,
        );
        assert_eq!(kilo.clearer, Clearer::Caller);
        assert_eq!(kilo.scope, LimitScope::None);
        assert_eq!(kilo.reason.as_deref(), Some("context_length_exceeded"));

        // AIMLAPI: the decision-model image refusal and the policy refusal.
        let decision = verdict(
            "aimlapi",
            400,
            br#"{"error":{"code":"invalid_image","message":"the image is refused by the decision model; resize it on your side"}}"#,
        );
        assert_eq!(decision.clearer, Clearer::Caller);
        assert_eq!(
            decision.reason.as_deref(),
            Some("invalid_image_decision_model")
        );
        let aiml_policy = verdict(
            "aimlapi",
            400,
            br#"{"error":{"code":"content_policy_violation","message":"refused under the usage policy"}}"#,
        );
        assert_eq!(aiml_policy.reason.as_deref(), Some("content_moderated"));

        // CEREBRAS: the operator's own example — "more images than allowed" —
        // and the pixel dimensions neither count nor bytes catch.
        let images = verdict(
            "cerebras",
            413,
            br#"{"error":{"message":"Number of image inputs exceeds maximum"}}"#,
        );
        assert_eq!(images.clearer, Clearer::Caller);
        assert_eq!(images.scope, LimitScope::None);
        assert_eq!(images.reason.as_deref(), Some("image_count_exceeded"));
        let dimensions = verdict(
            "cerebras",
            413,
            br#"{"error":{"message":"Image dimensions 20000x3000 exceed the 15000px per-side limit"}}"#,
        );
        assert_eq!(dimensions.clearer, Clearer::Caller);
        assert_eq!(
            dimensions.reason.as_deref(),
            Some("image_dimensions_exceeded")
        );

        // STEPFUN: the image count and the URL the provider cannot fetch.
        let count = verdict(
            "stepfun",
            400,
            br#"{"error":{"message":"the image count exceeds the limit"}}"#,
        );
        assert_eq!(count.clearer, Clearer::Caller);
        assert_eq!(count.reason.as_deref(), Some("image_count_exceeded"));
        let download = verdict(
            "stepfun",
            400,
            br#"{"error":{"message":"the image cannot be downloaded"}}"#,
        );
        assert_eq!(download.clearer, Clearer::Caller);
        assert_eq!(download.reason.as_deref(), Some("image_url_undownloadable"));
    }

    /// COARENA's `insufficient_quota` is the corpus's TRANSIENT OVERLOAD: the
    /// daily free-usage window rolls over at 00:00 UTC on its own, so the
    /// `x-should-retry: false` do-not-retry marker — which governs retrying
    /// TODAY, not who clears the condition — does not make it an operator hard
    /// block. By the table's own discipline (HMS `daily_quota_exceeded`, ZHIPU
    /// 1308/1310, QIANFAN coding-plan quotas: stated window that rolls over →
    /// Time) it is Time at Account scope (PROVIDER-STATUS-CROSSCHECK.md finding
    /// 3). The header is a VALUE, which is why `header_is` exists in the match
    /// language; the marker, not the status, is what separates the daily-window
    /// refusal from the retryable 429.
    #[test]
    fn coarenas_daily_quota_window_is_time_clear() {
        let headers = vec![("x-should-retry".to_string(), "false".to_string())];
        let body = br#"{"error":{"code":"insufficient_quota","message":"Today's free usage is used up. It resets at 00:00 UTC."}}"#;
        let observation = Observation {
            family: "coarena",
            status: 429,
            headers: &headers,
            body,
            route: "/chat/completions",
        };
        let verdict = classify(&observation, shipped_family_rules());
        assert_eq!(verdict.clearer, Clearer::Time);
        assert_eq!(
            verdict.scope,
            LimitScope::Account,
            "the daily allowance is the account's, not the pair's"
        );
        assert_eq!(verdict.reason.as_deref(), Some("insufficient_quota"));
        assert!(
            verdict.action.is_none(),
            "a Time fact carries no operator action — the window rolls on its own"
        );

        // NEGATIVE CONTROL: the same 429 with the marker set to TRUE is the
        // corpus's retryable shape — the generic table's verdict, untouched.
        let retry = vec![("x-should-retry".to_string(), "true".to_string())];
        let observation = Observation {
            family: "coarena",
            status: 429,
            headers: &retry,
            body,
            route: "/chat/completions",
        };
        let verdict = classify(&observation, shipped_family_rules());
        assert_eq!(verdict.clearer, Clearer::Time);
        assert_eq!(verdict.scope, LimitScope::Model);
        assert_eq!(verdict.reason, None);

        // And WITHOUT the header the marker row stays silent (the shipped row
        // requires the value, not the presence).
        let observation = Observation {
            family: "coarena",
            status: 429,
            headers: &[],
            body,
            route: "/chat/completions",
        };
        let verdict = classify(&observation, shipped_family_rules());
        assert_eq!(verdict.clearer, Clearer::Time);
    }

    /// Anthropic's user-set spend cap arrives as a 400 in TWO message forms —
    /// the org form and the workspace form — and both are operator hard blocks.
    /// The workspace form does not contain the org wording ("specified" is
    /// followed by "workspace", not "API"), so a matcher keyed to the org form
    /// misses it and the generic table files a well-formed request's refusal as
    /// the caller's to fix (PROVIDER-STATUS-CROSSCHECK.md finding 1).
    #[test]
    fn anthropics_spend_cap_400_catches_org_and_workspace_forms() {
        for message in [
            "You have reached your specified API usage limits for your organization. Access resumes at the stated time.",
            "You have reached your specified workspace API usage limits for this workspace. Access resumes at the stated time.",
        ] {
            let body = format!(
                r#"{{"type":"error","error":{{"type":"invalid_request_error","message":"{message}"}}}}"#
            );
            let verdict = verdict("anthropic", 400, body.as_bytes());
            assert_eq!(verdict.clearer, Clearer::Operator, "{message}");
            assert_eq!(verdict.scope, LimitScope::Account);
            assert_eq!(verdict.reason.as_deref(), Some("org_spend_limit_reached"));
            assert!(
                verdict.action.is_some(),
                "{message} must carry the corpus's action"
            );
            assert!(
                verdict.destination.is_some(),
                "{message} must carry the destination"
            );
        }
        // NEGATIVE CONTROL: a 400 that is not the spend-cap family stays the
        // caller's to fix, with nothing benched.
        let plain = verdict(
            "anthropic",
            400,
            br#"{"type":"error","error":{"type":"invalid_request_error","message":"messages: at least one message is required"}}"#,
        );
        assert_eq!(plain.clearer, Clearer::Caller);
        assert_eq!(plain.scope, LimitScope::None);
    }

    /// Fireworks' 412 suspended account: a permanent account-state rejection
    /// with an active remedy. No row existed, and the bare table filed it as
    /// the caller's to fix — every request to a dead account was told to "fix
    /// the payload" (PROVIDER-STATUS-CROSSCHECK.md finding 2). The requesty
    /// 412 row is the precedent: the bare table misfiles an account block as
    /// the caller's problem.
    #[test]
    fn fireworks_412_suspended_account_is_a_hard_block() {
        let suspended = verdict(
            "fireworks",
            412,
            br#"{"error":{"message":"Account is suspended or there's an issue with account status."}}"#,
        );
        assert_eq!(suspended.clearer, Clearer::Operator);
        assert_eq!(suspended.scope, LimitScope::Account);
        assert_eq!(suspended.reason.as_deref(), Some("account_suspended"));
        assert!(
            suspended
                .action
                .as_deref()
                .is_some_and(|a| a.contains("account status")),
            "the corpus's action travels verbatim"
        );
        assert!(
            suspended.destination.is_some(),
            "the corpus cites the place to act"
        );
    }

    /// Venice's 402 is an x402 payment challenge, not an insufficient balance:
    /// the generic row's "top up the account or fix the key" tells the operator
    /// to act on an account that does not exist on the x402 path. The row
    /// carries the corpus's own remedy — sign the PAYMENT-SIGNATURE from the
    /// PAYMENT-REQUIRED challenge and retry the same request
    /// (PROVIDER-STATUS-CROSSCHECK.md finding 6).
    #[test]
    fn venice_402_is_an_x402_challenge_not_a_balance_error() {
        let challenge = verdict(
            "venice",
            402,
            br#"{"error":{"message":"Payment required"}}"#,
        );
        assert_eq!(challenge.clearer, Clearer::Operator);
        assert_eq!(challenge.scope, LimitScope::Account);
        assert_eq!(challenge.reason.as_deref(), Some("x402_payment_challenge"));
        assert!(
            challenge
                .action
                .as_deref()
                .is_some_and(|a| a.contains("PAYMENT-SIGNATURE")),
            "the corpus's x402 remedy travels"
        );
        assert!(
            !challenge
                .action
                .as_deref()
                .is_some_and(|a| a.contains("top up the account")),
            "the action must not tell the operator to top up an account"
        );
        assert_eq!(
            challenge.destination.as_deref(),
            Some("https://docs.venice.ai/guides/integrations/x402-venice-api.md")
        );
        // NEGATIVE CONTROL: another family's bare 402 keeps the generic
        // treatment — the row is family-scoped.
        let other = verdict(
            "openai",
            402,
            br#"{"error":{"message":"Payment required"}}"#,
        );
        assert_eq!(other.reason.as_deref(), Some("payment_required"));
    }

    /// Hunyuan's billing-state codes (D-018 Q4: "a router that treats all of
    /// them as auth failure will send the operator to the wrong console page")
    /// match at ANY status — the corpus's table carries no status mapping — and
    /// the image-count code is the caller's.
    #[test]
    fn hunyuan_billing_states_are_operator_rows() {
        for (code, reason, operator) in [
            (
                "ResourceUnavailable.LowBalance",
                "balance_insufficient",
                true,
            ),
            (
                "ResourceInsufficient.ChargeResourceExhaust",
                "charge_resource_exhausted",
                true,
            ),
            (
                "FailedOperation.ServiceNotActivated",
                "service_not_activated",
                true,
            ),
            (
                "InvalidParameter.ImageCountLimitExceededError",
                "image_count_exceeded",
                false,
            ),
        ] {
            let body = format!(r#"{{"error":{{"code":"{code}","message":"rejected"}}}}"#);
            // The status is not established for these codes; a row keyed on the
            // code fires wherever the family answers with it.
            for status in [400u16, 403, 200] {
                let verdict = verdict("hunyuan", status, body.as_bytes());
                assert_eq!(verdict.reason.as_deref(), Some(reason), "{code}@{status}");
                if operator {
                    assert_eq!(verdict.clearer, Clearer::Operator);
                    assert_eq!(verdict.scope, LimitScope::Account);
                    assert!(verdict.action.is_some());
                } else {
                    assert_eq!(verdict.clearer, Clearer::Caller);
                    assert_eq!(verdict.scope, LimitScope::None);
                }
            }
        }
    }

    /// The axis discipline, machine-checked over the whole table: an Operator
    /// fact always carries its action and destination (rule 51), a Caller fact
    /// NEVER benches (rules 14/41), and a Time fact carries no operator action.
    #[test]
    fn the_axis_discipline_holds_over_every_row() {
        for &(family, _status, _code, _message, clearer, scope, _reason, action, _destination) in
            AUDITED_FACTS
        {
            match clearer {
                Clearer::Operator => assert!(
                    action.is_some(),
                    "{family}: an Operator fact must carry the operator's action"
                ),
                Clearer::Caller => assert_eq!(
                    scope,
                    LimitScope::None,
                    "{family}: a Caller fact must bench nothing"
                ),
                Clearer::Time => assert!(
                    action.is_none(),
                    "{family}: a Time fact carries no operator action"
                ),
            }
        }
        // The same discipline over the hand-written rows.
        for rule in shipped_family_rules() {
            if rule.then.clearer == Clearer::Operator {
                assert!(
                    rule.then.action.is_some(),
                    "{:?}: the hand-written Operator rows carry actions too",
                    rule.then.reason
                );
            }
            if rule.then.clearer == Clearer::Caller {
                assert_eq!(rule.then.scope, Some(LimitScope::None));
            }
        }
    }
}
