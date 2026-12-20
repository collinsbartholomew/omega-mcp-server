//! The upstream transport: rotation across eligible accounts is driven from
//! `server.rs`; this module owns the one piece of HTTP machinery the bridge
//! shares with the Go code — the ureq client, the classification of upstream
//! status codes, and the Retry-After arithmetic.
//!
//! Two agents are kept: one for buffered calls, whose per-request budget the
//! caller sets from the bridge's tunables so a wedged provider cannot pin a
//! connection forever, and an untimed one for SSE streams (a stream runs
//! exactly as long as the model keeps producing tokens).

use std::io::{BufRead, Read};
use std::time::Duration;

/// Cap on a buffered upstream response the bridge relays or annotates.
const MAX_BUFFERED_BODY: u64 = 32 << 20;

/// The scope a status benches. The upstreams (NVIDIA first of all) rate-limit
/// per model, so a 429 on one model leaves the account eligible for every
/// other model and every other account eligible for that one; only a failure
/// of the key itself (auth rejected, payment required, the endpoint not
/// answering) stops the whole account. Only these statuses rotate; 4xx the
/// caller must fix (400, 413, 422) is passed through untouched.
///
/// This is the DEFAULT half of the classification: a status with no body and
/// no headers is all it can see. Anything the corpus decides by a body field
/// or a header is decided by `crate::verdict::classify`, which reads the
/// request-side observation and the family rows first (OpenRouter's transient
/// 402 is the canonical case: this table files it account-wide because the
/// discriminator lives in a body it never reads).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitScope {
    /// Not a limit at all (or a caller error): no rotation.
    None,
    /// The key itself is limited or unreachable: bench every model on it.
    Account,
    /// The model is limited or not routable on this key: bench that pair only.
    Model,
}

pub(crate) fn limit_scope(status: u16) -> LimitScope {
    match status {
        // 0 is a transport failure: the host did not answer at all, so no
        // model on the account is reachable until it does.
        0 => LimitScope::Account,
        // The key itself is rejected, out of credit, or forbidden: no model on
        // the key will answer while that holds. Decided by the auth-failure
        // classification, so a status is judged the same way whether the body
        // that carried it was JSON, plain text, or nothing a reader can parse.
        //
        // This arm also covers 402 (payment required) as its DEFAULT, and the
        // corpus falsifies reading that default as a fact:
        // OPENROUTER/status-codes.md splits the same 402 by
        // `error.metadata.limit_source` into a TRANSIENT overload
        // (`openrouter_in_flight_budget`, which "carries Retry-After") and two
        // permanent cases (`openrouter_credits`, `openrouter_key_limit`), and
        // says outright that "a 402 without the header is not a
        // wait-and-retry case". The bare table cannot read a body or a header,
        // so the split belongs to the classification layer
        // (`crate::verdict::classify`), whose rows fire before this table; a
        // family with no row keeps this account-scope default, which is the
        // right read for the families that use 402 without further information
        // (Venice answers a missing credential as an x402 challenge, the rest
        // an insufficient balance; rust/docs/providers/VENICE/status-codes.md).
        status if is_auth_failure(&[], status) => LimitScope::Account,
        // Everything below is per model. The upstreams limit per model, so a
        // model's limit must leave that account serving every other model and
        // every other account serving that one. Benching the account instead
        // was the bug that made one busy model put the whole family offline:
        // a single overloaded model answered "no eligible account" for a model
        // nobody had even asked about.
        //
        // A rate limit is per model.
        429 => LimitScope::Model,
        // The model is not routable on this key.
        404 | 410 => LimitScope::Model,
        // The model is locked by this key's quota or limit configuration
        // (Scaleway). It is not transient and it is not the caller's, so the
        // model is out of reach on this key until the configuration changes;
        // the rest of the account is unaffected, which makes it a model-scope
        // bench. Documented in rust/docs/providers/SCALEWAY/status-codes.md.
        423 => LimitScope::Model,
        // Provider trouble (a busy queue or a plain 500) is the queue depth of
        // that model's endpoint, so it benches that pair for the short
        // stand-down and nothing else. This also covers the non-standard
        // 529 that Baseten, OVH (where discoverable) and IONOS answer for an
        // overload or no serving capacity, all of which are that model's
        // queue depth.
        status if status >= 500 => LimitScope::Model,
        // Request-level statuses (408, 409, 425): the caller's to fix.
        _ => LimitScope::None,
    }
}

/// Whether a provider-side failure is the provider's own trouble rather than
/// a limit on the key: the endpoint is busy (503/502/504), broke outright
/// (500), or the platform itself is carrying too much traffic (529). Neither
/// may bench an account for the whole configured cooldown.
///
/// 529 joined the set on D-018's evidence: IONOS documents
/// `server_overloaded` as "Capacity is currently exhausted across the entire
/// service… Unlike a `429` response, a `529` response does not mean your
/// contract has exceeded its quota" — "exactly the case the bridge's short
/// overload stand-down is for"
/// (`rust/docs/providers/IONOS/status-codes.md`) — and ANTHROPIC's 529
/// (`overloaded_error`) is "the benchmarkable overload signal for this
/// provider" (`rust/docs/providers/ANTHROPIC/status-codes.md`). `limit_scope`
/// already called 529 "that model's queue depth"; the stand-down length now
/// agrees with the scope.
pub(crate) fn is_provider_trouble(status: u16) -> bool {
    matches!(status, 500 | 502 | 503 | 504 | 529)
}

/// [`limit_scope`] with the answer's body available, which is the only thing
/// that can tell two providers apart on a status the bare table cannot.
///
/// AI21 publishes no error documentation at all, and the audit recorded its
/// missing credential arriving as **400** while a wrong key arrives as 401
/// (`rust/docs/providers/AI21/`). A 400 is also every provider's malformed-body
/// answer, so the status alone cannot decide: judged on the status the bridge
/// would file AI21's rejected key as "the caller's to fix", relay it without
/// benching, and offer the same dead key the next request — the rotation stops
/// on an account whose credential is gone.
///
/// This is the generic table's body-consult and it is deliberately narrow: it
/// fires only where the bare table says `None`, because everything the table
/// already decides (a limit, an overload, an unroutable model) decides without
/// a body, and a genuinely malformed request — whose 400 body names the body,
/// not the credential — must still bench nothing.
///
/// The ROTATION does not read that narrowness into the whole of the
/// classification. `crate::verdict::classify` consults the family rows and the
/// generic rows on EVERY non-2xx before this table is reached, because the
/// corpus's discriminators (Anthropic's spend-cap `error_code` with no
/// `retry-after`, OpenRouter's `limit_source`, COARENA's `x-should-retry: false`)
/// sit on statuses this table resolves without reading a word of the body —
/// the body-gating flaw D-018 recorded.
pub(crate) fn limit_scope_with_body(status: u16, body: &[u8]) -> LimitScope {
    let by_status = limit_scope(status);
    if by_status != LimitScope::None {
        return by_status;
    }
    if is_auth_failure(body, status) {
        return LimitScope::Account;
    }
    by_status
}

/// How long an account that answered `service is busy` is stood down, unless
/// the provider asked for longer via Retry-After: a queue depth clears in
/// seconds, so it returns to rotation almost immediately.
pub(crate) fn short_stand_down(after: Duration, bench: Duration) -> Duration {
    if after > Duration::ZERO && after < bench {
        after
    } else {
        bench
    }
}

/// How long a real limit benches for: the configured cooldown, or the
/// provider's own `Retry-After` when the provider asked for longer.
///
/// The cooldown is the floor and the hint is honoured upward. A `Retry-After`
/// the corpus documents is the provider telling the bridge exactly when the
/// pair may be offered again — HMS's `daily_quota_exceeded` answers
/// `Retry-After: 30512` for a spent free grant
/// (`rust/docs/providers/HMS/status-codes.md`), and a 30-second bench against
/// an 8.5-hour window is one thousand re-offers of a request the provider has
/// already refused. The old arithmetic ignored the hint for every status that
/// is not provider trouble (`bench = cooldown`), which is the same rule-16
/// defect the preflight layer exists to close: after the first answer the
/// bridge *knows* the pair cannot be served, and re-hitting it on a timer
/// burns a call the bridge can predict will be refused.
pub(crate) fn limit_stand_down(after: Duration, cooldown: Duration) -> Duration {
    // Capped at the same ceiling a throttle is, because both come from the same
    // header. Honouring a provider's stated window upward is right — HMS answers
    // `Retry-After: 30512` and a shorter bench is a re-offer known to be refused —
    // but an unbounded one lets any answer on the upstream socket remove an account
    // from rotation for 5.8 × 10¹¹ years, with no recovery short of a restart.
    after.min(PROVIDER_STATED_WAIT_CEILING).max(cooldown)
}

/// How long a pair throttled by a rate limit stands down before the request
/// that drew the limit is offered to it again: the provider's own
/// `Retry-After` when it stated one, and the operator's measured gate
/// otherwise.
///
/// The measurement the operator gave: the provider's rate-limit gate "opens
/// in less than 5s". The 30-second bench this pair used to take — the whole
/// `cooldown`, via [`limit_stand_down`]'s floor — is six times a gate that
/// clears in seconds, and while it holds, the request the operator's agent
/// sent has already failed: a `429` relayed for a condition that would have
/// cleared before the client's next backoff. The live logs showed 585
/// pair-benches on one model in six minutes for exactly that reason.
///
/// A stated hint is the provider's own word for when the gate opens and is
/// honoured at face value, the way [`limit_stand_down`]'s rule already reads
/// HMS's `Retry-After: 30512`: a bench shorter than the window the provider
/// named is a re-offer the bridge can predict will be refused (rule 16). What
/// this function refuses to do is apply the cooldown floor to a THROTTLE: the
/// floor is a quota-window bench (a spent grant, a monthly cap), and a
/// per-model rate limit is a gate, not a window.
///
/// `gate` is the operator's bound for a provider that states nothing —
/// `BridgeTunables::throttle_gate`, 5 s by default.
pub(crate) fn throttle_gate(after: Duration, gate: Duration) -> Duration {
    if after > Duration::ZERO {
        after.min(PROVIDER_STATED_WAIT_CEILING)
    } else {
        gate
    }
}

