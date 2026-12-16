//! Request ID middleware.
//!
//! Mirrors Go `RequestIDMiddleware` in `omega/internal/middleware/middleware.go`:
//! propagates an incoming `X-Request-ID` or generates one, echoes it on the
//! response, and makes it available to downstream handlers.

use crate::http::{Handler, Request};

static REQUEST_ID_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn generate_request_id() -> String {
    let n = REQUEST_ID_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("req-{:x}", n)
}

const REQUEST_ID_HEADER: &str = "X-Request-ID";

/// Wraps `next` so every request carries a request ID.
pub struct RequestIdMiddleware<H> {
    next: H,
}

impl<H: Handler> RequestIdMiddleware<H> {
    pub fn new(next: H) -> Self {
        Self { next }
    }
}

/// Go spelling of [`RequestIdMiddleware`] (`RequestIDMiddleware` in the Go
/// source).
pub type RequestIDMiddleware<H> = RequestIdMiddleware<H>;

impl<H: Handler> Handler for RequestIdMiddleware<H> {
    fn serve(&self, req: &Request, res: &mut dyn crate::http::ResponseWriter) {
        let request_id = match req.header.get(REQUEST_ID_HEADER).filter(|v| !v.is_empty()) {
            Some(v) => v.to_string(),
            None => generate_request_id(),
        };

        res.header().set(REQUEST_ID_HEADER, &request_id);

        self.next.serve(req, res);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{Recorder, StatusCode};

    #[test]
    fn propagates_incoming_request_id() {
        let next = |_req: &Request, res: &mut dyn crate::http::ResponseWriter| {
            res.write_header(StatusCode::OK);
            let _ = res.write(b"ok");
        };
        let mw = RequestIdMiddleware::new(next);
        let mut res = Recorder::new();
        let mut req = Request::default();
        req.header.set(REQUEST_ID_HEADER, "my-id");
        mw.serve(&req, &mut res);
        assert_eq!(res.header.get(REQUEST_ID_HEADER), Some("my-id"));
        assert_eq!(res.code(), 200);
    }

    #[test]
    fn generates_request_id_when_missing() {
        let next = |_req: &Request, res: &mut dyn crate::http::ResponseWriter| {
            res.write_header(StatusCode::OK);
            let _ = res.write(b"ok");
        };
        let mw = RequestIdMiddleware::new(next);
        let mut res = Recorder::new();
        let req = Request::default();
        mw.serve(&req, &mut res);
        assert!(res.header.get(REQUEST_ID_HEADER).is_some());
        let id = res.header.get(REQUEST_ID_HEADER).unwrap();
        assert!(!id.is_empty());
        assert!(id.starts_with("req-"));
    }
}
