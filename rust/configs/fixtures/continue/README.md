# continuedev — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/continuedev/continue |
| License | Apache-2.0 |
| Source on this disk | /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/repos-src/continue |
| Reference | 5522c6f44ca0ac3528b37244818fbfa39b5af470 |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.config.yaml` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.json` | extensions/vscode/config_schema.json — `$defs.ModelDescription` (the models[] schema) |
| `valid.config.yaml` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- config_schema.json sha256 f398a032a6a0f326…

## What the excerpt omits

The excerpt keeps `ModelDescription` whole, including its provider enum, because that enum is the validation surface that refuses an unknown provider. `title`, `provider` and `model` are required; `apiBase`, `apiKey`, `contextLength` and `capabilities` are the endpoint, credential and metadata fields. software.40-sources.md names Continue as the candidate pattern for a generic writer (base URL + key + model metadata), which is why this fixture is the one to satisfy first.

## Where the port stands

The port has **no writer for this client**. The test module that reads these fixtures asserts what the config must contain and names the writer as the missing piece, so the gap is a fact in the suite rather than a silence.

## Linux path

`~/.continue/config.yaml (or config.json)`

The same cell appears in `rust/configs/software.40.md` for **Continue**, and the test asserts the two agree.
