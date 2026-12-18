# avante.nvim

**Slot in the inventory:** `avante.nvim` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Re-verified 2026-12-17** — see "What is re-verified" below
**Method:** source `github.com/avante-corp/avante.nvim` (`yetone/avante.nvim` redirects there), read 2026-12-17

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | **No user-global config file.** The user-global configuration surface is the Lua table passed to `require("avante").setup{...}`, merged over `M._defaults`. The one **file** the plugin reads or writes is `stdpath("state")/avante/config.json` — the last-used-model *state*, whose contents override the configured provider; it is not configuration the operator writes |
| Config path (macOS) | **same** — no user-global file; `stdpath("state")` follows the Unix column (`~/.local/state/nvim`) on macOS |
| Config path (Windows) | **same** — `stdpath("state")` is `~/AppData/Local/nvim-data` on Windows |
| Config format | Lua for configuration; JSON for the state file |
| Schema documentation | https://github.com/avante-corp/avante.nvim/blob/main/lua/avante/config.lua |
| Has a providers/model-list section | yes — `providers` table (endpoint, api_key_name, model, per-provider metadata) |
| Source repository | github.com/avante-corp/avante.nvim (redirects from yetone/avante.nvim) |
| License | Apache-2.0 |

## What is re-verified (2026-12-17)

- **There is no user-global config file, and this is now proven from source rather than
  inferred.** `lua/avante/config.lua` `M.setup(opts)` opens with
  `opts = vim.tbl_deep_extend("force", global_opts, opts or {})`, where `global_opts` is
  a deep copy of `vim.g.avante` when set, and then deep-extends the result over
  `M._defaults`. It reads no file for the user-global surface. Grepping the whole file
  for `io.open`, `vim.fn.readfile`, `dofile` and `loadfile` returns exactly two hits,
  both the state file — `io.open(storage_path, "w")` in `M.save_last_model` and
  `io.open(storage_path, "r")` in `M.get_last_used_model`, where
  `storage_path = vim.fs.joinpath(vim.fn.stdpath("state"), "avante", "config.json")`.
  `lua/avante/utils/init.lua` adds no config read either: its three `io.open` calls are
  `.gitignore` parsing and the file-reading context tools. So the disabled entry for
  this client is **permanent and correct**: there is nothing for the tool to write, and
  there is no file to hunt for.
- **The state file is not configuration, and it is already declared.**
  `M.save_last_model` writes `last_model`, `last_provider`, `provider_model` and
  `save_provider`; `M.get_last_used_model` reads them back and `apply_model_selection`
  **overwrites the configured provider and model with them** at setup. That file is the
  one artifact `recovery/adapters/avantenvim.rs` declares, as `Shape::Json`. A caller
  writing an avante `providers` block would be looking for a file that does not exist.
- **The precedence, for the record:** `vim.g.avante` (highest) → the `opts` table passed
  to `setup{}` → `M._defaults`. `support_paste_from_clipboard` is force-set last from
  `img-clip.nvim` detection, overriding both. Recorded in
  `behaviours.md` → *Behaviours* → **"Config merge precedence"**.
- **No JSON/YAML/TOML schema is published for the config surface**, and none is invented
  here: the schema lives in the Lua `defaults` table, and the ACP agent defaults
  (`acp_providers`, read at config time via `os.getenv`) are Lua too.

## What is verified, and what is not

- **No user-global config file — established from source**, not assumed. The user-global
  configuration surface is a Lua table, and the plugin's own recovery path for the
  *state* file is `os.remove` or a rename to `.bad` — the client healing its own state,
  not a config file being repaired.
- **Not established:** whether any third-party distribution or plugin manager writes a
  user-global avante config file (none is known), and any MCP surface — avante's agent
  integration is **ACP over stdio, not MCP**.

## Config structure sources

The exact repository files that define this client's config structure and format are
listed in `rust/configs/software.40-sources.md`. Those are the files to vendor as
fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original platform
documents belongs here (NEXT-BIG-THING.md parts 8-10).