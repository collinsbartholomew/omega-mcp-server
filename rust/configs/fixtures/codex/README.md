# codex — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/openai/codex |
| License | Apache-2.0 |
| Source on this disk | /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/.oss-src/codex |
| Reference | 9596d6e4c133bab37753d10b1595fc7c8d772d38 (2026-12-13) |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.config.toml` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.json` | codex-rs/core/config.schema.json — `properties.model_providers` and `definitions.ModelProviderInfo` |
| `valid.config.toml` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- config.schema.json sha256 83cd1b248e191bb1…

## What the excerpt omits

The excerpt keeps the `model_providers` surface and the keys around it (`model`, `model_provider`, `model_reasoning_effort`, `approval_policy`, `sandbox_mode`, `chatgpt_base_url`, `openai_base_url`) with the definitions they reference (`ModelProviderInfo`, `WireApi`, `ReasoningEffort`, `AskForApproval`, `SandboxMode`, `ModelProviderAuthInfo`). `wire_api` is a one-value enum since 0.174: only "responses".

## Where the port stands

The port ships a writer for this client (`codex config` in `omega_agent_studio::clients::client_writers()`), and `rust/crates/omega-agent-studio/tests/client_config_fixtures.rs` runs the generated config through these fixtures: the valid example's shape, the invalid example's refusal, the Linux path the operator's inventory records, and the writer's idempotence and merge-only behaviour.

## Linux path

`$CODEX_HOME/config.toml (default ~/.codex/config.toml)`

The same cell appears in `rust/configs/software.40.md` for **Codex CLI**, and the test asserts the two agree.
