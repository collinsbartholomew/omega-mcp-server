# Codex CLI

**Slot in the inventory:** `Codex CLI` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.codex/config.toml` |
| Config path (macOS) | `~/.codex/config.toml` |
| Config path (Windows) | `%USERPROFILE%\.codex\config.toml` |
| Config format | TOML |
| Schema documentation | https://github.com/openai/codex/blob/main/docs/config.md |
| Has a providers/model-list section | yes — `[model_providers.<id>]` tables (base_url, env_key) |
| Source repository | github.com/openai/codex |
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
