# crush — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/charmbracelet/crush |
| License | FSL-1.1-MIT (source-available) |
| Source on this disk | /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/.oss-src/crush |
| Reference | 46995314c5553e96f72e73a48e8d2ab1cc8feb34 (2026-12-12) |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.crush.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.json` | schema.json — the de-facto schema of crush.json (`$defs.ProviderConfig`, `$defs.Model`) |
| `valid.crush.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- schema.json sha256 7ebcccfb2763ac97…

## What the excerpt omits

The excerpt keeps `$defs.ProviderConfig`, `$defs.Model` and the sub-defs a model entry requires (`Pricing`, `Reasoning`, `Capabilities`), plus the `providers` key of `$defs.Config`; the other 31 `$defs` are omitted. The crushrc itself is executable shell (`internal/shellconfig/load.go`), so it has no JSON Schema: the test asserts the writer's provider and model attributes against the fields this schema declares.

## Where the port stands

The port ships a writer for this client (`crush rc` in `omega_agent_studio::clients::client_writers()`), and `rust/crates/omega-agent-studio/tests/client_config_fixtures.rs` runs the generated config through these fixtures: the valid example's shape, the invalid example's refusal, the Linux path the operator's inventory records, and the writer's idempotence and merge-only behaviour.

## Linux path

`~/.config/crush/crushrc (+ crush.json sibling)`

The same cell appears in `rust/configs/software.40.md` for **Crush**, and the test asserts the two agree.
