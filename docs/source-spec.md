# Omega Production: Complete development architecture

Architecture specification · Go + Crush + MCP · NVIDIA-hosted image, video and audio APIs · 2 November 2026

For Omega Production, I recommend building a unified AI production platform in Go, with Crush as the development agent, MCP as the interface for AI agents, and NVIDIA's cloud APIs as the first generation provider.

The platform should manage the entire creative pipeline: research, scripts, characters, environments, image references, animation, voices, sound effects, editing, quality control and final video assembly.

One important qualification before we map everything out: NVIDIA's public catalogue changes frequently, and a documented endpoint is not necessarily enabled for every account. The architecture below distinguishes documented hosted APIs from downloadable models and from endpoints that still require account-level verification.

## 1. Verified NVIDIA model catalogue for the media system

The official NVIDIA visual API reference currently documents four FLUX image models, two Stable Diffusion image models, Stable Video Diffusion and Microsoft TRELLIS. NVIDIA's speech catalogue also lists hosted voice-generation and voice-chat services.

### Image generation and 3D

| Model                     | Function                          | Access status        |
| ------------------------- | --------------------------------- | -------------------- |
| FLUX.1-dev                | High-quality image generation     | Documented cloud API |
| FLUX.1-schnell            | Faster image generation           | Documented cloud API |
| FLUX.2 Klein 4B           | Image generation and editing      | Documented cloud API |
| FLUX.3 Image Klein        | Image generation and editing      | Documented cloud API |
| Stable Diffusion 3 Medium | Image generation                  | Documented cloud API |
| Stable Diffusion XL       | Image generation                  | Documented cloud API |
| Microsoft TRELLIS         | Image/text-to-3D asset generation | Documented cloud API |

### Video generation

| Model                  | Function                                       | Access status                                                 |
| ---------------------- | ---------------------------------------------- | ------------------------------------------------------------- |
| Cosmos3 Nano           | Text/image/video generation and transformation | NVIDIA-hosted preview API                                     |
| Stable Video Diffusion | Image-to-video animation                       | Documented cloud API; checkpoint/licensing conditions apply   |
| Cosmos-Transfer2.5-2B  | Control-guided video generation                | NVIDIA Build model; separate public REST access not confirmed |

### Audio generation and processing

| Model                       | Function                                                      | Access status                                |
| --------------------------- | ------------------------------------------------------------- | -------------------------------------------- |
| Magpie TTS ZeroShot         | Generate expressive speech from text and a short voice sample | NVIDIA free endpoint                         |
| Nemotron Voicechat          | Real-time voice-to-voice interaction                          | NVIDIA free endpoint                         |
| Magpie TTS Multilingual     | Multilingual speech synthesis                                 | Downloadable model                           |
| Chatterbox Multilingual TTS | Multilingual speech generation                                | Downloadable model, published by Resemble AI |
| Parakeet ASR family         | Speech transcription                                          | Mostly downloadable models                   |
| Canary-1B ASR               | Speech recognition and translation                            | Downloadable model                           |
| Whisper Large V3            | Speech recognition                                            | Downloadable model                           |

NVIDIA's speech catalogue explicitly identifies Magpie TTS ZeroShot and Nemotron Voicechat as free endpoints, while the listed multilingual TTS and ASR alternatives are marked downloadable.

## 2. The actual endpoint registry

The Go application should not hard-code every provider's model URL throughout the codebase. Instead, keep one registry containing the model identifier, base URL, route, input format, output format, supported operations and access status.

### Image and 3D routes

| Model                     | HTTP method and route                                  |
| ------------------------- | ------------------------------------------------------ |
| FLUX.1-dev                | `POST /v1/genai/black-forest-labs/flux.1-dev`          |
| FLUX.1-schnell            | `POST /v1/genai/black-forest-labs/flux.1-schnell`      |
| FLUX.2 Klein 4B           | `POST /v1/genai/black-forest-labs/flux.2-klein-4b`     |
| FLUX.3 Image Klein        | `POST /v1/genai/black-forest-labs/flux-3-image-klein`  |
| Stable Diffusion 3 Medium | `POST /v1/genai/stabilityai/stable-diffusion-3-medium` |
| Stable Diffusion XL       | `POST /v1/genai/stabilityai/stable-diffusion-xl`       |
| Microsoft TRELLIS         | `POST /v1/genai/microsoft/trellis`                     |

