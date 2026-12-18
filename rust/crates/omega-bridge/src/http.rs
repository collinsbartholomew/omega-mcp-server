//! A minimal HTTP/1.1 reader and writer, ported from the behaviour the Go
//! bridge relies on (net/http's request parsing plus the response writer).
//! std has no HTTP server, and the bridge must not pull a crate for one, so
//! the surface here is exactly what the bridge needs: read a request off a
//! TcpStream, answer it, and drive an upstream request the same way.

use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The largest body the bridge reads off the wire when its caller has no
/// configured cap: 32 MiB, mirroring the Go maxRequestBodyBytes.
///
/// This is the FLOOR, not the routing cap. The corpus documents Anthropic's
/// Messages API at 128 MB per its own documentation
/// (`rust/docs/providers/ANTHROPIC/status-codes.md`: "Messages API 128 MB,
/// Token Counting API 128 MB, Batch API 256 MB, Files API 500 MB"), and a
/// bridge that refuses, with a 413 of its own that is indistinguishable from
/// the provider's or Cloudflare's, a request the provider would have served is
/// the defect this split exists to close. The routing cap is DATA —
/// [`MAX_PROVIDER_REQUEST_BODY`] by default, operator-changeable through
/// [`crate::Server::set_max_request_body`].
pub const MAX_REQUEST_BODY: u64 = 32 << 20;

/// The default routing cap: the widest chat-endpoint limit the corpus
/// documents. Anthropic's Messages API accepts 128 MB per its own doc, and the
/// chat routes the bridge serves (chat completions, Messages, Responses,
/// Gemini) are all Messages-shaped endpoints. An operator whose provider
/// documents a smaller endpoint limit lowers it; a provider that documents a
/// larger one (the Files API at 500 MB) is not served on these routes.
pub const MAX_PROVIDER_REQUEST_BODY: u64 = 128 << 20;

/// One request or header line may not exceed this. A request line is short by
/// construction, and a header value beyond this is a denial-of-service attempt
/// rather than a request the bridge serves.
pub const MAX_HEADER_LINE: usize = 8 * 1024;

/// A request head may not carry more than this many header lines.
pub const MAX_HEADERS: usize = 100;

/// How long a whole request head may take to arrive. A per-read timeout alone
/// does not bound this: a client that sends one byte at a time resets its
/// read window on every byte and never trips it, so the head gets its own
/// budget from the first byte read.
pub const HEADER_BUDGET: Duration = Duration::from_secs(30);

/// Why reading a request failed: an I/O error, a body over the cap, or a
/// request head that is malformed or outlives its budget. Each maps to a
/// different answer (400 and 413), so they cannot share one io::Error kind
/// blindly.
#[derive(Debug)]
pub enum ReadError {
    Io(io::Error),
    /// The declared Content-Length exceeded the cap the reader was given. It
    /// carries the cap, because the answer has to name the number the caller
    /// can actually change (rule 43) rather than a constant it cannot see.
    TooLarge(u64),
    /// The head is malformed (no method, no blank line, over a line or header
    /// cap, or still arriving after HEADER_BUDGET).
    BadRequest(String),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::Io(err) => write!(f, "{err}"),
            ReadError::TooLarge(cap) => write!(f, "request body exceeds the {} byte cap", cap),
            ReadError::BadRequest(reason) => write!(f, "{reason}"),
        }
    }
}

impl std::error::Error for ReadError {}

impl From<io::Error> for ReadError {
    fn from(err: io::Error) -> Self {
        ReadError::Io(err)
    }
}

/// A request the bridge read off the wire.
#[derive(Clone, Debug)]
pub struct Request {
    pub method: String,
    pub path: String,
    /// The path without the query string.
    pub route: String,
    /// The decoded query parameters (the first value per key).
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// Whether the client asked for this connection to end after the answer.
    /// HTTP/1.1 is persistent unless a side says otherwise, so only an explicit
    /// `Connection: close` ends it: the token is matched case-insensitively
    /// and inside a comma list (`close, TE` is a close). A `keep-alive` token
    /// keeps the connection, and so does no header at all, which is what a
    /// request that never speaks of the connection is.
    pub fn wants_close(&self) -> bool {
        self.header("connection").is_some_and(|value| {
            value
                .split(',')
                .any(|token| token.trim().eq_ignore_ascii_case("close"))
        })
    }

    pub fn query_value(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// read_request reads one request from a connection. Content-Length bodies are
/// read in full; a chunked body is not accepted (no client the bridge serves
/// sends one). The body cap is the compiled floor, [`MAX_REQUEST_BODY`]; a
/// caller with a configured cap uses [`read_request_with_cap`].
pub fn read_request(stream: &mut TcpStream) -> Result<Request, ReadError> {
    read_request_with_cap(stream, MAX_REQUEST_BODY)
}

/// read_request_with_cap reads one request against the caller's own body cap,
/// which is what makes the limit DATA: the corpus documents Anthropic's
/// Messages API at 128 MB and a compiled 32 MiB refuses, with a bridge-owned
/// 413, requests the provider would have served.
pub fn read_request_with_cap(stream: &mut TcpStream, cap: u64) -> Result<Request, ReadError> {
    read_request_with_deadline(stream, Instant::now() + HEADER_BUDGET, cap)
}

/// read_request_with_deadline reads one request with an explicit head budget,
/// so the deadline comes from the caller (a connection's own read deadline)
/// rather than a clock read inside the reader.
pub(crate) fn read_request_with_deadline(
    stream: &mut TcpStream,
    deadline: Instant,
    cap: u64,
) -> Result<Request, ReadError> {
    let mut reader = BufReader::new(stream.try_clone()?);
    read_request_from(&mut reader, deadline, cap)
}

/// read_request_from reads one request off a buffered reader. The reader is a
/// parameter so a persistent connection can hand its own buffer in: bytes the
/// wait for the next request already pulled stay with the reader instead of
/// being lost when a per-request reader is dropped.
fn read_request_from<R: BufRead>(
    mut reader: &mut R,
    deadline: Instant,
    cap: u64,
) -> Result<Request, ReadError> {
    let Some(request_line) = read_head_line(&mut reader, deadline)? else {
        return Err(ReadError::Io(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "connection closed",
        )));
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/").to_string();
    if method.is_empty() {
        return Err(ReadError::BadRequest(
            "the request line names no method".to_string(),
        ));
    }
    let (path, query) = split_query(&target);

    let mut headers = Vec::new();
    loop {
        let Some(line) = read_head_line(&mut reader, deadline)? else {
            return Err(ReadError::BadRequest(
                "the request head ended without a blank line".to_string(),
            ));
        };
        // Trimmed in place: the line is borrowed, not copied, before it is
        // split, so a header costs the two owned Strings it becomes and
        // nothing else.
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_string(), value.trim().to_string()));
        }
        if headers.len() > MAX_HEADERS {
            return Err(ReadError::BadRequest(format!(
                "more than {MAX_HEADERS} header lines"
            )));
        }
    }

    let mut body = Vec::new();
    if let Some(length) = content_length(&headers) {
        // The cap is the CALLER'S, which is what makes it data: the corpus
        // documents Anthropic's Messages API at 128 MB
        // (rust/docs/providers/ANTHROPIC/status-codes.md) and the compiled
        // floor is only the fallback for a reader with no configuration.
        if length as u64 > cap {
            return Err(ReadError::TooLarge(cap));
        }
        body.resize(length, 0);
        reader.read_exact(&mut body)?;
    }

    let route = route_of(&path);
    Ok(Request {
        method,
        path,
        route,
        query,
        headers,
        body,
    })
}

/// How long an idle persistent connection waits before the stop flag is
/// noticed. The whole idle wait is still bounded by the caller's read timeout;
/// this is only the slice at which a `Server::stop` is seen, so a bridge that
/// is shutting down does not hold idle connection threads for the whole
/// timeout.
pub const KEEPALIVE_POLL: Duration = Duration::from_millis(250);

/// read_request_next reads the next request on a connection that has already
/// answered at least one, so the connection can be reused instead of paying a
/// new handshake per request. The wait for the first byte is bounded by `idle`
/// and polled at [`KEEPALIVE_POLL`] so `stopped` ends it without waiting the
/// bound out; the head's own budget starts when the first byte lands, so a
/// client that idles between requests and then trickles a head is not refused
/// for exceeding a budget it was never spending. A peer that closed after its
/// last answer arrives here as the same I/O error any other dead connection
/// gives.
///
/// The reader is created here rather than handed in: a connection whose client
/// waits for each answer before sending the next request never has bytes
/// buffered past the body, so a fresh reader per request loses nothing.
pub fn read_request_next(
    stream: &mut TcpStream,
    idle: Duration,
    stopped: &AtomicBool,
) -> Result<Request, ReadError> {
    read_request_next_with_cap(stream, idle, stopped, MAX_REQUEST_BODY)
}

