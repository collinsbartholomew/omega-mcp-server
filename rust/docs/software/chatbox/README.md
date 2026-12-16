# Chatbox

**Slot in the inventory:** `Chatbox` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.config/xyz.chatboxapp.ce/config.json (Electron userData)` |
| Config path (macOS) | `~/Library/Application Support/xyz.chatboxapp.ce/config.json` |
| Config path (Windows) | `%APPDATA%\xyz.chatboxapp.ce\config.json` |
| Config format | JSON (electron-store) |
| Schema documentation | https://github.com/ChatboxAI/chatbox/blob/main/packages/chatbox-core/src/domain/settings/settings-schema.ts |
| Has a providers/model-list section | yes — `settings.providers`/model list w/ host, apiKey, contextWindow |
| Source repository | github.com/ChatboxAI/chatbox |
| License | GPL-3.0 |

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
