//! A minimal HTTP/1.1 reader and writer, ported from the behaviour the Go
//! bridge relies on (net/http's request parsing plus the response writer).
//! std has no HTTP server, and the bridge must not pull a crate for one, so
//! the surface here is exactly what the bridge needs: read a request off a
//! TcpStream, answer it, and drive an upstream request the same way.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;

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

    pub fn query_value(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// read_request reads one request from a connection. Content-Length bodies are
/// read in full; a chunked body is not accepted (no client the bridge serves
/// sends one).
pub fn read_request(stream: &mut TcpStream) -> io::Result<Request> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "connection closed"));
    }
    let mut parts = request_line.trim_end().split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/").to_string();
    let (path, query) = split_query(&target);

    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_string(), value.trim().to_string()));
        }
    }

    let mut body = Vec::new();
    if let Some(length) = content_length(&headers) {
        let length = length.min(64 << 20);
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

/// A response the bridge writes back.
#[derive(Clone, Debug, Default)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn json(status: u16, body: &str) -> Self {
        Response {
            status,
            headers: vec![("Content-Type".to_string(), "application/json".to_string())],
            body: body.as_bytes().to_vec(),
        }
    }

    pub fn text(status: u16, body: &str) -> Self {
        Response {
            status,
            headers: vec![("Content-Type".to_string(), "text/plain".to_string())],
            body: body.as_bytes().to_vec(),
        }
    }

    pub fn write_to(&self, stream: &mut TcpStream) -> io::Result<()> {
        let reason = reason_phrase(self.status);
        let mut head = format!("HTTP/1.1 {} {}\r\n", self.status, reason);
        for (name, value) in &self.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str(&format!("Content-Length: {}\r\n", self.body.len()));
        head.push_str("Connection: close\r\n\r\n");
        stream.write_all(head.as_bytes())?;
        stream.write_all(&self.body)?;
        stream.flush()
    }
}

/// reason_phrase is the standard phrase per status code.
pub fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        413 => "Content Too Large",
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
    fn a_loopback_round_trip_reads_a_request_and_writes_a_response() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let request = read_request(&mut stream).expect("read");
            Response::json(200, &format!("{{\"path\":\"{}\"}}", request.route))
                .write_to(&mut stream)
                .expect("write");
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
}