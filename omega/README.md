# Omega Production

AI media production platform built in Go with Crush, MCP, and NVIDIA NIM APIs.

## Architecture

Omega Production manages the entire creative pipeline: research, scripts, characters, environments, image references, animation, voices, sound effects, editing, quality control and final video assembly.

### Core Components

| Component | Responsibility |
|-----------|---------------|
| **MCP Server** (`cmd/media-mcp`) | Model Context Protocol server exposing generation and production tools to Crush and AI agents |
| **HTTP API** (`cmd/api`) | REST API for dashboards and external agent integration |
| **Worker** (`cmd/worker`) | Background job processing for long-running generation tasks |
| **Provider Layer** (`internal/providers/`) | NVIDIA NIM API adapters with pluggable provider registry |
| **Job Orchestrator** (`internal/jobs/`) | Queue, retry, cancellation, concurrency limits, status tracking |
| **Continuity Manager** (`internal/continuity/`) | Versioned asset tracking, character/environment references, shot continuity |
| **Quality Control** (`internal/quality/`) | Production readiness validation rules per media type |
| **Media Assembly** (`internal/production/`) | FFmpeg-based video assembly, audio mixing, frame extraction |
| **Auto Services** (`cmd/auto-services`) | NVIDIA NIM model probing daemon + model feed server + API key pool (merged from @OMEGA-AUTO-SERVICES) |
| **Feed Server** (`internal/feed/`) | HTTP API on :8090 for agent registration, model discovery, API key pooling with failover, and reverse proxy |
| **Probing Service** (`internal/autosvc/`) | Model availability probing, Crush RC file generation, state persistence, cycle orchestration |

### Project Structure

```
omega/
├── cmd/
│   ├── media-mcp/         # MCP server entry point (stdio transport)
│   ├── api/               # HTTP API entry point
│   ├── worker/            # Background job worker
│   └── auto-services/     # Model probing daemon + feed server (merged from @OMEGA-AUTO-SERVICES)
├── internal/
│   ├── config/        # Configuration loading from environment
│   ├── mcp/           # MCP tool definitions (19 tools)
│   ├── providers/     # Provider adapters and registry
│   │   ├── nvidia/    # NVIDIA NIM API adapter
│   │   ├── registry/  # Data-driven model registry
│   │   └── adapters/  # Provider interfaces
│   ├── jobs/          # Job orchestrator with PostgreSQL persistence
│   ├── database/      # Database schema and migration validation
│   ├── continuity/    # Continuity manager for character/scene consistency
│   ├── quality/       # Quality control validation rules
│   ├── production/    # FFmpeg-based media assembly and export
│   └── auth/          # Authentication (placeholder)
├── migrations/
│   └── 001_initial_schema.sql
├── configs/
│   └── models.yaml    # Model registry with NVIDIA endpoints
├── web/               # Dashboard (TypeScript/React - placeholder)
├── tests/             # Integration tests
├── go.mod
└── README.md
```

### Model Registry

The system uses a data-driven model registry (`configs/models.yaml`) that tracks:

- Model ID, provider, category (image/video/audio/3d)
- Capabilities (text_to_image, image_to_video, text_to_speech, etc.)
- Access status (hosted, hosted_preview, downloadable, pending)
- Endpoint configuration (base URL, path, method, auth type)
- Limits (resolution, duration, rate limits, async support)
- Output format (media type, file extensions)
- Production approval status and licensing notes
- Health tracking (last health check, consecutive failures, known errors)

### Initial NVIDIA Models Registered

**Image (6):** FLUX.1-dev, FLUX.1-schnell, FLUX.2 Klein 4B, FLUX.3 Image Klein, Stable Diffusion 3 Medium, Stable Diffusion XL

**Video (2):** Cosmos3 Nano, Stable Video Diffusion

**3D (1):** Microsoft TRELLIS

**Audio (2):** Magpie TTS ZeroShot, Nemotron Voicechat

### MCP Tools (19)

**Generation (9):** list_models, generate_image, edit_image, generate_video, animate_image, generate_speech, generate_sound_effect, transcribe_audio, generate_3d_asset

**Job Management (5):** submit_generation_job, get_job_status, cancel_job, retry_failed_job, get_job_result

**Production (5):** register_asset, approve_asset, get_character_reference, get_scene_specification, check_continuity, assemble_timeline, export_video

### Configuration

Configure via environment variables:

