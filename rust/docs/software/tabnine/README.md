# Tabnine

**Slot in the inventory:** `Tabnine` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | Three documented surfaces. **Tabnine Plugin for OpenCode** (the current CLI): `~/.tabnine/opencode/config/opencode.json` (the vendor copy, highest layer) over `~/.config/opencode/opencode.json` (personal global) over the project `opencode.json`/`opencode.jsonc`. **Legacy CLI `settings.json`**: System `/etc/tabnine-cli/settings.json`, User `~/.tabnine/agent/settings.json`, Workspace `<project>/.tabnine/agent/settings.json`, System Defaults `…/system-defaults.json` — paths overridable with `TABNINE_CLI_SYSTEM_SETTINGS_PATH` / `TABNINE_CLI_SYSTEM_DEFAULTS_PATH`. **IDE Agent**: `~/.tabnine/mcp_servers.json` (home) / `.tabnine/mcp_servers.json` (project). Plus `~/.tabnine/agent/commands/*.toml` (custom commands) and `~/.tabnine/agent/mcp-server-enablement.json`. Auth lives at `${XDG_DATA_HOME:-~/.local/share}/opencode/auth.json`. Cited: `behaviours.md` → *The configuration channels Tabnine accepts* → channels 5 "OpenCode config files (plugin)", 6 "Legacy CLI `settings.json`", 7 "MCP servers (all three surfaces)", 8 "Hooks"; and *Precedence and file layering* → the rows **"Legacy CLI precedence"** and **"Plugin config layering"**; and *Environment, networking, telemetry* → the row **"Custom commands"**. |
| Config path (macOS) | Three surfaces, documented per platform. **Legacy CLI System settings**: `/Library/Application Support/TabnineCli/settings.json`. **Plugin**: `~/.tabnine/opencode/config/opencode.json` over `~/.config/opencode/opencode.json`. **IDE Agent**: `~/.tabnine/mcp_servers.json`. User legacy settings `~/.tabnine/agent/settings.json`; workspace `<project>/.tabnine/agent/settings.json`. Cited: `behaviours.md` → *The configuration channels Tabnine accepts* → channel 6 "Legacy CLI `settings.json`" (the System scope's macOS path is named there). |
| Config path (Windows) | Three surfaces, documented per platform. **Legacy CLI System settings**: `C:\ProgramData\tabnine-cli\settings.json`. **Plugin**: `~/.tabnine/opencode/config/opencode.json` over `~/.config/opencode/opencode.json`. **IDE Agent**: `~/.tabnine/mcp_servers.json`. User legacy settings `~/.tabnine/agent/settings.json`; workspace `<project>/.tabnine/agent/settings.json`. Cited: `behaviours.md` → *The configuration channels Tabnine accepts* → channel 6 "Legacy CLI `settings.json`" (the System scope's Windows path is named there). |
| Config format | **JSON / JSONC** for `settings.json`, `opencode.json`, `opencode.jsonc`, `mcp_servers.json` and `mcp-server-enablement.json`, plus **TOML** for the custom-command files under `~/.tabnine/agent/commands/`. Legacy CLI settings are **deep-merged** across the five scopes (System Settings > Workspace > User > System Defaults > Schema defaults); MCP servers use a **shallow merge** (workspace and user accumulate; the same name resolves to the higher scope). Plugin layering is personal global → project → Tabnine's own copy (highest), read at startup. Cited: `behaviours.md` → *Precedence and file layering* → the rows **"Legacy CLI precedence"**, **"Plugin config layering"** and **"MCP shallow merge"**; *Environment, networking, telemetry* → the row **"Custom commands"** (TOML). |
| Schema documentation | https://docs.tabnine.com (which publishes a Markdown twin of every page via `append .md`, plus a docs `ask` endpoint) |
| Has a providers/model-list section | **No local provider section — the finding, not a gap.** Provider endpoints are configured in the **Admin Console** (Self-Managed Models: a four-step wizard with provider, credentials, model details and availability, incl. an OpenAI-compatible endpoint), and per-user keys are stored **on the Tabnine server**, "never in the local config, key-value storage, or `auth.json`". The plugin's own catalogue is locked to `tabnine/*`, and the config files carry only model pinning, MCP servers and CLI behaviour. Cited: `behaviours.md` → *The configuration channels Tabnine accepts* → channels 1 "Self-Managed Models" (incl. its Gap cell: the base-URL field format is not specified) and 2 "Per-user personal API keys"; channel 5 "OpenCode config files (plugin)" (**"no provider/base-URL keys"**); and *Not established* → the base-URL-format bullet. |
| Source repository | — |
| License | proprietary |

## What is verified, and what is not

- **The paths are documented, per platform, on all three surfaces** — the legacy CLI's
  System settings file is named for Linux, macOS and Windows (`/etc/tabnine-cli/`,
  `/Library/Application Support/TabnineCli/`, `C:\ProgramData\tabnine-cli\`), and the
  plugin and IDE surfaces name `~/.tabnine/…` and `~/.config/opencode/…`
  (`behaviours.md` → *The configuration channels Tabnine accepts* → channels 5–7;
  *Precedence and file layering* → **"Legacy CLI precedence"**). The old reason —
  "docs.tabnine.com returned 404 for config pages" — was a fetch failure, not a finding;
  the docs publish a Markdown twin of every page.
- **No provider file section, and that is documented.** Provider endpoints are an
  Admin-Console wizard, per-user keys are stored server-side ("never in the local config …
  or `auth.json`"), and the plugin's catalogue is `tabnine/*` only
  (`behaviours.md` → channels 1, 2 and 5).
- **What is genuinely not established**, so the question is on record: the **base-URL
  field format** for an OpenAI-compatible self-managed model (and how to register a
  provider outside the wizard's list), and the IDE Agent's project-vs-home MCP file
  precedence; plus exit codes, rate-limit headers, `Retry-After` semantics and
  per-request concurrency limits (`behaviours.md` → *Not established*).
- See `rust/configs/software.40.md` for this row's state.

## Config structure sources

The exact repository files that define this client's config structure and format
are listed in `rust/configs/software.40-sources.md`. Those are the files to
vendor as fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original
platform documents belongs here (NEXT-BIG-THING.md parts 8-10).
