# R3 — NVIDIA Hosted Audio/Speech APIs (Phase 1 research)

Agent: R3 · Date: 2026-11-02 · Status: complete. Unprobed facts tagged [UNVERIFIED].

## 1. TTS — Magpie family
- Hosts: integrate.api.nvidia.com/v1 (OpenAI-compatible + `/v1/asr`); ai.api.nvidia.com `/v1/genai/...`; NVCF per-function hosts `https://<function-id>.invocation.api.nvcf.nvidia.com/...` (HTTP) and `grpc.nvcf.nvidia.com:443` with function-id metadata. models.yaml audio paths (/v1/genai/nvidia/magpie-tts-zeroshot :305, /v1/genai/nvidia/nemotron-voicechat :335) are GUESSES, keep verification: pending.
- Magpie TTS Multilingual: NVCF function 877104f7-e885-42b9-8de8-f6e4c6303969; HTTP POST /v1/audio/synthesize + GET /v1/audio/list_voices; gRPC RivaSpeechSynthesis/SynthesizeOnline (8 MiB max msg). Request (Riva SynthesizeSpeechRequest): text, voice_name (e.g. Magpie-Multilingual.EN-US.Aria, ~86 voices), language_code BCP-47, sample_rate_hz (22050/44100/48000), encoding LINEAR_PCM|OGGOPUS, zero_shot_data {audio_prompt, quality, transcript} (gRPC only), custom_dictionary. Response SynthesizeSpeechResponse {audio, meta, id}; HTTP non-streaming returns WAV; streaming via /invocations/stream. Practical text budget ~350 chars per hosted HTTP response [client-observed, not documented]. 7 languages.
- Magpie TTS ZeroShot (voice cloning): catalog id nvidia/magpie-tts-zeroshot on integrate /v1/models, modalities [text,audio]->[audio], attachment:true, cost 0, context 8192. Exact REST path and voice_sample wire field [UNVERIFIED - probe Phase 3]. Example voice id Magpie-ZeroShot-Multilingual.Female. Self-host NIM exists (gRPC 50051 sidecar).
- OpenAI-compatible /v1/audio/speech: self-hosted NIMs only [UNVERIFIED on hosted].
- Riva TTS: gRPC on NVCF function ids (e.g. 0149dedb-...), stock voices, streaming; no hosted REST [UNVERIFIED].

## 2. Nemotron VoiceChat
Full-duplex speech-to-speech (NVIDIA-NemotronLabs-VoiceChat-11B, 44GB NeMo), free on models.dev. Transport: WebSocket /v1/realtime, OpenAI-realtime-style events (session.update, input_audio_buffer.append base64 PCM 16kHz mono, response.output_audio.delta, output 22.05kHz, single "Aria" voice). Turn-taking agent, not synthesis API -> NOT for cinematic narration (spec §7). Keep models.yaml speech_to_speech, evaluation-only.

## 3. ASR / transcription
- Hosted batch: POST https://integrate.api.nvidia.com/v1/asr multipart (file + model=nvidia/parakeet-ctc-0_6b-asr). Catalog ids: parakeet-rnnt-1.1b, canary-1b, riva-asr. Whether /v1/audio/transcriptions (OpenAI-compatible) also exists on integrate: [UNVERIFIED]; that shape is confirmed on self-hosted NIMs (multipart file+language -> {"text"}); 16kHz mono WAV recommended.
- Parakeet family: tdt-0.6b-v2 (EN), tdt-0.6b-v3 (25 langs), tdt-ctc-110m flash, ctc-0.6b, rnnt-1.1b — mostly downloadable (HF .nemo) + NIM containers; hosted via integrate /v1/asr and NVCF gRPC function 71203149-... (rnnt). TDT gives word/segment timestamps natively (needed for subtitles). Diarization NOT on Parakeet batch (nemotron-asr-streaming has <=8 speakers).
- Canary: canary-1b CC-BY-NC-4.0 (non-commercial - blocks commercial release), canary-1b-v2 (25 langs, word+segment timestamps, translation), flash variants — downloadable only [UNVERIFIED hosted].
- Whisper large-v3: downloadable only; use OpenAI-compatible /v1/audio/transcriptions elsewhere or faster-whisper self-host.
- Riva streaming ASR: gRPC StreamingRecognize on NVCF — interactive only.
- NVCF 202 + NVCF-REQID polling applies to audio endpoints too (R1 pattern).

