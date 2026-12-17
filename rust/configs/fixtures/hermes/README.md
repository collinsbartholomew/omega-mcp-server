# hermes — vendored config fixtures

| | |
|---|---|
| Upstream repository | (no public repository on this disk) |
| License | — |
| Source on this disk | omega/docs/user/04-clients.md (the documented shape) |
| Reference | — (documented-shape fixture, not a vendored upstream file) |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.config.yaml` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.config.yaml` | omega/docs/user/04-clients.md — the Client matrix row and the config.yaml/.env example |
| `valid.config.yaml` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- —

## What the excerpt omits

Hermes is not one of the 41 inventory clients and no upstream source was reachable, so these fixtures record the shape the port's writer emits and the operator's client documentation describes. They are the contract until an upstream source is reachable; they are *not* presented as a vendored upstream file.

## Where the port stands

The port ships a writer for this client (`hermes config` in `omega_agent_studio::clients::client_writers()`), and `rust/crates/omega-agent-studio/tests/client_config_fixtures.rs` runs the generated config through these fixtures: the valid example's shape, the invalid example's refusal, the Linux path the operator's inventory records, and the writer's idempotence and merge-only behaviour.

## Linux path

`~/.hermes/config.yaml + ~/.hermes/.env`

This client has **no row** in `rust/configs/software.40.md`, so its path is asserted against the fixture and the port's own path resolver rather than against the inventory.
