//! Production-scenario tests and known-defect gap assertions for the bridge.
//!
//! This module is the test home for the scenarios enumerated in
//! `rust/verify/research/PRODUCTION-SCENARIOS.md` that live on the bridge's
//! classification surface and its rotation, plus the named defects the suite is
//! ordered to assert AS GAPS, not passes. Every test here is hermetic (rule 26):
//! a loopback upstream on `127.0.0.1:0`, a temp-free in-process `Server`, no
//! operator `$HOME`, no network off loopback, no prebuilt binary, no shared
//! state.
//!
//! It is a `#[cfg(test)]` module declared in `lib.rs` so it can reach the
//! crate's `pub(crate)` classification functions (`limit_scope`,
//! `retry_after_from`, `is_auth_failure`, …) and the `Loopback` harness, which
//! an out-of-crate integration test cannot.
//!
//! ## The defect-gap convention
//!
//! A test that silently agrees with a defect is worse than no test. Each
//! `defect_*` test below PINS the current (defective) behaviour with an explicit
//! `DEFECT <id> (pinned)` assertion message and a doc comment naming the
//! contract it violates, so:
//!   - it runs green today (it is a real, passing characterisation test);
//!   - it never reads as an endorsement — the name and message say "defect";
//!   - it FAILS LOUDLY when the defect is fixed, forcing a deliberate update
//!     instead of a silent regression.
//! The scenario tests (`p*`, `ai21_*`, `a_402_*`, `carries_completion_*`) assert
//! the CORRECT, contract-required behaviour.

use crate::catalog::{CatalogEntry, family_of, free_variants, mark_free};
use crate::http::Request;
use crate::server::{Account, Config, Loopback, Server};
use crate::upstream::{
    LimitScope, carries_completion, is_auth_failure, is_provider_trouble, limit_scope,
    limit_scope_with_body, retry_after_from,
};
use std::io::Read as _;
use std::io::Write as _;
use std::sync::Arc;
use std::time::Duration;

// ---------------------------------------------------------------------------
// Helpers, modelled on the inline test modules in server.rs / catalog.rs /
// gemini.rs so the shapes they assert are the shapes those modules prove.
// ---------------------------------------------------------------------------

fn entry(id: &str, model: &str, free: bool) -> CatalogEntry {
    CatalogEntry {
        seen_at: None,
        id: id.to_string(),
        family: family_of(id).to_string(),
        model: model.to_string(),
        free,
        label: String::new(),
        context: 0,
        max_output: 0,
        modalities: vec!["text".to_string()],
        image_verdict: None,
    }
}

fn account(id: &str, family: &str, url: &str) -> Account {
    Account {
        id: id.to_string(),
        family: family.to_string(),
        base_url: url.to_string(),
        key: format!("k-{id}"),
        free_suffix: false,
        api_key_header: String::new(),
        extra_headers: Default::default(),
    }
}

fn server_with(accounts: Vec<Account>) -> Server {
    Server::new(Config {
        bind: "127.0.0.1".to_string(),
        port: 0,
        auth_token: "tok".to_string(),
        allow_anonymous: false,
        state_dir: String::new(),
        accounts,
        cooldown: Duration::from_secs(120),
        ..Default::default()
    })
}