## 4. Music/SFX — none on NVIDIA
No hosted music/SFX generation exists. Track-2/3 alternatives: Stable Audio (text-to-audio <=~4min, ambient beds), ElevenLabs (/v1/sound-generation SFX + Music API + v3 TTS w/ word timestamps), Suno/Udio (full score), Freesound (licensed foley: footsteps, armor — license certificate). Check commercial terms per provider.

## 5. Go audio adapter design
- Chunking: split narration at sentence boundaries, chunks <= ~350 chars and <= 8192 ctx; per-chunk takes stored separately, concat via ffmpeg; never split mid-word/mid-SSML.
- SSML passthrough [UNVERIFIED for hosted Magpie] else convert to pauses.
- Voice ref: base64 JSON (voice_sample/audio_prompt + transcript) or multipart or presigned URL [UNVERIFIED which]; pre-resample to 16/22.05/44.1kHz mono; enforce duration cap (expect 3-30s, probe).
- Response: accept binary wav/mp3 OR JSON audio/audio_base64/data[].b64_json/URL; sniff magic (RIFF/ID3); 202+NVCF poll; parse WAV header/ffprobe for duration+rate; persist to storage; populate GenerationResult SizeBytes/DurationSec (interface.go:24-25).
- Transcription -> SRT (HH:MM:SS,mmm) / VTT; verbose_json + timestamp_granularities[]=word; cues <=2 lines/42 chars, 1-7s.
- Timeouts: TTS 120-300s, ASR 300-600s, NVCF poll 5s/900s, ctx cancellation propagated.

## 6. Defects in current code (file:line)
1. models.yaml:305,335 guessed audio paths; no ASR entry at all despite registry.CapTranscription (types.go:35).
2. adapter buildRequestBody (adapter.go:216-230) always {"prompt"} JSON; Accept: application/json forced (:118-119); Generate JSON-decodes only (:132-135) — no multipart/binary/202.
3. NVIDIAResponse (:232-239) lacks audio/timestamps/sample_rate fields.
4. GenerationRequest.Input io.Reader (interface.go:13) never read; SizeBytes/DurationSec never populated.
5. GetJobStatus/CancelJob/GetResult hardcode fictional /v1/jobs/* (:148,178,198); HealthCheck GET /v1/models (:82) only fits integrate host.

## 7. Edge cases
ephemeral text/chunking limits; SSML; voice sample constraints; binary vs b64 vs URL responses; data: prefix; raw LINEAR_PCM needs WAV header; zero-byte/silence detection (RMS QC); 401/403 entitlement, 404 not enabled, 422, 429+Retry-After, 5xx jitter, 202 poll; 8MiB gRPC msg cap -> stream long audio; ASR edge cases (silence, duration cap, no diarization on Parakeet, CTC lacks timestamps -> use TDT/verbose_json); SRT/VTT cue rules; idempotency (re-POST double-bills; chunk resume from last take); never log nvapi key (error paths include bodies adapter.go:129 — scrub); presigned URL expiry; rpm + parallelism cap; UTF-8/CJK/emoji; numbers/dates per language.

## 8. Open questions
1. Exact hosted route+schema for magpie-tts-zeroshot (integrate vs ai.api vs NVCF function id); /v1/audio/speech support. 2. Does integrate serve /v1/audio/transcriptions too; which Parakeet/Canary ids enabled on our key; word timestamps + diarization. 3. NVCF function id for zeroshot; sample limits/encodings/streaming. 4. Stability of NVCF function ids per account. 5. Licensing: trial terms evaluation-only; Canary CC-BY-NC-4.0 blocking; Parakeet license; voice-cloning consent for BOY-01 voices. 6. Music/SFX provider choice + licenses; loudness target (e.g. -16 LUFS). 7. Self-host NIM fallback (parakeet-tdt-0.6b-v2, magpie sidecar) — NGC entitlement, local GPU feasibility.
