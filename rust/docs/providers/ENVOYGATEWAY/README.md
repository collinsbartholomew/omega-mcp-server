# ENVOYGATEWAY — Envoy AI Gateway

**Slot in the inventory:** `ENVOYGATEWAY` in `rust/configs/providers.100.md`
**Verification date:** 2026-12-13 · **Method:** not established from this host — see the inventory row
**Live probe result:** self-hosted gateway

## Identity

| Field | Value |
|---|---|
| Env stem (`<PROVIDER>_AGENT_<n>`) | `ENVOYGATEWAY_AGENT_<n>` |
| Key prefix | per upstream provider |
| Base URL | `http://{gateway-host}` |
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
