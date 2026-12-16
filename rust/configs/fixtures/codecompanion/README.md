# codecompanion — vendored config fixtures

| | |
|---|---|
| Upstream repository | github.com/olimorris/codecompanion.nvim |
| License | Apache-2.0 |
| Source on this disk | /home/omega/research-scratch/cc |
| Reference | bebdb352dff7d0f220c15fde45d02d51ecdf7f47 (release 20.6.0) |
| Vendored on | 2026-12-14 |

## Provenance of each fixture

| fixture | upstream file |
|---|---|
| `invalid.config.lua` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |
| `schema.config.lua` | lua/codecompanion/config.lua — the adapters.http catalogue |
| `valid.config.lua` | derived from the upstream shape above (not an upstream file: a hand-written minimal example that satisfies / violates it) |

Upstream file hashes at the reference above:

- config.lua sha256 176cdda61eb1f0c3…

## What the excerpt omits

There is no config file: the user calls `require("codecompanion").setup{...}`. An adapter entry is a table under `adapters.http` with its `url` and the `env.api_key` variable name. The tests assert what the fixtures record because the port cannot parse Lua yet.

## Where the port stands

The port has **no writer for this client**. The test module that reads these fixtures asserts what the config must contain and names the writer as the missing piece, so the gap is a fact in the suite rather than a silence.

## Linux path

`Neovim config: require("codecompanion").setup{...} (no dedicated file)`

The same cell appears in `rust/configs/software.40.md` for **codecompanion.nvim**, and the test asserts the two agree.