| Variable | Default | Description |
|----------|---------|-------------|
| `NVIDIA_API_KEY` | (required) | NVIDIA NIM API key |
| `NVIDIA_BASE_URL` | `https://ai.api.nvidia.com` | NVIDIA API base URL |
| `DB_HOST` | `localhost` | PostgreSQL host |
| `DB_PORT` | `5432` | PostgreSQL port |
| `DB_USER` | `omega` | PostgreSQL user |
| `DB_PASSWORD` | (empty) | PostgreSQL password |
| `DB_NAME` | `omega_production` | Database name |
| `SERVER_PORT` | `8080` | HTTP API port |
| `MCP_TRANSPORT` | `stdio` | MCP transport (stdio/http) |
| `JOB_WORKER_COUNT` | `4` | Number of background workers |

### Database

PostgreSQL is used for job persistence, asset tracking, character references, scene specifications, continuity checks, timelines, and exports.

Run migrations:

```bash
psql -h localhost -U omega -d omega_production -f migrations/001_initial_schema.sql
```

### Development Sequence

1. Foundation (complete) - Go repo, config, logging, database, tests
2. NVIDIA endpoint verification - Test each model's authentication and generation
3. Image generation - Implement verified image adapters
4. Video generation - Add Cosmos3 Nano and Stable Video Diffusion
5. Audio generation - Integrate hosted TTS, then effects/music/transcription
6. MCP and dashboard - Connect tools to Crush, build browser interface
7. Production orchestration - Clip queue, continuity checks, timeline assembly, export
8. Research system integration - Connect historical research agents

### Running

```bash
# MCP server (stdio for Crush)
go run ./cmd/media-mcp

# HTTP API
go run ./cmd/api

# Background worker
go run ./cmd/worker
```

### Testing

```bash
go test ./...
go vet ./...
```

### Production Readiness

- All models start with `approved: false` and `verification: pending`
- NVIDIA trial endpoints are for evaluation/prototyping, not commercial production
- Verify each service's terms before commercial use
- The continuity manager prevents silent alterations to approved assets
- Quality control checks are per-media-type and extensible

---

## Model Feed Integration with @OMEGA-AUTO-SERVICES

The Omega Production MCP server can integrate with [@OMEGA-AUTO-SERVICES](../@OMEGA-AUTO-SERVICES/) for multi-API-key management and automatic failover. The auto-services project runs a model feed HTTP server that:

1. **Manages multiple NVIDIA API keys** with health tracking and automatic rotation
2. **Provides model discovery** - agents query `/v1/feed/models` to get available models
3. **Provides key assignment** - agents query `/v1/feed/key` to get an assigned API key
4. **Automatic failover** - if a key is rate-limited or fails, the next healthy key is used
5. **Concurrent agent support** - different agents can use different keys simultaneously

### Running both services together

Use the top-level `docker-compose.yml` at `@OMEGA/@PROJECTS/`:

```bash
cd /home/omega/@OMEGA/@PROJECTS/
cp .env.example .env
# Edit .env with your NVIDIA API keys
docker-compose up -d
```

### Using the model feed client in Go

```go
import "omega/internal/mcp/feedclient"

// Create a client connected to the auto-services feed server
client := feedclient.NewClient("http://omega-auto-services:8090", "omega-mcp-server")

// Register as an agent
err := client.RegisterAgent("image,video,audio,3d")

// Discover available models
models, err := client.GetModels()
// Each model includes its assigned key_id and base_url

// Get an API key (auto-assigned from the healthy key pool)
keyInfo, err := client.GetKey()
// Use keyInfo.Key and keyInfo.BaseURL for NVIDIA API requests

// Send periodic heartbeat
client.Heartbeat()

// Release when done
client.ReleaseAgent()
```

### Environment variables for model feed integration

| Variable | Default | Description |
|----------|---------|-------------|
| `OMEGA_MODEL_FEED_BASE_URL` | `http://localhost:8090` | Auto-services model feed URL |
| `OMEGA_MODEL_FEED_AGENT_ID` | `omega-mcp-server` | Agent ID for registration |
| `OMEGA_MODEL_FEED_CAPABILITIES` | `image,video,audio,3d` | Agent capabilities |

### @OMEGA-AUTO-SERVICES key pool

The auto-services project manages up to 3 NVIDIA API keys (`NVIDIA_API_KEY_1`, `NVIDIA_API_KEY_2`, `NVIDIA_API_KEY_3`) with:

- **Round-robin key assignment** across agents
- **Health states**: healthy, degraded, rate_limited, auth_failed, dead
- **Automatic cooldown** on rate limit (default 5 minutes)
- **Force recovery** via `POST /v1/feed/recover?key_id=...`
- **Per-key statistics** via `GET /v1/feed/keys`

