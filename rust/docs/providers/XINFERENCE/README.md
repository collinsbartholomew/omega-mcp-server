# XINFERENCE — Xinference

**Slot in the inventory:** `XINFERENCE` in `rust/configs/providers.100.md`
**Verification date:** 2026-12-13 · **Method:** first-party documentation
**Live probe result:** README verified (9997 + OpenAI-compatible). Local. **Corrected 2026-12-13 by the docs pass:** the inventory's "none" key prefix was wrong — database-backed auth is on by default since v3.0, and `XINFERENCE_AUTH_ADVANCED=false` makes it keyless. Also documented: the missing-key and invalid-key rejection codes, and 404/422/429.

## Identity

| Field | Value |
|---|---|
| Env stem (`<PROVIDER>_AGENT_<n>`) | `XINFERENCE_AGENT_<n>` |
| Key prefix | optional, but **on by default since v3.0** |
| Base URL | `http://localhost:9997/v1` |
| Wire API | chat |
| Marks free ids with a suffix | false |
| Catalog carries per-model pricing | false |
| Tier / allowance endpoint | - |

## What is verified, and what is not

- Base URL proven by the method above. Tier, catalogue and capabilities still need a key.

## What only a key can tell us

Tier and plan (free vs paid, rate limits, concurrency, mid-life upgrades), which
models this particular key may call and on what terms, whether a specific
`:free` id is currently callable, and the true context window, max output
tokens, modality support and reasoning-effort surface per model. None of it may
be inferred from this file and written into settings or code (AGENTS.md rule
38).

## Standard

This folder holds the same four documents as every other provider: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original
platform documents belongs here (NEXT-BIG-THING.md parts 8-10).
