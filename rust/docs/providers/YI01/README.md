# YI01 — 01.AI Yi (**DISCONTINUED**)

**Slot in the inventory:** `YI01` in `rust/configs/providers.100.md`
**Verification date:** 2026-12-13 · **Method:** first-party documentation
**Live probe result:** **DO NOT SHIP — confirmed 2026-12-13 by the docs pass.** `GET /v1/models` answers 410 `model_service_closed` while chat answers 400 `invalid_request_error`, both probed twice. The docs host is unreachable. Treated as a permanent rejection.

## Identity

| Field | Value |
|---|---|
| Env stem (`<PROVIDER>_AGENT_<n>`) | `YI01_AGENT_<n>` |
| Key prefix | none documented |
| Base URL | `https://api.lingyiwanwu.com/v1` |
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
