# avante — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/avante-corp/avante.nvim |
| License | Apache-2.0 |
| Source on this disk | /home/omega/research-scratch/avante |
| Reference | ca06d157279e658a3c585750dc1c92711b7bb1ba |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.config.lua` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.config.lua` | lua/avante/config.lua — the providers defaults table |
| `valid.config.lua` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- config.lua sha256 00703646005635c5…

## What the excerpt omits

There is no config file: the user calls `require("avante").setup{...}`, so the Lua table *is* the schema. A provider entry carries `endpoint`, `api_key_name` (an environment variable *name*) and `model`. The tests assert what the fixtures record because the port cannot parse Lua yet.

## Where the port stands

The port has **no writer for this client**. The test module that reads these fixtures asserts what the config must contain and names the writer as the missing piece, so the gap is a fact in the suite rather than a silence.

## Linux path

`Neovim config: require("avante").setup{...} (no dedicated file)`

The same cell appears in `rust/configs/software.40.md` for **avante.nvim**, and the test asserts the two agree.
