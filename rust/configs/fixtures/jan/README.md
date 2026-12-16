# jan — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/janhq/jan |
| License | Apache-2.0 |
| Source on this disk | /home/omega/research-scratch/jan_global_config.rs (research-wave fetch; no commit recorded) |
| Reference | — (unpinned research excerpt: the upstream file is named but no ref was recorded) |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.config.toml` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.global_config.rs` | src-tauri/src/core/agent/global_config.rs — `GlobalConfigToml` and the `[providers.*]` template |
| `valid.config.toml` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- global_config.rs sha256 4e9335a2f163ac37…

## What the excerpt omits

`GlobalConfigToml` is the schema of record: a flat settings header, then a map of provider tables. A missing file is an empty provider set, not an error — the per-project `~/.jan/projects/<id>/agent.toml` overrides it. This is the only fixture whose upstream ref is unrecorded; treat it as an excerpt of the named file rather than a pinned one.

## Where the port stands

The port has **no writer for this client**. The test module that reads these fixtures asserts what the config must contain and names the writer as the missing piece, so the gap is a fact in the suite rather than a silence.

## Linux path

`~/.jan/config.toml (+ per-project ~/.jan/projects/<id>/agent.toml)`

The same cell appears in `rust/configs/software.40.md` for **Jan**, and the test asserts the two agree.
