# A7 — Testing & CI Strategy (Phase 2)

Agent: A7 · Date: 2026-11-02 · Status: complete. omega/tests and omega/web are empty — all scaffolding is new.

## 1. Test pyramid
- Unit (no I/O): registry loader (11 models parse, category filters, cursor sort fixes map nondeterminism, probe: section), config Load() validation (+redaction), real quality rules (blackdetect/silencedetect/ebur128/ssim on synthetic metrics), retry classifier (400/422->content_policy, 401/403->denied, 429+Retry-After, 5xx; breaker >=3 consecutive, 60s open, 4xx not breaker), ffmpeg arg builder (concat/scale/pad/setsar/fps=24/yuv420p, two-pass loudnorm, escaping, CommandContext+Setpgid), SRT generator (<=350-char chunks, cue math, VTT), idempotency key rules.
- Integration (//go:build integration; testcontainers-go + postgres:18 + minio modules; new deps): migration 002 applies clean on 001 (all new columns/tables/indexes/triggers); claim SQL concurrency (16 goroutines, each job claimed once, disjoint); reaper SQL (locked_at NOW()-120s -> available, attempts intact; heartbeat keeps fresh); unique idempotency insert concurrent -> one row; append-only triggers reject UPDATE/DELETE; MinIO content-addressed keys, multipart, presign + re-presign, traversal rejection.
- Provider-contract (httptest mock NVIDIA + golden fixtures in omega/tests/fixtures/): 200 image envelope variants (image/artifacts/data, JPEG sniff), 202+NVCF-REQID then poll 200, 429+Retry-After, 403 denied, 422 detail, 5xx; assert A4 error taxonomy, backoff timing, breaker, provider_job_id persistence.
- MCP contract: initialize handshake; tools/list = 21 tools with expected schemas; tools/call generate_image mock returns job_id fast; bad model -> IsError typed ToolError (not Go error); >4MiB reject; duplicate idempotency_key -> original job; retry_failed_job same ID + backoff; cancel terminal -> job_not_cancellable.
- API (httptest, matches openapi.yaml): /health 200; /ready 503 when pool closed; POST /v1/jobs idempotency; auth 401; queue overflow 503+Retry-After.
- ffmpeg (t.Skip if absent; runtime testsrc/sine fixtures in t.TempDir): concat 2 clips (~2s), loudnorm measure parse, ssim >= threshold, ffprobe parse, subtitles burn frame.
- E2E smoke (//go:build smoke, needs NVIDIA_API_KEY+DB): cmd/verify-endpoints --mode schema (exit codes 0/1/2/3/4/5), one tiny gen per category, asset row + storage_key + sha256.

## 2. Chaos tests (//go:build chaos, from A5 §9)
kill worker (ctx cancel + restart -> reaper requeue + provider_job_id reuse + single completion); DB down (close pool mid-job, no swallowed writes, /ready 503); 429 storm (backoff, breaker open, eventual success); corrupt object (sha mismatch detected, clean fail); ffmpeg kill (group kill, no partial final, idempotent); MCP disconnect (job continues, reconnect poll, idempotency dedupe); poison 422 -> dead-letter; queue overflow 503; presign expiry; traversal rejected.

## 3. Race/coverage/fuzz
go test -race on unit+integration (must catch non-atomic genID counter); unit >=80% internal/, overall >=60% initially; fuzz JSON envelope parsers, SRT parser, asset-ref validator, filter escaper.

## 4. CI (GitHub Actions ci.yml)
jobs: lint (gofumpt + golangci-lint with errcheck/govet/staticcheck/ineffassign/unused/gocritic/revive); vuln (govulncheck ./...); test (postgres:18 + minio services, -tags integration -coverprofile); race; coverage (codecov); build (4 binaries incl cmd/verify-endpoints + --dry-run sanity); smoke (main only, secrets, --cost-threshold $0.50); docker.

## 5. Makefile
build (4 binaries), test, test-race, test-integration, test-smoke, test-chaos, lint, vet, vuln, migrate-up/down (embedded runner), run-mcp/api/worker, verify-endpoints (pass-through), fmt (gofumpt), cover.

## 6. pre-commit
gofumpt -l -w; go vet; go test -short; trailing-whitespace/EOF fixers; gitleaks/detect-secrets (never commit NVIDIA_API_KEY/DSNs); yaml lint; optional golangci --new-from-rev.

## 7. Fixtures
omega/tests/fixtures/providers/ golden recorded responses with keys redacted ($NVAPI_KEY placeholder) + manifest.json mapping fixture->classification; regenerate via verify-endpoints --record; deterministic mock provider via OMEGA_PROVIDER_BASE_URL override serving scripted sequences (429 storm, 202->poll->200, 5xx); per-package testdata; runtime-generated ffmpeg fixtures.

## 8. Docs
README Testing section (make targets, tags table, coverage, fixture recording); docs/dev/testing.md (pyramid, contract tests, chaos runbooks, fuzz); ADRs 0001 queue hand-rolled vs River, 0002 stdio vs http, 0003 CHECK vs enum, 0004 content-addressed storage, 0005 MCP IsError semantics; CHANGELOG.

## 9. Open questions
testcontainers vs compose in CI; smoke cost cap ($0.50/run vs nightly); manual vs automated chaos ownership; coverage gate enforcement (fail vs warn); fuzz corpus size budget; Playwright when web/ lands; race on integration nightly vs every PR; golden fixture refresh policy tied to verify-endpoints diffing.
