# R4 — MCP Go SDK + Crush Integration (Phase 1 research)

Agent: R4 · Date: 2026-11-02 · Status: complete. Built on verified facts in AGENT-JOURNAL.md §3.

## 1. Tool contracts (21 tools, spec §6; registered tools.go:26-134)
SDK v1.8.0 generic handler signature with json/jsonschema tags; fields without omitempty are required.
- Generation (9): list_models, generate_image, edit_image, generate_video, animate_image, generate_speech, generate_sound_effect, transcribe_audio, generate_3d_asset
- Jobs (5): submit_generation_job, get_job_status, cancel_job, retry_failed_job, get_job_result
- Production (7): register_asset, approve_asset, get_character_reference, get_scene_specification, check_continuity, assemble_timeline, export_video — ALL 7 ARE STUBS (tools.go:469-571, canned/echoed data; check_continuity hardcodes consistent:true)
- Error semantics: handlers currently return Go errors -> JSON-RPC errors. Execution failures (unknown job_id, provider 4xx) should return CallToolResult{IsError:true} instead; get_job_status smuggles error into output field (tools.go:401).
- Annotations: none set. Recommend readOnlyHint:true for list/get/check tools; destructiveHint:true for approve_asset, cancel_job, export_video.

## 2. Async long-job pattern
generate_* -> orchestrator.Submit -> return {job_id, status} immediately; get_job_status polls; cancel via ctx. Crush MCP timeout default 10s -> register with --timeout 300. NEVER return base64 media (4MiB DefaultMaxRequestBodyBytes); return asset_ref + presigned URL (tools.go:200,465 currently hardcode ""). Job state must live in PostgreSQL so polls survive restarts.

## 3. Transports
- stdio for Crush: server.Run(ctx, &mcpsdk.StdioTransport{}); logs to stderr only. crush.json snippet: {"mcp":{"omega-media":{"type":"stdio","command":"$OMEGA_MCP_BIN","env":{"NVIDIA_API_KEY":"$NVIDIA_API_KEY","DATABASE_URL":"$DATABASE_URL"},"timeout":300}}}; CLI: crush mcp add omega-media --type stdio --command ... --env ... --timeout 300. permissions.allowed_tools to skip prompts.
- Streamable HTTP for dashboard: mcp.NewStreamableHTTPHandler(getServer, &mcp.StreamableHTTPOptions{Stateless:true}); mux.Handle("/mcp", handler). Stateless = no Mcp-Session-Id, self-contained POSTs, LB-safe; stateful issues session id. DEFECT: main.go:100-103 http branch falls back to StdioTransport and swallows error.

## 4. Protocol details
initialize handshake + protocolVersion negotiation (SDK v1.8.0 speaks 2026-07-28, falls back to 2025-11-25/2025-06-18); tools/list + tools/call; JSON-RPC 2.0 newline-delimited on stdio; HTTP POST /mcp Accept: application/json, text/event-stream; keep-alive 30s; notifications/message logging; resources via AddResource/AddResourceTemplate (asset://<id> URIs, bytes behind presigned URLs); jsonschema tags via google/jsonschema-go (currently // indirect in go.mod:16 — make direct); add missing jsonschema descriptions on job tool inputs (tools.go:373-447).

## 5. Security
stdio server inherits user privileges; crush.json is trusted code — register only vetted binary via $OMEGA_MCP_BIN, secrets via $VAR env expansion, never plaintext. HTTP: bind 127.0.0.1, bearer/OAuth auth, validate Origin (DNS-rebinding), use disabled_tools to hide unimplemented destructive tools from the agent.

## 6. Defects in current code (file:line)
1. cmd/media-mcp/main.go:17-18 duplicate registry import (named + blank).
2. main.go references signal.NotifyContext/os.Interrupt/syscall.SIGTERM but imports missing os, os/signal, syscall (:3-20) — does not compile as shown (verify with go build).
3. main.go:100-103 http branch -> StdioTransport, error swallowed.
4. tools.go:157 list_models iterates map -> nondeterministic order; sort by ID.
5. tools.go:469-571 seven production stubs.
6. tools.go:28-133 no Annotations, no IsError results.
7. tools.go:200,465 asset_ref/media_url placeholders; no storage/presign wiring.
8. go.mod:16 jsonschema-go indirect but relied upon.
9. No input validation (empty model_id/prompt accepted).

## 7. Edge cases
client disconnect mid-call (ctx cancel; job continues in PG — correct); concurrent handlers (use pgxpool + FOR UPDATE/unique constraints); malformed args -> -32602 via SDK schema validation + semantic validation in handlers; unknown tool -> -32601; server restart -> startup reconciliation requeues/marks failed jobs; >4MiB payload -> 413; Unicode prompts round-trip via PG UTF-8; tool name collisions across servers (namespace prefix); sessionless HTTP = no server push; EPIPE on stdio = normal shutdown, never panic to stdout.

## 8. Open questions
storage backend + presign TTL; Crush allowed_tools glob syntax for MCP tools; stateful vs stateless HTTP for dashboard; asset:// resources vs tools-only v1; per-tool timeouts vs server-wide; retry_failed_job same vs new ID; list_models pagination/sort; NVIDIA schemas still [UNVERIFIED].
