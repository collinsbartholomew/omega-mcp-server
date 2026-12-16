//! CORS middleware.
//!
//! Mirrors Go `CORSMiddleware` in `omega/internal/middleware/middleware.go`.

use std::collections::HashMap;

use crate::http::{Handler, Request, ResponseWriter, StatusCode};

/// CORS middleware with configurable allowed origins, methods and headers.
pub struct CorsMiddleware<H> {
    next: H,
    allowed_origins: HashMap<String, ()>,
    allow_all: bool,
    allowed_methods: Vec<String>,
    allowed_headers: Vec<String>,
    expose_headers: Vec<String>,
    allow_credentials: bool,
    max_age: Option<u64>,
}

impl<H: Handler> CorsMiddleware<H> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        next: H,
        origins: Vec<String>,
        allow_all: bool,
        methods: Vec<String>,
        headers: Vec<String>,
        expose: Vec<String>,
        allow_credentials: bool,
        max_age: i32,
    ) -> Self {
        let mut allowed_origins = HashMap::new();
        for o in origins {
            allowed_origins.insert(o, ());
        }
        Self {
            next,
            allowed_origins,
            allow_all,
            allowed_methods: methods,
            allowed_headers: headers,
            expose_headers: expose,
            allow_credentials,
            max_age: if max_age > 0 {
                Some(max_age as u64)
            } else {
                None
            },
        }
    }
}

/// Go-spelling constructor of [`CorsMiddleware`] (`NewCORSMiddleware` in the
/// Go source).
#[allow(non_snake_case, clippy::too_many_arguments)]
pub fn NewCORSMiddleware<H: Handler>(
    next: H,
    origins: Vec<String>,
    allow_all: bool,
    methods: Vec<String>,
    headers: Vec<String>,
    expose: Vec<String>,
    allow_credentials: bool,
    max_age: i32,
) -> CorsMiddleware<H> {
    CorsMiddleware::new(
        next,
        origins,
        allow_all,
        methods,
        headers,
        expose,
        allow_credentials,
        max_age,
    )
}

impl<H: Handler> Handler for CorsMiddleware<H> {
    fn serve(&self, req: &Request, res: &mut dyn ResponseWriter) {
        let origin = req.header.get("Origin").unwrap_or("");

        let allow_origin = if self.allow_all {
            Some("*")
        } else if !origin.is_empty() && self.allowed_origins.contains_key(origin) {
            Some(origin)
        } else {
            None
        };

        if let Some(origin) = allow_origin {
            res.header().set("Access-Control-Allow-Origin", origin);
        }

        if self.allow_credentials {
            res.header().set("Access-Control-Allow-Credentials", "true");
        }

        if !self.allowed_methods.is_empty() {
            res.header().set(
                "Access-Control-Allow-Methods",
                &self.allowed_methods.join(", "),
            );
        }

        if !self.allowed_headers.is_empty() {
            res.header().set(
                "Access-Control-Allow-Headers",
                &self.allowed_headers.join(", "),
            );
        }

        if !self.expose_headers.is_empty() {
            res.header().set(
                "Access-Control-Expose-Headers",
                &self.expose_headers.join(", "),
            );
        }

        if let Some(max_age) = self.max_age {
            res.header()
                .set("Access-Control-Max-Age", &max_age.to_string());
        }

        if req.method == "OPTIONS" && !origin.is_empty() {
            res.write_header(StatusCode::NoContent);
            return;
        }

        self.next.serve(req, res);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Recorder;

    #[test]
    fn allow_all_star_and_preflight() {
        let mw = CorsMiddleware::new(
            |_req: &Request, res: &mut dyn ResponseWriter| {
                res.write_header(StatusCode::OK);
                let _ = res.write(b"ok");
            },
            Vec::new(),
            true,
            vec!["GET".to_string(), "POST".to_string()],
            vec!["Content-Type".to_string()],
            vec![],
            true,
            600,
        );
        // Preflight OPTIONS with an origin.
        let mut req = Request {
            method: "OPTIONS".to_string(),
            ..Request::default()
        };
        req.header.set("Origin", "https://example.com");
        let mut res = Recorder::new();
        mw.serve(&req, &mut res);
        assert_eq!(res.code(), 204);
        assert_eq!(res.header.get("Access-Control-Allow-Origin"), Some("*"));
        assert_eq!(
            res.header.get("Access-Control-Allow-Credentials"),
            Some("true")
        );
        assert_eq!(
            res.header.get("Access-Control-Allow-Methods"),
            Some("GET, POST")
        );
        assert_eq!(res.header.get("Access-Control-Max-Age"), Some("600"));
    }

    #[test]
    fn specific_origin_not_allow_all() {
        let mw = CorsMiddleware::new(
            |_req: &Request, res: &mut dyn ResponseWriter| {
                res.write_header(StatusCode::OK);
                let _ = res.write(b"ok");
            },
            vec!["https://example.com".to_string()],
            false,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            false,
            0,
        );
        let mut req = Request::default();
        req.header.set("Origin", "https://example.com");
        let mut res = Recorder::new();
        mw.serve(&req, &mut res);
        assert_eq!(res.code(), 200);
        assert_eq!(
            res.header.get("Access-Control-Allow-Origin"),
            Some("https://example.com")
        );

        // A non-registered origin gets no CORS header.
        let mut req2 = Request::default();
        req2.header.set("Origin", "https://evil.com");
        let mut res2 = Recorder::new();
        mw.serve(&req2, &mut res2);
        assert_eq!(res2.code(), 200);
        assert!(res2.header.get("Access-Control-Allow-Origin").is_none());
    }

    #[test]
    fn new_cors_middleware_matches_the_struct_constructor() {
        let a = CorsMiddleware::new(
            |_req: &Request, res: &mut dyn ResponseWriter| {
                res.write_header(StatusCode::OK);
                let _ = res.write(b"ok");
            },
            vec!["https://example.com".to_string()],
            false,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            false,
            0,
        );
        let b = NewCORSMiddleware(
            |_req: &Request, res: &mut dyn ResponseWriter| {
                res.write_header(StatusCode::OK);
                let _ = res.write(b"ok");
            },
            vec!["https://example.com".to_string()],
            false,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            false,
            0,
        );
        let mut req = Request::default();
        req.header.set("Origin", "https://example.com");
        let mut res = Recorder::new();
        a.serve(&req, &mut res);
        assert_eq!(res.code(), 200);
        assert_eq!(
            res.header.get("Access-Control-Allow-Origin"),
            Some("https://example.com")
        );
        let mut res = Recorder::new();
        b.serve(&req, &mut res);
        assert_eq!(res.code(), 200);
        assert_eq!(
            res.header.get("Access-Control-Allow-Origin"),
            Some("https://example.com")
        );
    }
}
