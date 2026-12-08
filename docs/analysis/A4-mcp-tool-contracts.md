# A4 — Final MCP Tool Contracts (Phase 2)

Agent: A4 · Date: 2026-11-02 · Status: complete.

## Conventions
- SDK v1.8.0 generic handlers; execution failures -> CallToolResult{IsError:true} + structured error {code,message,retryable,status_code}; Go error only for protocol faults (-32602 schema, -32601 unknown tool).
- Never base64 media over MCP (4MiB cap); asset_ref + presigned media_url + media_url_ttl_sec.
- Annotations: readOnlyHint on list/get/check; destructiveHint on approve_asset/cancel_job/export_video/assemble_timeline; idempotentHint where keyed.

## Tool table (21)
Generation (all async, return {job_id,status} fast, accept idempotency_key): list_models (filters category/approved/verified/healthy + cursor pagination, sorted by category,id — fixes map-order bug), generate_image (prompt<=8192, w/h whitelist), edit_image (asset_ref), generate_video (duration<=model limit), animate_image (asset must be approved), generate_speech (text, voice_ref; adapter chunks <=350 chars), generate_sound_effect, transcribe_audio, generate_3d_asset (TRELLIS prompt<=77).
Jobs: submit_generation_job (params object, asset_refs[], idempotency_key UNIQUE -> duplicate returns original), get_job_status (status enum + progress + error{code,message,retryable}; supports notifications/progress with progressToken), cancel_job (terminal-state -> job_not_cancellable), retry_failed_job (DECISION: resets SAME job id to available with backoff LEAST(60*2^attempts,3600)s, history in job_events), get_job_result (asset_ref, presigned media_url, asset metadata incl sha256/seed/model).
Production (replace stubs): register_asset (writes assets row w/ storage_key/sha256/version; idempotent via unique storage_key), approve_asset (actor required; writes asset_approvals + audit_log; locked assets refuse w/o unlock:true+actor -> asset_locked), get_character_reference (full locked record + presigned reference image + prompt_template + seed + lora + lighting_ref), get_scene_specification (full scene_specs incl depends_on/required_assets/duration_sec), check_continuity (text+visual ssim/psnr/CLIP; records continuity_checks row verdict pass/warn/fail; flag-not-alter; verdict=fail is data not IsError), assemble_timeline (creates timelines+timeline_clips with order_index; clips must be approved), export_video (enqueues export job row with preset/resolution/fps=24 default/loudness -14 LUFS; returns export_id).

## Error taxonomy (typed ToolError{Code,Message,Retryable,StatusCode})
invalid_model, model_unverified, model_denied, content_policy_violation, rate_limited, provider_error, job_not_found, invalid_asset, not_approved, asset_locked, queue_full, storage_error, job_not_completed/not_failed/not_cancellable, invalid_params, invalid_timeline, reference_not_found, spec_not_found. Adapter maps: 400/422->content_policy_violation, 401/403->model_denied, 404->invalid_model/job_not_found, 429->rate_limited, 5xx->provider_error.

## Async pattern
submit fast (<10s within Crush timeout 300) -> poll get_job_status (progressToken -> notifications/progress) -> cancel via ctx -> state only in PG, startup requeue of stale running.

## Resources
asset://<asset_id> resource + asset:///{+path} template for browsing; prompts skipped v1.

## Crush wiring
crush.json: {"mcp":{"omega-media":{"type":"stdio","command":"$OMEGA_MCP_BIN","env":{"NVIDIA_API_KEY":"$NVIDIA_API_KEY","DATABASE_URL":"$DATABASE_URL"},"timeout":300}}}; CLI crush mcp add ... --timeout 300; permissions.allowed_tools to skip prompts; secrets via $VAR only. HTTP mode: mux.Handle("/mcp", NewStreamableHTTPHandler(getServer, {Stateless:true})) + bearer auth + Origin validation + bind 127.0.0.1 (fix main.go stdio fallback).

## Validation rules
prompt/text non-empty <=8192 (TRELLIS 77); model_id must be verified (+approved for production); asset_ref must exist with storage_key (resolve via DB only, never raw URI — traversal-safe); w/h whitelist per model; enums for preset/resolution/fps/loudness; idempotency_key <=128 chars.

## Edge cases
client disconnect (job continues in PG); >4MiB -> 413; concurrent handlers (pgxpool+FOR UPDATE); restart requeue; EPIPE clean shutdown; Unicode via PG UTF-8; tool-name collisions -> namespace; queue_full 503+Retry-After; reaper DB NOW() heartbeat 15s/stale 120s; job timeout >= video duration; duplicate idempotency_key concurrent -> single job; continuity on shots w/o frames -> warn; approve locked SEAL-01 -> asset_locked; export missing clips -> invalid_timeline; presign expiry -> re-call get_job_result.

## Open questions
storage backend + presign TTL (propose S3-compatible 1h); allowed_tools glob syntax; stateless vs stateful HTTP (stateless v1); resources vs tools-only (resources v1); per-tool vs server timeout; NVIDIA schemas [UNVERIFIED] -> Phase 3 endpoint runner gates verification.
