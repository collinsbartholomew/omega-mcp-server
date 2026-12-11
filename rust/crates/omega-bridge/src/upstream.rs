//! The upstream transport: rotation across eligible accounts is driven from
//! `server.rs`; this module owns the one piece of HTTP machinery the bridge
//! shares with the Go code — the ureq client, the classification of upstream
//! status codes, and the Retry-After arithmetic.
//!
//! Two agents are kept: a bounded one for buffered calls (a wedged provider
//! must not pin a connection forever) and an untimed one for SSE streams
//! (a stream runs exactly as long as the model keeps producing tokens).

use std::io::{BufRead, Read};
use std::sync::OnceLock;
use std::time::Duration;

/// Cap on a buffered upstream response the bridge relays or annotates.
const MAX_BUFFERED_BODY: u64 = 32 << 20;

/// How long a non-streaming upstream call may take before it is abandoned.
const CALL_TIMEOUT: Duration = Duration::from_secs(300);

/// What a provider status says about *what* it limits, which decides what the
/// bridge benches. Only these statuses rotate; 4xx the caller must fix
/// (400, 413, 422) is passed through untouched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LimitScope {
    /// Not a limit at all (or a caller error): no rotation.
    None,
    /// The account (the key) is limited: bench it.
    Account,
    /// The model is not routable on this key: bench it on this account only.
    Model,
}

pub(crate) fn limit_scope(status: u16) -> LimitScope {
    match status {
        // 0 is a transport failure: the host did not answer at all.
        0 => LimitScope::Account,
        401 | 402 | 403 | 408 | 409 | 425 | 429 => LimitScope::Account,
        404 | 410 => LimitScope::Model,
        status if status >= 500 => LimitScope::Account,
        _ => LimitScope::None,
    }
}

/// Whether a provider-side failure is the provider's own trouble rather than
/// a limit on the key: the endpoint is busy (503/502/504) or broke outright
/// (500). Neither may bench an account for the whole configured cooldown.
pub(crate) fn is_provider_trouble(status: u16) -> bool {
    matches!(status, 500 | 502 | 503 | 504)
}

/// How long an account that answered `service is busy` is stood down: a queue
/// depth clears in seconds, so it returns to rotation almost immediately
/// unless the provider asked for longer via Retry-After.
pub(crate) const OVERLOAD_BENCH: Duration = Duration::from_secs(15);

pub(crate) fn short_stand_down(after: Duration) -> Duration {
    if after > Duration::ZERO && after < OVERLOAD_BENCH {
        after
    } else {
        OVERLOAD_BENCH
    }
}

/// Seconds to put in a Retry-After header; 0 means "no hint to send".
pub(crate) fn retry_after_seconds(d: Duration) -> u64 {
    if d.is_zero() {
        return 0;
    }
    d.as_secs() + u64::from(d.subsec_nanos() > 0)
}

/// Reads the Retry-After header (whole seconds or an HTTP-date).
pub(crate) fn retry_after_from(headers: &[(String, String)]) -> Duration {
    let raw = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("retry-after"))
        .map(|(_, value)| value.trim().to_string())
        .unwrap_or_default();
    if raw.is_empty() {
        return Duration::ZERO;
    }
    if let Ok(seconds) = raw.parse::<u64>() {
        return Duration::from_secs(seconds);
    }
    if let Some(at) = parse_http_date(&raw) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if at > now {
            return Duration::from_secs(at - now);
        }
    }
    Duration::ZERO
}

