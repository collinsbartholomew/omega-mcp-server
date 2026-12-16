# VERTEXAI — Google Vertex AI

**Slot in the inventory:** `VERTEXAI` in `rust/configs/providers.100.md`
**Verification date:** 2026-12-13 · **Method:** first-party documentation
**Live probe result:** UNVERIFIED base URL - do not ship until confirmed: per-resource URL

## Identity

| Field | Value |
|---|---|
| Env stem (`<PROVIDER>_AGENT_<n>`) | `VERTEXAI_AGENT_<n>` |
| Key prefix | none (OAuth ADC / access token) |
| Base URL | `https://{region}-aiplatform.googleapis.com/v1/projects/{project}/locations/{location}/endpoints/openapi` |
| Wire API | chat |
| Marks free ids with a suffix | false |
| Catalog carries per-model pricing | false |
| Tier / allowance endpoint | - |

## What is verified, and what is not

- **DO NOT SHIP until confirmed.** UNVERIFIED base URL - do not ship until confirmed: per-resource URL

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
