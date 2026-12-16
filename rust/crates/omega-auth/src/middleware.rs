//! API-key middleware for the HTTP handler chain.
//!
//! Mirrors Go `omega/internal/auth/auth.go` (`RequireAPIKey`, `RequireScope`):
//! every request must carry a key the store knows, inactive keys are refused,
//! and scopes are checked per endpoint. The crate's [`Handler`] stand-in
//! ([`omega_middleware::http::Handler`]) has no request context object, so
//! `APIKeyFromContext` reads the key from the credentials headers the bridge
//! honours: `Authorization: Bearer`, `X-API-Key`, `x-api-key` and the
//! Gemini-only `x-goog-api-key`.

use std::sync::Arc;

use crate::store::{APIKey, AuthError, MemoryStore, Store};
use omega_middleware::http::{Handler, Request, ResponseWriter, StatusCode};

/// Extracts the API key from a request's credential headers.
///
/// Returns `None` when no credential header is present, so callers can tell
/// "missing" from "invalid" and return 401 either way.
pub fn api_key_from_context(req: &Request) -> Option<String> {
    let bearer = req
        .header
        .get("Authorization")
        .and_then(|value| value.strip_prefix("Bearer "));
    if let Some(key) = bearer.filter(|key| !key.is_empty()) {
        return Some(key.to_string());
    }
    for name in ["X-API-Key", "x-api-key", "x-goog-api-key"] {
        if let Some(key) = req.header.get(name).filter(|key| !key.is_empty()) {
            return Some(key.to_string());
        }
    }
    None
}

/// Reports whether a resolved key carries `scope`.
pub fn require_scope(key: &APIKey, scope: &str) -> bool {
    key.scopes.iter().any(|entry| entry == scope)
}

/// The Go-spelling constructor of [`MemoryStore`].
pub fn new_memory_store() -> MemoryStore {
    MemoryStore::new()
}

/// Wraps `next` so no request passes without a valid API key.
pub struct AuthMiddleware<H> {
    next: H,
    store: Arc<MemoryStore>,
}

impl<H: Handler> AuthMiddleware<H> {
    /// The Go-spelling constructor: `NewMiddleware(next, store)`.
    pub fn new(next: H, store: MemoryStore) -> Self {
        Self {
            next,
            store: Arc::new(store),
        }
    }
}

impl<H: Handler> Handler for AuthMiddleware<H> {
    fn serve(&self, req: &Request, res: &mut dyn ResponseWriter) {
        let Some(key) = api_key_from_context(req) else {
            res.header().set("Content-Type", "application/json");
            res.write_header(StatusCode::Unauthorized);
            let _ = res.write(r#"{"error":"missing API key"}"#.as_bytes());
            return;
        };
        match self.store.get_api_key(&key) {
            Ok(_key) => {
                // The key is active. Individual endpoints apply RequireScope
                // against the resolved key; here we only gate on validity.
                self.next.serve(req, res);
            }
            Err(AuthError::InactiveKey) => {
                res.header().set("Content-Type", "application/json");
                res.write_header(StatusCode::Forbidden);
                let _ = res.write(r#"{"error":"inactive API key"}"#.as_bytes());
            }
            Err(AuthError::InvalidKey) | Err(AuthError::MissingKey) => {
                res.header().set("Content-Type", "application/json");
                res.write_header(StatusCode::Unauthorized);
                let _ = res.write(r#"{"error":"invalid API key"}"#.as_bytes());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::APIKey;
    use omega_middleware::http::{Recorder, StatusCode};

    fn active_key(key: &str, scope: &str) -> APIKey {
        APIKey {
            key: key.to_string(),
            name: "test".to_string(),
            created_at: 0,
            active: true,
            scopes: vec![scope.to_string()],
        }
    }

    fn allowed() -> impl Handler {
        |_req: &Request, res: &mut dyn ResponseWriter| {
            res.write_header(StatusCode::OK);
            let _ = res.write(b"allowed");
        }
    }

    fn new_store_with(key: APIKey) -> MemoryStore {
        let store = MemoryStore::new();
        store.add(key);
        store
    }

    #[test]
    fn new_memory_store_round_trip() {
        let store = new_memory_store();
        store.add(active_key("good-key", "read"));
        assert!(store.get_api_key("good-key").is_ok());
        assert!(matches!(
            store.get_api_key("bad-key"),
            Err(AuthError::InvalidKey)
        ));
    }

    #[test]
    fn require_scope_matches_and_misses() {
        let key = active_key("good-key", "read");
        assert!(require_scope(&key, "read"));
        assert!(!require_scope(&key, "write"));
    }

    #[test]
    fn api_key_from_context_reads_all_credential_headers() {
        let mut req = Request::default();
        assert!(api_key_from_context(&req).is_none());

        req.header.set("Authorization", "Bearer good-key");
        assert_eq!(api_key_from_context(&req), Some("good-key".to_string()));

        let mut req = Request::default();
        req.header.set("X-API-Key", "good-key");
        assert_eq!(api_key_from_context(&req), Some("good-key".to_string()));

        let mut req = Request::default();
        req.header.set("x-goog-api-key", "good-key");
        assert_eq!(api_key_from_context(&req), Some("good-key".to_string()));
    }

    #[test]
    fn middleware_lets_valid_keys_through() {
        let store = new_store_with(active_key("good-key", "read"));
        let mw = AuthMiddleware::new(allowed(), store);
        let mut req = Request::default();
        req.header.set("Authorization", "Bearer good-key");
        let mut res = Recorder::new();
        mw.serve(&req, &mut res);
        assert_eq!(res.code(), 200);
        assert_eq!(res.body_string(), "allowed");
    }

    #[test]
    fn middleware_rejects_missing_and_invalid_keys() {
        let store = new_store_with(active_key("good-key", "read"));
        let mw = AuthMiddleware::new(allowed(), store);

        for (name, header, value) in [
            ("missing", "", ""),
            ("invalid", "Authorization", "Bearer bad-key"),
            ("invalid", "X-API-Key", "bad-key"),
        ] {
            let mut req = Request::default();
            if !header.is_empty() {
                req.header.set(header, value);
            }
            let mut res = Recorder::new();
            mw.serve(&req, &mut res);
            assert_eq!(res.code(), 401, "{name}");
            assert_eq!(res.header.get("Content-Type"), Some("application/json"));
        }
    }

    #[test]
    fn middleware_refuses_inactive_keys() {
        let store = MemoryStore::new();
        store.add(APIKey {
            key: "sleepy".to_string(),
            name: "inactive".to_string(),
            created_at: 0,
            active: false,
            scopes: vec![],
        });
        let mw = AuthMiddleware::new(allowed(), store);
        let mut req = Request::default();
        req.header.set("Authorization", "Bearer sleepy");
        let mut res = Recorder::new();
        mw.serve(&req, &mut res);
        assert_eq!(res.code(), 403);
    }
}
