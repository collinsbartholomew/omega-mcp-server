# Sourcegraph Cody — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Cody is an open-source client (Apache-2.0,
`github.com/sourcegraph/cody-public-snapshot`, archived 2025-08-01 but source
available) that talks to the Sourcegraph/Cody gateway. This table records the
status codes it defines itself (its JSON-RPC error-code enum), the HTTP statuses
its error classes recognise, and the 429/401 wire shapes its own test fixtures
emit. All rows are read from the repository source on 2026-12-13.

## Status codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `-32700` ParseError | JSON-RPC parse error (both the Kotlin agent protocol and the VS Code JSON-RPC layer) | Error | Malformed frame; drop the request | Cody `jetbrains/src/main/kotlin/com/sourcegraph/cody/agent/protocol/ErrorCode.kt`; `vscode/src/jsonrpc/CodyJsonRpcErrorCode.ts` |
| `-32600` InvalidRequest | JSON-RPC invalid request | Error | Fix the payload | Cody `ErrorCode.kt`, `CodyJsonRpcErrorCode.ts` |
| `-32601` MethodNotFound | JSON-RPC method not found | Error | Check the method name | Cody `ErrorCode.kt`, `CodyJsonRpcErrorCode.ts` |
| `-32602` InvalidParams | JSON-RPC invalid params | Error | Fix params | Cody `ErrorCode.kt`, `CodyJsonRpcErrorCode.ts` |
| `-32603` InternalError | JSON-RPC internal error | Error | Server-side fault | Cody `ErrorCode.kt`, `CodyJsonRpcErrorCode.ts` |
| `-32604` RequestCanceled | Request canceled (VS Code enum only; the Kotlin enum does not define it) | Info/Warning | Normal on cancel | Cody `vscode/src/jsonrpc/CodyJsonRpcErrorCode.ts` |
| `-32000` RateLimitError | Cody's application error code for rate limiting, carried as a JSON-RPC `ResponseErrorException`; the JetBrains client deserializes `{error:{limit, upgradeIsAvailable}}` out of the error data | Error | Read the payload: `upgradeIsAvailable` decides whether an upgrade path is offered, `limit` is the quota | Cody `ErrorCode.kt` (`RateLimitError(-32000)`); `jetbrains/.../protocol/RateLimitError.kt` (`RateLimitErrorDeserializer`) |
| HTTP 429 | Creates `RateLimitError` carrying the feature name (`'autocompletions' \| 'chat messages and commands' \| 'Agentic Chat'`), the raw message, `upgradeIsAvailable`, optional `limit`, and the `retry-after` header value | Error | If `retry-after` is all digits it is parsed as seconds, else as a date; `retryAfterDate`/`retryMessage` are derived for display | Cody `lib/shared/src/sourcegraph-api/errors.ts` (`RateLimitError` ctor) |
| 429 wire shape (fixture) | Cody's own e2e mock answers a rate-limited chat stream with `res.sendStatus(429)` plus headers `retry-after` (HTTP-date form in the fixture) and `x-ratelimit-limit: 12345` | Error | Recognize the shape; the date-form `Retry-After` path is exercised | Cody `vscode/test/fixtures/mock-server.ts` (lines 259-266) |
| HTTP 401 or 403 | `isAuthError` → `NetworkError` with `status === 401 \|\| 403`, or a dedicated `AuthError` | Error | Re-authenticate; the credential path is distinct from a limit | Cody `lib/shared/src/sourcegraph-api/errors.ts` (`isAuthError`) |
| HTTP 401 (fixture) | The mock `/.api/client-config` returns `sendStatus(401)` unless `Authorization` is `token <VALID_TOKEN>` (or the second valid token) | Error | Auth failures are observable and testable | Cody `vscode/test/fixtures/mock-server.ts` (lines 391-395) |
| Any non-2xx | `NetworkError`: message `Request to {url} failed with {status} {statusText}: {content}`, with `status` kept as a property | Error | Read `err.status` for routing | Cody `lib/shared/src/sourcegraph-api/errors.ts` (`NetworkError`) |
| Context-window limit | `isContextWindowLimitError` — any `Error` whose message contains `token limit` | Error | Compact context; distinct from a rate limit | Cody `lib/shared/src/sourcegraph-api/errors.ts` |
| Abort | `AbortError` (`isAbortError = true`); `isAbortError` also accepts `name === 'AbortError'`, `type === 'aborted'`, `message === 'aborted'`, `message.includes('The operation was aborted')`, `message === 'This operation was aborted'`, `message.includes('The user aborted a request')` | Info (cancel) | Never retry an abort | Cody `lib/shared/src/sourcegraph-api/errors.ts` |
| Socket hang-up | `isAbortErrorOrSocketHangUp` additionally accepts `message === 'socket hang up'` and `error === 'aborted'` | Info | Transport-level cancel | Cody `lib/shared/src/sourcegraph-api/errors.ts` |
| Network-like failures | `isNetworkLikeError` — message contains `ENOTFOUND`, `ECONNREFUSED`, `ECONNRESET`, `EHOSTUNREACH`, `ETIMEDOUT` or `SELF_SIGNED_CERT_IN_CHAIN` | Error | DNS/TLS/proxy problem | Cody `lib/shared/src/sourcegraph-api/errors.ts` |
| Copy-URL failure | `Cody could not extract repo name from clone URL {cloneURL}` (or a bare `new Error('')` where no message applies) | Error | Fix the remote URL | Cody `lib/shared/src/utils.ts` (`convertGitCloneURLToCodebaseNameOrError`) |

## Not established

- **Where `RateLimitError` is constructed** — the class exists in
  `lib/shared/src/sourcegraph-api/errors.ts` and `isRateLimitError` also accepts
  `(error as any)?.name === 'RateLimitError'` (added because `instanceof` failed in
  the `autocomplete/execute` path), but the fetch layer that throws it was not
  located in the files read.
- **Other application-specific status codes** (the newer Cody Agent protocol has
  `CodyError`/`ChatError`/`AuthError` bindings in `agent/bindings/kotlin/.../
  protocol_generated/`) — the enum values were not extracted.
- **Cody CLI exit codes** — the CLI is TypeScript in `agent/src` + a Rust binary;
  no exit-code table was found in the paths read.