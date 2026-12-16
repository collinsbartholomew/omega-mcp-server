# Void

**Slot in the inventory:** `Void` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.void-editor/User/settings.json` |
| Config path (macOS) | `~/Library/Application Support/Void/User/settings.json` |
| Config path (Windows) | `%APPDATA%\Void\User\settings.json` |
| Config format | JSON |
| Schema documentation | https://github.com/voideditor/void |
| Has a providers/model-list section | partial — settings-driven; custom OpenAI-compatible provider supported in settings |
| Source repository | github.com/voideditor/void |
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