Base URL: `https://ai.api.nvidia.com`. These are documented route patterns, not a guarantee of account access. Check the individual API reference for request-body requirements and current availability.

### Video routes

| Model                  | HTTP method and route                               |
| ---------------------- | --------------------------------------------------- |
| Cosmos3 Nano           | `POST /v1/cosmos/nvidia/cosmos3-nano`               |
| Stable Video Diffusion | `POST /v1/genai/stabilityai/stable-video-diffusion` |
| Cosmos Transfer2.5     | No separate hosted REST route verified              |

### Audio routes

Audio needs a slightly different approach. NVIDIA's speech services do not all use the same request format, and some are real-time WebSocket-style services rather than ordinary REST generation calls.

| Service                     | Function                      | Integration                                               |
| --------------------------- | ----------------------------- | --------------------------------------------------------- |
| Magpie TTS ZeroShot         | Text-to-speech                | Use the NVIDIA-hosted model's published API specification |
| Nemotron Voicechat          | Full-duplex voice interaction | Implement the model's supported real-time transport       |
| Magpie TTS Multilingual     | Multilingual narration        | Add after hosted access is verified or deploy separately  |
| Parakeet / Canary / Whisper | Transcription and translation | Add via a verified hosted provider or cloud deployment    |

## 3. The complete system architecture

CRUSH (development agent, coding assistant and task coordinator) → Agent interface layer (Omega Media MCP, generation tools for Crush and other MCP clients) → Omega Production API (HTTP API for the dashboard and external agents) → Go application services (job orchestration with queue/retries/cancellation/concurrency limits/status tracking; image service; video service; audio service; 3D asset service; quality control; continuity manager) → Provider adapter layer (NVIDIA API adapter; additional cloud providers; future self-hosted NIM adapters) → Persistence and storage (PostgreSQL for jobs/projects/metadata/approvals; object storage for images/audio/video/3D files).

## 4. Recommended Go project structure

```
omega/
├── cmd/
│   ├── media-mcp/main.go
│   ├── api/main.go
│   └── worker/main.go
├── internal/
│   ├── mcp/
│   ├── api/
│   ├── config/
│   ├── auth/
│   ├── providers/
│   │   ├── nvidia/
│   │   ├── registry/
│   │   └── adapters/
│   ├── generation/
│   │   ├── images/
│   │   ├── videos/
│   │   ├── audio/
│   │   └── assets3d/
│   ├── jobs/
│   ├── storage/
│   ├── continuity/
│   ├── quality/
│   ├── production/
│   └── database/
├── migrations/
├── configs/models.yaml
├── web/
├── tests/
├── go.mod
└── README.md
```

Start with one deployable application that contains the MCP server, provider adapters and job manager. Split into separate processes only when workload or reliability requirements justify it.

## 5. The model registry should be data-driven

Each model should have a registry entry with: id, provider, category, capabilities, access (type, verification), endpoint (base_url, path, method), limits, output (media_type), production.approved. Track last successful health check, last successful generation, account permission status, rate limits and known errors, input size and duration limits, price/quota information, licensing and commercial-use restrictions, and whether the model is approved for final production.

## 6. MCP tools to implement

Generation tools: `list_models`, `generate_image`, `edit_image`, `generate_video`, `animate_image`, `generate_speech`, `generate_sound_effect`, `transcribe_audio`, `generate_3d_asset`.

Job management tools: `submit_generation_job`, `get_job_status`, `cancel_job`, `retry_failed_job`, `get_job_result`.

Production and asset tools: `register_asset`, `approve_asset`, `get_character_reference`, `get_scene_specification`, `check_continuity`, `assemble_timeline`, `export_video`.

