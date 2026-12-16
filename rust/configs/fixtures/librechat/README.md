# librechat — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/LibreChat-AI/LibreChat |
| License | MIT |
| Source on this disk | /home/omega/research-scratch/lc_loadCustomConfig.js, lc_paths.js (research-wave fetch; no commit recorded) |
| Reference | — (unpinned research excerpt: the upstream file is named but no ref was recorded) |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.librechat.yaml` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.loadCustomConfig.js` | api/server/services/Config/loadCustomConfig.js — librechat.yaml resolved from the project root |
| `valid.librechat.yaml` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- loadCustomConfig.js sha256 d94632e01c3a0a7d…

## What the excerpt omits

The config file is `librechat.yaml` at the project root — not a home-relative file — and the custom endpoints are `endpoints.custom[]` entries with their own `baseURL`, `apiKey` and `models`.

## Where the port stands

The port has **no writer for this client**. The test module that reads these fixtures asserts what the config must contain and names the writer as the missing piece, so the gap is a fact in the suite rather than a silence.

## Linux path

`<project-root>/librechat.yaml`

The same cell appears in `rust/configs/software.40.md` for **LibreChat**, and the test asserts the two agree.
