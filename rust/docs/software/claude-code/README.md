# Claude Code

**Slot in the inventory:** `Claude Code` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.claude/settings.json` |
| Config path (macOS) | `~/.claude/settings.json` |
| Config path (Windows) | `%USERPROFILE%\.claude\settings.json` |
| Config format | JSON |
| Schema documentation | https://docs.anthropic.com/en/docs/claude-code/settings |
| Has a providers/model-list section | no — model/provider via env (`ANTHROPIC_BASE_URL`, `ANTHROPIC_AUTH_TOKEN`); MCP section only |
| Source repository | github.com/anthropics/claude-code (source-available) |
| License | proprietary (Anthropic Commercial ToS; LICENSE.md in repo) |

## What is verified, and what is not

- See `rust/configs/software.40.md` for this row's verification state.

## Config structure sources

The exact repository files that define this client's config structure and format
are listed in `rust/configs/software.40-sources.md`. Those are the files to
vendor as fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original
platform documents belongs here (NEXT-BIG-THING.md parts 8-10).
