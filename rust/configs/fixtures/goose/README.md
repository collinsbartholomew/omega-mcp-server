# goose — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/aaif-goose/goose |
| License | Apache-2.0 |
| Source on this disk | vendored copy: /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/tests/clientconf/goose (pinned) · research copy: /home/omega/.cache/goose-research (no commit) |
| Reference | pinned in omega/tests/clientconf/.pin = 6eca3d0f09a5f3f7779cc9cacb626874771c5e84; the on-disk research copy is unpinned, so the pin is the reference of record |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.config.yaml` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `invalid.custom_provider.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.declarative-providers.rs` | crates/goose/src/config/declarative_providers.rs — `custom_providers_dir()`, `LoadedProvider` |
| `valid.config.yaml` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `valid.custom_provider.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- declarative_providers.rs sha256 5d66cffb7f63a476…; provider-types-base.rs sha256 37d4fc0b2f52865d…; config-files.md sha256 52710676935b6369…

## What the excerpt omits

`DeclarativeProviderConfig` itself lives in the `oi-kit-providers` crate, which is not on this disk; the excerpt therefore records the re-export line, the path rule and the model/key metadata the writer must fill. **Verified defect found by the harness:** a `config.yaml` whose `providers` key holds a list (rather than a map) panics the goose writer at `src/clients.rs:2825` (`providers.as_mapping_mut().unwrap()` inside `write_goose_active`), confirmed by a scratch probe on 2026-12-14 and reported to the owner of that file rather than fixed here. The fixture in this directory is the non-mapping root, which the writer refuses properly.

## Where the port stands

The port ships a writer for this client (`goose config` in `omega_agent_studio::clients::client_writers()`), and `rust/crates/omega-agent-studio/tests/client_config_fixtures.rs` runs the generated config through these fixtures: the valid example's shape, the invalid example's refusal, the Linux path the operator's inventory records, and the writer's idempotence and merge-only behaviour.

## Linux path

`~/.config/goose/config.yaml + custom_providers/<id>.json`

This client has **no row** in `rust/configs/software.40.md`, so its path is asserted against the fixture and the port's own path resolver rather than against the inventory.
