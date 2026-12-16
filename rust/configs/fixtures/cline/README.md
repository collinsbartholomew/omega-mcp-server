# cline — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/cline/cline |
| License | Apache-2.0 |
| Source on this disk | /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/repos-src/cline |
| Reference | df56020eed56a6f375e39f04746968d41d0b4df6 |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.providers.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.disk.ts` | apps/vscode/src/core/storage/disk.ts — `getClineHomePath()` |
| `valid.providers.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- disk.ts sha256 6a8eb564aeae20d5…; providers.json sha256 2c35d9df8f85f3dc…

## What the excerpt omits

Every platform resolves the same `~/.cline` home; the CLI keeps `settings/providers.json` and `cline_mcp_settings.json` under it. The valid example follows the layout of the repo's own CLI fixture with a custom OpenAI-compatible provider entry.

## Where the port stands

The port has **no writer for this client**. The test module that reads these fixtures asserts what the config must contain and names the writer as the missing piece, so the gap is a fact in the suite rather than a silence.

## Linux path

`~/.cline/ (home dir; cline_mcp_settings.json, providers.json)`

The same cell appears in `rust/configs/software.40.md` for **Cline**, and the test asserts the two agree.
