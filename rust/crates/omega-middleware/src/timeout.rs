//! Timeout middleware.
//!
//! Mirrors Go `TimeoutMiddleware` in `omega/internal/middleware/middleware.go`:
//! wraps the inner handler with a deadline and answers `504 Gateway Timeout`
//! when the handler does not complete in time.
//!
//! Because this crate is synchronous (no async runtime), the deadline is
//! enforced by running the inner handler on a worker thread that writes into
//! an in-memory buffer; on success the buffered response is replayed to the
//! real writer, and on timeout a `504` is written instead.

use std::io;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::http::{Handler, HeaderMap, Request, ResponseWriter, StatusCode};

/// A `ResponseWriter` that captures status, headers and body in memory so it
/// can be sent across a thread boundary.
#[derive(Clone, Debug, Default)]
struct Buffered {
    status_code: Option<StatusCode>,
    header: HeaderMap,
    body: Vec<u8>,
    wrote_header: bool,
}

impl Buffered {
    fn new() -> Self {
        Self::default()
    }
}

impl ResponseWriter for Buffered {
    fn header(&mut self) -> &mut HeaderMap {
        &mut self.header
    }

    fn write_header(&mut self, code: StatusCode) {
        if self.wrote_header {
            return;
        }
        self.wrote_header = true;
        self.status_code = Some(code);
    }

    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if !self.wrote_header {
            self.write_header(StatusCode::OK);
        }
        self.body.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn status_code(&self) -> Option<StatusCode> {
        self.status_code
    }
}

/// Wraps `next` with a timeout.
pub struct TimeoutMiddleware<H> {
    next: H,
    timeout: Duration,
}

impl<H: Handler + Clone + Send + Sync> TimeoutMiddleware<H> {
    pub fn new(timeout: Duration, next: H) -> Self {
        Self { next, timeout }
    }
}

impl<H: Handler + Clone + Send + Sync + 'static> Handler for TimeoutMiddleware<H> {
    fn serve(&self, req: &Request, res: &mut dyn ResponseWriter) {
        let (tx, rx) = mpsc::channel();
        let next = self.next.clone();
        let req = req.clone();
        let worker = thread::spawn(move || {
            let mut buffered = Buffered::new();
            next.serve(&req, &mut buffered);
            let _ = tx.send(buffered);
        });

        match rx.recv_timeout(self.timeout) {
            Ok(buffered) => {
                if let Some(code) = buffered.status_code {
                    res.write_header(code);
                }
                for (k, v) in buffered.header.iter() {
                    res.header().set(k, v);
                }
                let _ = res.write(&buffered.body);
                let _ = worker.join();
            }
            Err(_) => {
                // The handler did not complete in time: stop waiting (the
                // worker thread is detached) and answer with a 504.
                std::mem::forget(worker);
                res.header().set("Content-Type", "application/json");
                res.write_header(StatusCode::GatewayTimeout);
                let _ = res.write(r#"{"error":"request timeout"}"#.as_bytes());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Recorder;

    #[test]
    fn completes_within_timeout() {
        let mw = TimeoutMiddleware::new(
            Duration::from_secs(5),
            |_req: &Request, res: &mut dyn ResponseWriter| {
                res.write_header(StatusCode::OK);
                let _ = res.write(b"ok");
            },
        );
        let mut res = Recorder::new();
        let req = Request::default();
        mw.serve(&req, &mut res);
        assert_eq!(res.code(), 200);
        assert_eq!(res.body_string(), "ok");
    }
}
