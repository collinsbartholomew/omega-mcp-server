# Kilo Code

**Slot in the inventory:** `Kilo Code` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.config/kilo/kilo.json\` |
| Config path (macOS) | `kilo.jsonc (+ project `.kilocode/`, `.kilo/`)` |
| Config path (Windows) | `~/.config/kilo/` |
| Config format | %APPDATA%\kilo\ |
| Schema documentation | JSON / JSONC |
| Has a providers/model-list section | https://github.com/Kilo-Org/kilocode (packages/opencode/src/config) |
| Source repository | yes — opencode-style `provider`/`agent` blocks |
| License | github.com/Kilo-Org/kilocode |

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
