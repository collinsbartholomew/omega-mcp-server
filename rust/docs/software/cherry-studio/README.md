# Cherry Studio

**Slot in the inventory:** `Cherry Studio` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.config/CherryStudio/ (+ ~/.cherrystudio/boot-config.json)` |
| Config path (macOS) | `~/Library/Application Support/CherryStudio/` |
| Config path (Windows) | `%APPDATA%\CherryStudio\` |
| Config format | SQLite (userProvider/userModel) + JSON boot-config |
| Schema documentation | https://github.com/kangfenmao/cherry-studio (see sources file) |
| Has a providers/model-list section | yes — userProvider/userModel DB tables + packages/provider-registry |
| Source repository | github.com/kangfenmao/cherry-studio |
| License | AGPL-3.0 |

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