Return structured results including job ID, status, selected model, asset reference and errors. Never return enormous base64 payloads when a stored asset reference suffices.

## 7. Audio production architecture

Five independent tracks: (1) dialogue and narration via a TTS adapter, scripts and takes stored separately; (2) environmental sound (wind, leaves, distant cries, fire crackling, footsteps, armor movement) via a sound-effects generation provider or licensed sound library; (3) music and score via a dedicated music-generation provider or commissioned composition; (4) mixing and mastering with FFmpeg and an audio-processing library to target loudness; (5) transcription and subtitles stored alongside final audio.

Voice generation, music generation, sound-effect generation and audio understanding are different tasks. Nemotron Voicechat is designed for interactive conversation; it must not be auto-selected for cinematic narration.

## 8. Character and environment consistency

The production database should maintain a versioned record for every important asset: `BOY-01` (face, hair, body proportions, age appearance, tunic, sandals, dirt), `SOLDIER-01..N` (garments, weapons, armor, silhouette, torch position), `VILLAGER-01..N` (garments, body type, facial features, recognition reaction), `ENV-01` (ruined settlement layout, trees, walls, columns, fog, ground), `LIGHT-01` (night exposure, torchlight, shadow direction, cold illumination), `SEAL-01` (exact externally supplied Omega Production logo reference), `SHOT-01..14` (start state, end state, camera position, motion, continuity requirements).

The Great Seal is a locked source asset. Never ask a general image-generation model to recreate it from a text description if exact logo fidelity is required.

The continuity manager should compare the final frame of one clip against the next clip's planned opening state, flag inconsistencies for review, and never silently alter approved assets.

## 9. Development sequence

1. Foundation: Go repository, configuration, secret handling, logging, database migrations, automated tests.
2. NVIDIA endpoint verification: a test runner that checks every candidate model, authentication, input format, output format and actual generation capability; save results in the registry.
3. Image generation: first verified image adapters; character, environment and logo-reference assets.
4. Video generation: Cosmos3 Nano and Stable Video Diffusion where access and input formats are confirmed; alternative providers for production-grade character animation.
5. Audio generation: hosted TTS first, then effects, music and transcription providers separately.
6. MCP and dashboard: connect tools to Crush; build the browser interface for reviewing and approving assets.
7. Production orchestration: clip queue, dependencies, continuity checks, timeline assembly, final export.
8. Research system integration: connect the separate historical research agents and their archive to the same project and asset-management infrastructure.

## 10. Final technology choices

| Component                          | Recommended technology                                                 |
| ---------------------------------- | ---------------------------------------------------------------------- |
| Backend                            | Go                                                                     |
| MCP                                | Official MCP Go SDK                                                    |
| HTTP API                           | Go `net/http` or a lightweight router                                  |
| Database                           | PostgreSQL                                                             |
| Initial local development database | SQLite if needed                                                       |
| Job queue                          | PostgreSQL-backed queue initially; Redis or another queue if justified |
| Object storage                     | S3-compatible storage                                                  |
| Media processing                   | FFmpeg                                                                 |
| Dashboard                          | TypeScript and React                                                   |
| API documentation                  | OpenAPI                                                                |
| Deployment                         | A small service initially; cloud workers as workloads grow             |
| Secrets                            | Environment variables locally, managed secrets in production           |
| Tests                              | Unit, integration and provider-contract tests                          |

Keep the provider layer replaceable. For commercial releases, verify each service's terms: NVIDIA trial endpoints are intended for evaluation and prototyping, not automatically for commercial production.

## Product context (from the source brief)

Omega Production is a studio producing a cinematic opening sequence. Key elements referenced: a boy, soldiers with torches and armor, villagers, a ruined settlement with trees/walls/columns/fog, night lighting, the "Great Seal" logo, and an enormous seal impact with wind, breathing, cries, footsteps, armor, torch crackle and a mixed cinematic soundscape. Shot list `SHOT-01` through `SHOT-14`.
