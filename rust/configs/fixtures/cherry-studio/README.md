# cherry_studio — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/kangfenmao/cherry-studio |
| License | AGPL-3.0 |
| Source on this disk | /home/omega/@OMEGA/@PROJECTS/repos-src/cherry-studio |
| Reference | db9f17a7ea2d4c431e91cb9bdd22b8e5165fc843 |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.boot-config.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.constants.ts` | src/main/core/paths/constants.ts — `CHERRY_HOME`, `BOOT_CONFIG_PATH` |
| `valid.boot-config.json` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- constants.ts sha256 ea6f1154a8936773…

## What the excerpt omits

The packaged app keeps its provider data in a SQLite database under the Electron userData directory, so `~/.cherrystudio/boot-config.json` is the file-based surface a deployment can write before the first run. The old on-disk provider files are documented only by the v2 migrators (`src/main/data/migration/v2`).

## Where the port stands

The port has **no writer for this client**. The test module that reads these fixtures asserts what the config must contain and names the writer as the missing piece, so the gap is a fact in the suite rather than a silence.

## Linux path

`~/.config/CherryStudio/ (+ ~/.cherrystudio/boot-config.json)`

The same cell appears in `rust/configs/software.40.md` for **Cherry Studio**, and the test asserts the two agree.
