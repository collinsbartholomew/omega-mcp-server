//! Credential extraction from a request.
//!
//! Mirrors `candidateCredentials` in `omega/internal/bridge/bridge.go`: a
//! request may present its token in any of several sources, and auth accepts
//! when ANY source matches (never first-source-wins).
//!
//! The query-string credential (`?key=`) is only accepted on the Gemini
//! surface (`/v1beta/...`), because URLs land in access logs and shell
//! history; every other surface authenticates through headers alone.

use omega_middleware::http::Request;

/// The Gemini surface prefix. Only paths under this prefix may use `?key=`.
const GEMINI_PATH_PREFIX: &str = "/v1beta/";

/// Collect every credential source a client may offer, in order:
///
/// 1. `Authorization: Bearer <token>`
/// 2. `x-goog-api-key` header (Google)
/// 3. `x-api-key` header (Anthropic Messages contract)
/// 4. `?key=` query parameter — Gemini surface only
///
/// Returns an empty vector when no credential is present.
pub fn candidate_credentials(req: &Request) -> Vec<String> {
    let mut candidates = Vec::new();

    // Authorization: Bearer token
    if let Some(auth) = req.header.get("Authorization")
        && let Some(token) = auth.strip_prefix("Bearer ")
        && !token.is_empty()
    {
        candidates.push(token.to_string());
    }

    // x-goog-api-key (Google / Gemini)
    if let Some(key) = req.header.get("x-goog-api-key")
        && !key.is_empty()
    {
        candidates.push(key.to_string());
    }

    // x-api-key (Anthropic Messages contract; Claude Code sends ANTHROPIC_API_KEY)
    if let Some(key) = req.header.get("x-api-key")
        && !key.is_empty()
    {
        candidates.push(key.to_string());
    }

    // ?key= query credential — Gemini surface only.
    if req.uri_path().starts_with(GEMINI_PATH_PREFIX)
        && let Some(key) = req.query.get("key")
        && !key.is_empty()
    {
        candidates.push(key.to_string());
    }

    candidates
}

/// Is `path` on the Gemini surface, the one contract that carries its
/// credential in the query string?
pub fn is_gemini_path(path: &str) -> bool {
    path.starts_with(GEMINI_PATH_PREFIX)
}

/// Report whether any credential source carries the token, comparing
/// SHA-256 digests in constant time so token length is never leaked by an
/// early length check. `expected_digest` is the SHA-256 of the configured
/// token (as compared by `internal/bridge`'s `requestAuthorized`).
pub fn request_authorized(expected_digest: &[u8; 32], req: &Request) -> bool {
    for provided in candidate_credentials(req) {
        if crate::compare::constant_time_compare(
            &crate::digest::sha256(provided.as_bytes()),
            expected_digest,
        ) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use omega_middleware::http::{HeaderMap, Query, Request};

    fn header_map(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.set(k, v);
        }
        h
    }

    fn make_req(path: &str, headers: &[(&str, &str)], query: &[(&str, &str)]) -> Request {
        Request {
            method: "GET".to_string(),
            path: path.to_string(),
            query: Query::new(
                query
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            ),
            header: header_map(headers),
            remote_addr: "127.0.0.1:54321".to_string(),
            user_agent: "test".to_string(),
        }
    }

    fn digest_of(text: &str) -> [u8; 32] {
        crate::digest::sha256(text.as_bytes())
    }

    #[test]
    fn bearer_token_extracted() {
        let req = make_req("/v1/models", &[("Authorization", "Bearer tok123")], &[]);
        assert_eq!(candidate_credentials(&req), vec!["tok123"]);
    }

    #[test]
    fn x_goog_api_key_extracted() {
        let req = make_req("/v1beta/models", &[("x-goog-api-key", "gk123")], &[]);
        assert_eq!(candidate_credentials(&req), vec!["gk123"]);
    }

    #[test]
    fn x_api_key_extracted() {
        let req = make_req("/v1/messages", &[("x-api-key", "ak123")], &[]);
        assert_eq!(candidate_credentials(&req), vec!["ak123"]);
    }

    #[test]
    fn gemini_query_key_only_on_gemini_path() {
        // On a Gemini path, ?key= is accepted.
        let req = make_req("/v1beta/models", &[], &[("key", "qk123")]);
        assert_eq!(candidate_credentials(&req), vec!["qk123"]);

        // On a non-Gemini path, ?key= is ignored.
        let req = make_req("/v1/models", &[], &[("key", "qk123")]);
        assert!(candidate_credentials(&req).is_empty());
    }

    #[test]
    fn all_sources_collected_in_order() {
        let req = make_req(
            "/v1beta/models",
            &[
                ("Authorization", "Bearer bearer1"),
                ("x-goog-api-key", "goog1"),
                ("x-api-key", "apix1"),
            ],
            &[("key", "query1")],
        );
        assert_eq!(
            candidate_credentials(&req),
            vec!["bearer1", "goog1", "apix1", "query1"]
        );
    }

    #[test]
    fn no_credentials_returns_empty() {
        let req = make_req("/v1/models", &[], &[]);
        assert!(candidate_credentials(&req).is_empty());
    }

    #[test]
    fn bearer_without_token_is_ignored() {
        let req = make_req("/v1/models", &[("Authorization", "Bearer")], &[]);
        assert!(candidate_credentials(&req).is_empty());
    }

    #[test]
    fn request_authorized_matches_any_source() {
        let token = "nvapi-secret";
        let expected = digest_of(token);

        // Bearer matches.
        let req = make_req(
            "/v1/models",
            &[("Authorization", &format!("Bearer {token}"))],
            &[],
        );
        assert!(request_authorized(&expected, &req));

        // x-goog-api-key matches.
        let req = make_req("/v1/models", &[("x-goog-api-key", token)], &[]);
        assert!(request_authorized(&expected, &req));

        // Query key matches on Gemini path.
        let req = make_req("/v1beta/models", &[], &[("key", token)]);
        assert!(request_authorized(&expected, &req));

        // Wrong token does not match.
        let req = make_req("/v1/models", &[("Authorization", "Bearer wrong")], &[]);
        assert!(!request_authorized(&expected, &req));
    }

    #[test]
    fn is_gemini_path_matches_v1beta() {
        assert!(is_gemini_path("/v1beta/models"));
        assert!(is_gemini_path("/v1beta/models/m:generateContent"));
        assert!(!is_gemini_path("/v1/models"));
        assert!(!is_gemini_path("/v1beta2/models"));
        assert!(!is_gemini_path("/healthz"));
    }
}