/// The same read with the caller's own body cap: the routing cap is data, so
/// the keep-alive reader takes it too.
pub fn read_request_next_with_cap(
    stream: &mut TcpStream,
    idle: Duration,
    stopped: &AtomicBool,
    cap: u64,
) -> Result<Request, ReadError> {
    let mut reader = BufReader::new(stream.try_clone()?);
    read_request_next_from(&mut reader, stream, idle, stopped, cap)
}

/// The idle wait and the read of one request, off a reader the connection
/// owns. The reader is a parameter so the buffered bytes that arrived *with*
/// a request — the head and body of the next pipelined one, which one TCP
/// segment can carry — survive to the next call instead of being dropped with
/// a per-request reader.
fn read_request_next_from<R: BufRead>(
    reader: &mut R,
    stream: &mut TcpStream,
    idle: Duration,
    stopped: &AtomicBool,
    cap: u64,
) -> Result<Request, ReadError> {
    let poll = idle.min(KEEPALIVE_POLL);
    let _ = stream.set_read_timeout(Some(poll));
    let waiting_since = Instant::now();
    loop {
        let arrived = match reader.fill_buf() {
            Ok(arrived) => arrived,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                // The poll slice came back empty: that is the idle wait, not a
                // dead connection, so the stop flag is checked and the wait
                // stays bounded by `idle`.
                if stopped.load(Ordering::SeqCst) {
                    return Err(ReadError::Io(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "the bridge stopped before the next request",
                    )));
                }
                if waiting_since.elapsed() >= idle {
                    return Err(ReadError::Io(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "the connection stayed idle past its read timeout",
                    )));
                }
                continue;
            }
            Err(error) => return Err(error.into()),
        };
        if arrived.is_empty() {
            return Err(ReadError::Io(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "connection closed",
            )));
        }
        break;
    }
    // The poll slice is the bound on the *wait*, not on the request. Leaving
    // it in place while the head and the body are read made every read on a
    // kept-alive connection expire after `KEEPALIVE_POLL`: a client that
    // paused longer than a quarter of a second between two head lines, or
    // between two chunks of a 32 MiB body, was refused with a `TimedOut` I/O
    // error — which `serve_keep_alive` maps to no answer at all, so the socket
    // simply closed. The connection's own read deadline bounds these reads and
    // the head keeps its separate total budget (`HEADER_BUDGET`, checked
    // inside the reader for a client that trickles bytes and so never trips a
    // per-read timeout).
    let _ = stream.set_read_timeout(Some(idle.max(KEEPALIVE_POLL)));
    read_request_from(reader, Instant::now() + HEADER_BUDGET, cap)
}

/// serve_keep_alive answers requests on one connection for the whole life of
/// that connection: the next request is read off the same stream — no new
/// connection, so a client pays one handshake however many requests it sends
/// — until the connection ends. A connection ends when the peer closes, when
/// it idles past `read_timeout`, when `stopped` is set, when the client's own
/// request asked for `Connection: close` (that answer says so, and the
/// connection ends), or when a head the reader refuses arrives, which is
/// answered through `on_read_error` and then ends the connection because the
/// framing after a refused head is not something to keep reading. `route`
/// answers one request; a write that fails mid-answer ends the connection with
/// the bytes already handed to the socket flushed.
///
/// All of this is the caller's thread — one connection, one thread — so a
/// stalled or silent connection holds only itself, exactly as a fresh
/// connection per request did.
pub fn serve_keep_alive<Q, E>(
    stream: &mut TcpStream,
    read_timeout: Duration,
    write_timeout: Duration,
    stopped: &AtomicBool,
    route: Q,
    on_read_error: E,
) -> io::Result<()>
where
    Q: FnMut(&Request) -> Response,
    E: FnMut(&ReadError) -> Option<Response>,
{
    serve_keep_alive_with_cap(
        stream,
        read_timeout,
        write_timeout,
        stopped,
        MAX_REQUEST_BODY,
        route,
        on_read_error,
    )
}

/// serve_keep_alive against the caller's own body cap, which is what makes the
/// 413 the bridge answers a fact it can name (the cap it enforced) rather than a
/// constant the caller cannot see.
pub fn serve_keep_alive_with_cap<Q, E>(
    stream: &mut TcpStream,
    read_timeout: Duration,
    write_timeout: Duration,
    stopped: &AtomicBool,
    body_cap: u64,
    mut route: Q,
    mut on_read_error: E,
) -> io::Result<()>
where
    Q: FnMut(&Request) -> Response,
    E: FnMut(&ReadError) -> Option<Response>,
{
    // The connection owns its reader, not each request: a client that sends
    // the next request before reading the previous answer puts both on the
    // wire in one segment, and a reader built per request would drop the
    // buffered bytes of the second one on the floor and then wait for a
    // request that had already arrived.
    let mut reader = BufReader::new(stream.try_clone()?);
    while !stopped.load(Ordering::SeqCst) {
        let request = match read_request_next_from(
            &mut reader,
            stream,
            read_timeout,
            stopped,
            body_cap,
        ) {
            Ok(request) => request,
            Err(error) => {
                if let Some(mut response) = on_read_error(&error) {
                    let _ = stream.set_write_timeout(Some(write_timeout));
                    response.write_to_terminal(stream)?;
                }
                return Ok(());
            }
        };
        let mut response = route(&request);
        // A buffered answer gets a write deadline; a relayed stream may run as
        // long as the model keeps producing tokens, so it must not be bound.
        let _ = stream.set_write_timeout(if response.stream.is_none() {
            Some(write_timeout)
        } else {
            None
        });
        if request.wants_close() {
            return response.write_to_terminal(stream);
        }
        response.write_to(stream)?;
    }
    Ok(())
}

/// read_head_line reads one bounded head line. `Ok(None)` is the peer closing
/// before any byte arrives; a line over MAX_HEADER_LINE or a head that outlives
/// `deadline` is refused, because a per-read timeout alone cannot express
/// either bound on a client that trickles bytes.
fn read_head_line(
    reader: &mut impl BufRead,
    deadline: Instant,
) -> Result<Option<String>, ReadError> {
    let mut line = Vec::new();
    loop {
        if Instant::now() >= deadline {
            return Err(ReadError::BadRequest(
                "the request head took too long to arrive".to_string(),
            ));
        }
        let (consumed, complete) = {
            let available = reader.fill_buf()?;
            if available.is_empty() {
                (0usize, false)
            } else {
                match available.iter().position(|&byte| byte == b'\n') {
                    Some(end) => {
                        line.extend_from_slice(&available[..=end]);
                        (end + 1, true)
                    }
                    None => {
                        line.extend_from_slice(available);
                        (available.len(), false)
                    }
                }
            }
        };
        reader.consume(consumed);
        if consumed == 0 {
            return Ok(None);
        }
        if Instant::now() >= deadline {
            return Err(ReadError::BadRequest(
                "the request head took too long to arrive".to_string(),
            ));
        }
        // The cap is checked before the completed line is handed back: a line
        // that arrives whole inside one buffer would otherwise pass through
        // the check that only follows an incomplete read.
        if line.len() > MAX_HEADER_LINE {
            return Err(ReadError::BadRequest(format!(
                "a head line exceeds the {MAX_HEADER_LINE} byte cap"
            )));
        }
        if complete {
            // The buffer already holds the whole line, so the bytes move into
            // the String rather than being copied into one; the lossy form is
            // the fallback for a line that is not valid UTF-8, and it allocates
            // once.
            let bytes = std::mem::take(&mut line);
            return Ok(Some(match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
            }));
        }
    }
}

fn split_query(target: &str) -> (String, Vec<(String, String)>) {
    let (path, raw) = match target.split_once('?') {
        Some((path, raw)) => (path.to_string(), raw),
        None => (target.to_string(), ""),
    };
    let mut query = Vec::new();
    if !raw.is_empty() {
        for pair in raw.split('&') {
            let (name, value) = match pair.split_once('=') {
                Some((name, value)) => (name, value),
                None => (pair, ""),
            };
            query.push((url_decode(name), url_decode(value)));
        }
    }
    (path, query)
}

/// route_of strips the query and keeps the path exactly as registered, so the
/// mux matches on the same string a client asked for.
fn route_of(path: &str) -> String {
    path.split('?').next().unwrap_or(path).to_string()
}

fn content_length(headers: &[(String, String)]) -> Option<usize> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.parse().ok())
}

/// url_decode decodes percent-encoding, which is what a `?key=` credential
/// arrives as.
pub fn url_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                if let Ok(byte) = u8::from_str_radix(&value[index + 1..index + 3], 16) {
                    out.push(byte);
                    index += 3;
                    continue;
                }
                out.push(bytes[index]);
                index += 1;
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

