# Crush

**Slot in the inventory:** `Crush` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.config/crush/crushrc (+ crush.json sibling)` |
| Config path (macOS) | `~/.config/crush/crushrc` |
| Config path (Windows) | `%USERPROFILE%\.config\crush\crushrc` |
| Config format | shell script (hush, executed→JSON) + JSON |
| Schema documentation | https://github.com/charmbracelet/crush (docs/configuration + internal/config/config.go jsonschema tags) |
| Has a providers/model-list section | yes — `$providers` / `[providers]` + `[models]` per provider |
| Source repository | github.com/charmbracelet/crush |
| License | FSL-1.1-MIT (source-available) |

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
