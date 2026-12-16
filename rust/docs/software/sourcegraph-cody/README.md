# Sourcegraph Cody

**Slot in the inventory:** `Sourcegraph Cody` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `VS Code settings.json keys `cody.*` (+ workspace .vscode/cody.json)` |
| Config path (macOS) | `~/Library/Application Support/Code/User/settings.json` |
| Config path (Windows) | `%APPDATA%\Code\User\settings.json` |
| Config format | JSON |
| Schema documentation | https://github.com/sourcegraph/cody-public-snapshot |
| Has a providers/model-list section | partial — models server-side (Cody gateway); no local provider list |
| Source repository | github.com/sourcegraph/cody-public-snapshot (archived) |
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
