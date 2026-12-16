# wave — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/wavetermdev/waveterm |
| License | Apache-2.0 |
| Source on this disk | /home/omega/research-scratch/wave_schema_settings.json, wave_wavebase.go (research-wave fetch; no commit recorded) |
| Reference | — (unpinned research excerpt: the upstream file is named but no ref was recorded) |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.settings.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.json` | schema/settings.json — the `ai:*` mode keys |
| `valid.settings.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- schema/settings.json sha256 2e1566d0599a16dd…; wavebase.go sha256 80dfbaa65eb777c6…

## What the excerpt omits

The settings schema is strict about the `ai:*` key spellings (`ai:baseurl`, `ai:apitoken`, `ai:model`, `ai:preset`, `ai:apitype`): an undeclared key is refused, not ignored. The AI presets live in `waveai.json` beside settings.json.

## Where the port stands

The port has **no writer for this client**. The test module that reads these fixtures asserts what the config must contain and names the writer as the missing piece, so the gap is a fact in the suite rather than a silence.

## Linux path

`~/.waveterm/config/settings.json (WAVETERM_CONFIG_HOME override)`

The same cell appears in `rust/configs/software.40.md` for **Wave**, and the test asserts the two agree.
