# GITHUBMODELS — GitHub Models (**RETIRED**)

**Slot in the inventory:** `GITHUBMODELS` in `rust/configs/providers.100.md`
**Verification date:** 2026-12-13 · **Method:** live unauthenticated route probe answered 200; catalog public
**Live probe result:** **DO NOT SHIP — corrected 2026-12-13 by the docs pass.** Retired 30 July 2026: playground, catalog, inference API and BYOK are all gone. The inventory's `probe:200` was misleading: the 200 is a plain-text `OK` health answer on *every* route including `POST /chat/completions`, with or without a credential, so a discovery step probing `GET /models` concludes this provider is alive and keyless. It is neither.

## Identity

| Field | Value |
|---|---|
| Env stem (`<PROVIDER>_AGENT_<n>`) | `GITHUBMODELS_AGENT_<n>` |
| Key prefix | none (GitHub PAT: ghp_, github_pat_) |
| Base URL | `https://models.github.ai/inference/v1` |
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
