# Warp

**Slot in the inventory:** `Warp` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.warp/settings.toml + ~/.warp/.mcp.json (+ ~/.agents/)` |
| Config path (macOS) | `~/.warp/` |
| Config path (Windows) | `%USERPROFILE%\.warp\ (Linux XDG: ~/.config/warp-terminal/settings.toml)` |
| Config format | TOML (+JSON for .mcp.json, YAML keybindings) |
| Schema documentation | https://docs.warp.dev/terminal/settings/file-locations |
| Has a providers/model-list section | partial — `settings.toml` [ai] section; MCP via .mcp.json |
| Source repository | — |
| License | proprietary |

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
