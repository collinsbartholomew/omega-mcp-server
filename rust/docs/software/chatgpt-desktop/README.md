# ChatGPT-Desktop

**Slot in the inventory:** `ChatGPT-Desktop` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | **None of its own.** For ChatGPT models the app has no provider/base-URL/key surface at all: identity is the ChatGPT account sign-in, and model choice is a plan-gated picker. Cited: `behaviours.md` → *Configuration and precedence* → the row whose behaviour is **"No provider config for ChatGPT models"**; and *"**Gap, stated plainly:**"* ("for ChatGPT *models*, the app takes no provider config at all — the account is the configuration"). The one file it does read belongs to another client: its Codex view reads `~/.codex/config.toml`. |
| Config path (macOS) | **None of its own** — same account-based answer. The Codex view's file is `~/.codex/config.toml` on macOS too (one home path, documented as read by "Codex desktop app"), and the Bedrock channel requires "Codex desktop app or VS Code extension version 26.429.30905 or later". Cited: `behaviours.md` → *Configuration and precedence* → the rows **"Codex view configuration (the file channel)"** and **"Version floor for that channel"**. |
| Config path (Windows) | **None of its own** — same. The Codex view's file is `%USERPROFILE%\.codex\config.toml` on Windows (the same `~/.codex/config.toml` documented for the Linux/macOS Codex CLI; no Windows-specific form is printed in the desktop app's article). Cited: `behaviours.md` → *Configuration and precedence* → the row **"Codex view configuration (the file channel)"** + **"Config schema ownership"**. |
| Config format | **None of its own.** The Codex view's file is TOML, and the `[model_providers.<id>]` schema (`base_url`, `env_key`, `wire_api`) is Codex CLI's — the desktop app is documented to read the same file, not to own it. Cited: `behaviours.md` → *Configuration and precedence* → the row **"Config schema ownership"**. |
| Schema documentation | https://help.openai.com/ |
| Has a providers/model-list section | **No for ChatGPT models** (the account is the credential; availability is entitlement/workspace-decided). **Yes in the shared Codex file**: `[model_providers.<id>]` with `base_url` / `env_key` / `wire_api`, reached through the app's Codex view — a documented Bedrock worked example is published, and credentials enter by env/`AWS_BEARER_TOKEN_BEDROCK` and the AWS SDK chain, never in the file. Cited: `behaviours.md` → *What ChatGPT-Desktop DOES accept* → channel 1 "The Codex config file (the only file channel)" and channel 2; and *Configuration and precedence* → the row **"Credential resolution order"**. |
| Source repository | — |
| License | proprietary |

## What is verified, and what is not

- **No config file of its own for ChatGPT models — established, not unverified.**
  `behaviours.md` records the absence in two places (the *"No provider config for ChatGPT
  models"* row and the *"**Gap, stated plainly:**"* paragraph), so the table states absence.
- **What is documented instead, and citable:** the app's Codex view reads
  `~/.codex/config.toml` — Codex CLI's file — which is the one provider-configuration
  channel this client has, with a documented Amazon Bedrock worked example
  (`behaviours.md` → *Configuration and precedence* → the rows
  **"Codex view configuration (the file channel)"** and **"Config schema ownership"**).
- **What is genuinely not established:** the desktop app's own behaviour on a malformed
  or unknown setting (it inherits the Codex CLI's strict-config rules for the shared
  file, and nothing app-side is published), and MCP registration — no mcp.json path or
  MCP settings page is published for the ChatGPT desktop app (`behaviours.md` →
  *Not established* and *What ChatGPT-Desktop DOES accept* → channel 6).
- See `rust/configs/software.40.md` for this row's state.

## Config structure sources

The exact repository files that define this client's config structure and format
are listed in `rust/configs/software.40-sources.md`. Those are the files to
vendor as fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original
platform documents belongs here (NEXT-BIG-THING.md parts 8-10).
