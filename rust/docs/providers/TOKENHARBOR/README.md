# TOKENHARBOR — Token Harbor

**Slot in the inventory:** `TOKENHARBOR` in `rust/configs/providers.100.md`
**Verification date:** 2026-12-13 · **Method:** live unauthenticated route probe answered 401/403/400 (route exists)
**Live probe result:** existing family in defaults.rs. probe:401 body confirms "Authorization: Bearer thk_live_…". free_only, free_models_field per defaults.

## Identity

| Field | Value |
|---|---|
| Env stem (`<PROVIDER>_AGENT_<n>`) | `TOKENHARBOR_AGENT_<n>` |
| Key prefix | thk_ |
| Base URL | `https://tokenharbor.ai/v1` |
| Wire API | responses |
| Marks free ids with a suffix | true |
| Catalog carries per-model pricing | true |
| Tier / allowance endpoint | https://tokenharbor.ai/api/cli/free-tier |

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