/// A loopback that answers one request with the given status, body and a
/// `Retry-After` header — the HMS shape, where the provider states the window
/// its own quota rolls on.
fn retry_after_upstream(status: u16, body: &'static str, seconds: u64) -> Loopback {
    Loopback::retry_after(status, body, seconds)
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

const GEMINI_BODY: &str = r#"{"contents":[{"role":"user","parts":[{"text":"ping"}]}]}"#;

fn gemini_request(path: &str, route: &str, query: Vec<(String, String)>) -> Request {
    Request {
        method: "POST".to_string(),
        path: path.to_string(),
        route: route.to_string(),
        query,
        headers: vec![("Authorization".to_string(), "Bearer tok".to_string())],
        body: GEMINI_BODY.as_bytes().to_vec(),
    }
}

// ---------------------------------------------------------------------------
// Known-defect GAP tests. Each pins the current defective behaviour and names
// the contract it violates. See PRODUCTION-SCENARIOS.md "The defects the suite
// must assert as gaps, not pass over".
// ---------------------------------------------------------------------------

/// DEFECT E3 (P-17): `is_auth_label`'s substring arms over-match.
///
/// `is_auth_label` matches `contains("invalid_api_key")`, `contains("api_key")`
/// and `contains("apikey")`. A 400 — which the bare status table files as the
/// caller's to fix — is escalated to an ACCOUNT-wide bench whenever its body
/// merely mentions the key, even when the failure is a format/shape error or a
/// malformed request rather than a refused credential. AI21's genuinely missing
/// credential does arrive as a 400 (that case is correct and is asserted in
/// [`ai21_missing_credential_is_a_400_and_a_malformed_400_benches_nothing`]),
/// but the same broad arms also catch a 400 that only mentions the key.
#[test]
fn defect_e3_is_auth_label_overmatch_a_key_format_error_benches_the_whole_account() {
    let format_error = b"{\"error\":{\"code\":\"invalid_api_key_format\",\"message\":\"the api key format is not valid\"}}";
    // PINNED DEFECT: a 400 whose code names the key format is classified a
    // credential refusal, so it benches the whole account.
    assert!(
        is_auth_failure(format_error, 400),
        "DEFECT E3 (pinned): a key-FORMAT error is read as a credential refusal"
    );
    assert_eq!(
        limit_scope_with_body(400, format_error),
        LimitScope::Account,
        "DEFECT E3 (pinned): a 400 format error benches the whole account"
    );
    // A malformed request that merely MENTIONS the key (a missing field in the
    // body) is caught by the same broad arm — a caller error, not a dead key.
    let mentions_key = b"{\"error\":{\"code\":\"missing_api_key_field\",\"message\":\"the request body is missing the api_key field\"}}";
    assert_eq!(
        limit_scope_with_body(400, mentions_key),
        LimitScope::Account,
        "DEFECT E3 (pinned): a malformed request that mentions the key benches the account"
    );
    // The negative control the contract requires: a genuinely malformed 400 that
    // says nothing about the credential benches NOTHING.
    let malformed = b"{\"error\":{\"code\":\"invalid_request_error\",\"message\":\"unexpected token at line 1\"}}";
    assert_eq!(
        limit_scope_with_body(400, malformed),
        LimitScope::None,
        "a malformed 400 with no credential language benches nothing (P-17)"
    );
    // The bare status table never escalates a 400 on its own.
    assert_eq!(limit_scope(400), LimitScope::None);
}

/// DEFECT E4b (P-66) — FIXED 2026-12-17 by the rate-limit queue work.
///
/// `retry_after_from` used to read the hint with `.find(...)`, so when an
/// answer carries more than one `Retry-After` header it returned the FIRST,
/// not the widest, and `set_retry_after` (server.rs) could LOWER the hint it
/// relays — a contract (`PROVIDER-STATUS-ARCHITECTURE.md`: "the last provider
/// answer is relayed with the widest `Retry-After`") the pinned test below
/// recorded as violated. It is fixed because the queue now also waits for the
/// hint: a first-wins read would re-offer a request into a gate the provider
/// said was still closed.
///
/// This test was the pin; it is updated deliberately, the way the
/// defect-gap convention requires, and it now asserts the fixed behaviour.
#[test]
fn defect_e4b_retry_after_from_is_first_wins_while_the_contract_asks_for_the_widest() {
    let two_hints = vec![
        ("Retry-After".to_string(), "10".to_string()),
        ("Retry-After".to_string(), "60".to_string()),
    ];
    // FIXED: the widest wins, in either order.
    assert_eq!(
        retry_after_from(&two_hints),
        Duration::from_secs(60),
        "DEFECT E4b (fixed): the widest Retry-After wins"
    );
    let reversed = vec![
        ("Retry-After".to_string(), "60".to_string()),
        ("Retry-After".to_string(), "10".to_string()),
    ];
    assert_eq!(
        retry_after_from(&reversed),
        Duration::from_secs(60),
        "DEFECT E4b (fixed): position no longer decides; the widest does"
    );
    // A single hint is unaffected — the defect only showed with duplicates.
    assert_eq!(
        retry_after_from(&[("Retry-After".to_string(), "45".to_string())]),
        Duration::from_secs(45)
    );
}

/// DEFECT R3 (P-106): the status table scopes a transport failure to the whole
/// account.
///
/// `limit_scope(0)` (status 0 = the host did not answer at all) returns
/// `LimitScope::Account`. BRIDGE-CONTRACT.md §4 and the end-to-end test
/// `a_transport_failure_benches_the_pair_not_the_whole_account` (server.rs) both
/// require the PAIR only: one endpoint that did not answer must not take every
/// model on the account out of rotation for the full cooldown.
///
/// The rotation avoids the gap in practice — `forward_chat`'s connection-error
/// branch benches `LimitScope::Model` directly and never consults `limit_scope(0)`
/// — so the defect is LATENT in the classification table. The unit test
/// `a_limit_status_scopes_the_bench_and_a_caller_error_benches_nothing`
/// (upstream.rs) bundles `0` in with 401/403 and so silently agrees with it. This
/// test pins the current classification so fixing it is a visible change.
#[test]
fn defect_r3_the_status_table_scopes_a_transport_failure_to_the_whole_account() {
    // PINNED DEFECT: a transport failure (status 0) is classified account-wide.
    assert_eq!(
        limit_scope(0),
        LimitScope::Account,
        "DEFECT R3 (pinned): a transport failure is classified account-wide, \
         contradicting §4's 'never the whole account'"
    );
    // The contrast that shows why it is a gap: a per-model provider fault (503,
    // a busy queue) is scoped to the pair, never the account.
    assert_eq!(limit_scope(503), LimitScope::Model);
    // And an auth failure (401) IS correctly account-wide — the gap is that 0 is
    // lumped in with it rather than scoped to the pair like 503.
    assert_eq!(limit_scope(401), LimitScope::Account);
}

/// DEFECT S1 (P-100): `mark_free` and `free_variants` disagree, so a `-free` id
/// through a `Colon` family is served double-marked.
///
/// `free_variants` recognises a foreign hyphen spelling and yields nothing (it
/// must not invent a spelling the family does not publish), but `mark_free` only
/// treats an id as marked when it carries the FAMILY's own spelling (`:free`),
/// so a `-free` id is "unmarked" to it and gets a second marker appended:
/// `x-free:free`. `mark_free`'s own doc claims the opposite ("a provider that
/// publishes `...-free` is never served as `...-free:free`"). The two functions
/// and the doc cannot all be right.
#[test]
fn defect_s1_mark_free_double_marks_a_hyphen_id_in_a_colon_family() {
    let hyphen_id_in_colon_family = "deepseek/deepseek-v4.1-flash-1017-free";
    // DEFECT S1, now fixed. This test used to pin the defect — assert that a colon
    // family appends its `:free` to an id that already carries a foreign `-free` —
    // so that fixing it would be a visible change. It has been fixed, and the
    // assertion is inverted with it.
    //
    // `is_marked` checked only the spellings of `free_marker(family)`, and
    // `free_marker` defaults every family not in `FREE_MARKERS` to `Colon`. So an
    // unrowed family publishing a `-free` id got `...-free:free` — exactly the id
    // the doc says cannot happen — and the client asked for a model that does not
    // exist.
    assert_eq!(
        mark_free("tokenharbor", hyphen_id_in_colon_family),
        "deepseek/deepseek-v4.1-flash-1017-free",
        "an id that already carries ANY family's free spelling is left untouched"
    );
    // free_variants REFUSES the same id: it yields no variant, because the
    // hyphen spelling is foreign to a colon family. The disagreement is the gap.
    assert!(
        free_variants("tokenharbor", hyphen_id_in_colon_family).is_empty(),
        "free_variants must not invent a spelling the family does not publish"
    );
    // The contrast: a colon family marks an unmarked id once, and never
    // double-marks an id that already carries its own `:free`.
    assert_eq!(
        mark_free("tokenharbor", "deepseek/deepseek-v4.1-flash"),
        "deepseek/deepseek-v4.1-flash:free"
    );
    assert_eq!(
        mark_free("tokenharbor", "deepseek/deepseek-v4.1-flash:free"),
        "deepseek/deepseek-v4.1-flash:free",
        "an id that already carries the family's spelling is left untouched"
    );
}

/// DEFECT B2 (P-99): the Gemini `?alt=sse` form splits on the LAST colon, so a
/// `:free` id truncates to the paid one.
///
/// `handle_gemini_model` reads a model's method from the last colon
/// (`model.rfind(':')`). A `:free` id already spends that colon, so a free model
/// requested as `models/<family>/<id>:free?alt=sse` — with NO explicit method
/// suffix — has its method read as "free" (tolerated because `alt=sse` is set)
/// and its id truncated to `<family>/<id>`: the PAID model. The client asked for
/// the free model and is served the paid one, at the paid price, with no
/// annotation and no log.
#[test]
fn defect_b2_a_free_model_requested_with_alt_sse_is_truncated_to_the_paid_one() {
    let upstream = Loopback::event_stream(
        "data: {\"choices\":[{\"delta\":{\"content\":\"x\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
    );
    let server = server_with(vec![account("nvidia1", "nvidia", upstream.url())]);
    // The catalog carries BOTH the paid and the free spelling, so the truncated
    // paid id resolves and is served.
    server.set_catalog(vec![
        entry("nvidia/g", "g", false),
        entry("nvidia/g:free", "g:free", true),
    ]);
    // The client asks for the FREE model, streaming via ?alt=sse, with no
    // explicit :generateContent / :streamGenerateContent suffix.
    let request = gemini_request(
        "/v1beta/models/nvidia/g:free?alt=sse",
        "/v1beta/models/nvidia/g:free",
        vec![("alt".to_string(), "sse".to_string())],
    );
    let _response = server.route(&request);
    let sent = upstream.captured();
    let sent_body = String::from_utf8_lossy(&sent.body).to_string();
    // FIXED, and this test now pins the correction.
    //
    // It used to assert the defect: the bridge forwarded the PAID model "g"
    // because `handle_gemini_model` split the id at the last colon to recover the
    // method, and a served id carries its own colon — `:free`, or ZenMux's
    // `model_slug:provider_slug`. With `?alt=sse` the unknown-method guard was
    // skipped, the method was forced to `streamGenerateContent`, and `resolve`
    // matched the truncated paid id. The client asked for the free model and was
    // served the paid one, at the paid price, with nothing logged.
    //
    // The split now takes the tail as a method only when it is exactly
    // `generateContent` or `streamGenerateContent` — the two this surface
    // advertises — so `:free` stays part of the id and the free model is served.
    //
    // Inverting the assertion is the point: a pinned-defect test that fails when
    // its defect is fixed is that test working, not a regression.
    assert!(
        sent_body.contains(r#""model":"g:free""#),
        "the free id must survive now that the colon belongs to the model: {sent_body}"
    );
    assert!(
        !sent_body.contains(r#""model":"g""#),
        "the paid model must not be substituted for the free one: {sent_body}"
    );
}

// ---------------------------------------------------------------------------
// Group 1 (provider-side) scenario tests — the CORRECT behaviour.
// ---------------------------------------------------------------------------

/// P-34…P-41 / P-78…P-79: a provider can answer 200 OK while serving nothing —
/// GitHub Models answers a plain-text `OK` on every route, and twenty families
/// answer a keyless catalog 200. `carries_completion` is the check that tells a
/// real answer from an empty one; the rotation uses it to bench a pair that
/// serves nothing instead of relaying a 200 the client cannot parse.
#[test]
fn a_200_that_serves_nothing_carries_no_completion() {
    // An empty or whitespace-only body serves nothing.
    assert!(!carries_completion(b""));
    assert!(!carries_completion(b"   \n\t "));
    // A plain-text `OK` (the GitHub Models shape) is not a completion: it is
    // neither a JSON object nor an SSE frame.
    assert!(!carries_completion(b"OK"));
    assert!(!carries_completion(b"OK\n"));
    // A JSON object IS a completion the bridge relays, even one with no choices:
    // it is the provider's own answer about a model it serves.
    assert!(carries_completion(b"{}"));
    assert!(carries_completion(
        br#"{"choices":[{"message":{"content":"hi"}}]}"#
    ));
    // An SSE frame carries a completion.
    assert!(carries_completion(br#"data: {"choices":[]}"#));
    assert!(carries_completion(b"event: message"));
    assert!(carries_completion(b"id: 1"));
}

/// P-11…P-18: AI21 publishes no error documentation, and its MISSING credential
/// arrives as a 400 (its WRONG key arrives as a 401). The bare status table files
/// a 400 as the caller's, so `limit_scope_with_body` reads the body to tell a
/// rejected credential from a malformed request. Novita answers 403 for both
/// missing and bad; ZenMux answers 403 with no credential at all.
#[test]
fn ai21_missing_credential_is_a_400_and_a_malformed_400_benches_nothing() {
    // AI21's missing-credential 400: the body names the credential, so it is an
    // ACCOUNT-wide auth failure.
    let ai21_missing =
        b"{\"error\":{\"code\":\"invalid_api_key\",\"message\":\"missing API key\"}}";
    assert_eq!(
        limit_scope_with_body(400, ai21_missing),
        LimitScope::Account,
        "AI21's missing credential (a 400) benches the account"
    );
    // AI21's wrong-key 401, and the 403 families: the status alone decides.
    assert_eq!(limit_scope(401), LimitScope::Account);
    assert_eq!(limit_scope(403), LimitScope::Account);
    // The negative control: a genuinely malformed 400 (no credential language)
    // benches NOTHING — it is the caller's to fix.
    let malformed =
        b"{\"error\":{\"code\":\"invalid_request_error\",\"message\":\"messages: required\"}}";
    assert_eq!(
        limit_scope_with_body(400, malformed),
        LimitScope::None,
        "a malformed 400 benches nothing"
    );
}

/// P-19…P-33 / P-120: 529 (platform overload) and 429 (account throttle) are both
/// per-model faults: they bench the (account, model) PAIR, never the account (§4).
/// The bench DURATION differs: a provider's own trouble (a busy queue:
/// 500/502/503/504, and — per D-018's IONOS evidence — the platform-overload
/// 529) stands down for the short interval, while a real limit (429) waits out
/// the configured cooldown. IONOS documents `server_overloaded` as "Capacity is
/// currently exhausted across the entire service… Unlike a `429` response, a
/// `529` response does not mean your contract has exceeded its quota" —
/// "exactly the case the bridge's short overload stand-down is for"
/// (`rust/docs/providers/IONOS/status-codes.md`), and ANTHROPIC's 529 is "the
/// benchmarkable overload signal for this provider". OVH's 529 is
/// NOT ESTABLISHED (P-120) — the registry ships a hole — but any 529 the bridge
/// does see is scoped to the pair, which is the safe read.
#[test]
fn p19_529_and_429_bench_the_pair_but_only_a_provider_trouble_stands_down_short() {
    assert_eq!(limit_scope(429), LimitScope::Model);
    assert_eq!(limit_scope(529), LimitScope::Model);
    // Provider trouble stands down short...
    assert!(is_provider_trouble(500));
    assert!(is_provider_trouble(502));
    assert!(is_provider_trouble(503));
    assert!(is_provider_trouble(504));
    // ...and 529 IS provider trouble: platform capacity, not the account's
    // quota (D-018's IONOS row; the pin moved with the code on purpose).
    assert!(is_provider_trouble(529));
    // 429 remains a limit, not a busy queue: it waits the cooldown.
    assert!(!is_provider_trouble(429));
}

/// P-01…P-10: 402 is payment required — every provider that uses it means
/// something the account cannot get past (Venice: missing credentials as an x402
/// challenge; the rest: insufficient balance; DMXAPI: a token/group quota 403).
/// It benches the WHOLE account (not one pair), and the rotation continues to the
/// next account. End-to-end through the real rotation.
#[test]
fn a_402_payment_required_benches_the_whole_account_and_the_rotation_continues() {
    let first = Loopback::status(
        402,
        r#"{"error":{"message":"Insufficient credits","type":"insufficient_credits"}}"#,
    );
    let second =
        Loopback::json(r#"{"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}]}"#);
    let server = server_with(vec![
        account("nvidia1", "nvidia", first.url()),
        account("nvidia2", "nvidia", second.url()),
    ]);
    server.set_catalog(vec![entry("nvidia/m", "m", true)]);
    let response = server.route(&chat("nvidia/m"));
    assert_eq!(
        response.status, 200,
        "the rotation serves from the second account"
    );
    // The 402 account is benched WHOLE: not just for nvidia/m, but for every
    // model — that is what separates a 402 (Account scope) from a 429 (Model
    // scope, which benches the pair only).
    assert!(server.account_cooling("nvidia1", "nvidia/m"));
    assert!(
        server.account_cooling("nvidia1", "nvidia/a-different-model"),
        "a 402 benches the whole account, so every model on it is out of rotation"
    );
    assert!(!server.account_cooling("nvidia2", "nvidia/m"));
}
// ---------------------------------------------------------------------------
// D-018 / D-019 fixes: the classification layer (src/verdict.rs). One test per
// corpus shape the design's verification list names.
// ---------------------------------------------------------------------------

/// DEFECT 1 — OpenRouter's transient 402 is not an account-wide hard block.
///
/// `rust/docs/providers/OPENROUTER/status-codes.md` splits the same 402 by
/// `error.metadata.limit_source`: `openrouter_in_flight_budget` is TRANSIENT
/// OVERLOAD, "carries Retry-After", "wait for Retry-After and retry". The bare
/// table — `is_auth_failure`'s `401..=403` arm — filed every 402 account-wide,
/// so one busy in-flight-budget request darkened the whole family for the full
/// cooldown. The corpus's own words: "a 402 without the header is not a
/// wait-and-retry case" — which is the DEFAULT, and the split is the row's.
#[test]
fn openrouters_in_flight_budget_402_benches_the_pair_and_honours_retry_after() {
    use crate::upstream::LimitScope;
    use crate::verdict::{Clearer, Observation, Provenance, classify};

    let body = br#"{"error":{"message":"This request would exceed your available credits given your current in-flight requests","metadata":{"limit_source":"openrouter_in_flight_budget"}}}"#;
    let headers = vec![("Retry-After".to_string(), "7".to_string())];
    let observation = Observation {
        family: "openrouter",
        status: 402,
        headers: &headers,
        body,
        route: "/chat/completions",
    };
    let verdict = classify(&observation, crate::verdict::shipped_family_rules());
    assert_eq!(
        verdict.scope,
        LimitScope::Model,
        "the in-flight budget is this PAIR's condition, not the account's"
    );
    assert_eq!(
        verdict.clearer,
        Clearer::Time,
        "time clears it: the corpus says wait for the Retry-After and retry"
    );
    assert_eq!(verdict.reason.as_deref(), Some("in_flight_budget"));
    assert!(
        verdict.action.is_none() && verdict.destination.is_none(),
        "a Time-clear verdict carries no operator action"
    );
    assert_eq!(verdict.provenance, Provenance::Provider);

    // End to end through the real rotation: the transient 402 benches the PAIR
    // only, so the account's other models stay routable.
    let transient = Loopback::status(
        402,
        r#"{"error":{"message":"in-flight budget","metadata":{"limit_source":"openrouter_in_flight_budget"}}}"#,
    );
    let s = server_with(vec![account("or1", "openrouter", transient.url())]);
    s.set_catalog(vec![entry("openrouter/m", "m", true)]);
    let response = s.route(&chat("openrouter/m"));
    assert_eq!(
        response.status, 402,
        "the provider's own answer relays untouched (rule 17)"
    );
    assert_eq!(
        response
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("retry-after"))
            .map(|(_, value)| value.clone()),
        None,
        "the loopback sent no Retry-After, so none is invented"
    );
    assert!(
        s.account_cooling("or1", "openrouter/m"),
        "the pair stands down"
    );

    // A 402 with no limit_source and no Retry-After is the documented
    // hard-block case: the operator must act.
    let credits = Loopback::status(402, r#"{"error":{"message":"insufficient credits"}}"#);
    let s = server_with(vec![account("or2", "openrouter", credits.url())]);
    s.set_catalog(vec![entry("openrouter/m", "m", true)]);
    let response = s.route(&chat("openrouter/m"));
    assert_eq!(response.status, 503, "a hard block is not a relayed 402");
    let body = String::from_utf8_lossy(&response.body).to_string();
    assert!(body.contains("hard-blocked"), "{body}");
    assert!(
        body.contains("top up the account"),
        "the answer names the operator's action: {body}"
    );
    assert!(
        !response
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("retry-after")),
        "a hard block carries no Retry-After: there is nothing to wait for"
    );
}

/// DEFECT 1's companion — Anthropic's spend-cap 429.
///
/// `rust/docs/providers/ANTHROPIC/status-codes.md`: a 429 carrying
/// `error.details.error_code` `enforced_spend_limit_reached` with **no**
/// `retry-after` is "the one 429 that is not overload", retries "fail until
/// access resumes at 00:00 UTC on the first day of the next month", and the
/// corpus says plainly: "Do not bench the route." The old code benched the pair
/// for 30 s and offered it again, forever, while the agent's session burned.
#[test]
fn anthropics_spend_cap_429_is_a_hard_block_not_a_bench_and_retry_cycle() {
    let capped = Loopback::status(
        429,
        r#"{"error":{"type":"rate_limit_error","details":{"error_code":"enforced_spend_limit_reached"},"message":"your organization has reached its monthly spend limit"}}"#,
    );
    let s = server_with(vec![account("an1", "anthropic", capped.url())]);
    s.set_catalog(vec![entry("anthropic/m", "m", true)]);
    let response = s.route(&chat("anthropic/m"));
    assert_eq!(response.status, 503);
    let body = String::from_utf8_lossy(&response.body).to_string();
    assert!(body.contains("hard-blocked"), "{body}");
    assert!(
        body.contains("raise or remove the spend limit"),
        "the operator's exact action travels: {body}"
    );
    assert!(body.contains("00:00 UTC"), "and when it clears: {body}");
    assert!(
        !response
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("retry-after")),
        "no Retry-After on a hard block"
    );
    // The account is out of rotation until it is proven clear — not for 30 s.
    assert!(s.account_cooling("an1", "anthropic/m"));
    assert!(
        s.account_cooling("an1", "anthropic/another-model"),
        "a spend cap is an account condition"
    );
    // And the rotation records it for the operator surface.
    let blocked = s.blocked_records();
    assert_eq!(blocked.len(), 1, "{blocked:?}");
    assert_eq!(blocked[0].reason, "spend_cap_reached");
    assert_eq!(blocked[0].clearer, crate::verdict::Clearer::Operator);
    assert!(blocked[0].action.is_some());
}

/// DEFECT 5 — `ForwardError::Limited` was unreachable: the `limited` flag was
/// set only in the arm that stored the provider's answer in `last`, and the
/// relay branch returned first. An account-wide limit the PROVIDER timed (HMS's
/// `daily_quota_exceeded`, `Retry-After: 30512`) is the designed case: the
/// bridge answers its own 429 carrying the provider's own hint, instead of a
/// raw relayed 429 a client hammers on a 30-second timer.
#[test]
fn an_account_wide_limit_the_provider_timed_answers_the_bridges_own_429() {
    let spent = retry_after_upstream(
        429,
        r#"{"error":{"message":"You have used today's 100,000,000 tokens","code":"daily_quota_exceeded","retry_after_s":30512}}"#,
        30512,
    );
    let s = server_with(vec![account("hms1", "hms", spent.url())]);
    s.set_catalog(vec![entry("hms/m", "m", true)]);
    let response = s.route(&chat("hms/m"));
    assert_eq!(response.status, 429);
    let body = String::from_utf8_lossy(&response.body).to_string();
    assert!(
        body.contains("daily_quota_exceeded"),
        "the answer names the condition: {body}"
    );
    assert!(s.account_cooling("hms1", "hms/m"));
    // The provider's own hint, on the wire as well as in the message: a
    // 30-second bench against an 8.5-hour window is a thousand wasted calls.
    let after = response
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("retry-after"))
        .map(|(_, value)| value.as_str());
    assert_eq!(after, Some("30512"), "the provider's window is honoured");
}

/// DEFECT 7 (the audit's sharpest) — a 200 carrying an error must not count as
/// the success that clears the bench.
///
/// `carries_completion` accepts any JSON object, and `handle_chat` called
/// `note_success` for every 2xx, so a provider answering `200 {"error": …}`
/// was relayed AND recorded as healthy: a degraded account was never benched by
/// its own error-shaped successes. OPENROUTER/status-codes.md states the rule:
/// "Check the body for an `error` field even on a 200, rather than relying on
/// the status alone."
#[test]
fn a_200_carrying_an_error_is_relayed_but_never_counted_as_a_success() {
    let degraded = Loopback::status(
        200,
        r#"{"error":{"message":"upstream provider failed","code":502}}"#,
    );
    let s = server_with(vec![account("nvidia1", "nvidia", degraded.url())]);
    s.set_catalog(vec![entry("nvidia/m", "m", true)]);
    let response = s.route(&chat("nvidia/m"));
    // The provider's own bytes still reach the client (rule 17).
    assert_eq!(response.status, 200);
    assert!(
        String::from_utf8_lossy(&response.body).contains("upstream provider failed"),
        "{}",
        String::from_utf8_lossy(&response.body)
    );
    // But the pair stands down, and the record says why.
    assert!(
        s.account_cooling("nvidia1", "nvidia/m"),
        "a degraded 200 must never clear the protecting bench"
    );
    let records = s.provider_records();
    let degraded_record = records
        .iter()
        .find(|record| record.kind == crate::verdict::RecordKind::Degraded200)
        .expect("the degraded 200 is recorded");
    assert_eq!(degraded_record.reason, "error_in_200_body");
    assert_eq!(degraded_record.status, 200);
    assert_eq!(degraded_record.clearer, crate::verdict::Clearer::Time);

    // And the health signal is restored in the other direction: the bench a
    // degraded 200 writes is an ordinary bench, so a genuine success lifts it
    // and an account that recovers rotates again. (Through the rotation the
    // bench is a cooldown the request itself must wait out, so the lift is
    // asserted at the note layer where it lives.)
    let s2 = server_with(vec![account("nvidia1", "nvidia", "http://127.0.0.1:1")]);
    s2.set_catalog(vec![entry("nvidia/m", "m", true)]);
    s2.note_failure("nvidia1", "nvidia/m");
    assert!(
        s2.account_cooling("nvidia1", "nvidia/m"),
        "the bench a degraded 200 is an ordinary bench"
    );
    s2.note_success("nvidia1", "nvidia/m");
    assert!(
        !s2.account_cooling("nvidia1", "nvidia/m"),
        "a real success lifts it"
    );
}

/// STABILITY's 403 is a moderation verdict on the CONTENT, not a limit on the
/// key — the second false verdict `is_auth_failure`'s bare `401..=403` arm
/// produced. STABILITY/status-codes.md: "The request was flagged by content
/// moderation… PERMANENT REJECTION of the content, not a limit… not the 429
/// rate-limit path." The old code benched the account and told the client
/// "provider limit until X" — a false cause (rule 43).
#[test]
fn a_moderation_403_benches_nothing_and_is_the_callers_to_clear() {
    use crate::verdict::{Clearer, Observation, classify};
    let body = br#"{"message":"The request was flagged by content moderation."}"#;
    let observation = Observation {
        family: "stability",
        status: 403,
        headers: &[],
        body,
        route: "/chat/completions",
    };
    let verdict = classify(&observation, crate::verdict::shipped_family_rules());
    assert_eq!(verdict.clearer, Clearer::Caller);
    assert_eq!(verdict.reason.as_deref(), Some("content_moderated"));
    assert_eq!(verdict.scope, crate::upstream::LimitScope::None);

    // End to end: the refusal relays, the account is NOT benched.
    let flagged = Loopback::status(
        403,
        r#"{"message":"The request was flagged by content moderation."}"#,
    );
    let s = server_with(vec![account("st1", "stability", flagged.url())]);
    s.set_catalog(vec![entry("stability/m", "m", true)]);
    let response = s.route(&chat("stability/m"));
    assert_eq!(response.status, 403, "the provider's own words relay");
    assert!(
        !s.account_cooling("st1", "stability/m"),
        "never bench an account for a condition the caller would clear"
    );
}

/// Provenance: an answer that came from the EDGE is not the provider's.
///
/// ANTHROPIC/status-codes.md: "On the first-party API, Cloudflare returns the
/// 413 before the request reaches the API servers." A `cf-ray` or
/// `server: cloudflare` signature is the tunnel answering, so the record says
/// `edge` and the account is never punished for it.
#[test]
fn an_edge_answer_is_recorded_as_the_edges_and_benches_nothing() {
    use crate::verdict::{Observation, Provenance, classify};
    let body = br#"{"error":{"type":"request_too_large","message":"request too large"}}"#;
    let headers = vec![
        ("cf-ray".to_string(), "8c1f2-AMS".to_string()),
        ("server".to_string(), "cloudflare".to_string()),
    ];
    let observation = Observation {
        family: "anthropic",
        status: 413,
        headers: &headers,
        body,
        route: "/chat/completions",
    };
    let verdict = classify(&observation, crate::verdict::shipped_family_rules());
    assert_eq!(verdict.provenance, Provenance::Edge);
    assert_eq!(verdict.scope, crate::upstream::LimitScope::None);
    // The same shape from the provider is the provider's.
    let provider_observation = Observation {
        family: "anthropic",
        status: 413,
        headers: &[],
        body,
        route: "/chat/completions",
    };
    assert_eq!(
        classify(
            &provider_observation,
            crate::verdict::shipped_family_rules()
        )
        .provenance,
        Provenance::Provider
    );
}

/// DEFECT 3 — a stream that fails mid-flight is visible to everything now.
///
/// NANOGPT/status-codes.md: "a stream that fails mid-flight keeps 200 and
/// carries an error frame with `finish_reason: "error"` — If an error happens
/// mid-stream, treat it as a failed request." The relay never rewrites or cuts
/// (rule 17: the bytes are the provider's truth), but the record-only tap in
/// the relay path now LEARNS from the frames, and the pair stands down.
#[test]
fn a_stream_that_fails_mid_flight_relays_intact_and_is_recorded_and_benched() {
    let frames = "data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"\"},\"finish_reason\":\"error\"}],\"error\":{\"message\":\"the upstream cut the stream\"}}\n\ndata: [DONE]\n\n";
    let upstream = Loopback::event_stream(frames);
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind")
        .local_addr()
        .expect("address")
        .port();
    // The chosen port has to be in the CONFIG: `Server::run` binds
    // `config.port`, so a server built with port 0 would listen somewhere the
    // client is not looking.
    let s = Server::new(Config {
        bind: "127.0.0.1".to_string(),
        port,
        auth_token: "tok".to_string(),
        allow_anonymous: false,
        state_dir: String::new(),
        accounts: vec![account("nvidia1", "nvidia", upstream.url())],
        cooldown: Duration::from_secs(120),
        ..Default::default()
    });
    s.set_catalog(vec![entry("nvidia/m", "m", true)]);
    let serving = Arc::new(s);
    let server = Arc::clone(&serving);
    let handle = std::thread::spawn(move || {
        let _ = server.run();
    });
    while !serving.started() {
        std::thread::sleep(Duration::from_millis(10));
    }
    let body = r#"{"model":"nvidia/m","stream":true,"messages":[{"role":"user","content":"hi"}]}"#;
    let mut client = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect");
    let request = format!(
        "POST /v1/chat/completions HTTP/1.1\r\nAuthorization: Bearer tok\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = client.write_all(request.as_bytes());
    let mut relayed = Vec::new();
    let mut block = [0u8; 4096];
    loop {
        match std::io::Read::read(&mut client, &mut block) {
            Ok(0) => break,
            Ok(read) => {
                relayed.extend_from_slice(&block[..read]);
                if relayed.windows(5).any(|window| window == b"0\r\n\r\n") {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let relayed_text = String::from_utf8_lossy(&relayed).to_string();
    // The relay's purity: every frame the provider sent reached the client,
    // including the error frame.
    assert!(
        relayed_text.contains("partial"),
        "the content frame relays: {relayed_text}"
    );
    assert!(
        relayed_text.contains("the upstream cut the stream"),
        "the error frame relays too: {relayed_text}"
    );
    assert!(relayed_text.contains("[DONE]"), "{relayed_text}");
    // The learning: the record carries the failure and the pair stands down.
    let records = serving.provider_records();
    let failure = records
        .iter()
        .find(|record| record.kind == crate::verdict::RecordKind::StreamFailure)
        .expect("the mid-stream failure is recorded");
    assert_eq!(failure.reason, "error_in_200_body");
    assert_eq!(failure.clearer, crate::verdict::Clearer::Time);
    assert!(
        serving.account_cooling("nvidia1", "nvidia/m"),
        "the pair bench follows the row"
    );
    drop(client);
    serving.stop();
    let _ = handle.join();
}

/// A stream that produced NO frame at all is the streamed shape of the
/// silent-200 defence: the provider answered 200 and streamed nothing.
#[test]
fn a_stream_with_no_frame_reports_that_it_carried_none() {
    use crate::verdict::{StreamOutcome, StreamTap};
    use std::io::Cursor;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(None));
    let sink = std::sync::Arc::clone(&seen);
    {
        // A comment line and an id line are not data frames: the SSE reader the
        // relay uses reads `data:` payloads, so a stream of these carried none.
        let mut tap = StreamTap::new(
            Cursor::new(b"event: ping\nid: 1\n\n".to_vec()),
            move |outcome| *sink.lock().expect("lock") = Some(*outcome),
            // A real event stream: the frameless verdict describes it.
            true,
        );
        let mut sink_bytes = Vec::new();
        std::io::Read::read_to_end(&mut tap, &mut sink_bytes).expect("read");
    }
    assert_eq!(
        *seen.lock().expect("lock"),
        Some(StreamOutcome::NoFrames),
        "a stream with no data frame is reported, exactly once"
    );
}

/// REAL-WORLD-CHAT D2 — the frameless-body verdict is a STREAMING defence:
/// it only describes a response that IS an event stream. A buffered JSON
/// completion relayed through the streaming branch — a provider that falls
/// back to JSON for a `stream:true` request — carries no `data:` frames by
/// nature and must read as Healthy, never NoFrames: benching the pair for it
/// would stand down an account that answered perfectly well.
#[test]
fn a_buffered_body_through_the_streaming_branch_is_not_a_frameless_stream() {
    use crate::verdict::{StreamOutcome, StreamTap};
    use std::io::Cursor;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(None));
    let sink = std::sync::Arc::clone(&seen);
    {
        let completion = br#"{"id":"c1","object":"chat.completion","choices":[{"finish_reason":"stop"}]}"#;
        let mut tap = StreamTap::new(
            Cursor::new(completion.to_vec()),
            move |outcome| *sink.lock().expect("lock") = Some(*outcome),
            // Not an event stream: the fallback shape.
            false,
        );
        let mut sink_bytes = Vec::new();
        std::io::Read::read_to_end(&mut tap, &mut sink_bytes).expect("read");
    }
    assert_eq!(
        *seen.lock().expect("lock"),
        Some(StreamOutcome::Healthy),
        "a buffered completion is a fallback, not a frameless stream"
    );
}

/// REAL-WORLD-CHAT D2 end to end: a provider that falls back to a buffered
/// JSON completion for a `stream:true` request serves the turn, and the pair
/// does NOT stand down. Before the fix the streaming branch's tap reported
/// NoFrames for the frameless body and benched the pair for `overload_bench`
/// immediately after note_success had cleared it — a family whose provider
/// systematically falls back was driven into a permanent stand-down loop.
#[test]
fn a_buffered_completion_to_a_stream_request_never_benches_the_pair() {
    let completion = r#"{"id":"c1","object":"chat.completion","model":"m","choices":[{"index":0,"message":{"role":"assistant","content":"hi"},"finish_reason":"stop"}]}"#;
    let upstream = Loopback::json(completion);
    let s = server_with(vec![account("nvidia1", "nvidia", upstream.url())]);
    s.set_catalog(vec![entry("nvidia/m", "m", true)]);
    let mut request = chat("nvidia/m");
    request.body = br#"{"model":"nvidia/m","stream":true,"messages":[{"role":"user","content":"hi"}]}"#
        .to_vec();
    let response = s.route(&request);
    assert_eq!(response.status, 200);
    // The streaming branch relays it: the bytes are the provider's completion,
    // untouched (rule 17).
    let mut reader = response.stream.expect("the streaming branch relays").0;
    let mut relayed = Vec::new();
    reader.read_to_end(&mut relayed).expect("read the relayed bytes");
    assert_eq!(String::from_utf8_lossy(&relayed), completion);
    // The learning: no frameless-stream record was written…
    assert!(
        !s.provider_records()
            .iter()
            .any(|record| record.kind == crate::verdict::RecordKind::StreamFailure),
        "a buffered completion is not a frameless stream: {:?}",
        s.provider_records()
    );
    // …and the pair is still serving: the success that cleared the bench was
    // never re-benched by the fallback.
    assert!(
        !s.account_cooling("nvidia1", "nvidia/m"),
        "the pair must not stand down for a fallback completion (REAL-WORLD-CHAT D2)"
    );
}

/// REAL-WORLD-CHAT D3 — every bridge-owned error on the chat surface is the
/// OpenAI error object: `error` carries `message`, `type` and `code` instead
/// of being a bare string, so clients that read `error.type` / `error.code`
/// get the schema the wire promises, and the failure's computed type and code
/// are no longer discarded.
#[test]
fn bridge_owned_errors_carry_the_openai_error_object() {
    let s = server_with(vec![]);
    s.set_catalog(vec![entry("nvidia/m", "m", true)]);

    // 404 unknown model: the failure's own type and code, and the route list.
    let response = s.route(&chat("nvidia/does-not-exist"));
    assert_eq!(response.status, 404);
    let body = String::from_utf8_lossy(&response.body).to_string();
    assert!(
        body.contains(r#""error":{"message":"#),
        "error is an object, not a string: {body}"
    );
    assert!(body.contains(r#""type":"invalid_request_error""#), "{body}");
    assert!(body.contains(r#""code":"model_not_found""#), "{body}");
    assert!(body.contains("\"routes\":"), "{body}");

    // 400 invalid body: the same object shape.
    let mut invalid = chat("nvidia/m");
    invalid.body = b"not json at all".to_vec();
    let response = s.route(&invalid);
    assert_eq!(response.status, 400);
    let body = String::from_utf8_lossy(&response.body).to_string();
    assert!(body.contains(r#""type":"invalid_request_error""#), "{body}");
    assert!(body.contains(r#""code":"invalid_request""#), "{body}");

    // 503 no account can serve the model: server_error / service_unavailable.
    let benched = server_with(vec![account("nvidia1", "nvidia", "http://127.0.0.1:1")]);
    benched.set_catalog(vec![entry("nvidia/m", "m", true)]);
    benched.note_failure("nvidia1", "nvidia/m");
    let response = benched.route(&chat("nvidia/m"));
    assert_eq!(response.status, 503);
    let body = String::from_utf8_lossy(&response.body).to_string();
    assert!(body.contains(r#""type":"server_error""#), "{body}");
    assert!(body.contains(r#""code":"service_unavailable""#), "{body}");
}

/// REAL-WORLD-CHAT D1 — the client's `Accept-Encoding` does not travel
/// upstream: the bridge's transport (ureq, gzip feature only) decodes gzip
/// alone, so advertising the client's codings — `gzip, deflate, br`, often
/// `zstd` — would invite the provider to compress a valid completion in
/// something the bridge discards as a silent 200 and benches the pair for.
/// The upstream request may only carry what the transport decodes.
#[test]
fn the_clients_accept_encoding_is_not_forwarded_upstream() {
    let completion = r#"{"choices":[{"message":{"content":"hi"},"finish_reason":"stop"}]}"#;
    let upstream = Loopback::json(completion);
    let s = server_with(vec![account("nvidia1", "nvidia", upstream.url())]);
    s.set_catalog(vec![entry("nvidia/m", "m", true)]);
    let mut request = chat("nvidia/m");
    request.headers.push((
        "Accept-Encoding".to_string(),
        "gzip, deflate, br, zstd".to_string(),
    ));
    let response = s.route(&request);
    assert_eq!(response.status, 200);
    let sent = upstream.captured();
    let advertised = sent.header("accept-encoding");
    assert!(
        advertised.is_none_or(|value| value == "gzip"),
        "only what the transport decodes may be advertised upstream: {advertised:?}"
    );
}

/// REAL-WORLD-CHAT D4 end to end: the seed a deterministic-sampling client
/// sent reaches the provider as the exact integer, not an f64 rounding of
/// it, and the model field is still rewritten to the provider id.
#[test]
fn a_large_seed_reaches_the_provider_verbatim() {
    let completion = r#"{"choices":[{"message":{"content":"hi"},"finish_reason":"stop"}]}"#;
    let upstream = Loopback::json(completion);
    let s = server_with(vec![account("nvidia1", "nvidia", upstream.url())]);
    s.set_catalog(vec![entry("nvidia/m", "m", true)]);
    let mut request = chat("nvidia/m");
    request.body = br#"{"model":"nvidia/m","messages":[{"role":"user","content":"hi"}],"seed":9007199254740993}"#
        .to_vec();
    let response = s.route(&request);
    assert_eq!(response.status, 200);
    let sent = upstream.captured();
    let body = String::from_utf8_lossy(&sent.body).to_string();
    assert!(
        body.contains(r#""seed":9007199254740993"#),
        "the seed must reach the provider exactly: {body}"
    );
    assert!(
        body.contains(r#""model":"m""#),
        "the model is rewritten to the provider id: {body}"
    );
}

/// DEFECT 6 — `parse_http_date` overflows on a pre-1970 date: it cast a
/// negative `i64` day count `as u64` and multiplied by 86,400, which panics a
/// debug build and relays a garbage wait in a release one. A malformed or
/// hostile `Retry-After` date reaches it from the wire.
#[test]
fn a_pre_1970_retry_after_date_is_no_hint_at_all() {
    // On the wire form first: a date in the past is no hint (a debug build
    // panics on the old arithmetic before this returns).
    assert_eq!(
        retry_after_from(&[(
            "Retry-After".to_string(),
            "Mon, 01 Jan 1960 00:00:00 GMT".to_string()
        )]),
        Duration::ZERO,
        "a pre-epoch date reads as no hint rather than as a wrapped wait"
    );
    // A date absurdly far in the future is refused too: the multiply that used
    // to overflow is bounded now.
    assert_eq!(
        retry_after_from(&[(
            "Retry-After".to_string(),
            "Fri, 01 Jan 99999 00:00:00 GMT".to_string()
        )]),
        Duration::ZERO
    );
    // The epoch itself is the boundary that used to wrap: zero, not a wait.
    assert_eq!(
        crate::upstream::parse_http_date("Thu, 01 Jan 1970 00:00:00 GMT"),
        Some(0)
    );
}

/// DEFECT 4 — the role refusal names the role the bridge accepts.
///
/// `invalid_conversation` accepts `developer` and then said a bad role "is not
/// one of system, user, assistant, tool" — omitting the one it accepts. Rule
/// 43: every error message names the real cause.
#[test]
fn an_unknown_role_names_every_role_the_bridge_accepts() {
    use crate::server::invalid_conversation;
    let payload = crate::catalog::parse_json_value(
        br#"{"messages":[{"role":"system","content":"hi"},{"role":"wizard","content":"hi"}]}"#,
    )
    .expect("json");
    let reason = invalid_conversation(&payload).expect("the bad role is refused");
    assert!(
        reason.contains("developer"),
        "the accepted role must be named: {reason}"
    );
    assert!(
        reason.contains("wizard"),
        "and so must the bad one: {reason}"
    );
    // The role the message used to omit is still ACCEPTED.
    let developer =
        crate::catalog::parse_json_value(br#"{"messages":[{"role":"developer","content":"hi"}]}"#)
            .expect("json");
    assert_eq!(invalid_conversation(&developer), None);
}

// ---------------------------------------------------------------------------
// The D-018 / D-019 transcription rows, end to end: one hermetic scenario per
// hard-block family (rule 26 — the loopback answers the corpus's verbatim
// body), plus the negative controls and the reachability checks for the
// envelope the rows now make reachable in more cases.
// ---------------------------------------------------------------------------

/// OPENAI's billing 429 is a hard block: the client is told the condition and
/// the corpus's fix, the account does not re-enter on a 30 s timer, and the
/// block is recorded for the operator surface.
#[test]
fn openais_credit_exhausted_429_hard_blocks_and_names_the_fix() {
    let capped = Loopback::status(
        429,
        r#"{"error":{"code":"credit_balance_exhausted","message":"Your organization has no prepaid credits remaining."}}"#,
    );
    let s = server_with(vec![account("oa1", "openai", capped.url())]);
    s.set_catalog(vec![entry("openai/m", "m", true)]);
    let response = s.route(&chat("openai/m"));
    assert_eq!(response.status, 503, "a hard block is not a relayed 429");
    let body = String::from_utf8_lossy(&response.body).to_string();
    assert!(body.contains("hard-blocked"), "{body}");
    assert!(
        body.contains("credit_balance_exhausted"),
        "the answer names the condition: {body}"
    );
    assert!(
        body.contains("credits"),
        "the operator's action travels: {body}"
    );
    assert!(
        !response
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("retry-after")),
        "a hard block carries no Retry-After: there is nothing to wait for"
    );
    assert!(s.account_cooling("oa1", "openai/m"));
    assert!(
        s.account_cooling("oa1", "openai/another-model"),
        "a billing block is an account condition"
    );
    let blocked = s.blocked_records();
    assert_eq!(blocked.len(), 1, "{blocked:?}");
    assert_eq!(blocked[0].reason, "credit_balance_exhausted");
    assert_eq!(blocked[0].clearer, crate::verdict::Clearer::Operator);
    assert!(blocked[0].action.is_some() && blocked[0].destination.is_some());
}

/// ZHIPU's `1314`: the enterprise plan has lapsed — "Contact the enterprise
/// administrator" — a PERMANENT, account-scope block the bare 429 table files
/// as a retryable rate limit.
#[test]
fn zhipus_enterprise_plan_429_hard_blocks_with_the_corpus_action() {
    let lapsed = Loopback::status(
        429,
        r#"{"error":{"code":"1314","message":"您的企业套餐已失效，请联系企业管理员。"}}"#,
    );
    let s = server_with(vec![account("zp1", "zhipu", lapsed.url())]);
    s.set_catalog(vec![entry("zhipu/m", "m", true)]);
    let response = s.route(&chat("zhipu/m"));
    assert_eq!(response.status, 503);
    let body = String::from_utf8_lossy(&response.body).to_string();
    assert!(body.contains("hard-blocked"), "{body}");
    assert!(
        body.contains("enterprise administrator"),
        "the corpus's exact action travels: {body}"
    );
    let blocked = s.blocked_records();
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked[0].reason, "enterprise_plan_expired");
}

/// KIMICODING's split, end to end: the quota class hard-blocks ("retrying is
/// pointless"), while the transient class still benches the pair and relays —
/// the negative control that proves the split, not a blanket block.
#[test]
fn kimicoding_quota_429_hard_blocks_while_the_transient_class_still_retries() {
    let quota = Loopback::status(
        429,
        r#"{"error":{"message":"You've reached your 5-hour usage limit. Your quota will reset when the current 5-hour window ends."}}"#,
    );
    let s = server_with(vec![account("km1", "kimicoding", quota.url())]);
    s.set_catalog(vec![entry("kimicoding/m", "m", true)]);
    let response = s.route(&chat("kimicoding/m"));
    assert_eq!(response.status, 503);
    let body = String::from_utf8_lossy(&response.body).to_string();
    assert!(body.contains("hard-blocked"), "{body}");
    assert!(body.contains("5-hour"), "{body}");
    assert_eq!(s.blocked_records().len(), 1);

    // The transient class: relayed, pair benched, NOT a hard block.
    let busy = Loopback::status(
        429,
        r#"{"error":{"message":"The engine is currently overloaded, please try again later"}}"#,
    );
    let s2 = server_with(vec![account("km2", "kimicoding", busy.url())]);
    s2.set_catalog(vec![entry("kimicoding/m", "m", true)]);
    let response = s2.route(&chat("kimicoding/m"));
    assert_eq!(response.status, 429, "the transient 429 relays untouched");
    assert!(s2.account_cooling("km2", "kimicoding/m"));
    assert!(
        s2.blocked_records().is_empty(),
        "a transient overload is never a hard block"
    );
}

/// The new `ForwardError::Limited` reachability: a Time-clear ACCOUNT-scope
/// limit on the only account (Qianfan's Coding Plan hour window) is answered
/// with the bridge's own 429 naming the condition — the designed envelope the
/// relay branch used to swallow. Before the rows, every 429 scoped to the pair
/// and this path was unreachable for a 429.
#[test]
fn qianfan_coding_plan_quota_answers_the_bridges_own_429() {
    let spent = Loopback::status(
        429,
        r#"{"error":{"code":"coding_plan_hour_quota_exceeded","message":"Coding Plan hour quota has been exceeded","type":"quota_exceeded"}}"#,
    );
    let s = server_with(vec![account("qf1", "qianfan", spent.url())]);
    s.set_catalog(vec![entry("qianfan/m", "m", true)]);
    let response = s.route(&chat("qianfan/m"));
    assert_eq!(response.status, 429);
    let body = String::from_utf8_lossy(&response.body).to_string();
    assert!(
        body.contains("coding_plan_hour_quota"),
        "the bridge's envelope names the condition: {body}"
    );
    assert!(
        body.contains("\"omega_kind\":\"limit\""),
        "and the machine-readable kind: {body}"
    );
    assert!(s.account_cooling("qf1", "qianfan/m"));
}

/// CLOUDFLAREGATEWAY's 2018 is "gateway-scope, not model-scope — the limit is
/// shared across all gateways in the account": the bench covers every model on
/// the account, which is the under-scoping fix D-018 named.
#[test]
fn cloudflaregateways_shared_2018_limit_benches_the_whole_account() {
    let limited = Loopback::status(
        429,
        r#"{"error":{"message":"Unified billing rate limit exceeded for this gateway. Please reduce request rate or use BYOK."}}"#,
    );
    let s = server_with(vec![account("cf1", "cloudflaregateway", limited.url())]);
    s.set_catalog(vec![entry("cloudflaregateway/m", "m", true)]);
    let response = s.route(&chat("cloudflaregateway/m"));
    assert_eq!(
        response.status, 429,
        "the account-wide limit is the bridge's answer"
    );
    assert!(s.account_cooling("cf1", "cloudflaregateway/m"));
    assert!(
        s.account_cooling("cf1", "cloudflaregateway/a-different-model"),
        "the shared limit bites every model on the account"
    );
}

/// HELICONEGATEWAY's 429 is "Insufficient credits / No Helicone credits, no
/// BYOK" — a billing failure wearing a rate-limit status: the client is told
/// the condition and where to act, and the account is not offered a 30 s
/// retry cycle it cannot win.
#[test]
fn heliconegateways_credits_429_hard_blocks_and_names_the_destination() {
    let credits = Loopback::status(
        429,
        r#"{"error":{"message":"Insufficient credits","type":"request_failed","code":429}}"#,
    );
    let s = server_with(vec![account("hg1", "heliconegateway", credits.url())]);
    s.set_catalog(vec![entry("heliconegateway/m", "m", true)]);
    let response = s.route(&chat("heliconegateway/m"));
    assert_eq!(response.status, 503);
    let body = String::from_utf8_lossy(&response.body).to_string();
    assert!(body.contains("hard-blocked"), "{body}");
    assert!(
        body.contains("/credits"),
        "the corpus's destination travels: {body}"
    );
    assert_eq!(s.blocked_records().len(), 1);
}

/// OPENROUTER's typed 400 spend cap: `error.metadata.error_type`
/// `token_limit_exceeded` is a credit-based cap — an account block the bare
/// table files as the caller's to fix. The reader extension and the row meet
/// here, end to end.
#[test]
fn openrouter_typed_400_spend_cap_hard_blocks() {
    let capped = Loopback::status(
        400,
        r#"{"error":{"message":"A token budget enforced by OpenRouter (e.g. credit-based cap) was exceeded.","metadata":{"error_type":"token_limit_exceeded"}}}"#,
    );
    let s = server_with(vec![account("or3", "openrouter", capped.url())]);
    s.set_catalog(vec![entry("openrouter/m", "m", true)]);
    let response = s.route(&chat("openrouter/m"));
    assert_eq!(response.status, 503, "a spend cap is not a relayed 400");
    let body = String::from_utf8_lossy(&response.body).to_string();
    assert!(body.contains("hard-blocked"), "{body}");
    assert!(
        body.contains("token budget"),
        "the operator's action travels: {body}"
    );
    let blocked = s.blocked_records();
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked[0].reason, "token_limit_exceeded");
}

/// DASHSCOPE's activation 400: "The product is not activated… activate the
/// model in the Model Square first" — an OPERATOR action wearing a
/// caller-error's clothes. The pair stands down; the account's other models
/// keep serving.
#[test]
fn dashscope_activation_400_is_an_operator_row_not_a_caller_error() {
    let closed = Loopback::status(
        400,
        r#"{"code":"InvalidParameter","message":"The product is not activated, please confirm that you have activated products and try again after activation."}"#,
    );
    let s = server_with(vec![account("ds1", "dashscope", closed.url())]);
    s.set_catalog(vec![entry("dashscope/m", "m", true)]);
    let response = s.route(&chat("dashscope/m"));
    assert_eq!(response.status, 503);
    let body = String::from_utf8_lossy(&response.body).to_string();
    assert!(body.contains("hard-blocked"), "{body}");
    assert!(
        body.contains("Model Square"),
        "the corpus's action travels verbatim: {body}"
    );
    assert!(s.account_cooling("ds1", "dashscope/m"));
    assert!(
        !s.account_cooling("ds1", "dashscope/another-model"),
        "activation is per model: the rest of the account keeps serving"
    );
    let blocked = s.blocked_records();
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked[0].reason, "model_not_activated");
}

/// D-019's payload-shape rows, end to end: the caller's condition relays
/// untouched, NOTHING is benched (rules 14/41), and the record names the
/// violated constraint — the discovery surface a raw relay never gave.
#[test]
fn a_payload_shape_400_relays_and_benches_nothing() {
    let overflow = Loopback::status(
        400,
        r#"{"code":"context_length_exceeded","message":"request->getInputTokenNum() must be smaller than max_model_seq_len_"}"#,
    );
    let s = server_with(vec![account("ds2", "dashscope", overflow.url())]);
    s.set_catalog(vec![entry("dashscope/m", "m", true)]);
    let response = s.route(&chat("dashscope/m"));
    assert_eq!(response.status, 400, "the provider's own words relay");
    assert!(
        String::from_utf8_lossy(&response.body).contains("max_model_seq_len_"),
        "{}",
        String::from_utf8_lossy(&response.body)
    );
    assert!(
        !s.account_cooling("ds2", "dashscope/m"),
        "never bench an account for a condition the caller would clear"
    );
    let records = s.provider_records();
    let caller = records
        .iter()
        .find(|record| record.kind == crate::verdict::RecordKind::Caller)
        .expect("the payload refusal is recorded");
    assert_eq!(caller.reason, "context_length_exceeded");
    assert_eq!(caller.clearer, crate::verdict::Clearer::Caller);
}