/// The longest wait a provider's own `Retry-After` can impose.
///
/// The hint is honoured at face value, which is right for a stated window — HMS
/// answers `Retry-After: 30512` and a bench shorter than that is a re-offer the
/// bridge can predict will be refused. But nothing bounded it, and a `Retry-After`
/// is an arbitrary number in a header:
///
/// - `Retry-After: 18446744073709551615` benches that pair for 5.8 × 10¹¹ years
/// - an HTTP-date out to the year 11999 does the same
/// - `retry_after_seconds` relays the same number back to the client as its own
///
/// So anything able to answer on the upstream socket could remove an account or a
/// pair from rotation permanently, with no recovery short of a daemon restart.
///
/// Eight hours is the ceiling: longer than any quota window the corpus documents,
/// and a provider stating more than that is either wrong or adversarial. A bench
/// this long is still a real signal — it stands down — but it recovers.
const PROVIDER_STATED_WAIT_CEILING: Duration = Duration::from_secs(8 * 60 * 60);

/// Seconds to put in a Retry-After header; 0 means "no hint to send".
pub(crate) fn retry_after_seconds(d: Duration) -> u64 {
    if d.is_zero() {
        return 0;
    }
    d.as_secs() + u64::from(d.subsec_nanos() > 0)
}

/// Reads the Retry-After header (whole seconds or an HTTP-date), taking the
/// WIDEST when an answer carries more than one.
///
/// DEFECT E4b (P-66), fixed: this used to read the FIRST matching header with
/// `.find(...)`, while the contract (PROVIDER-STATUS-ARCHITECTURE.md: "the
/// last provider answer is relayed with the widest `Retry-After`") asks for
/// the widest. A first-wins read let `set_retry_after` LOWER the hint it
/// relays, and it matters more now that the hint is also what the rate-limit
/// queue waits for: a hint read too short re-offers a request into a gate the
/// provider said was still closed.
pub(crate) fn retry_after_from(headers: &[(String, String)]) -> Duration {
    let mut widest = Duration::ZERO;
    for (name, value) in headers {
        if !name.eq_ignore_ascii_case("retry-after") {
            continue;
        }
        let raw = value.trim();
        if raw.is_empty() {
            continue;
        }
        let hint = if let Ok(seconds) = raw.parse::<u64>() {
            Duration::from_secs(seconds)
        } else if let Some(at) = parse_http_date(raw) {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            if at > now {
                Duration::from_secs(at - now)
            } else {
                Duration::ZERO
            }
        } else {
            Duration::ZERO
        };
        if hint > widest {
            widest = hint;
        }
    }
    widest
}

/// Parses the IMF-fixdate form (`Sun, 06 Nov 1994 08:49:37 GMT`), the only
/// date form HTTP requires Retry-After to carry.
///
/// A date the arithmetic cannot represent reads as no hint rather than as a
/// wrapped one. A pre-1970 date is the case that matters: `days_from_civil`
/// returns a negative day count for it, and casting that `i64` `as u64`
/// multiplies it by 86,400 into a value near 2^64 — which in a debug build
/// OVERFLOWS and panics, and in a release build relays a garbage wait to the
/// client as an enormous `Retry-After`. A hostile or malformed `Retry-After`
/// date reaches this function from the wire, so both directions (before the
/// epoch, and absurdly far after it) are refused here.
pub(crate) fn parse_http_date(raw: &str) -> Option<u64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut parts = raw.split([',', ' ']).filter(|part| !part.is_empty());
    let _weekday = parts.next()?;
    let day: u64 = parts.next()?.parse().ok()?;
    let month_name = parts.next()?;
    let month = MONTHS.iter().position(|m| *m == month_name)? as u32 + 1;
    let year: i64 = parts.next()?.parse().ok()?;
    let time = parts.next()?;
    let mut hms = time.split(':');
    let hour: u64 = hms.next()?.parse().ok()?;
    let minute: u64 = hms.next()?.parse().ok()?;
    let second: u64 = hms.next()?.parse().ok()?;
    // The IMF-fixdate grammar bounds every component; a value outside it is a
    // malformed date, and a malformed date is no hint at all.
    if !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let days = days_from_civil(year, month, day as u32);
    // Ten millennia past the epoch is already an absurd Retry-After, and the
    // bound is what keeps the multiply below: a date the calendar cannot
    // express reads as no hint instead of as a wrapped one.
    if !(0..=3_652_500).contains(&days) {
        return None;
    }
    let seconds = (days as u64)
        .checked_mul(86_400)?
        .checked_add(hour * 3_600 + minute * 60 + second)?;
    Some(seconds)
}

/// Days since the epoch, Howard Hinnant's algorithm (same one the catalog
/// uses).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy as i64;
    era * 146_097 + doe - 719_468
}

/// Headers a caller may not forward upstream: the bridge's own credentials
/// are replaced with the account's, and hop-by-hop headers must not leak.
/// `accept-encoding` is withheld for a third reason (REAL-WORLD-CHAT D1):
/// the bridge's transport (ureq, gzip feature only) decodes gzip alone, so
/// a client's own coding list — browsers and Node send `gzip, deflate, br`,
/// often with `zstd` — would invite the provider to compress the answer in
/// something the bridge cannot decode, and a valid completion would arrive
/// as opaque bytes: discarded as a silent 200 and the pair benched for it.
/// Withheld, ureq advertises only the codings it decodes.
/// Compared case-insensitively against each name in place — a per-request
/// lowercased copy of every header name is allocation the caller never sees
/// the benefit of.
const WITHHELD_UPSTREAM_HEADERS: [&str; 7] = [
    "authorization",
    "x-goog-api-key",
    "x-api-key",
    "api-key",
    "host",
    "content-length",
    "accept-encoding",
];

pub(crate) fn copy_client_headers(headers: &[(String, String)]) -> Vec<(String, String)> {
    headers
        .iter()
        .filter(|(name, _)| {
            !WITHHELD_UPSTREAM_HEADERS
                .iter()
                .any(|withheld| name.eq_ignore_ascii_case(withheld))
        })
        .cloned()
        .collect()
}

/// The body of an upstream response: buffered (bounded) or a live stream.
pub(crate) enum UpstreamBody {
    Buffered(Vec<u8>),
    Stream(Box<dyn Read + Send>),
}

/// A completed upstream call. Only 2xx from the provider produces a `Stream`;
/// everything else is buffered so the bridge can inspect and re-relay it.
pub(crate) struct UpstreamResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: UpstreamBody,
}

/// Hand-written because a derived `Debug` cannot reach the body: `UpstreamBody`
/// holds `Box<dyn Read + Send>`, a trait object with no `Debug`. The stream is
/// named rather than read, so printing a response never consumes it — which
/// also keeps this safe to call on a response the walk still has to relay.
impl std::fmt::Debug for UpstreamResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpstreamResponse")
            .field("status", &self.status)
            .field("headers", &self.headers)
            .field(
                "body",
                &match &self.body {
                    UpstreamBody::Buffered(bytes) => format!("Buffered({} bytes)", bytes.len()),
                    UpstreamBody::Stream(_) => "Stream(not read)".to_string(),
                },
            )
            .finish()
    }
}

impl UpstreamResponse {
    pub(crate) fn retry_after(&self) -> Duration {
        retry_after_from(&self.headers)
    }

    pub(crate) fn is_event_stream(&self) -> bool {
        self.headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("content-type")
                && value.to_ascii_lowercase().contains("text/event-stream")
        })
    }
}

/// The two connection pools one bridge server owns.
///
/// They are per-server rather than process-global on purpose: `stop` aborts
/// both, so a reloaded bridge starts with fresh pools and a request that was
/// in flight when the daemon was told to stop cannot leak its connection into
/// the next configuration. The pool settings are the ones the two static
/// agents used to carry, unchanged.
///
/// The buffered agent's budget is not baked in: every request that goes
/// through it sets ureq's per-request `timeout_global` from
/// `BridgeTunables::call_timeout`, so an operator who shortens the budget
/// changes what the daemon does instead of what a comment claims. There is no
/// agent-level default on purpose — a request that forgot to set one would run
/// forever, and both callers (`post` and `warm_probe`) set it.
///
/// The streaming agent carries SSE streams, pooled the same way: a relay that
/// finishes its stream returns its socket here, so the next turn on a
/// kept-alive connection rides the socket the last one warmed. The pool is
/// not one shared socket — a relay whose pooled socket is checked out by a
/// stalled client gets one dialled for it, and the stalled relay's socket is
/// never anyone else's to wait for.
#[derive(Clone)]
pub(crate) struct UpstreamAgents {
    buffered: ureq::Agent,
    streaming: ureq::Agent,
}

impl UpstreamAgents {
    pub(crate) fn new() -> Self {
        let buffered_config = ureq::config::Config::builder()
            .http_status_as_error(false)
            // Ten seconds to establish the connection, matching the streaming
            // agent. This carried no connect bound at all, so the only thing
            // standing between a request and an unresponsive host was the
            // per-request global budget.
            .timeout_connect(Some(Duration::from_secs(10)))
            // Bound on the BODY, which nothing bounded before.
            //
            // `timeout_recv_response` stops at the headers, and a model that
            // sends them and then stalls is the case that hung the operator's
            // agents: the request was accepted, the headers arrived, and the
            // bridge then waited the whole five-minute `call_timeout` for a body
            // that was never coming. The agent sat waiting, and one stalled model
            // took the rest down with it.
            //
            // Ninety seconds is generous for a chunk of body and short enough that
            // one stalled account does not hold a client's turn. It bounds the wait
            // for the NEXT chunk, not the duration of a transfer, so a model
            // generating steadily at any length is unaffected.
            .timeout_recv_body(Some(BUFFERED_BODY_STALL_BOUND))
            .build();
        let streaming_config = ureq::config::Config::builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10)))
            // Overridden per request from BridgeTunables::header_timeout; the
            // builder value is only the floor a request that passes no budget
            // falls back to.
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .build();
        Self {
            buffered: ureq::Agent::new_with_config(buffered_config),
            streaming: ureq::Agent::new_with_config(streaming_config),
        }
    }

    /// Aborts every in-flight request through either pool and refuses new
    /// ones. Called by `Server::stop`; the daemon relies on it to turn a
    /// SIGTERM into a prompt return from every blocked upstream call.
    pub(crate) fn shutdown(&self) {
        self.buffered.clone().shutdown();
        self.streaming.clone().shutdown();
    }

    /// The buffered pool, for callers that manage their own per-request
    /// budget (catalog fetches, warmups).
    pub(crate) fn buffered(&self) -> ureq::Agent {
        self.buffered.clone()
    }
}

