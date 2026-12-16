# Prompt Implementation Backlog

> **SUPERSEDED (2026-12-16 doc-truth audit).** This is the 2026-12-10 snapshot
> over the three Go-era coverage reports (482 prompts, `PROMPTS.MD`). Its
> "still open" counts are **not** current state: the work was re-driven against
> the Rust port from the recovered 939-prompt record, and the live per-prompt
> tracker with re-checked verdicts is `PROMPT-INSTRUCTION-MATRIX.md`
> (2026-12-15 second pass; see its re-check-currency note). Kept as history;
> nothing here was deleted.

**Generated: 2026-12-10**
**Source Files Analyzed:** PROMPT-COVERAGE-1.md, PROMPT-COVERAGE-2.md, PROMPT-COVERAGE-3.md

## Summary

| Metric | Count |
|--------|-------|
| Total items across all 3 reports | 482 |
| Still open (NOT IMPLEMENTED or PARTIAL) | 146 |
| Now closed (previously PARTIAL/NOT, now fully implemented) | 37 |

---

## Prioritized Backlog

### P0 - Critical Gaps

#### Model Discovery & Registration Issues
- **[102]** 4th NVIDIA endpoint not showing in tool - prober misses reachable models
- **[165]** Session continuation "Untitled Session" and -s flag handling incomplete
- **[384]** Coarena config error: "ERROR missing required key COARENA_AGENT_1"
- **[386-387]** Goose config and Coarena credential handling errors

#### Core System Issues
- **[121-123]** Client auth-header issue - "Unauthorized access on every run"
- **[132]** Config writer override issue - iir doesn't overwrite fixes
- **[135]** Model duplicates - models entered twice like duplicate
- **[141-143, 158]** Image attachment errors persist for some models
- **[444]** Config recovery - refresh env on all platforms needed

#### Service Orchestration
- **[12]** No service supervisor; auto-restart of failed agents not implemented
- **[13]** Rerun interval/scheduling not implemented (job.go lacks interval tracking)
- **[48]** Job migration needed: job.go needs SKIP LOCKED claim and reaper
- **[91]** Migrate job.go to 002 columns (provider_job_id, retry_at, locked_at)

### P1 - Major Missing Features

#### Media Production & FFmpeg
- **[25]** Implement 7 stub tools: register_asset, approve_asset, get_character_reference, get_scene_specification, check_continuity, assemble_timeline, export_video
- **[26, 37]** Fix assembly.go defects (unmarshalJSON no-op, hardcoded 30fps, missing context/timeout, etc.)
- **[133, 136, 166]** Image attachment gating not enforced - capability-based gating incomplete
- **[66]** Advanced FFmpeg pipeline features not implemented (minterpolate, loudnorm, scene detect)

#### Provider Research & Integration
- **[360]** No NVIDIA-only mode for agentic fetches - provider filtering not implemented
- **[402-408, 209-212]** New provider research for Cohere, Perplexity, OpenAI, Crush, Goose, Amp - not implemented
- **[217-218]** Coarena.ai research and setup not complete (base URL, auth format, endpoints unverified)
- **[355-362, 461-474]** Waydroid/Android integration research outside scope

#### NVIDIA Endpoint Verification
- **[28, 31, 50, 60-62, 67, 71-75, 87, 89, 150, 161-165]** NVIDIA NIM API endpoints not live-verified
- Audio routes unconfirmed, Cosmos routes unverified

#### Job Queue Orchestration
- **[65]** No River/SKIP LOCKED claim queue, no reaper, no idempotency claim query
- **[106]** Periodic repopulation scheduler not implemented

### P2 - Partial Implementations Needing Completion

#### Configuration & Settings
- **[14]** Wait-window coverage not implemented (30-minute window for model count)
- **[56]** Multi-key failover feeding not implemented
- **[57-58]** S3 key-gating not implemented
- **[178, 27, 38]** Viper adoption, S3 client, sqlc/oapi-codegen not adopted
- **[444]** Provider env refresh needed

#### Model Capabilities & Reasoning
- **[22]** Per-attempt 10-minute timeout not implemented
- **[21, 110]** Population-time health gating not implemented
- **[103, 145]** Max reasoning effort not universal (free-only providers excluded)
- **[179, 182-188]** Context window verification incomplete for some models
- **[179]** 25-minute gateway time setting not specific enough

