# PearAI

**Slot in the inventory:** `PearAI` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Corrected 2026-12-17** — see "What is corrected" below
**Method:** source `github.com/trypear/pearai-submodule` (`core/util/paths.ts`, `core/config/load.ts`), read 2026-12-17

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.pearai/config.json` — written with the merged default config if it does not yet exist. The root is `$CONTINUE_GLOBAL_DIR` when set, else `os.homedir()/.pearai`, so a relocation is possible and the same expression is used on every platform. A TypeScript variant is built from `~/.pearai/config.ts` to `~/.pearai/out/config.js`. Cited: `trypear/pearai-submodule` `core/util/paths.ts` (`getContinueGlobalPath`, `getConfigJsonPath`, `getConfigTsPath`, `getConfigJsPath`) and `core/config/load.ts` (`loadSerializedConfig`) — the folder's own `behaviours.md` is still a stub, so the citation is the source, not this folder. |
| Config path (macOS) | `~/.pearai/config.json` — the same expression. The source comment reads "This is ~/.pearai on mac/linux"; the code itself is `path.join(os.homedir(), ".pearai")` with no platform branch, so no macOS-specific directory is claimed. Same citation: `core/util/paths.ts` |
| Config path (Windows) | `~/.pearai/config.json` — the same `path.join(os.homedir(), ".pearai")` expression (`%USERPROFILE%\.pearai\config.json`). No `%APPDATA%` branch exists in the source, so none is recorded. Same citation: `core/util/paths.ts` |
| Config format | JSON (`config.json`; the full schema is published at `trypear/pearai-documentation` `static/schemas/config.json`). This row is verified from the published schema and is **not** part of the unestablished set. Cited: `rust/configs/software.40-sources.md` → the PearAI note ("schema public … editor source is a private submodule"). |
| Schema documentation | https://github.com/trypear/pearai-documentation/blob/main/static/schemas/config.json |
| Has a providers/model-list section | **Yes** — `models[]` with `provider`, `model`, `apiKey`, `apiBase`, `contextLength`, `capabilities`, `engine`, verified from the published JSON schema. Verified from the schema, not from this folder's behaviours research. Cited: `rust/configs/software.40-sources.md` → the PearAI note. |
| Source repository | trypear/pearai-master; the editor source is **`trypear/pearai-submodule`** (a fork of Continue, public, ~1 430 files on `main`) — the corpus's "private submodule" claim is wrong |
| License | Apache-2.0 (`trypear/pearai-submodule`, confirmed via the GitHub API); `trypear/pearai-master` itself carries no license in its repo metadata |

## What is corrected (2026-12-17)

- **The config path is now established, and the reason it was not is corrected.** The corpus
  recorded the editor source as a private submodule of `trypear/pearai-master`, so "no
  directory can be derived from source". The submodule is in fact a **public** repository,
  `github.com/trypear/pearai-submodule` (described as "An extension within PearAI. A fork of
  Continue"), default branch `main`, ~1 430 tracked files.
- **`core/util/paths.ts` states the root verbatim:**
  `const CONTINUE_GLOBAL_DIR = process.env.CONTINUE_GLOBAL_DIR ?? path.join(os.homedir(), ".pearai")`,
  and `getContinueGlobalPath()` returns it (creating it if absent).
  `getConfigJsonPath(ideType)` returns `path.join(getContinueGlobalPath(), "config.json")`
  and writes a default document (`defaultConfig` / `defaultConfigJetBrains`) when the file
  does not exist. `loadSerializedConfig` in `core/config/load.ts` is the reader: it calls
  `getConfigJsonPath(ideType)` and throws `Failed to parse config.json: {e}` on a bad parse.
- **Other named files in the same root, all from `core/util/paths.ts`:** `config.ts`
  (`getConfigTsPath`, built by esbuild to `out/config.js` via `getConfigJsPath`),
  `.continuerc.json` (`getContinueRcPath`), `.env` (`getContinueDotEnv`), `sessions/`,
  `index/` (+ `index.sqlite`, `lancedb/`, `autocompleteCache.sqlite`, `docs.sqlite`),
  `dev_data/devdata.sqlite`, `logs/`, and `.configs/<hostname>/config.json` for a remote
  config server (`getConfigJsonPathForRemote`).
- **What this folder's `behaviours.md`, `messages.md` and `status-codes.md` still do not
  cover:** precedence across the `.ts`/`.js`/`.json` variants, the remote-config merge
  behaviour, and every non-path behaviour. Those sections remain the "To be researched"
  stubs and this correction is about the identity row only.

## What is verified, and what is not

- **Corrected above: the on-disk location is established.** `~/.pearai/config.json`, with
  `$CONTINUE_GLOBAL_DIR` as the relocation variable, read by
  `trypear/pearai-submodule` `core/config/load.ts` (`loadSerializedConfig`) and resolved by
  `core/util/paths.ts` (`getConfigJsonPath`). The folder's other three documents are still
  unexamined stubs, and `rust/configs/software.40-sources.md` still carries the
  "private submodule" note that this finding disproves.
- **What *is* verified, and is therefore stated rather than downgraded:** the format is
  JSON and the provider section is `models[]` with `provider`, `model`, `apiKey`,
  `apiBase`, `contextLength`, `capabilities`, `engine` — both read from the published
  `pearai-documentation` schema, not from this folder's behaviours research.
- See `rust/configs/software.40.md` for this row's state.

## Config structure sources

The exact repository files that define this client's config structure and format
are listed in `rust/configs/software.40-sources.md`. Those are the files to
vendor as fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original
platform documents belongs here (NEXT-BIG-THING.md parts 8-10).
