# Go Tree Analysis Report

**Generated**: 2026-12-10
**Scope**: `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega`
**Analysis Target**: Go codebase quality and maintenance risks

---

## 1. Static Analysis Results

### `go vet ./...`
**Result**: No issues found
```
no output
```

### `gofmt -l internal/ cmd/`
**Result**: No formatting issues found
```
no output
```

---

## 2. Test Results

### Per-Package Test Execution

| Package | Status | Duration |
|---------|--------|----------|
| `internal/bridge` | PASS | 37.454s |
| `internal/autosvc` | PASS | 25.304s |
| `internal/settings` | PASS | 0.605s |
| `internal/updater` | PASS | 11.999s |
| `internal/packaging` | PASS | 0.092s |
| `internal/installer` | PASS | 0.043s |
| `internal/mcp` | PASS | 0.026s |
| `internal/memory` | PASS | 4.004s |

**Full suite**: `go test ./... -count=1` - PASS (all packages)

**Note**: 6 tests skipped require live credentials (`OMEGA_CONFORMANCE_BRIDGE_LIVE`, `OMEGA_CONFORMANCE_BRIDGE_TOKEN`).

---

## 3. TODO/FIXME/Discarded Errors Audit

### TODOs and FIXMEs in Go source files
**Count**: 0
- No `// TODO` or `// FIXME` comments found in `internal/` or `cmd/` Go files.
- Mentions in `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/docs/PROMPT-COVERAGE-3.md` are documentation references, not code comments.

### Discarded Errors (`_ =` pattern)
**Count**: 200 occurrences across 37 files

**Key files with error discards**:

| File | Count | Context |
|------|-------|---------|
| `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/bridge/bridge.go` | 15 | HTTP response body closes, JSON encoding, Write operations |
| `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/mediafix.go` | 6 | `filepath.WalkDir`, DB rows, transaction rollback |
| `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/tier.go` | 1 | `resp.Body.Close()` in probe |
| `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/bridge/anthropic.go` | 6 | JSON unmarshal, response writing |
| `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/bridge/catalog.go` | 4 | JSON unmarshal for cache, catalog refresh |
| `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/updater/apply.go` | 20 | File close operations during download/install |
| `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/files.go` | 1 | Lock unlock in defer |
| `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/clients_test.go` | 5 | Test cleanup |
| `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/bridge/hardening_test.go` | 20+ | Test helpers (acceptable) |

**Notable production code discards**:
- `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/bridge/bridge.go:589` - `_ = json.NewEncoder(w).Encode(value)` in `handleModels`
- `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/files.go:136` - `_ = (*lock).Unlock()` 
- `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/tier.go:152` - `defer func() { _ = resp.Body.Close() }()`

**Assessment**: Most discards are in defer statements for cleanup (body closes, unlock). Production error handling could be improved in HTTP response encoding paths.

---

## 4. Maintenance Risk Analysis

### 4.1 Single-File God Objects

| File | Lines | Functions | Risk Level | Assessment |
|------|-------|-----------|------------|------------|
| `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/bridge/bridge.go` | 1649 | 48 `func (s *Server) ...` methods | **HIGH** | Central HTTP bridge handling requests, routing, account rotation, catalog management, MCP integration. Mixes HTTP concerns with business logic. |
| `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/service.go` | 874 | 20+ methods | **MEDIUM** | Auto-services daemon main, but well-modularized with separate files for clients, config, plan, etc. |
| `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/internal/autosvc/mediafix.go` | 1227 | 15+ methods | **MEDIUM** | Media sanitization operations; large but focused on session fixes. |

### 4.2 Duplicated Logic Between `internal/bridge` and `internal/autosvc`

**State Type Duplication**:
- `internal/bridge/bridge.go:119-156` - `persistedAccount`, `persistedModel`, `persistedProvider` structs
- `internal/autosvc/tier.go:29-54` - `AccountState`, `ModelState` (different shape)
- **Impact**: Separate persistence formats; bridge reads daemon state files but defines its own JSON types. Not strictly duplication but parallel definition.

