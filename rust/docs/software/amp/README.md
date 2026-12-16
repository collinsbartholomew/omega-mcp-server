# Amp

**Slot in the inventory:** `Amp` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.config/amp/settings.json(.jsonc) (+ workspace .amp/settings.json)` |
| Config path (macOS) | `~/.config/amp/` |
| Config path (Windows) | `%USERPROFILE%\.config\amp\` |
| Config format | JSON / JSONC |
| Schema documentation | https://ampcode.com/manual/configuration |
| Has a providers/model-list section | no — `amp.*` UX settings only; models are account-routed |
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
