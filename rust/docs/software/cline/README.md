# Cline

**Slot in the inventory:** `Cline` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.cline/ (home dir; cline_mcp_settings.json, providers.json)` |
| Config path (macOS) | `~/.cline/` |
| Config path (Windows) | `%USERPROFILE%\.cline\` |
| Config format | JSON + VS Code settings (extension `saoudrizwan.claude-dev`) |
| Schema documentation | https://github.com/cline/cline (see sources file) |
| Has a providers/model-list section | yes — providers.json / VS Code global state |
| Source repository | github.com/cline/cline |
| License | Apache-2.0 |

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
