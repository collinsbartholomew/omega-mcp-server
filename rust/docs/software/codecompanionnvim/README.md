# codecompanion.nvim

**Slot in the inventory:** `codecompanion.nvim` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Re-verified 2026-12-17** — see "What is re-verified" below
**Method:** source `github.com/olimorris/codecompanion.nvim`, read 2026-12-17

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | **No user-global config file.** The user-global surface is the Lua module in the operator's Neovim config: `require("codecompanion").setup{...}`, merged over the plugin's own `defaults` table. The one **file** layer is per-project and opt-in: filenames named in `opts.per_project_config.files` are `dofile`d from the current working directory. That list ships **empty**, so out of the box no file is read |
| Config path (macOS) | **same** — no user-global file; the same opt-in per-project Lua files |
| Config path (Windows) | **same** |
| Config format | Lua (both the `setup{}` table and the per-project files return Lua tables). **Not** JSON, YAML or TOML |
| Schema documentation | https://github.com/olimorris/codecompanion.nvim/blob/main/lua/codecompanion/config.lua |
| Has a providers/model-list section | yes — `adapters` table (model, endpoint, schema, context/token limits) |
| Source repository | github.com/olimorris/codecompanion.nvim |
| License | Apache-2.0 |

## What is re-verified (2026-12-17)

- **There is no user-global config file, and this is now proven from source rather than
  inferred.** `lua/codecompanion/config.lua` `M.setup(args)` performs exactly two kinds
  of filesystem interaction: `args = vim.deepcopy(args or {})`, the `get_per_project_config()`
  call at the end, and nothing else. A grep of the file for `io.open`,
  `vim.fn.readfile`, `dofile` and `loadfile` returns a single hit — the
  `pcall(dofile, path)` inside `get_per_project_config`. So the disabled entry for this
  client is **permanent and correct**: there is nothing for the tool to write.
- **The one file layer exists, and it is not a place the tool can write.**
  `opts.per_project_config` defaults to `{ enabled = true, files = {}, paths = {} }`.
  `get_per_project_config()` merges (a) each `paths` entry whose expanded path equals
  `vim.fn.getcwd()`, then (b) a `dofile` of `joinpath(cwd, filename)` for each filename
  in `files`. The loaded file must return a **Lua table**; a failed load or a non-table
  result warns and is skipped, never fatal. Two reasons this is not a config path the
  tool could ever use: the file is **Lua** (no `Shape` variant and no detector parses
  it), and it is **relative to the current working directory**, not to the home
  directory.
- **The Copilot credential lookup order was read verbatim from
  `lua/codecompanion/adapters/http/copilot/token.lua` (`find_config_path`)**, and it
  matches the order the corpus already recorded: `$CODECOMPANION_TOKEN_PATH` returned
  as-is with no check; `$XDG_CONFIG_HOME` only `if path and vim.fn.isdirectory(path) > 0`;
  `~/AppData/Local` on win32 with the same test; else `~/.config` with the same test;
  and otherwise the function falls off the end returning `nil`. There is **no
  unconditional fallback**. Recorded in
  `behaviours.md` → *Behaviours* → **"Copilot token exchange"**, and it is the authority
  `recovery/adapters/copilot_chat.rs` cites.
- **`.codecompanion/` is documentation, not configuration.** The tree was inspected on
  2026-12-17: it holds markdown documentation (`chat.md`, `rules.md`, `workflows.md`,
  `tools.md`, `ui.md`, `adapters/adapters.md`, `acp/acp.md`, …) and one 148 KB
  `acp_json_schema.json` whose top-level `title` is "Agent Client Protocol" — it is the
  ACP protocol schema, not a config file for this plugin. No configuration lives in it,
  so `software.40-sources.md` naming that file did not establish a config path.

## What is verified, and what is not

- **No user-global config file — established from source**, not assumed. The user-global
  configuration surface is the Lua table passed to `M.setup`.
- **A per-project Lua file layer exists** and is opt-in; see above. It is not a path the
  tool can write, and it is not a home-directory path.
- **Not established:** whether any *third-party* distribution of this plugin writes a
  user-global file (none is known); and the plugin's own `.codecompanion/` directory is
  documentation, not configuration.

## Config structure sources

The exact repository files that define this client's config structure and format are
listed in `rust/configs/software.40-sources.md`. Those are the files to vendor as
fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original platform
documents belongs here (NEXT-BIG-THING.md parts 8-10).