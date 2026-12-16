# NOVITA — Novita AI

**Slot in the inventory:** `NOVITA` in `rust/configs/providers.100.md`
**Verification date:** 2026-12-13 · **Method:** live unauthenticated route probe answered 200; catalog public
**Live probe result:** probe:200 (catalog carries pricing). Free credits. **Corrected 2026-12-13 by the docs pass:** the documented tier endpoint `/v3/openai/v1/user/quota/list` is dead (404), and the auth failure is **403, not 401** — so a 401-shaped auth check would misfile a Novita rejection.

## Identity

| Field | Value |
|---|---|
| Env stem (`<PROVIDER>_AGENT_<n>`) | `NOVITA_AGENT_<n>` |
| Key prefix | sk_ |
| Base URL | `https://api.novita.ai/v3/openai` |
| Wire API | chat |
| Marks free ids with a suffix | false |
| Catalog carries per-model pricing | true |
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
