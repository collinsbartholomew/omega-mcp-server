# Open WebUI

**Slot in the inventory:** `Open WebUI` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `env vars / .env (no file-based provider list)` |
| Config path (macOS) | `same` |
| Config path (Windows) | `same` |
| Config format | environment variables / .env |
| Schema documentation | https://github.com/open-webui/open-webui/blob/main/backend/open_webui/env.py |
| Has a providers/model-list section | no — providers managed in UI; env keys (e.g. OPENAI_API_BASE_URLS) |
| Source repository | github.com/open-webui/open-webui |
| License | "Open WebUI License" (BSD-3-style + branding clause) |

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