impl Default for UpstreamAgents {
    fn default() -> Self {
        Self::new()
    }
}

/// POST a JSON body upstream. `stream` lets a 2xx event-stream response
/// arrive as a live reader instead of a buffered body; anything else is
/// buffered (bounded) so the caller can relay or substitute it. `budget` is
/// the caller's `BridgeTunables::call_timeout`: it bounds a buffered call, so
/// a wedged provider cannot pin a connection forever. A stream is deliberately
/// left unbounded — it runs exactly as long as the model keeps producing
/// tokens, and the transport deadlines on the streaming agent (connect, the
/// response head) are what bound it.
/// The BUFFERED agent's bound on the next chunk of a body.
///
/// `timeout_recv_response` stops at the headers, so a model that sends them and then
/// stalls is the case that hung the operator's agents: the request was accepted, the
/// headers arrived, and the bridge then waited the whole call budget for a body that
/// was never coming.
///
/// This governs the buffered path ONLY. The streaming path carries no body bound at
/// all — see the comment on the streaming branch of `post`. A reasoning model thinks
/// before its first chunk and between them, and ninety seconds of silence while it
/// works through a long problem is normal; cutting there ends the client's turn
/// mid-answer with a transport error the operator cannot act on.
const BUFFERED_BODY_STALL_BOUND: Duration = Duration::from_secs(90);

pub(crate) fn post(
    agents: &UpstreamAgents,
    url: &str,
    body: &[u8],
    headers: &[(String, String)],
    stream: bool,
    budget: Duration,
    header_budget: Duration,
) -> Result<UpstreamResponse, String> {
    let configured = if stream {
        // The stream path took the agent's builder configuration and nothing else,
        // so BOTH budgets the caller passed were discarded on every streaming call.
        //
        // `header_budget` is the bound that matters most here: it is what stops one
        // account that accepts a connection and never answers from holding a client's
        // turn. Its own doc claimed it was "overridden per request from
        // BridgeTunables::header_timeout" and no such override existed, so an operator
        // raising it for a slow-first-token provider got no effect at all — invisible
        // because the default is also 30s, which is what the builder hard-codes.
        //
        // NO body timeout on a stream, and that is deliberate.
        //
        // One was added here — ninety seconds — to stop a stalled stream holding
        // a connection slot, and it is what turned a working stream into the
        // client's `Stream Transport Error`. A reasoning model thinks before its
        // first chunk, and the pause between chunks is not the transfer stalling:
        // ninety seconds of silence from a model working through a long problem is
        // normal, and cutting the stream there ends the client's turn mid-answer
        // with a transport error the operator cannot act on.
        //
        // The header bound above is the one that matters and it is still here: an
        // account that accepts a connection and never answers headers is cut at
        // `header_budget`. Once headers arrive the provider IS streaming, and how
        // long a model may think between chunks is the provider's business, not the
        // bridge's. The `max_connections` slot is held for the life of the stream,
        // which is what a connection slot is for.
        agents
            .streaming
            .post(url)
            .config()
            .timeout_recv_response(Some(header_budget.min(budget)))
    } else {
        agents
            .buffered
            .post(url)
            .config()
            // The operator's budget bounds the whole request. The header bound
            // bounds what ONE attempt may cost before the bridge is free to try
            // another account, and without it a single hung account consumed the
            // entire five-minute budget while the client waited.
            .timeout_recv_response(Some(header_budget.min(budget)))
            .timeout_global(Some(budget))
    };
    let mut request = configured.build();
    for (name, value) in headers {
        request = request.header(name.as_str(), value.as_str());
    }
    let result = request.send(body);
    let response = result.map_err(|err| err.to_string())?;
    let status = response.status().as_u16();
    let headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_str().unwrap_or("").to_string()))
        .collect();
    let mut upstream = UpstreamResponse {
        status,
        headers,
        body: UpstreamBody::Buffered(Vec::new()),
    };
    if stream && (200..300).contains(&status) && upstream.is_event_stream() {
        upstream.body = UpstreamBody::Stream(Box::new(response.into_body().into_reader()));
        return Ok(upstream);
    }
    let body = response
        .into_body()
        .into_with_config()
        .limit(MAX_BUFFERED_BODY);
    let bytes = body.read_to_vec().map_err(|err| err.to_string())?;
    upstream.body = UpstreamBody::Buffered(bytes);
    Ok(upstream)
}

/// GET `url` with the given headers; a 200 answer's body is read (bounded)
/// and returned, any other status is an error. `timeout` bounds the whole
/// call, mirroring the models timeout the daemon passes to the Go bridge's
/// `RefreshCatalog` for every account it fetches.
pub(crate) fn get(
    agent: &ureq::Agent,
    url: &str,
    headers: &[(String, String)],
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let mut request = agent
        .get(url)
        .config()
        .timeout_global(Some(timeout))
        .build();
    for (name, value) in headers {
        request = request.header(name.as_str(), value.as_str());
    }
    let response = request.call().map_err(|err| err.to_string())?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("model list HTTP {status}"));
    }
    let body = response
        .into_body()
        .into_with_config()
        .limit(MAX_BUFFERED_BODY);
    let bytes = body.read_to_vec().map_err(|err| err.to_string())?;
    Ok(bytes)
}

/// The connection-first request a warmup makes: a cheap GET through the same
/// pooled agent every real turn uses, bounded by the caller's budget instead of
/// the agent's default. The body is read to the end, which is what returns the
/// connection to the agent's pool, so the warmup's connection is the one the
/// real turn then uses. Any complete answer (200 or the provider's own refusal)
/// proves the account is reachable; a transport failure or a budget overrun is
/// the error a caller reports. BRIDGE-CONTRACT.md §9.
pub(crate) fn warm_probe(
    agent: &ureq::Agent,
    url: &str,
    headers: &[(String, String)],
    budget: Duration,
) -> Result<u16, String> {
    let mut request = agent.get(url).config().timeout_global(Some(budget)).build();
    for (name, value) in headers {
        request = request.header(name.as_str(), value.as_str());
    }
    let response = request.call().map_err(|err| err.to_string())?;
    let status = response.status().as_u16();
    // Drain the body so the pooled connection is reusable rather than closed.
    // A body that cannot be drained in full does not fail the warmup: the
    // provider answered, which is all a warmup needs to know.
    let body = response
        .into_body()
        .into_with_config()
        .limit(MAX_BUFFERED_BODY);
    drop(body.read_to_vec());
    Ok(status)
}

/// Make sure a relayed provider answer says something. A provider that fails
/// with no body relays as the bridge's own envelope instead of a bare status
/// the caller cannot attribute.
pub(crate) fn relayable_body(status: u16, body: Vec<u8>) -> (Vec<u8>, bool) {
    if body.iter().any(|b| !b.is_ascii_whitespace()) {
        return (body, false);
    }
    let envelope = format!(
        r#"{{"error":{{"message":"omega bridge: upstream returned HTTP {status} with an empty body","type":"server_error","code":"upstream_empty_response"}}}}"#
    );
    (envelope.into_bytes(), true)
}

/// The status the bridge answers with when an upstream claimed success and
/// served nothing: the provider answered, so this is not a transport failure,
/// and the answer it gave is not one the bridge can hand on.
pub(crate) const SILENT_UPSTREAM_STATUS: u16 = 502;

/// Whether a buffered 2xx upstream answer carries something the bridge can
/// hand on, or is a provider answering `200 OK` while serving nothing.
///
/// The status is not the only signal a provider gives. GitHub Models answers a
/// plain-text `OK` on **every** route including `POST /chat/completions`, with
/// or without a credential — a liveness answer wearing a success status — and
/// a bridge that relays it passes an agent a `200` with a body it cannot parse
/// and keeps the dead account in rotation forever, because a success clears
/// the bench that was protecting the family. BRIDGE-CONTRACT.md §2: the bridge
/// owns the error; it does not pass an empty success through.
///
/// The test is deliberately narrow — non-empty, and either a JSON object or a
/// server-sent-event frame — because the line it draws is the one the contract
/// draws. A body that is neither is not an answer in any shape this bridge
/// reads, and neither is no body.
///
/// The event-stream arm is not decoration: `post` buffers a provider's stream
/// when the client did not ask for one (`stream` is the *client's* flag), so a
/// buffered `data: …` body is a real answer the bridge relays, not a provider
/// serving nothing. A JSON object that happens to carry no `choices` is the
/// provider's own answer about a model it serves, and the surfaces translate it
/// into their own envelope rather than having the bridge invent a failure the
/// provider did not report (`a_chat_answer_without_a_choice_still_answers_the_envelope`).
pub(crate) fn carries_completion(body: &[u8]) -> bool {
    if !body.iter().any(|byte| !byte.is_ascii_whitespace()) {
        return false;
    }
    if matches!(
        crate::catalog::parse_json_value(body),
        Some(crate::catalog::JsonValue::Object(_))
    ) {
        return true;
    }
    // An SSE body: the first field the spec allows is `data`, `event` or `id`.
    // Compared on the body's first bytes, so leading whitespace (which the
    // check above has already excluded) cannot hide the frame.
    ["data:", "event:", "id:"].iter().any(|field| {
        body.len() >= field.len() && body[..field.len()].eq_ignore_ascii_case(field.as_bytes())
    })
}

/// The bridge's own answer for an upstream that claimed success and served
/// nothing: the envelope, not the provider's bytes.
pub(crate) fn silent_upstream_envelope(status: u16) -> Vec<u8> {
    format!(
        r#"{{"error":{{"message":"omega bridge: upstream returned HTTP {status} with no completion in the body","type":"server_error","code":"upstream_silent_response"}}}}"#
    )
    .into_bytes()
}

/// A random id fragment for synthetic response ids.
pub(crate) fn random_token() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{:024x}", nanos ^ ((std::process::id() as u128) << 64))
}

