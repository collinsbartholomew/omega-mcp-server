# R7 — Character/Scene Consistency & AI-Film Production Workflow (Phase 1 research)

Agent: R7 · Date: 2026-11-02 · Status: complete (saved late, after A2 flagged it missing).

## 1. Consistency techniques
- Fixed seeds per shot (seed=0 semantics [UNVERIFIED]; log effective seed + model + prompt hash on the asset; seeds don't transfer across models/resolutions).
- Locked prompt templates per character (character_references extended with prompt_template slots: subject/clothing/lighting=LIGHT-01/camera/motion/negative), referenced by version per shot.
- Reference-image conditioning: hosted FLUX Klein edit models (image field names [UNVERIFIED]); self-hosted IP-Adapter/InstantID/PuLID/FaceID + ControlNet pose/depth for staging.
- LoRA per hero character (kohya_ss/OneTrainer, 15-30 images); FLUX.1-dev-derived LoRAs inherit non-commercial restriction — prefer schnell (Apache-2.0)/SDXL base for shipped work.
- Clip chaining: first/last-frame conditioning (Runway/Veo/Kling/Hailuo/Luma), SVD image-to-video from locked keyframes (1024x576 16:9 native), fixed seed+motion_bucket_id+noise_aug_strength.

## 2. Continuity manager design
Migration 002 extensions: character_references += reference_image_asset_id, seed, prompt_template, negative_prompt, lora_asset_id, lighting_ref; environment_references += reference_image_asset_id, depth_map_asset_id, prompt_template, lighting_ref; new lighting_refs (LIGHT-01: night exposure, torch color temp, shadow direction, fog); scene_specs += start/end_frame_asset_id, seed, prompt_template_version, required_assets JSONB, duration_sec, depends_on; assets += version, parent_asset_id; new asset_approvals audit table.
Visual continuity: extract SHOT-N last frame vs SHOT-(N+1) first frame; ffmpeg ssim/psnr and/or CLIP cosine (open_clip ViT-B/32 local); store score+threshold+verdict in continuity_checks; flag-not-alter (never regenerate approved assets).
Defects: genID() process-local counter (manager.go:151-164, now atomic but not cross-process — use uuid); CheckContinuity compares only text states (manager.go:96-104), no visual check, no locked-asset presence check.

## 3. Shot planning SHOT-01..14
Graph: 01 establishing (ENV-01+LIGHT-01) -> 02-04 soldiers/torches -> 05-08 boy beats (depend on 02/03 end frames) -> 09-11 villagers -> 12 approach -> 13 SEAL-01 impact -> 14 resolve. Shot submittable only when deps approved + continuity passed. Per-shot locked prompt template structure documented; pipeline: keyframe (FLUX Klein edit w/ char ref) -> SVD/Cosmos3-Nano i2v at 16:9, fixed seed stored.

## 4. Great Seal (SEAL-01)
Locked external file = source of truth; never text-to-image/3d. SHOT-13: ffmpeg overlay of the actual file (scale/rotate/opacity keyframes, gblur+screen glow, shockwave), preserving source pixels; QC composite for byte-identical logo (pin SHA-256 in asset metadata). If 3D needed: TRELLIS image-to-3d from the PNG only.

## 5. Quality gates
quality/controller.go rules are stubs returning true. Real ffprobe-backed rules: image min resolution/aspect/magic-byte sniff/size>0; video min duration, fps=24, codec, blackdetect ratio, non-black first/last frame; audio stream present, >=44.1k, loudness within target (ebur128/loudnorm), TP < -1 dBTP. Gate order: register_asset -> QC -> approve_asset (write approved/approved_by/approved_at + audit; currently echo stub tools.go:530) -> check_continuity -> assemble_timeline eligibility.

## 6. Audio-visual sync
Script -> per-line TTS takes (separate assets) -> word timestamps (Parakeet/Whisper) -> SRT per shot. SFX per shot: footsteps, armor, torch, wind, cries, seal impact (SH-13). Music cue sheet. Video endpoints return silent video; Nemotron voicechat never for narration.

## 7. Versioning & approvals
assets version + parent_asset_id; supersede = new version, old immutable; locked assets (BOY-01, SEAL-01, LIGHT-01, ENV-01) re-version only via explicit unlock + audit. Approve via MCP approve_asset now (dashboard later); append-only audit log: actor/action/asset/before-after/timestamp.

## 8. Edge cases
seed drift across models; reference image ignored at high cfg (face-similarity QC via FaceID distance); lighting drift (pin LIGHT-01 values; lighting-embedding comparison); aging/proportion drift (LoRA + ControlNet openpose); background movement between shots (ENV-01 ref + depth ControlNet; masked SSIM); logo distortion (overlay only); no lip-sync in SVD (plan Act-One/Veo for BOY-01 dialogue or ADR); torch flicker continuity (composite flicker as overlay layer); fog density drift (pin + haze metric); shot duration vs narration mismatch (duration_sec in scene_specs, QC +-0.5s, tpad/trim).

## 9. Open questions
Klein edit wire fields + multi-ref cap [UNVERIFIED]; our key's SVD/Cosmos3-Nano enablement + sync/202; SVD checkpoint license for commercial; lip-sync provider + cost; CLIP threshold calibration; self-host GPU budget vs hosted spend at 14 shots x N takes; ffprobe QC thresholds; migration 002 owner/timing.
