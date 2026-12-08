# R6 — FFmpeg Media Pipeline (Phase 1 research)

Agent: R6 · Date: 2026-11-02 · Status: complete. ffmpeg n9.0.2 local.

## 1. Defects in omega/internal/production/assembly.go (file:line)
1. unmarshalJSON (:164-168) is a no-op -> GetMediaInfo (:142-161) always returns empty map. Fix: real json.Unmarshal.
2. AssembleTimeline maps only "[v0]" (:54) — no concat filter joining [v0..vN]; clips 2..N dropped/error.
3. Hardcoded 30fps frame-based trim (:47) — SVD/Cosmos clips arrive 6-25fps (R2 §7); use time-based trim=end=<sec>.
4. exec.Command without ctx/timeout/process-group kill (:60,87,126,135); cmd.Run() errors unchecked before return nil (:64,91,130,139) — failures reported as success.
5. MixAudio amix (:78) default normalize divides by N; no gain/loudnorm/resample unification.
6. ExportVideo iterates clips in slice order, ignores OrderIndex (:25,:104).
7. Filter-graph injection risk: paths interpolated into filter strings; validateAssetRef (:172-185) exists but unused.

## 2. Concat design
- concat FILTER (single invocation) for mixed inputs; concat demuxer only for same-codec same-params stream-copy.
- Per-clip normalization: scale=W:H:force_original_aspect_ratio=decrease,pad=W:H:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=24,format=yuv420p (lanczos optional).
- fps policy: master 24fps cinematic; low-fps (6-12) clips get minterpolate=fps=24:mi_mode=mci:mc_mode=aobmc:vsbmc=1 pre-pass; >=24fps plain fps=24. Never concat mixed-fps.
- Audio-less clips: anullsrc track or concat v=1:a=0 + separate audio mix.

## 3. Audio: 5-track mix/master (spec §7 tracks: dialogue, env, SFX, music, narration)
- Unify: 48kHz, aformat=fltp:stereo, aresample first_ptp=0 (drift).
- Mix: amix=inputs=5:duration=longest:normalize=0 + per-input volume; PCM 24-bit 48k intermediates.
- Ducking: [music][narration]sidechaincompress=threshold=0.015:ratio=8:attack=5:release=200.
- Two-pass loudnorm EBU R128: measure pass (print_format=json) then apply with measured values + linear=true in range. Targets: -14 LUFS streaming, -16 secondary, -27 LKFS film; TP -1 dBTP streaming / -2 film.
- Meter: ebur128=peak=true, volumedetect. Final AAC 256k 48k stereo.

## 4. Subtitles
ASR word timestamps -> SRT/VTT; cues 1-2 lines, <=42 chars, 1-7s. Burn-in: subtitles filter + force_style (libass; fontsdir= with shipped font; UTF-8 coverage). Soft: -c:s mov_text in mp4 (delivery master) + burn-in proxy for review.

## 5. Export presets
- Delivery MP4: libx264 crf18 preset slow profile high level 4.1 yuv420p +faststart, aac 256k 48k stereo, -video_track_timescale 90000, bt709 tags.
- Mezzanine: ProRes 422 (prores_ks profile 3, yuv422p10le, pcm_s24le) in MOV.
- H.265 option: libx265 crf20 tag hvc1 (~40-50% savings); H.264 default.

## 6. QC
blackdetect, silencedetect n=-35dB:d=0.5, freezedetect, signalstats+metadata=print (YAVG/YLOW/YHIGH), idet, volumedetect, astats; ffprobe -show_format -show_streams -show_error JSON (fix unmarshalJSON), assert exit code; scene-cut select gt(scene,0.3) vs SHOT boundaries; thumbnails tile=4x4 contact sheet.

## 7. Go engineering
exec.CommandContext + per-job timeout; Setpgid + syscall.Kill(-pid, SIGKILL); stderr into truncating buffer (~64KiB) included in error; per-job MkdirTemp; atomic output (tmp file + os.Rename); idempotent re-run (ffprobe-verify existing output); post-encode ffprobe verification before marking success; Statfs disk headroom ~3x estimate; filter escaping (args array, escape \ ' : , [ ], or -filter_complex_script file in temp dir; validateAssetRef before graph build); concurrency semaphore min(NumCPU/2,4), lower for minterpolate; queue via jobs orchestrator.

## 8. Edge cases
VFR (probe r_frame_rate vs avg; force fps=24); audio drift (aresample async=1 first_ptp=0, setpts, apad+shortest); missing audio stream (ffprobe check, anullsrc); corrupt input (fail fast with stderr tail, atomic rename protects); zero-length clip (reject at intake); channel layout mismatch (aformat/pan); huge files (stream, duration cap, demuxer concat when possible); ffmpeg hang (timeout+group kill, stderr-silence watchdog); non-ASCII paths (args array, LC_ALL=C.UTF-8, test unicode dir); 6fps judder (minterpolate); color range full vs limited (scale in_range=auto out_range=tv / setrange); HDR (tone-map zscale or tag consistently); frame off-by-one (prefer trim=end=sec, -count_frames verify); SAR mismatch (setsar=1 everywhere).

## 9. Open questions
master resolution (1080p24 vs 4K) + upscale strategy for 1024x576-class outputs; 24 vs 30fps deliverables; minterpolate budget per shot; soft subs + burn-in proxy vs burn-in only; loudness target per channel; ProRes mezzanine needed; PCM intermediate retention; max concurrent ffmpeg jobs; QC auto-flag vs auto-fail; OrderIndex sorting owner (caller vs AssembleTimeline).