/// A line reader for server-sent events: yields the payload of each `data:`
/// line, ignoring everything else, with `Ok(None)` at end of stream.
/// "[DONE]" is passed through verbatim for the caller to interpret.
///
/// Every line is read under [`SSE_LINE_CAP`]: a provider (or anything that
/// can answer on the upstream socket) that sends one unterminated line must
/// not be able to grow the daemon's memory until it dies.
pub(crate) struct SseLines<R: Read> {
    reader: std::io::BufReader<R>,
}

/// The largest single upstream SSE line the bridge reads: 1 MiB. A streamed
/// token is a few kilobytes at most and even a whole tool-call argument never
/// approaches this, so a longer line is a denial-of-service attempt rather
/// than an answer the bridge relays.
pub(crate) const SSE_LINE_CAP: u64 = 1 << 20;

impl<R: Read> SseLines<R> {
    pub(crate) fn new(reader: R) -> Self {
        Self {
            reader: std::io::BufReader::new(reader),
        }
    }

    pub(crate) fn next_data(&mut self) -> std::io::Result<Option<String>> {
        loop {
            let mut line = String::new();
            // The cap bounds the read, not the answer: `take` stops the reader
            // at SSE_LINE_CAP bytes however many the peer keeps sending.
            let read = self
                .reader
                .by_ref()
                .take(SSE_LINE_CAP)
                .read_line(&mut line)?;
            if read == 0 {
                return Ok(None);
            }
            // A line that reaches the cap without its newline is a frame the
            // bridge refuses to buffer. It is answered as an error rather than
            // truncated: silently cutting an upstream line would hide a real
            // answer behind a half one, and the memory the daemon spent reading
            // it must never be unbounded (AGENTS.md rule 37).
            if read as u64 == SSE_LINE_CAP && !line.ends_with('\n') {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!(
                        "omega bridge: an upstream SSE line exceeds the {} byte cap",
                        SSE_LINE_CAP
                    ),
                ));
            }
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if let Some(payload) = trimmed.strip_prefix("data:") {
                return Ok(Some(payload.trim().to_string()));
            }
        }
    }
}

/// The provider's own error message, out of an error body: the message from
/// whichever envelope carried it when the body parses as an object, or the raw
/// text otherwise. Exposed to the classification layer (crate-internal), which
/// matches a family row on the words a provider used.
pub(crate) fn error_message_of(value: &crate::catalog::JsonValue) -> Option<String> {
    let nested = value.get("error").and_then(|error| {
        error
            .get("message")
            .or_else(|| error.get("detail"))
            .and_then(|field| field.as_string())
    });
    nested
        .or_else(|| {
            value
                .get("message")
                .or_else(|| value.get("detail"))
                .and_then(|field| field.as_string())
        })
        .map(|message| message.trim().to_string())
        .filter(|message| !message.is_empty())
}

/// The provider's own error code, or its error type when it has no code, as
/// one lowercase string. Both are read from either envelope (`error.code` and
/// a top-level `code`), because ZenMux discriminates failures with `type`
/// while its `code` is the HTTP status as a *string*, and Qianfan's gateway
/// envelope has no `error` object to read a nested code out of.
///
/// A numeric code and a string one are the same code to a reader: W&B's 401
/// probe answers `"code":"invalid_api_key"` while its published 403 example
/// answers `"code":403`, and a reader typed to one shape misparses the other.
/// The number is rendered the way the provider writes it — `403`, not
/// `403.0` — so it matches the string form of the same code.
///
/// Exposed to the classification layer (crate-internal), which reads the
/// documented discriminators out of the paths the corpus names.
pub(crate) fn error_label(body: &[u8], key: &str) -> Option<String> {
    let value = crate::catalog::parse_json_value(body)?;
    let field = value
        .get("error")
        .and_then(|error| error.get(key))
        .or_else(|| value.get(key))?;
    match field {
        crate::catalog::JsonValue::String(text) => Some(text.trim().to_ascii_lowercase()),
        crate::catalog::JsonValue::Number(number) => Some(number_as_written(*number)),
        _ => None,
    }
}

/// A JSON number as the provider wrote it: whole numbers without a `.0` tail,
/// so `403` and `"403"` are the same label.
fn number_as_written(number: f64) -> String {
    if number.is_finite() && number.fract() == 0.0 {
        format!("{}", number as i64)
    } else {
        format!("{number}")
    }
}

/// The provider's own error code, read out of every path the corpus names for
/// it, as one lowercase string — or its error `type` when a code is absent.
///
/// The paths are the documented discriminators, not a guess: Anthropic's
/// spend cap nests its code under `error.details.error_code`
/// (`rust/docs/providers/ANTHROPIC/status-codes.md`: "the one 429 that is not
/// overload"), OpenRouter's 402 split lives at
/// `error.metadata.limit_source`, Helicone's gateway envelope and ZenMux's
/// both write the code as `error.code` (or a top-level `code`, which is
/// Qianfan's second envelope). A reader keyed to one path silently drops the
/// rest, which is how a documented hard block came to be classified as a rate
/// limit.
///
/// OpenRouter's typed error codes join the same chain
/// (`rust/docs/providers/OPENROUTER/status-codes.md`: the canonical
/// `error_type` is "carried in `error.metadata.error_type` (or
/// `error.error_type` / top-level `error_type` on the other two skins)" and
/// is "stable across all three API skins even when the native protocol code
/// is lossy") — the metadata and nested forms are read BEFORE a plain
/// `code`, because the native code on those skins can be lossy, and the
/// top-level form joins `code` as the last-resort envelope.
pub(crate) fn error_code_of(body: &[u8]) -> Option<String> {
    error_codes_of(body).into_iter().next()
}

/// Every error code the body carries, in the documented reading order.
///
/// `error_code_of` collapsed the paths with `or_else`, so only the FIRST present
/// one was ever read — and a body carrying both `error.metadata.limit_source` and
/// `error.code` exposed only the metadata value, so a row keyed on `error.code`
/// could not fire against it. That is the "a reader keyed to one path silently
/// drops the rest" failure the function's own doc warns about, reintroduced one
/// level up.
///
/// A provider is free to carry several: the type and the code, the limit source
/// and the error code. `matches` now tests the rule's code against all of them
/// rather than against whichever happened to come first.
pub(crate) fn error_codes_of(body: &[u8]) -> Vec<String> {
    let Some(value) = crate::catalog::parse_json_value(body) else {
        return Vec::new();
    };
    let mut fields = Vec::new();
    if let Some(error) = value.get("error") {
        if let Some(details) = error.get("details").and_then(|d| d.get("error_code")) {
            fields.push(details);
        }
        if let Some(metadata) = error.get("metadata") {
            if let Some(source) = metadata.get("limit_source") {
                fields.push(source);
            }
            if let Some(kind) = metadata.get("error_type") {
                fields.push(kind);
            }
        }
        for key in ["error_code", "error_type", "code", "type"] {
            if let Some(field) = error.get(key) {
                fields.push(field);
            }
        }
    }
    for key in ["code", "error_type"] {
        if let Some(field) = value.get(key) {
            fields.push(field);
        }
    }
    fields
        .into_iter()
        .filter_map(|field| match field {
            crate::catalog::JsonValue::String(text) => Some(text.trim().to_ascii_lowercase()),
            crate::catalog::JsonValue::Number(number) => Some(number_as_written(*number)),
            _ => None,
        })
        .collect()
}

/// Whether an upstream failure is the credential itself being refused — the
/// auth-failure classification, which decides that no model on the key will
/// answer while it holds.
///
/// The status is the primary signal and it is the one that must survive a body
/// the reader cannot parse: Helicone's unauthenticated 401 is plain text with
/// nothing in it to read, and it is a credential refusal all the same. The
/// 401..=403 range also covers the credential statuses that are not a 401 —
/// ZenMux answers a missing credential with `403 access_denied` and no 401
/// anywhere, and Venice answers a missing credential with a 402 challenge.
///
/// The body is consulted only for a failure the status cannot classify, which
/// is the case Portkey's Error Library and ARK's Managed-Agent streams create:
/// both carry failures with no HTTP status at all, so the failure's own name is
/// the only signal left.
///
/// What this must *not* read as a credential failure is a rate limit that
/// arrives before the auth answer does: Qianfan's `GET /models` answers 429
/// before auth, and a probe that treated that as a bad key would bench an
/// account whose key is fine. A limit names itself a limit (`OverRateLimit`,
/// `rate_limit_exceeded`), so it never matches the names below.
pub(crate) fn is_auth_failure(body: &[u8], status: u16) -> bool {
    if (401..=403).contains(&status) {
        return true;
    }
    ["code", "type"]
        .into_iter()
        .filter_map(|key| error_label(body, key))
        .any(|label| is_auth_label(&label))
}

/// Whether a provider's own name for a failure says the credential was
/// refused: the vocabulary the documented shapes use (`invalid_api_key`,
/// `invalid_iam_token`, `access_denied`, `AuthenticationError`), or the
/// credential status written as the code itself — Helicone's documented
/// envelope and ZenMux's both put the HTTP status in `code`, and W&B's
/// published example writes it as a number.
fn is_auth_label(label: &str) -> bool {
    label.contains("invalid_api_key")
        || label.contains("invalid_iam_token")
        || label.contains("authentication")
        || label.contains("unauthorized")
        || label.contains("access_denied")
        || label.contains("api_key")
        || label.contains("apikey")
        // A numeric code that is one of the credential statuses: the same
        // status rule the bench uses, read out of the body for a failure that
        // carries no status of its own.
        || matches!(label.parse::<u16>(), Ok(401..=403))
}

