# GITEEAI — Gitee AI (MoArk / 模力方舟)

**Slot in the inventory:** `GITEEAI` in `rust/configs/providers.100.md`
**Verification date:** 2026-12-13 · **Method:** first-party documentation
**Live probe result:** **Corrected 2026-12-13 by the docs pass.** The original flag read "302, redirect target unknown": the target is now established — `ai.gitee.com` redirects to `moark.com`, Gitee AI is 模力方舟/MoArk, and the real base is `https://api.moark.com/v1`. The old `https://api.gitee.com/v1` 302-redirects to the Gitee website and serves no API (probe-verified). Shipped base is the corrected one

## Identity

| Field | Value |
|---|---|
| Env stem (`<PROVIDER>_AGENT_<n>`) | `GITEEAI_AGENT_<n>` |
| Key prefix | none documented |
| Base URL | `https://api.moark.com/v1` |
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
