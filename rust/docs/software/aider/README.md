# Aider

**Slot in the inventory:** `Aider` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.aider.conf.yml (+ .aider.conf.yml at git root/CWD, .env)` |
| Config path (macOS) | `~/.aider.conf.yml` |
| Config path (Windows) | `%USERPROFILE%\.aider.conf.yml` |
| Config format | YAML |
| Schema documentation | https://aider.chat/docs/config/aider_conf.html |
| Has a providers/model-list section | partial — `model`, `weak-model`, per-provider `api-base`/`api-key`; no model-metadata list |
| Source repository | github.com/Aider-AI/aider |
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
