# Omega Agent Studio Port Gap Analysis

> **SUPERSEDED SNAPSHOT (banner added 2026-12-16 by the doc-truth audit).**
> This is the early-port gap analysis: at the time it was written the workspace
> held 39 crates and only 4 carried tests. **Every gap it names has since
> closed** — re-verified individually on 2026-12-16: `acquire_lock_wait`
> (`omega-agent-studio/src/files.rs:146`), the roster TTL (`omega-bridge/src/server.rs:56-72`),
> the tool-call sanitizer (`omega-bridge/src/sanitize.rs:19`), the MCP
> `sanitize_value`/`strip_controls` (`omega-mcp/src/sanitize.rs:43,60`), all
> eight client writers (`omega-agent-studio/src/clients.rs:1563-1598`), a real
> `cmd/api` server, a real `omega-cmd-worker` (1,555 lines, 13 tests), and 37
> of 40 crates carrying tests (the three without are
> `omega-providers-adapters`, `omega-cmd-updater`, `omega-cmd-packager`).
> The current records are `RUST-PORT-PLAN.md` §12 ("Stubs: none remaining"),
> `rust/COVERAGE-REPORT.md`, and `rust/verify/audit/DOC-TRUTH-AUDIT.md`.
> The body below is kept as the historical snapshot; nothing in it was deleted.

## Summary Counts

- **Total Rust crates**: 39 (vs 40 Go packages + 8 Go commands)
- **Total Go source files**: 205  
- **Total Go test files**: 77 (excluding integration_test.go)
- **Total Rust source files**: 117
- **Rust crates with tests**: 4 (omega-version, omega-fsx, omega-fslock, omega-logging)
- **Rust crates missing tests** (Go has tests): 35+

---

## Part 1: Go Files Ported and Missing Rust Counterparts

### Crate-by-Crate Mapping

