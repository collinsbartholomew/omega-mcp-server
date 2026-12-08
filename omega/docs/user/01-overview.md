# 1. Overview: what Omega does

Omega keeps every AI coding tool on your machine pointed at the same curated
providers and models, with health, limits, tier awareness and live config
updates. You keep credentials in one place; the daemon does the rest.

## The pipeline

```mermaid
flowchart TD
  A["Credentials<br/>NVIDIA_AGENT_1..N<br/>TOKENHARBOR_AGENT_1..N"] --> B["Account discovery<br/>(env, keys file, shell rc)"]
  B --> C["Catalog fetch<br/>/v1/models per account"]
  C --> D["Tier probe<br/>free? paid? allowance left?"]
  D --> E["Free/paid policy<br/>free-only or all"]
  E --> F["Health probing<br/>chat + media, backoff"]
  F --> G["Persisted state<br/>status, context, thinking,<br/>limits, tier"]
  G --> H["Writers"]
  H --> H1["Crush rc"]
  H --> H2["crushrc providers"]
  H --> H3["Zed"]
  H --> H4["Codex"]
  H --> H5["Hermes"]
  H --> H6["Antigravity MCP"]
  G --> I["Bridge :8091<br/>OpenAI + Gemini + MCP"]
```

## Components (binaries)

| Binary | Role |
|---|---|
| `omega-auto-services` | The daemon: discovery, probing, tiers, limits, writers, bridge, config CLI, updater, installer |
| `media-mcp` | MCP server for media generation, now also exposing the memory tools |
| `api`, `worker` | REST API and job worker; they read the same `settings.json` |

Subcommands you will meet:

- `run` — long-running daemon (probe loop + media fix + limits watcher + bridge)
- `once` — one probe/sync pass, then exit (cron/timer friendly)
- `config` — inspect/edit the settings file, generate defaults, validate
- `write-rc|write-crushrc|write-zed|write-codex|write-hermes|write-antigravity` — rewrite one client config
- `bridge run|mcp|models|limits` — the provider bridge and its MCP server
- `update` — check/apply self-updates; `install|uninstall` — system service
- `version`, `status`, `windows` — see the install guide

## The three data flows

1. **Models** (catalog → policy → allowlists → clients). Only what a key may
   actually serve is registered: free models on free keys; paid models only on
   paid keys and only when `providers.models = "all"`.
2. **Health and limits** (probe → state → configs). A model that is dead, rate
   limited or out of quota is removed from the client configs and re-checked
   until it recovers; the bridge refuses to rotate onto it.
3. **Context** (agent ↔ MCP ↔ `.omega/progress`). The agent stores decisions and
   facts in a hidden ledger; compaction appends a checkpoint and returns a small
   digest instead of re-reading the world.

## Where everything lives

| Thing | Location |
|---|---|
| Credentials | `~/.zshrc` (`*_AGENT_N` vars; client aliases too) |
| Settings | `~/.config/omega/settings.json` |
| Daemon state (provider/model/tier/limits) | `~/.local/state/omega-auto-services/providers/*.json` |
| Allowlists (Crush) | `~/.config/crush/<provider>-models.rc` |
| Memory ledger | `<workspace>/.omega/progress/PROGRESS-<session>.md` |
| Status | `~/.local/state/omega-auto-services/status.json` |