/// Parses the IMF-fixdate form (`Sun, 06 Nov 1994 08:49:37 GMT`), the only
/// date form HTTP requires Retry-After to carry.
fn parse_http_date(raw: &str) -> Option<u64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut parts = raw.split([',', ' ']).filter(|part| !part.is_empty());
    let _weekday = parts.next()?;
    let day: u64 = parts.next()?.parse().ok()?;
    let month_name = parts.next()?;
    let month = MONTHS.iter().position(|m| *m == month_name)? as u64 + 1;
    let year: i64 = parts.next()?.parse().ok()?;
    let time = parts.next()?;
    let mut hms = time.split(':');
    let hour: u64 = hms.next()?.parse().ok()?;
    let minute: u64 = hms.next()?.parse().ok()?;
    let second: u64 = hms.next()?.parse().ok()?;
    let days = days_from_civil(year, month as u32, day as u32);
    Some((days as u64) * 86_400 + hour * 3600 + minute * 60 + second)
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
pub(crate) fn copy_client_headers(headers: &[(String, String)]) -> Vec<(String, String)> {
    headers
        .iter()
        .filter(|(name, _)| {
            !matches!(
                name.to_ascii_lowercase().as_str(),
                "authorization" | "x-goog-api-key" | "x-api-key" | "api-key" | "host" | "content-length"
            )
        })
        .cloned()
        .collect()
}

/// Headers worth relaying to the client: content type, cache hints and the
/// retry hint. Connection machinery is dropped.
pub(crate) fn relayable_headers(headers: &[(String, String)]) -> Vec<(String, String)> {
    headers
        .iter()
        .filter(|(name, _)| {
            !matches!(
                name.to_ascii_lowercase().as_str(),
                "content-length" | "transfer-encoding" | "connection"
            )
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

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let config = ureq::config::Config::builder()
            .http_status_as_error(false)
            .timeout_global(Some(CALL_TIMEOUT))
            .build();
        ureq::Agent::new_with_config(config)
    })
}

fn streaming_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let config = ureq::config::Config::builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(Duration::from_secs(120)))
            .build();
        ureq::Agent::new_with_config(config)
    })
}

/// POST a JSON body upstream. `stream` lets a 2xx event-stream response
/// arrive as a live reader instead of a buffered body; anything else is
/// buffered (bounded) so the caller can relay or substitute it.
pub(crate) fn post(
    url: &str,
    body: &[u8],
    headers: &[(String, String)],
    stream: bool,
) -> Result<UpstreamResponse, String> {
    let build = |agent: &ureq::Agent| {
        let mut request = agent.post(url);
        for (name, value) in headers {
            request = request.header(name.as_str(), value.as_str());
        }
        request.send(body)
    };
    let result = if stream {
        build(streaming_agent())
    } else {
        build(agent())
    };
    let response = result.map_err(|err| err.to_string())?;
    let status = response.status().as_u16();
    let headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.to_string(),
                value.to_str().unwrap_or("").to_string(),
            )
        })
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
    let body = response.into_body().into_with_config().limit(MAX_BUFFERED_BODY);
    let bytes = body.read_to_vec().map_err(|err| err.to_string())?;
    upstream.body = UpstreamBody::Buffered(bytes);
    Ok(upstream)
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
pub(crate) struct SseLines<R: Read> {
    reader: std::io::BufReader<R>,
}

impl<R: Read> SseLines<R> {
    pub(crate) fn new(reader: R) -> Self {
        Self {
            reader: std::io::BufReader::new(reader),
        }
    }

    pub(crate) fn next_data(&mut self) -> std::io::Result<Option<String>> {
        loop {
            let mut line = String::new();
            let read = self.reader.read_line(&mut line)?;
            if read == 0 {
                return Ok(None);
            }
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if let Some(payload) = trimmed.strip_prefix("data:") {
                return Ok(Some(payload.trim().to_string()));
            }
        }
    }
}

/// Extracts a provider error message out of an error body: the OpenAI shape
/// (`{"error":{"message":...}}` or `{"message":...}`) when it parses, the raw
/// text otherwise, or `upstream HTTP <status>` for an empty body that somehow
/// made it here.
pub(crate) fn upstream_error_message(body: &[u8], status: u16) -> String {
    let text = String::from_utf8_lossy(body).trim().to_string();
    if let Some(value) = crate::catalog::parse_json_value(body) {
        if let Some(message) = value
            .get("error")
            .and_then(|error| error.get("message").and_then(|m| m.as_string()))
            .or_else(|| value.get("message").and_then(|m| m.as_string()))
        {
            return message.to_string();
        }
    }
    if text.is_empty() {
        format!("upstream HTTP {status}")
    } else {
        text
    }
}
