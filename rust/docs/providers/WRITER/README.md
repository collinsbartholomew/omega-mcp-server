# WRITER — Writer

**Slot in the inventory:** `WRITER` in `rust/configs/providers.100.md`
**Verification date:** 2026-12-13 · **Method:** first-party documentation
**Live probe result:** UNVERIFIED base URL - do not ship until confirmed: docs page WAF-blocked (403) from build host

## Identity

| Field | Value |
|---|---|
| Env stem (`<PROVIDER>_AGENT_<n>`) | `WRITER_AGENT_<n>` |
| Key prefix | none documented |
| Base URL | `https://api.writer.com/v1` |
| Wire API | bespoke |
| Marks free ids with a suffix | false |
| Catalog carries per-model pricing | false |
| Tier / allowance endpoint | - |

## What is verified, and what is not

- **DO NOT SHIP until confirmed.** UNVERIFIED base URL - do not ship until confirmed: docs page WAF-blocked (403) from build host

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