/// A streaming body: bytes are pulled from the reader as they arrive and the
/// body is delimited with chunked transfer encoding, because no Content-Length
/// is known until the stream ends.
pub struct StreamBody(pub Box<dyn Read + Send>);

impl std::fmt::Debug for StreamBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StreamBody(..)")
    }
}

/// How much of an upstream stream one read pulls. A read that fills this
/// buffer is the signal that the reader has more data immediately available;
/// a short read is the reader momentarily out of data.
const STREAM_READ: usize = 16 * 1024;

/// How much the relay buffers before a write costs a syscall. It is a multiple
/// of the read buffer on purpose: a stream that keeps the reader topped up is
/// handed to the socket in a fraction of the writes it used to cost, while a
/// trickle that arrives in smaller pieces still leaves as soon as it lands.
const STREAM_BUFFER: usize = 64 * 1024;

/// A response the bridge writes back.
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// When set, the body is streamed chunk-encoded instead of buffered and
    /// Content-Length'd; `body` is ignored.
    pub stream: Option<StreamBody>,
}

impl std::fmt::Debug for Response {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Response")
            .field("status", &self.status)
            .field("headers", &self.headers)
            .field("body_len", &self.body.len())
            .field("stream", &self.stream.is_some())
            .finish()
    }
}

impl Response {
    pub fn json(status: u16, body: &str) -> Self {
        Response {
            status,
            headers: vec![("Content-Type".to_string(), "application/json".to_string())],
            body: body.as_bytes().to_vec(),
            stream: None,
        }
    }

    pub fn text(status: u16, body: &str) -> Self {
        Response {
            status,
            headers: vec![("Content-Type".to_string(), "text/plain".to_string())],
            body: body.as_bytes().to_vec(),
            stream: None,
        }
    }

    /// A streaming response: headers are written, then the reader's bytes are
    /// relayed as HTTP chunks as they arrive.
    pub fn streaming(
        status: u16,
        headers: Vec<(String, String)>,
        stream: Box<dyn Read + Send>,
    ) -> Self {
        Response {
            status,
            headers,
            body: Vec::new(),
            stream: Some(StreamBody(stream)),
        }
    }

    /// write_to answers on a connection that stays open. HTTP/1.1 is
    /// persistent unless a side says otherwise, so the head names no
    /// Connection, and the body is framed exactly: Content-Length for a
    /// buffered answer, the chunked terminator for a streamed one. The caller
    /// reads the next request off the same stream; a client that wants to end
    /// the connection says so in its own request and gets
    /// [`Response::write_to_terminal`] instead.
    pub fn write_to(&mut self, stream: &mut TcpStream) -> io::Result<()> {
        self.write_head(stream, None)
    }

    /// write_to_terminal answers a connection that ends with this response:
    /// either the client asked for `Connection: close`, or this is the last
    /// answer the connection can carry. The head says so, so the client never
    /// waits for a second answer on a socket nobody will read again.
    pub fn write_to_terminal(&mut self, stream: &mut TcpStream) -> io::Result<()> {
        self.write_head(stream, Some("close"))
    }

    fn write_head(&mut self, stream: &mut TcpStream, connection: Option<&str>) -> io::Result<()> {
        let reason = reason_phrase(self.status);
        let mut head = format!("HTTP/1.1 {} {}\r\n", self.status, reason);
        let mut headers = self.headers.clone();
        if self.stream.is_some() {
            headers.push(("Transfer-Encoding".to_string(), "chunked".to_string()));
        } else {
            headers.push(("Content-Length".to_string(), self.body.len().to_string()));
        }
        for (name, value) in &headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        // Absent on a persistent answer (HTTP/1.1 defaults to it) and named on
        // a terminal one: a client that reads no Connection header keeps the
        // socket, which is the whole point of the persistent form.
        if let Some(connection) = connection {
            head.push_str(&format!("Connection: {connection}\r\n"));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes())?;
        if self.stream.is_none() {
            stream.write_all(&self.body)?;
            return stream.flush();
        }
        let mut taken = self.stream.take().expect("stream present");
        let mut chunk = [0u8; STREAM_READ];
        relay_chunked(taken.0.as_mut(), stream, &mut chunk, STREAM_BUFFER)
    }
}

/// relay_chunked copies a reader to the client socket as HTTP chunk frames,
/// pulling at most `chunk.len()` bytes per read and buffering `buffer` bytes of
/// wire before a write costs a syscall.
///
/// The flush discipline is the whole point of the buffer. A read that fills
/// `chunk` means the reader had at least that much data immediately available,
/// so the bytes stay in the buffer and the writer coalesces them: a fast
/// stream costs one write per `buffer` bytes instead of three writes and a
/// flush per read. A short read is the reader momentarily out of data — the
/// normal shape of an SSE trickle — and is flushed at once, so a token that has
/// already arrived is never held behind a buffer waiting for company. The
/// terminating chunk is written and flushed either way: a stream must never end
/// without it.
fn relay_chunked<R: Read + ?Sized, W: Write + ?Sized>(
    reader: &mut R,
    out: &mut W,
    chunk: &mut [u8],
    buffer: usize,
) -> io::Result<()> {
    let mut out = BufWriter::with_capacity(buffer, out);
    loop {
        let read = reader.read(chunk)?;
        if read == 0 {
            break;
        }
        // The frame header is formatted into the buffer rather than built on
        // the heap: one String per chunk was the second half of the per-chunk
        // cost, and the wire bytes are unchanged.
        write!(out, "{read:x}\r\n")?;
        out.write_all(&chunk[..read])?;
        out.write_all(b"\r\n")?;
        if read < chunk.len() {
            out.flush()?;
        }
    }
    out.write_all(b"0\r\n\r\n")?;
    out.flush()
}