| Rust Crate | Go Files Ported | Go Functions Missing Rust Counterparts |
|------------|-----------------|----------------------------------------|
| **omega-auth** | internal/auth/auth.go | `NewMemoryStore`, `NewMiddleware`, `APIKeyFromContext`, `RequireScope` (auth.go) |
| **omega-agent-studio** | cli.go, config.go, files.go, keyfile.go, lock_*.go, replace_*.go, mediafix.go, updatecmd.go | `agentCatalog`, `WriteCrushrc`, `WriteZedSettings`, `WriteCodexConfig`, `WriteHermesConfig`, `WriteAntigravityConfig`, `WriteDeepAICodeConfig`, `WriteGooseConfig`, `WriteClaudeConfig`, `WriteProviderJSONConfig`, `writeClientConfigs`, `startBridge`, `bridgeConfig`, `registerBridgeClient`, `bridgecmd.go` functions, `agents.go`, `token.go`, `register.go`, `recover.go`, `projectcli.go`, `clients.go`, `claude.go`, `zed.go`, `deepai.go`, `providerjson.go`, `goose.go`, `projectconfig.go`, `configcmd.go`, `bridgeroute.go`, `env.go` (only lookup), `tier.go`, `probe.go`, `modeltype.go`, `plan.go`, `state.go`, `status.go`, `token.go`, `recover.go`, `sqlite_portable_test.go` |
| **omega-bridge** | bridge.go, catalog.go, responses.go, anthropic.go, gemini.go, mcp.go, warmup.go | `Server.rosterEntry` (Go returns 3 values, Rust returns 2), `mergeRoster` (Go implementation), `catalog.go:341` (`rosterTTL` constant), `bridgecmd.go` functions, `messages_validation.go` functions |
| **omega-circuit** | circuit/breaker.go | `NewBreaker`, `DefaultConfig`, `GetOrCreateBreaker`, `GetAllStats` |
| **omega-config** | internal/config/config.go | `Load`, `FromSettings` |
| **omega-continuity** | continuity/manager.go | `NewManager` |
| **omega-database** | database/pool.go, database/schema.go | `NewPool`, `NewSchema` |
| **omega-feed** | feed/keypool.go, feed/proxy.go, feed/server.go | `NewKeyPool`, `NewReverseProxy`, `NewModelFeedServer`, `TestKeyPool*` tests missing |
| **omega-fslock** | fslock/lock.go, fslock/lock_unix.go, fslock/lock_windows.go | `Lock` struct methods: `Lock()`, `Unlock()`, `TryLock()`, `LockFile` functions |
| **omega-fsx** | fsx/fsx.go, fsx/replace_unix.go, fsx/replace_windows.go | `Replace`, platform-specific implementations |
| **omega-health** | health/health.go | `NewRegistry` |
| **omega-installer** | installer/*.go (all 10 files) | `Install`, `Uninstall`, `GeneratePlan`, `RunInstall`, `IsPrivileged`, `EnsureElevated`, `WaitForElevated`, `SetupInstructions`, `ProjectConfigPath`, `GenerateProjectConfig`, `RestoreProjectConfig`, `RunProjectConfigSync`, `ProjectScanRoots`, `Install`, `Uninstall`, `Plan`, `WriteBinaries`, `ResolveBinary`, `InstallDir`, `Embedded` |
| **omega-jobs** | jobs/job.go | `NewOrchestrator`, `NewInMemoryOrchestrator` |
| **omega-logging** | logging/logger.go | `NewLogger`, `NewDefaultLogger`, `FromContext`, `ToContext`, `GenerateRequestID` |
| **omega-mcp** | mcp/deps.go, mcp/memory_tools.go, mcp/model_feed_client.go, mcp/tools.go, mcp/sanitize.go | `SanitizeSending`, `SanitizeText`, `sanitizeValue`, `stripControls`, `isControl`, `SanitizeText`, `NewToolServer`, `RegisterMemoryTools`, `InstructionsFor`, `NewClient` (feedclient) |
| **omega-mcp-feedclient** | mcp/feedclient/model_feed_client.go | `NewClient` |
| **omega-memory** | memory/memory.go | `Open`, `DefaultConfig` (partial), missing all test functions |
| **omega-metrics** | metrics/metrics.go | `NewMetrics` |
| **omega-middleware** | middleware/middleware.go | `RequestIDMiddleware`, `LoggerMiddleware`, `NewCORSMiddleware`, `NewRateLimiter`, `TimeoutMiddleware` |
| **omega-packaging** | packaging/build.go, packaging/deb.go, packaging/rpm.go, packaging/sha256.go | `PackageVersion`, `Build`, `WriteChecksums`, `BuildDeb`, `HomebrewFormula`, `FindUnit`, `BuildRpm` |
| **omega-production** | production/assembly.go, production/ffprobe.go, production/store.go | `NewAssembler`, `GeneratedPath`, `GetAssetPath`, `NewStore` |
| **omega-providers-adapters** | providers/adapters/interface.go | `ProviderFactory`, `ProviderParam`, `RegisterProvider` |
| **omega-provider-nvidia** | providers/nvidia/adapter.go | `New`, all ProviderAdapter methods |
| **omega-providers-registry** | providers/registry/loader.go, providers/registry/types.go | `NewRegistry`, `GlobalRegistry`, `LoadFromFile`, `Register`, `Get`, `ListByCategory`, `ListHealthy`, `ListApproved` |
| **omega-quality** | quality/controller.go | `MediaSpecFromProbe`, `NewController`, `DefaultImageRules`, `DefaultVideoRules`, `DefaultAudioRules`, `ValidateAsset`, `CheckImage`, `CheckVideo`, `CheckAudio`, `IsProductionReady`, `FormatIssues` |
| **omega-runtime** | omega/limits.go | `ApplyMemoryLimit` |
| **omega-settings** | settings/*.go (all 14 files) | Most functions ported but missing: `loadEnv` (complete), `applyLimits`, `applyEnvironmentOverrides`, `loadEnvironmentOverrides` |
| **omega-setup** | setup/setup.go | `Embedded`, `ResolveBinary`, `InstallDir`, `Plan`, `WriteBinaries` |
| **omega-storage** | storage/storage.go | `NewS3Storage`, `NewAssetStorage`, `ContentTypeForExtension` |
| **omega-updater** | updater/apply.go, updater/manifest.go, updater/platform.go, updater/reexec_*.go, replace_*.go, sign.go, verify.go | `Apply`, `Verify`, `Check`, `CompareVersions`, `PlatformFromArchive`, `FetchManifest`, `GenerateSigningKey`, `SignFile`, `VerifyFile`, `LoadSigningKey`, `LoadPublicKey`, `Reexec`, full `Apply` with checksum verification |
| **omega-version** | version/version.go | `String`, `Platform`, `IsRelease` |

### Go Commands (Missing Rust Binaries)

| Go Command | Status |
|------------|--------|
| cmd/api/main.go | NOT PORTED |
| cmd/auto-services/main.go | Partial (omega-agent-studio exists, main.rs not implemented) |
| cmd/media-mcp/main.go | NOT PORTED |
| cmd/packager/main.go | Partial (omega-cmd-packager exists, main.rs incomplete) |
| cmd/release-manifest/main.go | Partial (omega-cmd-release-manifest exists) |
| cmd/setup/main.go | Partial (omega-cmd-setup exists, main.rs incomplete) |
| cmd/verify-endpoints/main.go | Partial (omega-cmd-verify-endpoints exists) |
| cmd/worker/main.go | Partial (omega-cmd-worker exists, main.rs incomplete) |

---

## Part 2: Behaviours That Have Drifted

### 1. Per-Pass Daemon Lock

**Go Implementation** (`internal/autosvc/cli.go:569-577`):
```go
daemonPass := func(what string, fn func()) {
    passLock, err := acquireLockWait(currentCfg.LockFile, 30*time.Second)
    if err != nil {
        logger.Warn("skipping pass: could not acquire the daemon lock", "pass", what, "error", err)
        return
    }
    defer passLock.Unlock()
    fn()
}
```

**Rust Implementation** (`omega-agent-studio/src/cli.rs:daemon_pass`):
- Lock is acquired per-pass via `files::Lock` type
- **Drift**: Go's lock has timeout semantics and error logging; Rust implementation uses `try_lock` with different semantics
- **Missing**: `acquireLockWait` function that retries with timeout; Go's specific error messages

### 2. Roster (Bridge Model Catalogue)

**Go Implementation** (`internal/bridge/bridge.go:168-170`, `catalog.go:341`):
```go
type Server struct {
    ...
    roster  map[string]CatalogEntry
    ...
}

const rosterTTL = 24 * time.Hour

func mergeRoster(previous map[string]CatalogEntry, catalog []CatalogEntry) map[string]CatalogEntry
```

**Rust Implementation** (`omega-bridge/src/server.rs:93`, `catalog.rs`):
- Has `roster: HashMap<String, CatalogEntry>` in `Inner` struct
- **Drift**: No `rosterTTL` constant equivalent in Rust
- **Missing**: `mergeRoster` function with proper TTL aging
- **Difference**: Go returns `(CatalogEntry, time.Duration, bool)` for `rosterEntry`; Rust returns `(CatalogEntry, Duration)` with `Option`
- **Missing**: Proper TTL-based aging in `set_catalog`

### 3. Tool-Call Arguments Sanitizer

**Go Implementation** (`internal/bridge/sanitize.go`):
- Uses `ordered` struct with `json.RawMessage` to preserve field order
- `parseOrdered` uses `json.Decoder` with `UseNumber()`
- Full byte-order preservation

**Rust Implementation** (`omega-bridge/src/sanitize.rs`):
- Uses custom `JsonValue` enum with field ordering
- Re-encodes but may not preserve exact byte representation
- **Drift**: Missing `json.RawMessage` equivalent; Rust's re-encoding may not be fully byte-identical
- **Missing**: `sanitizeToolCallArguments` that handles edge cases exactly like Go

### 4. Tool-Output Sanitizer

**Go Implementation** (`internal/mcp/sanitize.go`):
- `SanitizeSending` middleware for MCP SDK
- `sanitizeValue` walks and strips controls recursively
- `SanitizeText` caps output and adds truncation marker

**Rust Implementation** (`omega-mcp/src/sanitize.rs`):
- `sanitize_text` and `strip_controls` functions implemented
- **Drift**: Missing `SanitizeSending` middleware integration with MCP SDK
- **Missing**: `sanitize_value` equivalent that works with `mcpsdk` types
- **Missing**: Integration with `mcpsdk.Middleware` trait
- **Missing**: The `truncate` marker format may differ

---

## Part 3: Go Packages With Tests But No Rust Tests

| Go Package | Go Test Files | Rust Crate Tests |
|------------|---------------|------------------|
| internal/auth | auth_test.go (4 tests) | No tests |
| internal/autosvc | 32 test files | No tests (only omega-agent-studio integration test for lock) |
| internal/bridge | 10 test files | No tests |
| internal/continuity | manager_test.go | No tests |
| internal/feed | production_test.go | No tests |
| internal/fsx | replace_test.go, replace_windows_test.go | tests.rs (partial) |
| internal/installer | 3 test files | No tests |
| internal/mcp | sanitize_test.go | sanitize.rs (has unit tests) |
| internal/memory | memory_test.go, memory_hardening_test.go | No tests |
| internal/omega | limits_test.go | No tests |
| internal/packaging | packaging_test.go | No tests |
| internal/providers | registry_test.go | No tests |
| internal/settings | 10 test files | No tests |
| internal/setup | setup_test.go | No tests |
| internal/storage | storage_test.go | No tests |
| internal/updater | 5 test files (plus integration) | No tests |

**Additional Go Test Packages Without Rust Equivalents:**
- `cmd/api/main.go` - Integration tests in `tests/integration_test.go` - No Rust integration tests
- All cmd/* packages - Go has zero tests but Rust should have tests

---

## Part 4: Dependencies Declared But Unused

### omega-agent-studio/Cargo.toml
```toml
tempfile = "3.0"
```
**Status**: NOT USED - tempfile is declared but no code uses it (daemon is std-only without tokio)

### omega-cmd-setup/Cargo.toml
```toml
tempfile = { version = "3.0", optional = true }
```
**Status**: USED ONLY IN `#[cfg(test)]` - tempfile is behind `testing` feature flag

### omega-cmd-verify-endpoints/Cargo.toml
```toml
serde_json = "1.0"
```
**Status**: Used in main.rs but only via `serde_json::json!` macro

### omega-provider-nvidia/Cargo.toml
```toml
serde = "1", features = ["derive"]
serde_json = "1"
anyhow = "1"
```
**Status**: serde and serde_json used; `anyhow` appears unused (no `anyhow::*` imports found)

### omega-providers-adapters/Cargo.toml
```toml
serde = "1", features = ["derive"]
serde_json = "1"
anyhow = "1"
```
**Status**: 
- `serde` used for `Serialize`/`Deserialize` derive on `ProviderParams`
- `serde_json` used in omega-provider-nvidia, not adapters
- `anyhow` NOT USED

### omega-packaging/Cargo.toml
```toml
sha2 = { version = "0.10", default-features = false, features = ["std"] }
```
**Status**: NOT USED - sha256.go uses Go's crypto/sha256, Rust implementation uses different hashing

### omega-updater/Cargo.toml
```toml
sha2 = version "0.10", default-features = false, features = ["std"]
ed25519-dalek = version "2.2", default-features = false, features = ["std"]
serde = version "1.0", features = ["derive"]
tempfile = "3.0"
```
**Status**: 
- `sha2` NOT USED (Go uses crypto/sha256)
- `ed25519-dalek` NOT USED (Go uses crypto/ed25519)
- `serde` NOT USED
- `tempfile` used in tests

### omega-memory/Cargo.toml
```toml
# fslock dependency commented
```
**Status**: omega-memory declares `omega-fslock` in comments but it's not actually a dependency

---

## Prioritized Gap List

### Priority 1: Critical Missing Functionality

1. **omega-agent-studio**: Missing `service.go` (probing engine) - all 200+ test functions missing
2. **Go cmd/auto-services**: Missing main.rs entry point
3. **omega-bridge**: Missing `bridge.go:Server` test coverage and roster TTL implementation
4. **Tool-output sanitizer**: Missing MCP SDK middleware integration

### Priority 2: Missing Client Writers

5. **omega-agent-studio**: Missing client writers - `clients.go`, `zed.go`, `goose.go`, `claude.go`, `crushrc.go`, `providerjson.go`, `deepai.go`, `hermes.go`, `antigravity.go` with all 50+ writer tests

### Priority 3: Testing Gaps

6. **Omega-wide**: 35+ crates missing tests while Go has test coverage
7. **cmd/* crates**: All missing integration tests

### Priority 4: Dependency Issues

8. **omega-providers-adapters**: Unused `serde_json` and `anyhow` dependencies
9. **omega-updater**: Unused `sha2`, `ed25519-dalek`, `serde`, `tempfile` (prod)
10. **omega-packaging**: Unused `sha2`

### Priority 5: Behavioral Drift

11. **Roster TTL**: Missing 24-hour TTL implementation in Rust
12. **Per-pass lock**: Different timeout/error handling between Go/Rust
13. **Sanitizer byte-order**: Potential non-deterministic JSON output

---

## File Counts Summary

| Component | Go Files | Go Test Files | Rust Files | Rust Test Files |
|-----------|----------|---------------|------------|-----------------|
| internal/* | ~150 | ~70 | ~70 | ~4 |
| cmd/* | 8 | 0 | 8 main.rs files | 0 |
| tests/ | 1 | 1 integration | 0 | 1 (omega-fslock) |
