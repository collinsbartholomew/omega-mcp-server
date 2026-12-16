//! Logger middleware.
//!
//! Mirrors Go `LoggerMiddleware` in `omega/internal/middleware/middleware.go`:
//! logs each request with method, path, status, duration, remote IP and user
//! agent. Without a logging crate this writes one line to stderr per request.

use std::time::Instant;

use crate::http::{Handler, Request, ResponseWriter, StatusCode, client_ip};

/// Wraps `next` so every request is logged after it completes.
pub struct LoggerMiddleware<H> {
    next: H,
}

impl<H: Handler> LoggerMiddleware<H> {
    pub fn new(next: H) -> Self {
        Self { next }
    }
}

impl<H: Handler> Handler for LoggerMiddleware<H> {
    fn serve(&self, req: &Request, res: &mut dyn ResponseWriter) {
        let start = Instant::now();
        let mut wrapped = WrappedWriter::new(res);

        self.next.serve(req, wrapped.inner());

        let duration = start.elapsed();
        let status = wrapped.status_code().unwrap_or(StatusCode::OK).as_u16();
        eprintln!(
            "req method={} path={} status={} duration_ms={} remote_ip={} user_agent={}",
            req.method,
            req.path,
            status,
            duration.as_millis(),
            client_ip(req),
            req.user_agent
        );
    }
}

/// Captures the status code written through a `ResponseWriter`.
struct WrappedWriter<'a> {
    inner: &'a mut dyn ResponseWriter,
    status_code: Option<StatusCode>,
    wrote_header: bool,
}

impl<'a> WrappedWriter<'a> {
    fn new(inner: &'a mut dyn ResponseWriter) -> Self {
        Self {
            inner,
            status_code: None,
            wrote_header: false,
        }
    }

    fn inner(&mut self) -> &mut dyn ResponseWriter {
        self
    }

    fn status_code(&self) -> Option<StatusCode> {
        self.status_code
    }
}

impl<'a> ResponseWriter for WrappedWriter<'a> {
    fn header(&mut self) -> &mut crate::http::HeaderMap {
        self.inner.header()
    }

    fn write_header(&mut self, code: StatusCode) {
        if !self.wrote_header {
            self.wrote_header = true;
            self.status_code = Some(code);
        }
        self.inner.write_header(code);
    }

    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if !self.wrote_header {
            self.write_header(StatusCode::OK);
        }
        self.inner.write(buf)
    }

    fn status_code(&self) -> Option<StatusCode> {
        self.status_code
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Recorder;

    #[test]
    fn logger_delegates_to_inner_and_forwards_status() {
        let inner = |_req: &Request, res: &mut dyn ResponseWriter| {
            res.write_header(StatusCode::OK);
            let _ = res.write(b"ok");
        };
        let mw = LoggerMiddleware::new(inner);
        let req = Request {
            method: "GET".to_string(),
            path: "/items".to_string(),
            remote_addr: "10.0.0.1:54321".to_string(),
            user_agent: "t/1.0".to_string(),
            ..Request::default()
        };
        let mut r = Recorder::new();
        mw.serve(&req, &mut r);
        assert_eq!(r.code(), 200, "status must pass through the wrapped writer");
        assert_eq!(
            r.body_string(),
            "ok",
            "body must pass through the wrapped writer"
        );
    }
}
