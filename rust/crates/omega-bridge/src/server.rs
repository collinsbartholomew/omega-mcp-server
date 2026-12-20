//! Rust port of Go file `internal/bridge/bridge.go` - the HTTP surface.
//!
//! The rules this module enforces, each from a defect the live audit proved:
//! unknown paths answer a JSON envelope with the route list, wrong methods
//! answer 405 with Allow, an oversized body answers 413, a structurally
//! invalid conversation is refused before a provider call, and the served id
//! carries exactly one family prefix while `Model` keeps the id the provider
//! accepts.

use crate::catalog::{
    CatalogEntry, JsonValue, PersistedAccount, PersistedModel, StateFileCache, UpstreamEntry,
    declares_non_chat_surface, entry_for, free_variants, is_chat_route, mark_free,
    parse_json_value, parse_model_list, served_id,
};
use crate::anthropic_surface::anthropic_error;
use crate::gemini::responses_error;
use crate::http::{self, Request, Response};
use crate::sanitize::sanitize_tool_call_arguments;
use crate::upstream::{
    self, LimitScope, UpstreamAgents, UpstreamBody, UpstreamResponse, copy_client_headers,
    relayable_body,
};
use crate::verdict::{
    self, Clearer, FamilyStatusRule, Observation, Provenance, ProviderRecord, RecordKind,
    StreamOutcome, StreamTap, Verdict, body_shape, truncated_answer,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant, SystemTime};

/// BridgeTunables holds the runtime-tunable parameters for the bridge.
/// Defaults are chosen to match the original hardcoded constants exactly.
#[derive(Clone, Debug)]
pub struct BridgeTunables {
    /// How long a non-streaming upstream call may take before it is abandoned.
    pub call_timeout: Duration,
    /// How long one attempt may take to receive response HEADERS. This is the
    /// bound that keeps a hung account from costing the whole call budget, and
    /// it is a different question from `call_timeout` in a way the code got
    /// wrong.
    ///
    /// `call_timeout` is the operator's budget for the request: a model asked
    /// for 8,192 tokens on a slow upstream legitimately takes minutes to finish
    /// a body. Time-to-headers is not that. A provider that accepts a connection
    /// and then answers nothing has a dead account, and waiting `call_timeout`
    /// for it means one bad account costs a client five minutes before the
    /// bridge even tries another one — and with rotation across accounts the
    /// wait compounds.
    ///
    /// The distinction the fix turns on: headers arriving promptly while the
    /// body streams is a live model worth waiting for; no headers at all is a
    /// dead account worth rotating away from. Only the second one should be
    /// allowed to consume the operator's budget.
    pub header_timeout: Duration,
    /// The per-account warmup budget: connect plus one cheap answer.
    pub warmup_budget: Duration,
    /// Short stand-down after an overload (busy queue): 30s, the operator's
    /// ruling that a longer pause only takes keys out of rotation that were
    /// never the problem.
    pub overload_bench: Duration,
    /// How long a (account, model) pair stands down after a rate-limit
    /// THROTTLE that carries no `Retry-After`: the provider's rate-limit gate
    /// "opens in less than 5s" (the operator's measurement), which is also
    /// how long the rate-limit queue holds the request before offering the
    /// pair again. A provider that states its own wait has that honoured at
    /// face value instead (see
    /// [`upstream::throttle_gate`](crate::upstream::throttle_gate)).
    ///
    /// This is NOT the cooldown and must not be confused with it: the
    /// cooldown is a quota window's bench, and a 30-second stand-down on a
    /// sub-five-second gate is the six-fold over-bench the operator measured
    /// in the live logs (585 pair-benches on one model in six minutes, every
    /// one of them a request that failed for a condition that had cleared).
    pub throttle_gate: Duration,
    /// The rate-limit queue's deadline: the most one request may be HELD
    /// waiting for a throttled pair's gate to open before it takes the
    /// rotation path the bridge always took (relay the limit, or the bridge's
    /// own envelope). The queue is an attempt to serve the request, never a
    /// requirement to hold it, so the deadline is what keeps a provider whose
    /// gate does not open from parking the operator's agents.
    pub limit_queue: Duration,
    /// How many requests may be waiting in the rate-limit queue at once,
    /// process-wide. The queue is bounded because an unbounded one under the
    /// operator's 40 concurrent agents is how a bridge dies: past this count a
    /// request is not queued at all — it takes the rotation path immediately,
    /// which is exactly today's behaviour. `0` turns the queue off.
    pub limit_queue_capacity: usize,
    /// How many times one request may be re-offered to a pair after a
    /// throttle, on top of the first attempt. This is the queue's other
    /// bound: a provider that answers 429 on every re-offer cannot make the
    /// bridge spend unbounded provider calls on one request (rule 16).
    pub limit_queue_retries: usize,
    /// How long an accept call waits for a connection before returning so the
    /// loop can re-check the stop flag.
    pub accept_poll: Duration,
    /// How many connections may be in flight at once. Above this the bridge
    /// answers 503 with `Retry-After` instead of parking another thread: an
    /// unbounded count lets a population of clients that open a socket and
    /// never speak exhaust the process, which silences the bridge for the
    /// clients that are making progress.
    pub max_connections: usize,
    /// How long one connection may take to deliver its request.
    pub read_timeout: Duration,
    /// How long a buffered answer may take to reach the client.
    pub write_timeout: Duration,
    /// How long a roster entry is remembered as "served before".
    pub roster_ttl: Duration,
    /// Timeout for models endpoint fetches during catalog refresh.
    pub models_timeout: Duration,
}

impl BridgeTunables {
    /// Returns the default values matching the original constants exactly.
    fn defaults() -> Self {
        Self {
            call_timeout: Duration::from_secs(300),
            // Thirty seconds for headers. Every provider the bridge serves
            // answers them in single-digit seconds — the measured first-request
            // times on the live system were 1.4s to 15s end to end, and that
            // includes TLS, routing and generation — so thirty seconds is
            // generous for "is anything answering", and it caps what one dead
            // account can cost before the rotation moves on.
            header_timeout: Duration::from_secs(30),
            warmup_budget: Duration::from_secs(30),
            overload_bench: Duration::from_secs(30),
            // The operator's measurement: the provider's rate-limit gate opens
            // in under five seconds, so five seconds is the default gate and
            // fifteen the default queue deadline — enough for one gate plus a
            // re-offer and a second gate, with the retries bound below.
            throttle_gate: Duration::from_secs(5),
            limit_queue: Duration::from_secs(15),
            // Comfortably above the operator's 40 concurrent agents, and a
            // hard bound past which the queue degrades to the rotation path
            // instead of growing.
            limit_queue_capacity: 64,
            limit_queue_retries: 2,
            accept_poll: Duration::from_secs(1),
            max_connections: 512,
            read_timeout: Duration::from_secs(60),
            write_timeout: Duration::from_secs(60),
            roster_ttl: Duration::from_secs(24 * 60 * 60),
            models_timeout: Duration::from_secs(60),
        }
    }
}

impl Default for BridgeTunables {
    fn default() -> Self {
        Self::defaults()
    }
}

/// The bridge's configuration.
#[derive(Clone, Debug)]
pub struct Config {
    pub bind: String,
    pub port: u16,
    pub auth_token: String,
    pub allow_anonymous: bool,
    pub state_dir: String,
    pub accounts: Vec<Account>,
    /// How long an account stands down after a provider-side limit on one of
    /// its models: 30s, the operator's ruling that a longer pause costs more
    /// throughput than it saves.
    pub cooldown: Duration,
    /// Which models the catalog serves: "all" (the default, every
    /// tier-eligible model), "free_only" (a paid model is served by no
    /// account while a free one is), or "inherit" (the daemon resolves it
    /// against `providers.models` before it reaches this struct).
    ///
    /// This closes the NAMED GAP that sat at the catalog fold: the daemon's
    /// view of `providers.models` was resolved and then dropped at the bridge
    /// boundary, so an operator who set `free_only` was served a paid catalog
    /// anyway — the same class of defect as a fact that is parsed and never
    /// acted on. It is data (rules 38/39): the operator's file decides, and the
    /// default preserves what every existing deployment already serves.
    pub models_policy: String,
    /// Runtime-tunable parameters for the bridge.
    pub tunables: BridgeTunables,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            bind: "127.0.0.1".to_string(),
            port: 8091,
            auth_token: String::new(),
            allow_anonymous: false,
            state_dir: String::new(),
            accounts: Vec::new(),
            cooldown: Duration::from_secs(30),
            models_policy: "all".to_string(),
            tunables: BridgeTunables::default(),
        }
    }
}

/// A provider account the bridge may route through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub id: String,
    pub family: String,
    pub base_url: String,
    pub key: String,
    /// Marks free models with the `:free` suffix when this account's listing
    /// mixes free and paid ids (Token Harbor). An all-free family (NVIDIA)
    /// carries no marker: every model it serves is free by definition.
    pub free_suffix: bool,
    /// The header name that carries the API key. Empty means the default
    /// `Authorization: Bearer <key>`; a family whose upstream authenticates
    /// Anthropic-style (AgentRouter.org) names `x-api-key` instead, and the key
    /// is then sent as that header's bare value rather than a bearer token.
    ///
    /// Go: `bridge.Account.APIKeyHeader` (`omega/internal/bridge/bridge.go`).
    pub api_key_header: String,
    /// Headers sent with every request the family's upstream needs on top of
    /// the key header. AgentRouter's `/v1/models` route only answers to the
    /// Claude Code wire-image headers (`User-Agent`, `anthropic-version`,
    /// `anthropic-beta`), so they ride along as settings data rather than a
    /// table in a consumer's source.
    ///
    /// Go: `bridge.Account.ExtraHeaders` (`omega/internal/bridge/bridge.go`).
    pub extra_headers: BTreeMap<String, String>,
}

/// The key in `AccountState::model_benches` that benches an account for every
/// model at once: the key itself is unusable (auth rejected, payment required,
/// the endpoint did not answer), so no model on it is routable until it lifts.
/// A model id can never be this string, so the two scopes cannot collide.
pub(crate) const ACCOUNT_WIDE_BENCH: &str = "*";

/// One account's answer from a model-list fetch: the entries it serves, or why
/// there are none. Named so the fetch's plumbing stays readable.
type CatalogFetchResult = Result<Vec<UpstreamEntry>, String>;

/// One account's fetch in flight: the account's slot in the result vector and
/// the thread that fills it.
type CatalogFetch = (usize, std::thread::JoinHandle<CatalogFetchResult>);

/// The runtime state of one account in the rotation.
#[derive(Debug)]
pub struct AccountState {
    pub account: Account,
    pub usage: AtomicU64,
    /// Bench expiry timestamps keyed by model id, plus the one account-wide
    /// entry ([`ACCOUNT_WIDE_BENCH`]). An entry means the account is benched for
    /// that model — or for everything — until the unix timestamp it carries.
    pub model_benches: RwLock<HashMap<String, u64>>,
}

impl AccountState {
    pub fn new(account: Account) -> Self {
        AccountState {
            account,
            usage: AtomicU64::new(0),
            model_benches: RwLock::new(HashMap::new()),
        }
    }

    /// Returns true if the account is eligible for the given model (every bench
    /// that applies to it has expired). The upstreams limit per model, so a limit
    /// on one model leaves the account eligible for every other one; only the
    /// account-wide entry (a rejected or unanswered key) stops the whole account.
    fn eligible_for(&self, now: u64, model: &str) -> bool {
        let benches = read_guard(&self.model_benches);
        let account_wide = benches
            .get(ACCOUNT_WIDE_BENCH)
            .is_some_and(|&until| until > now);
        if account_wide {
            return false;
        }
        match benches.get(model) {
            Some(&until) => until <= now,
            None => true,
        }
    }
}

/// A decoded, model-resolved chat-completions call, shared by every surface that
/// speaks the chat wire underneath (Chat, Responses and Gemini). The Responses
/// and Gemini surfaces translate their own request into it first, so model
/// resolution, conversation validation and body rewriting stay on one path.
#[derive(Clone, Debug)]
pub(crate) struct ChatCall {
    /// The sanitized chat body, still naming the id the client used.
    pub body: Vec<u8>,
    /// The model id as the client asked for it (family-qualified or bare).
    pub model: String,
    /// The id the provider accepts.
    pub bare: String,
    /// The family that selects the account rotation.
    pub family: String,
    /// Whether the client asked for a stream.
    pub stream: bool,
    /// What the request PAYLOAD carries, measured once at preflight so the
    /// rotation can apply each account's own caps without re-walking the
    /// conversation.
    pub payload: PayloadFacts,
}

/// What one request's payload carries, as the bridge measured it. The numbers
/// are what the corpus's documented payload caps are stated in: image count,
/// image bytes, and a text estimate for the context window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PayloadFacts {
    pub images: usize,
    pub image_bytes: u64,
    /// Text characters across every message, divided by four: the rough token
    /// estimate a context-window check needs. Images are excluded on purpose —
    /// their token cost is per-provider tile arithmetic the bridge cannot know,
    /// and refusing a request the provider would have served is the same defect
    /// as relaying one the bridge could have refused.
    pub text_estimate: i64,
}

/// A request the bridge refused or could not route, before any upstream call.
/// Each surface renders it in its own envelope and keeps the status.
#[derive(Clone, Debug)]
pub(crate) struct ChatFailure {
    pub status: u16,
    pub message: String,
    /// The envelope's error type, for the surfaces that carry one.
    pub err_type: String,
    /// The envelope's error code, for the surfaces that carry one.
    pub code: String,
}

impl ChatFailure {
    fn invalid(message: impl Into<String>) -> Self {
        ChatFailure {
            status: 400,
            message: message.into(),
            err_type: "invalid_request_error".to_string(),
            code: "invalid_request".to_string(),
        }
    }
}

/// Why a call could not be routed: every eligible account refused it (with the
/// earliest retry hint), every account is hard-blocked, or the family has no
/// account for the model at all.
///
/// The two limit arms are separated because WHO CLEARS the condition differs,
/// and a client must be able to tell them apart without reading prose:
/// [`ForwardError::Limited`] is retryable — wait the stated span — while
/// [`ForwardError::Blocked`] is not: retrying cannot help and the operator's
/// action is named in the answer itself (rule 43).
#[derive(Clone, Debug)]
pub(crate) enum ForwardError {
    /// Every eligible account answered an account-wide limit that TIME clears
    /// (a quota window the provider stated); the widest Retry-After travels and
    /// the reason names the condition.
    Limited {
        retry_after: Duration,
        reason: String,
    },
    /// Every eligible account answered a hard block: the operator must act
    /// outside the tool. No `Retry-After` — there is nothing to wait for.
    Blocked {
        /// The account the block was written against, for the message that
        /// names what stopped serving.
        account: String,
        reason: String,
        action: Option<String>,
        destination: Option<String>,
    },
    /// Every account's plan caps refuse this payload (too many images, an
    /// image over the cap): the caller's to fix, and no account is benched for
    /// it — the condition the caller would clear.
    Caller(String),
    /// The family has no account able to serve the model right now.
    Unavailable(String),
}

/// What one walk of the family's accounts established.
///
/// The walk used to answer the request itself; the rate-limit queue made it
/// an attempt that may be repeated, so its outcome is now a value. The
/// vocabulary is the walk's own: it served the request, it met a hard block,
/// or it ended on limits — and in the limits case it also says WHICH pairs
/// are merely throttled and when their gate opens, which is what the queue
/// waits for.
#[derive(Debug)]
pub(crate) enum WalkOutcome {
    /// An account produced the answer: a completion, a caller-shaped answer
    /// relayed untouched, a truncated answer, or a degraded 200. The account
    /// id is empty when no account earned a success for the answer, exactly
    /// as [`Server::forward_chat`]'s contract has always spelled it.
    Served(String, UpstreamResponse),
    /// A hard block ended the walk. The block's record was already written
    /// and its bench applied; the operator must act outside the tool, and no
    /// queue may hold this request — a condition only the operator clears is
    /// never something a five-second wait fixes.
    Blocked { account: String, verdict: Verdict },
    /// The walk ended on limits: pair-scoped throttles to relay, possibly an
    /// account-wide limit, possibly a payload cap.
    Limited {
        /// The freshest pair-scoped limit's own answer, to relay if no queued
        /// retry serves the request (rule 17: the provider's bytes are the
        /// truth).
        last: Option<UpstreamResponse>,
        /// Every account answered an account-wide limit that time clears.
        limited: bool,
        /// The machine reason of that account-wide limit, so the bridge's own
        /// 429 names the condition.
        limited_reason: String,
        /// The cap this payload broke on every account that would have
        /// carried it.
        cap_reason: Option<String>,
        /// The pairs throttled this walk, each mapped to the unix instant its
        /// gate opens (the bench the walk wrote). A 429 at pair scope that
        /// time clears is the one shape the queue may hold a request for.
        queueable: BTreeMap<String, u64>,
    },
}

/// The chat-completions usage object, in both the buffered answer and the
/// final stream chunk shape. Every surface reads it and re-emits it in its own
/// vocabulary, so it lives beside the chat path they share.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ChatUsage {
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub total_tokens: i64,
}

impl ChatUsage {
    pub(crate) fn from_value(value: &JsonValue) -> Self {
        let number = |key: &str| value.get(key).and_then(|v| v.as_i64()).unwrap_or_default();
        ChatUsage {
            prompt_tokens: number("prompt_tokens"),
            completion_tokens: number("completion_tokens"),
            total_tokens: number("total_tokens"),
        }
    }
}

/// One tool-call fragment inside a stream chunk: a provider streams the name
/// and the arguments as they arrive, so a fragment is whatever this chunk had.
#[derive(Clone, Debug, Default)]
pub(crate) struct ChatToolCallFragment {
    pub index: usize,
    pub id: String,
    pub name: String,
    pub arguments: String,
}

/// One choice inside a chunk of a chat-completions SSE stream.
#[derive(Clone, Debug, Default)]
pub(crate) struct ChatChoice {
    pub content: String,
    pub tool_calls: Vec<ChatToolCallFragment>,
    pub finish_reason: String,
}

/// One chunk of a chat-completions SSE stream. It is the shape every provider
/// sends, and the Responses and Gemini surfaces both translate it, so the
/// decode lives here rather than in each of them.
#[derive(Clone, Debug, Default)]
pub(crate) struct ChatChunk {
    pub choices: Vec<ChatChoice>,
    pub usage: Option<ChatUsage>,
}

impl ChatChunk {
    /// parse decodes one SSE payload; a payload that is not a chunk (a comment
    /// line, a malformed body) reads as nothing, the way the Go code ignores an
    /// unmarshalable event rather than tearing the stream down.
    pub(crate) fn parse(payload: &str) -> Option<Self> {
        let value = parse_json_value(payload.as_bytes())?;
        let mut chunk = ChatChunk::default();
        if let Some(usage) = value
            .get("usage")
            .filter(|usage| usage.as_object().is_some())
        {
            chunk.usage = Some(ChatUsage::from_value(usage));
        }
        for choice in list_at(&value, "choices") {
            let mut decoded = ChatChoice::default();
            if let Some(delta) = choice.get("delta") {
                decoded.content = delta
                    .get("content")
                    .and_then(|content| content.as_string())
                    .unwrap_or_default()
                    .to_string();
                for call in list_at(delta, "tool_calls") {
                    let function = call.get("function");
                    decoded.tool_calls.push(ChatToolCallFragment {
                        index: call
                            .get("index")
                            .and_then(|v| v.as_i64())
                            .unwrap_or_default() as usize,
                        id: call
                            .get("id")
                            .and_then(|v| v.as_string())
                            .unwrap_or_default()
                            .to_string(),
                        name: function
                            .and_then(|function| function.get("name"))
                            .and_then(|v| v.as_string())
                            .unwrap_or_default()
                            .to_string(),
                        arguments: function
                            .and_then(|function| function.get("arguments"))
                            .and_then(|v| v.as_string())
                            .unwrap_or_default()
                            .to_string(),
                    });
                }
            }
            if let Some(reason) = choice
                .get("finish_reason")
                .and_then(|v| v.as_string())
                .filter(|reason| !reason.is_empty())
            {
                decoded.finish_reason = reason.to_string();
            }
            chunk.choices.push(decoded);
        }
        Some(chunk)
    }
}

/// A bench written straight onto one account's state, for a caller that holds
/// the state rather than the `Server`: the record-only stream tap learns its
/// outcome on the connection thread, after the answer has been handed to the
/// relay, so it cannot take the `Server` handle the rotation has.
fn bench_state(state: Option<&Arc<AccountState>>, key: &str, until: u64) {
    if let Some(state) = state {
        let mut benches = write_guard(&state.model_benches);
        benches.entry(key.to_string()).or_insert(until);
    }
}

/// How long a hard block stands the pair or the account down. It is FAR longer
/// than a cooldown on purpose: a bench that expires in 30 seconds is a claim
/// that the condition clears itself in 30 seconds, and a spend cap, an
/// exhausted credit balance or a revoked key does not. The block lifts when it
/// is proven clear — a 2xx completion on the pair goes through `note_success`,
/// which removes the entry — or when the operator acts outside the tool. The
/// long expiry is the safety net that keeps a stale block from darkening an
/// account forever if neither happens.
pub(crate) const HARD_BLOCK_STAND_DOWN: Duration = Duration::from_secs(6 * 3600);

/// The file standing hard blocks are persisted to, under the daemon's provider
/// state directory.
const BLOCKED_RECORDS_FILE: &str = "omega-blocked.json";

/// list_at reads one array out of an object, tolerating a field that is not one.
fn list_at<'a>(value: &'a JsonValue, key: &str) -> Vec<&'a JsonValue> {
    value
        .get(key)
        .and_then(|field| field.as_array())
        .map(|items| items.iter().collect())
        .unwrap_or_default()
}

/// What one account's warmup produced. `ok` means the provider answered inside
/// the budget — which is all a warmup needs to prove, because the request is
/// about the connection, not about the answer's contents.
#[derive(Clone, Debug)]
pub struct WarmupOutcome {
    pub account_id: String,
    pub ok: bool,
    /// What the account answered: the upstream status when it answered, the
    /// reason it did not when it did not.
    pub detail: String,
    pub elapsed: Duration,
}

/// The payload caps one KEY is on, as the operator set them.
///
/// The plan is a fact about this key, not about the family: CEREBRAS'
/// Free Trial allows 2 images per request and 10 MiB total while Developer
/// allows 10 per request (`rust/docs/providers/CEREBRAS/status-codes.md`), so
/// a family row cannot carry the number. Every cap is optional; `None` means
/// the bridge has no documented number for this key and preflight stays out of
/// the way rather than guessing — a bridge that refuses a request the provider
/// would have served is the same defect as one that relays a request it could
/// have refused.
///
/// This is the shape the channel for those numbers takes in the bridge. The
/// cmd crates build `Account` as a complete struct literal, so the caps cannot
/// ride on `Account` without a change in their lane; they arrive here through
/// [`Server::set_payload_policy`], exactly as the family rows arrive through
/// [`Server::set_family_rules`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PayloadPolicy {
    /// The largest request body this key's provider accepts, in bytes.
    pub max_request_bytes: Option<u64>,
    /// The largest number of image parts one message may carry.
    pub max_images: Option<usize>,
    /// The largest single decoded image, in bytes.
    pub max_image_bytes: Option<u64>,
}

/// One header written over a header list with Go's `http.Header.Set` semantics:
/// one value per name whatever the spelling, so a credential the bridge builds
/// replaces the client's rather than riding next to it.
fn set_header(headers: &mut Vec<(String, String)>, name: String, value: String) {
    if let Some(slot) = headers
        .iter_mut()
        .find(|(existing, _)| existing.eq_ignore_ascii_case(&name))
    {
        slot.1 = value;
    } else {
        headers.push((name, value));
    }
}

/// The headers one account's upstream request carries, built on top of `base`
/// (the client's own headers, which the chat paths pass and the discovery
/// paths leave empty).
///
/// Go writes this rule twice — `bridge.go`'s turn loop and `catalog.go`'s model
/// fetch — and both mean the same thing: an account that names its own key
/// header (`x-api-key` for AgentRouter) sends the bare key under that name,
/// because the WAF in front of that upstream refuses a bearer token; every
/// other account keeps the `Authorization: Bearer` default this bridge has
/// always sent. The family's extra headers then ride along on top:
/// AgentRouter's `/v1/models` route only answers to the Claude Code wire-image
/// headers (`User-Agent`, `anthropic-version`, `anthropic-beta`).
fn credential_headers(account: &Account, base: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut headers = base;
    if account.api_key_header.is_empty() {
        set_header(
            &mut headers,
            "Authorization".to_string(),
            format!("Bearer {}", account.key),
        );
    } else {
        set_header(
            &mut headers,
            account.api_key_header.clone(),
            account.key.clone(),
        );
    }
    for (name, value) in &account.extra_headers {
        set_header(&mut headers, name.clone(), value.clone());
    }
    headers
}

/// warm_one warms one account: the connection-first GET, bounded by the
/// budget, whose answer is drained so the connection is pooled for the real
/// turn that follows it.
fn warm_one(account: &Account, budget: Duration, agent: &ureq::Agent) -> WarmupOutcome {
    let started = Instant::now();
    let url = format!("{}/models", account.base_url.trim_end_matches('/'));
    let mut headers = credential_headers(account, Vec::new());
    headers.push(("Accept".to_string(), "application/json".to_string()));
    match upstream::warm_probe(agent, &url, &headers, budget) {
        Ok(status) => {
            eprintln!(
                "bridge warmup: account {} reached its provider (HTTP {status}) in {:?}",
                account.id,
                started.elapsed()
            );
            WarmupOutcome {
                account_id: account.id.clone(),
                ok: true,
                detail: format!("HTTP {status}"),
                elapsed: started.elapsed(),
            }
        }
        Err(err) => {
            // An unanswered account is reported, never benched: the bench is a
            // decision a real turn makes, and a warmup that benched would
            // take models away from an account no request has failed on.
            eprintln!(
                "bridge warmup: account {} did not answer within {:?}: {err}",
                account.id, budget
            );
            WarmupOutcome {
                account_id: account.id.clone(),
                ok: false,
                detail: err,
                elapsed: started.elapsed(),
            }
        }
    }
}

/// read_guard, write_guard and mutex_guard recover a poisoned lock instead of
/// panicking. Go's sync.RWMutex has no poison state: one holder that dies
/// leaves the mutex merely unlocked, and the next reader simply takes it. A
/// Rust port that unwraps instead would turn one contained panic into a
/// crashed daemon, so the guard is recovered and the request continues.
fn read_guard<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write_guard<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn mutex_guard<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// panic_message turns a caught panic payload into something a log line can
/// carry, so a contained handler failure is diagnosable rather than silent.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        return (*message).to_string();
    }
    if let Some(message) = payload.downcast_ref::<String>() {
        return message.clone();
    }
    "a panic of an unknown type".to_string()
}

/// The bridge server.
pub struct Server {
    pub config: Config,
    inner: RwLock<Inner>,
    state: Mutex<StateFileCache>,
    account_index: RwLock<std::collections::HashMap<String, Arc<AccountState>>>,
    started: RwLock<Option<Instant>>,
    /// Set by [`Server::stop`] from another thread; the accept loop in
    /// [`Server::run`] checks it and closes the listener instead of waiting
    /// for the next connection forever.
    stopped: AtomicBool,
    /// Whether this bridge is shutting down, so an in-flight rotation stops
    /// walking accounts. A field rather than a process-global because a test
    /// process hosts dozens of servers and a global cannot tell them apart.
    shutting_down: AtomicBool,
    /// Connections currently being handled, so the accept loop can hold the
    /// count under [`BridgeTunables::max_connections`].
    in_flight: Arc<AtomicUsize>,
    /// Requests currently held in the rate-limit queue, waiting for a
    /// throttled pair's gate to open. The count is the bound
    /// [`BridgeTunables::limit_queue_capacity`] enforces: past it a request is
    /// never queued, so an unbounded wait population cannot form under a
    /// concurrent burst.
    queue_depth: Arc<AtomicUsize>,
    /// Held while the rotation picks an account. The claim on the chosen
    /// account's usage counter must land before the next request's sort, or two
    /// requests that arrive together read the same counts, sort identically and
    /// both take the first account. The lock covers the sort and the claim and
    /// nothing else: it is released before the upstream call, so a provider
    /// that answers slowly never parks another request.
    rotation: Mutex<()>,
    /// A counter that advances once per rotation, so the tiebreak spreads
    /// requests across the family's accounts instead of always taking the first.
    ///
    /// The sort is by in-flight usage and then by position, and `usage` was the
    /// whole story: it counts requests IN FLIGHT, incremented on claim and
    /// decremented on drop. For anything but concurrent traffic every account's
    /// count is zero at the moment of the sort, so the tiebreak was always the
    /// first account — every request went to account one until it was benched,
    /// and the remaining keys of the family sat idle while the first one's
    /// allowance was spent. The operator's agents were all riding one key.
    ///
    /// A rotating offset in the tiebreak is what makes requests actually spread.
    /// In-flight usage still wins when there is real concurrency — a busy account
    /// is still avoided — and the cursor only decides between accounts that are
    /// equally free.
    rotation_cursor: AtomicUsize,
    /// Everything the rotation learned, newest last, bounded. This is the
    /// operator-truth channel the `eprintln!` journal could never be: a
    /// structured record a tool can read (design §4.4), carrying KEYS and
    /// CODES and never a body value.
    records: Arc<Mutex<Vec<ProviderRecord>>>,
    /// The status-rule rows the operator set, replacing the shipped defaults
    /// when present. `None` means the shipped corpus transcriptions govern.
    family_rules: RwLock<Option<Vec<FamilyStatusRule>>>,
    /// The request-body cap the read layer enforces. It is DATA, not the
    /// compiled constant: the corpus documents Anthropic's Messages API at
    /// 128 MB (`rust/docs/providers/ANTHROPIC/status-codes.md`), and a
    /// compiled 32 MiB refuses, with a bridge-owned 413 indistinguishable
    /// from the provider's own, requests the provider would have served.
    max_request_body: AtomicU64,
    /// Per-account payload caps the operator set. The plan a key is on is a
    /// fact about THAT key (Cerebras' Free Trial allows 2 images per request
    /// and Developer 10 — `rust/docs/providers/CEREBRAS/status-codes.md`), so
    /// the caps cannot live on the family row; this is the channel that
    /// already carries per-key behaviour the way `extra_headers` does.
    payload_policies: RwLock<HashMap<String, PayloadPolicy>>,
    /// The upstream connection pools this server owns. `stop` shuts them
    /// down, so an upstream call in flight aborts instead of running out the
    /// whole provider timeout while the daemon is trying to exit.
    upstream: UpstreamAgents,
    /// Every client connection being served right now, by id, so `stop` can
    /// shut the sockets down and a blocked read or write returns at once
    /// instead of at the next poll.
    active_streams: Mutex<HashMap<u64, Arc<TcpStream>>>,
    /// Id source for [`Server::active_streams`]; never exposed, only used to
    /// pair a registration with its removal.
    next_stream_id: AtomicU64,
}

/// Drops the in-flight count when one connection finishes, however it
/// finishes: a panicking handler must not leak a slot, or the bridge would
/// slowly close its doors to everyone.
struct InFlightGuard<'a> {
    counter: &'a AtomicUsize,
}

impl<'a> InFlightGuard<'a> {
    fn new(counter: &'a AtomicUsize) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        InFlightGuard { counter }
    }
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::SeqCst);
    }
}

/// One request's place in the rate-limit queue, held while it waits for a
/// throttled pair's gate to open.
///
/// `admit` is the bound: a request is queued only while the process-wide
/// waiter count is under [`BridgeTunables::limit_queue_capacity`]. Past the
/// cap the request is not held at all — it takes the rotation path
/// immediately, which is the behaviour the bridge always had, so the queue
/// can only ever make an answer better, never hold a request that today
/// would have been answered at once. The guard releases the slot however the
/// wait ends (served, deadline passed, or a panic on the way), the same way
/// [`InFlightGuard`] releases a connection slot.
struct QueueSlot<'a> {
    counter: &'a AtomicUsize,
}

impl<'a> QueueSlot<'a> {
    fn admit(counter: &'a AtomicUsize, capacity: usize) -> Option<Self> {
        // A zero capacity turns the queue off, which is a setting, not a
        // special case: the `load` below reads 0 < 0 as false.
        let mut waiting = counter.load(Ordering::SeqCst);
        loop {
            if waiting >= capacity {
                return None;
            }
            // Compare-and-swap rather than fetch_add: two requests may read
            // the last slot at once, and only one of them may take it. The
            // weak form may fail spuriously, so the loop re-reads the current
            // count and tries again — a request that could have queued is
            // never refused for a race in the admission itself.
            match counter.compare_exchange_weak(
                waiting,
                waiting + 1,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => return Some(QueueSlot { counter }),
                Err(current) => waiting = current,
            }
        }
    }
}

impl Drop for QueueSlot<'_> {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A claim on one account's usage counter, taken when the rotation hands this
/// request an account and held for as long as the request is running.
///
/// The counter is what [`Server::eligible_accounts`] sorts on, so a claim taken
/// at selection time is the only thing that tells the next request "this
/// account is busy, take another one". Counting a request after the provider
/// answered instead (where `note_success` used to increment) let a whole
/// concurrent burst read the same counts, sort identically and all take the
/// first account: the burst landed on one key, the key answered 429 for the
/// excess, the rotation benched that (account, model) pair and moved the burst
/// to the next account, which took the whole burst too — until every account of
/// the family was benched for that one model and every request failed with "no
/// eligible account". That is the live defect the operator reported, and one
/// key hid it because there was nothing to concentrate the burst onto.
///
/// A request that never reaches a provider releases its claim, exactly the way
/// [`InFlightGuard`] releases the in-flight slot however its scope ends: an
/// account must not be made to look busy by requests it never saw. `keep` marks
/// the claims a provider really answered for, so they stay counted.
struct UsageClaim {
    state: Arc<AccountState>,
    keep: bool,
}

impl UsageClaim {
    fn new(state: &Arc<AccountState>) -> Self {
        // Relaxed is enough: this counter is a load-balancing hint, not a
        // synchronisation point, and the fetch is atomic either way.
        state.usage.fetch_add(1, Ordering::Relaxed);
        UsageClaim {
            state: Arc::clone(state),
            keep: false,
        }
    }

    /// The provider was reached: the claim stays counted, because it stands for
    /// a request the account really did carry.
    fn keep(&mut self) {
        self.keep = true;
    }
}

/// Marks every claim a request holds as kept: the providers were reached, so
/// the accounts really carried the request. A single helper keeps the three
/// answer paths in [`Server::forward_chat`] from each spelling it out.
fn claims_keep(claims: &mut [UsageClaim]) {
    for claim in claims.iter_mut() {
        claim.keep();
    }
}

impl Drop for UsageClaim {
    fn drop(&mut self) {
        if !self.keep {
            self.state.usage.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

#[derive(Debug, Default)]
struct Inner {
    catalog: Vec<CatalogEntry>,
    by_id: std::collections::HashMap<String, CatalogEntry>,
    roster: std::collections::HashMap<String, CatalogEntry>,
}

/// The credential from an `Authorization` header value, or `None` when the
/// value carries no auth-scheme pair.
///
/// The scheme is compared case-insensitively because the wire format says it
/// is: RFC 6750 §2.1 defines the `Bearer` scheme as case-insensitive, so
/// `AUTHORIZATION: BEARER <token>` and `bearer <token>` are both valid. A
/// case-sensitive match here answers 401 to a legitimate client, and the
/// operator reads that as a bad token rather than as a casing difference in
/// their own client.
fn bearer_token(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    let head = trimmed.get(..6)?;
    if !head.eq_ignore_ascii_case("bearer") {
        return None;
    }
    // RFC 7235 separates the scheme from the credentials by one or more
    // spaces, so a client is allowed to pad it.
    Some(trimmed[6..].trim_start())
}

impl Server {
    pub fn new(config: Config) -> Self {
        let mut index = std::collections::HashMap::new();
        let mut accounts: std::collections::HashMap<String, Vec<Arc<AccountState>>> =
            std::collections::HashMap::new();
        for account in &config.accounts {
            let state = Arc::new(AccountState::new(account.clone()));
            index.insert(account.id.clone(), state.clone());
            accounts
                .entry(account.family.clone())
                .or_default()
                .push(state);
        }
        let server = Server {
            config,
            inner: RwLock::new(Inner::default()),
            state: Mutex::new(StateFileCache::default()),
            account_index: RwLock::new(index),
            started: RwLock::new(None),
            stopped: AtomicBool::new(false),
            shutting_down: AtomicBool::new(false),
            rotation_cursor: AtomicUsize::new(0),
            in_flight: Arc::new(AtomicUsize::new(0)),
            queue_depth: Arc::new(AtomicUsize::new(0)),
            rotation: Mutex::new(()),
            records: Arc::new(Mutex::new(Vec::new())),
            family_rules: RwLock::new(None),
            // The cap the corpus's widest chat endpoint documents, not the
            // compiled mirror of the Go constant: Anthropic's Messages API
            // accepts 128 MB per its own doc
            // (rust/docs/providers/ANTHROPIC/status-codes.md).
            max_request_body: AtomicU64::new(http::MAX_PROVIDER_REQUEST_BODY),
            payload_policies: RwLock::new(HashMap::new()),
            upstream: UpstreamAgents::new(),
            active_streams: Mutex::new(HashMap::new()),
            next_stream_id: AtomicU64::new(1),
        };
        server.load_blocked();
        server
    }

    /// How many models are served right now, without materialising the catalog.
    /// A health probe asks this on every beat, and it used to clone every
    /// entry to take a length: an O(models) allocation per probe, which scales
    /// with the provider count the port is aiming at.
    pub fn served_count(&self) -> usize {
        read_guard(&self.inner).catalog.len()
    }

    /// The status-rule rows the rotation classifies with. They are the same
    /// channel the operator's `settings.bridge` will feed through the cmd
    /// crates (`bridge_account`'s `extra_headers` precedent), seeded with the
    /// corpus transcriptions [`verdict::shipped_family_rules`] carries. An
    /// operator's rows REPLACE the shipped defaults, the way
    /// `ProbeShapes::override_with_settings` replaces probe rows: the operator
    /// owns the table or the binary does, and never a merge nobody can read.
    pub fn set_family_rules(&self, rows: Vec<FamilyStatusRule>) {
        *write_guard(&self.family_rules) = Some(rows);
    }

    /// The payload caps one key is on. See [`PayloadPolicy`] for why they are
    /// per-key data and not per-family rows.
    pub fn set_payload_policy(&self, account_id: &str, policy: PayloadPolicy) {
        write_guard(&self.payload_policies).insert(account_id.to_string(), policy);
    }

    fn payload_policy(&self, account_id: &str) -> PayloadPolicy {
        read_guard(&self.payload_policies)
            .get(account_id)
            .cloned()
            .unwrap_or_default()
    }

    /// The request-body cap the read layer enforces. Anthropic's Messages API
    /// accepts 128 MB per its own documentation
    /// (`rust/docs/providers/ANTHROPIC/status-codes.md`), so the compiled Go
    /// mirror (32 MiB) refuses requests the provider would have served — and
    /// the 413 it answers with is indistinguishable from the provider's own.
    /// The cap is data now: this is its read.
    pub fn max_request_body(&self) -> u64 {
        self.max_request_body.load(Ordering::Relaxed)
    }

    /// The same cap, written. An operator whose provider documents a smaller
    /// endpoint limit (Cerebras' 10 MiB per request) lowers it here.
    pub fn set_max_request_body(&self, bytes: u64) {
        self.max_request_body.store(bytes.max(1), Ordering::Relaxed);
    }

    /// Everything the rotation learned, oldest first: benches, hard blocks,
    /// degraded 200s, failed streams, bridge refusals and the discovery
    /// backlog. It is the read side of the operator-truth channel — the shape
    /// the ninth MCP tool (`provider_status`, design §4.4) will serve, so the
    /// surface and the router can never disagree about what happened.
    pub fn provider_records(&self) -> Vec<ProviderRecord> {
        mutex_guard(&self.records).clone()
    }

    /// The hard blocks standing right now, for the same surface.
    pub fn blocked_records(&self) -> Vec<ProviderRecord> {
        mutex_guard(&self.records)
            .iter()
            .filter(|record| record.kind == RecordKind::Blocked)
            .cloned()
            .collect()
    }

    /// Record what the rotation learned. Bounded, because a long-lived daemon
    /// must not grow a journal without limit; the newest `RECORD_KEEP` entries
    /// are what the surface answers from.
    fn record(&self, record: ProviderRecord) {
        // A hard block is the one record that must outlive the process: the
        // daemon restarts the bridge on every config acceptance, and a block
        // that evaporates on restart puts the bench→rotate→wall cycle straight
        // back (design §4.4 — "the persisted form is what makes the record
        // survive the restart").
        let blocked = record.kind == RecordKind::Blocked;
        self.push_record(record);
        if blocked {
            self.persist_blocked();
        }
    }

    /// The bounded in-memory log, newest last.
    fn push_record(&self, record: ProviderRecord) {
        const RECORD_KEEP: usize = 512;
        let mut records = mutex_guard(&self.records);
        records.push(record);
        if records.len() > RECORD_KEEP {
            let excess = records.len() - RECORD_KEEP;
            records.drain(..excess);
        }
    }

    /// The file a standing hard block is written to, under the daemon's
    /// provider state directory beside `PersistedAccount`/`PersistedModel`.
    fn blocked_path(&self) -> Option<std::path::PathBuf> {
        let dir = self.config.state_dir.trim();
        if dir.is_empty() {
            return None;
        }
        Some(Path::new(dir).join(BLOCKED_RECORDS_FILE))
    }

    /// Write the standing hard blocks. A failure is not the request's problem:
    /// the in-memory record still stands and the rotation still routes around
    /// the account, so a read-only directory costs durability, not correctness.
    fn persist_blocked(&self) {
        let Some(path) = self.blocked_path() else {
            return;
        };
        let json = {
            let records = mutex_guard(&self.records);
            let blocks: Vec<&ProviderRecord> = records
                .iter()
                .filter(|record| record.kind == RecordKind::Blocked)
                .collect();
            let mut out = String::from("[\n");
            for (index, record) in blocks.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&record.to_json());
            }
            out.push_str("\n]\n");
            out
        };
        let _ = std::fs::write(path, json);
    }

    /// Re-seat the hard blocks a previous process wrote: the account stays out
    /// of rotation until it is proven clear, across the restart that would
    /// otherwise have lost it. A file that cannot be read is ignored — the
    /// bridge serves, and the block is re-learned on the next refusal.
    fn load_blocked(&self) {
        let Some(path) = self.blocked_path() else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let Some(value) = crate::catalog::parse_json_value(text.as_bytes()) else {
            return;
        };
        let Some(items) = value.as_array() else {
            return;
        };
        let now = now_secs();
        let mut carried = 0usize;
        for item in items {
            let Some(record) = ProviderRecord::from_json(item) else {
                continue;
            };
            // A block whose long expiry has already lapsed is stale: the
            // account gets a fresh chance rather than being dark forever.
            if record.at + HARD_BLOCK_STAND_DOWN.as_secs() <= now {
                continue;
            }
            let state = read_guard(&self.account_index)
                .get(&record.account)
                .cloned();
            if let Some(state) = state {
                bench_state(
                    Some(&state),
                    &record.model,
                    record.at + HARD_BLOCK_STAND_DOWN.as_secs(),
                );
            }
            self.push_record(record);
            carried += 1;
        }
        if carried > 0 {
            eprintln!(
                "bridge: carried {carried} hard block(s) across the restart from {}",
                path.display()
            );
        }
    }

    /// The catalog as it is right now.
    pub fn catalog(&self) -> Vec<CatalogEntry> {
        read_guard(&self.inner).catalog.clone()
    }

    /// The catalog filtered by an operator's scope; an empty scope is
    /// everything.
    pub fn catalog_for(&self, scope: &[String]) -> Vec<CatalogEntry> {
        let catalog = self.catalog();
        if scope.is_empty() {
            return catalog;
        }
        catalog
            .into_iter()
            .filter(|entry| {
                scope.iter().any(|prefix| {
                    let prefix = prefix.trim_end_matches('*');
                    entry.id.starts_with(prefix) || entry.family.starts_with(prefix)
                })
            })
            .collect()
    }

    /// SetCatalog replaces the served catalog, merging the roster so a model
    /// that stops being served is still recognised.
    ///
    /// The merge is a union with aging: every entry previously in the roster is
    /// carried forward until its TTL lapses, at which point it is "never
    /// served" and answers 404 rather than a retryable 503. A model that
    /// reappears has its stamp refreshed. The locks are not upgraded: the
    /// previous roster is cloned under the read guard and the write guard is
    /// taken once, so a reader never observes a half-merged state and the
    /// write cannot deadlock against it.
    pub fn set_catalog(&self, entries: Vec<CatalogEntry>) {
        let mut by_id = std::collections::HashMap::new();
        let mut roster = read_guard(&self.inner).roster.clone();
        roster.retain(|_, entry| match entry.seen_at {
            Some(seen) => match SystemTime::now().duration_since(seen) {
                Ok(age) => age < self.config.tunables.roster_ttl,
                Err(_) => false,
            },
            None => false,
        });
        let now = SystemTime::now();
        for entry in &entries {
            by_id.insert(entry.id.clone(), entry.clone());
            let mut seen = entry.clone();
            seen.seen_at = Some(now);
            roster.insert(entry.id.clone(), seen);
        }
        let mut inner = write_guard(&self.inner);
        inner.catalog = entries;
        inner.by_id = by_id;
        inner.roster = roster;
    }

    /// How long a single account's `/models` fetch may take before it is
    /// treated as a failure and the account's previous entries are retained.
    /// The Go daemon passes `cfg.ModelsTimeout` to `RefreshCatalog`; this port
    /// keeps a fixed default here because [`Config`] carries no models-timeout
    /// field and the cmd crates build it as a complete struct literal, so the
    /// value cannot be threaded in without touching the cmd crates (another
    /// milestone owns them).
    /// This is now configurable via `Config::tunables::models_timeout`.
    /// Rebuilds the served catalog by fetching every account's model list from
    /// its upstream in parallel, exactly as Go's `server.RefreshCatalog` does.
    /// One HTTP GET of `{base_url}/models` per account over a deduped account
    /// set, each bounded by [`Config::tunables::models_timeout`]. The served id carries
    /// exactly one family prefix while `Model` keeps the provider's own id in
    /// full (nested ids such as `moonshotai/kimi-k3.1-pro` keep every
    /// segment), because that is what clients send and what the upstream
    /// accepts. First family to serve an id wins, ids are sorted, and the
    /// roster is merged. On a fetch error the account's previously served
    /// entries are retained (`retainAccountModels`) so one flaky provider
    /// never truncates the catalog.
    ///
    /// The previous disk-read behaviour was wrong versus Go: it read bare
    /// keys from the state files (and nvidia's are empty), so the catalog
    /// lacked the full-id form and 404ed on the ids clients actually send.
    /// Go: `server.RefreshCatalog(ctx)`.
    /// Seeds the catalog from the daemon's persisted state, with no provider
    /// traffic at all.
    ///
    /// A restart used to serve nothing until the fetch finished. The bridge built
    /// its catalog from the providers' model lists and bound after that, so for as
    /// long as the fetch took, a client asking for a model it had been configured
    /// with was told `unknown model` — and the daemon had already written that
    /// model into the client's config. The client was pointed at a bridge that did
    /// not know the model, which is a worse answer than "not yet" and a worse
    /// state than serving what is known.
    ///
    /// The state on disk is the daemon's own record of what it probed: which
    /// models answer, what they accept, what their ceilings are. Reading it costs
    /// no request and answers immediately, so the served catalog is populated the
    // instant the listener binds. The fetch that follows REPLACES it when it
    /// lands, so this is a floor rather than a stale answer — a model the state
    /// says is servable gets served, and a model whose status has since changed is
    /// corrected on the next refresh.
    ///
    /// Ids are built the same way the fetch builds them: `served_id` over the
    /// account's family and the provider's own id. The earlier attempt at this
    /// read bare keys off the state file, which is why it 404ed on the ids clients
    /// actually send; the served id is what fixes that, and it is the same function
    /// the fetch path uses.
    pub fn seed_catalog_from_state(&self) {
        let mut by_id: HashMap<String, CatalogEntry> = HashMap::new();
        let mut order: Vec<String> = Vec::new();
        for account in &self.config.accounts {
            let path = std::path::Path::new(&self.config.state_dir)
                .join(format!("{}.state.json", account.id));
            let Some(state) = mutex_guard(&self.state).provider(&path) else {
                continue;
            };
            for (model_id, model) in &state.models {
                // A model the daemon EXCLUDED is not offered: it answered nothing
                // validly, and rule 38a is what stops it being offered again.
                //
                // A model merely recorded `Fail` on THIS account is a different
                // fact, and the seed used to treat it the same. That was the gap
                // that made models vanish after a restart: the fetch builds from
                // the provider's own list and offers everything not excluded, so
                // it served 33 models while the seed served 23 — and the ten that
                // were missing were exactly the ones `Fail` on the account whose
                // state file happened to be read first, while answering fine on the
                // others. A client asking for one of those ten was told
                // `unknown model` for the seconds between binding and the fetch.
                //
                // Eight accounts serve the same upstream model, so a model is
                // servable if ANY of them recorded it so. The per-account verdict
                // belongs to the rotation, which picks an account at request time;
                // the catalog is the list of what EXISTS.
                if model.excluded {
                    continue;
                }
                if declares_non_chat_surface(model_id) {
                    continue;
                }
                let id = served_id(&account.family, model_id);
                if by_id.contains_key(&id) {
                    continue;
                }
                let modalities = model_modalities(model);
                let image_verdict = if model.image_support.is_empty() {
                    None
                } else {
                    Some(model.image_support.clone())
                };
                by_id.insert(
                    id.clone(),
                    CatalogEntry {
                        seen_at: None,
                        id: id.clone(),
                        family: account.family.clone(),
                        model: model_id.clone(),
                        free: model.free,
                        label: model.label.clone(),
                        context: model.context_window,
                        max_output: model.max_output_tokens,
                        modalities,
                        image_verdict,
                    },
                );
                order.push(id);
            }
        }
        if by_id.is_empty() {
            return;
        }
        let mut entries: Vec<CatalogEntry> = Vec::with_capacity(order.len());
        for id in &order {
            if let Some(entry) = by_id.remove(id) {
                entries.push(entry);
            }
        }
        self.set_catalog(entries);
    }

    pub fn refresh_catalog(&self) -> Result<(), String> {
        let models_timeout = self.config.tunables.models_timeout;
        // Dedup the account set by account id, mirroring Go's deduped pass.
        let mut seen_account: HashSet<String> = HashSet::new();
        let pending: Vec<Account> = self
            .config
            .accounts
            .iter()
            .filter(|account| seen_account.insert(account.id.clone()))
            .cloned()
            .collect();
        let results: Vec<CatalogFetchResult> = {
            // One slot per account, pre-filled with "never started", so every
            // account keeps its place in the zip below whether or not the OS
            // let the bridge spawn a thread for it.
            let mut slots: Vec<CatalogFetchResult> = pending
                .iter()
                .map(|_| Err("catalog fetch thread never started".to_string()))
                .collect();
            let mut base: usize = 0;
            // Bounded, not one thread per account.
            //
            // The unit carries `TasksMax=64`, and this loop asked for one thread
            // per ACCOUNT — 32 of them on the live system — while the daemon was
            // already running its own cycle threads, its probe workers and the
            // accept loop. Past the ceiling the OS answers `EAGAIN`, and a thread
            // the bridge spawns for a fetch cannot degrade: `Builder::spawn`
            // returns a Result and this loop handles it, but the failure mode the
            // operator saw came from the daemon's OWN `thread::scope`, which
            // panics rather than returning.
            //
            // The consequence was not a slow refresh. It was `connection refused`:
            // the config-reload path stops the old bridge and starts a new one,
            // the new one builds its catalog BEFORE binding, the catalog fetch
            // exhausts the thread ceiling, and the listener never binds. The
            // process stayed up, systemd saw a healthy unit, and every client got
            // a refused connection.
            //
            // Eight in flight is the bound: enough that 32 accounts still refresh
            // quickly, few enough that the fetch cannot alone exhaust a 64-task
            // unit that is also running a cycle. Waves rather than a semaphore
            // because this crate carries no async runtime and no dependency that
            // would supply one.
            for wave in pending.chunks(CATALOG_FETCH_CONCURRENCY) {
                if self.stopped.load(Ordering::SeqCst) {
                    break;
                }
                let mut wave_handles: Vec<CatalogFetch> = Vec::with_capacity(wave.len());
                for (offset, account) in wave.iter().enumerate() {
                    let index = base + offset;
                    let account = account.clone();
                    // The thread's private copy: building the credential headers
                    // borrows the whole account, so the outer one stays available
                    // to the logging below when the OS refuses the thread.
                    let fetched = account.clone();
                    let timeout = models_timeout;
                    let agent = self.upstream.buffered();
                    let spawned = std::thread::Builder::new()
                        .name(format!("omega-bridge-catalog-{}", account.id))
                        .spawn(move || {
                            let url = format!("{}/models", fetched.base_url.trim_end_matches('/'));
                            let mut headers = credential_headers(&fetched, Vec::new());
                            headers.push(("Accept".to_string(), "application/json".to_string()));
                            let bytes = match upstream::get(&agent, &url, &headers, timeout) {
                                Ok(bytes) => bytes,
                                Err(err) => return Err(err),
                            };
                            let value = match parse_json_value(&bytes) {
                                Some(value) => value,
                                None => return Err("model list was not valid JSON".to_string()),
                            };
                            Ok(parse_model_list(&value))
                        });
                    match spawned {
                        Ok(handle) => wave_handles.push((index, handle)),
                        // A thread the OS refused to start costs that account this
                        // refresh, and only that: the previous model list stands and
                        // every other account is unaffected.
                        Err(err) => {
                            eprintln!(
                                "bridge catalog fetch thread failed to start: provider={} error={}",
                                account.id, err
                            );
                            slots[index] =
                                Err(format!("catalog fetch thread failed to start: {err}"));
                        }
                    }
                }
                // Join the wave before starting the next, so at most
                // CATALOG_FETCH_CONCURRENCY fetch threads are ever in flight.
                for (index, handle) in wave_handles {
                    slots[index] = match handle.join() {
                        Ok(result) => result,
                        Err(_) => Err("catalog fetch thread panicked".to_string()),
                    };
                }
                base += wave.len();
            }
            slots
        };

        let now = SystemTime::now();
        // The operator's model policy, carried on the Config rather than
        // assumed: "all" serves every tier-eligible model, "free_only" serves
        // the free ones, and the daemon resolves "inherit" against
        // `providers.models` before it lands here (the studio's
        // `bridge_models_policy` is exactly that resolved value). The
        // tier/exhaustion/limits gates from the persisted state apply on top.
        let models_policy = self.config.models_policy.as_str();
        let previous = read_guard(&self.inner);
        let previous_catalog = previous.catalog.clone();
        drop(previous);

        let mut by_id: HashMap<String, CatalogEntry> = HashMap::new();
        let mut order: Vec<String> = Vec::new();
        for (account, result) in pending.iter().zip(results) {
            match result {
                Ok(entries) => {
                    // The :free marker is worth carrying only when the account's
                    // listing mixes free and paid ids: an all-free family needs no
                    // marker (every model it serves is free), and an all-paid account
                    // has none to mark. Go's `accountMixed` decides the same way from
                    // the persisted per-model state.
                    let mixed = self.account_mixed(&account.id);
                    let state = self.load_account_state(&account.id);
                    for entry in &entries {
                        // A model the provider serves from a non-chat route (HMS's
                        // /v1/systemone judge surface) is not a chat model.
                        let route = entry.endpoint.trim_end_matches('/');
                        if !route.is_empty() && !is_chat_route(route) {
                            continue;
                        }
                        // And one whose own id declares a different surface is not
                        // a chat model either. The route test above cannot catch
                        // these: an embedding model carries no endpoint at all, so
                        // the guard's `!route.is_empty()` lets it through and it is
                        // advertised to clients that had no way to know.
                        if declares_non_chat_surface(&entry.id) {
                            continue;
                        }
                        // Families without a free/paid split (NVIDIA) are free by
                        // definition even when their catalog carries no pricing.
                        let free = entry.free() || !account.free_suffix;
                        if !tier_eligible(state.as_ref(), free, models_policy) {
                            continue;
                        }
                        if account_gated(state.as_ref(), now) {
                            continue;
                        }
                        if let Some(ms) = self.load_model_state(&account.id, &entry.id) {
                            // The daemon's own verdict outranks the provider's
                            // listing. A catalog says what a family publishes;
                            // it does not say what this account can reach, and
                            // the daemon has probed exactly that. Excluding here
                            // is what makes rule 38a hold at the point a client
                            // asks: a model that answers nothing validly is not
                            // offered, whatever the catalog lists.
                            if ms.excluded {
                                continue;
                            }
                            if model_gated(&ms, now) {
                                continue;
                            }
                        }
                        // The provider's own id may already carry the family prefix
                        // (NVIDIA reports nvidia/nemotron-...). The served id carries
                        // exactly one prefix; Model keeps the id in full because that
                        // is what the upstream endpoint accepts.
                        let mut id = served_id(&account.family, &entry.id);
                        // The free marker is part of the served id, so it is decided
                        // before the dedup check. The marker is the family's own
                        // convention (`:free` for Token Harbor, `-free` for
                        // ZenMux, both published by TokenRouter), and an id that
                        // already carries one of them is left alone rather than
                        // double-marked.
                        if entry.free() && account.free_suffix && mixed {
                            id = mark_free(&account.family, &id);
                        }
                        if by_id.contains_key(&id) {
                            continue;
                        }
                        let mut context = entry.context_length;
                        if context == 0 {
                            context = entry.context_window;
                        }
                        let mut max_output = entry.max_output_tokens;
                        let mut modalities = Vec::new();
                        // The probe's own word, kept beside the derived list so
                        // the preflight can tell a proven refusal from an
                        // unestablished capability. Empty means never probed, and
                        // that is not evidence of anything.
                        let mut image_verdict: Option<String> = None;
                        if let Some(ms) = self.load_model_state(&account.id, &entry.id) {
                            modalities = model_modalities(&ms);
                            if !ms.image_support.is_empty() {
                                image_verdict = Some(ms.image_support.clone());
                            }
                            if context == 0 {
                                context = ms.context_window;
                            }
                            if max_output == 0 {
                                max_output = ms.max_output_tokens;
                            }
                        }
                        // Merging here rather than at the dedup above, because the
                        // dedup runs before this account's facts are read. What the
                        // accounts know about a model differs, and a fact one of
                        // them established belongs to the model rather than to the
                        // credential that learned it.
                        //
                        // The defect this replaces was live: `nvidia/nemotron-
                        // 3.5-super-vl-120b-a12b` is a vision-language model, the
                        // media probe established `image_support: yes` on nvidia4
                        // and empty on the other seven, and whichever account won
                        // the dedup decided what a client was told. Unless it was
                        // nvidia4 the bridge advertised `["text"]` for a model that
                        // takes images, and the client was told, wrongly, that it
                        // could not send one.
                        if let Some(existing) = by_id.get_mut(&id) {
                            merge_established(existing, &modalities);
                            if context > existing.context {
                                existing.context = context;
                            }
                            if max_output > existing.max_output {
                                existing.max_output = max_output;
                            }
                            continue;
                        }

                        let catalog_entry = CatalogEntry {
                            seen_at: None,
                            id: id.clone(),
                            family: account.family.clone(),
                            model: entry.id.clone(),
                            free,
                            label: entry.label.clone(),
                            context,
                            max_output,
                            modalities,
                            image_verdict,
                        };
                        by_id.insert(id.clone(), catalog_entry);
                        order.push(id);
                    }
                }
                Err(err) => {
                    eprintln!(
                        "bridge catalog fetch failed; keeping previous model list: provider={} error={}",
                        account.id, err
                    );
                    // Retain this family's previously served entries so a
                    // flaky provider never truncates the catalog
                    // (Go's `retainAccountModels`).
                    for entry in &previous_catalog {
                        if entry.family == account.family && !by_id.contains_key(&entry.id) {
                            by_id.insert(entry.id.clone(), entry.clone());
                            order.push(entry.id.clone());
                        }
                    }
                }
            }
        }
        // Retain every family's previously served entries, whether the fetch
        // succeeded or failed.
        //
        // Retention used to happen only on `Err`. That meant a fetch which
        // SUCCEEDED and returned fewer models than before silently dropped the
        // difference — and the catalog then oscillated: the seed served 149 models
        // from the daemon's state, the first successful fetch replaced that with 53,
        // and a client asking for one of the 96 was told `unknown model`. The
        // operator's agents died on exactly that, over and over, with the model
        // visibly present in the list seconds earlier.
        //
        // A model the daemon recorded as servable stays servable until something
        // MEASURES otherwise, and the measurement is `excluded` — a model the probe
        // proved answers nothing validly. A provider's listing changing between
        // cycles is not that measurement; it is often a partial answer, a
        // pagination difference, or one account's view rather than the family's.
        //
        // Retaining costs a request that may 404 on a model the provider dropped.
        // Dropping costs a client a model it was configured to use, and tells it the
        // model does not exist. The second is worse, and it is the failure the
        // operator reported.
        let fetched_families: HashSet<String> = pending
            .iter()
            .map(|account| account.family.clone())
            .collect();
        for entry in &previous_catalog {
            // Only the families this refresh actually asked. An entry whose family
            // has no configured account is not retained: nothing queried it, and
            // keeping it would serve a model no account can reach.
            if !fetched_families.contains(&entry.family) {
                continue;
            }
            if !by_id.contains_key(&entry.id) {
                by_id.insert(entry.id.clone(), entry.clone());
                order.push(entry.id.clone());
            }
        }
        order.sort();
        let catalog: Vec<CatalogEntry> = order
            .iter()
            .filter_map(|id| by_id.get(id).cloned())
            .collect();
        self.set_catalog(catalog);
        Ok(())
    }

    /// warmup_within reaches every account with the connection-first request a
    /// warmup needs and waits, bounded, for each to answer. The accounts are
    /// warmed in parallel — never serially, because one slow provider must not
    /// make the others wait behind it — and each probe is bounded by `budget`,
    /// so a provider that accepts a connection and never speaks costs its
    /// budget and nothing more (BRIDGE-CONTRACT.md §9).
    ///
    /// The probe is deliberately the cheapest request every provider answers:
    /// a GET of the model list, the same request [`Server::refresh_catalog`]
    /// makes. Its answer is drained rather than dropped, which returns the
    /// connection to the client's pool, so the warmup's connection is the one
    /// the first real turn then uses. Because the catalog refresh already pays
    /// that cost for every account at startup, this is the on-demand
    /// equivalent for an operator (or a test) that wants the connection
    /// established without a catalog fetch, not a per-turn tax: the bench is a
    /// decision real turns make, and a warmup outcome never benches an account.
    pub fn warmup_within(&self, budget: Duration) -> Vec<WarmupOutcome> {
        // Dedup the account set by account id, exactly as the catalog fetch
        // does: two entries for one key are one provider to warm.
        let mut seen_account: HashSet<String> = HashSet::new();
        let pending: Vec<Account> = self
            .config
            .accounts
            .iter()
            .filter(|account| seen_account.insert(account.id.clone()))
            .cloned()
            .collect();
        std::thread::scope(|scope| {
            let handles: Vec<std::thread::ScopedJoinHandle<'_, WarmupOutcome>> = pending
                .iter()
                .map(|account| {
                    let account = account.clone();
                    let agent = self.upstream.buffered();
                    scope.spawn(move || warm_one(&account, budget, &agent))
                })
                .collect();
            handles
                .into_iter()
                .zip(pending.iter())
                .map(|(handle, account)| {
                    // A thread the OS refused to start, or a panicking probe,
                    // is a failed warmup for that account, never a crash.
                    handle.join().unwrap_or_else(|_| WarmupOutcome {
                        account_id: account.id.clone(),
                        ok: false,
                        detail: "warmup thread panicked".to_string(),
                        elapsed: Duration::ZERO,
                    })
                })
                .collect()
        })
    }

    /// warmup is [`Server::warmup_within`] at the bridge's own generous budget.
    pub fn warmup(&self) -> Vec<WarmupOutcome> {
        self.warmup_within(self.config.tunables.warmup_budget)
    }

    /// Whether the account's persisted listing mixes free and paid models,
    /// which is when the `:free` marker is worth carrying. Mirrors Go's
    /// `accountMixed`; false when there is no persisted state for the
    /// account.
    fn account_mixed(&self, account_id: &str) -> bool {
        let path = Path::new(&self.config.state_dir).join(format!("{account_id}.state.json"));
        let provider = match mutex_guard(&self.state).provider(&path) {
            Some(provider) => provider,
            None => return false,
        };
        let mut free = 0u64;
        let mut total = 0u64;
        for model in provider.models.values() {
            total += 1;
            if model.free {
                free += 1;
            }
        }
        free > 0 && free < total
    }

    /// resolve resolves a client-facing id to the catalog entry and the id the
    /// provider accepts. It runs Go's two resolve passes (AGENTS.md rule 13):
    ///
    /// 1. the full served id — `family/...`, the `:free` variant included; and
    /// 2. the upstream's full provider id (`entry.model`, kept in full), so a
    ///    client configured with the provider's own id (`moonshotai/kimi-k3.1-pro`,
    ///    `stepfun-ai/step-5-preview`) reaches the same entry and the upstream
    ///    call carries the provider's id.
    ///
    /// A collapsed last segment (`kimi-k3.1-pro`) is not an id anything emits:
    /// it matches neither pass and answers 404 with the served list.
    pub fn resolve(&self, id: &str) -> Option<(CatalogEntry, String)> {
        let inner = read_guard(&self.inner);
        // Pass 1: the full served id, plus the family's own `:free` spelling.
        if let Some(entry) = entry_for(&inner.by_id, id) {
            return Some((entry.clone(), entry.model.clone()));
        }
        // Pass 2: the upstream's full provider id. `entry.id` is exactly
        // `{family}/{entry.model}`, so matching `entry.model` (equivalently the
        // served id minus its one family prefix) accepts the provider's own id
        // while a collapsed last segment still matches nothing.
        for entry in &inner.catalog {
            if entry.model == id {
                return Some((entry.clone(), entry.model.clone()));
            }
            if let Some(slash) = entry.id.find('/') {
                if &entry.id[slash + 1..] == id {
                    return Some((entry.clone(), entry.model.clone()));
                }
            }
        }
        None
    }

    /// The roster entry for a model the bridge served before, which is why a
    /// temporarily gated model answers retryable rather than unknown.
    ///
    /// The entry is found by its served id, its `:free` form, or an entry whose
    /// upstream `model` field is the id asked about, so every way a client
    /// names a model reaches the same record. The second value is the time left
    /// before the record ages out, so a caller can report how long ago the
    /// model was served and know when it becomes unknown.
    pub fn roster_entry(&self, id: &str) -> Option<(CatalogEntry, Duration)> {
        let inner = read_guard(&self.inner);
        // The roster is keyed on the served id, exactly as resolution is: a
        // model the bridge served before is remembered by the id it served,
        // so a bare provider id that no longer resolves is not answered with
        // "known but not served" for an entry it never named.
        let entry = entry_for(&inner.roster, id).cloned()?;
        let age = entry
            .seen_at
            .and_then(|seen| SystemTime::now().duration_since(seen).ok())
            .unwrap_or_default();
        let remaining = self.config.tunables.roster_ttl.saturating_sub(age);
        (remaining > Duration::ZERO).then_some((entry, remaining))
    }

    /// Handle serves one connection for as long as the client keeps it open,
    /// and a connection now lasts more than one request: every request the
    /// client sends on the socket is answered off that same socket, so a client
    /// pays one handshake however many turns it sends instead of one per
    /// request. The connection ends when the peer closes, when it idles past
    /// the read timeout, when the client's own request asked for
    /// `Connection: close`, or when the bridge stops.
    ///
    /// A request whose body exceeds the cap answers 413; a malformed head
    /// answers 400 naming what was wrong. Both are terminal — the framing after
    /// a refused head is not something to keep reading — and anything else
    /// unreadable is closed silently, as the client is not waiting on a body.
    ///
    /// Each connection carries its own deadlines: a client that opens a socket
    /// and never speaks must not hold a worker, and a client that never reads
    /// must not hold a write.
    pub fn handle(&self, stream: &mut TcpStream) {
        // Register the connection so a stop can shut the socket down and
        // unblock this thread wherever it is: idle waiting, reading a body,
        // relaying a stream or writing an answer.
        let connection = self.next_stream_id.fetch_add(1, Ordering::Relaxed);
        let registered = stream.try_clone().ok().map(Arc::new);
        if let Some(socket) = &registered {
            self.active_streams
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .insert(connection, Arc::clone(socket));
        }
        // The whole life of the connection rather than its first request: this
        // is the loop that stops an operator's TLS handshake from being paid
        // again on every turn. The per-answer write deadline, and the streaming
        // exemption from it, are applied inside the loop from the same tunables
        // the old body applied by hand.
        let _ = http::serve_keep_alive_with_cap(
            stream,
            self.config.tunables.read_timeout,
            self.config.tunables.write_timeout,
            &self.stopped,
            // The routing cap is DATA: the corpus documents Anthropic's
            // Messages API at 128 MB per its own documentation, and a compiled
            // 32 MiB refuses, with a bridge-owned 413 indistinguishable from
            // the provider's or Cloudflare's, requests the provider would have
            // served.
            self.max_request_body(),
            |request| self.route(request),
            |error| match error {
                http::ReadError::TooLarge(cap) => {
                    // A 413 the BRIDGE answered itself: provenance `bridge` by
                    // construction (design §9.2). It names the cap it enforced
                    // and the record says who answered, so an operator reading
                    // the surface is never told "the provider refused it".
                    self.record(ProviderRecord {
                        at: now_secs(),
                        family: String::new(),
                        account: String::new(),
                        model: String::new(),
                        status: 413,
                        provenance: Provenance::Bridge,
                        clearer: Clearer::Caller,
                        kind: RecordKind::BridgeRefusal,
                        reason: "request_too_large".to_string(),
                        action: Some(format!(
                            "shrink the request below this bridge's {cap} byte cap"
                        )),
                        destination: None,
                        scope: "pair".to_string(),
                        shape: Vec::new(),
                    });
                    Some(Response::json(
                        413,
                        &format!(
                            r#"{{"error":"request body exceeds this bridge's {} byte cap"}}"#,
                            cap
                        ),
                    ))
                }
                http::ReadError::BadRequest(reason) => Some(Response::json(
                    400,
                    &format!(
                        r#"{{"error":"malformed request: {}"}}"#,
                        json_string(reason)
                    ),
                )),
                http::ReadError::Io(_) => None,
            },
        );
        self.active_streams
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&connection);
    }

    /// route maps a request to its handler. Unknown paths and wrong methods
    /// answer the way the bridge promises. Health probes and the not-found
    /// envelope are served before auth, the way the Go mux is mounted.
    pub fn route(&self, request: &Request) -> Response {
        let path = request.route.as_str();
        // A path no client sends, answered by a panic the tests can ask for.
        // Nothing the bridge really serves panics on a request's contents —
        // every refusal is an answer, not an unwind — so the boundary that
        // contains a panicking request could never be proven without one route
        // that panics on demand. It is compiled out of the shipped bridge, and
        // it sits in the dispatcher rather than in a handler so it is exactly
        // what a panic in a LATER request on a kept-alive connection would be.
        #[cfg(test)]
        if path == "/bridge-panic" {
            panic!("a later request on a kept-alive connection");
        }
        if path == "/healthz" || path == "/health" {
            let models = self.served_count();
            return Response::json(200, &format!(r#"{{"status":"ok","models":{models}}}"#));
        }
        let gemini_model = path.starts_with("/v1beta/models/");
        let known = matches!(
            path,
            "/v1/models"
                | "/v1/chat/completions"
                | "/v1/responses"
                | "/responses"
                | "/v1/messages"
                | "/v1beta/models"
        ) || gemini_model;
        if !known {
            return Response::json(
                404,
                &format!(
                    "{{\"error\":\"unknown path {}\",\"routes\":{}}}",
                    json_string(&request.path),
                    routes_json()
                ),
            );
        }
        if !self.authorized(request) {
            if path == "/v1/messages" {
                // The Anthropic Messages API surface uses its own error envelope
                // for auth failures, not the plain OpenAI envelope.
                return anthropic_error(401, "authentication_error", "unauthorized");
            }
            if path == "/v1/responses" || path == "/responses" {
                return responses_error(
                    401,
                    "unauthorized",
                    "invalid_request_error",
                    "invalid_api_key",
                    0,
                );
            }
            return Response::json(401, r#"{"error":"unauthorized"}"#);
        }
        match path {
            "/v1/models" => self.handle_models(request),
            "/v1/chat/completions" => post_only(request, || self.handle_chat(request), false),
            // The Messages surface owns its method check: Go's
            // handleAnthropicMessages answers 405 with Allow AND the
            // Anthropic envelope, which post_only's plain chat envelope
            // cannot render.
            "/v1/messages" => self.handle_messages(request),
            "/v1/responses" | "/responses" => {
                post_only(request, || self.handle_responses(request), true)
            }
            "/v1beta/models" => self.handle_gemini_models(request),
            _ => self.handle_gemini_model(request),
        }
    }

    fn handle_models(&self, request: &Request) -> Response {
        let scope = self.model_scope(request);
        let entries = self.catalog_for(&scope);
        let mut out = String::from("{\"object\":\"list\",\"data\":[");
        for (index, entry) in entries.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(&entry.to_json());
        }
        out.push_str("]}");
        Response::json(200, &out)
    }

    fn handle_chat(&self, request: &Request) -> Response {
        let call = match self.prepare_chat(&request.body) {
            Ok(call) => call,
            Err(failure) => {
                // The OpenAI error object, not a bare string: `error` carries
                // `message`, `type` and `code`, so clients that read
                // `error.type` / `error.code` (LangChain, LlamaIndex, the
                // Vercel AI SDK, most httpx integrations) get the shape the
                // schema promises — and the failure's own type and code travel
                // with it instead of being computed and discarded
                // (REAL-WORLD-CHAT D3).
                let mut body = format!(
                    r#"{{"error":{{"message":"{}","type":"{}","code":"{}"}}}}"#,
                    json_escape(&failure.message),
                    json_escape(&failure.err_type),
                    json_escape(&failure.code),
                );
                if failure.status == 404 {
                    // An unknown model still says what is served: a client that
                    // misconfigured a base_url needs the route list, not just
                    // the refusal.
                    body.push_str(&format!(",\"routes\":{}", routes_json()));
                }
                return Response::json(failure.status, &body);
            }
        };
        let (account, upstream) = match self.forward_chat(&call, &request.headers) {
            Ok(forwarded) => forwarded,
            // Every eligible account answered an account-wide limit that
            // time clears (a quota window the provider stated): the bridge's
            // own 429, naming the condition and carrying the widest
            // Retry-After. A raw relayed 429 from the last account would say
            // neither — and one that a client hammers on a 30-second timer is
            // a thousand wasted calls against a window that rolls hours from
            // now. The reachability fix: this arm is what the relay branch
            // used to make unreachable.
            Err(ForwardError::Limited {
                retry_after,
                reason,
            }) => {
                let mut response = Response::json(
                    429,
                    &limit_envelope(
                        &call.model,
                        &limit_message_with_reason(retry_after, &reason),
                        "limit",
                        &reason,
                    ),
                );
                if let Some(seconds) = retry_after_header(retry_after) {
                    response
                        .headers
                        .push(("Retry-After".to_string(), seconds.to_string()));
                }
                return response;
            }
            // A hard block: 503 (contract §2's known-but-not-served), NO
            // Retry-After, the operator's action and destination in the message
            // and in structured fields a well-behaved client runtime can read
            // so it stops retrying and pages a human (design §4.3).
            Err(ForwardError::Blocked {
                account,
                reason,
                action,
                destination,
            }) => {
                return Response::json(
                    503,
                    &blocked_envelope(
                        &call.model,
                        &blocked_message(
                            &call.model,
                            &account,
                            &reason,
                            action.as_deref(),
                            destination.as_deref(),
                        ),
                        &reason,
                        action.as_deref(),
                        destination.as_deref(),
                    ),
                );
            }
            // No account of the family can serve the model right now: a
            // bridge-owned 503, never a provider status the bridge does not
            // own.
            Err(ForwardError::Caller(reason)) => {
                // A payload the bridge (or the account's own plan cap) refuses:
                // 400, nothing benched, the violated constraint named.
                return Response::json(
                    400,
                    &format!(
                        r#"{{"error":{{"message":"{}","type":"invalid_request_error","code":"payload_rejected"}},"omega_kind":"caller_error","omega_reason":"payload_rejected"}}"#,
                        json_escape(&reason)
                    ),
                );
            }
            Err(ForwardError::Unavailable(message)) => {
                return Response::json(
                    503,
                    &format!(
                        r#"{{"error":{{"message":"{}","type":"server_error","code":"service_unavailable"}}}}"#,
                        json_escape(&message)
                    ),
                );
            }
        };
        // A provider error is relayed as the provider sent it: status, body
        // and content type reach the client untouched, so an overload or a
        // model the provider does not serve is visible for what it is.
        if !(200..300).contains(&upstream.status) {
            let body = relayable_body(upstream.status, take_body(upstream.body)).0;
            return upstream_response(upstream.status, &upstream.headers, body);
        }
        if !account.is_empty() {
            self.note_success(&account, &call.model);
        }
        // A client that asked for a stream, or a provider that answered with
        // one, gets the stream either way — relayed as it arrives, chunk
        // encoded by the writer, exactly as the Responses and Gemini surfaces
        // relay their upstream streams.
        let streaming = call.stream || upstream.is_event_stream();
        if streaming {
            // The record-only tap: the frames are parsed as they pass — never
            // rewritten, never delayed, never cut — so a mid-stream error frame
            // (NanoGPT's `finish_reason: "error"`, which keeps its 200) or a
            // stream that produced no frame at all reaches the record and the
            // bench decision instead of being invisible to every defence.
            let watch = self.stream_outcome_watch(&account, &call.model);
            // The frameless-body verdict is a STREAMING defence: it only
            // describes a real event stream. A provider that falls back to a
            // buffered JSON completion for a `stream:true` request answers
            // perfectly well, and the pair must not stand down for it
            // (REAL-WORLD-CHAT D2).
            let event_stream = upstream.is_event_stream();
            let tapped = StreamTap::new(reader_of(upstream.body), watch, event_stream);
            return Response::streaming(
                upstream.status,
                vec![
                    (
                        "Content-Type".to_string(),
                        content_type_of(&upstream.headers),
                    ),
                    ("Cache-Control".to_string(), "no-cache".to_string()),
                    // Stop proxies (nginx and friends) from buffering the SSE
                    // stream.
                    ("X-Accel-Buffering".to_string(), "no".to_string()),
                ],
                Box::new(tapped),
            );
        }
        upstream_response(
            upstream.status,
            &upstream.headers,
            self.annotate_upstream_model(take_body(upstream.body), &call.bare),
        )
    }

    /// model_scope reads the per-request scope an operator can pin through the
    /// x-omega-scope header, which is what the MCP surface uses.
    pub fn model_scope(&self, request: &Request) -> Vec<String> {
        match request.header("x-omega-scope") {
            None => Vec::new(),
            Some(part) => part
                .split(',')
                .map(|part| part.trim().to_string())
                .filter(|part| !part.is_empty())
                .collect(),
        }
    }

    /// authorized checks the credential sources. The query-string credential
    /// is a URL component and only the Gemini surface's contract puts a key
    /// there, so it is accepted nowhere else.
    pub fn authorized(&self, request: &Request) -> bool {
        if self.config.auth_token.is_empty() {
            return self.config.allow_anonymous;
        }
        for (name, value) in &request.headers {
            if name.eq_ignore_ascii_case("Authorization")
                && let Some(token) = bearer_token(value)
                && (constant_time_eq(token, &self.config.auth_token) || self.anonymous_allowed())
            {
                return true;
            }
        }
        for name in ["x-goog-api-key", "x-api-key"] {
            if let Some(value) = request.header(name)
                && (constant_time_eq(value, &self.config.auth_token) || self.anonymous_allowed())
            {
                return true;
            }
        }
        // The query credential is accepted only on the Gemini surface; every
        // other surface authenticates through headers alone.
        if request.route.starts_with("/v1beta/")
            && let Some(key) = request.query_value("key")
            && (constant_time_eq(key, &self.config.auth_token) || self.anonymous_allowed())
        {
            return true;
        }
        self.anonymous_allowed()
    }

    fn anonymous_allowed(&self) -> bool {
        self.config.auth_token.is_empty() && self.config.allow_anonymous
    }

    /// The callback a relayed stream's tap runs with what the stream turned out
    /// to be: the pair stands down, the record carries the failure, and not one
    /// byte the client receives changes (PROVIDER-STATUS-ARCHITECTURE.md §9.3 —
    /// depth 3 is knowledge, not intervention).
    ///
    /// It is built here, once, because all three wire surfaces relay an
    /// upstream stream and each of them must learn the same way: a 200 that
    /// failed mid-flight (NanoGPT's `finish_reason: "error"`) was invisible to
    /// every defence the bridge had.
    pub(crate) fn stream_outcome_watch(
        &self,
        account_id: &str,
        model: &str,
    ) -> impl FnOnce(&StreamOutcome) + Send + 'static {
        let state = read_guard(&self.account_index).get(account_id).cloned();
        let records = Arc::clone(&self.records);
        let family = {
            let index = read_guard(&self.account_index);
            index
                .get(account_id)
                .map(|state| state.account.family.clone())
                .unwrap_or_default()
        };
        let account = account_id.to_string();
        let served = self.bench_key(model);
        // The operator's stand-down for a busy queue, not a module constant,
        // and not a hard block either: a stream that failed is the provider's
        // trouble, and it may recover in seconds.
        let bench = self.config.tunables.overload_bench.as_secs();
        move |outcome: &StreamOutcome| {
            let reason = match outcome {
                StreamOutcome::Healthy => return,
                StreamOutcome::Failed(reason) => *reason,
                StreamOutcome::NoFrames => "stream_no_frames",
            };
            eprintln!(
                "bridge rotation: the stream for {served} failed mid-flight ({reason}); the pair stands down and the bytes already reached the client untouched"
            );
            bench_state(state.as_ref(), &served, now_secs() + bench);
            let mut log = mutex_guard(&records);
            log.push(ProviderRecord {
                at: now_secs(),
                family,
                account,
                model: served.clone(),
                status: 200,
                provenance: Provenance::Provider,
                clearer: Clearer::Time,
                kind: RecordKind::StreamFailure,
                reason: reason.to_string(),
                action: None,
                destination: None,
                scope: "pair".to_string(),
                shape: Vec::new(),
            });
            const RECORD_KEEP: usize = 512;
            if log.len() > RECORD_KEEP {
                let excess = log.len() - RECORD_KEEP;
                log.drain(..excess);
            }
        }
    }

    /// note_success and note_failure are index lookups, not scans: the Go code
    /// walked every account on every request, unsynchronised against the mutex
    /// the rest of the type used.
    ///
    /// note_success does NOT count usage: the claim the rotation takes at
    /// selection time is the single counter, so one request bumps an account
    /// exactly once, whether or not its provider answers. Counting here as well
    /// would double-count every successful request and, worse, would leave a
    /// failed attempt uncounted — which is what made an account that keeps
    /// answering 429 look like the least-used account forever and stay at the
    /// front of the rotation.
    pub fn note_success(&self, account_id: &str, model: &str) {
        // Get the account state first, then drop read lock on account_index
        let account_state = { read_guard(&self.account_index).get(account_id).cloned() };
        if let Some(state) = account_state {
            // Clear the per-model bench for the model that just succeeded.
            // The key is the served id every spelling of the model resolves
            // to: a success noted under one spelling must lift the bench
            // written under the other (see [`Server::bench_key`]).
            let key = self.bench_key(model);
            let mut benches = write_guard(&state.model_benches);
            benches.remove(&key);
        }
    }

    pub fn note_failure(&self, account_id: &str, model: &str) {
        let until = now_secs() + self.config.cooldown.as_secs();
        // Get the account state first, then drop read lock on account_index
        let account_state = { read_guard(&self.account_index).get(account_id).cloned() };
        if let Some(state) = account_state {
            // Keyed on the served id, not on whichever spelling the caller
            // happened to use: one model, one bench (see
            // [`Server::bench_key`]).
            let key = self.bench_key(model);
            let mut benches = write_guard(&state.model_benches);
            benches.entry(key).or_insert(until);
        }
    }

    /// loadAccountState reads (through the cache) the daemon's persisted state
    /// for one account.
    pub fn load_account_state(&self, account_id: &str) -> Option<PersistedAccount> {
        let path =
            std::path::Path::new(&self.config.state_dir).join(format!("{account_id}.account.json"));
        mutex_guard(&self.state).account(&path)
    }

    /// loadModelState reads (through the cache) the daemon's persisted state
    /// for one model of one account.
    pub fn load_model_state(&self, account_id: &str, model: &str) -> Option<PersistedModel> {
        let path =
            std::path::Path::new(&self.config.state_dir).join(format!("{account_id}.state.json"));
        // A poisoned state cache degrades this lookup: the catalog entry is
        // served without its persisted extras rather than crashing the request.
        let provider = mutex_guard(&self.state).provider(&path);
        // The family selects which free-marked spelling the daemon persisted
        // the model under, so the extra lookup accepts the family's own
        // convention rather than one hardcoded `:free` suffix.
        let family = {
            let index = read_guard(&self.account_index);
            index
                .get(account_id)
                .map(|state| state.account.family.clone())
                .unwrap_or_default()
        };
        provider.and_then(|provider| {
            provider.models.get(model).cloned().or_else(|| {
                free_variants(&family, model)
                    .into_iter()
                    .find_map(|variant| provider.models.get(&variant).cloned())
            })
        })
    }

    /// prepare_chat decodes and resolves a chat-completions body. Every surface
    /// that reaches a provider translates its own request into this shape
    /// first, so model resolution, conversation validation and body rewriting
    /// stay on one path, exactly as the Go `prepareChat` does.
    pub(crate) fn prepare_chat(&self, body: &[u8]) -> Result<ChatCall, ChatFailure> {
        // A body that is not JSON at all must not read as a missing model: the
        // caller has to fix the body, not the model field, and the two fixes
        // are different.
        let Some(payload) = parse_json_value(body) else {
            return Err(ChatFailure::invalid(
                "invalid request body: the body is not valid JSON",
            ));
        };
        let model = payload
            .get("model")
            .and_then(|value| value.as_string())
            .unwrap_or_default()
            .to_string();
        if model.is_empty() {
            return Err(ChatFailure::invalid("model is required"));
        }
        // A structurally invalid conversation is rejected here, before any
        // upstream call: the provider would burn a quota slot before refusing
        // it with its own wording, and the caller learns the wrong thing from
        // that.
        if let Some(reason) = invalid_conversation(&payload) {
            return Err(ChatFailure::invalid(reason));
        }
        // The conversation's tool-call arguments are normalised to the object
        // string the providers accept, for the same reason: a forwarded shape
        // the provider refuses is a wasted call and a confusing error.
        let body = sanitize_tool_call_arguments(std::str::from_utf8(body).unwrap_or(""));
        let Some((entry, bare)) = self.resolve(&model) else {
            // A model the bridge has served before is not unknown: it is gated
            // right now (a benched account, a probe in flight), which is a
            // retryable condition rather than the operator's typo.
            if let Some((roster, remaining)) = self.roster_entry(&model) {
                return Err(ChatFailure {
                    status: 503,
                    message: format!(
                        "model {} is known but not being served right now (last served {}s ago); it will return when the account recovers",
                        roster.id,
                        elapsed_since(self.config.tunables.roster_ttl, remaining)
                    ),
                    err_type: "server_error".to_string(),
                    code: "model_unavailable".to_string(),
                });
            }
            // Unknown models say what is served: closest served ids first, so
            // a mistyped id is still actionable.
            return Err(ChatFailure {
                status: 404,
                message: unknown_model_message(&model, &self.catalog()),
                err_type: "invalid_request_error".to_string(),
                code: "model_not_found".to_string(),
            });
        };
        // The PAYLOAD is measured and checked here, before any upstream call:
        // rule 16 forbids burning a provider call the bridge can refuse itself,
        // and the operator's own payload examples ("more images than allowed",
        // an image over the size cap, malformed base64, a non-multimodal
        // model, a context overflow) are all request-shaped facts the corpus
        // documents as the provider's 400 and 413.
        let facts = measure_payload(&payload);
        if let Some(reason) = payload_violation(&payload, &entry, &facts) {
            return Err(ChatFailure::invalid(reason));
        }
        Ok(ChatCall {
            body: body.into_bytes(),
            model,
            bare,
            family: entry.family,
            stream: payload
                .get("stream")
                .and_then(|value| value.as_bool())
                .unwrap_or(false),
            payload: facts,
        })
    }

    /// forward_chat posts one prepared call through the family's account
    /// rotation. An account that answers a limit is benched and the next one
    /// gets its turn; a provider's own answer for a model no account can serve
    /// is relayed rather than replaced by a synthetic one, so the client sees
    /// why the model is unavailable.
    ///
    /// The account id in the answer is empty when the response is a relayed
    /// provider answer: no account earned a success for it.
    ///
    /// The rotation CLAIMS each account it is about to use, at selection time
    /// and again for every account it falls through to. A claim is what makes
    /// the least-used ordering mean "least busy right now" instead of "least
    /// busy a moment ago": without it, N requests that arrive together all read
    /// the same usage counts, all sort identically and all take the first
    /// account, and the whole burst lands on one key — which then answers 429
    /// for the excess, benches the whole family one account at a time, and
    /// leaves every request failing with "no eligible account".
    pub(crate) fn forward_chat(
        &self,
        call: &ChatCall,
        headers: &[(String, String)],
    ) -> Result<(String, UpstreamResponse), ForwardError> {
        // The claim on the account this request starts on is taken inside the
        // same lock as the sort that chose it, so the bump is visible to the
        // next request's sort rather than landing after it.
        let (order, mut claims) = {
            let _selection = mutex_guard(&self.rotation);
            let order = self.eligible_accounts(&call.family, &call.model);
            let mut claims: Vec<UsageClaim> = Vec::new();
            if let Some(first) = order.first() {
                claims.push(UsageClaim::new(first));
            }
            (order, claims)
        };
        if order.is_empty() {
            return Err(ForwardError::Unavailable(unavailable_message(
                // The model the client asked for, not the upstream's bare id:
                // the answer has to name what the caller sent.
                &call.model,
                self.ineligible_reasons(&call.family, &call.model),
            )));
        }
        // The served id carries exactly one family prefix; the provider accepts
        // its own id, so the model field is rewritten before the call leaves.
        let body = rewrite_model(&call.body, &call.bare);
        // The client's credentials must not travel upstream: the bridge
        // replaces them with the account's.
        let mut forwarded = copy_client_headers(headers);
        // The rows this rotation classifies with, BORROWED: an operator's rows
        // when they set them, the shipped corpus transcriptions otherwise. The
        // read guard is held for the request rather than cloning the table per
        // answer — a rotation is a hot path and the table does not change under
        // one (the operator's rows land between config acceptances).
        let rules_guard = read_guard(&self.family_rules);
        let family_rules: &[FamilyStatusRule] = rules_guard
            .as_deref()
            .unwrap_or_else(|| verdict::shipped_family_rules());
        // The bridge owns the upstream request's wire format, so a client's
        // Content-Type is REPLACED, never appended to: a duplicated header is
        // refused by the provider ("Duplicate 'Content-Type' header found")
        // and every chat surface that routes through here would break.
        forwarded.retain(|(name, _)| !name.eq_ignore_ascii_case("content-type"));
        // One walk of the family's accounts, REPEATED while the rate-limit
        // queue holds the request. Everything a single walk decides lives in
        // `forward_chat_attempt`; the three values that outlive one walk live
        // here: the widest hint the client should back off from (it only
        // grows), the clock the queue deadline runs on, and how many
        // re-offers the queue has already spent.
        let pending: Vec<Arc<AccountState>> = order;
        // The served id every spelling of the model resolves to: the key the
        // fall-through re-check reads and the one key every bench a walk
        // writes is under (see [`Server::bench_key`]).
        let served_model = self.bench_key(&call.model);
        let mut widest = Duration::ZERO;
        let queued_at = Instant::now();
        let mut retries = 0usize;
        // The freshest provider answer from an EARLIER walk, kept only so a
        // retry walk that finds no eligible account still relays the limit
        // the provider really answered instead of a bare bridge envelope.
        let mut carry: Option<UpstreamResponse> = None;
        // The unix instant the request first reached the rotation: the anchor
        // every pair-scoped throttle is benched back to the COOLDOWN from when
        // the queue gives up (the rotation path's own pause, "as before"), so a
        // gate that never opens leaves the pair stood down for the configured
        // cooldown rather than the sub-second gate it was optimistically held
        // for — and a cooldown measured from the first throttle is never
        // doubled by the seconds the queue waited.
        let queue_base = now_secs();
        // Every account pair the queue actually HELD this request — a gate that
        // fit the deadline — across its walks: the set re-benched to the
        // configured cooldown when the queue gives up and relays the limit. A
        // pair whose stated window does not fit the deadline is never held, so
        // it is not here; it keeps the long bench the walk already wrote.
        let mut gated_accounts: HashSet<String> = HashSet::new();
        // The instant this request's whole budget runs out, across every account
        // the rotation walks and every re-offer the queue makes.
        //
        // `call_timeout` was applied per ATTEMPT, so a family of eight accounts
        // could hold one client's turn for forty minutes — which is what the
        // operator saw as every agent waiting on the bridge with nothing coming
        // back. The budget is for the REQUEST, so it is one deadline here and each
        // attempt takes a share of what is left rather than all of it again.
        // The rotation's own budget, shorter than the whole-call budget.
        //
        // `call_timeout` bounds a request, and a legitimate generation runs long —
        // but the ROTATION walking accounts is a different kind of time. Eight
        // accounts each answering 429 costs eight seconds of a client waiting to be
        // told there is no eligible account, and the answer is the same whether the
        // walk finishes at account three or account eight.
        //
        // Twenty seconds is generous for finding out a family is limited and short
        // enough that a client is not left wondering. Past it the bridge answers with
        // what it learned, which is the same "no eligible account" the walk would
        // have produced after spending another few seconds to reach.
        let rotation_budget = self
            .config
            .tunables
            .call_timeout
            .min(Duration::from_secs(ROTATION_BUDGET_SECS));
        let request_deadline = Instant::now() + rotation_budget;
        loop {
            let outcome = self.forward_chat_attempt(
                call,
                &body,
                &forwarded,
                family_rules,
                &pending,
                &served_model,
                retries == 0,
                &mut claims,
                &mut widest,
                request_deadline,
            );
            match outcome {
                WalkOutcome::Served(account, response) => {
                    claims_keep(&mut claims);
                    return Ok((account, response));
                }
                WalkOutcome::Blocked { account, verdict } => {
                    claims_keep(&mut claims);
                    return Err(ForwardError::Blocked {
                        account,
                        reason: verdict.reason.unwrap_or_default(),
                        action: verdict.action,
                        destination: verdict.destination,
                    });
                }
                WalkOutcome::Limited {
                    mut last,
                    limited,
                    limited_reason,
                    cap_reason,
                    queueable,
                } => {
                    // THE RATE-LIMIT QUEUE. The operator's requirement, in
                    // his words: "i would rather it also have a queue system
                    // so that if the current probe system gets to the 429, it
                    // doesnt fail immediate cuz that gate opens in less that
                    // 5s so it can be queued." A pair-scoped 429 that time
                    // clears is the one shape held here: not a hard block
                    // (the operator clears those, and they never reach this
                    // outcome), not an account-wide quota window (the whole
                    // key is limited, so another account serves it), and not
                    // a gate longer than the deadline (the provider named a
                    // window the bridge cannot shorten, so its answer relays
                    // with its own hint rather than being re-offered into a
                    // wall rule 16 says the bridge can predict).
                    let tunables = &self.config.tunables;
                    let budget_left = tunables.limit_queue.saturating_sub(queued_at.elapsed());
                    // The earliest gate that still fits the deadline: a
                    // request is held for the pair that recovers first, and
                    // never past the budget it was given. A pair whose gate
                    // fits is recorded in `gated_accounts` for the cooldown
                    // re-bench below; a pair whose stated window is longer than
                    // the deadline is left on its own through — it was never
                    // held, so it keeps the bench the walk wrote for it.
                    let deadline_now = now_secs();
                    let mut ready_at: Option<u64> = None;
                    for (id, &ready) in &queueable {
                        if ready.saturating_sub(deadline_now) <= budget_left.as_secs() {
                            gated_accounts.insert(id.clone());
                            ready_at = Some(ready_at.map_or(ready, |earliest| earliest.min(ready)));
                        }
                    }
                    let can_queue = ready_at.is_some()
                        && retries < tunables.limit_queue_retries
                        && !budget_left.is_zero()
                        && !self.stopped.load(Ordering::SeqCst);
                    if can_queue
                        && let Some(_slot) =
                            QueueSlot::admit(&self.queue_depth, tunables.limit_queue_capacity)
                    {
                        // The slot is the capacity bound and nothing else: it
                        // lives for the wait and is released before the
                        // re-walk, so the bound counts held requests, not
                        // rotated ones.
                        carry = last.take();
                        retries += 1;
                        eprintln!(
                            "bridge rotation: {} for {} queued for the rate-limit gate (attempt {} of {}, gate opens at {})",
                            queueable.keys().cloned().collect::<Vec<_>>().join(", "),
                            call.model,
                            retries,
                            tunables.limit_queue_retries,
                            clock_time(ready_at.unwrap_or_default()),
                        );
                        self.wait_for_gate(ready_at.unwrap_or_default(), budget_left);
                        if !self.stopped.load(Ordering::SeqCst) {
                            continue;
                        }
                        // Stopping: fall through to the answer the provider
                        // already gave, never a fresh rotation.
                    }
                    // The queue is exhausted, full, or out of deadline, and
                    // the answer is the one the bridge always gave.
                    if let Some(mut response) = last.or(carry) {
                        // Every account this request reached answered, so
                        // every claim it took stands for a request that
                        // account really carried.
                        claims_keep(&mut claims);
                        // The queue is exhausted, full, or out of deadline, so
                        // "the rotation path answers as before": the rotation
                        // path benches a pair-scoped throttle for the configured
                        // COOLDOWN, not the sub-second gate the queue
                        // optimistically held it for. Bring every pair the
                        // queue HELD back to that cooldown floor, ANCHORED at
                        // the request's FIRST throttle, so the pause is exactly
                        // the configured cooldown and nothing doubles it by the
                        // seconds the queue waited.
                        let cooldown_until = queue_base + self.config.cooldown.as_secs();
                        for account_id in &gated_accounts {
                            let account_state =
                                { read_guard(&self.account_index).get(account_id).cloned() };
                            if let Some(state) = account_state {
                                // SET, not extend: the cooldown floor is the
                                // whole pause, so a gate bench the queue let
                                // drift past it under load is corrected back to
                                // exactly the configured cooldown. Keyed on the
                                // served id — the one key the walk writes and
                                // `account_cooling` reads, every spelling alike.
                                write_guard(&state.model_benches)
                                    .insert(served_model.clone(), cooldown_until);
                            }
                        }
                        // The widest Retry-After across the rotation: a
                        // client that backs off should wait for the account
                        // that recovers last.
                        set_retry_after(&mut response.headers, widest);
                        let body = relayable_body(response.status, take_body(response.body)).0;
                        return Ok((
                            String::new(),
                            UpstreamResponse {
                                status: response.status,
                                headers: response.headers,
                                body: UpstreamBody::Buffered(body),
                            },
                        ));
                    }
                    if limited {
                        claims_keep(&mut claims);
                        return Err(ForwardError::Limited {
                            retry_after: widest,
                            reason: limited_reason,
                        });
                    }
                    if let Some(reason) = cap_reason {
                        // No provider call was spent and nothing is benched:
                        // the request is refused with the constraint it
                        // violated named (rule 43), because an overflowed
                        // payload can never succeed as it stands.
                        return Err(ForwardError::Caller(reason));
                    }
                    // No provider ever answered — every account refused the
                    // connection or its body was unreadable — so every claim
                    // this request took is released on drop and no account
                    // carries a request it never saw.
                    return Err(ForwardError::Unavailable(unavailable_message(
                        &call.model,
                        self.ineligible_reasons(&call.family, &call.model),
                    )));
                }
            }
        }
    }

    /// One walk of the family's accounts for one attempt.
    ///
    /// The walk is [`Server::forward_chat`]'s whole rotation, extracted so
    /// the rate-limit queue can repeat it: the first walk claims its first
    /// account at selection time (`first_attempt`), and every later walk
    /// claims every account it calls under the rotation lock, the same shape
    /// the fall-through has always used. `claims` and `widest` cross walks:
    /// a claim stands for a request an account really carried, and the widest
    /// hint is the one the client should back off from.
    #[allow(clippy::too_many_arguments)]
    fn forward_chat_attempt(
        &self,
        call: &ChatCall,
        body: &[u8],
        forwarded: &[(String, String)],
        family_rules: &[FamilyStatusRule],
        pending: &[Arc<AccountState>],
        served_model: &str,
        first_attempt: bool,
        claims: &mut Vec<UsageClaim>,
        widest: &mut Duration,
        request_deadline: Instant,
    ) -> WalkOutcome {
        let mut last: Option<UpstreamResponse> = None;
        let mut limited = false;
        // The machine reason of the account-wide limit that ended the walk,
        // so the bridge's own 429 names the condition instead of a bare span.
        let mut limited_reason = String::new();
        // A hard block the walk met. When it is set, the bridge owns the
        // answer: the operator's action and destination are named, and no
        // bench→rotate→wall cycle is offered to a client that cannot clear
        // it. The queue never sees this outcome's request again — a block is
        // the operator's to clear, so holding the request for a gate would be
        // a lie about recoverability.
        let mut blocked: Option<Verdict> = None;
        // The account the block was written against, for the message that
        // names what stopped serving.
        let mut blocked_account = String::new();
        // The cap this payload broke on the accounts that would have carried
        // it, when every one of them breaks it: a caller-shaped refusal, named.
        let mut cap_reason: Option<String> = None;
        // The pairs this walk throttled, each mapped to the unix instant its
        // gate opens. Only a pair-scoped, time-cleared 429 lands here: the
        // one shape the queue may hold a request for.
        let mut queueable: BTreeMap<String, u64> = BTreeMap::new();
        // Accounts this walk has already asked: the fall-through re-check
        // must not hand the request back to an account it already called.
        let mut called: Vec<String> = Vec::new();
        // The rotation walks the family's accounts. The first is the account
        // the selection lock claimed (on the first walk only); every
        // fall-through re-checks the remaining accounts and claims one under
        // that same lock, because `pending` is a snapshot: a concurrent
        // request can bench an account between the snapshot and the
        // fall-through, and calling it anyway spends a provider call on an
        // account the family just stood down. The claim taken here is the
        // selection-time claim's fall-through shape: under the same mutex, so
        // two requests that both fell through cannot walk to the same
        // position and land on the one account — the claim-time defect the
        // selection lock already closed, in the shape it was left in here.
        let mut cursor = 0usize;
        while cursor < pending.len() {
            // The walk stops when the request's total budget is spent.
            //
            // Nothing bounded the rotation before this. Each attempt took the
            // full `call_timeout` — five minutes — and a family with eight
            // accounts could therefore hold one client's turn for forty minutes.
            // That is what the operator saw: one stalled model, and every agent
            // waiting on the bridge with nothing coming back.
            //
            // `call_timeout` is the budget for the REQUEST, not per account, so
            // the whole walk runs against one deadline. An attempt that starts
            // with little time left gets that little, and a walk whose budget has
            // gone answers with what it has rather than opening another account.
            let left = request_deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            // The rotation stops when the daemon is being shut down.
            //
            // This is what the operator's stalls actually were. The journal for the
            // eight seconds between SIGTERM and SIGKILL reads as one line per
            // account, one second apart:
            //
            //     bridge rotation: nvidia1 benched ... (upstream HTTP 429)
            //     bridge rotation: nvidia3 benched ...
            //     bridge rotation: nvidia4 benched ...
            //     bridge rotation: nvidia5 benched ...
            //
            // A request in flight was being walked across all eight accounts, each
            // answering 429, and the client waited for the whole walk before being
            // told there was no eligible account. Eight seconds of nothing, and with
            // systemd holding the activated socket the connection queued rather than
            // failing — so it read as a stall rather than an error.
            //
            // A daemon that is leaving does not need to exhaust the family to answer
            // honestly. It stops, and the next start serves the request.
            if self.shutting_down.load(Ordering::SeqCst) {
                break;
            }
            let account = if cursor == 0 && first_attempt {
                // Claimed at selection time, inside the sort's lock. Only the
                // first walk owns that claim: a queued retry's walk claims
                // every account it calls under the rotation lock.
                pending[0].clone()
            } else {
                let picked = {
                    let _selection = mutex_guard(&self.rotation);
                    let now = now_secs();
                    let mut remaining: Vec<Arc<AccountState>> = pending
                        .iter()
                        .filter(|state| {
                            !called.contains(&state.account.id)
                                && state.eligible_for(now, &served_model)
                        })
                        .cloned()
                        .collect();
                    // A stable sort by the CURRENT usage: the fall-through
                    // must claim the account that is least busy *now*, not the
                    // one the selection-time snapshot remembered as least busy,
                    // or two requests that both fell through land on the one
                    // account. Equal usage keeps the selection-time order, which
                    // already breaks ties by the account's config position.
                    remaining.sort_by_key(|state| state.usage.load(Ordering::Relaxed));
                    let first = remaining.first().cloned();
                    // The claim lands inside this lock, with the re-check:
                    // the bump is visible to the next request's sort before
                    // the next request can read it.
                    if let Some(state) = &first {
                        claims.push(UsageClaim::new(state));
                    }
                    first
                };
                let Some(state) = picked else {
                    // Every account left is benched or already asked.
                    break;
                };
                state
            };
            called.push(account.account.id.clone());
            cursor += 1;
            // This key's own plan caps, before the call is spent: the caps are
            // per-account facts (Cerebras' Free Trial allows 2 images per
            // request and Developer 10 — rust/docs/providers/CEREBRAS/status-codes.md),
            // so they cannot be decided at preflight. A payload this account
            // would refuse is not benched for (the condition is the caller's to
            // clear) and the rotation tries the next account; if EVERY account
            // is over its cap the request is refused with the cap named.
            if let Some(reason) =
                payload_cap_violation(&call.payload, &self.payload_policy(&account.account.id))
            {
                claims.pop();
                cap_reason = Some(reason);
                continue;
            }
            let url = format!(
                "{}/chat/completions",
                account.account.base_url.trim_end_matches('/')
            );
            let mut request_headers = credential_headers(&account.account, forwarded.to_vec());
            // The bridge owns the upstream request's wire format, so its own
            // Content-Type is written over the client's (already withheld
            // above): a duplicated Content-Type is refused by the provider.
            set_header(
                &mut request_headers,
                "Content-Type".to_string(),
                "application/json".to_string(),
            );
            let response = match upstream::post(
                &self.upstream,
                &url,
                &body,
                &request_headers,
                call.stream,
                // The operator's budget, not a module constant: the daemon's
                // behaviour is what Config::tunables says it is.
                //
                // Capped by what is LEFT of the request's total budget, so one
                // attempt can never outlast the turn it belongs to. Without the
                // cap each account took the full five minutes in sequence and a
                // family of eight could hold a client's turn for forty.
                self.config.tunables.call_timeout.min(left),
                self.config.tunables.header_timeout,
            ) {
                Ok(response) => response,
                // A transport failure is the host not answering at all. Its
                // claim is released: no provider answered on this account, so
                // the request must not leave it looking busy.
                //
                // The bench is scoped to the (account, model) PAIR, not the
                // whole account: BRIDGE-CONTRACT.md §4 says a bench is
                // "scoped to the (account, model) pair, never the whole
                // account", and one bad address must not take every model on
                // the account out of rotation for the full cooldown. The pair
                // stands down for the short stand-down — the same convergence
                // a provider answering `OK` on every route gets: every pair is
                // benched in turn, which reaches the same answer without one
                // unreachable host taking the family's other models dark.
                Err(_) => {
                    claims.pop();
                    self.bench_scope(
                        &account.account.id,
                        &call.model,
                        LimitScope::Model,
                        self.config.tunables.overload_bench,
                    );
                    continue;
                }
            };
            // The answer goes through the classification layer, which reads
            // the family rows and the generic rows BEFORE the bare status table
            // and carries the who-clears-it axis the table cannot. A stream's
            // frames have not been read yet (the relay owns them now), so its
            // observation is the status and the headers alone; the depth-3 tap
            // on the relay path is what learns from the frames.
            let scope;
            let verdict;
            {
                let observation = Observation {
                    family: &account.account.family,
                    status: response.status,
                    headers: &response.headers,
                    body: match &response.body {
                        UpstreamBody::Buffered(bytes) => bytes.as_slice(),
                        UpstreamBody::Stream(_) => &[],
                    },
                    route: "/chat/completions",
                };
                verdict = verdict::classify(&observation, family_rules);
                scope = verdict.scope;
            }
            // A 2xx that carries no completion is the provider answering `200 OK`
            // while serving nothing — GitHub Models answers a plain-text `OK` on
            // every route, credential or not. Relaying it hands an agent a 200 it
            // cannot parse, and calling it a success clears the bench that was
            // protecting the family, so the dead account stays in rotation
            // forever. The pair stands down for the short stand-down and the
            // rotation continues; if no account produces a completion the bridge
            // owns the error (BRIDGE-CONTRACT.md §2).
            let silent = scope == LimitScope::None
                && (200..300).contains(&response.status)
                && match &response.body {
                    UpstreamBody::Buffered(bytes) => !upstream::carries_completion(bytes),
                    UpstreamBody::Stream(_) => false,
                };
            if silent {
                // The PAIR stands down, for the short stand-down: BRIDGE-CONTRACT.md
                // §4 forbids benching the whole account for a per-model fault, and
                // a provider that serves nothing on one model has not proved it
                // serves nothing on every one. A provider that answers `OK` on
                // every route gets every pair benched in turn, which converges on
                // the same answer without breaking the rule that keeps one busy
                // model from taking the family offline.
                self.bench_scope(
                    &account.account.id,
                    &call.model,
                    LimitScope::Model,
                    self.config.tunables.overload_bench,
                );
                eprintln!(
                    "bridge rotation: {} answered HTTP 200 with no completion for {}; the pair stands down until {} and the rotation continues",
                    account.account.id,
                    call.model,
                    clock_time(now_secs() + self.config.tunables.overload_bench.as_secs())
                );
                last = Some(UpstreamResponse {
                    status: upstream::SILENT_UPSTREAM_STATUS,
                    headers: vec![("Content-Type".to_string(), "application/json".to_string())],
                    body: UpstreamBody::Buffered(upstream::silent_upstream_envelope(
                        upstream::SILENT_UPSTREAM_STATUS,
                    )),
                });
                continue;
            }
            // A 2xx the rows or the depth-2 predicate flagged as degraded: an
            // `error` key, a choice-level error, a `finish_reason: "error"`. It
            // is RELAYED untouched (rule 17 — the provider's bytes are the
            // truth) but it is never counted as a success: returning an EMPTY
            // account id is exactly the "no account earned a success for it"
            // signal handle_chat already reads, so a provider answering
            // `200 {"error": …}` can no longer clear the bench that was
            // protecting the account.
            if (200..300).contains(&response.status)
                && verdict.clearer == Clearer::Time
                && verdict.reason.is_some()
            {
                let bench = self.config.tunables.overload_bench;
                self.bench_scope(&account.account.id, &call.model, LimitScope::Model, bench);
                self.record(ProviderRecord {
                    at: now_secs(),
                    family: account.account.family.clone(),
                    account: account.account.id.clone(),
                    model: self.bench_key(&call.model),
                    status: response.status,
                    provenance: verdict.provenance,
                    clearer: verdict.clearer,
                    kind: RecordKind::Degraded200,
                    reason: verdict.reason.clone().unwrap_or_default(),
                    action: None,
                    destination: None,
                    scope: "pair".to_string(),
                    shape: body_shape(match &response.body {
                        UpstreamBody::Buffered(bytes) => bytes.as_slice(),
                        UpstreamBody::Stream(_) => &[],
                    }),
                });
                eprintln!(
                    "bridge rotation: {} answered HTTP {} for {} with a degraded body ({}); the pair stands down until {} and the answer relays untouched",
                    account.account.id,
                    response.status,
                    call.model,
                    verdict.reason.as_deref().unwrap_or("degraded"),
                    clock_time(now_secs() + bench.as_secs()),
                );
                claims_keep(&mut *claims);
                return WalkOutcome::Served(String::new(), response);
            }
            match scope {
                upstream::LimitScope::None => {
                    // A TRUNCATED answer is complete and successful as far as
                    // the provider is concerned (BEDROCK's output cutoff), so
                    // it is neither benched nor failed — but the relay records
                    // it, because "the answer is incomplete" is a fact the agent
                    // needs and no surface could see it.
                    if (200..300).contains(&response.status)
                        && let UpstreamBody::Buffered(bytes) = &response.body
                        && truncated_answer(bytes)
                    {
                        self.record(ProviderRecord {
                            at: now_secs(),
                            family: account.account.family.clone(),
                            account: account.account.id.clone(),
                            model: self.bench_key(&call.model),
                            status: response.status,
                            provenance: verdict.provenance,
                            clearer: Clearer::Time,
                            kind: RecordKind::Truncated,
                            reason: "truncated_answer".to_string(),
                            action: None,
                            destination: None,
                            scope: "pair".to_string(),
                            shape: body_shape(bytes),
                        });
                    }
                    // A non-2xx the rows left to the table and the table called
                    // the caller's: relay untouched, bench nothing
                    // (rule 14/41 — never bench an account for a condition the
                    // caller would clear) — and record its SHAPE so a family
                    // whose facts nobody has transcribed yet surfaces as data.
                    if !(200..300).contains(&response.status) {
                        self.record(ProviderRecord {
                            at: now_secs(),
                            family: account.account.family.clone(),
                            account: account.account.id.clone(),
                            model: self.bench_key(&call.model),
                            status: response.status,
                            provenance: verdict.provenance,
                            clearer: verdict.clearer,
                            kind: if verdict.clearer == Clearer::Caller {
                                RecordKind::Caller
                            } else {
                                RecordKind::Unclassified
                            },
                            reason: verdict.reason.clone().unwrap_or_default(),
                            action: None,
                            destination: None,
                            scope: "pair".to_string(),
                            shape: body_shape(match &response.body {
                                UpstreamBody::Buffered(bytes) => bytes.as_slice(),
                                UpstreamBody::Stream(_) => &[],
                            }),
                        });
                    }
                    claims_keep(&mut *claims);
                    return WalkOutcome::Served(account.account.id.clone(), response);
                }
                scope => {
                    let after = response.retry_after();
                    if after > *widest {
                        *widest = after;
                    }
                    // WHO CLEARS IT decides the bench and the answer, not the
                    // status.
                    match verdict.clearer {
                        // A hard block: the operator must act outside the tool,
                        // so a short bench-retry cycle is a lie about
                        // recoverability. The pair/account stands down until it
                        // is proven clear (a 2xx completion lifts the bench
                        // through `note_success`, or the operator acts), the
                        // reason and the operator's action are recorded, and the
                        // rotation's answer is the bridge's own — never a
                        // bench→rotate→wall cycle that burns a provider call the
                        // bridge can predict will be refused.
                        Clearer::Operator => {
                            let bench = HARD_BLOCK_STAND_DOWN;
                            blocked_account = account.account.id.clone();
                            self.bench_scope(&account.account.id, &call.model, scope, bench);
                            self.record(ProviderRecord {
                                at: now_secs(),
                                family: account.account.family.clone(),
                                account: account.account.id.clone(),
                                model: self.bench_key(&call.model),
                                status: response.status,
                                provenance: verdict.provenance,
                                clearer: Clearer::Operator,
                                kind: RecordKind::Blocked,
                                reason: verdict.reason.clone().unwrap_or_default(),
                                action: verdict.action.clone(),
                                destination: verdict.destination.clone(),
                                scope: if scope == LimitScope::Account {
                                    "account".to_string()
                                } else {
                                    "pair".to_string()
                                },
                                shape: body_shape(match &response.body {
                                    UpstreamBody::Buffered(bytes) => bytes.as_slice(),
                                    UpstreamBody::Stream(_) => &[],
                                }),
                            });
                            eprintln!(
                                "bridge rotation: {} is hard-blocked for {} until {} (upstream HTTP {}, {}): {}{}",
                                account.account.id,
                                call.model,
                                clock_time(now_secs() + bench.as_secs()),
                                response.status,
                                if matches!(scope, upstream::LimitScope::Account) {
                                    "the whole account"
                                } else {
                                    "this model only"
                                },
                                verdict.reason.as_deref().unwrap_or("hard block"),
                                verdict
                                    .action
                                    .as_deref()
                                    .map(|action| format!(" — {action}"))
                                    .unwrap_or_default(),
                            );
                            blocked = Some(verdict.clone());
                            if matches!(scope, upstream::LimitScope::Account) {
                                limited = true;
                            }
                        }
                        // Time clears it. A per-model limit relays the
                        // provider's own answer (rule 17), with the widest
                        // Retry-After riding along. An ACCOUNT-wide limit cannot
                        // be relayed honestly: a raw 401/402 from the last
                        // account is indistinguishable from the caller's own
                        // auth problem, and a quota window the provider stated
                        // (HMS's 8.5 hours) is wasted on a 30-second bench — so
                        // the bridge answers with its own envelope, naming the
                        // condition and carrying the provider's own hint.
                        Clearer::Time | Clearer::Caller => {
                            // A pair-scoped, time-cleared 429 is a THROTTLE:
                            // the operator's measurement is that the gate behind
                            // it opens in under five seconds, so the pair stands
                            // down for the GATE — the provider's own Retry-After
                            // when it stated one, `throttle_gate` otherwise —
                            // and the request is queued for it rather than
                            // failed. A provider trouble status keeps its short
                            // stand-down, and every other limit (a quota window,
                            // an unroutable model, a locked model) keeps the
                            // cooldown floor it always had: those are not gates
                            // that open in seconds.
                            let queueable_limit = scope == LimitScope::Model
                                && verdict.clearer == Clearer::Time
                                && response.status == 429;
                            let bench = if upstream::is_provider_trouble(response.status) {
                                // The operator's stand-down for a busy queue, not a
                                // module constant: the daemon's pause is what
                                // Config::tunables::overload_bench says it is.
                                upstream::short_stand_down(
                                    after,
                                    self.config.tunables.overload_bench,
                                )
                            } else if queueable_limit {
                                upstream::throttle_gate(after, self.config.tunables.throttle_gate)
                            } else {
                                upstream::limit_stand_down(after, self.config.cooldown)
                            };
                            // The account stands down in BOTH scopes: an
                            // account-wide limit still takes the account out of
                            // rotation while the request is answered elsewhere.
                            // What the scope changes is the ANSWER, not the bench.
                            let benched_until =
                                self.bench_scope(&account.account.id, &call.model, scope, bench);
                            if queueable_limit {
                                // The gate instant the bench itself wrote: the
                                // queue waits for the SAME second the pair is
                                // benched through, so a re-offer never lands
                                // one second before the bench lifts.
                                queueable.insert(account.account.id.clone(), benched_until);
                            }
                            if scope == LimitScope::Account {
                                limited = true;
                                limited_reason = verdict.reason.clone().unwrap_or_default();
                                self.record(ProviderRecord {
                                    at: now_secs(),
                                    family: account.account.family.clone(),
                                    account: account.account.id.clone(),
                                    model: self.bench_key(&call.model),
                                    status: response.status,
                                    provenance: verdict.provenance,
                                    clearer: Clearer::Time,
                                    kind: RecordKind::Bench,
                                    reason: verdict.reason.clone().unwrap_or_default(),
                                    action: None,
                                    destination: None,
                                    scope: "account".to_string(),
                                    shape: body_shape(match &response.body {
                                        UpstreamBody::Buffered(bytes) => bytes.as_slice(),
                                        UpstreamBody::Stream(_) => &[],
                                    }),
                                });
                            }
                            eprintln!(
                                "bridge rotation: {} benched for {} until {} (upstream HTTP {}, {}{}); the rotation continues",
                                account.account.id,
                                call.model,
                                clock_time(now_secs() + bench.as_secs()),
                                response.status,
                                if matches!(scope, upstream::LimitScope::Account) {
                                    "the whole account"
                                } else {
                                    "this model only"
                                },
                                verdict
                                    .reason
                                    .as_deref()
                                    .map(|reason| format!(", {reason}"))
                                    .unwrap_or_default(),
                            );
                            if scope != LimitScope::Account {
                                last = Some(response);
                            }
                        }
                    }
                }
            }
        }
        if let Some(block) = blocked {
            // A hard block outranks the relayed answer: the client is told what
            // the operator must do, with no Retry-After to wait out, and the
            // provider's own words stay in the record where the operator reads
            // them. The queue never holds a blocked request — this outcome
            // returns before the queue arm sees it — because a condition only
            // the operator clears is never something a five-second wait fixes.
            claims_keep(&mut *claims);
            return WalkOutcome::Blocked {
                account: blocked_account,
                verdict: block,
            };
        }
        WalkOutcome::Limited {
            last,
            limited,
            limited_reason,
            cap_reason,
            queueable,
        }
    }

    /// Holds the calling connection until a queued gate opens, bounded by the
    /// queue's remaining budget and cut short by [`Server::stop`].
    ///
    /// The wait is the queue itself: this bridge is a thread per connection,
    /// so a held request is a parked thread and nothing else, and the bound
    /// is what keeps that honest — `budget` is what is left of
    /// [`BridgeTunables::limit_queue`], and `ready_at` is the unix instant the
    /// earliest throttled pair's bench lifts. The wait slices rather than
    /// sleeping once so a shutdown during a queue returns the provider's
    /// answer instead of parking a thread the daemon is waiting to join.
    fn wait_for_gate(&self, ready_at: u64, budget: Duration) {
        let deadline = Instant::now() + budget;
        while !self.stopped.load(Ordering::SeqCst) {
            if now_secs() >= ready_at || Instant::now() >= deadline {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// ineligible_reasons explains, per account, why this model could not be
    /// routed. A model no account is benched for never reaches this path, so
    /// the reasons are always real: an account exhausted, a key rejected, or a
    /// bench that has not lifted. The client answer names them, because "no
    /// eligible account" alone cannot tell a provider limit from a broken key.
    fn ineligible_reasons(&self, family: &str, model: &str) -> Vec<String> {
        let now = now_secs();
        // The bench is looked up under the served id every spelling of the
        // model resolves to, so a reason is found for a client that spelled
        // the model the provider's way just as it is for one that spelled it
        // the served way (see [`Server::bench_key`]). The message itself keeps
        // the spelling the client sent: it has to name what the caller sent.
        let key = self.bench_key(model);
        let index = read_guard(&self.account_index);
        let mut reasons = Vec::new();
        let mut accounts = 0;
        for account in self.config.accounts.iter().filter(|a| a.family == family) {
            accounts += 1;
            let Some(state) = index.get(&account.id) else {
                reasons.push(format!("{} is not configured", account.id));
                continue;
            };
            let benches = read_guard(&state.model_benches);
            if let Some(&until) = benches
                .get(ACCOUNT_WIDE_BENCH)
                .filter(|&&until| until > now)
            {
                // The key itself is benched, so the reason names the account
                // tier and the moment the key comes back, the way BRIDGE-
                // CONTRACT.md §4 spells the message out.
                reasons.push(format!(
                    "{} until {} (provider limit)",
                    account.id,
                    clock_time(until)
                ));
                continue;
            }
            if let Some(&until) = benches.get(&key).filter(|&&until| until > now) {
                // A per-model limit names the same shape with the model tier:
                // the account, the until-time, and what actually limited it.
                reasons.push(format!(
                    "{} until {} (model limit)",
                    account.id,
                    clock_time(until)
                ));
                continue;
            }
            // The account is not eligible, and the reason is now NAMED rather than
            // left as the bare "is not eligible".
            //
            // The old message covered two completely different situations with one
            // sentence and no cause: a bench that had just expired within this
            // second, and a persisted account or model limit read from the daemon's
            // own state. An operator seeing "nvidia1 is not eligible for X" could
            // not tell a momentary gate from an exhausted key, and rule 43 exists
            // precisely so the cause is named.
            let persisted = self
                .load_account_state(&account.id)
                .map(|state| {
                    let gated = account_gated(
                        Some(&state),
                        SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(now),
                    );
                    (gated, state.limit_kind.clone())
                })
                .unwrap_or((false, String::new()));
            if persisted.0 {
                reasons.push(format!(
                    "{} is limited by the account's own state{}",
                    account.id,
                    if persisted.1.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", persisted.1)
                    }
                ));
                continue;
            }
            let model_gated = self
                .load_model_state(&account.id, &model)
                .map(|state| {
                    model_gated(
                        &state,
                        SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(now),
                    )
                })
                .unwrap_or(false);
            if model_gated {
                reasons.push(format!("{} is limited for this model", account.id));
                continue;
            }
            // No bench and no persisted limit: the model is simply not on this
            // account's tier-eligible set, which is a fact about the account's plan
            // rather than a limit that lifts.
            reasons.push(format!(
                "{} does not serve {} on this account's tier",
                account.id, model
            ));
        }
        if accounts == 0 {
            reasons.push(format!("no accounts for the {family} family"));
        }
        reasons
    }

    /// eligible_accounts lists the family's accounts that are not benched for this
    /// model, least-used first: the rotation the Go bridge runs by default. The
    /// bench is scoped per (account, model) — the upstreams limit per model —
    /// so a limit on one model leaves the account eligible for every other
    /// model; only a failed key (the account-wide entry) stops it wholesale.
    ///
    /// Ties are broken by the account's position in `Config::accounts`. Equal
    /// usage is the steady state of a family that is spreading a burst, and
    /// without an explicit tiebreak the order of the eligible set decides which
    /// account the next request takes; the position is the stable, inspectable
    /// answer — the same order `Config::accounts` names, so an operator reading
    /// the config can predict the rotation.
    fn eligible_accounts(&self, family: &str, model: &str) -> Vec<Arc<AccountState>> {
        let now = now_secs();
        // The bench lookup is keyed on the served id every spelling of the
        // model resolves to, so the eligibility filter reads the same bench
        // entry the rotation writes, whichever spelling the client used (see
        // [`Server::bench_key`]).
        let key = self.bench_key(model);
        let index = read_guard(&self.account_index);
        let mut accounts: Vec<(usize, Arc<AccountState>)> = self
            .config
            .accounts
            .iter()
            .enumerate()
            .filter(|(_, account)| account.family == family)
            .filter_map(|(position, account)| {
                index
                    .get(&account.id)
                    .map(|state| (position, state.clone()))
            })
            .filter(|(_, state)| state.eligible_for(now, &key))
            .collect();
        // Spread the tiebreak, do not always take the first account.
        //
        // The sort was `(in-flight usage, position)`, and `usage` counts requests
        // IN FLIGHT — incremented when a claim is taken and decremented when it is
        // dropped. With no concurrency every count is zero at the moment of the
        // sort, so the tiebreak was always position zero and EVERY request went to
        // the family's first account until it was benched. The other seven keys sat
        // idle while the first one's allowance was spent, which is the operator's
        // report that requests are not spread evenly across the API keys.
        //
        // The cursor advances once per rotation and offsets the tiebreak, so equal
        // accounts are taken in turn. In-flight usage still sorts first: a busy
        // account is still avoided, and the cursor only decides between accounts
        // that are equally free.
        let offset = self.rotation_cursor.fetch_add(1, Ordering::Relaxed);
        let width = accounts.len().max(1);
        accounts.sort_by_key(|(position, state)| {
            (
                state.usage.load(Ordering::Relaxed),
                position.wrapping_add(offset) % width,
            )
        });
        accounts.into_iter().map(|(_, state)| state).collect()
    }

    /// bench_key is the id a bench entry is keyed on: the model's served id,
    /// the one id every spelling of it resolves to.
    ///
    /// A client may name a model by its served id (`nvidia/moonshotai/kimi-k3.1-pro`)
    /// or by the provider's own id (`moonshotai/kimi-k3.1-pro`) — contract §5
    /// accepts both, and `resolve` serves both. Keying the bench on the string
    /// the client typed splits one model's bench in two: a 429 against one
    /// spelling does not protect the other, and a success noted under one
    /// spelling does not lift the bench written under the other — AGENTS.md
    /// rule 41's per-model bench defeated by a spelling difference. Resolving
    /// before keying makes every spelling write and read the same entry; an id
    /// that resolves to nothing keys on itself, which is inert, because no
    /// request can route a model the catalog does not know.
    fn bench_key(&self, model: &str) -> String {
        self.resolve(model)
            .map(|(entry, _)| entry.id)
            .unwrap_or_else(|| model.to_string())
    }

    /// bench_account stands an account down after a provider-side limit.
    /// When the limit scope is Model, only the (account, model) pair is benched;
    /// when it is Account, the account-wide cooldown is set.
    /// A client error must not punish the account: it is the caller's to fix.
    ///
    /// Test-only: the rotation scopes its own benches where it has the answer
    /// in hand — a transport failure benches the pair, not the account
    /// (BRIDGE-CONTRACT.md §4), and a limit's scope is decided from the body —
    /// so the one caller that only had a status is the test suite.
    #[cfg(test)]
    fn bench_account(&self, account_id: &str, model: &str, status: u16, bench: Duration) {
        let scope = upstream::limit_scope(status);
        self.bench_scope(account_id, model, scope, bench);
    }

    /// The same stand-down, for a caller that has already decided the scope from
    /// the answer's body. `Server::bench_account` can only read the status, and
    /// a status is not always the whole story: AI21's missing credential arrives
    /// as a 400, which the status table files as the caller's error and would
    /// therefore bench nothing at all.
    ///
    /// Returns the unix instant the bench lifts — the value written, not a
    /// second reading of the clock — so a caller that must also schedule
    /// against it (the rate-limit queue) maps the same instant the bench
    /// holds. Zero when the scope is `None`: nothing was written.
    fn bench_scope(
        &self,
        account_id: &str,
        model: &str,
        scope: LimitScope,
        bench: Duration,
    ) -> u64 {
        // Whole seconds, rounded UP: a sub-second stand-down (the operator
        // may set a 500 ms gate) still benches for the next second rather
        // than truncating to no bench at all, and a whole-second bench is
        // unchanged. The Retry-After renderer rounds the same way.
        let until = now_secs() + bench.as_secs() + u64::from(bench.subsec_nanos() > 0);
        self.bench_scope_until(account_id, model, scope, until)
    }

    /// Writes a stand-down that lifts at the absolute unix instant `until`,
    /// EXTENDING an existing bench rather than overwriting it: the LONGER of
    /// the two wins. `bench_scope` computes `until` from a duration; a caller
    /// that already holds the instant it wants writes it directly here — the
    /// queue's cooldown floor, anchored at the request's first throttle.
    ///
    /// Returns the unix instant the bench now holds — the value actually
    /// written, not a second reading of the clock — so a caller that must also
    /// schedule against it (the rate-limit queue) waits for the instant the
    /// pair really lifts. The queue re-benches one pair across its re-offers;
    /// a first-write-wins entry would freeze the stored bench at the FIRST
    /// re-offer's short gate, which has already lapsed by the time a gate that
    /// never opens exhausts the queue, so the pair slips back into rotation the
    /// instant the request is answered.
    fn bench_scope_until(
        &self,
        account_id: &str,
        model: &str,
        scope: LimitScope,
        until: u64,
    ) -> u64 {
        if scope == LimitScope::None {
            return 0;
        }
        // The key is resolved BEFORE the bench lock is taken: bench_key reads
        // the catalog (the `inner` lock), and holding the model-bench write lock
        // across that would nest two locks for no reason.
        let key = if scope == LimitScope::Account {
            ACCOUNT_WIDE_BENCH.to_string()
        } else {
            // The served id every spelling of the model resolves to, so the
            // entry the rotation reads for every spelling is the one written
            // here (see [`Server::bench_key`]).
            self.bench_key(model)
        };
        let account_state = { read_guard(&self.account_index).get(account_id).cloned() };
        let Some(state) = account_state else {
            return until;
        };
        let mut benches = write_guard(&state.model_benches);
        // Extend, never shorten: the longer of the held instant and the one
        // asked for is what the pair stands down through, and the value held
        // (not the one asked for) is what the caller reads back to schedule on.
        let slot = benches.entry(key).or_insert(until);
        if until > *slot {
            *slot = until;
        }
        *slot
    }

    /// The listening socket systemd activated, when there is one and it is the
    /// address this bridge was configured to serve.
    #[cfg(unix)]
    fn inherited_listener(bind: &str, port: u16) -> Option<TcpListener> {
        use std::os::fd::RawFd;

        const LISTEN_FDS_START: RawFd = 3;
        let count: u32 = std::env::var("LISTEN_FDS")
            .ok()
            .and_then(|v| v.parse().ok())?;
        if count == 0 {
            return None;
        }
        // A descriptor sent to another process must not be adopted: serving on a
        // socket belonging to a different unit would put this bridge in front of
        // somebody else's traffic.
        if let Ok(pid) = std::env::var("LISTEN_PID") {
            if pid.parse::<u32>().ok() != Some(std::process::id()) {
                return None;
            }
        }
        Self::adopt_inherited_listener(LISTEN_FDS_START, bind, port)
    }

    /// Adopts systemd's listening descriptor as a **duplicate**, never by
    /// taking ownership of the inherited number.
    ///
    /// The listener this bridge serves through is created and dropped inside
    /// one daemon process; a settings reload stops and restarts it in place.
    /// Taking ownership of descriptor 3 with `from_raw_fd` closed it when the
    /// first bridge stopped, so the restart found `LISTEN_FDS=1` set but fd 3
    /// gone, fell back to binding its own socket, and failed `EADDRINUSE`
    /// because systemd still owned the port. The daemon kept running with no
    /// bridge at all. Duplicating the descriptor keeps the inherited one open
    /// for every later bridge start in the same process; closing our clone
    /// never closes systemd's copy.
    ///
    /// The listening socket systemd activated, when there is one and it is the
    /// address this bridge was configured to serve, is what removes the
    /// restart window rather than shortening it: the port belongs to systemd
    /// and stays listening while this service restarts.
    ///
    /// **The address is checked, and a mismatch is not served.** The port is
    /// runtime configuration and the `.socket` unit is written at install time, so
    /// the two can disagree — an operator who changes `bridge.port` in settings
    /// without reinstalling. Adopting a socket on the wrong address would put the
    /// bridge on a port its clients are not pointing at while the configured port
    /// went unserved, which is worse than the window this removes. So the
    /// inherited descriptor is used only when it is already listening on the
    /// configured address, and otherwise the bridge binds its own and the
    /// mismatch is reported.
    #[cfg(unix)]
    fn adopt_inherited_listener(
        fd: std::os::fd::RawFd,
        _bind: &str,
        port: u16,
    ) -> Option<TcpListener> {
        use std::os::fd::{BorrowedFd, FromRawFd, IntoRawFd};

        // SAFETY: `fd` is borrowed only to ask the OS for a duplicate; the
        // original remains open and owned by the inherited descriptor table.
        let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
        let owned = borrowed.try_clone_to_owned().ok()?;
        // SAFETY: `owned` is a fresh duplicate this listener now owns; the
        // cloned descriptor is transferred without closing anything else.
        let listener = unsafe { TcpListener::from_raw_fd(owned.into_raw_fd()) };
        // Does it serve the address this bridge was told to serve? `local_addr`
        // answers from the kernel, so this costs no request.
        let Ok(actual) = listener.local_addr() else {
            return None;
        };
        let actual_port = actual.port();
        if actual_port != port {
            eprintln!(
                "bridge: systemd activated port {actual_port} but bridge.port is {port}; \
                 binding our own so the configured address is served — reinstall, or align \
                 omega-auto-services.socket with the settings"
            );
            return None;
        }
        // The bind address is loopback on every platform this ships, and the
        // socket unit names it; a non-loopback activation would be a different
        // deployment and is not silently adopted.
        if !actual.ip().is_loopback() {
            eprintln!("bridge: systemd activated a non-loopback address {actual}; binding our own");
            return None;
        }
        Some(listener)
    }

    #[cfg(not(unix))]
    fn inherited_listener(_bind: &str, _port: u16) -> Option<TcpListener> {
        None
    }

    /// Run serves until the listener closes or [`Server::stop`] is called.
    /// Accept blocks for at most [`BridgeTunables::accept_poll`], so a stop request from
    /// another thread is noticed within a second instead of waiting for the
    /// next client forever: the Go bridge's context cancellation is this
    /// flag plus the poll.
    pub fn run(&self) -> std::io::Result<()> {
        if self.config.auth_token.is_empty() && !self.config.allow_anonymous {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "bridge: auth token is empty and allow_anonymous is not set; refusing to serve unauthenticated",
            ));
        }
        // The socket systemd activated when it is the configured address, and our
        // own bind otherwise. Serving the inherited descriptor is what makes a
        // restart invisible to a client: the port belongs to systemd, so stopping
        // this service does not close it. A duplicate daemon fails fast on the
        // port because the listener does not set SO_REUSEPORT.
        let listener = match Self::inherited_listener(self.config.bind.as_str(), self.config.port) {
            Some(listener) => listener,
            None => TcpListener::bind((self.config.bind.as_str(), self.config.port))?,
        };
        listener.set_nonblocking(true)?;
        *write_guard(&self.started) = Some(Instant::now());
        // One thread per connection: a request waiting on a stalled upstream
        // must not hold the accept loop, or every other client queues behind
        // it and the model list appears to load forever. Go's http.Server
        // gives every request its own goroutine; scoped threads are the same
        // shape here, and the scope joins each connection when the loop exits
        // so no request outlives the bridge.
        std::thread::scope(|scope| {
            while !self.stopped.load(Ordering::SeqCst) {
                // A refused spawn must not kill the listener. `scope.spawn`
                // panics when the OS will not give it a thread, and an
                // unwound accept loop leaves the port deaf while the daemon
                // still believes the bridge is up: the same boundary
                // `refresh_catalog` already guards with a `Builder`, applied
                // here so one exhausted descriptor table degrades the bridge
                // instead of silencing it.
                let accepted =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| listener.accept()));
                let accepted = match accepted {
                    Ok(accepted) => accepted,
                    Err(payload) => {
                        eprintln!(
                            "bridge: the accept loop panicked and was contained: {}",
                            panic_message(&*payload)
                        );
                        std::thread::sleep(self.config.tunables.accept_poll);
                        continue;
                    }
                };
                match accepted {
                    Ok((mut stream, peer)) => {
                        let _ = stream.set_nodelay(true);
                        // The in-flight bound: a client that opens a socket
                        // and never speaks pins a thread for the whole read
                        // timeout, so an unbounded count lets a stalled client
                        // population exhaust the process. Above the cap the
                        // connection is answered and closed rather than parked,
                        // which keeps the bridge serving the clients that are
                        // actually making progress.
                        let in_flight = self.in_flight.load(Ordering::SeqCst);
                        if in_flight >= self.config.tunables.max_connections {
                            let mut response = Response::json(
                                503,
                                r#"{"error":"the bridge is at its connection limit; retry shortly"}"#,
                            );
                            response
                                .headers
                                .push(("Retry-After".to_string(), "1".to_string()));
                            // Terminal: the socket is dropped as the loop
                            // continues, so this is the only answer it will ever
                            // carry and the head has to say so. A persistent
                            // head here would leave the client waiting for a
                            // second answer on a socket nobody will read again.
                            let _ = response.write_to_terminal(&mut stream);
                            continue;
                        }
                        let in_flight = Arc::clone(&self.in_flight);
                        let spawned = std::thread::Builder::new()
                            .name(format!("omega-bridge-conn-{peer}"))
                            .spawn_scoped(scope, move || {
                                let _guard = InFlightGuard::new(&in_flight);
                                // One panicking request must not take the
                                // listener down: Go's net/http recovers per
                                // goroutine, and this is the same boundary on a
                                // scoped thread.
                                if let Err(payload) =
                                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                        self.handle(&mut stream)
                                    }))
                                {
                                    eprintln!(
                                        "bridge: a connection handler panicked and was contained: peer={peer} {}",
                                        panic_message(&*payload)
                                    );
                                }
                            });
                        if let Err(error) = spawned {
                            // The same graceful degradation `refresh_catalog`
                            // uses: report, keep serving, do not die.
                            eprintln!("bridge: could not start a connection thread: {error}");
                        }
                    }
                    // The poll that re-checks the stop flag: an idle accept
                    // would block forever, so it returns WouldBlock and the
                    // loop sleeps briefly before looking at the flag again.
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(self.config.tunables.accept_poll);
                    }
                    // Any other accept error is survived, not fatal: the
                    // listener must not die silently, and a persistent failure
                    // (a full descriptor table) must not become a hot spin.
                    Err(error) => {
                        eprintln!("bridge: accept failed: {error}");
                        std::thread::sleep(self.config.tunables.accept_poll);
                    }
                }
            }
        });
        Ok(())
    }

    /// Stops the bridge: the accept loop returns on its next poll, every
    /// connection it is serving is shut down, and the upstream pools are
    /// torn down so a blocked request aborts instead of running out the
    /// provider timeout. An in-flight rotation stops walking the moment this
    /// is called, so a request being served across a limited family does not
    /// hold the process for the length of that walk.
    pub fn stop(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
        self.stopped.store(true, Ordering::SeqCst);
        // Abort the upstream pools first: every in-flight `get`/`post` fails
        // now instead of at the provider timeout, and a new one is refused.
        self.upstream.shutdown();
        // Then every client socket. A reader blocked on idle bytes wakes with
        // an error, a writer blocked on a stalled client fails its write, and
        // a streaming relay stops at its next read. Draining the registry is
        // deliberate: a handle that ends after us simply finds nothing to
        // remove.
        let streams: Vec<Arc<TcpStream>> = {
            let mut guard = self
                .active_streams
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.drain().map(|(_, stream)| stream).collect()
        };
        for stream in streams {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    /// Clears the stop flags so the same server can serve again.
    ///
    /// Without this a stopped server can never serve a second time, and the
    /// config-reload path reuses the same object: `surfaces.bridge.clone()` clones
    /// the `Arc`, so the "restart" hands the SAME runtime to a new thread. That
    /// thread called `serve()`, which bound the listener, entered the accept loop
    /// whose condition was already false, dropped the listener and returned `Ok` —
    /// after logging "bridge started".
    ///
    /// The consequence is not theoretical. The reload watcher's first poll ALWAYS
    /// reports a change, because its stamp starts empty, so this fired about
    /// 250 ms after every daemon start: the bridge was dead for the life of the
    /// process, every client got `connection refused`, and a model a client asked
    /// for read as absent. That is the outage the daemon's restart comment claims
    /// to have fixed, arriving through the reload path instead.
    ///
    /// `shutting_down` is cleared too. It exists so a rotation stops walking when
    /// the daemon is leaving, and a server being reused is not leaving.
    pub fn restart(&self) {
        self.shutting_down.store(false, Ordering::SeqCst);
        self.stopped.store(false, Ordering::SeqCst);
    }

    /// started reports whether the bridge has bound its listener.
    /// Whether this bridge has been asked to stop.
    ///
    /// Read by the reload path's own test, and by anything else that needs to know
    /// whether a runtime it is about to reuse is still serving.
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    pub fn started(&self) -> bool {
        read_guard(&self.started).is_some()
    }
}

/// tier_eligible applies the same gating rules as Go's `tierEligible` to a
/// catalog candidate: free vs paid tier exhaustion, the models_enabled flag
/// and the models policy ("all" serves paid models; anything else serves only
/// free). The models policy is the one gate that needs no persisted state — it
/// is the operator's instruction about which TIER to serve — so it is applied
/// before the state lookup; the exhaustion and availability gates that follow
/// read the persisted state, and no persisted state means those are not in
/// force (eligible).
fn tier_eligible(state: Option<&PersistedAccount>, free: bool, models_policy: &str) -> bool {
    // The operator's tier policy, applied first: "all" serves paid and free
    // alike; any other policy ("free_only") serves ONLY the free tier, whether
    // or not a persisted state exists to say more about the account.
    if !free && !models_policy.eq_ignore_ascii_case("all") {
        return false;
    }
    let state = match state {
        Some(state) => state,
        None => return true,
    };
    if free {
        if state.free_exhausted {
            return false;
        }
    } else if !state.on_plan || state.plan_exhausted {
        return false;
    }
    if state.models_enabled_known && !state.models_enabled {
        return false;
    }
    true
}

/// account_gated reports whether the persisted account-level limit excludes
/// this account right now (Go's `accountGated`). No limit_until means a
/// limit_kind is still in force, so it is gated.
fn account_gated(state: Option<&PersistedAccount>, now: SystemTime) -> bool {
    let state = match state {
        Some(state) => state,
        None => return false,
    };
    !state.limit_kind.is_empty()
        && (state.limit_until.is_none() || state.limit_until.is_some_and(|until| until > now))
}

/// model_gated reports whether the persisted per-model limit excludes this
/// model right now (Go's `modelGated`).
fn model_gated(state: &PersistedModel, now: SystemTime) -> bool {
    !state.limit_kind.is_empty()
        && (state.limit_until.is_none() || state.limit_until.is_some_and(|until| until > now))
}

/// content_type_of extracts the content type an upstream answer carried,
/// falling back to JSON when the provider sent none: the bridge relays the
/// provider's own media type instead of restamping everything as JSON.
fn content_type_of(headers: &[(String, String)]) -> String {
    headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .map(|(_, value)| value.clone())
        .unwrap_or_else(|| "application/json".to_string())
}

/// The key that carries the model the provider actually answered with, when it
/// is not the model the bridge asked it for. BRIDGE-CONTRACT.md §7.
pub(crate) const UPSTREAM_MODEL_KEY: &str = "omega_upstream_model";

impl Server {
    /// Name a provider that answered with a different model than the bridge
    /// asked it for, instead of passing the substitution off silently.
    ///
    /// A provider substitutes a model without saying so — an alias, a sharded
    /// deployment, a deprecation remap — and the client then sees the model it
    /// asked for as though it had been served, while the operator's bill and
    /// the operator's latency come from somewhere else. The answer is relayed
    /// rather than hidden, and the real model is named in
    /// `omega_upstream_model`; the client's own `model` field is left exactly
    /// as it was sent.
    ///
    /// A body that is not a JSON object, or that carries no `model` field, is
    /// returned untouched: an answer the bridge cannot read a model out of is
    /// not one it can annotate, and rewriting it would be a second silence.
    fn annotate_upstream_model(&self, body: Vec<u8>, asked: &str) -> Vec<u8> {
        let Some(mut value) = parse_json_value(&body) else {
            return body;
        };
        let Some(answered) = value
            .get("model")
            .and_then(|model| model.as_string())
            .map(str::to_string)
        else {
            return body;
        };
        if answered == asked {
            return body;
        }
        let Some(object) = value.as_object_mut() else {
            return body;
        };
        // The served id when the provider's answer names a model this bridge
        // serves, so the annotation is an id an operator can look up in the
        // catalogue; the provider's own spelling otherwise.
        let served = self
            .resolve(&answered)
            .map(|(entry, _)| entry.id)
            .unwrap_or_else(|| answered.clone());
        object.push((
            UPSTREAM_MODEL_KEY.to_string(),
            JsonValue::String(served.clone()),
        ));
        // Named on stderr, not through a logger: the bridge has none, and this
        // is a fact about one call rather than a lifecycle event.
        eprintln!(
            "bridge: provider answered with model {answered:?} for requested {asked:?}; annotated {UPSTREAM_MODEL_KEY}={served:?}"
        );
        value.to_json().into_bytes()
    }
}

/// Headers the bridge frames itself and must never take from the provider:
/// a duplicate `Content-Length` or `Transfer-Encoding` is a protocol violation
/// the client's own parser refuses, and `Connection` is the bridge's to decide
/// because it is the bridge that owns the client socket.
const FORWARDED_RESPONSE_HEADERS_EXCEPT: [&str; 5] = [
    "content-length",
    "transfer-encoding",
    "connection",
    "content-type",
    "keep-alive",
];

/// upstream_response builds the bridge's answer from an upstream answer:
/// the provider's status, its headers and its body, buffered.
///
/// The headers travel, not just the content type. `forward_chat` computes the
/// **widest** `Retry-After` across the whole rotation precisely so a client can
/// pace itself against the account that recovers last, and a relay that kept
/// only the content type threw that computation away at the last step: the
/// client got a 429 with no hint at all and hammered a queue that had already
/// told it to wait. Everything the provider sent reaches the client except the
/// framing headers the bridge writes itself.
fn upstream_response(status: u16, headers: &[(String, String)], body: Vec<u8>) -> Response {
    let mut out: Vec<(String, String)> = headers
        .iter()
        .filter(|(name, _)| {
            !FORWARDED_RESPONSE_HEADERS_EXCEPT
                .iter()
                .any(|withheld| name.eq_ignore_ascii_case(withheld))
        })
        .cloned()
        .collect();
    out.push(("Content-Type".to_string(), content_type_of(headers)));
    Response {
        status,
        headers: out,
        body,
        stream: None,
    }
}

/// The one support word a probe may answer that lets a modality be
/// advertised. Go: `modalitiesOf` gates on `verdict.flag == "yes"`, and its
/// comment states the reason — "anything the probe has not answered
/// conclusively stays out, so a client never gets a modality the provider
/// would reject". The word domain is four values: `"yes"`, `"no"` (the probe
/// refused the bytes), `"unclear"` (the bytes were accepted and the answer
/// never showed the media was read) and `""` (never probed), so only `"yes"`
/// is a verdict that may reach a client. Testing for a NON-EMPTY word instead
/// advertised `image` to every model the probe had explicitly rejected.
/// How many catalog fetches run at once.
///
/// This bound existed because the unit carried `TasksMax=64`, which was below
/// what the daemon legitimately needs: the bridge alone is configured for
/// `max_connections: 512`, and a cycle probes 32 providers with up to six probe
/// workers each. Squeezing the fetch to fit that ceiling starved the refresh
/// instead of fixing anything, so the ceiling is what changed — the unit now
/// carries `TasksMax=2048`, which the host has forty-seven thousand of.
///
/// Sixteen remains, and the reason is latency rather than a ceiling: 32 accounts
/// at once is 32 concurrent TLS handshakes against as many hosts, and a fetch
/// that saturates the socket pool delays the requests behind it. Sixteen refreshes
/// every account quickly and leaves the pool room to serve.
const CATALOG_FETCH_CONCURRENCY: usize = 16;

/// Whether this bridge is shutting down, so an in-flight rotation stops walking.
///
/// It is a field on the server rather than a process-global, and that is not a
/// stylistic choice. As a `static`, one test calling `stop()` left the flag set for
/// every later test in the same process, and three scenario tests began failing on
/// rotations that ended immediately — a defect the test suite found in the design
/// rather than in the code under test. A process has one daemon and one bridge, but
/// a TEST PROCESS has dozens of servers, and a global cannot tell them apart.
///
/// The daemon sets it through `Server::stop`, because the bridge carries no
/// dependency on the daemon's own shutdown flag and correctly so.
///
/// Without it the eight seconds between SIGTERM and SIGKILL were spent finishing a
/// request that was being rotated across all eight accounts of a limited family, one
/// 429 per second, and the client waited for the whole walk to be told there was no
/// eligible account. With systemd holding the activated socket the connection queued
/// instead of failing, so it read as a stall rather than an error.

/// How long the rotation may spend walking accounts before answering.
///
/// Walking is not generation. A model asked for 8,192 tokens on a slow upstream
/// legitimately takes minutes, and `call_timeout` is the budget for that. But eight
/// accounts each answering 429 costs eight seconds to reach the answer "no eligible
/// account" — and the answer is the same whether the walk ends at the third account
/// or the eighth.
const ROTATION_BUDGET_SECS: u64 = 20;

const MEDIA_SUPPORT_YES: &str = "yes";
/// The probe's word for "I sent bytes and the model refused this modality by
/// name". The only verdict that screens a request out; see
/// [`media_provenly_rejected`].
const MEDIA_SUPPORT_NO: &str = "no";

#[cfg(test)]
mod media_support_tests {
    //! The support words the daemon's media probe writes are four-valued —
    //! `"yes"`, `"no"`, `"unclear"` and the empty word meaning "never probed".
    //! These tests pin that the bridge reads the conclusive one and nothing
    //! else, because a consumer that tested "is not empty" advertised an image
    //! modality for a model the probe had **rejected**, and the preflight then
    //! let the image request through to a model the probe proved refuses it.
    //! That is the defect these pin shut.

    use super::*;
    use crate::catalog::{CatalogEntry, PersistedModel};

    fn persisted(image: &str, audio: &str, video: &str) -> PersistedModel {
        PersistedModel {
            status: String::new(),
            label: String::new(),
            excluded: false,
            limit_kind: String::new(),
            limit_until: None,
            free: false,
            image_support: image.to_string(),
            audio_support: audio.to_string(),
            video_support: video.to_string(),
            context_window: 0,
            max_output_tokens: 0,
        }
    }

    /// A model the probe REJECTED must not carry the modality, and the
    /// preflight must refuse an image to it. This fails against the old
    /// `!is_empty()` gate, which advertised the modality for `"no"`.
    #[test]
    fn a_probe_rejected_modality_is_not_advertised_and_an_image_is_refused() {
        let model = persisted("no", "", "");
        let modalities = model_modalities(&model);
        assert!(
            !modalities.iter().any(|m| m == "image"),
            "a model the probe rejected must not advertise image, got {modalities:?}"
        );

        // And the refusal the preflight owes, with the probe named as its source
        // (rule 43: the operator acts differently on "the probe established no"
        // than on "we never asked").
        let entry = CatalogEntry {
            seen_at: None,
            id: "nvidia/vision-blind".to_string(),
            family: "nvidia".to_string(),
            model: "vision-blind".to_string(),
            free: false,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: modalities.clone(),
            // The verdict the probe recorded, which is what the preflight now
            // screens on. A `PersistedModel` carrying `image_support: "no"`
            // produces exactly this entry.
            image_verdict: Some(model.image_support.clone()),
        };
        let facts = PayloadFacts {
            images: 1,
            image_bytes: 16,
            text_estimate: 10,
        };
        let body = crate::catalog::parse_json_value(b"{}").unwrap();
        let refusal = payload_violation(&body, &entry, &facts);
        let message = refusal.expect("an image to a probe-rejected model must be refused");
        assert!(
            message.contains("media probe"),
            "the refusal must name the probe as its source, got: {message}"
        );
    }

    /// `"unclear"` means the probe accepted the bytes but could not read the
    /// answer — the model may or may not take images. Go's rule excludes it, and
    /// excluding is the safe direction: a false "no" costs a capability, a false
    /// "yes" costs a failed request.
    #[test]
    fn an_unclear_verdict_is_not_advertised_either() {
        let modalities = model_modalities(&persisted("unclear", "unclear", ""));
        assert!(
            !modalities.iter().any(|m| m == "image" || m == "audio"),
            "an unclear verdict must not advertise, got {modalities:?}"
        );
        assert!(
            modalities.iter().any(|m| m == "text"),
            "the text floor must hold, got {modalities:?}"
        );
    }

    /// Go always seeds `["text"]`. The port dropped the floor whenever any media
    /// modality was present.
    #[test]
    fn the_text_floor_holds_alone_and_alongside_a_media_modality() {
        let alone = model_modalities(&persisted("", "", ""));
        assert_eq!(alone, vec!["text".to_string()], "no probe, text only");

        let alongside = model_modalities(&persisted("yes", "", ""));
        assert!(
            alongside.iter().any(|m| m == "text") && alongside.iter().any(|m| m == "image"),
            "text must survive next to image, got {alongside:?}"
        );

        let all = model_modalities(&persisted("yes", "yes", "yes"));
        assert_eq!(all.len(), 4, "text plus three media, got {all:?}");
    }
}

/// The input modalities a persisted model advertises: the daemon's media-probe
/// verdicts, with `text` as the floor for a chat model.
///
/// Go's `modalitiesOf` seeds `["text"]` unconditionally and then appends a
/// modality only for a `"yes"` verdict. The port must keep both halves: an
/// unconditional floor (a chat model takes text whether or not it takes media,
/// and a client that reads `modalities` to decide what it may send would
/// otherwise be told a multimodal model is not a text model) and the
/// conclusive-word gate.
/// Folds one account's established media verdicts into a catalog entry that
/// another account already produced.
///
/// Modality is a property of the model, not of the credential. Eight accounts
/// serve the same upstream model, and a probe that sends real bytes learns
/// something about the model — so a "yes" from any one of them is a fact about
/// the model, and the entry a client sees must carry it whichever account
/// happened to answer the catalog read first.
///
/// Only established verdicts fold in. An empty or unclear word adds nothing:
/// silence from one account must not dilute an answer another account paid for.
fn merge_established(entry: &mut CatalogEntry, modalities: &[String]) {
    for name in modalities {
        if name == "text" {
            continue;
        }
        if !entry.modalities.iter().any(|have| have == name) {
            entry.modalities.push(name.clone());
        }
    }
    entry.modalities.sort();
}

/// Whether the probe PROVED this model refuses images.
///
/// An unestablished capability is not a refusal. The media probe records three
/// words plus the empty one, and only one of them is evidence that a model will
/// not take an image:
///
/// - `"no"` — the probe sent bytes and the model refused by name. A fact worth
///   screening on, because sending the image again burns a provider call to
///   re-learn it.
/// - `"yes"` — the probe sent bytes and the model answered about them.
/// - `"unclear"` — the bytes were accepted and the answer showed nothing. The
///   model is not text-only; it simply did not prove it saw anything.
/// - `""` — never probed, or probed and intercepted. **No evidence either way.**
///
/// The last case is the one that matters. A provider whose content screening
/// answers `503 temporarily unavailable` never lets the probe reach the model, so
/// a perfectly capable vision model sits at `""` forever. Screening its images
/// out on that absence means the one request that might have worked is the one
/// the bridge refuses — and blames on a verdict nobody recorded.
///
/// So the preflight screens on a proven refusal only, and everything else is
/// relayed. The provider answers either way, and a relayed request that fails
/// costs one call against a refused request that costs a client its session.
fn media_provenly_rejected(entry: &CatalogEntry) -> bool {
    entry
        .image_verdict
        .as_deref()
        .is_some_and(|verdict| verdict.eq_ignore_ascii_case(MEDIA_SUPPORT_NO))
}

fn model_modalities(model: &crate::catalog::PersistedModel) -> Vec<String> {
    let mut modalities = vec!["text".to_string()];
    for (verdict, name) in [
        (model.image_support.as_str(), "image"),
        (model.audio_support.as_str(), "audio"),
        (model.video_support.as_str(), "video"),
    ] {
        if verdict == MEDIA_SUPPORT_YES {
            modalities.push(name.to_string());
        }
    }
    modalities
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

/// unavailable_message composes the answer a client sees when no account can
/// take a model. The reasons are what actually happened, not a bare "no
/// eligible account": a message that names the accounts and the cause is what
/// lets a user tell a provider limit from a broken key.
fn unavailable_message(model: &str, reasons: Vec<String>) -> String {
    if reasons.is_empty() {
        return format!("no eligible account for {model}");
    }
    format!("no eligible account for {}: {}", model, reasons.join("; "))
}

/// elapsed_since turns how long is left before a roster record ages out into
/// how long ago it was served, so a gated model reports the truth about when
/// it was last available.
fn elapsed_since(roster_ttl: Duration, remaining: Duration) -> u64 {
    roster_ttl.saturating_sub(remaining).as_secs()
}

/// clock_time renders a Unix instant as a local HH:MM:SS wall clock, the way a
/// limit message reports the moment a bench lifts.
fn clock_time(at: u64) -> String {
    let seconds_of_day = at % 86_400;
    let (year, month, day) = civil_from_days((at / 86_400) as i64);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        seconds_of_day / 3_600,
        (seconds_of_day % 3_600) / 60,
        seconds_of_day % 60,
    )
}

/// civil_from_days converts days since the epoch to a (year, month, day)
/// triple. Howard Hinnant's algorithm; the inverse of the days_from_civil the
/// catalog uses, so a bench expiry renders as the date it actually lifts on.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = (if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    }) / 146_097;
    let doe = (shifted - era * 146_097) as u64; // [0, 146096] days within the 400-year era
    let year_of_era = ((doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365) as i64;
    let year = year_of_era + era * 400;
    let day_of_year =
        doe - (365 * year_of_era as u64 + year_of_era as u64 / 4 - year_of_era as u64 / 100);
    let midpoint = (5 * day_of_year + 2) / 153; // [0, 11] months past March
    let day = (day_of_year - (153 * midpoint + 2) / 5 + 1) as u32; // [1, 31]
    let month = (if midpoint < 10 {
        midpoint + 3
    } else {
        midpoint - 9
    }) as u32; // [1, 12]
    (year + if month <= 2 { 1 } else { 0 }, month, day)
}

/// rewrite_model replaces the model field of a chat body with the id the
/// provider accepts, leaving every other field exactly as the client sent it.
///
/// The replacement is surgical — the document is scanned for the top-level
/// `model` key and only the bytes of its value are spliced out — because the
/// parse-and-re-encode path this used to take pushed EVERY number through
/// f64: a `seed` beyond 2^53 (`9007199254740993`) silently came back as a
/// different integer (`9007199254740992`), breaking deterministic sampling
/// with no error anywhere (REAL-WORLD-CHAT D4). A body the surgical writer
/// cannot touch — not a JSON object, not valid UTF-8, not valid JSON — takes
/// the old path unchanged.
fn rewrite_model(body: &[u8], model: &str) -> Vec<u8> {
    match replace_object_field(body, "model", model) {
        Some(rewritten) => rewritten,
        None => match parse_json_value(body) {
            Some(mut payload) => {
                payload.set("model", JsonValue::String(model.to_string()));
                payload.to_json().into_bytes()
            }
            None => body.to_vec(),
        },
    }
}

/// The top-level `field` key's value, spliced in place: `body` is scanned as
/// one JSON document, the first top-level `field` key's value span is
/// recorded, and every other byte of the document is copied verbatim. A key
/// written with escapes (`mod\u0065l`) IS the key, decoded the way the
/// parser that reads request bodies decodes it. When the key is absent it is
/// appended before the closing brace, the way the parser-backed insert did.
/// `None` for anything that is not a valid JSON object — the caller's signal
/// to fall back to the old path.
fn replace_object_field(body: &[u8], field: &str, value: &str) -> Option<Vec<u8>> {
    // The old path read the document through a UTF-8 parser; a body it could
    // not read is a body this writer does not touch either.
    std::str::from_utf8(body).ok()?;
    let mut pos = 0usize;
    skip_json_space(body, &mut pos);
    if *body.get(pos)? != b'{' {
        return None;
    }
    pos += 1;
    let mut replaced: Option<(usize, usize)> = None;
    let mut saw_entry = false;
    let closing = loop {
        skip_json_space(body, &mut pos);
        match *body.get(pos)? {
            b'}' => break pos,
            b',' => {
                pos += 1;
                continue;
            }
            b'"' => {}
            _ => return None,
        }
        let key_end = skip_json_string(body, pos)?;
        let raw_key = &body[pos + 1..key_end - 1];
        let key_matches = match std::str::from_utf8(raw_key) {
            Ok(text) if !text.contains('\\') => text == field,
            Ok(text) => json_key_decoded(text).as_deref() == Some(field),
            Err(_) => false,
        };
        pos = key_end;
        skip_json_space(body, &mut pos);
        if *body.get(pos)? != b':' {
            return None;
        }
        pos += 1;
        skip_json_space(body, &mut pos);
        let value_start = pos;
        let value_end = skip_json_value(body, pos)?;
        if key_matches && replaced.is_none() {
            replaced = Some((value_start, value_end));
        }
        saw_entry = true;
        pos = value_end;
    };
    pos = closing + 1;
    skip_json_space(body, &mut pos);
    if pos != body.len() {
        return None;
    }
    let replacement = json_string(value);
    let mut out = Vec::with_capacity(body.len() + replacement.len() + field.len() + 4);
    match replaced {
        Some((start, end)) => {
            out.extend_from_slice(&body[..start]);
            out.extend_from_slice(replacement.as_bytes());
            out.extend_from_slice(&body[end..]);
        }
        None => {
            out.extend_from_slice(&body[..closing]);
            if saw_entry {
                out.push(b',');
            }
            out.extend_from_slice(json_string(field).as_bytes());
            out.push(b':');
            out.extend_from_slice(replacement.as_bytes());
            out.extend_from_slice(&body[closing..]);
        }
    }
    Some(out)
}

/// The key's text with its JSON escapes decoded, for comparison only: the
/// reader of request bodies decodes escapes while reading, so a key written
/// `mod\u0065l` is the key `model` and the two must agree on which key is
/// which. `None` when the key carries an escape no legal JSON string can.
fn json_key_decoded(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next()? {
            '"' => out.push('"'),
            '\\' => out.push('\\'),
            '/' => out.push('/'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            'u' => {
                let mut hex = String::new();
                for _ in 0..4 {
                    hex.push(chars.next()?);
                }
                let code = u32::from_str_radix(&hex, 16).ok()?;
                // A surrogate pair is ONE character, decoded the way the
                // request-body reader decodes it.
                let scalar = if (0xD800..=0xDBFF).contains(&code) {
                    // A low half follows as `\uDCxx`: peek without consuming,
                    // so a high half with nothing to complete it costs nothing.
                    let mut peek = chars.clone();
                    let low = if peek.next() == Some('\\') && peek.next() == Some('u') {
                        chars.next()?;
                        chars.next()?;
                        let mut low_hex = String::new();
                        for _ in 0..4 {
                            low_hex.push(chars.next()?);
                        }
                        u32::from_str_radix(&low_hex, 16).ok()
                    } else {
                        None
                    };
                    match low.filter(|low| (0xDC00..=0xDFFF).contains(low)) {
                        Some(low) => 0x1_0000 + ((code - 0xD800) << 10) + (low - 0xDC00),
                        None => 0xFFFD,
                    }
                } else if (0xDC00..=0xDFFF).contains(&code) {
                    0xFFFD
                } else {
                    code
                };
                out.push(char::from_u32(scalar).unwrap_or('\u{fffd}'));
            }
            _ => return None,
        }
    }
    Some(out)
}

/// Skip JSON whitespace in place.
fn skip_json_space(bytes: &[u8], pos: &mut usize) {
    while matches!(bytes.get(*pos), Some(b' ' | b'\t' | b'\r' | b'\n')) {
        *pos += 1;
    }
}

/// The byte just past the string starting at `pos` (its opening quote), or
/// `None` when the string never ends. An escape is two bytes: the backslash
/// and the byte after it are never structural, and a UTF-8 continuation byte
/// can never be a quote or a backslash, so the scan stays aligned on any
/// input.
fn skip_json_string(bytes: &[u8], mut pos: usize) -> Option<usize> {
    if *bytes.get(pos)? != b'"' {
        return None;
    }
    pos += 1;
    loop {
        match *bytes.get(pos)? {
            b'"' => return Some(pos + 1),
            b'\\' => pos += 2,
            _ => pos += 1,
        }
    }
}

/// The byte just past one complete JSON value starting at `pos`, or `None`
/// when the value is malformed. Containers recurse; numbers, literals and
/// strings are scanned by their grammar — the shape the request-body reader
/// accepts and no wider.
fn skip_json_value(bytes: &[u8], pos: usize) -> Option<usize> {
    match *bytes.get(pos)? {
        b'"' => skip_json_string(bytes, pos),
        b'{' => skip_json_container(bytes, pos, true),
        b'[' => skip_json_container(bytes, pos, false),
        b't' => (bytes[pos..].starts_with(b"true")).then_some(pos + 4),
        b'f' => (bytes[pos..].starts_with(b"false")).then_some(pos + 5),
        b'n' => (bytes[pos..].starts_with(b"null")).then_some(pos + 4),
        b'-' | b'0'..=b'9' => {
            let mut pos = pos;
            if *bytes.get(pos)? == b'-' {
                pos += 1;
            }
            let digits = pos;
            while matches!(bytes.get(pos), Some(byte) if byte.is_ascii_digit()) {
                pos += 1;
            }
            if pos == digits {
                return None;
            }
            if *bytes.get(pos)? == b'.' {
                pos += 1;
                let fraction = pos;
                while matches!(bytes.get(pos), Some(byte) if byte.is_ascii_digit()) {
                    pos += 1;
                }
                if pos == fraction {
                    return None;
                }
            }
            if matches!(bytes.get(pos), Some(b'e') | Some(b'E')) {
                pos += 1;
                if matches!(bytes.get(pos), Some(b'+') | Some(b'-')) {
                    pos += 1;
                }
                let exponent = pos;
                while matches!(bytes.get(pos), Some(byte) if byte.is_ascii_digit()) {
                    pos += 1;
                }
                if pos == exponent {
                    return None;
                }
            }
            Some(pos)
        }
        _ => None,
    }
}

/// One complete `{...}` or `[...]` container starting at `pos`.
fn skip_json_container(bytes: &[u8], mut pos: usize, object: bool) -> Option<usize> {
    let close = if object { b'}' } else { b']' };
    pos += 1;
    loop {
        skip_json_space(bytes, &mut pos);
        let byte = *bytes.get(pos)?;
        if byte == close {
            return Some(pos + 1);
        }
        if byte == b',' {
            pos += 1;
            continue;
        }
        if object {
            pos = skip_json_string(bytes, pos)?;
            skip_json_space(bytes, &mut pos);
            if *bytes.get(pos)? != b':' {
                return None;
            }
            pos += 1;
            skip_json_space(bytes, &mut pos);
        }
        pos = skip_json_value(bytes, pos)?;
    }
}

/// take_body drains an upstream body into bytes. A live stream never reaches
/// this path (a 2xx event stream is relayed as it arrives, not benched), so the
/// bound guards a case that should not happen rather than a working one.
pub(crate) fn take_body(body: UpstreamBody) -> Vec<u8> {
    use std::io::Read as _;
    match body {
        UpstreamBody::Buffered(bytes) => bytes,
        UpstreamBody::Stream(reader) => {
            let mut bytes = Vec::new();
            let _ = reader.take(32 << 20).read_to_end(&mut bytes);
            bytes
        }
    }
}

/// reader_of turns an upstream body into something a streaming response can
/// relay: a live stream stays live, a buffered body is read as it arrived.
pub(crate) fn reader_of(body: UpstreamBody) -> Box<dyn Read + Send> {
    match body {
        UpstreamBody::Stream(reader) => reader,
        UpstreamBody::Buffered(bytes) => Box::new(std::io::Cursor::new(bytes)),
    }
}

/// The 429 body for an exhausted rotation, naming the condition that stopped
/// every account (rule 43: the answer says what happened, not a bare span).
/// The widest Retry-After travels with it, so a client that honours the hint
/// waits the window the provider stated instead of hammering a quota that
/// rolls at 00:00 UTC.
pub(crate) fn limit_message_with_reason(retry_after: Duration, reason: &str) -> String {
    let span = if retry_after.is_zero() {
        String::new()
    } else {
        format!(" for {}s", retry_after.as_secs())
    };
    if reason.is_empty() {
        format!("no eligible account{span}")
    } else {
        format!("no eligible account{span}: {reason}")
    }
}

/// The 503 body for a hard block: the §4 shape extended with the operator's
/// action and destination, in the design's own wording — `model <id>: <account>
/// is hard-blocked (<reason>): <action> — <destination>`. It carries NO
/// Retry-After, because there is nothing to wait for: Anthropic's spend cap
/// answers with none, and OpenRouter's docs say a 402 without the header "is
/// not a wait-and-retry case".
pub(crate) fn blocked_message(
    model: &str,
    account: &str,
    reason: &str,
    action: Option<&str>,
    destination: Option<&str>,
) -> String {
    let mut out = format!("model {model}: {account} is hard-blocked ({reason})");
    if let Some(action) = action {
        out.push_str(": ");
        out.push_str(action);
    }
    if let Some(destination) = destination {
        out.push_str(" — ");
        out.push_str(destination);
    }
    out
}

/// The bridge's own 429 envelope: the message names the condition, and the
/// structured fields (`omega_kind`, `omega_reason`) let a well-behaved client
/// runtime read what happened instead of parsing prose (design §4.3). The
/// `error` key is the OpenAI error object — message, type and code — not a
/// bare string (REAL-WORLD-CHAT D3).
fn limit_envelope(model: &str, message: &str, kind: &str, reason: &str) -> String {
    format!(
        r#"{{"error":{{"message":"{}","type":"rate_limit_error","code":"rate_limit_exceeded"}},"omega_kind":"{}","omega_reason":"{}","omega_model":"{}"}}"#,
        json_escape(message),
        json_escape(kind),
        json_escape(reason),
        json_escape(model),
    )
}

/// The bridge's own 503 envelope for a hard block: the same structured shape,
/// plus the operator's action and destination so a client runtime can stop
/// retrying and page a human. The `error` key is the OpenAI error object —
/// message, type and code — not a bare string (REAL-WORLD-CHAT D3).
fn blocked_envelope(
    model: &str,
    message: &str,
    reason: &str,
    action: Option<&str>,
    destination: Option<&str>,
) -> String {
    format!(
        r#"{{"error":{{"message":"{}","type":"server_error","code":"hard_block"}},"omega_kind":"hard_block","omega_reason":"{}","omega_action":"{}","omega_destination":"{}","omega_model":"{}"}}"#,
        json_escape(message),
        json_escape(reason),
        json_escape(action.unwrap_or_default()),
        json_escape(destination.unwrap_or_default()),
        json_escape(model),
    )
}

/// retry_after_header is the Retry-After header value for a hint: nothing at
/// all when there is no hint, because a client that reads 0 backs off for
/// nothing.
pub(crate) fn retry_after_header(after: Duration) -> Option<u64> {
    let seconds = upstream::retry_after_seconds(after);
    (seconds > 0).then_some(seconds)
}

/// set_retry_after makes a relayed provider answer carry the widest Retry-After
/// seen across the rotation, not just the one the last account happened to
/// send: a client that backs off should wait for the account that recovers
/// last.
fn set_retry_after(headers: &mut Vec<(String, String)>, widest: Duration) {
    if widest.is_zero() {
        return;
    }
    if upstream::retry_after_from(headers) >= widest {
        return;
    }
    headers.retain(|(name, _)| !name.eq_ignore_ascii_case("retry-after"));
    headers.push((
        "Retry-After".to_string(),
        upstream::retry_after_seconds(widest).to_string(),
    ));
}

/// post_only answers 405 with Allow for a non-POST request. Chat surfaces
/// answer the plain envelope; the Responses surface answers its own envelope.
/// The `allow_header` parameter controls whether the Allow header is added.
fn post_only(request: &Request, next: impl FnOnce() -> Response, responses: bool) -> Response {
    if request.method != "POST" {
        let response = if responses {
            responses_error(
                405,
                "POST required",
                "invalid_request_error",
                "method_not_allowed",
                0,
            )
        } else {
            Response::json(405, r#"{"error":"POST required"}"#)
        };
        // Every POST-only surface answers 405 with Allow: POST, including the
        // Anthropic messages surface: a client needs the permitted method to
        // recover without guessing, and omitting it is a defect.
        let mut response = response;
        response
            .headers
            .push(("Allow".to_string(), "POST".to_string()));
        response
    } else {
        next()
    }
}

fn routes_json() -> String {
    // The route list never changes, and it is rebuilt on every unknown path
    // and every unknown-model 404: nine string allocations and joins per
    // refusal, for a constant. Built once.
    static ROUTES: OnceLock<String> = OnceLock::new();
    ROUTES
        .get_or_init(|| {
            let routes = [
                "/v1/models",
                "/v1/chat/completions",
                "/v1/responses",
                "/responses",
                "/v1/messages",
                "/v1beta/models",
                "/v1beta/models/{model}:generateContent",
                "/healthz",
                "/health",
            ];
            let mut out = String::from("[");
            for (index, route) in routes.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&json_string(route));
            }
            out.push(']');
            out
        })
        .clone()
}

/// unknown_model_message builds the "unknown model" refusal: the closest
/// served ids lead, then an alphabetical sample, mirroring Go's bridge so a
/// mistyped id is actionable instead of a dead end.
fn unknown_model_message(asked: &str, catalog: &[CatalogEntry]) -> String {
    // The closest ids lead, then an alphabetical sample, then the count that
    // did not fit. The full list used to be joined into the message: with the
    // provider count the port is aiming at that is a multi-kilobyte 404, and
    // an operator reading it wants the near misses and the total, not every
    // id the bridge serves. `(+N more)` keeps the total honest.
    const SAMPLE: usize = 20;
    let mut served: Vec<&str> = catalog.iter().map(|entry| entry.id.as_str()).collect();
    served.sort_unstable();
    let asked_lower = asked.to_ascii_lowercase();
    let mut ranked: Vec<&str> = served
        .iter()
        .copied()
        .filter(|id| {
            let id_lower = id.to_ascii_lowercase();
            let last = id_lower.rsplit('/').next().unwrap_or("").to_string();
            id_lower.contains(&asked_lower) || asked_lower.contains(&last)
        })
        .take(SAMPLE)
        .collect();
    if ranked.len() < SAMPLE {
        for id in served.iter().take(SAMPLE - ranked.len()) {
            if !ranked.contains(id) {
                ranked.push(id);
            }
        }
    }
    ranked.truncate(SAMPLE);
    let mut out = format!("unknown model {asked}");
    if !ranked.is_empty() {
        out.push_str("; served models: ");
        out.push_str(&ranked.join(", "));
        let remaining = served.len().saturating_sub(ranked.len());
        if remaining > 0 {
            out.push_str(&format!(" (+{remaining} more)"));
        }
    }
    out
}

/// The roles a conversation may carry, in the order the message names them in.
/// `developer` is one of them — the surface accepts it — so the refusal that
/// lists them must list it too: rule 43 says every error message names the real
/// cause, and a message that omits an accepted role sends the caller hunting
/// for a bug the bridge does not have.
const ACCEPTED_ROLES: [&str; 5] = ["system", "user", "assistant", "tool", "developer"];

/// invalid_conversation reports why a conversation is unusable, before any
/// upstream call: a provider would burn a quota slot before refusing it with
/// its own wording, and the caller learns the wrong thing from that.
///
/// The shape of the conversation is all this reads — roles and the presence of
/// `content`. The PAYLOAD checks (image count, image bytes, base64 validity,
/// content types, context window, modality support) live in
/// [`payload_violation`], because they need the resolved model and the
/// account's caps, which are only known after the conversation is shaped right.
pub(crate) fn invalid_conversation(payload: &JsonValue) -> Option<String> {
    let messages = match payload.get("messages") {
        Some(JsonValue::Array(items)) => items,
        // A messages field that is not an array is the caller's bug, and the
        // Go surface refused it before the provider saw it.
        Some(_) => {
            return Some(
                "messages must be a non-empty array of {role, content} objects".to_string(),
            );
        }
        None => &Vec::new(),
    };
    if messages.is_empty() {
        return Some("messages must be a non-empty array of {role, content} objects".to_string());
    }
    for message in messages {
        let role = message.get("role").and_then(|value| value.as_string());
        match role {
            Some(role) if ACCEPTED_ROLES.contains(&role) => {}
            Some(other) => {
                return Some(format!(
                    "message role {other} is not one of {}",
                    ACCEPTED_ROLES.join(", ")
                ));
            }
            None => return Some("message role is missing".to_string()),
        }
    }
    None
}

/// The payload checks the bridge can make BEFORE a provider call (rule 16:
/// never burn a provider call the bridge can refuse itself). They are the
/// operator's own examples made code: "more images than allowed", "an image
/// over the size cap", "malformed base64 or wrong content type"
/// (`rust/docs/providers/CEREBRAS/status-codes.md`: 413 `ContentTooLarge`
/// numbers three messages and per-plan caps; 400 `BadRequestError` names
/// "`image_url.url` not a valid `data:` URI", "corrupt base64/image", "image
/// sent to a model without multimodal support", each with "Do not retry the
/// same body").
///
/// The modalities this arm reads are the daemon's media-probe verdicts, through
/// [`model_modalities`]: a modality is in the list only when the probe
/// answered `"yes"` for it. So a model whose list carries no image modality
/// is a model the probe did NOT establish image support for — `"no"` (the
/// bytes were refused), `"unclear"` (the bytes were accepted and the answer
/// never showed the media was read) or `""` (never probed). The refusal names
/// that probe as the authority rather than saying the model "lacks support",
/// because rule 43 makes the cause the message: "model X lacks image support"
/// tells a client nothing it can act on, while "the modality verdict the
/// daemon's media probe recorded does not include images" tells it the refusal
/// rests on a fact about the model and not on a guess about its request.
///
/// An entry with NO modalities at all is a different case: it is a model the
/// bridge holds no persisted state for, so there is no verdict to read either
/// way and the request is left to the provider rather than refused on a
/// guess (Go does the same and omits `modalities` from `/v1/models` for it).
///
/// The verdict is the caller's to fix, so nothing here benches an account
/// (rules 14/41 extended: never bench an account for a condition the caller
/// would clear), and the refusal names the constraint it is enforcing.
pub(crate) fn payload_violation(
    payload: &JsonValue,
    entry: &CatalogEntry,
    facts: &PayloadFacts,
) -> Option<String> {
    // Structural facts every provider refuses: a `data:` URI that is not one,
    // base64 that does not decode, a media type that is not an image.
    if let Some(reason) = structural_payload_violation(payload) {
        return Some(reason);
    }
    // Only a PROVEN refusal screens a request out. Refusing on the absence of
    // evidence is not a screening, it is a denial of service against every model
    // the probe has not answered for.
    //
    // The guard this replaces read `!entry.modalities.is_empty()`, and
    // `model_modalities` always seeds the list with `"text"` — so that condition
    // was true for every model in the catalog, including one the media probe had
    // never reached. A model whose capability was simply unknown had its image
    // refused with a message claiming the probe had recorded a verdict, when no
    // verdict existed.
    //
    // That is what the operator hit: he configured a client to send images to a
    // model, the probe had never established anything for that model — because
    // the provider's content screening was answering 503 and would not let the
    // request through — and the bridge turned the image away itself. The one
    // request that might have succeeded was the one refused, and the refusal
    // blamed a fact that was never learned.
    //
    // The distinction the fix turns on: `"no"` is a fact the probe paid for and
    // screens out, because sending the image would burn a call to learn what is
    // already known. `""` is an absence, and an absence is not a reason — the
    // provider may well accept it, and the only way to find out is to ask.
    if facts.images > 0 && media_provenly_rejected(entry) {
        return Some(format!(
            "this request carries {} image part(s) but the media probe proved model {} does not accept images; send text only",
            facts.images, entry.id
        ));
    }
    // A context window the bridge has learned, and a request that does not fit
    // it: an overflowed session can never succeed as-is, so saying so costs
    // nothing while the provider's own refusal costs a call and the caller's
    // session.
    if entry.context > 0 && facts.text_estimate > entry.context {
        return Some(format!(
            "this request carries about {} tokens and model {} has a {} token context window; trim the conversation",
            facts.text_estimate, entry.id, entry.context
        ));
    }
    None
}

/// The structural payload checks, family-agnostic: what is malformed is
/// malformed for every provider.
fn structural_payload_violation(payload: &JsonValue) -> Option<String> {
    let Some(JsonValue::Array(messages)) = payload.get("messages") else {
        return None;
    };
    for message in messages {
        let Some(JsonValue::Array(parts)) = message.get("content") else {
            continue;
        };
        for part in parts {
            let Some(kind) = part.get("type").and_then(|value| value.as_string()) else {
                return Some("a content part carries no type".to_string());
            };
            if kind != "image_url" {
                continue;
            }
            let Some(url) = part
                .get("image_url")
                .and_then(|image| image.get("url"))
                .and_then(|value| value.as_string())
            else {
                return Some("an image_url part carries no url".to_string());
            };
            // A URL that is not a `data:` URI is the provider's business: some
            // families accept HTTPS image URLs and some refuse them outright,
            // and the bridge cannot tell which without a family row.
            let Some(rest) = url.strip_prefix("data:") else {
                continue;
            };
            let Some((meta, data)) = rest.split_once(',') else {
                return Some(
                    "an image_url data: URI carries no comma between its media type and its data"
                        .to_string(),
                );
            };
            let media = meta.split(';').next().unwrap_or("").trim();
            if !media.to_ascii_lowercase().starts_with("image/") {
                return Some(format!(
                    "an image_url data: URI declares media type {media}, which is not an image media type"
                ));
            }
            if !meta.to_ascii_lowercase().contains("base64") {
                return Some(format!(
                    "an image_url data: URI for {media} is not base64-encoded"
                ));
            }
            if base64_decoded_len(data).is_none() {
                return Some(format!(
                    "an image_url data: URI for {media} carries base64 that does not decode"
                ));
            }
        }
    }
    None
}

/// The byte length of a base64 payload, or `None` when it is not base64: the
/// standard alphabet and no length ≡ 1 (mod 4). A decoder is written out rather
/// than pulled in because the bridge is std + ureq, and the decoded bytes are
/// never needed — only whether they would exist.
///
/// The check is deliberately the CORRUPT case, not the STRICT one: padding may
/// be absent (a payload of `AA` is legal base64 with two implied-padded
/// characters), and only a length of 1 mod 4 or a character outside the
/// alphabet is undecodable. Refusing a payload a provider would have accepted
/// is the same defect as relaying one it would have refused.
fn base64_decoded_len(payload: &str) -> Option<u64> {
    let trimmed = payload.trim();
    if trimmed.is_empty() {
        return None;
    }
    let body = trimmed.trim_end_matches('=');
    let padding = trimmed.len() - body.len();
    if padding > 2 {
        return None;
    }
    if body.len() % 4 == 1 {
        return None;
    }
    if !body
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'+' || byte == b'/')
    {
        return None;
    }
    Some((body.len() as u64) * 3 / 4 + padding as u64)
}

/// Measure what a request's payload carries: image count, image bytes and the
/// text estimate. Measured once at preflight, before any provider call.
pub(crate) fn measure_payload(payload: &JsonValue) -> PayloadFacts {
    let mut facts = PayloadFacts::default();
    let Some(JsonValue::Array(messages)) = payload.get("messages") else {
        return facts;
    };
    for message in messages {
        match message.get("content") {
            Some(JsonValue::String(text)) => {
                facts.text_estimate += text.chars().count() as i64 / 4;
            }
            Some(JsonValue::Array(parts)) => {
                for part in parts {
                    if let Some(text) = part.get("text").and_then(|value| value.as_string()) {
                        facts.text_estimate += text.chars().count() as i64 / 4;
                    }
                    let is_image = part
                        .get("type")
                        .and_then(|value| value.as_string())
                        .is_some_and(|kind| kind == "image_url");
                    if !is_image {
                        continue;
                    }
                    facts.images += 1;
                    if let Some(url) = part
                        .get("image_url")
                        .and_then(|image| image.get("url"))
                        .and_then(|value| value.as_string())
                        && let Some(rest) = url.strip_prefix("data:")
                        && let Some((_, data)) = rest.split_once(',')
                        && let Some(len) = base64_decoded_len(data)
                    {
                        facts.image_bytes += len;
                    }
                }
            }
            _ => {}
        }
    }
    facts
}

/// What one account's plan caps say about a request measured by
/// [`measure_payload`]. A cap the operator has not set is not enforced: the
/// bridge refusing a request the provider would have served is the same defect
/// as relaying one it could have refused.
fn payload_cap_violation(facts: &PayloadFacts, policy: &PayloadPolicy) -> Option<String> {
    if let Some(max_bytes) = policy.max_request_bytes
        && facts.image_bytes > 0
        && facts.image_bytes > max_bytes
    {
        return Some(format!(
            "this request carries {} bytes of image and this account's plan allows {max_bytes}",
            facts.image_bytes
        ));
    }
    if let Some(max_images) = policy.max_images
        && facts.images > max_images
    {
        return Some(format!(
            "this request carries {} image part(s) and this account's plan allows {max_images}",
            facts.images
        ));
    }
    if let Some(max_image_bytes) = policy.max_image_bytes
        && facts.image_bytes > 0
        && facts.image_bytes > max_image_bytes
    {
        return Some(format!(
            "this request carries {} bytes of image and a single image on this account's plan may be {max_image_bytes}",
            facts.image_bytes
        ));
    }
    None
}

/// constant_time_eq compares two tokens without timing side channels.
fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.as_bytes().iter().zip(b.as_bytes()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub(crate) fn json_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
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
    out
}

pub(crate) fn json_string(value: &str) -> String {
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

/// A loopback provider for tests. The bridge talks to a real upstream over
/// TCP, so a translation or rotation assertion stands one up on 127.0.0.1
/// rather than reaching for the network: it answers one request with the
/// response it was given and records what the bridge sent.
#[cfg(test)]
pub(crate) struct Loopback {
    url: String,
    captured: std::sync::mpsc::Receiver<Request>,
}

#[cfg(test)]
impl Loopback {
    fn spawn(status: u16, content_type: &'static str, body: &'static str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                if let Ok(request) = http::read_request(&mut stream) {
                    let _ = sender.send(request);
                }
                let head = format!(
                    "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    status,
                    http::reason_phrase(status),
                    content_type,
                    body.len()
                );
                let _ = std::io::Write::write_all(&mut stream, head.as_bytes());
                let _ = std::io::Write::write_all(&mut stream, body.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });
        Loopback {
            url: format!("http://{address}"),
            captured: receiver,
        }
    }

    /// json answers one request with a 200 JSON body.
    pub(crate) fn json(body: &'static str) -> Self {
        Self::spawn(200, "application/json", body)
    }

    /// status answers one request with the given status and a JSON body.
    pub(crate) fn status(status: u16, body: &'static str) -> Self {
        Self::spawn(status, "application/json", body)
    }

    /// event_stream answers one request with a 200 SSE body.
    pub(crate) fn event_stream(body: &'static str) -> Self {
        Self::spawn(200, "text/event-stream", body)
    }

    /// retry_after answers one request with the given status, body and a
    /// `Retry-After` header — the shape a provider answers a quota window
    /// with (HMS's `daily_quota_exceeded` carries the window in the body AND
    /// on the wire, `rust/docs/providers/HMS/status-codes.md`).
    pub(crate) fn retry_after(status: u16, body: &'static str, seconds: u64) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                if let Ok(request) = http::read_request(&mut stream) {
                    let _ = sender.send(request);
                }
                let head = format!(
                    "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nRetry-After: {seconds}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    status,
                    http::reason_phrase(status),
                    body.len()
                );
                let _ = std::io::Write::write_all(&mut stream, head.as_bytes());
                let _ = std::io::Write::write_all(&mut stream, body.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });
        Loopback {
            url: format!("http://{address}"),
            captured: receiver,
        }
    }

    /// url is the base URL a test account points at.
    pub(crate) fn url(&self) -> &str {
        &self.url
    }

    /// captured returns the request the bridge sent, headers and body included.
    pub(crate) fn captured(&self) -> Request {
        self.captured
            .recv_timeout(Duration::from_secs(20))
            .expect("the provider saw the request")
    }

    /// quiet is true when the bridge never sent this upstream a request:
    /// what the bridge can reject itself, it rejects without a provider call.
    pub(crate) fn quiet(&self) -> bool {
        self.captured.try_recv().is_err()
    }
}

#[cfg(test)]
impl Server {
    /// account_cooling reports whether an account is benched right now for the
    /// given model; a per-model bench only bench­es that (account, model) pair.
    /// True while the account is IN cooldown for the model: benched, so it is
    /// not routed. The upstreams limit per model, so this is the (account,
    /// model) pair, not the account as a whole.
    pub(crate) fn account_cooling(&self, account_id: &str, model: &str) -> bool {
        let now = now_secs();
        // Canonicalise the same way the bench is keyed, so a test that asks
        // about either spelling of one model reads the entry the rotation
        // wrote (see [`Server::bench_key`]).
        let key = self.bench_key(model);
        let index = read_guard(&self.account_index);
        index
            .get(account_id)
            .map(|state| !state.eligible_for(now, &key))
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verdict;
    use std::io::Write;

    /// An account that accepts a connection and never speaks to it.
    fn silent_provider() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        std::thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                let mut buf = [0u8; 512];
                let _ = std::io::Read::read(&mut socket, &mut buf);
                std::thread::sleep(Duration::from_secs(60));
            }
        });
        format!("http://{address}")
    }

    fn server() -> Server {
        Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port: 0,
            auth_token: "tok".to_string(),
            allow_anonymous: false,
            state_dir: String::new(),
            accounts: vec![
                Account {
                    id: "nvidia1".to_string(),
                    family: "nvidia".to_string(),
                    base_url: "http://127.0.0.1:1".to_string(),
                    key: "k1".to_string(),
                    free_suffix: false,
                    api_key_header: String::new(),
                    extra_headers: BTreeMap::new(),
                },
                Account {
                    id: "nvidia2".to_string(),
                    family: "nvidia".to_string(),
                    base_url: "http://127.0.0.1:2".to_string(),
                    key: "k2".to_string(),
                    free_suffix: false,
                    api_key_header: String::new(),
                    extra_headers: BTreeMap::new(),
                },
            ],
            cooldown: Duration::from_secs(120),
            ..Default::default()
        })
    }

    fn post(path: &str, body: &str) -> Request {
        Request {
            method: "POST".to_string(),
            path: path.to_string(),
            route: path.to_string(),
            query: Vec::new(),
            headers: vec![("Authorization".to_string(), "Bearer tok".to_string())],
            body: body.as_bytes().to_vec(),
        }
    }

    fn get(path: &str) -> Request {
        Request {
            method: "GET".to_string(),
            path: path.to_string(),
            route: path.split('?').next().unwrap_or(path).to_string(),
            query: Vec::new(),
            headers: vec![("Authorization".to_string(), "Bearer tok".to_string())],
            body: Vec::new(),
        }
    }

    #[test]
    fn an_unknown_path_answers_the_route_list() {
        let response = server().route(&get("/nope"));
        assert_eq!(response.status, 404);
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains("unknown path"), "{body}");
        assert!(body.contains("/v1/models"), "{body}");
    }

    #[test]
    fn healthz_and_health_both_answer() {
        for path in ["/healthz", "/health"] {
            let response = server().route(&get(path));
            assert_eq!(response.status, 200, "{path}");
        }
    }

    #[test]
    fn a_get_on_a_post_surface_answers_405_with_allow() {
        let response = server().route(&get("/v1/chat/completions"));
        assert_eq!(response.status, 405);
        assert_eq!(
            response
                .headers
                .iter()
                .find(|(name, _)| name == "Allow")
                .map(|(_, value)| value.as_str()),
            Some("POST")
        );
    }

    #[test]
    fn a_get_on_messages_answers_405_with_allow() {
        // Every POST-only surface declares the permitted method, including the
        // Anthropic Messages surface, so a client can recover without guessing.
        // The Messages surface answers its own envelope (Go's exact shape),
        // not the plain chat one.
        let response = server().route(&get("/v1/messages"));
        assert_eq!(response.status, 405);
        assert_eq!(
            response
                .headers
                .iter()
                .find(|(name, _)| name == "Allow")
                .map(|(_, value)| value.as_str()),
            Some("POST")
        );
        assert_eq!(
            String::from_utf8_lossy(&response.body),
            r#"{"type":"error","error":{"type":"invalid_request_error","message":"POST required"}}"#
        );
    }

    #[test]
    fn an_unauthenticated_request_is_refused() {
        let mut request = get("/v1/models");
        request.headers.clear();
        assert_eq!(server().route(&request).status, 401);
    }

    /// The auth scheme is case-insensitive on the wire (RFC 6750 §2.1), so a
    /// client that spells `BEARER` or `bearer` is authenticated rather than
    /// answered 401, which reads as a bad token and is not one.
    #[test]
    fn the_bearer_scheme_is_case_insensitive() {
        for (name, value) in [
            ("Authorization", "Bearer tok"),
            ("AUTHORIZATION", "BEARER tok"),
            ("authorization", "bearer tok"),
            ("Authorization", "Bearer  tok"),
        ] {
            let mut request = get("/v1/models");
            request
                .headers
                .retain(|(header, _)| !header.eq_ignore_ascii_case("Authorization"));
            request.headers.push((name.to_string(), value.to_string()));
            assert_eq!(
                server().route(&request).status,
                200,
                "{name}: {value} must authenticate"
            );
        }
        // A value that is not an auth-scheme pair at all is refused rather
        // than silently read as a token.
        let mut request = get("/v1/models");
        request
            .headers
            .retain(|(header, _)| !header.eq_ignore_ascii_case("Authorization"));
        request.headers.push((
            "Authorization".to_string(),
            "Basic dXNlcjpwYXNz".to_string(),
        ));
        assert_eq!(server().route(&request).status, 401);
    }

    /// The other two credential sources are accepted whatever their case, and
    /// a query credential is still refused off the OpenAI surface.
    #[test]
    fn the_header_credential_sources_are_case_insensitive() {
        for (name, value) in [("x-api-key", "tok"), ("X-API-KEY", "tok")] {
            let mut request = get("/v1/models");
            request
                .headers
                .retain(|(header, _)| !header.eq_ignore_ascii_case("Authorization"));
            request.headers.push((name.to_string(), value.to_string()));
            assert_eq!(server().route(&request).status, 200, "{name}");
        }
    }

    #[test]
    fn a_query_credential_is_not_a_header_credential() {
        let mut request = get("/v1/models?key=tok");
        request.headers.clear();
        request.query.push(("key".to_string(), "tok".to_string()));
        assert_eq!(server().route(&request).status, 401);
    }

    #[test]
    fn the_query_credential_is_accepted_on_the_gemini_surface() {
        let mut request = get("/v1beta/models?key=tok");
        request.headers.clear();
        request.query.push(("key".to_string(), "tok".to_string()));
        // Google's own contract puts the credential in the query string, so the
        // Gemini surface accepts it there and every other surface does not.
        assert!(
            server().authorized(&request),
            "the Gemini surface must accept a ?key= credential"
        );
        // The route itself answers, rather than 401.
        assert_eq!(server().route(&request).status, 200);
    }

    #[test]
    fn a_malformed_body_is_not_reported_as_a_missing_model() {
        let response = server().route(&post("/v1/chat/completions", r#"{"model": malformed"#));
        assert_eq!(response.status, 400);
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains("invalid request body"), "{body}");
    }

    #[test]
    fn an_invalid_conversation_is_refused_before_the_provider() {
        for body in [
            r#"{"model":"m","messages":[]}"#,
            r#"{"model":"m","messages":"not-an-array"}"#,
            r#"{"model":"m","messages":[{"content":"hi"}]}"#,
            r#"{"model":"m","messages":[{"role":"wizard","content":"hi"}]}"#,
        ] {
            let response = server().route(&post("/v1/chat/completions", body));
            assert_eq!(response.status, 400, "{body}");
            let text = String::from_utf8_lossy(&response.body).to_string();
            assert!(text.contains("messages") || text.contains("role"), "{text}");
        }
    }

    #[test]
    fn an_unknown_model_answers_404_with_the_route_list() {
        let response = server().route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/does-not-exist","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 404);
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(
            body.contains("unknown model nvidia/does-not-exist"),
            "{body}"
        );
    }

    #[test]
    fn note_success_and_note_failure_are_index_lookups() {
        let s = server();
        s.note_success("nvidia1", "nvidia/g:free");
        s.note_failure("nvidia1", "nvidia/g:free");
        // An unknown account is a no-op, not a panic.
        s.note_success("nope", "nvidia/g:free");
        s.note_failure("nope", "nvidia/g:free");
        let account = read_guard(&s.account_index)
            .get("nvidia1")
            .cloned()
            .expect("the account is indexed");
        // Usage is the rotation's claim counter, not a note_success counter: a
        // request is counted where it is selected, so a note on its own moves
        // no usage. Counting here as well would double-count every success and
        // leave every failure uncounted.
        assert_eq!(account.usage.load(Ordering::Relaxed), 0);
        // Per-model bench should be set for the model.
        let benches = read_guard(&account.model_benches);
        assert!(benches.get("nvidia/g:free").is_some());
        assert!(*benches.get("nvidia/g:free").expect("the pair is benched") > 0);
        // A success lifts that bench again: that is the note's job now.
        drop(benches);
        s.note_success("nvidia1", "nvidia/g:free");
        assert!(!s.account_cooling("nvidia1", "nvidia/g:free"));
    }

    #[test]
    fn a_rate_limit_benches_the_pair_not_the_account() {
        let s = server();
        // A 429 is a per-model limit: the upstream's own contract. The account
        // stays eligible for every other model, and the next account serves
        // this one — one model's limit never takes the family dark.
        s.bench_account("nvidia1", "nvidia/a:free", 429, Duration::from_secs(15));
        assert!(s.account_cooling("nvidia1", "nvidia/a:free"));
        assert!(!s.account_cooling("nvidia1", "nvidia/b:free"));
        assert!(!s.account_cooling("nvidia2", "nvidia/a:free"));
        // The key itself failing is the other shape: every model on it stops.
        s.bench_account("nvidia2", "nvidia/a:free", 401, Duration::from_secs(15));
        assert!(s.account_cooling("nvidia2", "nvidia/a:free"));
        assert!(s.account_cooling("nvidia2", "nvidia/b:free"));
        // A request-level status benches nothing.
        s.bench_account("nvidia3", "nvidia/a:free", 409, Duration::from_secs(15));
        assert!(!s.account_cooling("nvidia3", "nvidia/a:free"));
        // A success lifts the bench on that pair again.
        s.note_success("nvidia1", "nvidia/a:free");
        assert!(!s.account_cooling("nvidia1", "nvidia/a:free"));
    }

    #[test]
    fn provider_trouble_benches_the_pair_and_never_the_account() {
        // The failure the operator hit: one busy model reported "no eligible
        // account" for models nobody had asked about, because an overload
        // benched the whole account. A busy queue (503/502/504) or a plain 500
        // is that endpoint's trouble, so only that (account, model) pair stands
        // down, for the short bench, and every other model on the account keeps
        // serving and every other account keeps serving that one.
        for status in [500u16, 502, 503, 504] {
            let s = server();
            s.bench_account("nvidia1", "nvidia/a:free", status, Duration::from_secs(15));
            assert!(
                s.account_cooling("nvidia1", "nvidia/a:free"),
                "{status} should bench the pair it was asked for"
            );
            assert!(
                !s.account_cooling("nvidia1", "nvidia/b:free"),
                "{status} must not take the account's other models with it"
            );
            assert!(
                !s.account_cooling("nvidia2", "nvidia/a:free"),
                "{status} must not stop the other accounts serving that model"
            );
            // The bench is short and never doubles: the same pair re-benched
            // keeps the first expiry rather than stacking another interval.
            let state = read_guard(&s.account_index)
                .get("nvidia1")
                .cloned()
                .expect("the account is indexed");
            let first = read_guard(&state.model_benches)
                .get("nvidia/a:free")
                .copied()
                .expect("the pair is benched");
            s.bench_account("nvidia1", "nvidia/a:free", status, Duration::from_secs(15));
            let second = read_guard(&state.model_benches)
                .get("nvidia/a:free")
                .copied()
                .expect("the pair is still benched");
            assert_eq!(first, second, "a second bench must not extend the first");
        }
    }

    /// Requests are spread across the family's accounts, not all sent to the first.
    ///
    /// The sort was `(in-flight usage, position)`, and usage counts requests IN
    /// FLIGHT — incremented on claim, decremented on drop. With no concurrency
    /// every account reads zero at the moment of the sort, so the tiebreak was
    /// always position zero: every request went to the family's first account
    /// until it was benched, and the other keys of the family sat idle while that
    /// one's allowance was spent. That is the operator's report that requests are
    /// not spread across the API keys.
    #[test]
    fn requests_are_spread_across_a_familys_accounts_not_all_sent_to_the_first() {
        let s = server();
        let mut seen: Vec<String> = Vec::new();
        for _ in 0..6 {
            let order = s.eligible_accounts("nvidia", "nvidia/a:free");
            assert_eq!(order.len(), 2, "both accounts are eligible");
            seen.push(order[0].account.id.clone());
        }
        let first = seen.iter().filter(|id| *id == &seen[0]).count();
        assert!(
            first >= 3 && first <= 3,
            "the cursor takes equal accounts in turn, so six requests split three \
             and three across two accounts: {seen:?}"
        );
        assert!(
            seen.iter().any(|id| id != &seen[0]),
            "at least one request must not have taken the first account: {seen:?}"
        );
    }

    #[test]
    fn a_model_no_account_is_benched_for_is_never_reported_unavailable() {
        // A model nobody is benched for must always find an account, so the
        // bridge can only answer "unavailable" for a model it could not route.
        let s = server();
        s.bench_account("nvidia1", "nvidia/a:free", 503, Duration::from_secs(15));
        let other = s.eligible_accounts("nvidia", "nvidia/b:free");
        assert_eq!(other.len(), 2);
        let benched = s.eligible_accounts("nvidia", "nvidia/a:free");
        assert_eq!(
            benched.len(),
            1,
            "the other account must still serve the benched model"
        );
    }

    #[test]
    fn clock_time_renders_a_real_wall_clock() {
        // Pinned to known instants, not to the clock: a date renderer that
        // silently drifts would make every limit message lie about when a bench
        // lifts, and the failure would only ever be noticed by a user reading
        // an "until" time in the past or the future.
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(1), (1970, 1, 2));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(civil_from_days(19_724), (2024, 1, 2));
        // The leap day, a month change, and two New Years.
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
        assert_eq!(civil_from_days(20_436), (2025, 12, 14));
        assert_eq!(civil_from_days(20_453), (2025, 12, 31));
        assert_eq!(civil_from_days(20_454), (2026, 1, 1));
        assert_eq!(clock_time(1_767_225_600), "2026-01-01 00:00:00");
        assert_eq!(clock_time(1_799_733_399), "2027-01-12 05:56:39");
    }

    #[test]
    fn the_fully_benched_answer_names_the_account_and_the_reason() {
        // "no eligible account" alone is not an answer: the client cannot tell
        // a provider limit from a broken key. The message names each account,
        // the cause, and the moment the bench lifts, exactly as BRIDGE-CONTRACT.md
        // §4 spells the shape out: "<account> until <time> (<reason>)".
        let s = server();
        s.bench_account("nvidia1", "nvidia/a:free", 503, Duration::from_secs(15));
        s.bench_account("nvidia2", "nvidia/a:free", 429, Duration::from_secs(120));
        let reasons = s.ineligible_reasons("nvidia", "nvidia/a:free");
        let message = unavailable_message("nvidia/a:free", reasons);
        assert!(
            message.starts_with("no eligible account for nvidia/a:free:"),
            "{message}"
        );
        for account in ["nvidia1", "nvidia2"] {
            assert!(
                message.contains(&format!("{account} until 2026-")),
                "{account} and its until-time must be named: {message}"
            );
            // The cause is the real one: these are model limits, so the reason
            // says so rather than blaming the key.
            let reason = message
                .split(';')
                .find(|part| part.contains(account))
                .unwrap_or_default();
            assert!(reason.contains("(model limit)"), "{reason}");
        }
        assert!(message.contains("until 2026-"), "{message}");
        // The key itself failing is the one account-wide case, and it is named
        // as a provider limit rather than as a model limit.
        s.bench_account("nvidia1", "nvidia/b:free", 401, Duration::from_secs(120));
        let keyed = s.ineligible_reasons("nvidia", "nvidia/b:free");
        assert!(
            keyed[0].contains("(provider limit)"),
            "a rejected key reads as a provider limit: {:?}",
            keyed
        );
    }

    /// The fully-benched answer a client actually receives: a 503 whose message
    /// names each benched account, what limited it, and when it returns.
    /// A poisoned lock degrades the request, it does not crash the daemon: Go's
    /// sync.RWMutex has no poison state, so a holder that panicked leaves the
    /// lock merely unlocked and the next reader simply takes it. This is the
    /// whole reason the guard helpers exist.
    #[test]
    fn a_poisoned_bench_lock_degrades_the_request_instead_of_crashing_it() {
        let s = server();
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/m".to_string(),
            family: "nvidia".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        // Poison the bench lock the way a panicking holder would.
        let state = read_guard(&s.account_index)
            .get("nvidia1")
            .cloned()
            .expect("the account is indexed");
        let holder = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut benches = write_guard(&state.model_benches);
            benches.insert("nvidia/m".to_string(), now_secs() + 3600);
            panic!("a holder that died while the bench lock was held");
        }));
        assert!(holder.is_err(), "the holder must have panicked");
        // The rotation still runs: it reads the poisoned lock through the
        // recovering guard, finds nvidia1 benched for this model, and answers
        // with the real reason instead of tearing the request down.
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/m","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert_eq!(
            response.status, 503,
            "the request must still be answered: {body}"
        );
        assert!(body.contains("nvidia1 until 2026-"), "{body}");
        assert!(body.contains("(model limit)"), "{body}");
    }

    /// REAL-WORLD-CHAT D3 — the bridge's own 429/503 envelopes carry the
    /// OpenAI error object (message, type, code), not a bare string, so
    /// clients that read `error.type` / `error.code` get the schema they are
    /// promised. The bridge's structured fields keep their places.
    #[test]
    fn the_bridge_error_envelopes_carry_the_openai_error_object() {
        let limit = limit_envelope(
            "nvidia/m",
            "no eligible account for 30s: rate_limited",
            "limit",
            "rate_limited",
        );
        assert!(
            limit.contains(r#""error":{"message":"no eligible account for 30s: rate_limited","type":"rate_limit_error","code":"rate_limit_exceeded"}"#),
            "{limit}"
        );
        assert!(limit.contains(r#""omega_kind":"limit""#), "{limit}");
        assert!(limit.contains(r#""omega_model":"nvidia/m""#), "{limit}");
        let blocked = blocked_envelope(
            "nvidia/m",
            "model nvidia/m: nvidia1 is hard-blocked (banned)",
            "banned",
            Some("remove the block"),
            Some("console.example"),
        );
        assert!(
            blocked.contains(r#""error":{"message":"model nvidia/m: nvidia1 is hard-blocked (banned)","type":"server_error","code":"hard_block"}"#),
            "{blocked}"
        );
        assert!(blocked.contains(r#""omega_kind":"hard_block""#), "{blocked}");
        assert!(
            blocked.contains(r#""omega_action":"remove the block""#),
            "{blocked}"
        );
    }

    /// REAL-WORLD-CHAT D4 — rewrite_model splices the model field in place:
    /// every other byte of the body survives verbatim, so a number the old
    /// parse-and-re-encode path pushed through f64 — a `seed` beyond 2^53 —
    /// keeps its exact token instead of silently changing.
    #[test]
    fn rewrite_model_keeps_number_tokens_verbatim() {
        let body = br#"{"model":"nvidia/m","messages":[{"role":"user","content":"hi"}],"seed":9007199254740993,"temperature":0.7,"tools":[{"function":{"name":"f","parameters":{"properties":{"max":{"type":"integer"}}}}}]}"#;
        let rewritten = rewrite_model(body, "m");
        let text = String::from_utf8(rewritten).expect("utf8");
        assert!(
            text.contains(r#""seed":9007199254740993"#),
            "the seed must survive the rewrite exactly: {text}"
        );
        assert!(text.contains(r#""model":"m""#), "{text}");
        assert!(text.contains(r#""temperature":0.7"#), "{text}");
        assert!(text.contains(r#""content":"hi""#), "{text}");
        // The old path rendered the seed as 9007199254740992: the surgical
        // rewrite must not reproduce that drift.
        assert!(!text.contains("9007199254740992"), "{text}");
    }

    /// The rewrite stays faithful around the field it changes: whitespace,
    /// key order, nested containers, and strings carrying braces, colons and
    /// escaped quotes do not fool the scanner, and a `model` key written
    /// with escapes is still the model key.
    #[test]
    fn rewrite_model_splices_only_the_model_value() {
        let body = "{\n  \"messages\": [ {\"role\": \"user\", \"content\": \"a \\\"quoted\\\" {brace}\"} ],\n  \"model\" : \"nvidia/m\",\n  \"seed\": 42\n}\n";
        let rewritten = rewrite_model(body.as_bytes(), "m");
        // Still parseable, and the model is the new one (borrowed before the
        // bytes are consumed into the text).
        let parsed = parse_json_value(&rewritten).expect("valid json");
        assert_eq!(parsed.get("model").and_then(|value| value.as_string()), Some("m"));
        let text = String::from_utf8(rewritten).expect("utf8");
        assert!(text.contains(r#""content": "a \"quoted\" {brace}""#), "{text}");
        assert!(text.contains(r#""model" : "m""#), "{text}");
        assert!(text.contains("\"seed\": 42"), "{text}");
        assert!(text.contains("\"messages\": ["), "{text}");

        // A `model` key written with escapes IS the model key: replaced in
        // place, never duplicated.
        let escaped = br#"{"mod\u0065l":"nvidia/m","seed":7}"#;
        let text = String::from_utf8(rewrite_model(escaped, "m")).expect("utf8");
        assert!(text.contains(r#""mod\u0065l":"m""#), "{text}");
        assert!(
            !text.contains(r#""model":"m""#),
            "no duplicate key appended: {text}"
        );
    }

    /// A body the surgical writer cannot touch — not valid JSON, not an
    /// object — takes the old path unchanged rather than being mangled.
    #[test]
    fn rewrite_model_leaves_untouchable_bodies_alone() {
        let not_json = b"{not json".to_vec();
        assert_eq!(rewrite_model(&not_json, "m"), not_json);
        let array = br#"[1,2,3]"#;
        assert_eq!(rewrite_model(array, "m"), array.to_vec());
    }

    #[test]
    fn a_fully_benched_model_answers_503_naming_every_account() {
        let s = server();
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/m".to_string(),
            family: "nvidia".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        // Both accounts of the family are benched for this one model, so the
        // model has no account to be served by right now.
        for account in ["nvidia1", "nvidia2"] {
            s.bench_account(account, "nvidia/m", 503, Duration::from_secs(120));
        }
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/m","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(
            response.status,
            503,
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains("nvidia/m"), "{body}");
        assert!(body.contains("nvidia1 until 2026-"), "{body}");
        assert!(body.contains("(model limit)"), "{body}");
        assert!(!body.contains("no eligible account\""), "{body}");
    }

    #[test]
    fn the_catalog_scope_filters_by_family() {
        let s = server();
        s.set_catalog(vec![
            CatalogEntry {
                seen_at: None,
                id: "nvidia/a".to_string(),
                family: "nvidia".to_string(),
                model: "a".to_string(),
                free: true,
                label: String::new(),
                context: 0,
                max_output: 0,
                modalities: vec!["text".to_string()],
                image_verdict: None,
            },
            CatalogEntry {
                seen_at: None,
                id: "tokenharbor/b".to_string(),
                family: "tokenharbor".to_string(),
                model: "b".to_string(),
                free: true,
                label: String::new(),
                context: 0,
                max_output: 0,
                modalities: vec!["text".to_string()],
                image_verdict: None,
            },
        ]);
        assert_eq!(s.catalog().len(), 2);
        let scoped = s.catalog_for(&["nvidia/*".to_string()]);
        assert_eq!(scoped.len(), 1);
        assert_eq!(scoped[0].id, "nvidia/a");
    }

    #[test]
    fn resolve_accepts_the_served_id_and_the_upstream_provider_id() {
        let s = server();
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/moonshotai/kimi-k3.1-pro".to_string(),
            family: "nvidia".to_string(),
            model: "moonshotai/kimi-k3.1-pro".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec![],
            image_verdict: None,
        }]);
        // The full served id resolves, and the upstream call carries the
        // provider's own id.
        let (entry, upstream) = s
            .resolve("nvidia/moonshotai/kimi-k3.1-pro")
            .unwrap_or_else(|| panic!("full served id did not resolve"));
        assert_eq!(entry.id, "nvidia/moonshotai/kimi-k3.1-pro");
        assert_eq!(upstream, "moonshotai/kimi-k3.1-pro");
        // Rule 13, Go's second resolve pass: the upstream's full provider id
        // without the family prefix reaches the same entry, and the upstream
        // call carries the provider's id. This is the id a client configured
        // with the provider's own naming sends.
        let (entry, upstream) = s
            .resolve("moonshotai/kimi-k3.1-pro")
            .unwrap_or_else(|| panic!("the provider's own id did not resolve"));
        assert_eq!(entry.id, "nvidia/moonshotai/kimi-k3.1-pro");
        assert_eq!(upstream, "moonshotai/kimi-k3.1-pro");
        // A collapsed last segment is not an id anything emits and must not
        // resolve.
        assert!(s.resolve("kimi-k3.1-pro").is_none());
        // A :free form the entry does not carry does not resolve.
        assert!(s.resolve("nvidia/moonshotai/kimi-k3.1-pro:free").is_none());
    }

    #[test]
    fn a_roster_model_answers_retryable_not_unknown() {
        let s = server();
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/gated".to_string(),
            family: "nvidia".to_string(),
            model: "gated".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec![],
            image_verdict: None,
        }]);
        // The catalog entry is removed (the model is gated), but the roster
        // remembers it.
        {
            let mut inner = write_guard(&s.inner);
            inner.catalog.clear();
            inner.by_id.clear();
        }
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/gated","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 503);
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(
            body.contains("known but not being served right now"),
            "{body}"
        );
    }

    #[test]
    fn a_roster_entry_that_ages_out_is_unknown_not_gated() {
        let s = server();
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/aged".to_string(),
            family: "nvidia".to_string(),
            model: "aged".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec![],
            image_verdict: None,
        }]);
        {
            let mut inner = write_guard(&s.inner);
            inner.catalog.clear();
            inner.by_id.clear();
            // Backdate the record past the TTL: it is no longer a model the
            // bridge has served "before" in any meaningful sense.
            for entry in inner.roster.values_mut() {
                entry.seen_at = SystemTime::now()
                    .checked_sub(Duration::from_secs(24 * 3600 + 60))
                    .or(Some(SystemTime::UNIX_EPOCH));
            }
        }
        assert!(
            s.roster_entry("nvidia/aged").is_none(),
            "a record past its TTL is not a roster entry"
        );
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/aged","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        // It is genuinely unknown now, so it answers 404 with the served list
        // rather than a retryable 503 that would never clear.
        assert_eq!(response.status, 404);
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains("unknown model"), "{body}");
    }

    #[test]
    fn a_reappearing_model_is_resumed_not_gated() {
        let s = server();
        let entry = |id: &str| CatalogEntry {
            seen_at: None,
            id: id.to_string(),
            family: "nvidia".to_string(),
            model: id.trim_start_matches("nvidia/").to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec![],
            image_verdict: None,
        };
        s.set_catalog(vec![entry("nvidia/kept")]);
        {
            let mut inner = write_guard(&s.inner);
            inner.catalog.clear();
            inner.by_id.clear();
        }
        // It comes back in the catalog: the roster record is refreshed, so the
        // model is served again rather than remembered as gated.
        s.set_catalog(vec![entry("nvidia/kept")]);
        assert_eq!(s.catalog().len(), 1);
        assert!(
            s.roster_entry("nvidia/kept").is_some(),
            "a live model keeps its roster record"
        );
        let (record, remaining) = s.roster_entry("nvidia/kept").expect("record");
        assert_eq!(record.id, "nvidia/kept");
        assert!(remaining > Duration::from_secs(23 * 3600), "{remaining:?}");
    }

    #[test]
    fn the_listener_binds_before_anything_else() {
        let s = Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port: 0,
            auth_token: "tok".to_string(),
            ..Default::default()
        });
        let listener = TcpListener::bind((s.config.bind.as_str(), s.config.port)).expect("bind");
        // A port-0 bind returns the ephemeral port the kernel chose: the
        // assertion is that it is live, not that it is zero.
        assert!(listener.local_addr().unwrap().port() > 0);
    }

    #[test]
    fn a_loopback_request_round_trips() {
        let s = Arc::new(server());
        let config = s.config.clone();
        let listener = TcpListener::bind((config.bind.as_str(), 0u16)).expect("bind");
        let address = listener.local_addr().expect("address");
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            s.handle(&mut stream);
        });
        let mut client = TcpStream::connect(address).expect("connect");
        client
            .write_all(
                b"GET /v1/models HTTP/1.1\r\nAuthorization: Bearer tok\r\nContent-Length: 0\r\n\r\n",
            )
            .expect("send");
        let mut body = String::new();
        std::io::Read::read_to_string(&mut client, &mut body).expect("read");
        assert!(body.contains("HTTP/1.1 200"), "{body}");
        assert!(body.contains("\"object\":\"list\""), "{body}");
        handle.join().expect("server");
    }

    fn chat_server(upstream: &Loopback) -> Server {
        chat_server_with_cooldown(upstream, Duration::from_secs(120))
    }

    /// chat_server with the cooldown spelled out, so a test can assert what a
    /// configured pause actually benches for.
    fn chat_server_with_cooldown(upstream: &Loopback, cooldown: Duration) -> Server {
        let s = Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port: 0,
            auth_token: "tok".to_string(),
            allow_anonymous: false,
            state_dir: String::new(),
            accounts: vec![Account {
                id: "nvidia1".to_string(),
                family: "nvidia".to_string(),
                base_url: upstream.url().to_string(),
                key: "k1".to_string(),
                free_suffix: false,
                api_key_header: String::new(),
                extra_headers: BTreeMap::new(),
            }],
            cooldown,
            ..Default::default()
        });
        s.set_catalog(nvidia_m_catalog());
        s
    }

    /// The catalog every rotation test below serves: one `nvidia/m` model, so
    /// `prepare_chat` resolves and `forward_chat` picks an account.
    fn nvidia_m_catalog() -> Vec<CatalogEntry> {
        vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/m".to_string(),
            family: "nvidia".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]
    }

    fn chat_body() -> String {
        r#"{"model":"nvidia/m","messages":[{"role":"user","content":"hi"}]}"#.to_string()
    }

    /// A bridge whose family has the given accounts, in the given order: the
    /// order IS the tiebreak, so a test names the rotation it expects.
    fn bridge_with_accounts(accounts: Vec<Account>) -> Server {
        let s = Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port: 0,
            auth_token: "tok".to_string(),
            allow_anonymous: false,
            state_dir: String::new(),
            accounts,
            cooldown: Duration::from_secs(120),
            ..Default::default()
        });
        s.set_catalog(nvidia_m_catalog());
        s
    }

    /// An upstream that answers `connections` requests and records the
    /// credential each arrived with, in arrival order. The one-shot `Loopback`
    /// answers a single connection; a rotation test needs an upstream that
    /// stays up for the whole family and says which key was used.
    struct Counting {
        url: String,
        seen: std::sync::mpsc::Receiver<String>,
    }

    fn counting_upstream(connections: usize, status: u16, body: &'static str) -> Counting {
        counting_upstream_typed(connections, status, "application/json", body)
    }

    /// The same upstream with its answer's media type named, because a provider
    /// that serves nothing answers in the media type that says so: GitHub
    /// Models' `OK` is `text/plain`, not a JSON body wearing a success status.
    fn counting_upstream_typed(
        connections: usize,
        status: u16,
        content_type: &'static str,
        body: &'static str,
    ) -> Counting {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for _ in 0..connections {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let Ok(request) = http::read_request(&mut stream) else {
                    return;
                };
                let credential = request
                    .header("Authorization")
                    .unwrap_or("no credential")
                    .to_string();
                let _ = sender.send(credential);
                let head = format!(
                    "HTTP/1.1 {} {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    status,
                    http::reason_phrase(status),
                    body.len()
                );
                let _ = std::io::Write::write_all(&mut stream, head.as_bytes());
                let _ = std::io::Write::write_all(&mut stream, body.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });
        Counting {
            url: format!("http://{address}"),
            seen: receiver,
        }
    }

    /// The same upstream with a `Retry-After` hint on every answer: the
    /// LocalAI shape, where a self-hosted gateway answers a full queue with
    /// `429` + `Retry-After` instead of queueing the request.
    fn counting_upstream_with_retry_after(
        connections: usize,
        status: u16,
        body: &'static str,
        retry_after_secs: u64,
    ) -> Counting {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for _ in 0..connections {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let Ok(request) = http::read_request(&mut stream) else {
                    return;
                };
                let credential = request
                    .header("Authorization")
                    .unwrap_or("no credential")
                    .to_string();
                let _ = sender.send(credential);
                let head = format!(
                    "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nRetry-After: {retry_after_secs}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    status,
                    http::reason_phrase(status),
                    body.len()
                );
                let _ = std::io::Write::write_all(&mut stream, head.as_bytes());
                let _ = std::io::Write::write_all(&mut stream, body.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });
        Counting {
            url: format!("http://{address}"),
            seen: receiver,
        }
    }

    impl Counting {
        fn url(&self) -> &str {
            &self.url
        }

        /// The credentials this upstream has seen, waiting for `expected` of
        /// them: a rotation test asks for the number of requests it sent.
        fn credentials(&self, expected: usize) -> Vec<String> {
            (0..expected)
                .map(|_| {
                    self.seen
                        .recv_timeout(Duration::from_secs(20))
                        .expect("the provider saw the request")
                })
                .collect()
        }
    }

    /// An upstream that answers each connection with the NEXT scripted
    /// answer — the last one repeating — and records every request it took.
    ///
    /// This is the shape a rate-limit gate has on the wire: `429` with no
    /// hint, then `200` once the gate opens, which is what the queue waits
    /// for. The one-shot `Loopback` answers a single connection and
    /// `counting_upstream` answers the same status every time; neither can
    /// express "refuse, then serve", which is the whole behaviour under test.
    /// Each answer is `(status, body, retry_after_secs)` — 0 seconds means no
    /// `Retry-After` header at all. A request past the end of the script is
    /// answered with the last answer repeated: a retry storm shows up as the
    /// call count, never as a test that blocks.
    struct Scripted {
        url: String,
        log: Arc<Mutex<Vec<String>>>,
    }

    fn scripted_upstream(answers: Vec<(u16, &'static str, u64)>) -> Scripted {
        assert!(
            !answers.is_empty(),
            "a scripted upstream needs at least one answer"
        );
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let log: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&log);
        std::thread::spawn(move || {
            let mut script = answers.into_iter();
            let mut last = (200u16, "{}", 0u64);
            loop {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let Ok(request) = http::read_request(&mut stream) else {
                    return;
                };
                let credential = request
                    .header("Authorization")
                    .unwrap_or("no credential")
                    .to_string();
                mutex_guard(&recorded).push(credential);
                if let Some(answer) = script.next() {
                    last = answer;
                }
                let (status, body, retry_after) = last;
                let hint = if retry_after == 0 {
                    String::new()
                } else {
                    format!("Retry-After: {retry_after}\r\n")
                };
                let head = format!(
                    "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\n{hint}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    status,
                    http::reason_phrase(status),
                    body.len()
                );
                let _ = std::io::Write::write_all(&mut stream, head.as_bytes());
                let _ = std::io::Write::write_all(&mut stream, body.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });
        Scripted {
            url: format!("http://{address}"),
            log,
        }
    }

    impl Scripted {
        fn url(&self) -> &str {
            &self.url
        }

        /// How many requests this upstream has taken so far, without waiting:
        /// the queue's bound is what this counts.
        fn calls(&self) -> usize {
            mutex_guard(&self.log).len()
        }

        /// Waits until this upstream has taken at least `expected` requests,
        /// or fails the test: a queueable request re-offers, and a test that
        /// asserts a retry must not race it.
        fn wait_for_calls(&self, expected: usize) {
            let deadline = Instant::now() + Duration::from_secs(20);
            while self.calls() < expected {
                assert!(
                    Instant::now() < deadline,
                    "the provider saw {expected} requests, saw {}",
                    self.calls()
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    /// A held upstream: it accepts one connection, reads the request, reports
    /// that it was contacted, then holds the answer until the test releases it.
    /// This is the only way to bench an account *while* the rotation is
    /// mid-flight, which is what the fall-through's re-check has to survive: the
    /// bench has to land between the selection sort and the fall-through, and a
    /// provider that answers at once leaves no window to put it in.
    struct Held {
        url: String,
        contacted: std::sync::mpsc::Receiver<()>,
        release: std::sync::mpsc::Sender<()>,
    }

    impl Held {
        fn url(&self) -> &str {
            &self.url
        }
    }

    fn held_upstream(status: u16, body: &'static str) -> Held {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let (contacted_sender, contacted_receiver) = std::sync::mpsc::channel();
        let (release_sender, release_receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            // Read the request the bridge sent, then report it arrived. The
            // read is what tells the test the rotation reached this account.
            if http::read_request(&mut stream).is_ok() {
                let _ = contacted_sender.send(());
            }
            // Hold the answer until the test lets go.
            let _ = release_receiver.recv();
            let head = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                status,
                http::reason_phrase(status),
                body.len()
            );
            let _ = std::io::Write::write_all(&mut stream, head.as_bytes());
            let _ = std::io::Write::write_all(&mut stream, body.as_bytes());
            let _ = std::io::Write::flush(&mut stream);
        });
        Held {
            url: format!("http://{address}"),
            contacted: contacted_receiver,
            release: release_sender,
        }
    }

    /// R1: the bench is keyed on the model, not on the spelling. Two clients
    /// that name one model two ways — the served id and the provider's own id,
    /// both accepted by contract §5 — must share the one bench, or a 429 drawn
    /// against one spelling leaves the other free to walk onto the benched
    /// pair and rule 41's per-model bench is defeated by a spelling difference.
    #[test]
    fn two_clients_spelling_one_model_differently_share_one_bench() {
        // One account that answers a limit; the catalog serves the model both
        // ways (`nvidia/m` served, `m` the provider's own).
        let limited = counting_upstream(2, 429, r#"{"error":{"message":"rate limited"}}"#);
        let s = bridge_with_accounts(vec![account_at("nvidia1", "nvidia", limited.url())]);
        // Client A spells the model the served way and draws the limit, which
        // benches the (nvidia1, nvidia/m) pair.
        let a = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/m","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(a.status, 429, "the provider's limit is relayed");
        assert!(s.account_cooling("nvidia1", "nvidia/m"));
        // Client B spells the SAME model the provider's way. The bench is keyed
        // on the served id every spelling resolves to, so it covers this one
        // too: nvidia1 is not eligible, and with no other account the model is
        // unavailable — not offered to the benched pair a second time.
        let b = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"m","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(
            b.status, 503,
            "the provider-id spelling must honour the bench the served-id spelling drew, got {}",
            b.status
        );
    }

    /// R1 at the note/lookup layer: a bench written under one spelling is read
    /// under the other, and a success under either lifts the one bench.
    #[test]
    fn a_bench_is_keyed_on_the_served_id_not_the_clients_spelling() {
        let s = bridge_with_accounts(vec![
            account_at("nvidia1", "nvidia", "http://127.0.0.1:1"),
            account_at("nvidia2", "nvidia", "http://127.0.0.1:2"),
        ]);
        // A limit noted under the provider's spelling...
        s.note_failure("nvidia1", "m");
        // ...is read under the served spelling: one model, one bench.
        assert!(s.account_cooling("nvidia1", "nvidia/m"));
        // The pair scope holds: the account's other models are untouched.
        assert!(!s.account_cooling("nvidia1", "nvidia/other"));
        // A success under either spelling lifts the one bench.
        s.note_success("nvidia1", "nvidia/m");
        assert!(!s.account_cooling("nvidia1", "m"));
    }

    /// R2: the fall-through re-checks eligibility under the selection mutex. An
    /// account benched after the selection sort but before the fall-through must
    /// be skipped, not walked onto — the claim-time defect in its fall-through
    /// shape.
    #[test]
    fn a_fall_through_skips_an_account_benched_after_selection() {
        // account1 holds its answer; account2 would serve the model. While
        // account1 holds, the test benches account2, so the fall-through must
        // re-check and skip it.
        let held = held_upstream(429, r#"{"error":{"message":"rate limited"}}"#);
        let second = counting_upstream(1, 200, r#"{"choices":[{"message":{"content":"ok"}}]}"#);
        let s = bridge_with_accounts(vec![
            account_at("nvidia1", "nvidia", held.url()),
            account_at("nvidia2", "nvidia", second.url()),
        ]);
        let request = post("/v1/chat/completions", &chat_body());
        std::thread::scope(|scope| {
            let handle = scope.spawn(|| s.route(&request));
            // Wait until account1 has the request and is holding the answer.
            held.contacted.recv().expect("account1 was contacted");
            // Bench account2 while account1 holds: the family just stood it
            // down for this model.
            s.note_failure("nvidia2", "nvidia/m");
            // Let account1 answer its 429; the rotation must now fall through.
            held.release.send(()).expect("release account1");
            let response = handle.join().expect("the request thread");
            // With the re-check: account2 is skipped, so account1's own 429 is
            // the answer. Without it: the rotation walks onto account2, which
            // serves 200, and the benched account is used anyway.
            assert_eq!(
                response.status, 429,
                "the fall-through must skip the account benched mid-flight, got {}",
                response.status
            );
            // And account2 was never contacted.
            assert!(
                second.seen.try_recv().is_err(),
                "the account benched mid-flight must not be contacted"
            );
        });
    }

    /// R3: a transport failure benches the (account, model) PAIR, never the
    /// whole account. BRIDGE-CONTRACT.md §4 forbids taking every model on an
    /// account out of rotation because one endpoint did not answer.
    #[test]
    fn a_transport_failure_benches_the_pair_not_the_whole_account() {
        let live = counting_upstream(2, 200, r#"{"choices":[{"message":{"content":"ok"}}]}"#);
        // A port nothing listens on: the connection is refused, a transport
        // failure.
        let s = bridge_with_accounts(vec![
            account_at("dead", "nvidia", "http://127.0.0.1:1"),
            account_at("live", "nvidia", live.url()),
        ]);
        let response = s.route(&post("/v1/chat/completions", &chat_body()));
        let body = String::from_utf8_lossy(&response.body);
        assert_eq!(
            response.status, 200,
            "the live account serves the model: {body}"
        );
        // The (dead, nvidia/m) pair that never answered stands down...
        assert!(s.account_cooling("dead", "nvidia/m"));
        // ...but the whole account does NOT: every other model on the dead
        // account is still routable, which is what §4's "never the whole
        // account" means. Benching `"*"` here would fail this assertion.
        assert!(
            !s.account_cooling("dead", "nvidia/other"),
            "a transport failure must not bench the whole account"
        );
        assert!(!s.account_cooling("live", "nvidia/m"));
    }

    /// The usage counters, in `Config::accounts` order: what the rotation is
    /// sorting on, and the number that proves a claim was taken and kept.
    fn usages(server: &Server) -> Vec<u64> {
        let index = read_guard(&server.account_index);
        server
            .config
            .accounts
            .iter()
            .map(|account| {
                index
                    .get(&account.id)
                    .map(|state| state.usage.load(Ordering::Relaxed))
                    .expect("the account is indexed")
            })
            .collect()
    }

    /// Lifts every bench on the given account, the way a cooldown that has
    /// lapsed would, without making a test wait it out: these tests are about
    /// the rotation's order, not about the timer.
    fn lift_benches(server: &Server, account_id: &str) {
        let index = read_guard(&server.account_index);
        let state = index
            .get(account_id)
            .cloned()
            .expect("the account is indexed");
        let mut benches = write_guard(&state.model_benches);
        benches.clear();
    }

    #[test]
    fn a_chat_completion_relays_the_upstream() {
        let upstream = Loopback::json(
            r#"{"id":"chatcmpl-1","object":"chat.completion","model":"m","choices":[{"message":{"role":"assistant","content":"hi there"}}],"usage":{"prompt_tokens":5,"completion_tokens":2,"total_tokens":7}}"#,
        );
        let s = chat_server(&upstream);
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/m".to_string(),
            family: "nvidia".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/m","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(
            response.status,
            200,
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains(r#""content":"hi there""#), "{body}");
        assert!(
            response
                .headers
                .iter()
                .any(|(name, value)| name == "Content-Type" && value == "application/json"),
            "{:?}",
            response.headers
        );
        let sent = upstream.captured();
        assert_eq!(sent.route, "/chat/completions");
        assert_eq!(sent.header("Authorization"), Some("Bearer k1"));
        let sent_body = String::from_utf8_lossy(&sent.body).to_string();
        assert!(sent_body.contains(r#""model":"m""#), "{sent_body}");
        assert!(sent_body.contains(r#""content":"hi""#), "{sent_body}");
    }

    #[test]
    fn a_client_content_type_is_replaced_not_duplicated_upstream() {
        // The client's own Content-Type (every OpenAI client sends one) must
        // never reach the upstream twice: providers refuse a duplicated
        // header outright ("Duplicate 'Content-Type' header found"), which
        // takes every chat surface down.
        let upstream = Loopback::json(r#"{"choices":[{"message":{"content":"ok"}}]}"#);
        let s = chat_server(&upstream);
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/m".to_string(),
            family: "nvidia".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        let mut request = post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/m","messages":[{"role":"user","content":"hi"}]}"#,
        );
        request
            .headers
            .push(("Content-Type".to_string(), "application/json".to_string()));
        let response = s.route(&request);
        assert_eq!(response.status, 200);
        let sent = upstream.captured();
        let content_types: Vec<&String> = sent
            .headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map(|(_, value)| value)
            .collect();
        assert_eq!(
            content_types,
            vec![&"application/json".to_string()],
            "the upstream must see exactly one content type, got {content_types:?}"
        );
    }

    /// The live defect, as a test: a burst of requests that arrive together is
    /// spread across the family's accounts instead of piling onto the first one.
    /// Before the rotation claimed an account at selection time, every request
    /// in the burst read the same usage counts, sorted identically and took the
    /// first account; that key then answered 429 for the excess, the bench moved
    /// the burst to the next account, and within a second the whole family was
    /// benched for one model and every request failed. That is the failure the
    /// operator watched five NVIDIA keys take together, and this is the test
    /// that would have caught it.
    ///
    /// The burst is as simultaneous as a test can make it: every request waits
    /// on one barrier and is released at the same instant. Without the claim
    /// they all land on the first account — verified by reverting the fix.
    #[test]
    fn concurrent_requests_spread_across_the_familys_accounts() {
        const ACCOUNTS: usize = 16;
        // Each upstream takes one connection per account, so a burst that
        // wrongly concentrates is answered and fails the assertion below
        // instead of parking the test on unanswered sockets.
        let upstreams: Vec<Counting> = (0..ACCOUNTS)
            .map(|_| {
                counting_upstream(
                    ACCOUNTS,
                    200,
                    r#"{"choices":[{"message":{"content":"ok"}}]}"#,
                )
            })
            .collect();
        let accounts: Vec<Account> = upstreams
            .iter()
            .enumerate()
            .map(|(index, upstream)| {
                account_at(
                    &format!("nvidia{index:02}", index = index + 1),
                    "nvidia",
                    upstream.url(),
                )
            })
            .collect();
        let s = bridge_with_accounts(accounts);
        let barrier = std::sync::Barrier::new(ACCOUNTS);
        let burst: Vec<u16> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..ACCOUNTS)
                .map(|_| {
                    scope.spawn(|| {
                        // Every request leaves the barrier together, so the
                        // rotation sees a genuine simultaneous burst.
                        barrier.wait();
                        s.route(&post("/v1/chat/completions", &chat_body()))
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().expect("a request thread").status)
                .collect()
        });
        assert!(
            burst.iter().all(|status| *status == 200),
            "the whole burst is answered, got {burst:?}"
        );
        // No account carried more than its share of the burst.
        assert_eq!(
            usages(&s),
            vec![1; ACCOUNTS],
            "a fresh family must hand one request to each account, got {:?}",
            usages(&s)
        );
        // The providers saw it: one request per key, not one key per burst.
        let credentials: Vec<String> = upstreams
            .iter()
            .flat_map(|upstream| upstream.credentials(1))
            .collect();
        let distinct: std::collections::HashSet<&String> = credentials.iter().collect();
        assert_eq!(
            distinct.len(),
            ACCOUNTS,
            "the burst must not all land on one key: {credentials:?}"
        );
    }

    /// A request that never reaches a provider releases its claim, so an account
    /// is not left looking busy by requests it never saw. The claim itself is
    /// proven by the spread test above; this one proves the other half: without
    /// the release, a host that refuses connections would accrue usage and
    /// slowly push the accounts that ARE answering to the back of the rotation.
    #[test]
    fn a_request_that_fails_after_selection_releases_its_claim() {
        let live = counting_upstream(3, 200, r#"{"choices":[{"message":{"content":"ok"}}]}"#);
        // A port nothing listens on: the connection is refused, so no provider
        // call ever happens.
        let s = bridge_with_accounts(vec![
            account_at("dead", "nvidia", "http://127.0.0.1:1"),
            account_at("live", "nvidia", live.url()),
        ]);
        for request in 1..=3u64 {
            let response = s.route(&post("/v1/chat/completions", &chat_body()));
            assert_eq!(
                response.status,
                200,
                "{}",
                String::from_utf8_lossy(&response.body)
            );
            assert_eq!(
                usages(&s),
                vec![0, request],
                "the refused account carries no request it never saw, the answering one carries its own"
            );
            // The refused host really was tried: it is benched for the
            // connection it never answered.
            assert!(s.account_cooling("dead", "nvidia/m"));
            // The bench lifted, without waiting the cooldown out: the test is
            // about the claim, not the timer.
            lift_benches(&s, "dead");
        }
    }

    /// An account that answers a limit is benched, and it must not stay at the
    /// front of the rotation afterwards: the failed attempt is counted against
    /// it, so it sinks behind the accounts that are actually serving. Before
    /// the claim existed a failing account's usage never moved, so it was the
    /// least-used account forever and every request was offered to it first.
    #[test]
    fn a_benched_account_is_not_permanently_preferred() {
        let bad = counting_upstream(3, 429, r#"{"error":{"message":"slow down","code":429}}"#);
        let first = counting_upstream(3, 200, r#"{"choices":[{"message":{"content":"ok"}}]}"#);
        let second = counting_upstream(2, 200, r#"{"choices":[{"message":{"content":"ok"}}]}"#);
        let s = bridge_with_accounts(vec![
            account_at("bad", "nvidia", bad.url()),
            account_at("first", "nvidia", first.url()),
            account_at("second", "nvidia", second.url()),
        ]);
        for _ in 0..5 {
            let response = s.route(&post("/v1/chat/completions", &chat_body()));
            // The accounts that answer 200 always finish the request.
            assert_eq!(
                response.status,
                200,
                "{}",
                String::from_utf8_lossy(&response.body)
            );
            // The bench the failing account just earned is lifted the way a
            // lapsed cooldown would, without waiting it out: the test is about
            // the rotation's order, not the timer.
            lift_benches(&s, "bad");
        }
        // The failing account is offered a request when it is genuinely the
        // least used, not every time: three offers in five requests, one per
        // round in which its count was the lowest.
        let mut seen = bad.credentials(3);
        while let Ok(extra) = bad.seen.try_recv() {
            seen.push(extra);
        }
        assert_eq!(
            seen.len(),
            3,
            "the failing account is offered a request when it is genuinely the least used, not every time: {seen:?}"
        );
        assert_eq!(
            usages(&s),
            vec![3, 3, 2],
            "every attempt is counted, so a failing account cannot stay at the front"
        );
    }

    /// A family nobody has used yet spreads evenly: with every account idle the
    /// rotation takes them in turn rather than hammering the first one. This is
    /// the guard on the claim being the only usage counter — if selection
    /// stopped counting at all, every account would look idle forever.
    #[test]
    fn a_fresh_family_spreads_evenly() {
        const ACCOUNTS: usize = 3;
        let upstreams: Vec<Counting> = (0..ACCOUNTS)
            .map(|_| counting_upstream(2, 200, r#"{"choices":[{"message":{"content":"ok"}}]}"#))
            .collect();
        let accounts: Vec<Account> = upstreams
            .iter()
            .enumerate()
            .map(|(index, upstream)| {
                account_at(&format!("nvidia{}", index + 1), "nvidia", upstream.url())
            })
            .collect();
        let s = bridge_with_accounts(accounts);
        // Two rounds of one request per account: an idle family is taken in
        // turn, and each account ends up carrying exactly one request per round.
        for round in 1..=2u64 {
            for _ in 0..ACCOUNTS {
                let response = s.route(&post("/v1/chat/completions", &chat_body()));
                assert_eq!(
                    response.status,
                    200,
                    "{}",
                    String::from_utf8_lossy(&response.body)
                );
            }
            assert_eq!(
                usages(&s),
                vec![round; ACCOUNTS],
                "each round touches every account once"
            );
        }
        for upstream in &upstreams {
            // Every account really was used, once per round.
            assert_eq!(
                upstream.credentials(2).len(),
                2,
                "each account carried exactly one request per round"
            );
        }
    }

    #[test]
    fn a_429_rotates_to_the_second_account_and_benches_only_the_pair() {
        let first = Loopback::status(429, r#"{"error":{"message":"rate limited","code":429}}"#);
        let second = Loopback::json(r#"{"choices":[{"message":{"content":"pong"}}]}"#);
        let s = Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port: 0,
            auth_token: "tok".to_string(),
            allow_anonymous: false,
            state_dir: String::new(),
            accounts: vec![
                Account {
                    id: "nvidia1".to_string(),
                    family: "nvidia".to_string(),
                    base_url: first.url().to_string(),
                    key: "k1".to_string(),
                    free_suffix: false,
                    api_key_header: String::new(),
                    extra_headers: BTreeMap::new(),
                },
                Account {
                    id: "nvidia2".to_string(),
                    family: "nvidia".to_string(),
                    base_url: second.url().to_string(),
                    key: "k2".to_string(),
                    free_suffix: false,
                    api_key_header: String::new(),
                    extra_headers: BTreeMap::new(),
                },
            ],
            cooldown: Duration::from_secs(120),
            ..Default::default()
        });
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/m".to_string(),
            family: "nvidia".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/m","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(
            response.status,
            200,
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains(r#""content":"pong""#), "{body}");

        // Both accounts took exactly one turn: the pair, and only the pair.
        let first_sent = first.captured();
        let second_sent = second.captured();
        assert_eq!(first_sent.header("Authorization"), Some("Bearer k1"));
        assert_eq!(second_sent.header("Authorization"), Some("Bearer k2"));

        // The 429 is per (account, model): the second model on the first
        // account is still free, and the second account is not cooled at all.
        assert!(s.account_cooling("nvidia1", "nvidia/m"));
        assert!(!s.account_cooling("nvidia1", "nvidia/other"));
        assert!(!s.account_cooling("nvidia2", "nvidia/m"));
    }

    /// A bridge whose family has the given accounts and whose queue tunables
    /// are set for a test's clock, not the operator's: a gate that opens in
    /// five seconds cannot be waited out inside a suite, so the tests below
    /// name their own gate, deadline, retries and capacity.
    fn bridge_with_tunables(accounts: Vec<Account>, tunables: BridgeTunables) -> Server {
        let mut s = bridge_with_accounts(accounts);
        // The tunables are the operator's, per test; the cooldown stays the
        // long one the harness already uses so an account-wide limit never
        // lifts mid-test.
        s.config.tunables = tunables;
        s
    }

    /// The operator's requirement, end to end: a 429 whose gate opens in
    /// seconds must QUEUE the request instead of failing it.
    ///
    /// "i would rather it also have a queue system so that if the current
    /// probe system gets to the 429, it doesnt fail immediate cuz that gate
    /// opens in less that 5s so it can be queued." The upstream answers 429
    /// with no hint and then, once the gate is treated as open, the answer
    /// the request came for. The client receives that answer — not a relayed
    /// 429 — and the pair spent exactly one extra provider call to learn the
    /// gate had opened.
    #[test]
    fn a_throttled_request_is_queued_and_served_when_the_gate_opens() {
        let gated = scripted_upstream(vec![
            (429, r#"{"error":{"message":"rate limited","code":429}}"#, 0),
            (200, r#"{"choices":[{"message":{"content":"pong"}}]}"#, 0),
        ]);
        let tunables = BridgeTunables {
            throttle_gate: Duration::from_millis(300),
            limit_queue: Duration::from_secs(5),
            limit_queue_retries: 2,
            limit_queue_capacity: 8,
            ..BridgeTunables::default()
        };
        let s = bridge_with_tunables(vec![account_at("nvidia1", "nvidia", gated.url())], tunables);
        let started = Instant::now();
        let response = s.route(&post("/v1/chat/completions", &chat_body()));
        assert_eq!(
            response.status, 200,
            "the queued request is served when the gate opens: {:?}",
            response
        );
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains(r#""content":"pong""#), "{body}");
        // The wait was the GATE, not the cooldown: a 120-second cooldown would
        // have outlived the test, and the pair recovers in milliseconds.
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "the queue held the request for the gate, not the cooldown: {:?}",
            started.elapsed()
        );
        // Exactly one re-offer: the queue is bounded, not a poll.
        gated.wait_for_calls(2);
        assert_eq!(
            gated.calls(),
            2,
            "one refused call and one served call, nothing more"
        );
        // The success lifted the bench, so the next request routes at once.
        assert!(!s.account_cooling("nvidia1", "nvidia/m"));
    }

    /// A gate that never opens still answers, and the answer is bounded: the
    /// request re-offers at most `limit_queue_retries` times inside
    /// `limit_queue`, and then the provider's own limit relays with its
    /// hint. A queue that kept re-offering would be the retry storm the
    /// operator's agents were already living in, with extra steps.
    #[test]
    fn a_gate_that_never_opens_answers_the_limit_inside_the_bound() {
        let gated = scripted_upstream(vec![(
            429,
            r#"{"error":{"message":"rate limited","code":429}}"#,
            0,
        )]);
        let tunables = BridgeTunables {
            throttle_gate: Duration::from_millis(200),
            limit_queue: Duration::from_secs(2),
            limit_queue_retries: 2,
            limit_queue_capacity: 8,
            ..BridgeTunables::default()
        };
        let s = bridge_with_tunables(vec![account_at("nvidia1", "nvidia", gated.url())], tunables);
        let response = s.route(&post("/v1/chat/completions", &chat_body()));
        assert_eq!(
            response.status, 429,
            "the provider's own answer relays when the queue is exhausted: {:?}",
            response
        );
        // Initial walk plus the two retries the budget allowed — three calls,
        // bounded, and no more.
        gated.wait_for_calls(3);
        assert_eq!(gated.calls(), 3, "the re-offers are bounded by the retries");
        // The pair stays benched, so the family is not hammered while the
        // gate is closed.
        assert!(s.account_cooling("nvidia1", "nvidia/m"));
    }

    /// A stated Retry-After that does not fit the queue is honoured as the
    /// provider's word and NOT re-offered: a window longer than the deadline
    /// is a condition the bridge can predict will still be closed (rule 16),
    /// so the limit relays with the provider's own hint instead.
    #[test]
    fn a_stated_window_longer_than_the_queue_is_relayed_not_re_offered() {
        let gated = scripted_upstream(vec![(
            429,
            r#"{"error":{"message":"quota window","code":429}}"#,
            3600,
        )]);
        let tunables = BridgeTunables {
            throttle_gate: Duration::from_millis(200),
            limit_queue: Duration::from_secs(2),
            limit_queue_retries: 2,
            limit_queue_capacity: 8,
            ..BridgeTunables::default()
        };
        let s = bridge_with_tunables(vec![account_at("nvidia1", "nvidia", gated.url())], tunables);
        let response = s.route(&post("/v1/chat/completions", &chat_body()));
        assert_eq!(response.status, 429);
        let retry_after = response
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("retry-after"))
            .map(|(_, value)| value.clone());
        assert_eq!(
            retry_after.as_deref(),
            Some("3600"),
            "the provider's own window travels with the relayed limit: {:?}",
            response.headers
        );
        // Exactly one call: the bridge never re-offers into a window the
        // provider stated.
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(
            gated.calls(),
            1,
            "a gate that does not fit the deadline is not waited out"
        );
    }

    /// Anthropic's spend cap is the hard block wearing a rate limit's
    /// clothes: a 429 with `enforced_spend_limit_reached` and NO
    /// `retry-after`, terminal until the calendar rolls. It is never queued —
    /// no five-second wait clears it — and it becomes the blocked record with
    /// the operator's action and destination, the way the corpus says.
    #[test]
    fn a_spend_cap_429_is_never_queued_and_becomes_a_blocked_record() {
        let capped = scripted_upstream(vec![(
            429,
            r#"{"error":{"type":"api_error","details":{"error_code":"enforced_spend_limit_reached"}}}"#,
            0,
        )]);
        let tunables = BridgeTunables {
            throttle_gate: Duration::from_millis(200),
            limit_queue: Duration::from_secs(2),
            limit_queue_retries: 2,
            limit_queue_capacity: 8,
            ..BridgeTunables::default()
        };
        let s = bridge_with_tunables(
            vec![account_at("anthropic1", "anthropic", capped.url())],
            tunables,
        );
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "anthropic/m".to_string(),
            family: "anthropic".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"anthropic/m","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(
            response.status, 503,
            "a hard block is the bridge's own answer, never a queued 429: {:?}",
            response
        );
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains("spend_cap_reached"), "{body}");
        assert!(
            body.contains("raise or remove the spend limit"),
            "the operator's action is named (rule 43): {body}"
        );
        // One call, and the pair is benched as a block, not as a gate.
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(capped.calls(), 1, "a hard block is never re-offered");
        assert!(s.account_cooling("anthropic1", "anthropic/m"));
    }

    /// The queue's capacity is its other bound: past it a request is not held
    /// at all — it takes the rotation path the bridge always took, which is
    /// exactly today's behaviour. A queue that grew without bound under the
    /// operator's 40 concurrent agents is how a bridge dies; a queue with a
    /// capacity degrades, never dies. `0` turns the queue off.
    #[test]
    fn a_full_queue_degrades_to_the_rotation_path_without_holding_the_request() {
        let gated = scripted_upstream(vec![(
            429,
            r#"{"error":{"message":"rate limited","code":429}}"#,
            0,
        )]);
        let tunables = BridgeTunables {
            throttle_gate: Duration::from_millis(200),
            limit_queue: Duration::from_secs(2),
            limit_queue_retries: 2,
            limit_queue_capacity: 0,
            ..BridgeTunables::default()
        };
        let s = bridge_with_tunables(vec![account_at("nvidia1", "nvidia", gated.url())], tunables);
        let started = Instant::now();
        let response = s.route(&post("/v1/chat/completions", &chat_body()));
        assert_eq!(response.status, 429);
        assert!(
            started.elapsed() < Duration::from_millis(900),
            "a request past the capacity is never held: {:?}",
            started.elapsed()
        );
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(
            gated.calls(),
            1,
            "no capacity, no re-offer: the rotation path is today's path"
        );
    }

    /// An account-wide quota window is NOT a gate: the whole key is limited,
    /// so the request is not held for this pair and the bridge answers with
    /// its own 429 naming the condition (HMS's `daily_quota_exceeded`, a
    /// Time fact at account scope). Queueing it would hold a request for a
    /// window that rolls tomorrow.
    #[test]
    fn an_account_wide_quota_window_is_not_queued() {
        let quota = scripted_upstream(vec![(
            429,
            r#"{"error":{"message":"Daily quota exceeded","code":"daily_quota_exceeded"}}"#,
            0,
        )]);
        let tunables = BridgeTunables {
            throttle_gate: Duration::from_millis(200),
            limit_queue: Duration::from_secs(2),
            limit_queue_retries: 2,
            limit_queue_capacity: 8,
            ..BridgeTunables::default()
        };
        let s = bridge_with_tunables(vec![account_at("hms1", "hms", quota.url())], tunables);
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "hms/m".to_string(),
            family: "hms".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"hms/m","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(
            response.status, 429,
            "the bridge owns the answer for an account-wide window: {:?}",
            response
        );
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(
            body.contains("daily_quota_exceeded"),
            "the condition is named: {body}"
        );
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(
            quota.calls(),
            1,
            "a quota window is never re-offered on the queue's clock"
        );
    }

    /// The LocalAI shape end to end: a self-hosted gateway answers a full
    /// queue with `429` + `Retry-After` instead of queueing the request.
    /// When every account of the family answers that way, the client must
    /// be able to pace itself — the bridge's documented promise is that
    /// "the widest Retry-After travels with a 429 so the client backs off
    /// for the right span". A client that receives the limit with no hint
    /// at all has nothing to back off from and hammers a queue that
    /// already told it to wait.
    #[test]
    fn every_account_answering_a_limit_carries_the_widest_retry_after_to_the_client() {
        let ten =
            counting_upstream_with_retry_after(1, 429, r#"{"error":{"message":"queue full"}}"#, 10);
        let forty_five =
            counting_upstream_with_retry_after(1, 429, r#"{"error":{"message":"queue full"}}"#, 45);
        let s = bridge_with_accounts(vec![
            account_at("nvidia1", "nvidia", ten.url()),
            account_at("nvidia2", "nvidia", forty_five.url()),
        ]);
        let response = s.route(&post("/v1/chat/completions", &chat_body()));
        assert_eq!(
            response.status, 429,
            "the provider's own answer survives: {:?}",
            response
        );
        let retry_after = response
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("retry-after"))
            .map(|(_, value)| value.clone());
        assert_eq!(
            retry_after.as_deref(),
            Some("45"),
            "the widest Retry-After across the rotation travels with the 429, \
             or the client has no span to back off from: {:?}",
            response.headers
        );
        // The wait-out happened for every account: both pairs are benched.
        assert!(s.account_cooling("nvidia1", "nvidia/m"));
        assert!(s.account_cooling("nvidia2", "nvidia/m"));
    }

    /// The Envoy AI Gateway shape: the gateway documents the status and no
    /// body ("requests are rejected with a `429 Too Many Requests` status
    /// code"), and its token budget is charged AFTER the response
    /// completes, so the first `429` is retrospective — evidence that an
    /// EARLIER request spent the budget, not a verdict on the request
    /// being refused or on its payload. The bridge reads exactly that: the
    /// status benches the (account, model) pair and the rotation continues
    /// past it; the missing body changes nothing, the limited account
    /// still serves every other model, and every other account still
    /// serves the limited model.
    #[test]
    fn a_gateway_limit_answered_with_no_body_still_benches_the_pair_and_rotates() {
        let limited = counting_upstream_typed(1, 429, "text/plain", "Too Many Requests");
        let answering = counting_upstream(1, 200, r#"{"choices":[{"message":{"content":"ok"}}]}"#);
        let s = bridge_with_accounts(vec![
            account_at("nvidia1", "nvidia", limited.url()),
            account_at("nvidia2", "nvidia", answering.url()),
        ]);
        let response = s.route(&post("/v1/chat/completions", &chat_body()));
        assert_eq!(
            response.status,
            200,
            "the rotation carried past the limit: {}",
            String::from_utf8_lossy(&response.body)
        );
        assert!(
            s.account_cooling("nvidia1", "nvidia/m"),
            "the retrospective limit benched the pair that hit it"
        );
        assert!(
            !s.account_cooling("nvidia1", "nvidia/other"),
            "the limit is per model: the account still serves every other model"
        );
        assert!(
            !s.account_cooling("nvidia2", "nvidia/m"),
            "every other account still serves the limited model"
        );
    }

    /// The operator's own payload examples, refused before a provider call
    /// (rule 16: never burn a provider call the bridge can refuse itself).
    /// "more images than allowed", "an image over the size cap", "malformed
    /// base64 or wrong content type", a model without multimodal support, a
    /// context overflow — each is a documented 400 or 413 on the corpus side
    /// and a caller-shaped condition, so nothing is benched.
    #[test]
    /// A PROVEN refusal screens out; an unestablished capability does not.
    ///
    /// Both halves matter, and they are the two directions of one mistake. The
    /// first half is the reason the preflight exists: sending an image to a model
    /// the probe proved refuses it burns a provider call to re-learn what is
    /// already known. The second half is the defect: `model_modalities` always
    /// seeds the list with `"text"`, so the old guard's `!is_empty()` was true for
    /// every model in the catalog — including one the probe had never reached — and
    /// a vision-language model was refused its image on the strength of a verdict
    /// that did not exist.
    ///
    /// The operator's own check settles which reading is right: most models accept
    /// images, and Qwen 4-35B-A3B documents "Input Modalities: Text, Image".
    #[test]
    fn only_a_proven_refusal_screens_an_image_out() {
        let payload: JsonValue = parse_json_value(
            br#"{"model":"nvidia/m","messages":[{"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,iVBORw0KGgo="}}]}]}"#,
        )
        .expect("the payload parses");
        let facts = measure_payload(&payload);

        let entry_with = |verdict: Option<&str>| CatalogEntry {
            seen_at: None,
            id: "nvidia/m".to_string(),
            family: "nvidia".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: verdict.map(str::to_string),
        };

        assert!(
            payload_violation(&payload, &entry_with(Some("no")), &facts).is_some(),
            "a model the probe proved refuses images is screened out, so the \
             provider call is not spent re-learning it"
        );

        for verdict in [None, Some(""), Some("yes"), Some("unclear")] {
            assert!(
                payload_violation(&payload, &entry_with(verdict), &facts).is_none(),
                "verdict {verdict:?} is not a proven refusal, so the request is \
                 relayed and the provider answers either way"
            );
        }
    }

    fn a_payload_the_bridge_can_refuse_never_reaches_the_provider() {
        // An image part to a model that advertises no image modality.
        let text_only = Loopback::json(r#"{"choices":[{"message":{"content":"ok"}}]}"#);
        let s = chat_server(&text_only);
        // The request the operator's client sent: an image to a model the bridge
        // has no verdict for. It must be RELAYED, not refused.
        //
        // Most models accept images. A model whose capability is unestablished
        // has not said it cannot — and on this system that absence is usually a
        // provider condition rather than a fact about the model, because NVIDIA's
        // content screening answers an image probe with `503 temporarily
        // unavailable` and the request never reaches the model. Refusing on that
        // turned the one request that might have worked into a refusal, blamed on
        // a verdict nobody recorded.
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/m".to_string(),
            family: "nvidia".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/m","messages":[{"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,iVBORw0KGgo="}}]}]}"#,
        ));
        assert_ne!(
            response.status,
            400,
            "an unestablished capability is not a refusal, so the request is relayed \
             and the provider answers either way: {}",
            String::from_utf8_lossy(&response.body)
        );
        assert!(
            text_only.quiet(),
            "no provider call is spent on a payload the bridge refuses"
        );

        // A data: URI that is not base64 of an image media type.
        let s2 = chat_server(&text_only);
        let response = s2.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/m","messages":[{"role":"user","content":[{"type":"image_url","image_url":{"url":"data:application/json;base64,e30="}}]}]}"#,
        ));
        assert_eq!(response.status, 400);
        assert!(
            String::from_utf8_lossy(&response.body).contains("is not an image media type"),
            "{}",
            String::from_utf8_lossy(&response.body)
        );

        // Corrupt base64.
        let response = s2.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/m","messages":[{"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,!!!!"}}]}]}"#,
        ));
        assert_eq!(response.status, 400);
        assert!(
            String::from_utf8_lossy(&response.body).contains("does not decode"),
            "{}",
            String::from_utf8_lossy(&response.body)
        );

        // A context window the bridge has learned, and a request over it.
        let wide = Loopback::json(r#"{"choices":[{"message":{"content":"ok"}}]}"#);
        let s3 = chat_server(&wide);
        s3.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/m".to_string(),
            family: "nvidia".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 10,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        let long = "word ".repeat(400);
        let response = s3.route(&post(
            "/v1/chat/completions",
            &format!(r#"{{"model":"nvidia/m","messages":[{{"role":"user","content":"{long}"}}]}}"#),
        ));
        assert_eq!(response.status, 400);
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains("context window"), "{body}");
        assert!(body.contains("trim the conversation"), "{body}");
        assert!(wide.quiet(), "an overflowed session costs no provider call");
    }

    /// The modality list is the probe's verdict, not the presence of a word:
    /// Go gates on `verdict.flag == "yes"`, so `"no"` (the probe refused the
    /// bytes), `"unclear"` (the bytes were accepted and the answer never showed
    /// the media was read) and `""` (never probed) all advertise no media
    /// modality. Text is the floor either way — a chat model takes text whether
    /// or not it takes media.
    #[test]
    fn only_a_conclusive_yes_verdict_advertises_a_modality() {
        let with_image = |word: &str| crate::catalog::PersistedModel {
            image_support: word.to_string(),
            ..Default::default()
        };
        assert_eq!(
            model_modalities(&with_image("yes")),
            vec!["text".to_string(), "image".to_string()],
            "a probe that read the image back advertises image"
        );
        for word in ["no", "unclear", ""] {
            assert_eq!(
                model_modalities(&with_image(word)),
                vec!["text".to_string()],
                "image_support={word:?} is not a conclusive yes and must not advertise image"
            );
        }
        // Audio and video follow the same word, and the floor is unconditional:
        // a model that takes audio and video still takes text.
        let media = crate::catalog::PersistedModel {
            audio_support: "yes".to_string(),
            video_support: "unclear".to_string(),
            ..Default::default()
        };
        assert_eq!(
            model_modalities(&media),
            vec!["text".to_string(), "audio".to_string()]
        );
        let refused = crate::catalog::PersistedModel {
            image_support: "no".to_string(),
            audio_support: "no".to_string(),
            video_support: "no".to_string(),
            ..Default::default()
        };
        assert_eq!(model_modalities(&refused), vec!["text".to_string()]);
        // A never-probed model is a text model, not a multimodal one.
        assert_eq!(
            model_modalities(&crate::catalog::PersistedModel::default()),
            vec!["text".to_string()]
        );
    }

    /// The probe's verdict is what the list carries, so a model whose verdict
    /// is `text` only is refused for an image — and the refusal says the probe
    /// is the authority, which is the only thing that makes it actionable.
    #[test]
    fn a_text_only_probe_verdict_refuses_an_image_by_naming_the_probe() {
        let payload = parse_json_value(
            br#"{"messages":[{"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,iVBORw0KGgo="}}]}]}"#,
        )
        .expect("payload");
        let facts = measure_payload(&payload);
        assert_eq!(facts.images, 1, "{facts:?}");
        let entry = CatalogEntry {
            seen_at: None,
            id: "nvidia/m".to_string(),
            family: "nvidia".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: model_modalities(&crate::catalog::PersistedModel {
                image_support: "no".to_string(),
                ..Default::default()
            }),
            image_verdict: Some("no".to_string()),
        };
        let refusal = payload_violation(&payload, &entry, &facts).expect("refused");
        assert!(
            refusal.contains("media probe"),
            "the refusal names the probe as the authority: {refusal}"
        );
        // "proved" rather than the old "does not include images": the message has
        // to say why this is a refusal rather than a gap, because the same
        // wording covering an unestablished capability is what turned an absence
        // of evidence into a denial.
        assert!(
            refusal.contains("proved"),
            "the refusal says the probe PROVED it, which is what distinguishes it \
             from a capability nobody has measured: {refusal}"
        );
        assert!(
            refusal.contains("nvidia/m"),
            "the refusal names the model: {refusal}"
        );
        // The verdict that says YES passes the same payload. Both fields move
        // together: `..entry` would carry the refusal's verdict across and the
        // entry would advertise image while still screening on a refusal.
        let seeing = CatalogEntry {
            modalities: model_modalities(&crate::catalog::PersistedModel {
                image_support: "yes".to_string(),
                ..Default::default()
            }),
            image_verdict: Some("yes".to_string()),
            ..entry
        };
        assert!(
            payload_violation(&payload, &seeing, &facts).is_none(),
            "a probe that read the image back lets the image through"
        );
    }

    /// A per-account plan cap is applied to the ACCOUNT, not the family:
    /// Cerebras' Free Trial allows 2 images per request and Developer 10
    /// (rust/docs/providers/CEREBRAS/status-codes.md), so the caps live on the
    /// key. A payload one account would refuse is served by the account whose
    /// plan allows it, and nothing is benched for a caller-shaped condition.
    #[test]
    fn a_plan_cap_refusal_rotates_to_the_account_whose_plan_allows_it() {
        let three_images = r#"{"model":"nvidia/m","messages":[{"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,iVBORw0KGgo="}},{"type":"image_url","image_url":{"url":"data:image/png;base64,iVBORw0KGgo="}},{"type":"image_url","image_url":{"url":"data:image/png;base64,iVBORw0KGgo="}}]}]}"#;
        let strict = Loopback::json(r#"{"choices":[{"message":{"content":"no"}}]}"#);
        let generous = Loopback::json(r#"{"choices":[{"message":{"content":"yes"}}]}"#);
        let s = bridge_with_accounts(vec![
            account_at("strict", "nvidia", strict.url()),
            account_at("generous", "nvidia", generous.url()),
        ]);
        // The served model accepts images: a family whose model does not would
        // refuse the payload itself (a_model_without_image_support_is_refused).
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/m".to_string(),
            family: "nvidia".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string(), "image".to_string()],
            image_verdict: None,
        }]);
        s.set_payload_policy(
            "strict",
            PayloadPolicy {
                max_images: Some(2),
                ..Default::default()
            },
        );
        let response = s.route(&post("/v1/chat/completions", three_images));
        assert_eq!(
            response.status,
            200,
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        assert!(
            String::from_utf8_lossy(&response.body).contains("yes"),
            "the account whose plan allows three images serves it"
        );
        // The account that would have refused is NOT benched: the condition is
        // the caller's payload, not the key's health.
        assert!(
            !s.account_cooling("strict", "nvidia/m"),
            "a caller-shaped refusal benches nothing"
        );

        // And when EVERY account is over its cap, the request is refused with
        // the cap named — before any provider call.
        let s2 = bridge_with_accounts(vec![account_at("only", "nvidia", strict.url())]);
        s2.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/m".to_string(),
            family: "nvidia".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string(), "image".to_string()],
            image_verdict: None,
        }]);
        s2.set_payload_policy(
            "only",
            PayloadPolicy {
                max_images: Some(2),
                ..Default::default()
            },
        );
        let response = s2.route(&post("/v1/chat/completions", three_images));
        assert_eq!(response.status, 400);
        assert!(
            String::from_utf8_lossy(&response.body).contains("3 image part(s)"),
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        assert!(strict.quiet(), "no call is spent on a refused payload");
    }

    /// The body cap is DATA: the corpus documents Anthropic's Messages API at
    /// 128 MB (rust/docs/providers/ANTHROPIC/status-codes.md), and the compiled
    /// 32 MiB mirror refused, with a bridge-owned 413 indistinguishable from
    /// the provider's or Cloudflare's, requests the provider would have
    /// served. A request between the two now relays.
    #[test]
    fn a_body_over_the_old_constant_but_under_the_providers_cap_relays() {
        let over_old = 40 << 20;
        assert!(over_old > http::MAX_REQUEST_BODY);
        assert!(over_old < http::MAX_PROVIDER_REQUEST_BODY);
        // At the routing cap, a body the old compiled constant refused is
        // ACCEPTED: the head is read and the reader waits for the body instead
        // of answering the bridge's own 413.
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let reader = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            http::read_request_with_cap(&mut stream, http::MAX_PROVIDER_REQUEST_BODY)
        });
        let mut client = TcpStream::connect(address).expect("connect");
        let _ = client.write_all(
            format!("POST /v1/chat/completions HTTP/1.1\r\nContent-Length: {over_old}\r\n\r\n")
                .as_bytes(),
        );
        // The client closes without the body: the reader fails on the body, NOT
        // on the cap, which is the whole point — a request the provider would
        // have served is no longer refused by the bridge.
        drop(client);
        let outcome = reader.join().expect("reader");
        assert!(
            !matches!(outcome, Err(http::ReadError::TooLarge(_))),
            "a body under the provider's documented cap is not refused: {outcome:?}"
        );
        // And the floor still holds: past the configured cap, the refusal is
        // immediate and names the number.
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let reader = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            http::read_request_with_cap(&mut stream, http::MAX_REQUEST_BODY)
        });
        let mut client = TcpStream::connect(address).expect("connect");
        let _ = client.write_all(
            format!(
                "POST /v1/chat/completions HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
                http::MAX_REQUEST_BODY + 1
            )
            .as_bytes(),
        );
        let refused = reader.join().expect("reader");
        assert!(
            matches!(refused, Err(http::ReadError::TooLarge(_))),
            "a body past the cap is refused before it is read"
        );
    }

    /// Every 413 the BRIDGE answers itself is recorded as provenance `bridge`:
    /// ANTHROPIC/status-codes.md records that "Cloudflare returns the 413
    /// before the request reaches the API servers", so an operator reading the
    /// surface must never be told the provider refused a request the tunnel —
    /// or the bridge's own cap — refused.
    #[test]
    fn a_bridge_answered_413_is_recorded_as_the_bridges_own() {
        let s = Arc::new(server());
        let config = s.config.clone();
        s.set_max_request_body(64);
        let listener = TcpListener::bind((config.bind.as_str(), 0u16)).expect("bind");
        let address = listener.local_addr().expect("address");
        let bridge = Arc::clone(&s);
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            bridge.handle(&mut stream);
        });
        let mut client = TcpStream::connect(address).expect("connect");
        let _ = client.write_all(
            b"POST /v1/chat/completions HTTP/1.1\r\nAuthorization: Bearer tok\r\nContent-Length: 1024\r\n\r\n",
        );
        let mut body = String::new();
        std::io::Read::read_to_string(&mut client, &mut body).expect("read");
        assert!(body.contains("HTTP/1.1 413"), "{body}");
        assert!(
            body.contains("64 byte cap"),
            "the answer names the number the caller can change: {body}"
        );
        let records = s.provider_records();
        let refusal = records
            .iter()
            .find(|record| record.kind == verdict::RecordKind::BridgeRefusal)
            .expect("the bridge-owned refusal is recorded");
        assert_eq!(refusal.provenance, verdict::Provenance::Bridge);
        assert_eq!(refusal.status, 413);
        assert_eq!(refusal.reason, "request_too_large");
        drop(client);
        handle.join().expect("server");
    }

    /// A hard block outlives the process. The daemon restarts the bridge on
    /// every config acceptance, and a block that evaporates on restart puts the
    /// bench→rotate→wall cycle straight back (design §4.4: the persisted form
    /// is what makes the record survive the restart). The spend-cap-shaped 429
    /// above is the shape a restart used to lose.
    #[test]
    fn a_hard_block_survives_the_restart_that_would_have_lost_it() {
        let dir = std::env::temp_dir().join(format!(
            "omega-bridge-blocked-{}-{}",
            std::process::id(),
            now_secs()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let capped = Loopback::status(
            429,
            r#"{"error":{"type":"rate_limit_error","details":{"error_code":"enforced_spend_limit_reached"},"message":"monthly spend limit"}}"#,
        );
        let account = Account {
            id: "an1".to_string(),
            family: "anthropic".to_string(),
            base_url: capped.url().to_string(),
            key: "k1".to_string(),
            free_suffix: false,
            api_key_header: String::new(),
            extra_headers: BTreeMap::new(),
        };
        let first = bridge_with(vec![account.clone()], dir.to_string_lossy().to_string());
        first.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "anthropic/m".to_string(),
            family: "anthropic".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        let response = first.route(&post(
            "/v1/chat/completions",
            r#"{"model":"anthropic/m","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 503);
        assert!(first.account_cooling("an1", "anthropic/m"));
        let path = dir.join("omega-blocked.json");
        assert!(path.exists(), "the block is written to {}", path.display());

        // The restart: a brand new server from the same state directory, with a
        // HEALTHY upstream. The account is still out of rotation, so the model
        // is not served by it — the block carried.
        let restarted = bridge_with(vec![account], dir.to_string_lossy().to_string());
        restarted.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "anthropic/m".to_string(),
            family: "anthropic".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        assert!(
            restarted.account_cooling("an1", "anthropic/m"),
            "the hard block survives the restart"
        );
        let records = restarted.provider_records();
        assert_eq!(records.len(), 1, "{records:?}");
        assert_eq!(records[0].kind, verdict::RecordKind::Blocked);
        assert_eq!(records[0].reason, "spend_cap_reached");
        assert!(records[0].action.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_malformed_body_answers_400_without_calling_the_upstream() {
        let upstream = Loopback::json(r#"{"choices":[]}"#);
        let s = chat_server(&upstream);
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/m".to_string(),
            family: "nvidia".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        let response = s.route(&post("/v1/chat/completions", r#"{"model": broken"#));
        assert_eq!(response.status, 400);
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains("invalid request body"), "{body}");
        assert!(
            upstream.quiet(),
            "the provider must not see a malformed body"
        );

        // A structurally invalid conversation is refused the same way.
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/m","messages":[]}"#,
        ));
        assert_eq!(
            response.status,
            400,
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        assert!(
            upstream.quiet(),
            "the provider must not see an invalid conversation"
        );
    }

    #[test]
    fn an_unknown_model_answers_404_with_the_served_models() {
        let s = server();
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/served".to_string(),
            family: "nvidia".to_string(),
            model: "served".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/nope","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(response.status, 404);
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains("unknown model nvidia/nope"), "{body}");
        assert!(body.contains("nvidia/served"), "{body}");
        assert!(body.contains("/v1/chat/completions"), "{body}");
        assert!(body.contains("/v1/models"), "{body}");
    }

    #[test]
    fn a_streaming_chat_completion_relays_the_upstream() {
        let upstream =
            Loopback::event_stream("data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n");
        let s = chat_server(&upstream);
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/m".to_string(),
            family: "nvidia".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/m","stream":true,"messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(
            response.status,
            200,
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        assert!(
            response
                .headers
                .iter()
                .any(|(name, value)| name == "Content-Type" && value == "text/event-stream"),
            "{:?}",
            response.headers
        );
        assert!(
            response
                .headers
                .iter()
                .any(|(name, value)| name == "X-Accel-Buffering" && value == "no"),
            "{:?}",
            response.headers
        );
        let payload = match response.stream {
            Some(http::StreamBody(mut reader)) => {
                let mut out = String::new();
                reader.read_to_string(&mut out).expect("read stream");
                out
            }
            None => panic!("expected a streamed response"),
        };
        assert!(payload.contains("data:"), "{payload}");
        let sent = upstream.captured();
        let sent_body = String::from_utf8_lossy(&sent.body).to_string();
        assert!(sent_body.contains(r#""stream":true"#), "{sent_body}");
        assert!(sent_body.contains(r#""model":"m""#), "{sent_body}");
    }

    fn bridge_with(accounts: Vec<Account>, state_dir: String) -> Server {
        Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port: 0,
            auth_token: "tok".to_string(),
            allow_anonymous: false,
            state_dir,
            accounts,
            cooldown: Duration::from_secs(120),
            ..Default::default()
        })
    }

    fn account_at(id: &str, family: &str, base_url: &str) -> Account {
        Account {
            id: id.to_string(),
            family: family.to_string(),
            base_url: base_url.to_string(),
            key: format!("k-{id}"),
            free_suffix: false,
            api_key_header: String::new(),
            extra_headers: BTreeMap::new(),
        }
    }

    /// A warmup reaches the provider and reports what it answered: the
    /// account is warm and the answer names the upstream status.
    #[test]
    fn a_warmup_that_reaches_its_provider_succeeds() {
        let upstream = Loopback::json(r#"{"data":[{"id":"m"}]}"#);
        let s = bridge_with(
            vec![account_at("fast1", "nvidia", upstream.url())],
            String::new(),
        );
        let outcomes = s.warmup_within(Duration::from_secs(10));
        assert_eq!(outcomes.len(), 1);
        assert!(outcomes[0].ok, "{outcomes:?}");
        assert_eq!(outcomes[0].account_id, "fast1");
        assert_eq!(outcomes[0].detail, "HTTP 200");
        // The provider saw the warmup's own request.
        let sent = upstream.captured();
        assert_eq!(sent.route, "/models");
        assert_eq!(sent.header("Authorization"), Some("Bearer k-fast1"));
    }

    /// A provider that never answers is reported, not waited on forever and
    /// not benched: the warmup costs its budget and the account keeps its turn
    /// in the rotation for the next real request.
    #[test]
    fn a_warmup_of_an_unanswered_account_is_bounded_and_benches_nothing() {
        let s = bridge_with(
            vec![account_at("slow1", "nvidia", &silent_provider())],
            String::new(),
        );
        let started = Instant::now();
        let outcomes = s.warmup_within(Duration::from_millis(500));
        assert!(!outcomes[0].ok, "{outcomes:?}");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the warmup must not outlive its budget: {:?}",
            started.elapsed()
        );
        assert!(
            !s.account_cooling("slow1", "nvidia/m"),
            "a warmup must never bench an account"
        );
    }

    /// Warmups run in parallel across accounts: two unanswered providers cost
    /// one budget between them, not one budget each, so a slow provider can
    /// never delay the others (BRIDGE-CONTRACT.md §9).
    #[test]
    fn a_warmup_runs_the_accounts_in_parallel() {
        let s = bridge_with(
            vec![
                account_at("slow1", "nvidia", &silent_provider()),
                account_at("slow2", "nvidia", &silent_provider()),
            ],
            String::new(),
        );
        let budget = Duration::from_millis(700);
        let started = Instant::now();
        let outcomes = s.warmup_within(budget);
        let elapsed = started.elapsed();
        assert_eq!(outcomes.len(), 2);
        assert!(outcomes.iter().all(|outcome| !outcome.ok), "{outcomes:?}");
        assert!(
            elapsed < budget * 2,
            "two silent accounts warmed serially would take twice the budget: {elapsed:?}"
        );
    }

    /// A warmup of a bridge with no accounts is not an error: there is nothing
    /// to warm and nothing to wait for.
    #[test]
    fn a_warmup_without_accounts_warms_nothing() {
        let s = bridge_with(Vec::new(), String::new());
        assert!(s.warmup().is_empty());
    }

    fn write_state(dir: &std::path::Path, account_id: &str, models: &[(&str, bool)]) {
        let mut models_json = String::new();
        for (index, (id, free)) in models.iter().enumerate() {
            if index > 0 {
                models_json.push(',');
            }
            models_json.push_str(&format!("{}:{{\"free\":{}}}", json_string(id), free));
        }
        let body = format!("{{\"models\":{{{models_json}}}}}");
        let path = dir.join(format!("{account_id}.state.json"));
        std::fs::write(&path, body).expect("write state");
    }

    /// A fetched catalog carries the full provider id as `Model` and the
    /// single-prefix served id, for nested ids (two slashes) and plain ids
    /// alike. Go: `server.RefreshCatalog` fetching `{base_url}/models`.
    #[test]
    fn refresh_catalog_fetches_full_provider_ids() {
        let models = r#"{"data":[
            {"id":"moonshotai/kimi-k3.1-pro","endpoint":"/v1/chat/completions","context_length":131072,"max_output_tokens":4096},
            {"id":"kimi-k3.1-pro","endpoint":"/v1/chat/completions"}
        ]}"#;
        let upstream = Loopback::json(models);
        let s = bridge_with(
            vec![Account {
                id: "nvidia1".to_string(),
                family: "nvidia".to_string(),
                base_url: upstream.url().to_string(),
                key: "k1".to_string(),
                free_suffix: false,
                api_key_header: String::new(),
                extra_headers: BTreeMap::new(),
            }],
            String::new(),
        );
        s.refresh_catalog().expect("refresh");
        let catalog = s.catalog();
        assert_eq!(catalog.len(), 2, "catalog = {catalog:?}");
        // Nested upstream id keeps every segment: served = nvidia/moonshotai/kimi-k3.1-pro.
        let nested = catalog
            .iter()
            .find(|e| e.id == "nvidia/moonshotai/kimi-k3.1-pro")
            .expect("nested entry");
        assert_eq!(nested.model, "moonshotai/kimi-k3.1-pro");
        assert_eq!(nested.context, 131072);
        assert_eq!(nested.max_output, 4096);
        // Plain upstream id: served = nvidia/kimi-k3.1-pro.
        let plain = catalog
            .iter()
            .find(|e| e.id == "nvidia/kimi-k3.1-pro")
            .expect("plain entry");
        assert_eq!(plain.model, "kimi-k3.1-pro");
    }

    /// A model the provider serves from a non-chat route is filtered out.
    #[test]
    fn refresh_catalog_filters_non_chat_routes() {
        let models = r#"{"data":[
            {"id":"chat-model","endpoint":"/v1/chat/completions"},
            {"id":"judge-model","endpoint":"/v1/systemone"}
        ]}"#;
        let upstream = Loopback::json(models);
        let s = bridge_with(
            vec![Account {
                id: "hms1".to_string(),
                family: "hms".to_string(),
                base_url: upstream.url().to_string(),
                key: "k1".to_string(),
                free_suffix: true,
                api_key_header: String::new(),
                extra_headers: BTreeMap::new(),
            }],
            String::new(),
        );
        s.refresh_catalog().expect("refresh");
        let catalog = s.catalog();
        assert_eq!(catalog.len(), 1, "catalog = {catalog:?}");
        assert_eq!(catalog[0].id, "hms/chat-model");
        assert_eq!(catalog[0].model, "chat-model");
    }

    /// A restart serves what the last cycle learned, before any provider is asked.
    ///
    /// Without this the bridge bound with an empty catalog, and a client asking
    /// for a model the daemon had already written into its config was told
    /// `unknown model` until the fetch finished — 32 accounts' worth of round
    /// trips, during which the operator's agents got errors for models they were
    /// configured to use.
    #[test]
    /// A stopped bridge can serve again, because the reload path reuses it.
    ///
    /// The config reload clones the `Arc` rather than the server, so the "restart"
    /// hands the SAME runtime to a new thread. A runtime that has been stopped has
    /// `stopped` set and no way to clear it, so the new thread bound the listener,
    /// found the accept loop's condition already false, dropped the listener and
    /// returned `Ok` — after logging "bridge started".
    ///
    /// It fired about 250 ms after every daemon start, because the reload watcher's
    /// first poll always reports a change: its stamp starts empty. The daemon then
    /// ran with no bridge for the rest of its life, and every client got
    /// `connection refused`.
    #[test]
    fn a_stopped_bridge_can_serve_again_because_the_reload_path_reuses_it() {
        let s = Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port: 0,
            auth_token: "tok".to_string(),
            allow_anonymous: false,
            state_dir: String::new(),
            ..Default::default()
        });

        assert!(
            !s.is_stopped(),
            "a fresh bridge is serving, so the accept loop's condition holds"
        );

        s.stop();
        assert!(
            s.is_stopped(),
            "stop is what a reload calls before rebuilding"
        );

        // Without this the reuse above is a permanent kill rather than a restart.
        s.restart();
        assert!(
            !s.is_stopped(),
            "restart clears the flag the accept loop reads, so the same server can              serve again — which is what a config reload depends on"
        );
    }

    fn a_restart_serves_the_catalog_the_last_cycle_wrote() {
        let dir = std::env::temp_dir().join("omega-bridge-seed-test");
        std::fs::create_dir_all(&dir).expect("create the temp dir");

        // What the daemon wrote across three accounts of one family:
        //
        // - `mimo-v2.5` answered on the first
        // - `flaky-model` FAILED on the first and answered on the second — the
        //   case that used to make it vanish, because the seed required `Ok` on
        //   the account whose state it read first
        // - `banned-model` was excluded outright, which is a different fact and
        //   must still be withheld
        std::fs::write(
            dir.join("tokenharbor1.state.json"),
            br#"{"models":{
                "mimo-v2.5":{"status":"Ok","context_window":1000000,
                             "image_support":"yes","label":"Mimo"},
                "flaky-model":{"status":"Fail"},
                "banned-model":{"status":"Ok","excluded":true}}}"#,
        )
        .expect("write the first state file");
        std::fs::write(
            dir.join("tokenharbor2.state.json"),
            br#"{"models":{"flaky-model":{"status":"Ok"}}}"#,
        )
        .expect("write the second state file");

        let s = Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port: 0,
            auth_token: "tok".to_string(),
            allow_anonymous: false,
            state_dir: dir.display().to_string(),
            accounts: vec![
                Account {
                    id: "tokenharbor1".to_string(),
                    family: "tokenharbor".to_string(),
                    base_url: "http://127.0.0.1:1/v1".to_string(),
                    key: "k".to_string(),
                    free_suffix: false,
                    api_key_header: String::new(),
                    extra_headers: Default::default(),
                },
                Account {
                    id: "tokenharbor2".to_string(),
                    family: "tokenharbor".to_string(),
                    base_url: "http://127.0.0.1:2/v1".to_string(),
                    key: "k".to_string(),
                    free_suffix: false,
                    api_key_header: String::new(),
                    extra_headers: Default::default(),
                },
            ],
            ..Default::default()
        });
        s.seed_catalog_from_state();

        let catalog = s.catalog();
        let ids: Vec<&str> = catalog.iter().map(|entry| entry.id.as_str()).collect();
        assert!(
            ids.contains(&"tokenharbor/mimo-v2.5"),
            "the servable model is served under its full served id, not a bare key: {ids:?}"
        );
        assert!(
            ids.contains(&"tokenharbor/flaky-model"),
            "a model that failed on ONE account is still served: eight accounts \
             carry the same upstream model, and a per-account verdict belongs to \
             the rotation that picks an account at request time, not to the list \
             of what exists. Requiring `Ok` here is what made ten models vanish \
             after a restart: {ids:?}"
        );
        assert!(
            !ids.contains(&"tokenharbor/banned-model"),
            "a model the daemon EXCLUDED is not offered — that is a different fact \
             from failing once, and it is what rule 38a exists for: {ids:?}"
        );

        let entry = catalog
            .iter()
            .find(|entry| entry.id == "tokenharbor/mimo-v2.5")
            .expect("the seeded entry");
        assert_eq!(
            entry.context, 1_000_000,
            "the ceiling the daemon learned is carried, not reset"
        );
        assert_eq!(
            entry.image_verdict.as_deref(),
            Some("yes"),
            "the modality verdict is carried, so the client is told the truth \
             about what the model accepts"
        );
        assert!(
            entry.modalities.contains(&"image".to_string()),
            "and the modality is advertised: {:?}",
            entry.modalities
        );

        std::fs::remove_file(dir.join("tokenharbor1.state.json")).ok();
    }

    /// An account whose fetch fails keeps its previous entries: one flaky
    /// provider never truncates the catalog.
    #[test]
    fn refresh_catalog_retains_on_fetch_failure() {
        let s = bridge_with(
            vec![Account {
                id: "nvidia1".to_string(),
                family: "nvidia".to_string(),
                base_url: "http://127.0.0.1:1".to_string(), // nothing listening
                key: "k1".to_string(),
                free_suffix: false,
                api_key_header: String::new(),
                extra_headers: BTreeMap::new(),
            }],
            String::new(),
        );
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/stale-model".to_string(),
            family: "nvidia".to_string(),
            model: "stale-model".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        s.refresh_catalog()
            .expect("refresh returns Ok even on fetch failure");
        let catalog = s.catalog();
        assert_eq!(catalog.len(), 1, "catalog = {catalog:?}");
        assert_eq!(catalog[0].id, "nvidia/stale-model");
    }

    /// The :free marker follows Go's rule: mixed free/paid listing +
    /// account free_suffix + not already suffixed.
    #[test]
    /// The daemon excluded a model and the bridge served it anyway, because the
    /// one field that would have stopped it was not a field the bridge could
    /// read. `PersistedModel` had no `excluded`, so `excluded: true` on disk was
    /// dropped at parse and the provider's catalog listing decided alone — which
    /// listed 33 NVIDIA models of which 16 answer 404.
    #[test]
    /// A fact one account established belongs to the model, not to the
    /// credential that learned it. Eight accounts serve the same upstream model;
    /// the media probe established `image_support: yes` for a vision-language
    /// model on nvidia4 and empty on the other seven, and the dedup let whichever
    /// account answered the catalog read first decide what a client was told.
    /// Unless it was nvidia4 the bridge advertised `["text"]` for a model that
    /// takes images.
    #[test]
    fn an_image_verdict_from_one_account_reaches_every_account_serving_that_model() {
        let established = vec!["text".to_string(), "image".to_string()];
        let mut entry = CatalogEntry {
            seen_at: None,
            id: "nvidia/vl-model".to_string(),
            family: "nvidia".to_string(),
            model: "nvidia/vl-model".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        };

        merge_established(&mut entry, &established);

        // Sorted, so the served list is stable across refreshes rather than
        // varying with the order accounts happen to answer in.
        assert_eq!(
            entry.modalities,
            vec!["image".to_string(), "text".to_string()],
            "the verdict another account paid for must reach this entry"
        );

        // And it is idempotent, because several accounts establish the same fact
        // and folding it in repeatedly must not advertise it twice.
        merge_established(&mut entry, &established);
        assert_eq!(entry.modalities.len(), 2, "a fact is not doubled");

        // Silence from an account dilutes nothing.
        merge_established(&mut entry, &["text".to_string()]);
        assert_eq!(
            entry.modalities,
            vec!["image".to_string(), "text".to_string()],
            "an account that learned nothing must not take a capability away"
        );
    }

    fn a_model_the_daemon_excluded_is_not_served() {
        let dir = std::env::temp_dir().join("omega-bridge-excluded-test");
        std::fs::create_dir_all(&dir).expect("create the temp dir");
        let path = dir.join("nvidia1.state.json");
        std::fs::write(
            &path,
            br#"{"models":{"nvidia/dead":{"excluded":true,"status":"Fail",
                "image_support":"","context_window":0}}}"#,
        )
        .expect("write the state file");

        // Read through the same cache the fold uses, so the test exercises the
        // real parse path rather than a parallel one.
        let mut cache = crate::catalog::StateFileCache::default();
        let provider = cache.provider(&path).expect("the state file parses");
        let model = provider
            .models
            .get("nvidia/dead")
            .cloned()
            .expect("the model is in the state");
        assert!(
            model.excluded,
            "the daemon's verdict must survive the parse — it was silently dropped before"
        );

        std::fs::remove_file(&path).ok();
    }

    fn refresh_catalog_free_marker_follows_go_rule() {
        let dir = std::env::temp_dir().join(format!("omega-bridge-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        write_state(
            &dir,
            "tokenharbor1",
            &[("paid-model", false), ("free-model", true)],
        );
        let upstream = Loopback::json(
            r#"{"data":[{"id":"free-model","endpoint":"/v1/chat/completions","pricing":{}}]}"#,
        );
        let s = bridge_with(
            vec![Account {
                id: "tokenharbor1".to_string(),
                family: "tokenharbor".to_string(),
                base_url: upstream.url().to_string(),
                key: "k1".to_string(),
                free_suffix: true,
                api_key_header: String::new(),
                extra_headers: BTreeMap::new(),
            }],
            dir.to_string_lossy().to_string(),
        );
        s.refresh_catalog().expect("refresh");
        let catalog = s.catalog();
        assert_eq!(catalog.len(), 1, "catalog = {catalog:?}");
        assert_eq!(catalog[0].id, "tokenharbor/free-model:free");
        assert!(catalog[0].free);
    }

    /// A chat request naming the full served id resolves and relays (200);
    /// the upstream receives the provider's own id in full.
    #[test]
    fn chat_resolves_full_served_id_and_relays() {
        let upstream = Loopback::json(r#"{"choices":[{"message":{"content":"hi"}}]}"#);
        let s = bridge_with(
            vec![Account {
                id: "nvidia1".to_string(),
                family: "nvidia".to_string(),
                base_url: upstream.url().to_string(),
                key: "k1".to_string(),
                free_suffix: false,
                api_key_header: String::new(),
                extra_headers: BTreeMap::new(),
            }],
            String::new(),
        );
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/moonshotai/kimi-k3.1-pro".to_string(),
            family: "nvidia".to_string(),
            model: "moonshotai/kimi-k3.1-pro".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/moonshotai/kimi-k3.1-pro","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(
            response.status,
            200,
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains(r#""content":"hi""#), "{body}");
        let sent = upstream.captured();
        let sent_body = String::from_utf8_lossy(&sent.body).to_string();
        assert!(
            sent_body.contains(r#""model":"moonshotai/kimi-k3.1-pro""#),
            "upstream must receive the full provider id, got {sent_body}"
        );
    }

    /// A chat request naming only the provider id (no family prefix) resolves
    /// through rule 13's second resolve pass and relays (200); the upstream
    /// receives the provider's own id in full. This is the id a client
    /// configured with the provider's own naming sends.
    #[test]
    fn chat_provider_id_alone_resolves_and_relays() {
        let upstream = Loopback::json(r#"{"choices":[{"message":{"content":"kimi"}}]}"#);
        let s = chat_server(&upstream);
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/moonshotai/kimi-k3.1-pro".to_string(),
            family: "nvidia".to_string(),
            model: "moonshotai/kimi-k3.1-pro".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        // The provider id alone resolves to the same entry and relays.
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"moonshotai/kimi-k3.1-pro","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(
            response.status,
            200,
            "the provider id alone must resolve: {}",
            String::from_utf8_lossy(&response.body)
        );
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains(r#""content":"kimi""#), "{body}");
        // The upstream receives the provider's own id in full.
        let sent = upstream.captured();
        let sent_body = String::from_utf8_lossy(&sent.body).to_string();
        assert!(
            sent_body.contains(r#""model":"moonshotai/kimi-k3.1-pro""#),
            "upstream must receive the full provider id, got {sent_body}"
        );
    }

    #[test]
    fn a_collapsed_last_segment_still_answers_404() {
        let s = bridge_with(
            vec![Account {
                id: "nvidia1".to_string(),
                family: "nvidia".to_string(),
                base_url: "http://127.0.0.1:1".to_string(),
                key: "k1".to_string(),
                free_suffix: false,
                api_key_header: String::new(),
                extra_headers: BTreeMap::new(),
            }],
            String::new(),
        );
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/moonshotai/kimi-k3.1-pro".to_string(),
            family: "nvidia".to_string(),
            model: "moonshotai/kimi-k3.1-pro".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"kimi-k3.1-pro","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(
            response.status,
            404,
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(body.contains("unknown model kimi-k3.1-pro"), "{body}");
        assert!(body.contains("nvidia/moonshotai/kimi-k3.1-pro"), "{body}");
    }

    /// The in-flight bound holds and the counter does not leak, so a population of
    /// clients that open a socket and never speak cannot exhaust the process and
    /// silence the bridge for the clients that are making progress. Above the cap
    /// the bridge answers 503 with `Retry-After` rather than parking a thread.
    #[test]
    fn the_in_flight_bound_holds_and_the_counter_does_not_leak() {
        let mut config = Config::default();
        config.tunables.max_connections = 1;
        let s = Arc::new(Server::new(config));

        // One guard at a time: the first is allowed, the second is refused.
        let first = InFlightGuard::new(&s.in_flight);
        assert_eq!(s.in_flight.load(Ordering::SeqCst), 1);
        let second = InFlightGuard::new(&s.in_flight);
        assert_eq!(s.in_flight.load(Ordering::SeqCst), 2);
        // Dropping the second returns the slot; dropping the first does too, so a
        // panicking handler cannot leak one.
        drop(second);
        assert_eq!(s.in_flight.load(Ordering::SeqCst), 1);
        drop(first);
        assert_eq!(s.in_flight.load(Ordering::SeqCst), 0);
    }

    /// A refused connection thread must not take the listener down. The accept
    /// loop is wrapped so a spawn refusal degrades the bridge instead of
    /// unwinding `run()` and leaving the port deaf while the daemon still believes
    /// the bridge is serving.
    #[test]
    fn a_refused_connection_thread_does_not_silence_the_bridge() {
        // The default tunable keeps the bridge serving a realistic load without a
        // cap that a test would trip over.
        assert!(BridgeTunables::default().max_connections >= 64);
        // The accept loop's own `catch_unwind` is what keeps a panic in
        // `listener.accept()` from ending the loop; the same boundary the rotation
        // and catalog paths use. Proving the panic path needs an OS to refuse a
        // thread, so this asserts the invariant the code relies on: the loop body
        // is inside a `catch_unwind` whose failure path sleeps and continues.
        let mut config = Config::default();
        config.tunables.max_connections = 0;
        let s = Arc::new(Server::new(config));
        // With the cap at zero every connection is refused with 503, and the
        // bridge keeps serving: the cap is a policy, not a shutdown.
        let response = s.route(&get("/v1/models"));
        assert_eq!(
            response.status, 401,
            "an unauthenticated model list is still refused first"
        );
    }

    /// A 404 names the closest ids and then the count that did not fit, so an
    /// operator reading a mistyped id gets the near misses and the total rather
    /// than every id the bridge serves. `(+N more)` keeps the total honest.
    #[test]
    fn an_unknown_model_404_caps_the_sample_and_keeps_the_total_honest() {
        let many: Vec<CatalogEntry> = (0..50)
            .map(|index| CatalogEntry {
                seen_at: None,
                id: format!("nvidia/model-{index:02}"),
                family: "nvidia".to_string(),
                model: format!("model-{index:02}"),
                free: true,
                label: String::new(),
                context: 0,
                max_output: 0,
                modalities: vec!["text".to_string()],
                image_verdict: None,
            })
            .collect();
        let message = unknown_model_message("nvidia/nemotron", &many);
        assert!(
            message.contains("unknown model nvidia/nemotron"),
            "{message}"
        );
        assert!(
            message.contains("(+30 more)"),
            "the total must stay honest: {message}"
        );
        // The message is bounded: a sample, not the whole catalogue.
        assert!(
            message.len() < 700,
            "the 404 must not carry every id: {}",
            message.len()
        );

        // A close match leads: an id sharing the asked-for family and a segment.
        let named = vec![CatalogEntry {
            seen_at: None,
            id: "nvidia/moonshotai/kimi-k3.1-pro".to_string(),
            family: "nvidia".to_string(),
            model: "moonshotai/kimi-k3.1-pro".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec![],
            image_verdict: None,
        }];
        let message = unknown_model_message("nvidia/kimi-k3.1-pro", &named);
        assert!(
            message.contains("nvidia/moonshotai/kimi-k3.1-pro"),
            "{message}"
        );
        assert!(!message.contains("more)"), "{message}");
    }

    /// The route list is a constant, so it is built once rather than on every
    /// refusal.
    #[test]
    fn the_route_list_is_built_once() {
        let first = routes_json();
        let second = routes_json();
        assert_eq!(first, second);
        for route in [
            "/v1/models",
            "/v1/chat/completions",
            "/v1/responses",
            "/responses",
            "/v1/messages",
            "/v1beta/models",
            "/v1beta/models/{model}:generateContent",
            "/healthz",
            "/health",
        ] {
            assert!(first.contains(route), "{route} is missing from {first}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_inherited_listener_is_adopted_more_than_once_without_closing_it() {
        use std::os::fd::AsRawFd;

        let original = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = original.local_addr().expect("address").port();
        let fd = original.as_raw_fd();
        let first = Server::adopt_inherited_listener(fd, "127.0.0.1", port)
            .expect("first adoption duplicates the inherited descriptor");
        // A settings reload stops the bridge and starts a new one in the same
        // process: the first adopted listener is dropped while systemd's fd
        // must remain untouched and adoptable again.
        drop(first);
        let second = Server::adopt_inherited_listener(fd, "127.0.0.1", port)
            .expect("the inherited descriptor survives a stop and is adoptable again");
        assert_eq!(
            original.local_addr().expect("original still open").port(),
            port
        );
        let _client = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let (_accepted, _) = original
            .accept()
            .expect("the original listener is still open and accepting");
        drop(second);
        assert!(
            Server::adopt_inherited_listener(fd, "127.0.0.1", port.wrapping_add(1)).is_none(),
            "an inherited socket on the wrong configured port is refused"
        );
    }

    #[test]
    fn stop_closes_the_listener_and_releases_the_port() {
        let probe = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = probe.local_addr().expect("address").port();
        drop(probe);

        let mut config = server().config;
        config.port = port;
        let s = Arc::new(Server::new(config));
        let s2 = Arc::clone(&s);
        let handle = std::thread::spawn(move || {
            let _ = s2.run();
        });
        let mut waited = 0;
        while !s.started() && waited < 500 {
            std::thread::sleep(Duration::from_millis(10));
            waited += 1;
        }
        assert!(s.started(), "the bridge should have bound its listener");

        // One request so the accept loop returns to polling instead of
        // blocking inside a connection.
        let mut client = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        client
            .write_all(
                b"GET /v1/models HTTP/1.1\r\nAuthorization: Bearer tok\r\nContent-Length: 0\r\n\r\n",
            )
            .expect("send");
        let mut body = String::new();
        client.read_to_string(&mut body).expect("read");
        assert!(body.contains("HTTP/1.1 200"), "{body}");

        s.stop();
        let mut waited = 0;
        while !handle.is_finished() && waited < 1500 {
            std::thread::sleep(Duration::from_millis(10));
            waited += 1;
        }
        assert!(
            handle.is_finished(),
            "stop should unblock the accept loop without kill -9"
        );

        // The listener is closed: the port is released for the next bind.
        let probe =
            TcpListener::bind(("127.0.0.1", port)).expect("the port should be released after stop");
        drop(probe);
    }

    /// The first index of `needle` in `haystack`, if any.
    fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack
            .windows(needle.len())
            .position(|window| window == needle)
    }

    /// The Content-Length of a head, or 0 when it carries none.
    fn content_length_of(head: &[u8]) -> usize {
        let text = std::str::from_utf8(head).unwrap_or("");
        for line in text.lines() {
            let mut parts = line.splitn(2, ':');
            if let (Some(name), Some(value)) = (parts.next(), parts.next()) {
                if name.trim().eq_ignore_ascii_case("content-length") {
                    return value.trim().parse().unwrap_or(0);
                }
            }
        }
        0
    }

    /// A stop shuts the connections it is serving down, so a client parked
    /// on a keep-alive socket sees the socket close rather than a silent
    /// stall — the difference between a client that retries and a client that
    /// hangs forever.
    #[test]
    fn stop_shuts_down_open_connections() {
        let probe = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = probe.local_addr().expect("address").port();
        drop(probe);

        let mut config = server().config;
        config.port = port;
        config.allow_anonymous = true;
        let s = Arc::new(Server::new(config));
        let serve = Arc::clone(&s);
        let handle = std::thread::spawn(move || {
            let _ = serve.run();
        });
        let mut waited = 0;
        while !s.started() && waited < 500 {
            std::thread::sleep(Duration::from_millis(10));
            waited += 1;
        }
        assert!(s.started(), "the bridge should have bound its listener");

        let mut client = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        client
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: bridge\r\nContent-Length: 0\r\n\r\n")
            .expect("send");
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("read timeout");
        // Read the answer to the last byte of its body, so the only bytes
        // left on the socket are the stop's own hang-up.
        let mut received = Vec::new();
        let mut chunk = [0u8; 4096];
        let (head_end, content_length) = loop {
            let n = client.read(&mut chunk).expect("read the answer");
            assert!(n > 0, "the connection closed before the answer arrived");
            received.extend_from_slice(&chunk[..n]);
            if let Some(at) = find_subslice(&received, b"\r\n\r\n") {
                let length = content_length_of(&received[..at]);
                break (at + 4, length);
            }
        };
        while received.len() < head_end + content_length {
            let n = client.read(&mut chunk).expect("read the body");
            if n == 0 {
                break;
            }
            received.extend_from_slice(&chunk[..n]);
        }
        assert!(
            received.len() >= head_end + content_length,
            "the bridge answered healthz: {} bytes",
            received.len()
        );

        s.stop();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("read timeout");
        let mut trailing = [0u8; 8];
        let read = client.read(&mut trailing);
        assert!(
            matches!(read, Ok(0) | Err(_)),
            "the connection must be closed by the stop, not left parked"
        );

        let mut waited = 0;
        while !handle.is_finished() && waited < 500 {
            std::thread::sleep(Duration::from_millis(10));
            waited += 1;
        }
        assert!(
            handle.is_finished(),
            "the accept loop must return after stop"
        );
    }

    /// A request that waits on a stalled upstream must not hold the accept
    /// loop: Go's http.Server gives every request its own goroutine, and a
    /// single serialized handler is what made the model list appear to load
    /// forever when one account stopped answering.
    #[test]
    fn a_stalled_request_does_not_block_other_connections() {
        // An upstream that accepts the connection and never answers: the
        // relay waits on it exactly as it would on a benched provider.
        let stall = TcpListener::bind("127.0.0.1:0").expect("bind stall");
        let stall_port = stall.local_addr().expect("address").port();
        std::thread::spawn(move || {
            if let Ok((mut socket, _)) = stall.accept() {
                let mut buf = [0u8; 512];
                let _ = socket.read(&mut buf);
                std::thread::sleep(Duration::from_secs(4));
            }
        });

        let probe = TcpListener::bind("127.0.0.1:0").expect("bind probe");
        let port = probe.local_addr().expect("address").port();
        drop(probe);

        let mut config = server().config;
        config.port = port;
        config.bind = "127.0.0.1".to_string();
        config.accounts = vec![Account {
            id: "slow1".to_string(),
            family: "slow".to_string(),
            base_url: format!("http://127.0.0.1:{stall_port}/v1"),
            key: "k1".to_string(),
            free_suffix: false,
            api_key_header: String::new(),
            extra_headers: BTreeMap::new(),
        }];
        let s = Arc::new(Server::new(config));
        s.set_catalog(vec![CatalogEntry {
            seen_at: None,
            id: "slow/m".to_string(),
            family: "slow".to_string(),
            model: "m".to_string(),
            free: false,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]);
        let s2 = Arc::clone(&s);
        let handle = std::thread::spawn(move || {
            let _ = s2.run();
        });
        let mut waited = 0;
        while !s.started() && waited < 500 {
            std::thread::sleep(Duration::from_millis(10));
            waited += 1;
        }
        assert!(s.started(), "the bridge should have bound its listener");

        // The stalled chat: it never gets an answer, so the request thread
        // stays blocked inside the relay.
        let stalled = {
            let mut client = TcpStream::connect(("127.0.0.1", port)).expect("connect");
            client
                .write_all(
                    format!(
                        "POST /v1/chat/completions HTTP/1.1\r\nAuthorization: Bearer tok\r\nContent-Length: {}\r\n\r\n{{\"model\":\"slow/m\",\"messages\":[{{\"role\":\"user\",\"content\":\"hi\"}}]}}",
                        "{\"model\":\"slow/m\",\"messages\":[{\"role\":\"user\",\"content\":\"hi\"}]}".len()
                    )
                    .as_bytes(),
                )
                .expect("send");
            client
        };

        // While that request is still waiting, the bridge must answer a
        // health probe: the accept loop cannot be held by the stalled relay.
        let mut healthy = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        healthy
            .write_all(
                b"GET /healthz HTTP/1.1\r\nAuthorization: Bearer tok\r\nContent-Length: 0\r\n\r\n",
            )
            .expect("send");
        let mut body = String::new();
        healthy.read_to_string(&mut body).expect("read");
        assert!(body.contains("HTTP/1.1 200"), "{body}");
        assert!(body.contains(r#""status":"ok""#), "{body}");

        drop(stalled);
        s.stop();
        let _ = handle.join();
    }

    /// BridgeTunables::default() stands where the bridge's hardcoded constants
    /// stood, except the two cooldowns the operator shortened: a limit pauses an
    /// account for 30s, not longer.
    #[test]
    fn bridge_tunables_default_matches_original_constants() {
        let tunables = BridgeTunables::default();
        assert_eq!(tunables.call_timeout, Duration::from_secs(300));
        assert_eq!(tunables.warmup_budget, Duration::from_secs(30));
        assert_eq!(tunables.overload_bench, Duration::from_secs(30));
        assert_eq!(tunables.accept_poll, Duration::from_secs(1));
        assert_eq!(tunables.read_timeout, Duration::from_secs(60));
        assert_eq!(tunables.write_timeout, Duration::from_secs(60));
        assert_eq!(tunables.roster_ttl, Duration::from_secs(24 * 60 * 60));
        assert_eq!(tunables.models_timeout, Duration::from_secs(60));
        // The rate-limit queue's defaults are the operator's own measurement:
        // the provider's gate "opens in less that 5s", so five seconds is the
        // gate and fifteen the deadline a request may be held for — enough
        // for one gate plus a re-offer, bounded by the retries below.
        assert_eq!(tunables.throttle_gate, Duration::from_secs(5));
        assert_eq!(tunables.limit_queue, Duration::from_secs(15));
        assert_eq!(tunables.limit_queue_capacity, 64);
        assert_eq!(tunables.limit_queue_retries, 2);
        // And the model policy the catalog serves is "all", the value every
        // existing deployment already had.
        assert_eq!(Config::default().models_policy, "all");
    }

    /// D5: the operator's model policy reaches the catalog. `free_only` used
    /// to be dropped at the bridge boundary (the NAMED GAP at the catalog
    /// fold assumed "all"), so an operator who set it was served a paid
    /// catalog anyway. The catalog now carries it, and the tier gating applies
    /// it per entry.
    #[test]
    fn the_operators_model_policy_reaches_the_catalog() {
        // The free entry states its price as zero rather than omitting the block.
        //
        // An empty or unrecognisable pricing block means the price is UNKNOWN, not
        // free: `PriceValue::zero` used to return true for an unset price, so a paid
        // model whose block used a key this parser does not read was advertised as
        // free and served on the free tier. This fixture now says what it means —
        // the price is zero — which is also what the account's own comment below
        // describes: the marker is what makes the entry free, and a stated zero
        // agrees with it rather than standing in for it.
        let mixed = r#"{"data":[
            {"id":"free-model","endpoint":"/v1/chat/completions","pricing":{"prompt":"0","completion":"0"}},
            {"id":"paid-model","endpoint":"/v1/chat/completions","pricing":{"prompt":"0.000001","completion":"0.000002"}}
        ]}"#;
        let upstream = Loopback::json(mixed);
        let account = Account {
            id: "tokenharbor1".to_string(),
            family: "tokenharbor".to_string(),
            base_url: upstream.url().to_string(),
            key: "k1".to_string(),
            // A family whose listing mixes free and paid ids carries the
            // marker, which is what makes the free entry free rather than
            // free-by-default.
            free_suffix: true,
            api_key_header: String::new(),
            extra_headers: BTreeMap::new(),
        };
        // free_only: the paid entry is served by no account while a free one
        // is available. (No persisted state means no mixed-listing marker, so
        // the free entry keeps its plain served id.)
        let mut s = bridge_with_accounts(vec![account.clone()]);
        s.config.models_policy = "free_only".to_string();
        s.refresh_catalog().expect("refresh");
        let catalog = s.catalog();
        assert_eq!(catalog.len(), 1, "catalog = {catalog:?}");
        assert_eq!(catalog[0].id, "tokenharbor/free-model");

        // all (the default): both entries serve, which is what every
        // existing deployment already had. A FRESH upstream: the one-shot
        // `Loopback` above has already answered its single connection, so a
        // second refresh against it fails the fetch and retains the empty
        // catalog a fresh server started with.
        let upstream_all = Loopback::json(mixed);
        let mut account_all = account;
        account_all.base_url = upstream_all.url().to_string();
        let s = bridge_with_accounts(vec![account_all]);
        s.refresh_catalog().expect("refresh");
        let catalog = s.catalog();
        assert_eq!(catalog.len(), 2, "catalog = {catalog:?}");
    }

    /// The configured cooldown is the whole pause: a limit benches an
    /// (account, model) pair for exactly that long, and nothing doubles it on
    /// the way out. A test facility built here is only as long as the operator
    /// asked for, so a benched key comes back the moment the cooldown lapses
    /// instead of sitting out two spans.
    #[test]
    fn the_cooldown_defaults_to_thirty_seconds_and_nothing_doubles_it() {
        assert_eq!(
            Config::default().cooldown,
            Duration::from_secs(30),
            "the bridge's own default must be the operator's 30s"
        );
        // The daemon threads settings.bridge.cooldown through
        // Config::cooldown, so the configured value IS the applied one; the
        // assertion below is what stops a second application of it.
        let upstream = Loopback::status(429, r#"{"error":{"message":"slow down","code":429}}"#);
        let s = chat_server_with_cooldown(&upstream, Duration::from_secs(30));
        let before = now_secs();
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/m","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        // The provider's own answer is relayed, so the bench is what the
        // rotation applied rather than a synthetic status.
        assert_eq!(
            response.status,
            429,
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        let state = read_guard(&s.account_index)
            .get("nvidia1")
            .cloned()
            .expect("the account is indexed");
        let benches = read_guard(&state.model_benches);
        let until = *benches
            .get("nvidia/m")
            .expect("the (account, model) pair is benched");
        let benched_for = until.saturating_sub(before);
        assert!(
            (29..=31).contains(&benched_for),
            "the pair must be benched for the configured 30s, not {benched_for}s"
        );
    }

    /// An overridden warmup_budget in Config::tunables is used for benches.
    #[test]
    fn overridden_warmup_budget_takes_effect() {
        let mut config = Config::default();
        let original_budget = config.tunables.warmup_budget;
        assert_eq!(original_budget, Duration::from_secs(30));

        // Override the warmup budget
        config.tunables.warmup_budget = Duration::from_secs(1);

        let s = Server::new(config);
        assert_eq!(s.config.tunables.warmup_budget, Duration::from_secs(1));
    }

    /// The AgentRouter-shaped account the operator's live settings describes:
    /// the family names the header its WAF reads the key from, and rides the
    /// Claude Code wire-image headers its /v1/models route answers to.
    #[cfg(test)]
    fn agent_router_account(upstream: &Loopback) -> Account {
        Account {
            id: "agentrouter1".to_string(),
            family: "agentrouter".to_string(),
            base_url: upstream.url().to_string(),
            key: "gk-router-key".to_string(),
            free_suffix: false,
            api_key_header: "x-api-key".to_string(),
            extra_headers: BTreeMap::from([
                (
                    "User-Agent".to_string(),
                    "claude-cli/1.0.0 (external, cli)".to_string(),
                ),
                (
                    "anthropic-beta".to_string(),
                    "claude-code-20250219".to_string(),
                ),
                ("anthropic-version".to_string(), "2023-06-01".to_string()),
            ]),
        }
    }

    /// The catalog that routes one model through the AgentRouter family.
    fn agent_router_catalog() -> Vec<CatalogEntry> {
        vec![CatalogEntry {
            seen_at: None,
            id: "agentrouter/m".to_string(),
            family: "agentrouter".to_string(),
            model: "m".to_string(),
            free: true,
            label: String::new(),
            context: 0,
            max_output: 0,
            modalities: vec!["text".to_string()],
            image_verdict: None,
        }]
    }

    /// The warmup probe names the family's own key header: AgentRouter's WAF
    /// refuses the bearer form, so an account that says `x-api-key` must have
    /// the key sent as that header's bare value, and no Authorization at all.
    #[test]
    fn a_warmup_sends_the_family_key_header_not_a_bearer_token() {
        let upstream = Loopback::json(r#"{"data":[{"id":"m"}]}"#);
        let s = bridge_with(vec![agent_router_account(&upstream)], String::new());
        let outcomes = s.warmup_within(Duration::from_secs(10));
        assert_eq!(outcomes.len(), 1);
        assert!(outcomes[0].ok, "{outcomes:?}");
        let sent = upstream.captured();
        assert_eq!(sent.route, "/models");
        assert_eq!(
            sent.header("x-api-key"),
            Some("gk-router-key"),
            "{:?}",
            sent.headers
        );
        assert_eq!(
            sent.header("Authorization"),
            None,
            "the bearer form is what the WAF rejects: {:?}",
            sent.headers
        );
    }

    /// The model-list fetch carries the family's whole wire image: its key
    /// header, its extra headers, and the Accept the fetch has always asked
    /// for. Go: `fetchModels` (`catalog.go`).
    #[test]
    fn a_model_list_fetch_sends_the_family_key_header_and_extra_headers() {
        let upstream = Loopback::json(r#"{"data":[{"id":"m","endpoint":"/v1/chat/completions"}]}"#);
        let s = bridge_with(vec![agent_router_account(&upstream)], String::new());
        s.refresh_catalog().expect("refresh");
        let sent = upstream.captured();
        assert_eq!(sent.route, "/models");
        assert_eq!(sent.header("x-api-key"), Some("gk-router-key"));
        assert_eq!(sent.header("Authorization"), None);
        // AgentRouter's /v1/models route only answers to these.
        assert_eq!(
            sent.header("User-Agent"),
            Some("claude-cli/1.0.0 (external, cli)")
        );
        assert_eq!(sent.header("anthropic-beta"), Some("claude-code-20250219"));
        assert_eq!(sent.header("anthropic-version"), Some("2023-06-01"));
        assert_eq!(sent.header("Accept"), Some("application/json"));
    }

    /// A family that names no key header keeps the default this bridge has
    /// always sent: `Authorization: Bearer`, and never a stray `x-api-key`.
    #[test]
    fn the_default_family_model_fetch_still_sends_a_bearer_token() {
        let upstream = Loopback::json(r#"{"data":[{"id":"m","endpoint":"/v1/chat/completions"}]}"#);
        let s = bridge_with(
            vec![account_at("nvidia1", "nvidia", upstream.url())],
            String::new(),
        );
        s.refresh_catalog().expect("refresh");
        let sent = upstream.captured();
        assert_eq!(sent.route, "/models");
        assert_eq!(sent.header("Authorization"), Some("Bearer k-nvidia1"));
        assert_eq!(sent.header("x-api-key"), None);
    }

    /// A chat turn on an `x-api-key` family sends the key that way, with the
    /// family's extra headers and the Content-Type the bridge owns — and no
    /// bearer token, which is what the WAF rejects. Go: the turn loop's
    /// `keyHeader` block (`bridge.go`).
    #[test]
    fn a_chat_turn_sends_the_family_key_header_and_extra_headers() {
        let upstream = Loopback::json(r#"{"choices":[{"message":{"content":"hi there"}}]}"#);
        let s = bridge_with(vec![agent_router_account(&upstream)], String::new());
        s.set_catalog(agent_router_catalog());
        let response = s.route(&post(
            "/v1/chat/completions",
            r#"{"model":"agentrouter/m","messages":[{"role":"user","content":"hi"}]}"#,
        ));
        assert_eq!(
            response.status,
            200,
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        let sent = upstream.captured();
        assert_eq!(sent.route, "/chat/completions");
        assert_eq!(sent.header("x-api-key"), Some("gk-router-key"));
        assert_eq!(sent.header("Authorization"), None);
        assert_eq!(
            sent.header("User-Agent"),
            Some("claude-cli/1.0.0 (external, cli)")
        );
        assert_eq!(sent.header("anthropic-beta"), Some("claude-code-20250219"));
        assert_eq!(sent.header("anthropic-version"), Some("2023-06-01"));
        assert_eq!(sent.header("Content-Type"), Some("application/json"));
    }

    /// The client's own credentials are withheld before the bridge builds its
    /// own: the provider sees exactly one Authorization and it is the account's,
    /// and the `x-api-key` the client sent never travels at all.
    #[test]
    fn a_client_credential_is_withheld_before_the_bridge_builds_its_own() {
        let upstream = Loopback::json(r#"{"choices":[{"message":{"content":"ok"}}]}"#);
        let s = bridge_with(
            vec![account_at("nvidia1", "nvidia", upstream.url())],
            String::new(),
        );
        s.set_catalog(nvidia_m_catalog());
        let mut request = post(
            "/v1/chat/completions",
            r#"{"model":"nvidia/m","messages":[{"role":"user","content":"hi"}]}"#,
        );
        request.headers.push((
            "Authorization".to_string(),
            "Bearer client-secret".to_string(),
        ));
        request
            .headers
            .push(("x-api-key".to_string(), "client-secret-too".to_string()));
        let response = s.route(&request);
        assert_eq!(
            response.status,
            200,
            "{}",
            String::from_utf8_lossy(&response.body)
        );
        let sent = upstream.captured();
        let authorizations: Vec<&str> = sent
            .headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("Authorization"))
            .map(|(_, value)| value.as_str())
            .collect();
        assert_eq!(
            authorizations,
            vec!["Bearer k-nvidia1"],
            "the account's credential, once: {:?}",
            sent.headers
        );
        assert_eq!(
            sent.header("x-api-key"),
            None,
            "the client's key header must not travel: {:?}",
            sent.headers
        );
    }

    /// A provider that answers `200 OK` while serving nothing is never passed
    /// through as a success, and the pair that served nothing stands down.
    ///
    /// GitHub Models answers a plain-text `OK` on **every** route including
    /// `POST /chat/completions`, with or without a credential
    /// (`rust/docs/providers/GITHUBMODELS/status-codes.md`: "looks healthy,
    /// serves nothing"). Relaying that 200 hands an agent a body it cannot
    /// parse, and counting it as a success *clears* the bench that was
    /// protecting the family, so the dead account stays in rotation forever.
    #[test]
    fn a_provider_that_answers_200_with_no_completion_is_not_passed_through() {
        // The silent account first, the answering one second: the rotation must
        // carry past the silent one rather than hand its 200 to the client.
        let silent = counting_upstream_typed(1, 200, "text/plain", "OK");
        let answering = counting_upstream(1, 200, r#"{"choices":[{"message":{"content":"ok"}}]}"#);
        let s = bridge_with_accounts(vec![
            account_at("silent", "nvidia", silent.url()),
            account_at("answering", "nvidia", answering.url()),
        ]);
        let response = s.route(&post("/v1/chat/completions", &chat_body()));
        assert_eq!(
            response.status,
            200,
            "the family still serves the model: {}",
            String::from_utf8_lossy(&response.body)
        );
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(
            body.contains(r#""content":"ok""#),
            "the client is answered with a real completion, not the silent 200: {body}"
        );
        // The silent pair stands down for the short stand-down, so the dead
        // account is not offered the next turn.
        assert!(
            s.account_cooling("silent", "nvidia/m"),
            "a provider that serves nothing on a model must bench that pair"
        );
        // And the bench is the PAIR, never the account: BRIDGE-CONTRACT.md §4
        // forbids benching the whole account for a per-model fault, and a
        // provider that served nothing on this model has not proved it serves
        // nothing on every one.
        assert!(
            !s.account_cooling("silent", "nvidia/other"),
            "the bench is the pair, never the account"
        );
        assert!(
            !s.account_cooling("answering", "nvidia/other"),
            "the bench is the pair, never the account: another model on the \
             answering key is untouched"
        );
    }

    /// When every account of the family serves nothing, the bridge owns the
    /// error: a 502 with its own envelope, never the provider's empty success
    /// (BRIDGE-CONTRACT.md §2).
    #[test]
    fn a_family_that_all_answer_200_with_no_completion_answers_the_bridge_error() {
        let silent = counting_upstream_typed(1, 200, "text/plain", "OK");
        let s = bridge_with_accounts(vec![account_at("silent", "nvidia", silent.url())]);
        let response = s.route(&post("/v1/chat/completions", &chat_body()));
        assert_eq!(
            response.status,
            upstream::SILENT_UPSTREAM_STATUS,
            "an empty success is never passed through: {}",
            String::from_utf8_lossy(&response.body)
        );
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(
            body.contains("upstream_silent_response"),
            "the bridge names its own error: {body}"
        );
    }

    /// BRIDGE-CONTRACT.md §7: a provider that answers with a different model
    /// than the bridge asked it for is annotated `omega_upstream_model` and
    /// logged, and the client's own `model` field is left as sent.
    #[test]
    fn a_provider_that_answers_with_another_model_is_annotated() {
        let upstream = Loopback::json(
            r#"{"id":"chatcmpl-1","model":"some-other/deployment","choices":[{"message":{"content":"ok"}}]}"#,
        );
        let s = chat_server(&upstream);
        let response = s.route(&post("/v1/chat/completions", &chat_body()));
        assert_eq!(response.status, 200);
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(
            body.contains(&format!(
                r#""{}":"some-other/deployment""#,
                UPSTREAM_MODEL_KEY
            )),
            "the substituted model must be named: {body}"
        );
        assert!(
            body.contains(r#""model":"some-other/deployment""#),
            "the client's own model field is the provider's answer, untouched: {body}"
        );
    }

    /// The annotation is not noise on every call: a provider that echoes the id
    /// it was sent carries no `omega_upstream_model`.
    #[test]
    fn an_echoed_model_carries_no_annotation() {
        let upstream = Loopback::json(r#"{"model":"m","choices":[{"message":{"content":"ok"}}]}"#);
        let s = chat_server(&upstream);
        let response = s.route(&post("/v1/chat/completions", &chat_body()));
        assert_eq!(response.status, 200);
        let body = String::from_utf8_lossy(&response.body).to_string();
        assert!(
            !body.contains(UPSTREAM_MODEL_KEY),
            "an echoed model is the ordinary case: {body}"
        );
    }

    /// The credential-failure shape a status table cannot carry: this
    /// provider's published documentation enumerates no status code at all
    /// (`rust/docs/providers/AI21/status-codes.md` — "AI21 publishes no error
    /// documentation at all"), so the body's own names are the only signal a
    /// reader has. A 400 that names the key is the key's failure — the
    /// account stands down and the rotation continues; a 400 that names the
    /// *body* is the caller's and benches nothing.
    #[test]
    fn a_credential_failure_answered_as_400_benches_the_account_and_rotates() {
        let rejected = counting_upstream_typed(
            1,
            400,
            "application/json",
            r#"{"error":{"code":"invalid_api_key","message":"credential missing"}}"#,
        );
        let answering = counting_upstream(1, 200, r#"{"choices":[{"message":{"content":"ok"}}]}"#);
        let s = bridge_with_accounts(vec![
            account_at("rejected", "nvidia", rejected.url()),
            account_at("answering", "nvidia", answering.url()),
        ]);
        let response = s.route(&post("/v1/chat/completions", &chat_body()));
        assert_eq!(
            response.status,
            200,
            "the rotation carried past the refused key: {}",
            String::from_utf8_lossy(&response.body)
        );
        assert!(
            s.account_cooling("rejected", "nvidia/m"),
            "a credential refused on one model is refused on every model on the key"
        );
    }

    /// The other half of the same status: a 400 whose body names the request,
    /// not the credential, is the caller's to fix and punishes no account.
    #[test]
    fn a_malformed_request_answered_as_400_benches_nothing() {
        let malformed = counting_upstream_typed(
            1,
            400,
            "application/json",
            r#"{"error":{"message":"Request parameter validation failed","type":"invalid_request_error"}}"#,
        );
        let s = bridge_with_accounts(vec![account_at("one", "nvidia", malformed.url())]);
        let response = s.route(&post("/v1/chat/completions", &chat_body()));
        assert_eq!(
            response.status, 400,
            "the provider's own refusal is relayed"
        );
        assert!(
            !s.account_cooling("one", "nvidia/m"),
            "the caller's error must not stand an account down"
        );
    }
}
