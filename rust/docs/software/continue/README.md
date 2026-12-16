# Continue

**Slot in the inventory:** `Continue` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.continue/config.yaml (or config.json)` |
| Config path (macOS) | `~/.continue/config.yaml` |
| Config path (Windows) | `%USERPROFILE%\.continue\config.yaml` |
| Config format | YAML / JSON |
| Schema documentation | https://docs.continue.dev/customize/deep-dives/configuration |
| Has a providers/model-list section | yes — `models[]` (provider, apiBase, apiKey, contextLength, capabilities) |
| Source repository | github.com/continuedev/continue |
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
