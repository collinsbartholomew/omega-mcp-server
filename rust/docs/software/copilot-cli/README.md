# Copilot CLI

**Slot in the inventory:** `Copilot CLI` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.copilot/` — user settings `~/.copilot/settings.json`, provider config `~/.copilot/providers.json`, MCP `~/.copilot/mcp-config.json`, permissions `~/.copilot/permissions-config.json`, agents `~/.copilot/agents/*.agent.md`, skills `~/.copilot/skills/<name>/SKILL.md`. `COPILOT_HOME` replaces the **entire** path; `--config-dir=DIRECTORY` is the deprecated legacy override (precedence for `permissions-config.json`: `--config-dir` → `COPILOT_HOME` → default, first match only). The cache directory is separate and ignores `COPILOT_HOME`: `$XDG_CACHE_HOME/copilot` or `~/.cache/copilot` (override `COPILOT_CACHE_HOME`). Cited: `behaviours.md` → *Config-resolution precedence* → the rows **"7-layer settings cascade"**, **"Config directory resolution"**, **"Cache directory is separate"**, **"BYOK precedence"**, **"MCP loading priority (highest→lowest)"**. **The old README text was wrong twice over:** this is not a `gh` CLI wrapper, and `~/.copilot/` is not "presumed" — it is documented. |
| Config path (macOS) | `~/.copilot/` — same documented default on every platform (`behaviours.md` → *Config-resolution precedence* → **"Config directory resolution"**: `~/.copilot` by default, `COPILOT_HOME` replaces the entire path). macOS cache: `~/Library/Caches/copilot`. |
| Config path (Windows) | `~/.copilot/` — same documented default (`behaviours.md` → *Config-resolution precedence* → **"Config directory resolution"**). Windows cache: `%LOCALAPPDATA%/copilot`. |
| Config format | **JSON** for every config file (`settings.json`, `providers.json`, `mcp-config.json`, `permissions-config.json`, `config.json`) plus **Markdown** frontmatter for agents and skills. `settings.json` is a 7-layer cascade with MDM floors: built-in defaults → MDM managed → user `~/.copilot/settings.json` → repo `.github/copilot/settings.json` → local `.github/copilot/settings.local.json` → env vars → flags. Repo settings can only add to union keys (`deniedUrls`, `disabledMcpServers`, `disabledSkills`) and `model`/`effortLevel`/`contextTier` replace. Cited: `behaviours.md` → *Config-resolution precedence* → **"7-layer settings cascade"**, **"Repo settings fail-closed"**; and *Malformed-config behaviour* → **"Stale user settings in `config.json`"** (user settings left in `config.json` are now ignored — that file holds only internal state). |
| Schema documentation | https://docs.github.com/en/copilot + github.com/github/copilot-cli (reference: `reference/copilot-cli-reference/cli-config-dir-reference.md` §Configuration file settings) |
| Has a providers/model-list section | **Yes** — BYOK providers in `providers.json` (default `~/.copilot/providers.json`, override `COPILOT_PROVIDERS_CONFIG`), which **takes precedence over** the legacy `COPILOT_PROVIDER_*` environment variables when it declares any provider or model. ACP mode can run a BYOK session **without** GitHub login. Cited: `behaviours.md` → *Config-resolution precedence* → the row **"BYOK precedence"**; and *ACP / SDK server behaviour* → the row **"BYOK without GitHub login"**. Model choice itself is a settings key plus a repo allowlist (`.github/allowed_models.txt`, with a single `fallback:`), not a metadata list. |
| Source repository | — |
| License | proprietary |

## What is verified, and what is not

- **The path is documented, per platform, and it is not what this README used to say.**
  `~/.copilot/` is the documented default on every platform (`behaviours.md` →
  *Config-resolution precedence* → **"Config directory resolution"**), with `COPILOT_HOME`
  replacing the entire path and `--config-dir` as the deprecated legacy override. The
  previous "gh CLI wrapper … presumed ~/.config/gh" text was wrong on both counts and is
  why this row shipped disabled.
- **Five documented files, not one:** `settings.json` (user layer of a 7-layer cascade),
  `providers.json` (BYOK), `mcp-config.json`, `permissions-config.json`,
  `config.json` (internal state only — stale user settings there are **ignored**), plus
  `agents/*.agent.md` and `skills/<name>/SKILL.md`.
- **What is genuinely not established:** retry/backoff constants for model-API calls,
  whether `429`/`Retry-After` headers from the model gateway are read directly, and
  interactive-session concurrency limits (`behaviours.md` → *Not established*).
- See `rust/configs/software.40.md` for this row's state.

## Config structure sources

The exact repository files that define this client's config structure and format
are listed in `rust/configs/software.40-sources.md`. Those are the files to
vendor as fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original
platform documents belongs here (NEXT-BIG-THING.md parts 8-10).
