# Junie

**Slot in the inventory:** `Junie` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.junie/` — documented user home, with these documented files: `config.json` (the `byok` map and `proxies[]`), `models/*.json` (custom model profiles), `mcp/mcp.json`, `allowlist.json`, `sandbox.json`, `customizations.json`, `trust/` (project-trust markers). `JUNIE_HOME` overrides `~/.junie`. Project scope: `<project-root>/.junie/config.json`, `.junie/models/*.json`, `.junie/mcp/mcp.json` (project files load only in a trusted project). Cited: `behaviours.md` → *The configuration channels Junie accepts* → channel 2 "Custom model profiles" (`$JUNIE_HOME/models/*.json`), channel 3 "`config.json` BYOK/proxies", channel 5 "MCP servers", channel 8 "Action Allowlist + brave mode", channel 9 "Sandbox"; and *Precedence* → the row **"`config.json` merge order (highest first)"**; and *Project trust* → the row **"Marker storage"** (markers "live under `<Junie Home>/trust` (default `~/.junie/trust`)"). |
| Config path (macOS) | `~/.junie/` — the docs print **one** home path (`~/.junie`) and make `JUNIE_HOME` the portable override; no per-OS variant is published, so the same documented form is recorded rather than a macOS-specific one invented. Cited: `behaviours.md` → *Behaviours* → the row **"`JUNIE_HOME` / `JUNIE_DATA`"** ("`JUNIE_HOME` overrides `~/.junie`"). The managed launcher's installed versions live under `JUNIE_DATA` (default `~/.local/share/junie`), which is not a config path. |
| Config path (Windows) | `~/.junie/` — same documented default and the same `JUNIE_HOME` override; no Windows-specific form is printed in the fetched docs. Cited: `behaviours.md` → *Behaviours* → the row **"`JUNIE_HOME` / `JUNIE_DATA`"**. `JUNIE_DATA` (default `~/.local/share/junie`) is launcher state, not configuration. |
| Config format | **JSON** — `config.json`, `models/*.json` profiles, `mcp/mcp.json`, `allowlist.json`, `sandbox.json`, `customizations.json`; plus **Markdown** for guidelines (`.junie/AGENTS.md`, `.junie/playbook.md`, `.junie/rules/*.md`). `config.json` merge order, highest first: command-line flags → inline JSON from `JUNIE_PROXY_CONFIG` → `--config-location` files (later files override earlier) → `<project-root>/.junie/config.json` **when the project is trusted** → `~/.junie/config.json`. `settings.json` is a separate channel with no single cross-channel precedence. Cited: `behaviours.md` → *Precedence* → the rows **"`config.json` merge order (highest first)"**, **"`settings.json` is a separate channel"**, **"`customizations.json` (lowest)"**; and *The configuration channels Junie accepts* → channel 6 "Guidelines". |
| Schema documentation | https://www.jetbrains.com/help/junie/ (the citable twin is junie.jetbrains.com/docs — `junie-cli-configuration.html`, `custom-llm-models.html`, `junie-cli-mcp-configuration.html`, `environment-variables.html`) |
| Has a providers/model-list section | **Yes** — the richest of any account-gated client in this inventory. Two file channels: (a) custom model profiles `$JUNIE_HOME/models/*.json` and `.junie/models/*.json` with `id`, `baseUrl` (**the complete endpoint URL — Junie appends no path**), `providerName`, `apiType` ∈ `OpenAICompletion`\|`OpenAIResponses`\|`Google`\|`Anthropic`, `apiKey` (omitted ⇒ no `Authorization` header), `auth{command,…}`, `extraHeaders{}`, `extraBody{}`, `temperature`, `maxContextLength`, `efforts[]`, `defaultEffort`, `primaryModel{}`, `fasterModel{}`, selected as `--model custom:<profile-id>`; and (b) `byok` + `proxies[]` in `config.json`. Plus per-provider flags/env (`--anthropic-api-key`/`JUNIE_ANTHROPIC_API_KEY`, …, `--litellm-url`/`--litellm-api-key`). Cited: `behaviours.md` → *The configuration channels Junie accepts* → channels 1–4. |
| Source repository | — |
| License | proprietary |

## What is verified, and what is not

- **The path is documented: `~/.junie`**, overridable wholesale by `JUNIE_HOME`, with six
  named files and a project-scope twin at `<project-root>/.junie/` that loads only in a
  trusted project (`behaviours.md` → *The configuration channels Junie accepts* → channels
  2, 3, 5, 8, 9; *Precedence* → **"`config.json` merge order (highest first)"**).
  The previous reason — "jetbrains.com/help/junie redirects to JS-rendered site" — is a
  statement about one mirror, not about the research: the CLI reference at
  junie.jetbrains.com/docs publishes all of the above.
- **Per-platform cells are honest about one limit:** the docs print a single POSIX home
  path plus the `JUNIE_HOME` override, and never a per-OS variant. macOS and Windows are
  therefore recorded as the same documented default rather than with invented expansions.
- **What is genuinely not established**, so the question is on record: exit codes for the
  `junie` command itself, request/stream timeouts, retry/backoff and rate-limit handling
  for model calls, an HTTP status table for BYOK traffic, malformed-config behaviour
  beyond the specific field rules, and the whole IDE-plugin/Air/web/mobile configuration
  surface, which was unreachable from this host (`behaviours.md` → *Not established*).
- See `rust/configs/software.40.md` for this row's state.

## Config structure sources

The exact repository files that define this client's config structure and format
are listed in `rust/configs/software.40-sources.md`. Those are the files to
vendor as fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original
platform documents belongs here (NEXT-BIG-THING.md parts 8-10).
