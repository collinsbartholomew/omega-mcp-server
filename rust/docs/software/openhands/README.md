# OpenHands

**Slot in the inventory:** `OpenHands` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `env vars (LLM_API_KEY, LLM_MODEL, LLM_BASE_URL…); state dir ~/.openhands` |
| Config path (macOS) | `same` |
| Config path (Windows) | `%USERPROFILE%\.openhands` |
| Config format | environment variables (V1) |
| Schema documentation | https://docs.openhands.dev/openhands/usage/advanced/configuration-options |
| Has a providers/model-list section | no in V1 (legacy V0: `config.toml` `[llm]`, archived) |
| Source repository | github.com/All-Hands-AI/OpenHands |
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
