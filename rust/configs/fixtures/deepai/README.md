# deepai — vendored config fixtures

| | |
|---|---|
| Upstream repository | (no public source: the deepai-code app ships no repository) |
| License | — |
| Source on this disk | omega/tests/clientconf/SOURCES.md (the documented pi shape) |
| Reference | — (documented-shape fixture, not a vendored upstream file) |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.models.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.models.json` | omega/tests/clientconf/SOURCES.md — "pi's models.json provider entries (baseUrl, apiKey as a $VAR reference) plus the literal credential in its 0600 auth.json" |
| `valid.models.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- —

## What the excerpt omits

Documented-shape fixture: `models.json` carries the endpoint and a variable reference, `auth.json` carries the literal, and the writer never writes a key into models.json. The app reads and rewrites both files itself, so the writer merges and rebuilds an unusable `providers` section rather than trusting it.

## Where the port stands

The port ships a writer for this client (`deepai-code config` in `omega_agent_studio::clients::client_writers()`), and `rust/crates/omega-agent-studio/tests/client_config_fixtures.rs` runs the generated config through these fixtures: the valid example's shape, the invalid example's refusal, the Linux path the operator's inventory records, and the writer's idempotence and merge-only behaviour.

## Linux path

`~/.pi/agent/{models.json,auth.json}`

This client has **no row** in `rust/configs/software.40.md`, so its path is asserted against the fixture and the port's own path resolver rather than against the inventory.
