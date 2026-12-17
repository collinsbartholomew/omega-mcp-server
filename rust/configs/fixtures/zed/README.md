# zed — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/zed-industries/zed |
| License | GPL-3.0 + Apache-2.0 (dual) |
| Source on this disk | /home/omega/research/zed.git |
| Reference | 3c13985892fd12d6d262cc60500da974f4240baa (2026-12-13) |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.settings.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.settings.rs` | crates/language_models/src/settings.rs — `AllLanguageModelSettings` (the settings root) |
| `valid.settings.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- settings.rs sha256 bbddb7aecbc1e095…; open_ai_compatible.rs sha256 357000c2dc330001…; use-api-access.md sha256 74b9d07c82a7190c…; default.json sha256 a479138c6ad26c25…

## What the excerpt omits

Zed publishes no JSON Schema for its settings; the structs are the schema of record, which is why the fixture is the struct excerpt. `OpenAiCompatibleAvailableModel` (re-exported as `settings::OpenAiCompatibleAvailableModel`) carries `name`, `display_name`, `max_tokens`, `reasoning_effort` and `capabilities`.

## Where the port stands

The port ships a writer for this client (`zed settings` in `omega_agent_studio::clients::client_writers()`), and `rust/crates/omega-agent-studio/tests/client_config_fixtures.rs` runs the generated config through these fixtures: the valid example's shape, the invalid example's refusal, the Linux path the operator's inventory records, and the writer's idempotence and merge-only behaviour.

## Linux path

`~/.config/zed/settings.json`

The same cell appears in `rust/configs/software.40.md` for **Zed**, and the test asserts the two agree.
