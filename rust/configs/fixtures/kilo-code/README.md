# kilo_code — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/Kilo-Org/kilocode |
| License | MIT (fork of opencode) |
| Source on this disk | /home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/repos-src/kilo-code |
| Reference | a360e0ee2a86c9bfab2aa46565dfe7e2571c75a1 |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.kilo.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.global.ts` | packages/core/src/global.ts — `Path.config` = xdgConfig + "kilo" |
| `valid.kilo.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- global.ts sha256 f6dc6991d352b8c9…; paths.ts sha256 9b8be4df558b2192…

## What the excerpt omits

The config directory is XDG config plus the app name (`~/.config/kilo` on Linux), and the files discovered under it are `kilo.json`/`kilo.jsonc` alongside the project-level `.kilocode`/`.kilo` directories walked upward from the working tree.

## Where the port stands

The port has **no writer for this client**. The test module that reads these fixtures asserts what the config must contain and names the writer as the missing piece, so the gap is a fact in the suite rather than a silence.

## Linux path

`~/.config/kilo/kilo.json|kilo.jsonc (+ project .kilocode/, .kilo/)`

The same cell appears in `rust/configs/software.40.md` for **Kilo Code**, and the test asserts the two agree.