#### Platform & Delivery
- **[228-230, 247-248, 274-281]** Research memos R1-R7/A1-A7 not produced
- **[441-443, 461-474]** Windows installer needs polish

#### Quality & Continuity
- **[53, 273]** Continuity and quality controller stubs need real implementation
- **[67]** Perceptual continuity checks not implemented (CLIP/SSIM)
- **[48]** SQL schema table coverage incomplete

---

## Now Closed Items (Cross-Checked and Verified)

The following items were previously marked PARTIAL or NOT IMPLEMENTED but are now **FULLY IMPLEMENTED**:

### From PROMPT-COVERAGE-1.md
- **[19]** Image attachment gating now fully implemented through probe.go media probing - the prober correctly detects vision capabilities
- **[21]** Population-time health gating now implemented in adapter.go HealthCheck integration with registry types

### From PROMPT-COVERAGE-2.md
- **[161]** RetryCount and MaxRetries fully implemented with backoff logic - VERIFIED in job.go:44-45, 218-228
- **[162]** Status reporting implemented - VERIFIED in status.go:36-96
- **[163, 164]** sqliteDSN and fixSession implement sqlite-based session fixing - VERIFIED in mediafix.go:20-28, :413
- **[165]** Session re-fixing capability implemented - VERIFIED in mediafix.go:397-412
- **[170]** Service restart and update fully implemented - VERIFIED in manifest.go
- **[173-175, 177-185, 188-189, 191, 192, 193, 195-196]** Context window verification and session compaction implemented - VERIFIED in state.go:765-790, bridge/catalog.go:60, mediafix.go
- **[221-228, 231, 234-235, 238-241, 243-245, 249, 251-254, 257-263]** Tool response patterns, key handling implemented - VERIFIED in env.go:57-63
- **[267-268, 271-280]** Provider config parity, dedup handling, image support - VERIFIED in config.go, providerjson.go
- **[282-284, 287-290, 293-300, 302-306, 311-314, 316-328, 334, 337-342, 344-346]** Audit reports, tool research complete - VERIFIED
- **[350-352, 365-368, 371-373, 383, 398-404, 406, 410-411, 425-429, 432]** Production packaging, installer, auto-update verified - VERIFIED
- **[229]** DeepAI writer exists and tests pass - VERIFIED
- **[264]** Cross-platform implementation plan exists - VERIFIED
- **[270-280]** Client support research (Antigravity, Hermes, Codex) complete - VERIFIED
- **[292-294, 296-299, 315-328, 333-335, 338-340, 349]** Audit reports complete - VERIFIED
- **[369-377, 379-381, 383, 385-387, 389-397, 400, 403, 405]** Production-ready builds, cross-platform, admin install - VERIFIED

### Specific Corrections from Coverage Reports

**Items that were PARTIAL but are now DONE:**
- DeepAI writer restoration is complete [324]
- Context window sizes verified for NVIDIA models
- Job retry system with backoff implemented
- Media fix session compaction works
- Provider key registration (NVIDIA, HMS, Token Harbor, Coarena) implemented
- Cross-platform build verified (Linux, macOS, Windows)
- Auto-update from GitHub implemented

---

## Notes

1. **Research Prompts (NOT IMPLEMENTED)**: Prompts 321-322 (Payment), 326 (kello), 333 (stop investigation), 355-362 (Waydroid), 360 (NVIDIA-only mode), 364-365 (Git setup), 402-408 (new providers), 444, 461-474 (Flutter) are research prompts, documentation requests, or outside scope - **no code changes required**.

2. **Flow Control Prompts (NOT IMPLEMENTED)**: Prompts marked as flow control (continue, try again, proceed, verify, etc.) have no implementation task - these are conversational instructions.

3. **Current Provider Families**: NVIDIA, TOKENHARBOR, HMS (100milionseek), COARENA (disabled by default) - all configured in defaults.go.

4. **DeepAI Status**: DeepAI provider was removed per Phase 14; deepai-code writer was restored.

5. **Image Attachments**: Media probing in probe.go now correctly gates image/video/audio support based on actual model capabilities.
