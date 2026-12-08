# A6 — Security & Secrets (Phase 2)

Agent: A6 · Date: 2026-11-02 · Status: complete.

## 1. Threat model
Assets: nvapi key, DB creds, MinIO creds, OMEGA_API_KEYS, generated media/prompts/scripts, voice-consent + license-evidence records. Threats: secret leakage in logs/errors (LIVE: DSN built inline with password in pool.go:45, cmd/api/main.go:32-34, cmd/worker/main.go:25, cmd/media-mcp/main.go:46-49 — only media-mcp has sanitizeDSNErr; logger.go:41-54 replaceAttr has NO redaction; adapter.go:128-130 returns raw provider bodies in errors), SSRF via provider result URLs, path traversal (validateAssetRef assembly.go:171-184 unused by GetAssetPath:185), ffmpeg filter/command injection, malicious crush.json (trusted code by design), unauthorized API access, poisoned provider responses, leaked presigned URLs (storage.go:99-105), supply chain, prompt injection via generated content, content-policy bypass via retries.

## 2. Secrets handling
Env-only; crush.json uses $VAR expansion (never plaintext); .env local-only gitignored, loaded in mains only; extend logger.go replaceAttr: mask attr keys matching (?i)password|secret|api_key|token|authorization|nvapi + scan values for nvapi- prefix and password=... substrings; route all mains through database.NewPool + shared sanitizeDSNErr, never log DSN; provider error paths: log status + redacted truncated body server-side, return generic error; prod: Vault/SOPS later; rotation procedure (create new -> update -> restart -> verify -> revoke old -> audit_log review).

## 3. SSRF
Fetch provider result URLs without Bearer; block loopback/private/link-local incl 169.254.169.254 metadata, IPv6 ::1/fc00::/7/fe80::/10 and IPv6-mapped IPv4; re-validate after redirects (pin resolved IP); allowlist NVIDIA CDN hosts; LimitReader + content-length caps; short timeouts.

## 4. Path traversal & injection
Wire validateAssetRef into GetAssetPath, storage key construction, all MCP handlers (resolve via DB only); reject .., absolute paths, control chars, Windows separators; ffmpeg args array + MkdirTemp + Setpgid kill + truncating stderr buffer; filter escaping or -filter_complex_script.

## 5. Upload validation
Magic-byte sniff RIFF/ftyp/glTF/ID3/FFFB/PNG/JPEG; per-type size caps + MaxFileSizeMB on GetResult (missing at adapter.go:197-214); zip-bomb guard (uncompressed cap + entry count); extension/content mismatch -> quarantine; content-addressed sha256 keys.

## 6. MCP security
stdio = user privileges; register only vetted binary via $OMEGA_MCP_BIN; disabled_tools to gate dangerous tools; HTTP: bind 127.0.0.1, bearer auth, Origin validation, StreamableHTTPHandler Stateless, 4MiB cap enforced, per-client rate limit, stderr-only logs.

## 7. API security
OMEGA_API_KEYS -> auth.NewMemoryStore + RequireAPIKey (cmd/api/main.go:67-86); keys hashed SHA-256 (auth.go:31-34,48-60) — add crypto/subtle.ConstantTimeCompare + fixed-delay; /health public, rest authed; RBAC roles agent/artist/admin via RequireScope (auth.go:123); CORS restricted; all mutations -> append-only audit_log (A3); TLS in prod.

## 8. Supply chain
go.sum pinned, go-sdk v1.8.0 pinned; govulncheck in CI per PR; Dependabot/Renovate grouped minors; minimal deps; optional go mod vendor; review new deps for init() side effects.

## 9. Content safety
moderation 4xx -> content_policy_violation never retried; NSFW/brand-safety QC before publish; no real-person likenesses; voice-consent records linked to TTS assets; C2PA manifests on exports; license evidence protected + audited.

## 10. Incident runbooks
key leaked: revoke -> rotate -> grep logs/audit usage window -> invalidate presigned URLs -> post-mortem (assume logged secrets compromised); unauthorized API access: revoke keys, audit_log review, rotate, check exfil via presign issuance; prompts/media breach: revoke MinIO creds, rotate, review access+audit, notify per data-protection obligations.

## 11. Edge cases / open questions
redaction must catch nvapi- mid-string (test replaceAttr); pgx parse-time DSN errors at all 4 inline sites must be wrapped; DNS rebinding resolve-vs-connect (pin IP); validateAssetRef cross-platform separators/homoglyphs; presign TTL min/max + RBAC before GetURL; fail-fast on missing required secrets (config.Load); rate limit per-key vs per-IP, where it lives; module proxy trust in CI; audit_log read access + WORM off-box in prod.
