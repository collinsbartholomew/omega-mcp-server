# Zed

**Slot in the inventory:** `Zed` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.config/zed/settings.json` |
| Config path (macOS) | `~/Library/Application Support/Zed/settings.json` |
| Config path (Windows) | `%APPDATA%\Zed\settings.json` |
| Config format | JSON |
| Schema documentation | https://zed.dev/docs/configuring-zed |
| Has a providers/model-list section | partial — `language_models` (custom endpoints, available_models w/ max_tokens) + `assistant` sections |
| Source repository | github.com/zed-industries/zed |
| License | GPL-3.0 + Apache-2.0 (dual) |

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
