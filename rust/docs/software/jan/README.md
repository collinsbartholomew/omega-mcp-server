# Jan

**Slot in the inventory:** `Jan` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.jan/config.toml (Jan Agent; per-project ~/.jan/projects/<id>/agent.toml)` |
| Config path (macOS) | `~/.jan/` |
| Config path (Windows) | `%USERPROFILE%\.jan\` |
| Config format | TOML (agent) / JSON (desktop app) |
| Schema documentation | https://github.com/janhq/jan/blob/main/src-tauri/src/core/agent/global_config.rs |
| Has a providers/model-list section | yes — `[provider]` tables (api keys, endpoints, models) |
| Source repository | github.com/janhq/jan |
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
