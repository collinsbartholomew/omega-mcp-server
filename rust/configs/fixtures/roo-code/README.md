# roo_code — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/RooCodeInc/Roo-Code |
| License | Apache-2.0 |
| Source on this disk | /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/repos-src/roo-code |
| Reference | b867ec9145750d0ae1ff7f02d35406e9bf2a0b16 |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.cli-settings.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.provider-settings.ts` | packages/types/src/provider-settings.ts — `providerSettingsSchemaDiscriminated`, `providerSettingsSchema` |
| `valid.cli-settings.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- provider-settings.ts sha256 e95fde22c151e7a1…

## What the excerpt omits

An entry is validated against the discriminated union on `apiProvider`, so an entry whose apiProvider is not in the union is refused. The CLI's own settings file is `~/.roo/cli-settings.json`; the extension keeps its provider profiles in VS Code global state under `roo-cline.*` keys.

## Where the port stands

The port has **no writer for this client**. The test module that reads these fixtures asserts what the config must contain and names the writer as the missing piece, so the gap is a fact in the suite rather than a silence.

## Linux path

`~/.roo/cli-settings.json (CLI) + VS Code settings keys roo-cline.*`

The same cell appears in `rust/configs/software.40.md` for **Roo Code**, and the test asserts the two agree.
