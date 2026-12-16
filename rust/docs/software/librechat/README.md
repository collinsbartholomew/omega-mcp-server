# LibreChat

**Slot in the inventory:** `LibreChat` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `<project-root>/librechat.yaml` |
| Config path (macOS) | `<project-root>/librechat.yaml` |
| Config path (Windows) | `<project-root>\librechat.yaml` |
| Config format | YAML |
| Schema documentation | https://www.librechat.ai/docs/configuration/librechat_yaml |
| Has a providers/model-list section | yes — `endpoints.custom[].models[]` (baseURL, apiKey, title/models metadata) |
| Source repository | github.com/LibreChat-AI/LibreChat |
| License | MIT |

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