**Catalog/Refresh Logic**:
- `internal/bridge/catalog.go:200` - `RefreshCatalog()` fetches model lists via upstream API
- `internal/autosvc/service.go:281` - `RunModelListRefresh()` similar but for auto-service management
- **Impact**: Both poll provider `/v1/models` endpoints independently with similar filtering logic (chat routes, context window updates). Could share a common provider abstraction.

**Eligibility/Routing Logic**:
- `internal/bridge/bridge.go:1258-1295` - `eligible()`, `order()` for account rotation
- `internal/autosvc/tier.go:58-77` - `CanServe()` method on `AccountState`
- **Impact**: Tier eligibility rules are duplicated; bridge has its own `ineligibleReasons()` (line 1222) separate from autosvc's approach.

### 4.3 Hand-Rolled Parsers

| Parser | Location | Lines | Complexity | Assessment |
|--------|----------|-------|------------|------------|
| `parseEnvAssignments` | `autosvc/env.go:296` | ~50 | Manual line-by-line parsing with quote handling, whitespace, comments | **HIGH RISK** - Complex shell-like syntax parsing implemented from scratch |
| `splitShellTokens` | `autosvc/providerjson.go:183` | ~40 | State machine for quote-aware tokenization | **HIGH RISK** - Critical for RC file parsing |
| `loadLegacyTSV` | `autosvc/state.go:131` | ~40 | TSV parsing with field extraction | **MEDIUM RISK** - Legacy support code |
| `parseRCEntries` | `autosvc/providerjson.go:93` | ~35 | RC file model parsing with flag application | **MEDIUM RISK** - Complex flag handling |
| `stripMatchingQuotes` | `autosvc/env.go:139` | ~8 | Quote stripping | **LOW RISK** - Simple utility |

**Observation**: The Rust port (`/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/rust/crates/omega-agent-studio/src/env.rs:468`) has a duplicate `parse_env_assignments` function in both `omega-auth` and `omega-agent-studio` crates, suggesting this logic should be shared.

---

## 5. File Size Distribution

### Largest Files by Line Count

| Rank | File | Lines | Package |
|------|------|-------|---------|
| 1 | `internal/bridge/bridge.go` | 1649 | bridge |
| 2 | `internal/autosvc/mediafix.go` | 1227 | autosvc |
| 3 | `internal/bridge/hardening_test.go` | 1074 | bridge |
| 4 | `internal/autosvc/probe.go` | 1027 | autosvc |
| 5 | `internal/autosvc/clients.go` | 991 | autosvc |
| 6 | `internal/autosvc/cli.go` | 904 | autosvc |
| 7 | `internal/bridge/responses.go` | 873 | bridge |
| 8 | `internal/autosvc/service.go` | 874 | autosvc |
| 9 | `internal/autosvc/state.go` | 857 | autosvc |
| 10 | `internal/bridge/anthropic.go` | 591 | bridge |

---

## 6. Summary Counts

| Metric | Count |
|--------|-------|
| `go vet` issues | 0 |
| `gofmt` issues | 0 |
| Test failures | 0 |
| Tests skipped (require live creds) | 6 |
| TODO comments in Go files | 0 |
| FIXME comments in Go files | 0 |
| Error discard statements (`_ =`) | 200 |
| Go files with error discards | 37 |
| God object files (>1000 lines) | 2 |
| Hand-rolled parsers | 5 |
| Duplicate state type definitions | 2 (bridge vs autosvc) |

---

## 7. Recommendations

1. **bridge.go refactoring**: Consider splitting into sub-packages (`http`, `routing`, `rotation`, `catalog`) to reduce cognitive load.

2. **Parser sharing**: The `parseEnvAssignments` function exists in both Rust auth and autosvc crates; consider extracting to a shared library in Go as well.

3. **Error handling**: Add error logging for production discards in HTTP response encoding paths (`bridge.go:589`).

4. **State synchronization**: Document the relationship between bridge's `persisted*` types and autosvc's `ModelState`/`AccountState` to prevent drift.
