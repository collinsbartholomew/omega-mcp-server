# PearAI

**Slot in the inventory:** `PearAI` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `UNVERIFIED (app command "Open config.json"; editor source is a private submodule)` |
| Config path (macOS) | `UNVERIFIED` |
| Config path (Windows) | `UNVERIFIED` |
| Config format | JSON (config.json; full schema published in docs repo) |
| Schema documentation | https://github.com/trypear/pearai-documentation/blob/main/static/schemas/config.json |
| Has a providers/model-list section | yes — `models[]` (provider, model, apiKey, apiBase, contextLength, capabilities, engine) |
| Source repository | trypear/pearai-master (docs: trypear/pearai-documentation) |
| License | UNVERIFIED (no license in repo metadata) |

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
