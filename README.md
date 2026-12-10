<div align="center">

# Ω OMEGA MCP SERVER

**One local endpoint. Every AI coding client. Every provider key rotated for you.**

[![Release](https://img.shields.io/github/v/release/collinsbartholomew/omega-mcp-server?style=flat-square)](https://github.com/collinsbartholomew/omega-mcp-server/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/collinsbartholomew/omega-mcp-server/ci.yml?style=flat-square&label=tests)](https://github.com/collinsbartholomew/omega-mcp-server/actions)
[![Go](https://img.shields.io/badge/Go-1.27-00ADD8?style=flat-square&logo=go)](https://go.dev)
[![License](https://img.shields.io/github/license/collinsbartholomew/omega-mcp-server?style=flat-square)](LICENSE)
[![Platforms](https://img.shields.io/badge/linux-macos%20windows-333?style=flat-square)](#install)

</div>

---

## What this is

Omega sits between the AI tools you already use and the provider accounts you
already have. It runs **one local endpoint** (`http://127.0.0.1:8091/v1`) that
speaks OpenAI, Anthropic and Gemini, holds every account key on its own side of
the fence, and **rotates the keys for you** when one hits its limit.

Your agents never hold a provider key. They connect like it's any other
endpoint — and Omega picks the account that can actually serve the request.

```
   ┌──────────────┐   ┌──────────────┐   ┌──────────────┐        ┌──────────────┐
   │    Crush     │   │  Claude Code │   │    Codex     │  ...   │   goose/pi   │
   └──────┬───────┘   └──────┬───────┘   └──────┬───────┘        └──────┬───────┘
          │  one credential   │  one credential │                       │
          └──────────────┬─────┴─────────────────┴───────────────────────┘
                         ▼
              ┌─────────────────────┐
              │   Ω OMEGA BRIDGE    │  http://127.0.0.1:8091/v1
              │  OpenAI · Anthropic │  · speaks 3 wire protocols
              │  · Gemini           │  · warms the connection first
              └──────────┬──────────┘
                         ▼
      ┌──────────┬──────────┬──────────┬──────────┐
      ▼          ▼          ▼          ▼          ▼
   ┌──────┐  ┌──────┐  ┌──────┐  ┌──────┐  ┌──────────┐
   │nvidia│  │ HMS  │  │Coarena│ │Token │  │  more…   │
   │  1–5 │  │  1–6 │  │  1–6  │ │Harbor│  │          │
   └──┬───┘  └──┬───┘  └───┬───┘  └──┬───┘  └──────────┘
      └─────────┴───────────┴─────────┘   rotated on 429/402/503
```

---

## Why you'd want it

| Without Omega | With Omega |
|---|---|
| Every client needs every provider key in its environment | **One credential** for every client |
| A GUI-launched agent has no shell exports → 401 | A GUI launch just works |
| One rate-limited key fails your turn | The next account serves it automatically |
| 503 on the first turn of a slow model | The connection is warmed **before** the turn |
| Keys scattered through `~/.zshrc`, `settings.json`, `.env`… | Keys stay on the daemon's side |

---

## Install

### Linux / macOS

```bash
sudo omega-auto-services install        # system service (auto-restart)
omega-auto-services install --user      # or a per-user service
```

### Windows

Unzip the release, **double-click `omega-setup.exe`**, approve the
administrator prompt. It installs into `C:\Program Files\Omega`, registers the
service and the 30-minute sync task, and adds Omega to Add/Remove Programs.

### Docker

```bash
docker compose up -d
```

---

## The one command that matters

Register keys for as many providers as you have, and Omega does the rest —
config files, model lists, rotation, warmup:

```bash
omega-auto-services register \
  'provider("nvidia") key("nvapi-...")' \
  'provider("hms")    key("hms-...")'   \
  'provider("coarena") key("coa_...")'
```

Then point any client at `http://127.0.0.1:8091/v1` — or let Omega write the
client configs for you (it already does).

---

## What Omega actually does

```
╔══════════════════════════════════════════════════════════════════╗
║  ROTATION      429/402/403 → next account, Retry-After honored    ║
║  OVERLOAD      503/502/504 → stood down 15s, not benched for min ║
║  WARMUP        1 parallel request/account before your first turn ║
║  DISCOVERY     /v1/models probed, free-tier and quota tracked     ║
║  CONFIGS       Crush · Codex · Claude · goose · pi · Zed · Hermes ║
║                 · Antigravity — written by the software that      ║
║                 reads them, verified by their real binaries       ║
╚══════════════════════════════════════════════════════════════════╝
```

---

## Documentation

| Guide | What's in it |
|---|---|
| [Setup Guide](omega/docs/SETUP-GUIDE.md) | Install, register keys, the routing toggle, warmup, recovery |
| [Client Support](omega/docs/CLIENT-SUPPORT-RESEARCH.md) | Every supported client's config contract, with sources |
| [Implementation Log](omega/docs/IMPLEMENTATION-LOG.md) | What changed, phase by phase, and why |
| [Architecture](omega/README.md) | Package map, data flow, extension points |
| [Release Playbook](omega/docs/RELEASE-PLAYBOOK.md) | Cut, sign, publish and verify a release |
| [Platform Parity Audit](omega/docs/PARITY-AUDIT.md) | What Linux/macOS/Windows each carry |
| [Prompt Coverage](omega/docs/PROMPT-COVERAGE-1.md) | Every prompt vs. the code, 1-3 |
| [AGENTS.md](AGENTS.md) | The behavioural rules this project runs on |

---

## Releases are signed

Every archive, package and manifest carries a detached Ed25519 signature
(`.sig` beside it). Verify one before installing:

```bash
omega-auto-services update verify omega_v1.4.0_linux_amd64.tar.gz omega-public.key
```

Pin the key so future updates verify automatically:

```bash
omega-auto-services config set update.public_key <the public half from update keygen>
```

---

<div align="center">

**One endpoint. Every client. No key ever leaves the daemon.**

<sub>MIT licensed · linux/macOS/windows · amd64 + arm64</sub>

</div>