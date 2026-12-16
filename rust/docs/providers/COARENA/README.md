# COARENA — Coarena

**Slot in the inventory:** `COARENA` in `rust/configs/providers.100.md`
**Verification date:** 2026-12-13 · **Method:** shipped family in `defaults.rs`; base URL already live in the port
**Live probe result:** existing family in defaults.rs. flag: live probe (2026-12-13) returned 503 {"error":"maintenance_mode"} — site in maintenance

## Identity

| Field | Value |
|---|---|
| Env stem (`<PROVIDER>_AGENT_<n>`) | `COARENA_AGENT_<n>` |
| Key prefix | coa_ |
| Base URL | `https://coarena.ai/api/v1` |
| Wire API | responses |
| Marks free ids with a suffix | false |
| Catalog carries per-model pricing | true |
| Tier / allowance endpoint | - |

## What is verified, and what is not

- **DO NOT SHIP until confirmed.** existing family in defaults.rs. flag: live probe (2026-12-13) returned 503 {"error":"maintenance_mode"} — site in maintenance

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
