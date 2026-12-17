# claude — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/anthropics/claude-code |
| License | proprietary (Anthropic Commercial ToS; source-available) |
| Source on this disk | /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/repos-src/claude-code |
| Reference | 2c55fe5e315d38e9e8c85c6858621949471dbddf (2026-12-13) |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.settings.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.names-settings-file.ts` | examples/settings/settings-strict.json — the canonical settings.json example (basis of valid.settings.json) |
| `valid.settings.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- settings-strict.json sha256 24434853701e419d…; names-settings-file.ts sha256 ad26accad1f0403b…

## What the excerpt omits

Claude Code ships no JSON Schema for settings.json; the file names in `names-settings-file.ts` (`settings.json`, `settings.local.json`, `cowork_settings.json`, `keybindings.json` under a `.claude` folder or `CLAUDE_CONFIG_DIR`) are the path contract, and `examples/settings/README.md` records that settings files must be strict JSON — which is what invalid.settings.json stands for. `examples/mdm/managed-settings.json` is the enterprise-level file and is not vendored.

## Where the port stands

The port ships a writer for this client (`claude config` in `omega_agent_studio::clients::client_writers()`), and `rust/crates/omega-agent-studio/tests/client_config_fixtures.rs` runs the generated config through these fixtures: the valid example's shape, the invalid example's refusal, the Linux path the operator's inventory records, and the writer's idempotence and merge-only behaviour.

## Linux path

`~/.claude/settings.json`

The same cell appears in `rust/configs/software.40.md` for **Claude Code**, and the test asserts the two agree.
