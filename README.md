<div align="center">

# Ω OMEGA AGENTIC STUDIO

**One local endpoint. Every AI coding client. Every provider key rotated for you.**

[![Release](https://img.shields.io/github/v/release/collinsbartholomew/omega-agent-studio?style=flat-square)](https://github.com/collinsbartholomew/omega-agent-studio/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/collinsbartholomew/omega-agent-studio/ci.yml?style=flat-square&label=tests)](https://github.com/collinsbartholomew/omega-agent-studio/actions)
[![Go](https://img.shields.io/badge/Go-1.27-00ADD8?style=flat-square&logo=go)](https://go.dev)
[![License](https://img.shields.io/github/license/collinsbartholomew/omega-agent-studio?style=flat-square)](LICENSE)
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

## The environment naming convention

Keys live in your **shell environment**, never in this repository and never in
a client's config. The tool discovers them by a convention it reads, so a key
that is wrong, broken or missing costs exactly one account and never fails the
run.

```
NVIDIA_AGENT_1, NVIDIA_AGENT_2, …        one account per number
HMS_AGENT_1, …
COARENA_AGENT_1, …
TOKENHARBOR_AGENT_1, …
<PROVIDER>_AGENT_<n>                     the general form
```

Rules that make this safe to get wrong:

| Rule | Why |
|---|---|
| The prefix is the **family name upper-cased** (`nvidia`, not `NVIDIA_1`) | one prefix per provider family, so `NVIDIA_AGENT_1` and `NVIDIA_AGENT_2` are two accounts of the same family |
| **Account 1 may use the bare family name** (`TOKENHARBOR=…`) for `BareFirstID` families | so a single key needs no numbering |
| Numbers are discovered, not fixed at five | add `NVIDIA_AGENT_9` and it is picked up on the next refresh |
| A key with internal whitespace, an empty value or a missing prefix is **skipped with a warning**, never fatal | one typo must not take the daemon down |
| Duplicate keys are **skipped**, not double-registered | a duplicated entry would double-count a limit |
| Keys are refreshed from `~/.zshrc` / `~/.bashrc` / `~/.profile` on Unix and the user environment on Windows | a GUI-launched client gets the same view as a terminal |

`omega-auto-services register` writes them for you and follows the numbering
above, so you never have to name an export by hand.

---

## The Rust port

The port under `rust/` is the same product in Rust. It is the codebase this
repository is currently moving to, and the Go tree is left untouched at its
last state.

```bash
cd rust
cargo build --workspace --offline        # 40 crates, no network required
cargo test --workspace --offline         # the whole suite, hermetic
cargo clippy --workspace --all-targets   # zero warnings
```

Its requirement documents are the contract, not the Go sources (the Go
implementation carries defects the operator has recorded, so it is not a
reference):

| Document | Covers |
|---|---|
| `rust/BRIDGE-CONTRACT.md` | The bridge's routes, error envelopes, auth, bench scoping, roster, warmup and sanitizers |
| `rust/INSTALLER-CONTRACT.md` | The systemd/launchd/Windows service contracts and the invariants that must hold on all three |
| `PROMPT-INSTRUCTION-MATRIX.md` | Every operator instruction, its prompt numbers, and its implementation state |
| `AGENTS.md` | The behavioural rules, including the safety rules that gate deployment |

The port is deployed only once it passes its acceptance gate (build, test,
clippy, the parity harness, and every row of the matrix closed or listed as out
of scope). Until then the Go binary keeps running and nothing is restarted.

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