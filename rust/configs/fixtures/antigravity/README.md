# antigravity — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/google-gemini/gemini-cli (Antigravity is a Gemini CLI fork and shares this settings shape) |
| License | Apache-2.0 |
| Source on this disk | vendored copy: /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega/tests/clientconf/antigravity · clone: /home/omega/@OMEGA/@PROJECTS/repos-src/gemini-cli |
| Reference | fixture pinned in omega/tests/clientconf/.pin = 6eca3d0f09a5f3f7779cc9cacb626874771c5e84; the clone on disk is at 1ae374fd57f77d95d0860c506b7e0c235cc0e085 (2026-12-13) |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.mcp_config.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.settings.json` | schemas/settings.schema.json — `properties.mcpServers` and `$defs.MCPServerConfig` |
| `valid.mcp_config.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- settings.schema.json sha256 76a9a09dd97faa1f…

## What the excerpt omits

The excerpt covers the MCP surface the daemon owns. **Divergence the harness makes visible:** the CLI settings file the writer maintains carries `modelProvider` and `customModelsConfig`, which this schema does not declare (its root is strict, `additionalProperties: false`) — so that surface is asserted as a documented contract rather than as a schema-validated one, and the test pins the fact so it cannot grow silently.

## Where the port stands

The port ships a writer for this client (`antigravity config` in `omega_agent_studio::clients::client_writers()`), and `rust/crates/omega-agent-studio/tests/client_config_fixtures.rs` runs the generated config through these fixtures: the valid example's shape, the invalid example's refusal, the Linux path the operator's inventory records, and the writer's idempotence and merge-only behaviour.

## Linux path

`~/.gemini/config/mcp_config.json (+ antigravity-cli/settings.json)`

The same cell appears in `rust/configs/software.40.md` for **Gemini CLI**, and the test asserts the two agree.