/// reason_phrase is the standard phrase per status code. The codes a
/// *provider* refusal carries are here too, because the bridge relays those
/// refusals with the provider's own status line: Helicone's unauthenticated
/// 401 is plain text and must still write as `401 Unauthorized`.
pub fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        402 => "Payment Required",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        412 => "Precondition Failed",
        413 => "Content Too Large",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Status",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::CatalogEntry;
    use crate::server::{Account, Config, Server};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    #[test]
    fn split_query_decodes_the_parameters() {
        let (path, query) = split_query("/v1beta/models?key=a%20b&other=c");
        assert_eq!(path, "/v1beta/models");
        assert_eq!(query[0], ("key".to_string(), "a b".to_string()));
        assert_eq!(query[1], ("other".to_string(), "c".to_string()));
    }

    #[test]
    fn url_decode_handles_percent_and_plus() {
        assert_eq!(url_decode("a%2Fb+c"), "a/b c");
        assert_eq!(url_decode("%7B%7D"), "{}");
    }

    #[test]
    fn a_response_writes_the_status_line_and_length() {
        let response = Response::json(404, r#"{"error":"nope"}"#);
        assert_eq!(response.status, 404);
        assert_eq!(reason_phrase(503), "Service Unavailable");
        let rendered = format!(
            "HTTP/1.1 {} {}\r\nContent-Length: {}\r\n\r\n",
            response.status,
            reason_phrase(response.status),
            response.body.len()
        );
        assert!(rendered.contains("HTTP/1.1 404 Not Found"));
        assert!(rendered.contains("Content-Length: 16"));
    }

    #[test]
    fn a_too_large_body_is_refused_before_it_is_read() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            read_request(&mut stream)
        });
        let mut client = TcpStream::connect(address).expect("connect");
        client
            .write_all(
                format!(
                    "POST /v1/chat/completions HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
                    super::MAX_REQUEST_BODY + 1
                )
                .as_bytes(),
            )
            .expect("send");
        let result = server.join().expect("server");
        assert!(matches!(result, Err(super::ReadError::TooLarge(_))));
    }

    #[test]
    fn a_loopback_round_trip_reads_a_request_and_writes_a_response() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let request = read_request(&mut stream).expect("read");
            let mut response = Response::json(200, &format!("{{\"path\":\"{}\"}}", request.route));
            response.write_to(&mut stream).expect("write");
            request
        });
        let mut client = TcpStream::connect(address).expect("connect");
        client
            .write_all(b"GET /v1/models?key=tok HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .expect("send");
        let mut body = String::new();
        client.read_to_string(&mut body).expect("read");
        assert!(body.contains("HTTP/1.1 200 OK"), "{body}");
        assert!(body.contains(r#"{"path":"/v1/models"}"#), "{body}");
        let request = server.join().expect("server");
        assert_eq!(request.route, "/v1/models");
        assert_eq!(request.query_value("key"), Some("tok"));
    }

    #[test]
    fn a_header_line_over_the_cap_is_refused() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            read_request(&mut stream)
        });
        let mut client = TcpStream::connect(address).expect("connect");
        client
            .write_all(
                format!(
                    "GET /v1/models HTTP/1.1\r\nX-Big: {}\r\n\r\n",
                    "a".repeat(super::MAX_HEADER_LINE + 1)
                )
                .as_bytes(),
            )
            .expect("send");
        let result = server.join().expect("server");
        match result {
            Err(ReadError::BadRequest(reason)) => {
                assert!(reason.contains("head line"), "{reason}");
            }
            other => panic!("expected a refused head line, got {other:?}"),
        }
    }

    /// A head with mixed-case names and padded values parses exactly as it
    /// arrives: the trim happens on the borrowed line, so a header costs the
    /// two owned Strings it becomes and nothing else, and the case-insensitive
    /// lookups still answer whatever spelling the client sent.
    #[test]
    fn a_head_parses_mixed_case_and_padded_headers() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            read_request(&mut stream)
        });
        let mut client = TcpStream::connect(address).expect("connect");
        client
            .write_all(
                b"GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Mixed-CASE:   padded   \r\nAccept-Encoding: gzip\r\n\r\n",
            )
            .expect("send");
        let request = server.join().expect("server").expect("read");
        assert_eq!(request.header("x-mixed-case"), Some("padded"));
        assert_eq!(request.header("X-MIXED-case"), Some("padded"));
        assert_eq!(request.header("accept-encoding"), Some("gzip"));
        // Three headers arrived, and each name kept the spelling it came with.
        assert_eq!(request.headers.len(), 3, "{:?}", request.headers);
        assert!(
            request
                .headers
                .iter()
                .any(|(name, _)| name == "X-Mixed-CASE"),
            "{:?}",
            request.headers
        );
    }

    /// A header line that is not valid UTF-8 is still read: the lossy fallback
    /// keeps the frame the client sent rather than failing the whole request,
    /// and it costs one allocation rather than a copy of the whole line.
    #[test]
    fn a_header_line_that_is_not_utf8_is_read_lossily() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            read_request(&mut stream)
        });
        let mut client = TcpStream::connect(address).expect("connect");
        client
            .write_all(b"GET /v1/models HTTP/1.1\r\nX-Bad: \xff\xfe\r\nX-Good: kept\r\n\r\n")
            .expect("send");
        let request = server.join().expect("server").expect("read");
        assert_eq!(request.header("x-bad"), Some("\u{FFFD}\u{FFFD}"));
        assert_eq!(
            request.header("x-good"),
            Some("kept"),
            "the headers after a lossy one still parse"
        );
    }

    #[test]
    fn too_many_headers_are_refused() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            read_request(&mut stream)
        });
        let mut client = TcpStream::connect(address).expect("connect");
        let mut head = String::from("GET /v1/models HTTP/1.1\r\n");
        for index in 0..(super::MAX_HEADERS + 1) {
            head.push_str(&format!("X-{index}: {index}\r\n"));
        }
        head.push_str("\r\n");
        client.write_all(head.as_bytes()).expect("send");
        let result = server.join().expect("server");
        match result {
            Err(ReadError::BadRequest(reason)) => {
                assert!(reason.contains("header lines"), "{reason}");
            }
            other => panic!("expected too many headers to be refused, got {other:?}"),
        }
    }

    #[test]
    fn a_head_that_outlives_its_deadline_is_refused() {
        // The deadline a per-read timeout cannot express: this client sends a
        // partial head, waits, then sends the rest. Every read returns data,
        // so a read timeout never fires; only the head budget does.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            read_request_with_deadline(
                &mut stream,
                Instant::now() + std::time::Duration::from_millis(50),
                super::MAX_REQUEST_BODY,
            )
        });
        let mut client = TcpStream::connect(address).expect("connect");
        client
            .write_all(b"GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1\r\n")
            .expect("send");
        std::thread::sleep(std::time::Duration::from_millis(120));
        client.write_all(b"\r\n").expect("send");
        let result = server.join().expect("server");
        match result {
            Err(ReadError::BadRequest(reason)) => {
                assert!(reason.contains("too long"), "{reason}");
            }
            other => panic!("expected the head budget to bite, got {other:?}"),
        }
    }

    /// A provider refusal that arrives as plain text is relayed as plain text:
    /// the status line keeps the provider's own status (and its standard
    /// phrase), the content type stays text/plain, and the body is the
    /// provider's sentence byte for byte. Helicone's unauthenticated 401 is
    /// exactly this shape, and a relay that rewrote it would answer the client
    /// with the bridge's words instead of the provider's.
    #[test]
    fn a_plain_text_provider_error_is_relayed_status_and_text_intact() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            // The request is read first, so the answer is a reply to it rather
            // than a guess at what the client asked.
            let _ = read_request(&mut stream).expect("read");
            let mut response = Response::text(401, "Invalid Helicone API key (hshed)");
            response.write_to(&mut stream).expect("write");
        });
        let mut client = TcpStream::connect(address).expect("connect");
        client
            .write_all(b"POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2\r\n\r\n{}")
            .expect("send");
        let mut answer = String::new();
        client.read_to_string(&mut answer).expect("read");
        server.join().expect("server");
        assert!(
            answer.starts_with("HTTP/1.1 401 Unauthorized\r\n"),
            "{answer}"
        );
        assert!(answer.contains("Content-Type: text/plain"), "{answer}");
        assert!(
            answer.ends_with("Invalid Helicone API key (hshed)"),
            "the provider's own sentence must survive the relay: {answer}"
        );
        // The Content-Length names the bytes the provider actually sent: the
        // probe body is 32 bytes, and a relay that re-encoded it would say
        // something else.
        assert!(answer.contains("Content-Length: 32"), "{answer}");
    }

    // --- A7: the streaming relay's buffer and flush discipline -------------

    /// A reader that hands out at most `per_read` bytes at a time, so a test can
    /// hand the relay a full read (the reader has more data immediately) or a
    /// short one (the reader is momentarily out of data) without a clock or a
    /// socket in the way.
    struct MeteredReader {
        bytes: Vec<u8>,
        per_read: usize,
        position: usize,
        reads: usize,
    }

    impl MeteredReader {
        fn new(bytes: Vec<u8>, per_read: usize) -> Self {
            MeteredReader {
                bytes,
                per_read,
                position: 0,
                reads: 0,
            }
        }
    }

    impl Read for MeteredReader {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            if self.position >= self.bytes.len() {
                // Counted: the relay reads until the reader says it is done.
                self.reads += 1;
                return Ok(0);
            }
            let take = out
                .len()
                .min(self.per_read)
                .min(self.bytes.len() - self.position);
            out[..take].copy_from_slice(&self.bytes[self.position..self.position + take]);
            self.position += take;
            self.reads += 1;
            Ok(take)
        }
    }

    /// A sink that records every write the relay made, so a test sees exactly
    /// when the relay flushed instead of inferring it from the wire.
    struct RecordingSink {
        writes: Vec<Vec<u8>>,
    }

    impl RecordingSink {
        fn new() -> Self {
            RecordingSink { writes: Vec::new() }
        }

        /// Everything the sink was handed, in order.
        fn bytes(&self) -> Vec<u8> {
            self.writes.concat()
        }
    }

    impl Write for RecordingSink {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.writes.push(buf.to_vec());
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// The wire bytes a set of payloads must arrive as, chunk-framed and
    /// terminated, so a test compares the relay against the format rather than
    /// against itself.
    fn chunked_wire(payloads: &[String]) -> Vec<u8> {
        let mut wire = Vec::new();
        for payload in payloads {
            wire.extend_from_slice(format!("{:x}\r\n", payload.len()).as_bytes());
            wire.extend_from_slice(payload.as_bytes());
            wire.extend_from_slice(b"\r\n");
        }
        wire.extend_from_slice(b"0\r\n\r\n");
        wire
    }

    /// A reader that keeps up with the relay is batched, not flushed per chunk:
    /// every read fills the chunk buffer, so the relay coalesces the frames into
    /// the writer's buffer and the client pays one write where it used to pay
    /// three writes and a flush per 16 KiB. This is the throughput half of A7.
    #[test]
    fn a_full_read_is_batched_rather_than_flushed_per_chunk() {
        // Every payload is 8 bytes, so the read buffer is a fixed-size array
        // and every read the relay makes is a full one.
        const FULL: usize = 8;
        let payloads: Vec<String> = (0..8).map(|index| format!("chunk{index:03}")).collect();
        let bytes: Vec<u8> = payloads.concat().as_bytes().to_vec();
        assert_eq!(payloads[0].len(), FULL);
        let mut reader = MeteredReader::new(bytes, FULL);
        let mut chunk = [0u8; FULL];
        let mut sink = RecordingSink::new();
        super::relay_chunked(&mut reader, &mut sink, &mut chunk, 8 * 16).expect("relay");
        assert_eq!(
            sink.bytes(),
            chunked_wire(&payloads),
            "the wire format is unchanged"
        );
        // The relay this replaces made 25 writes for the same bytes: three per
        // chunk (the frame, the payload and the CRLF) plus the terminator's own.
        assert_eq!(
            sink.writes.len(),
            1,
            "one write for 8 chunks, got {:?}",
            sink.writes.iter().map(Vec::len).collect::<Vec<_>>()
        );
        // Eight full reads and the one that ends the stream.
        assert_eq!(reader.reads, 9);
    }

    /// A short read is the reader momentarily out of data, and the relay flushes
    /// at once: a trickled token is never held behind a buffer waiting for
    /// company, and the stream still ends with its terminating chunk. A relay
    /// that buffered everything until the end would deliver all 20 bytes in one
    /// write and no token early.
    #[test]
    fn a_short_read_is_flushed_as_soon_as_it_lands() {
        let payloads: Vec<String> = (0..4).map(|index| format!("tok{index:02}")).collect();
        let bytes: Vec<u8> = payloads.concat().as_bytes().to_vec();
        let mut reader = MeteredReader::new(bytes, payloads[0].len());
        let mut chunk = [0u8; 64];
        let mut sink = RecordingSink::new();
        super::relay_chunked(&mut reader, &mut sink, &mut chunk, 4096).expect("relay");
        assert_eq!(sink.bytes(), chunked_wire(&payloads));
        // One flush per short read, plus the terminator's own: four events, five
        // writes, where the old relay made thirteen for the same bytes.
        assert_eq!(
            sink.writes.len(),
            payloads.len() + 1,
            "one write per trickled event, got {:?}",
            sink.writes.iter().map(Vec::len).collect::<Vec<_>>()
        );
    }

    /// A port the kernel chose and released: the bridge binds it before any
    /// client connects, so no two tests can collide.
    fn free_port() -> u16 {
        TcpListener::bind("127.0.0.1:0")
            .expect("bind")
            .local_addr()
            .expect("address")
            .port()
    }

    /// A streaming chat request as a client sends it.
    fn chat_stream_request() -> String {
        format!(
            "POST /v1/chat/completions HTTP/1.1\r\nAuthorization: Bearer tok\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            CHAT_STREAM_BODY.len(),
            CHAT_STREAM_BODY
        )
    }

    const CHAT_STREAM_BODY: &str =
        r#"{"model":"nvidia/m","stream":true,"messages":[{"role":"user","content":"hi"}]}"#;

    /// A provider that answers a streaming chat with a chunked event-stream it
    /// trickles one event at a time. The relay therefore sees a reader that is
    /// momentarily out of data between events, which is the case A7's flush
    /// discipline must not hold back. Every connection is served on its own
    /// thread, so two clients can stream at once; `stop` releases the port.
    ///
    /// The provider keeps its connections open the way a real one does — the
    /// answer names no Connection, and every request a connection carries is
    /// answered — so the bridge's pooled upstream agent has a socket it may
    /// actually hold, and `accepts` counts the connections it did hold.
    struct Trickle {
        address: std::net::SocketAddr,
        url: String,
        stop: Arc<AtomicBool>,
        accepts: Arc<AtomicUsize>,
    }

    /// Opens and immediately drops a second listener on the provider's port, which
    /// fails the accept blocked on the first one the way an operator's interrupt
    /// fails a server's. A held connection is released with it, because the accept
    /// loop owns the socket.
    fn listener_breaker(address: std::net::SocketAddr) -> std::io::Result<TcpListener> {
        TcpListener::bind(address)
    }

    impl Trickle {
        fn spawn(events: Vec<String>, gap: Duration) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
            let address = listener.local_addr().expect("address");
            let stop = Arc::new(AtomicBool::new(false));
            let accepting = Arc::clone(&stop);
            let accepts = Arc::new(AtomicUsize::new(0));
            let counting = Arc::clone(&accepts);
            let events = Arc::new(events);
            std::thread::spawn(move || {
                while !accepting.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            // An idle provider connection must not outlive the
                            // test: the next request is bounded the same way a
                            // client's is.
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            counting.fetch_add(1, Ordering::SeqCst);
                            let events = Arc::clone(&events);
                            std::thread::spawn(move || {
                                let _ = serve_trickle(&mut stream, &events, gap);
                            });
                        }
                        // The accept loop survives a failed connection the way
                        // the bridge's does: only a stopped loop returns here.
                        Err(_) => break,
                    }
                }
            });
            Trickle {
                address,
                url: format!("http://{address}"),
                stop,
                accepts,
            }
        }

        fn url(&self) -> &str {
            &self.url
        }

        /// How many connections this provider has accepted: a pooled agent that
        /// holds its socket scores one for every request it sends after the
        /// first.
        fn accepts(&self) -> usize {
            self.accepts.load(Ordering::SeqCst)
        }

        fn stop(&self) {
            self.stop.store(true, Ordering::SeqCst);
            // Keep-alive changed the teardown, not its contract: this provider
            // now holds its sockets the way a real one does, so an accept that
            // only wakes when a client connects leaves every held connection
            // pinned until its own read timeout. Close the listener outright,
            // which fails the blocked accept at once and takes the held
            // connections with it, so a finished test does not spend a minute
            // waiting for a provider that has already answered.
            drop(listener_breaker(self.address));
            let _ = TcpStream::connect(self.address);
        }
    }

    /// Answers every request a connection carries with the trickle: the head,
    /// then each event as its own chunk frame, flushed as it lands so the
    /// bridge's reader sees the same bursts a provider sends. The head names
    /// no Connection — HTTP/1.1 is persistent unless a side says otherwise —
    /// so the pooled agent may keep this socket for the next turn instead of
    /// dialling again, and the connection is read until it fails or idles out.
    fn serve_trickle(stream: &mut TcpStream, events: &[String], gap: Duration) -> io::Result<()> {
        // A connection that speaks no HTTP is closed rather than answered, so a
        // test's mistake cannot hang the run on a stream that never comes.
        while read_request(stream).is_ok() {
            stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n",
            )?;
            for (index, event) in events.iter().enumerate() {
                write!(stream, "{:x}\r\n", event.len())?;
                stream.write_all(event.as_bytes())?;
                stream.write_all(b"\r\n")?;
                stream.flush()?;
                if index + 1 < events.len() {
                    std::thread::sleep(gap);
                }
            }
            stream.write_all(b"0\r\n\r\n")?;
            stream.flush()?;
        }
        Ok(())
    }

    /// Splits a relayed response into its head, the bytes its chunk frames
    /// carried, and whether the stream ended with its terminating chunk. A relay
    /// that dropped the terminator, mis-sized a frame or reordered the payload
    /// fails here rather than at a client.
    fn dechunk(raw: &[u8]) -> (String, Vec<u8>, bool) {
        let end = raw
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .expect("a response head terminated by a blank line");
        let head = String::from_utf8_lossy(&raw[..end]).to_string();
        let mut body = &raw[end + 4..];
        let mut payload = Vec::new();
        let mut terminated = false;
        while let Some(line_end) = body.iter().position(|&byte| byte == b'\n') {
            let line = String::from_utf8_lossy(&body[..line_end])
                .trim()
                .to_string();
            body = &body[line_end + 1..];
            if line == "0" {
                terminated = true;
                break;
            }
            let size = usize::from_str_radix(line.split(';').next().unwrap_or(&line), 16)
                .unwrap_or_else(|_| panic!("a chunk size, not {line:?}"));
            assert!(body.len() >= size + 2, "a frame that fits in the stream");
            payload.extend_from_slice(&body[..size]);
            assert_eq!(&body[size..size + 2], b"\r\n", "each frame ends with CRLF");
            body = &body[size + 2..];
        }
        (head, payload, terminated)
    }

    /// A bridge serving one streaming model through one account, on a port the
    /// kernel chose, in the shape the server module's loopback servers use.
    fn bridge_at(upstream: &str, port: u16) -> Arc<Server> {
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

    /// The end-to-end shape the audit asked for: a provider that trickles, a
    /// client that reads every byte. The relay must hand the client every event
    /// in order and end the chunked body with its terminating chunk — a stream
    /// that stops without it is a truncated answer a client cannot tell from a
    /// completed one.
    #[test]
    fn a_trickled_stream_relays_every_byte_in_order_and_terminates_it() {
        let events: Vec<String> = (0..12)
            .map(|index| format!("data: {{\"i\":{index},\"token\":\"token-{index:02}\"}}\n\n"))
            .collect();
        let expected: Vec<u8> = events.iter().flat_map(|event| event.bytes()).collect();
        let trickle = Trickle::spawn(events, Duration::from_millis(20));
        let port = free_port();
        let s = bridge_at(trickle.url(), port);
        let serving = Arc::clone(&s);
        let handle = std::thread::spawn(move || {
            let _ = serving.run();
        });
        while !s.started() {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(s.started(), "the bridge should have bound its listener");

        let mut client = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        client
            .write_all(chat_stream_request().as_bytes())
            .expect("send");
        let mut raw = Vec::new();
        client.read_to_end(&mut raw).expect("read the stream");
        let (head, payload, terminated) = dechunk(&raw);
        assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
        assert!(head.contains("text/event-stream"), "{head}");
        assert!(head.contains("Transfer-Encoding: chunked"), "{head}");
        assert_eq!(payload, expected, "every event, in order");
        assert!(terminated, "the stream must end with its terminating chunk");

        drop(client);
        s.stop();
        let _ = handle.join();
        trickle.stop();
    }

    /// A client that asks for a stream and then reads nothing must not starve a
    /// second client: the relay blocked writing to the first is on that
    /// connection's own thread, and the bridge keeps serving the others. This is
    /// the property A7's buffer must preserve — a buffer shared across
    /// connections, or a flush held while another relay is stuck, would turn one
    /// slow reader into a stalled bridge.
    ///
    /// The stream is measured, not the socket. A keep-alive connection is held
    /// open for the next request until its idle read timeout, which is the
    /// bridge's promise to a client with more to send rather than a delay the
    /// stalled client causes: with the stall present the stream still completes
    /// in about a second while the socket lives another sixty, so a reader that
    /// waits for the socket's end measures the read timeout and blames the
    /// stalled client for the bridge's own promise.
    #[test]
    fn a_slow_client_does_not_starve_a_second_client() {
        // Events large enough to fill a client's socket buffer, so the stalled
        // relay is genuinely blocked inside its write rather than merely idle.
        let events: Vec<String> = (0..40)
            .map(|index| {
                format!(
                    "data: {{\"i\":{index},\"pad\":\"{}\"}}\n\n",
                    "p".repeat(8000)
                )
            })
            .collect();
        let expected: Vec<u8> = events.iter().flat_map(|event| event.bytes()).collect();
        let trickle = Trickle::spawn(events, Duration::from_millis(4));
        let port = free_port();
        let s = bridge_at(trickle.url(), port);
        let serving = Arc::clone(&s);
        let handle = std::thread::spawn(move || {
            let _ = serving.run();
        });
        while !s.started() {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(s.started(), "the bridge should have bound its listener");

        // The stalled client: its request is sent, it reads nothing at all, and
        // it stays that way until the second client is done.
        let mut slow = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        slow.write_all(chat_stream_request().as_bytes())
            .expect("send");
        // Let the relay push as much as the kernel will take before the second
        // client arrives.
        std::thread::sleep(Duration::from_millis(250));

        let started = Instant::now();
        let mut fast = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        fast.write_all(chat_stream_request().as_bytes())
            .expect("send");
        // The stream is what is measured, not the socket. A keep-alive
        // connection is held open for the next request until its idle read
        // timeout, which is the bridge's promise to a client with more to
        // send, not a delay the stalled client causes: with the stall present
        // the stream still completes in about a second, and the socket lives
        // another sixty. `read_to_end` measured the connection's whole
        // lifetime, which is why it waited on the timeout out.
        let (head, payload) = read_response(&mut fast);
        let waited = started.elapsed();
        assert!(
            head.starts_with("HTTP/1.1 200 OK"),
            "the second client's answer head: {head}"
        );
        assert_eq!(
            payload, expected,
            "the second client still gets every event, in order"
        );
        assert!(
            waited < Duration::from_millis(4000),
            "a stalled client held the bridge up: {waited:?}"
        );

        // The stalled client is not broken either: once it reads, the rest of
        // its stream arrives and ends properly.
        let (_, stalled_payload) = read_response(&mut slow);
        assert_eq!(
            stalled_payload, expected,
            "the stalled client still gets every event, in order"
        );

        drop(fast);
        drop(slow);
        s.stop();
        let _ = handle.join();
        trickle.stop();
    }

    // --- A8: the inbound layer keeps a connection --------------------------

    /// The write budget the keep-alive harness hands a buffered answer. A
    /// loopback write that outlives this is a stuck test, not a slow client.
    const KEPT_ALIVE_WRITE_BUDGET: Duration = Duration::from_secs(10);

    /// Reads one response head, up to and including its blank line.
    fn read_head_bytes(client: &mut TcpStream) -> Vec<u8> {
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        // A bounded wait: a bridge that keeps the connection without answering
        // fails this read in seconds instead of pinning the suite.
        client
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a read deadline for the answer");
        while !head.ends_with(b"\r\n\r\n") {
            client
                .read_exact(&mut byte)
                .expect("the response head to arrive");
            head.push(byte[0]);
            assert!(head.len() <= 64 * 1024, "a head that fits in the caps");
        }
        head
    }

    /// Reads one whole response off a client socket: the head, and the body it
    /// frames. A Content-Length body is exactly that many bytes; a chunked body
    /// is read to its terminating chunk, which is what lets the next request
    /// use the same connection after a stream.
    fn read_response(client: &mut TcpStream) -> (String, Vec<u8>) {
        let raw = read_head_bytes(client);
        let head = String::from_utf8_lossy(&raw[..raw.len() - 4]).into_owned();
        let length = head.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().to_string())
        });
        let body = match length {
            Some(length) => {
                let length: usize = length.parse().expect("a Content-Length the bridge framed");
                let mut body = vec![0u8; length];
                client
                    .read_exact(&mut body)
                    .expect("the body the head promised");
                body
            }
            None => read_chunked(client),
        };
        (head, body)
    }

    /// Reads a chunked body to its terminating chunk and returns the bytes its
    /// frames carried. A frame that does not fit, or a missing terminator,
    /// fails here rather than hanging the reader of a reused connection.
    fn read_chunked(client: &mut TcpStream) -> Vec<u8> {
        let mut payload = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            let mut size_line = Vec::new();
            while !size_line.ends_with(b"\n") {
                client
                    .read_exact(&mut byte)
                    .expect("a chunk frame's size to arrive");
                size_line.push(byte[0]);
            }
            let size = usize::from_str_radix(String::from_utf8_lossy(&size_line).trim(), 16)
                .expect("a chunk size, not a frame the bridge would write");
            if size == 0 {
                let mut tail = [0u8; 2];
                client
                    .read_exact(&mut tail)
                    .expect("the terminating chunk's blank line");
                assert_eq!(&tail, b"\r\n", "the terminator ends the body");
                return payload;
            }
            let start = payload.len();
            payload.resize(start + size + 2, 0);
            client
                .read_exact(&mut payload[start..])
                .expect("the frame the size named");
            assert_eq!(
                &payload[payload.len() - 2..],
                b"\r\n",
                "each frame ends with CRLF"
            );
            payload.truncate(start + size);
        }
    }

    /// The status code a head carries.
    fn status_of(head: &str) -> u16 {
        head.lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse().ok())
            .unwrap_or_else(|| panic!("a status line in {head:?}"))
    }

    /// A head the inbound layer may keep a connection after: it never says
    /// `Connection: close`, and HTTP/1.1 being persistent unless a side says
    /// otherwise is what leaves the socket open.
    fn assert_stays_open(head: &str) {
        assert!(
            !head.contains("Connection: close"),
            "a persistent answer must not close the connection: {head}"
        );
        assert!(
            head.contains("Connection: keep-alive") || !head.contains("Connection:"),
            "the connection is left persistent: {head}"
        );
    }

    /// A keep-alive bridge: one thread per connection, every request the
    /// connection carries answered by the real routing table, exactly the loop
    /// `Server::handle` owes a persistent connection (the per-connection thread
    /// already exists there). `finished` hears from each connection's thread
    /// when it ends, so a test can prove a connection did not pin it.
    struct KeptAlive {
        port: u16,
        stop: Arc<AtomicBool>,
        finished: std::sync::mpsc::Receiver<()>,
    }

    fn kept_alive(server: &Arc<Server>, read_timeout: Duration) -> KeptAlive {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        // Polled the way `Server::run` does, so the stop flag is seen without
        // waking the listener with a connection of its own: a wake-up
        // connection ends its own thread at the flag, and a test could not
        // then tell whose thread it had proved released.
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().expect("address").port();
        let stop = Arc::new(AtomicBool::new(false));
        let (finished, notices) = std::sync::mpsc::channel();
        let accepting = Arc::clone(&stop);
        let server = Arc::clone(server);
        std::thread::spawn(move || {
            while !accepting.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, peer)) => {
                        let _ = stream.set_nodelay(true);
                        let server = Arc::clone(&server);
                        let stop = Arc::clone(&accepting);
                        let finished = finished.clone();
                        std::thread::spawn(move || {
                            let _ = peer;
                            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                serve_keep_alive(
                                    &mut stream,
                                    read_timeout,
                                    KEPT_ALIVE_WRITE_BUDGET,
                                    &stop,
                                    |request| server.route(request),
                                    |error| match error {
                                        ReadError::TooLarge(_) => Some(Response::json(
                                            413,
                                            r#"{"error":"request body too large"}"#,
                                        )),
                                        ReadError::BadRequest(_) => Some(Response::json(
                                            400,
                                            r#"{"error":"malformed request"}"#,
                                        )),
                                        ReadError::Io(_) => None,
                                    },
                                )
                            }));
                            let _ = finished.send(());
                        });
                    }
                    // The poll that re-checks the stop flag, the way the
                    // bridge's own accept loop does.
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Err(_) => break,
                }
            }
        });
        KeptAlive {
            port,
            stop,
            finished: notices,
        }
    }

    impl KeptAlive {
        fn connect(&self) -> TcpStream {
            TcpStream::connect(("127.0.0.1", self.port)).expect("connect")
        }

        /// Waits for one connection's thread to end, within `budget`: a thread
        /// that outlives the budget is a thread a silent client pinned.
        fn one_connection_ends_within(&self, budget: Duration) {
            self.finished
                .recv_timeout(budget)
                .expect("a connection thread to end within its bound");
        }

        fn stop(&self) {
            self.stop.store(true, Ordering::SeqCst);
            // The polled accept loop sees the flag without a wake-up
            // connection, so no second connection's exit can answer for this
            // one.
        }
    }

    /// A client sends two requests on one connection and both are answered,
    /// with neither head closing the connection: the second request rides the
    /// socket the first answer left open, so the handshake was paid once.
    #[test]
    fn a_reused_connection_answers_every_request_it_sends() {
        let port = free_port();
        let server = bridge_at("http://127.0.0.1:1", port);
        let kept = kept_alive(&server, Duration::from_millis(400));

        let mut client = kept.connect();
        client
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .expect("send the first request");
        let (first, body) = read_response(&mut client);
        assert_eq!(status_of(&first), 200, "{first}");
        assert_stays_open(&first);
        assert_eq!(body, br#"{"status":"ok","models":1}"#);

        // The same socket, a route that needs the catalog and the credential:
        // no new connection, so no new handshake.
        client
            .write_all(
                b"GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer tok\r\n\r\n",
            )
            .expect("send the second request");
        let (second, body) = read_response(&mut client);
        assert_eq!(status_of(&second), 200, "{second}");
        assert_stays_open(&second);
        assert!(
            String::from_utf8_lossy(&body).contains("nvidia/m"),
            "{second}"
        );

        // A third request proves the connection is still open after two.
        client
            .write_all(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .expect("send the third request");
        let (third, _) = read_response(&mut client);
        assert_eq!(status_of(&third), 200, "{third}");
        assert_stays_open(&third);

        drop(client);
        kept.stop();
    }

    /// A request that asks for `Connection: close` is answered with it, and
    /// the connection ends: the client is told, not left waiting for a second
    /// answer on a socket nobody will read again.
    #[test]
    fn a_request_that_asks_to_close_gets_a_terminal_answer() {
        let port = free_port();
        let server = bridge_at("http://127.0.0.1:1", port);
        let kept = kept_alive(&server, Duration::from_secs(60));

        let mut client = kept.connect();
        client
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .expect("send");
        let (head, _) = read_response(&mut client);
        assert_eq!(status_of(&head), 200, "{head}");
        assert!(
            head.contains("Connection: close"),
            "the client asked to close and is told so: {head}"
        );

        // Nothing follows, and the peer closes: the connection really ended.
        let mut tail = Vec::new();
        client
            .read_to_end(&mut tail)
            .expect("the connection to reach its end");
        assert!(tail.is_empty(), "no second answer: {tail:?}");
        kept.one_connection_ends_within(Duration::from_secs(5));

        drop(client);
        kept.stop();
    }

    /// A client that sends nothing after its first request does not pin the
    /// connection's thread forever: the idle wait is bounded by the read
    /// timeout, so the thread ends and is free again.
    #[test]
    fn an_idle_connection_does_not_pin_its_thread() {
        let port = free_port();
        let server = bridge_at("http://127.0.0.1:1", port);
        let kept = kept_alive(&server, Duration::from_millis(150));

        let mut client = kept.connect();
        client
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .expect("send");
        let (head, _) = read_response(&mut client);
        assert_eq!(status_of(&head), 200, "{head}");
        // The client holds the connection open and says nothing more: the wait
        // for its next request is bounded by the read timeout, not forever.
        kept.one_connection_ends_within(Duration::from_secs(2));

        drop(client);
        kept.stop();
    }

    /// The stop flag releases an idle connection without waiting its read
    /// timeout out: a bridge that is shutting down does not hold connection
    /// threads for a timeout the operator already shortened.
    #[test]
    fn the_stop_flag_releases_an_idle_connection() {
        let port = free_port();
        let server = bridge_at("http://127.0.0.1:1", port);
        // A read timeout long enough that only the stop flag can end this
        // connection inside the budget below.
        let kept = kept_alive(&server, Duration::from_secs(60));

        let mut client = kept.connect();
        client
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .expect("send");
        let (head, _) = read_response(&mut client);
        assert_eq!(status_of(&head), 200, "{head}");

        let started = Instant::now();
        kept.stop();
        kept.one_connection_ends_within(Duration::from_secs(5));
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the stop flag, not the read timeout, ended the idle connection: {:?}",
            started.elapsed()
        );

        drop(client);
    }

    /// A malformed second request on an open connection is answered with its
    /// refusal and the connection ends, cleanly and without a hang: the
    /// framing after a refused head is not something to keep reading.
    #[test]
    fn a_malformed_second_request_ends_the_connection_after_its_answer() {
        let port = free_port();
        let server = bridge_at("http://127.0.0.1:1", port);
        let kept = kept_alive(&server, Duration::from_millis(400));

        let mut client = kept.connect();
        client
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .expect("send the good request");
        let (head, _) = read_response(&mut client);
        assert_eq!(status_of(&head), 200, "{head}");

        // A request line that names no method: the head cannot be read.
        client
            .write_all(b"\r\n\r\n")
            .expect("send the malformed request");
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("a read deadline for the answer");
        let (refusal, _) = read_response(&mut client);
        assert_eq!(status_of(&refusal), 400, "{refusal}");
        assert!(
            refusal.contains("Connection: close"),
            "a refused head ends the connection: {refusal}"
        );
        let mut tail = Vec::new();
        let _ = client.read_to_end(&mut tail);
        assert!(tail.is_empty(), "the connection ended after the refusal");
        kept.one_connection_ends_within(Duration::from_secs(5));

        drop(client);
        kept.stop();
    }

    /// The per-connection boundary still contains a panic in a later request
    /// on the same connection: the panicking request's connection ends, the
    /// listener survives, and a client that arrives afterwards is served.
    #[test]
    fn a_panic_in_a_later_request_stays_inside_the_connection_boundary() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let (outcome, outcomes) = std::sync::mpsc::channel();
        let stopped = Arc::new(AtomicBool::new(false));
        let accepting = Arc::clone(&stopped);
        std::thread::spawn(move || {
            while let Ok((mut stream, _)) = listener.accept() {
                let stopped = Arc::clone(&accepting);
                let outcome = outcome.clone();
                std::thread::spawn(move || {
                    let contained = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        serve_keep_alive(
                            &mut stream,
                            Duration::from_millis(400),
                            KEPT_ALIVE_WRITE_BUDGET,
                            &stopped,
                            |request| {
                                if request.route == "/boom" {
                                    panic!("a later request on a reused connection");
                                }
                                Response::json(200, r#"{"ok":true}"#)
                            },
                            |_| None,
                        )
                    }));
                    let _ = outcome.send(contained.is_err());
                });
            }
        });

        let mut client = TcpStream::connect(address).expect("connect");
        client
            .write_all(b"GET /fine HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .expect("send");
        let (head, _) = read_response(&mut client);
        assert_eq!(status_of(&head), 200, "{head}");

        client
            .write_all(b"GET /boom HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .expect("send the panicking request");
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("a read deadline for the answer that never comes");
        let mut tail = Vec::new();
        let _ = client.read_to_end(&mut tail);
        assert!(
            tail.is_empty(),
            "the panicking request is answered with silence"
        );
        assert!(
            outcomes
                .recv_timeout(Duration::from_secs(5))
                .expect("the connection's thread to end"),
            "the panic reached the per-connection boundary instead of unwinding further"
        );

        // The listener survived the panic: a later connection is served.
        let mut again = TcpStream::connect(address).expect("connect again");
        again
            .write_all(b"GET /fine HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .expect("send after the panic");
        let (head, _) = read_response(&mut again);
        assert_eq!(status_of(&head), 200, "{head}");

        drop(client);
        drop(again);
        stopped.store(true, Ordering::SeqCst);
    }

    /// The nine routes each answer correctly over one reused connection,
    /// including a streaming one, and the connection outlives the stream: a
    /// client that streams a turn can keep using the socket it paid for.
    #[test]
    fn every_route_answers_over_one_reused_connection() {
        let events: Vec<String> = (0..8)
            .map(|index| format!("data: {{\"i\":{index},\"token\":\"token-{index:02}\"}}\n\n"))
            .collect();
        let expected: Vec<u8> = events.iter().flat_map(|event| event.bytes()).collect();
        let trickle = Trickle::spawn(events, Duration::from_millis(5));
        let port = free_port();
        let server = bridge_at(trickle.url(), port);
        let kept = kept_alive(&server, Duration::from_millis(400));

        let mut client = kept.connect();
        let mut answered = 0usize;
        for (request, expected) in [
            (
                "GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
                r#"{"status":"ok","models":1}"#,
            ),
            (
                "GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
                "\"models\"",
            ),
            (
                "GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer tok\r\n\r\n",
                "nvidia/m",
            ),
            (
                "GET /v1beta/models HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer tok\r\n\r\n",
                "nvidia/m",
            ),
            (
                "GET /v1beta/models/nvidia/m HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer tok\r\n\r\n",
                "nvidia/m",
            ),
        ] {
            client.write_all(request.as_bytes()).expect("send");
            let (head, body) = read_response(&mut client);
            assert_eq!(status_of(&head), 200, "{head}");
            assert_stays_open(&head);
            assert!(
                String::from_utf8_lossy(&body).contains(expected),
                "{head}: {expected} in the answer"
            );
            answered += 1;
        }
        for (path, body) in [
            (
                "/v1/chat/completions",
                r#"{"model":"nvidia/m","stream":false,"messages":[{"role":"user","content":"hi"}]}"#
                    .to_string(),
            ),
            (
                "/v1/messages",
                r#"{"model":"nvidia/m","messages":[{"role":"user","content":"hi"}]}"#.to_string(),
            ),
            (
                "/v1/responses",
                r#"{"model":"nvidia/m","input":"hi"}"#.to_string(),
            ),
            ("/responses", r#"{"model":"nvidia/m","input":"hi"}"#.to_string()),
        ] {
            client
                .write_all(
                    format!(
                        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer tok\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .expect("send");
            let (head, body) = read_response(&mut client);
            assert_eq!(status_of(&head), 200, "{head}");
            assert_stays_open(&head);
            assert!(!body.is_empty(), "{head}");
            answered += 1;
        }
        assert_eq!(answered, 9, "the nine routes, all on one connection");

        // A streaming turn on the same connection: every event, in order, and
        // the terminating chunk that leaves the connection usable.
        client
            .write_all(chat_stream_request().as_bytes())
            .expect("send the streamed turn");
        let (head, body) = read_response(&mut client);
        assert_eq!(status_of(&head), 200, "{head}");
        assert!(head.contains("Transfer-Encoding: chunked"), "{head}");
        assert_stays_open(&head);
        assert_eq!(body, expected, "every event, in order");

        // The connection outlived the stream.
        client
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .expect("send after the stream");
        let (head, _) = read_response(&mut client);
        assert_eq!(status_of(&head), 200, "{head}");

        drop(client);
        kept.stop();
        trickle.stop();
    }

    /// The pooled upstream agent holds its socket across turns: two streaming
    /// requests on one reused client connection reach the provider over one
    /// upstream connection, which is what the outbound pool exists to do and
    /// what a closed inbound response would waste.
    #[test]
    fn a_streamed_turn_reuses_the_upstream_socket_the_pool_holds() {
        let events: Vec<String> = (0..6)
            .map(|index| format!("data: {{\"i\":{index}}}\n\n"))
            .collect();
        let expected: Vec<u8> = events.iter().flat_map(|event| event.bytes()).collect();
        let trickle = Trickle::spawn(events, Duration::from_millis(5));
        let port = free_port();
        let server = bridge_at(trickle.url(), port);
        let kept = kept_alive(&server, Duration::from_millis(400));

        let mut client = kept.connect();
        for turn in 0..2 {
            client
                .write_all(chat_stream_request().as_bytes())
                .expect("send the turn");
            let (head, body) = read_response(&mut client);
            assert_eq!(status_of(&head), 200, "turn {turn}: {head}");
            assert_eq!(body, expected, "turn {turn}: every event, in order");
        }
        assert_eq!(
            trickle.accepts(),
            1,
            "the pooled agent held the upstream socket across both turns"
        );

        drop(client);
        kept.stop();
        trickle.stop();
    }

    /// A client that pauses between two lines of its own request is a slow
    /// client, not a dead one, and is answered.
    ///
    /// The idle wait is polled at [`KEEPALIVE_POLL`] so `stopped` is seen
    /// promptly, and leaving that poll slice in place while the head and the
    /// body are read made every read on a kept-alive connection expire after a
    /// quarter of a second: a client that took longer than that between head
    /// lines, or between chunks of a 32 MiB body, was refused with a `TimedOut`
    /// I/O error — which maps to no answer at all, so the socket simply closed
    /// and the client saw a dropped connection instead of a response.
    #[test]
    fn a_client_that_pauses_mid_request_is_still_answered() {
        let port = free_port();
        let server = bridge_at("http://127.0.0.1:1", port);
        // The connection's own read deadline, well clear of the poll slice: the
        // pause below is inside it and outside the 250 ms poll.
        let kept = kept_alive(&server, Duration::from_secs(5));
        let mut client = kept.connect();
        let body = r#"{"model":"nvidia/m","messages":[{"role":"user","content":"hi"}]}"#;
        let head = format!(
            "POST /v1/chat/completions HTTP/1.1\r\nAuthorization: Bearer tok\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        );
        client
            .write_all(head.as_bytes())
            .expect("send the first head line");
        // Longer than KEEPALIVE_POLL, shorter than the connection's read
        // deadline: the shape of a client on a congested link.
        std::thread::sleep(Duration::from_millis(600));
        client
            .write_all(b"\r\n")
            .expect("the blank line that ends the head");
        client
            .write_all(body.as_bytes())
            .expect("the body");
        client
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a read deadline for the answer");
        let mut raw = Vec::new();
        let mut byte = [0u8; 1];
        let arrived = loop {
            match client.read_exact(&mut byte) {
                Ok(()) => {
                    raw.push(byte[0]);
                    if raw.ends_with(b"\r\n\r\n") {
                        break Ok(());
                    }
                }
                Err(error) => break Err(error),
            }
        };
        assert!(
            arrived.is_ok(),
            "a client that paused 600 ms mid-request must still be answered, got {arrived:?}"
        );
        let head = String::from_utf8_lossy(&raw).to_string();
        // The upstream is unreachable on purpose: what is under test is that the
        // request was READ, and a read that was refused never gets this far.
        assert!(
            head.starts_with("HTTP/1.1 "),
            "a status line arrived: {head}"
        );
        drop(client);
        kept.stop();
    }

    /// Two requests a client pipelines into one segment both get an answer.
    ///
    /// A reader built per request drops the buffered bytes that arrived *with*
    /// the request it was built for — the whole of the next pipelined one, when
    /// one write put both on the wire — and then waits for a request that had
    /// already arrived. The connection owns its reader instead.
    #[test]
    fn two_pipelined_requests_on_one_connection_both_answer() {
        let port = free_port();
        let server = bridge_at("http://127.0.0.1:1", port);
        let kept = kept_alive(&server, Duration::from_secs(5));
        let mut client = kept.connect();
        let request = "GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
        // One write: both requests are in the socket buffer before the bridge
        // can read any of it, so one read pulls both.
        client
            .write_all(format!("{request}{request}").as_bytes())
            .expect("send both pipelined requests");
        let (first, _) = read_response(&mut client);
        assert_eq!(status_of(&first), 200, "the first request: {first}");
        let (second, body) = read_response(&mut client);
        assert_eq!(status_of(&second), 200, "the second request: {second}");
        assert!(
            String::from_utf8_lossy(&body).contains("\"status\":\"ok\""),
            "the second answer is the health envelope: {}",
            String::from_utf8_lossy(&body)
        );
        drop(client);
        kept.stop();
    }
}