/// Extracts a provider error message out of an error body: the message from
/// whichever envelope carried it when the body parses as an object, the raw
/// text otherwise, or `upstream HTTP <status>` for a body that is empty or
/// carries nothing readable at all.
///
/// A plain-text body classifies by its status and keeps its text: Helicone's
/// unauthenticated 401 answers `text/plain` with `Invalid Helicone API key
/// (hshed)`, and that sentence is the answer a caller is given. A body that is
/// not JSON, or not an object at all (`[]`, a bare string, a number), is
/// relayed as the text it carried rather than dropped, so an unparseable
/// provider error still reaches the client with the provider's own words.
pub(crate) fn upstream_error_message(body: &[u8], status: u16) -> String {
    let text = String::from_utf8_lossy(body).trim().to_string();
    if let Some(value) = crate::catalog::parse_json_value(body)
        && let Some(message) = error_message_of(&value)
    {
        return message;
    }
    if text.is_empty() {
        format!("upstream HTTP {status}")
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::CatalogEntry;
    use crate::http;
    use crate::server::{Account, Config, Server};
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    /// A loopback that answers every request it reads with the same response and
    /// records how many TCP connections it ever accepted: the acceptance count
    /// is what proves a connection was pooled rather than reopened.
    struct Counting {
        url: String,
        accepts: Arc<AtomicUsize>,
    }

    fn counting(status: u16, content_type: &'static str, body: &'static str) -> Counting {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let accepts = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&accepts);
        std::thread::spawn(move || {
            while let Ok((mut stream, _)) = listener.accept() {
                counter.fetch_add(1, Ordering::SeqCst);
                // Each accepted connection stays open and serves every request
                // that arrives on it: a connection the server closes after its
                // first answer can never be pooled, and the pool is what this
                // helper exists to observe.
                loop {
                    if http::read_request(&mut stream).is_err() {
                        break;
                    }
                    let head = format!(
                        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
                        status,
                        http::reason_phrase(status),
                        content_type,
                        body.len()
                    );
                    if stream.write_all(head.as_bytes()).is_err()
                        || stream.write_all(body.as_bytes()).is_err()
                        || stream.flush().is_err()
                    {
                        break;
                    }
                }
            }
        });
        Counting {
            url: format!("http://{address}"),
            accepts,
        }
    }

    /// The transport is real, and TLS is engaged rather than bypassed: a peer
    /// that answers in cleartext cannot complete a TLS handshake, so the call
    /// must fail instead of relaying a 200 the provider never sent over TLS.
    #[test]
    fn an_https_url_is_attempted_over_tls_not_in_the_clear() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                // A cleartext HTTP answer, the moment the connection opens.
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 4\r\n\r\n{}",
                );
                let _ = stream.flush();
            }
        });
        let agents = UpstreamAgents::new();
        let result = post(
            &agents,
            &format!("https://{address}/chat/completions"),
            b"{}",
            &[],
            false,
            // The caller's budget, the value a daemon passes from
            // BridgeTunables::call_timeout.
            Duration::from_secs(30),
            // And the per-attempt header bound from BridgeTunables::header_timeout.
            Duration::from_secs(30),
        );
        assert!(
            result.is_err(),
            "a cleartext answer must not pass as a TLS relay"
        );
    }

    /// A warmup is bounded: an account that accepts the connection and never
    /// answers costs the budget and nothing more, because the bridge's wait for
    /// it must never be unbounded (BRIDGE-CONTRACT.md §9).
    #[test]
    fn a_warm_probe_is_bounded_by_its_budget() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        std::thread::spawn(move || {
            if let Ok((mut socket, _)) = listener.accept() {
                let mut buf = [0u8; 512];
                let _ = std::io::Read::read(&mut socket, &mut buf);
                std::thread::sleep(Duration::from_secs(30));
            }
        });
        let agents = UpstreamAgents::new();
        let started = Instant::now();
        let result = warm_probe(
            &agents.buffered(),
            &format!("http://{address}/models"),
            &[],
            Duration::from_millis(400),
        );
        assert!(result.is_err(), "an unanswered account must not read as ok");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the probe must be cut off at its budget, took {:?}",
            started.elapsed()
        );
    }

    /// Connection-first, then reuse: the warmup drains the answer, which is
    /// what returns the connection to the agent's pool, so the real turn uses
    /// the connection the warmup paid for instead of paying for another.
    #[test]
    fn a_warm_probe_pools_the_connection_it_warms() {
        let loopback = counting(200, "application/json", r#"{"data":[]}"#);
        let url = format!("{}/models", loopback.url);
        let agents = UpstreamAgents::new();
        for _ in 0..2 {
            let status = warm_probe(&agents.buffered(), &url, &[], Duration::from_secs(10))
                .expect("the probe should reach the loopback");
            assert_eq!(status, 200);
        }
        assert_eq!(
            loopback.accepts.load(Ordering::SeqCst),
            1,
            "the second probe must reuse the pooled connection, not open another"
        );
    }

    /// A provider's own status decides what the bench scopes to: the key
    /// failing takes the account, a per-model limit takes only the pair, and a
    /// caller error benches nothing (BRIDGE-CONTRACT.md §4).
    #[test]
    fn a_limit_status_scopes_the_bench_and_a_caller_error_benches_nothing() {
        for status in [0u16, 401, 403] {
            assert_eq!(
                limit_scope(status),
                LimitScope::Account,
                "{status} is the key itself failing"
            );
        }
        for status in [429u16, 404, 410, 500, 502, 503, 504] {
            assert_eq!(
                limit_scope(status),
                LimitScope::Model,
                "{status} is that model, not the account"
            );
        }
        for status in [400u16, 408, 409, 413, 416, 422] {
            assert_eq!(
                limit_scope(status),
                LimitScope::None,
                "{status} is the caller's"
            );
        }
        // Statuses the provider docs proved exist and that mean something
        // specific, each cited in rust/docs/providers/.
        //
        // 402 is payment required, and ACCOUNT scope is the bare table's
        // DEFAULT: no header and no body is all this table can see, and the
        // families that use the status without further information mean
        // something the account cannot get past (Venice answers a missing
        // credential as an x402 challenge, the rest an insufficient balance —
        // rust/docs/providers/VENICE/status-codes.md).
        //
        // It is only the default. OPENROUTER/status-codes.md splits the same
        // 402 by `error.metadata.limit_source` into a TRANSIENT overload
        // (`openrouter_in_flight_budget`, "carries Retry-After") and two
        // permanent cases, and says outright that "a 402 without the header is
        // not a wait-and-retry case". The discriminator is a body field on a
        // path this table cannot read, so the split belongs to the
        // classification layer (`crate::verdict::classify`), whose OpenRouter
        // rows are asserted in scenario_tests
        // (`openrouters_in_flight_budget_402_benches_the_pair_and_honours_retry_after`).
        // A family with no row keeps this account-scope default.
        assert_eq!(limit_scope(402), LimitScope::Account, "payment required");
        // 423 is Scaleway's model-locked-by-quota-config: not transient, not
        // the caller's, and specific to that model.
        assert_eq!(
            limit_scope(423),
            LimitScope::Model,
            "model locked by config"
        );
        // 529 is the non-standard overload three providers answer (Baseten,
        // OVH where discoverable, IONOS), all of which are that model's queue
        // depth and so already land in the `>= 500` arm. Asserted so a later
        // reordering cannot silently drop them.
        for status in [529u16, 599, 503] {
            assert_eq!(
                limit_scope(status),
                LimitScope::Model,
                "{status} is that model's queue depth"
            );
        }
    }

    /// Retry-After arrives either as whole seconds or as an HTTP-date; both
    /// forms decide how long an account stands down.
    #[test]
    fn retry_after_accepts_seconds_and_an_http_date() {
        assert_eq!(
            retry_after_from(&[("Retry-After".to_string(), "45".to_string())]),
            Duration::from_secs(45)
        );
        // The date form the HTTP spec requires, parsed through the same civil
        // calendar the bench messages render with.
        assert_eq!(
            parse_http_date("Sun, 06 Nov 1994 08:49:37 GMT"),
            Some(784_111_777)
        );
        assert_eq!(
            parse_http_date("Thu, 01 Jan 2026 00:00:00 GMT"),
            Some(1_767_225_600)
        );
        // A date ahead of now is a live hint, measured against the clock: the
        // distance to it is exactly the converter's distance to that instant.
        // A date ahead of now is a live hint, measured against the clock: what is
        // left is the distance to that instant from this moment on.
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_secs())
            .unwrap_or_default();
        let expected = (days_from_civil(2100, 1, 1) as u64) * 86_400 - now;
        let ahead = retry_after_from(&[(
            "retry-after".to_string(),
            "Fri, 01 Jan 2100 00:00:00 GMT".to_string(),
        )]);
        assert!(
            ahead.as_secs() + 5 >= expected && ahead.as_secs() <= expected,
            "a future HTTP-date should read as the time left to it, got {ahead:?} of {expected}"
        );
        assert_eq!(
            retry_after_from(&[(
                "Retry-After".to_string(),
                "Wed, 21 Oct 2015 07:28:00 GMT".to_string(),
            )]),
            Duration::ZERO,
            "a date in the past is no hint at all"
        );
        assert_eq!(
            retry_after_from(&[("Retry-After".to_string(), String::new())]),
            Duration::ZERO
        );
    }

    /// A throttle's bench is the GATE, not the cooldown: the operator's
    /// measurement is that the provider's rate-limit gate opens in under five
    /// seconds, so a 30-second stand-down parks a pair six times longer than
    /// the condition lasts — and the request that drew the limit fails in the
    /// meantime. A provider that states the wait has its answer honoured at
    /// face value, exactly the way `limit_stand_down` honours HMS's
    /// `Retry-After: 30512`.
    #[test]
    fn a_throttle_stands_down_for_the_gate_and_honours_a_stated_wait() {
        let gate = Duration::from_secs(5);
        // No hint: the operator's measured gate, never the cooldown floor.
        assert_eq!(
            throttle_gate(Duration::ZERO, gate),
            gate,
            "a provider that states no wait gets the measured gate, not the cooldown"
        );
        // A stated hint is the provider's own word for when the gate opens.
        assert_eq!(
            throttle_gate(Duration::from_secs(12), gate),
            Duration::from_secs(12),
            "a stated Retry-After is honoured at face value"
        );
        // A stated hint SHORTER than the gate is still the provider's word:
        // re-offering earlier than the provider asked is a call the bridge can
        // predict will be refused (rule 16).
        assert_eq!(
            throttle_gate(Duration::from_secs(2), gate),
            Duration::from_secs(2)
        );
        // The contrast with a real limit's arithmetic is the whole point: a
        // quota window floors at the cooldown, a throttle does not.
        assert_eq!(
            limit_stand_down(Duration::ZERO, Duration::from_secs(30)),
            Duration::from_secs(30),
            "a quota window keeps the cooldown floor"
        );
        // The contrast, correctly: the quota window above floors UP to a 30s
        // stand-down, but a throttle passed no stated hint benches for the
        // operator's measured `gate` (5s here) — NOT raised to that cooldown
        // floor. `gate` is the function's own second argument (the operator's
        // `BridgeTunables::throttle_gate`), so a no-hint throttle hands it back
        // exactly; the 30s a quota window takes never reaches a throttle.
        assert_eq!(
            throttle_gate(Duration::ZERO, gate),
            gate,
            "a throttle benches for the gate, which is what the queue waits for"
        );
    }

    /// DEFECT E4b (P-66), fixed: the widest hint wins when an answer carries
    /// more than one `Retry-After`. The contract (PROVIDER-STATUS-ARCHITECTURE.md)
    /// relays the WIDEST hint, and the rate-limit queue now waits for the hint
    /// too, so a first-wins read would both lower the relayed header and
    /// re-offer into a gate the provider said was still closed.
    #[test]
    fn the_widest_retry_after_wins_when_an_answer_carries_several() {
        let two_hints = vec![
            ("Retry-After".to_string(), "10".to_string()),
            ("Retry-After".to_string(), "60".to_string()),
        ];
        assert_eq!(retry_after_from(&two_hints), Duration::from_secs(60));
        // Position no longer decides: the reversed order reads the same.
        let reversed = vec![
            ("Retry-After".to_string(), "60".to_string()),
            ("Retry-After".to_string(), "10".to_string()),
        ];
        assert_eq!(retry_after_from(&reversed), Duration::from_secs(60));
        // A single hint is unaffected.
        assert_eq!(
            retry_after_from(&[("Retry-After".to_string(), "45".to_string())]),
            Duration::from_secs(45)
        );
        // An unparseable hint beside a good one does not win and does not
        // erase the good one: it reads as no hint.
        let mixed = vec![
            ("retry-after".to_string(), "soon".to_string()),
            ("Retry-After".to_string(), "7".to_string()),
        ];
        assert_eq!(retry_after_from(&mixed), Duration::from_secs(7));
    }

    /// An upstream answer with an empty body is never passed through as a
    /// success the client cannot attribute: the bridge owns the error.
    #[test]
    fn an_empty_upstream_body_becomes_the_bridge_envelope() {
        let (body, substituted) = relayable_body(503, Vec::new());
        assert!(substituted);
        let text = String::from_utf8_lossy(&body).to_string();
        assert!(text.contains("upstream returned HTTP 503"), "{text}");
        assert!(text.contains("upstream_empty_response"), "{text}");
        // A real body survives untouched, whatever it says.
        let (body, substituted) = relayable_body(429, br#"{"error":"busy"}"#.to_vec());
        assert!(!substituted);
        assert_eq!(body, br#"{"error":"busy"}"#.to_vec());
    }

    /// One provider error body as its documentation captured it: the verbatim
    /// bytes, the status that carried it, the message the relay must answer
    /// with, the failure's own name for itself, and whether it is a credential
    /// refusal.
    struct ErrorShape {
        body: &'static str,
        status: u16,
        message: &'static str,
        label: &'static str,
        auth: bool,
    }

    fn error_shape(
        body: &'static str,
        status: u16,
        message: &'static str,
        label: &'static str,
        auth: bool,
    ) -> ErrorShape {
        ErrorShape {
            body,
            status,
            message,
            label,
            auth,
        }
    }

    /// The names a body gives the failure: its code and its type, whichever
    /// envelope carried them.
    fn labels(body: &str) -> Vec<String> {
        ["code", "type"]
            .into_iter()
            .filter_map(|key| error_label(body.as_bytes(), key))
            .collect()
    }

    /// The error-body shapes the documentation wave established, one row per
    /// shape, each read from the verbatim body the docs captured. A reader
    /// keyed to one envelope silently drops the rest, and each of these is a
    /// failure a caller must be able to see.
    #[test]
    fn every_documented_provider_error_shape_is_read_and_classified() {
        let shapes = [
            // Helicone's unauthenticated 401 is PLAIN TEXT (text/plain), not
            // JSON: the probe body verbatim, with no envelope to read at all.
            error_shape(
                "Invalid Helicone API key (hshed)",
                401,
                "Invalid Helicone API key (hshed)",
                "",
                true,
            ),
            // The same provider, a bogus key sent rather than none at all.
            error_shape(
                "Invalid Helicone API key",
                401,
                "Invalid Helicone API key",
                "",
                true,
            ),
            // Helicone's documented gateway-level envelope, where a BYOK
            // provider key failed.
            error_shape(
                r#"{"error":{"message":"Authentication failed","type":"invalid_api_key","code":401}}"#,
                401,
                "Authentication failed",
                "401",
                true,
            ),
            // W&B's 401 probe: `code` is a STRING.
            error_shape(
                r#"{"error":{"code":"invalid_api_key","message":"Missing bearer authentication in header","type":"invalid_request_error"}}"#,
                401,
                "Missing bearer authentication in header",
                "invalid_api_key",
                true,
            ),
            // W&B's published 403 example: the same field as a NUMBER.
            error_shape(
                r#"{"error":{"code":403,"message":"Country, region, or territory not supported"}}"#,
                403,
                "Country, region, or territory not supported",
                "403",
                true,
            ),
            // ZenMux answers a MISSING credential with `403 access_denied`
            // and no 401 anywhere: the probe body verbatim, request id and all.
            error_shape(
                r#"{"error":{"code":"403","type":"access_denied","message":"You have no permission to access this resource (request_id: a3cdfb1eb7c843b0b0ea2b6df0bc8972)"}}"#,
                403,
                "You have no permission to access this resource (request_id: a3cdfb1eb7c843b0b0ea2b6df0bc8972)",
                "access_denied",
                true,
            ),
            // Portkey's inference envelope: the words twice, the code once.
            error_shape(
                r#"{"status":"failure","message":"Portkey Error: Invalid API Key. Error Code: 03","error":{"message":"Portkey Error: Invalid API Key. Error Code: 03","code":"03"}}"#,
                401,
                "Portkey Error: Invalid API Key. Error Code: 03",
                "03",
                true,
            ),
            // Portkey's Error Library: an upstream provider failure that
            // carries NO HTTP status at all, so the status-only table cannot
            // classify it and the failure's own name has to.
            error_shape(
                r#"{"error":{"type":"authentication_error","message":"Incorrect API key provided. You can find your API key at https://platform.openai.com/account/api-keys.","code":"10505"}}"#,
                0,
                "Incorrect API key provided. You can find your API key at https://platform.openai.com/account/api-keys.",
                "authentication_error",
                true,
            ),
            // Qianfan's documented envelope, as the live 401 probe returned it.
            error_shape(
                r#"{"error":{"code":"invalid_iam_token","message":"invalid_iam_token","type":"invalid_request_error"},"id":"as-eh62cgwdxi"}"#,
                401,
                "invalid_iam_token",
                "invalid_iam_token",
                true,
            ),
            // Qianfan's SECOND, gateway-level envelope: no `error` object at
            // all, and the 429 that arrives before auth does.
            error_shape(
                r#"{"message":"Over rate limit.","code":"OverRateLimit","requestId":"5ca9dfa9-8d9a-4c21-b789-a31be82c7e2e"}"#,
                429,
                "Over rate limit.",
                "overratelimit",
                false,
            ),
            // ARK's envelope: the words, a `param`, and the request id inline.
            error_shape(
                r#"{"error":{"code":"AuthenticationError","message":"the API key or AK/SK in the request is missing or invalid. request id: 02179724022911778a74243d99c3298b2ec93aa83bab7a0fb6399","param":"","type":"Unauthorized"}}"#,
                401,
                "the API key or AK/SK in the request is missing or invalid. request id: 02179724022911778a74243d99c3298b2ec93aa83bab7a0fb6399",
                "authenticationerror",
                true,
            ),
        ];
        for shape in shapes {
            let message = upstream_error_message(shape.body.as_bytes(), shape.status);
            assert_eq!(message, shape.message, "message of {}", shape.body);
            let names = labels(shape.body);
            if shape.label.is_empty() {
                assert!(names.is_empty(), "{} offers no code or type", shape.body);
            } else {
                assert!(
                    names.iter().any(|name| name == shape.label),
                    "{} must name itself {}, got {names:?}",
                    shape.body,
                    shape.label
                );
            }
            assert_eq!(
                is_auth_failure(shape.body.as_bytes(), shape.status),
                shape.auth,
                "credential classification of {}",
                shape.body
            );
            // Whatever the shape, the provider's own body is relayed as it
            // came: the relay never rewrites an answer it was given.
            let (relayed, substituted) =
                relayable_body(shape.status, shape.body.as_bytes().to_vec());
            assert!(!substituted, "{} is a body worth relaying", shape.body);
            assert_eq!(relayed, shape.body.as_bytes(), "{}", shape.body);
        }
    }

    /// A `code` that is a string and a `code` that is a number are the same
    /// code: W&B's 401 probe answers `"invalid_api_key"` while W&B's
    /// published 403 example answers `403`, and a reader typed to one shape
    /// misparses the other. Both classify, and the numeric one reads as the
    /// number the provider wrote rather than as `403.0`.
    #[test]
    fn a_code_as_a_string_and_a_code_as_a_number_both_classify() {
        let string_code =
            br#"{"error":{"code":"invalid_api_key","message":"Missing bearer authentication in header","type":"invalid_request_error"}}"#;
        let number_code =
            br#"{"error":{"code":403,"message":"Country, region, or territory not supported"}}"#;
        // With no status to lean on, the body's own code is the only signal,
        // and it is enough in either representation.
        assert!(
            is_auth_failure(string_code, 0),
            "a string code must classify"
        );
        assert!(
            is_auth_failure(number_code, 0),
            "a number code must classify"
        );
        assert_eq!(
            error_label(string_code, "code").as_deref(),
            Some("invalid_api_key")
        );
        assert_eq!(error_label(number_code, "code").as_deref(), Some("403"));
        // A numeric code that is not a credential refusal does not classify:
        // Helicone's credits failure is a 429 on the wire and in its code.
        let credits =
            br#"{"error":{"message":"Insufficient credits","type":"request_failed","code":429}}"#;
        assert!(
            !is_auth_failure(credits, 0),
            "a credits failure is not a credential refusal"
        );
        assert_eq!(error_label(credits, "code").as_deref(), Some("429"));
        // The generic table still reads the status alone: a 429 benches that
        // model, never the whole account. What the table cannot say — WHO
        // clears it — is the row layer's job: Helicone's credits 429 ("Insufficient
        // credits … Add credits OR configure provider keys") is an Operator hard
        // block at the classify layer (`verdict.rs — AUDITED_FACTS`), and the
        // rows fire BEFORE this table on every non-2xx (D-018's body-gating
        // flaw). This arm pins the generic layer the rows stand on, not the
        // final verdict for a Helicone answer.
        assert_eq!(limit_scope(429), LimitScope::Model);
    }

    /// OpenRouter's typed error codes are read from every skin the corpus
    /// names them on: `error.metadata.error_type`, `error.error_type`, and a
    /// top-level `error_type`. The metadata and nested forms outrank a plain
    /// `code` (the native protocol code on those skins can be lossy), and
    /// `error.metadata.limit_source` still wins over everything else — the
    /// OpenRouter 402 rows key on it.
    #[test]
    fn openroutes_typed_error_type_is_read_from_every_skin() {
        // Skin one: the canonical metadata placement.
        assert_eq!(
            error_code_of(
                br#"{"error":{"message":"A token budget enforced by OpenRouter (e.g. credit-based cap) was exceeded.","metadata":{"error_type":"token_limit_exceeded"}}}"#
            )
            .as_deref(),
            Some("token_limit_exceeded")
        );
        // Skin two: the nested placement.
        assert_eq!(
            error_code_of(
                br#"{"error":{"error_type":"image_too_large","message":"An image exceeds the provider's maximum file size or pixel dimensions."}}"#
            )
            .as_deref(),
            Some("image_too_large")
        );
        // Skin three: the top-level placement.
        assert_eq!(
            error_code_of(
                br#"{"error_type":"unexpected_tool_call","message":"unexpected tool call"}"#
            )
            .as_deref(),
            Some("unexpected_tool_call")
        );
        // limit_source still outranks error_type when both sit in metadata:
        // the OpenRouter 402 split keys on limit_source.
        assert_eq!(
            error_code_of(
                br#"{"error":{"metadata":{"limit_source":"openrouter_in_flight_budget","error_type":"rate_limit"}}}"#
            )
            .as_deref(),
            Some("openrouter_in_flight_budget")
        );
        // A plain code still reads when no error_type is present — the shapes
        // every other family's envelope uses are untouched.
        assert_eq!(
            error_code_of(br#"{"error":{"code":"invalid_api_key"}}"#).as_deref(),
            Some("invalid_api_key")
        );
    }

    /// An unparseable provider error is still relayed: the provider's status
    /// and whatever text it carried reach the client, and the message the
    /// bridge answers with is never empty (AGENTS.md rule 11 — an upstream
    /// failure is relayed as a bridge-owned error, never silently dropped).
    #[test]
    fn an_unparseable_upstream_error_still_relays_its_status_and_text() {
        for (body, status) in [
            (b"<html>502 Bad Gateway</html>".as_slice(), 502u16),
            // A body that parses as JSON but is not an object at all.
            (b"[]", 500),
            (b"42", 500),
            (br#""just a string""#, 401),
            // An envelope whose message is not a string.
            (br#"{"error":{"message":123}}"#, 403),
            // Bytes that are not even UTF-8.
            (b"\xff\xfe not text", 500),
        ] {
            let message = upstream_error_message(body, status);
            assert!(
                !message.trim().is_empty(),
                "{status}: an unparseable body must still produce a message"
            );
            let (relayed, substituted) = relayable_body(status, body.to_vec());
            assert!(
                !substituted,
                "a body that carries text is relayed as it came: {message}"
            );
            assert_eq!(
                relayed, body,
                "the provider's own words survive the relay at {status}"
            );
        }
        // A body with nothing in it at all is the one case the bridge owns:
        // its own envelope names the status the provider sent.
        for status in [401u16, 429, 503] {
            let message = upstream_error_message(b"   ", status);
            assert_eq!(message, format!("upstream HTTP {status}"));
            let (body, substituted) = relayable_body(status, b"  ".to_vec());
            assert!(substituted, "an empty body is the bridge's own envelope");
            let text = String::from_utf8_lossy(&body).to_string();
            assert!(text.contains(&format!("HTTP {status}")), "{text}");
        }
    }

    /// ARK's Managed-Agent stream failures carry no HTTP status at all, so a
    /// relay that requires a status to classify has nothing to classify: the
    /// failure's own name is the only signal, and it is enough.
    #[test]
    fn a_stream_failure_with_no_status_classifies_by_its_body() {
        // `data.type = "session.error"` mid-stream: the event carries the
        // failure's name and no HTTP status.
        let credential = br#"{"error":{"code":"AuthenticationError","message":"the API key or AK/SK in the request is missing or invalid. Request ID: {id}.","param":"","type":"Unauthorized"}}"#;
        assert!(
            is_auth_failure(credential, 0),
            "a statusless credential failure must classify by its code"
        );
        assert_eq!(
            upstream_error_message(credential, 0),
            "the API key or AK/SK in the request is missing or invalid. Request ID: {id}."
        );
        // A mid-stream failure that is not a credential is classified as not
        // one, and its words are still relayed.
        let busy = br#"{"error":{"code":"SessionBusy","message":"The session is currently busy with another in-flight request. Please retry after the current request finishes or send a user.interrupt first."}}"#;
        assert!(!is_auth_failure(busy, 0));
        assert!(
            upstream_error_message(busy, 0)
                .starts_with("The session is currently busy with another in-flight request")
        );
    }

    /// Qianfan's `GET /models` answers 429 BEFORE auth, so an auth probe that
    /// expects 401 first reads a rate limit and must not conclude the key is
    /// bad: the classification never reads a limit as a credential failure.
    #[test]
    fn a_rate_limit_that_arrives_before_auth_is_not_a_credential_failure() {
        let gateway =
            br#"{"message":"Over rate limit.","code":"OverRateLimit","requestId":"5ca9dfa9-8d9a-4c21-b789-a31be82c7e2e"}"#;
        assert!(!is_auth_failure(gateway, 429));
        assert!(!is_auth_failure(gateway, 0));
        // The documented envelope's rate-limit code reads the same way.
        let documented = br#"{"error":{"code":"rpm_rate_limit_exceeded","message":"Rate limit reached for RPM","type":"rate_limit_exceeded"}}"#;
        assert!(!is_auth_failure(documented, 429));
        assert!(!is_auth_failure(documented, 0));
        // And the bench agrees: a 429 benches that model, never the account.
        assert_eq!(limit_scope(429), LimitScope::Model);
    }

    /// A credential failure needs neither a 401 nor a readable body: ZenMux
    /// answers a missing credential with `403 access_denied` and no 401
    /// anywhere, and Helicone answers its 401 in plain text with nothing in
    /// it to read. The status that carried the body is the signal in both.
    #[test]
    fn a_credential_failure_needs_neither_a_401_nor_a_json_body() {
        let zenmux = br#"{"error":{"code":"403","type":"access_denied","message":"You have no permission to access this resource"}}"#;
        assert!(is_auth_failure(zenmux, 403));
        assert!(
            is_auth_failure(zenmux, 0),
            "the body's own type names the failure too"
        );
        let plain_text = b"Invalid Helicone API key (hshed)";
        assert!(
            is_auth_failure(plain_text, 401),
            "a plain-text 401 is a credential refusal all the same"
        );
        // Both bench the account, which is what the classification decides.
        assert_eq!(limit_scope(401), LimitScope::Account);
        assert_eq!(limit_scope(403), LimitScope::Account);
    }

    /// The headers a caller may not forward upstream are withheld under any
    /// spelling, and every other header passes through untouched: the
    /// comparison is case-insensitive without a lowercased copy of each name,
    /// and the filter must not drop a header it was never meant to see.
    #[test]
    fn withheld_headers_are_matched_whatever_their_spelling() {
        let sent: Vec<(String, String)> = [
            ("Authorization", "Bearer client"),
            ("X-API-Key", "client-key"),
            ("x-goog-api-key", "client-key"),
            ("API-KEY", "client-key"),
            ("Host", "evil.example"),
            ("Content-Length", "999"),
            ("Accept-Encoding", "gzip, deflate, br, zstd"),
            ("Content-Type", "application/json"),
            ("X-Trace-Id", "abc"),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
        let forwarded = copy_client_headers(&sent);
        let names: Vec<&str> = forwarded.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            ["Content-Type", "X-Trace-Id"],
            "only the withheld headers are withheld: {names:?}"
        );
        assert_eq!(forwarded[0].1, "application/json");
        assert_eq!(forwarded[1].1, "abc");
    }

    /// A loopback upstream that writes one unterminated `data:` line of
    /// `bytes` and then holds the connection open for half a minute: the shape
    /// of a provider (or anyone who can answer on the upstream socket) that
    /// never terminates what it sends.
    fn unterminated_data_line(bytes: usize) -> (std::net::TcpStream, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let writer = std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let _ = stream.write_all(b"data:");
            let chunk = vec![b'a'; 64 * 1024];
            let mut sent = 0usize;
            while sent < bytes {
                let take = (bytes - sent).min(chunk.len());
                if stream.write_all(&chunk[..take]).is_err() {
                    return;
                }
                sent += take;
            }
            let _ = stream.flush();
            // The line is never terminated: the reader must not wait for it.
            std::thread::sleep(Duration::from_secs(30));
        });
        let stream = std::net::TcpStream::connect(address).expect("connect");
        (stream, writer)
    }

    /// One unterminated line four times the cap must not be able to grow the
    /// daemon's memory until it dies: the reader stops at the cap and answers
    /// the bridge's own error instead of relaying a truncated payload or
    /// waiting for a newline the peer never sends (AGENTS.md rule 37).
    #[test]
    fn an_over_long_underlying_sse_line_fails_the_stream_bounded() {
        let bytes = 4 * SSE_LINE_CAP as usize;
        let (stream, writer) = unterminated_data_line(bytes);
        let mut lines = SseLines::new(stream);
        let started = Instant::now();
        let err = lines.next_data().unwrap_err();
        // An error rather than a payload, and one the bridge owns and names.
        assert!(
            err.to_string().contains("SSE line exceeds"),
            "the error must name the cap it tripped: {err}"
        );
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
        // An error rather than a hang: the peer holds the connection open for
        // thirty seconds and the answer arrives long before that.
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the refusal must not wait on the peer, took {:?}",
            started.elapsed()
        );
        // The reader never buffered the line it refused: it advanced by the cap
        // and no more, so a second read meets the same refusal rather than a
        // half-relayed answer. An unbounded reader would instead have spent
        // `bytes` of memory and returned one giant payload.
        let again = lines.next_data().unwrap_err();
        assert!(again.to_string().contains("SSE line exceeds"), "{again}");
        drop(lines);
        // Detaching the peer leaves its half-minute sleep running in a daemon
        // thread nobody waits on; the connection it held is now closed.
        drop(writer);
    }

    /// The cap does not touch a stream that stays inside it: frames are read
    /// one at a time, a long-but-legal payload survives whole, and a final
    /// line that arrives unterminated at end of stream is still its payload.
    #[test]
    fn a_bounded_sse_stream_still_reads_every_frame() {
        let long_payload = "b".repeat(64 * 1024);
        let raw = format!(
            "event: message\ndata: one\n\ndata: {long_payload}\n\ndata: [DONE]\n\ndata: last, unterminated"
        );
        let mut lines = SseLines::new(std::io::Cursor::new(raw.into_bytes()));
        assert_eq!(lines.next_data().unwrap(), Some("one".to_string()));
        assert_eq!(
            lines.next_data().unwrap(),
            Some(long_payload),
            "a payload under the cap is relayed whole"
        );
        assert_eq!(lines.next_data().unwrap(), Some("[DONE]".to_string()));
        assert_eq!(
            lines.next_data().unwrap(),
            Some("last, unterminated".to_string()),
            "a final line with no newline is still read"
        );
        assert_eq!(lines.next_data().unwrap(), None, "then the stream ends");
    }

    /// A loopback provider that answers every request a connection carries
    /// with a trickled event-stream: the head, then each event as its own chunk
    /// frame, flushed as it lands. Every connection is served on its own thread
    /// the way a real provider serves concurrent turns, so one relay that stops
    /// reading cannot stop the provider answering another, and `accepts` counts
    /// the upstream sockets the bridge opened.
    struct Trickle {
        url: String,
        accepts: Arc<AtomicUsize>,
    }

    fn trickle_provider(events: Vec<String>, gap: Duration) -> Trickle {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let accepts = Arc::new(AtomicUsize::new(0));
        let counting = Arc::clone(&accepts);
        let events = Arc::new(events);
        std::thread::spawn(move || {
            while let Ok((mut stream, _)) = listener.accept() {
                counting.fetch_add(1, Ordering::SeqCst);
                let events = Arc::clone(&events);
                std::thread::spawn(move || {
                    // An idle provider connection must not outlive the test.
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    while http::read_request(&mut stream).is_ok() {
                        let head = b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n";
                        if stream.write_all(head).is_err() {
                            return;
                        }
                        for (index, event) in events.iter().enumerate() {
                            if write!(stream, "{:x}\r\n", event.len()).is_err()
                                || stream.write_all(event.as_bytes()).is_err()
                                || stream.write_all(b"\r\n").is_err()
                                || stream.flush().is_err()
                            {
                                return;
                            }
                            if index + 1 < events.len() {
                                std::thread::sleep(gap);
                            }
                        }
                        if stream.write_all(b"0\r\n\r\n").is_err() || stream.flush().is_err() {
                            return;
                        }
                    }
                });
            }
        });
        Trickle {
            url: format!("http://{address}"),
            accepts,
        }
    }

    impl Trickle {
        fn url(&self) -> &str {
            &self.url
        }

        fn accepts(&self) -> usize {
            self.accepts.load(Ordering::SeqCst)
        }
    }

    /// A streaming chat request as a client sends it, against the one model the
    /// test bridge serves through its one account.
    fn chat_stream_request() -> String {
        const BODY: &str =
            r#"{"model":"nvidia/m","stream":true,"messages":[{"role":"user","content":"hi"}]}"#;
        format!(
            "POST /v1/chat/completions HTTP/1.1\r\nAuthorization: Bearer tok\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{BODY}",
            BODY.len()
        )
    }

    /// A bridge serving one streaming model through one account, on a port the
    /// kernel chose, with the daemon's own tunables: a 60 second idle read
    /// timeout, which is what a persistent connection waits for its next request.
    fn streaming_bridge(upstream: &str, port: u16) -> Arc<Server> {
        let server = Server::new(Config {
            bind: "127.0.0.1".to_string(),
            port,
            auth_token: "tok".to_string(),
            allow_anonymous: false,
            state_dir: String::new(),
            accounts: vec![Account {
                id: "nvidia1".to_string(),
                family: "nvidia".to_string(),
                base_url: upstream.to_string(),
                key: "k1".to_string(),
                free_suffix: false,
                api_key_header: String::new(),
                extra_headers: Default::default(),
            }],
            cooldown: Duration::from_secs(120),
            ..Default::default()
        });
        server.set_catalog(vec![CatalogEntry {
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
        Arc::new(server)
    }

    /// Reads one chunked response to its terminating chunk: the payload its
    /// frames carried, whether it terminated, and how long the whole read took.
    ///
    /// The stream's end is what a client measures, not the socket's: a
    /// keep-alive connection is held open for the next request until its idle
    /// read timeout, which is the bridge's promise to a client that has more to
    /// send, not a delay a second client pays for. Reading to the terminating
    /// chunk is what an HTTP client does; reading to EOF would measure the
    /// connection's whole lifetime instead.
    fn read_stream(client: &mut TcpStream) -> (Vec<u8>, bool, Duration) {
        let started = Instant::now();
        let mut raw = Vec::new();
        let mut block = [0u8; 16 * 1024];
        loop {
            match Read::read(client, &mut block) {
                Ok(0) => break,
                Ok(read) => {
                    raw.extend_from_slice(&block[..read]);
                    if raw.ends_with(b"0\r\n\r\n") {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        let waited = started.elapsed();
        let mut payload = Vec::new();
        // The head comes first and ends at its blank line; the chunk frames
        // start after it.
        let end = raw
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .unwrap_or(raw.len());
        let mut body = &raw[end + 4..];
        while let Some(end) = body.iter().position(|&byte| byte == b'\n') {
            let line = String::from_utf8_lossy(&body[..end]).trim().to_string();
            body = &body[end + 1..];
            if line == "0" {
                return (payload, true, waited);
            }
            let size = usize::from_str_radix(line.split(';').next().unwrap_or(&line), 16)
                .unwrap_or_else(|_| panic!("a chunk size, not {line:?}"));
            assert!(body.len() >= size + 2, "a frame that fits in the stream");
            payload.extend_from_slice(&body[..size]);
            body = &body[size + 2..];
        }
        (payload, false, waited)
    }

    /// A client that asks for a stream and then reads nothing must not delay a
    /// second client's stream by more than its own share. The stalled relay is
    /// on that connection's own thread, and the upstream agent hands a relay the
    /// socket it can actually use — a pooled one when there is one, a freshly
    /// dialled one when the pooled one is checked out — so the stalled client
    /// pins only its own upstream socket and the second relay opens its own.
    /// This is the starvation half of the operator's "super fast and parallel"
    /// requirement, measured on the stream rather than on the socket: the
    /// connection a streamed answer leaves open is keep-alive doing its job,
    /// and it is closed by the read timeout the operator configured, not by the
    /// second client's relay finishing.
    #[test]
    fn a_stalled_streaming_client_does_not_delay_a_second_client() {
        // Events large enough to fill a client's socket send window, so the
        // stalled relay is genuinely blocked inside its write rather than
        // merely idle: the bridge stops reading the upstream socket the moment
        // the client's window closes, and the window of a client that reads
        // nothing never opens again.
        let events: Vec<String> = (0..40)
            .map(|index| {
                format!(
                    "data: {{\"i\":{index},\"pad\":\"{}\"}}\n\n",
                    "p".repeat(8000)
                )
            })
            .collect();
        let expected: Vec<u8> = events.iter().flat_map(|event| event.bytes()).collect();
        let provider = trickle_provider(events, Duration::from_millis(4));
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .expect("bind")
            .local_addr()
            .expect("address")
            .port();
        let server = streaming_bridge(provider.url(), port);
        let serving = Arc::clone(&server);
        let handle = std::thread::spawn(move || {
            let _ = serving.run();
        });
        while !server.started() {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            server.started(),
            "the bridge should have bound its listener"
        );

        // The stalled client: its request is sent, it reads nothing at all
        // until the second client's stream is done.
        let mut stalled = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        stalled
            .write_all(chat_stream_request().as_bytes())
            .expect("send");
        // Let the relay push as much as the kernel will take before the second
        // client arrives.
        std::thread::sleep(Duration::from_millis(250));

        // The second client reads everything, and its stream completes well
        // inside the four second budget: the stalled client's share of the
        // bridge's time is the thread and the upstream socket it holds, and
        // nothing more.
        let mut second = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        second
            .write_all(chat_stream_request().as_bytes())
            .expect("send");
        second
            .set_read_timeout(Some(Duration::from_secs(30)))
            .expect("a read deadline so a starved stream fails the test");
        let (payload, terminated, waited) = read_stream(&mut second);
        assert_eq!(
            payload, expected,
            "the second client still gets every event, in order"
        );
        assert!(terminated, "the second client's stream still terminates");
        assert!(
            waited < Duration::from_secs(3),
            "a stalled client held the bridge up: {waited:?}"
        );
        // The stalled client held only its own upstream socket: the second
        // relay dialled one of its own rather than waiting for the first
        // relay's back. A pool that could hand out one socket for two relays —
        // or none until the first finished — is the starvation this guards.
        assert_eq!(
            provider.accepts(),
            2,
            "each relay held its own upstream socket, so a stalled relay cannot hold the other's"
        );

        // The stalled client is not broken either: once it reads, the rest of
        // its stream arrives and ends properly.
        stalled
            .set_read_timeout(Some(Duration::from_secs(30)))
            .expect("a read deadline");
        let (stalled_payload, stalled_terminated, _) = read_stream(&mut stalled);
        assert_eq!(
            stalled_payload, expected,
            "the stalled client still gets every event, in order"
        );
        assert!(stalled_terminated, "the stalled client's stream terminates");

        drop(second);
        drop(stalled);
        server.stop();
        let _ = handle.join();
    }
}
