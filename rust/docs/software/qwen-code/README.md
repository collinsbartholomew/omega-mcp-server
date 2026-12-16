# Qwen Code

**Slot in the inventory:** `Qwen Code` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.qwen/settings.json (QWEN_HOME override)` |
| Config path (macOS) | `~/.qwen/settings.json` |
| Config path (Windows) | `%USERPROFILE%\.qwen\settings.json` |
| Config format | JSON |
| Schema documentation | https://github.com/QwenLM/qwen-code (packages/cli/src/config/settingsSchema.ts) |
| Has a providers/model-list section | partial — model settings; OpenAI-compatible endpoints via env (OPENAI_API_KEY/OPENAI_BASE_URL) |
| Source repository | github.com/QwenLM/qwen-code |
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
