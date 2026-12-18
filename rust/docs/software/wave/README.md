# Wave

**Slot in the inventory:** `Wave` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Corrected 2026-12-17** — see "What is corrected" below
**Method:** source (`github.com/wavetermdev/waveterm`) + the app's own documentation (`docs/docs/config.mdx` in the repo, published at docs.waveterm.dev/config)

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.config/waveterm/` — `$WAVETERM_CONFIG_HOME` overrides it outright and `$XDG_CONFIG_HOME/waveterm` wins over the `~/.config` default. Legacy fallback for a pre-v0.9.0 install: `~/.waveterm/config/`, and only when `~/.waveterm/wave.lock` exists |
| Config path (macOS) | `~/.config/waveterm/` — the same Unix path. The launcher has no `darwin` branch and does **not** use `Library/Application Support` |
| Config path (Windows) | `%USERPROFILE%\.config\waveterm\` — the launcher has no `win32` branch either; `%APPDATA%` is **not** the config root |
| Config format | JSON |
| Schema documentation | https://github.com/wavetermdev/waveterm (`pkg/wconfig`, `schema/settings.json`, `schema/waveai.json`) |
| Has a providers/model-list section | yes — `waveai.json` AI modes (`ai:provider`, `ai:endpoint`, `ai:apitoken`/`ai:apitokensecretname`, `ai:model`, `ai:apitype`) + the legacy `ai:*` widget block in `settings.json` |
| Source repository | github.com/wavetermdev/waveterm |
| License | Apache-2.0 |

## What is corrected: the recorded root is the pre-v0.9.0 legacy root

The 2026-12-13 rows recorded `~/.waveterm/config/settings.json (WAVETERM_CONFIG_HOME
override)` on Linux, `~/.waveterm/config/` on macOS and `%APPDATA%\waveterm\config\` on
Windows. All three are wrong for a current install, and the Linux and macOS ones point
at a directory the app only reads when a `wave.lock` file is present.

`wavebase.GetWaveConfigDir()` in Go is not where the default is computed — it returns
`ConfigHome_VarCache`, and `CacheAndRemoveEnvVars` fills that from
`os.Getenv(WaveConfigHomeEnvVar)`. The launcher always exports it: `emain-wavesrv.ts`
sets `envCopy[WaveConfigHomeVarName] = getWaveConfigDir()` before spawning `wavesrv`.
So the resolution that matters is `getWaveConfigDir()` in `emain/emain-platform.ts`,
which resolves in this order:

1. **Legacy wave home, for backwards compatibility.** `getWaveHomeDir()` returns
   `$WAVETERM_HOME`, else `~/.waveterm` (`~/.waveterm-dev` for an unpackaged dev build),
   but only when that directory exists **and** contains `wave.lock`. When it does, the
   config root is `<waveHome>/config`.
2. **`$WAVETERM_CONFIG_HOME`**, used as-is with no directory test.
3. **`$XDG_CONFIG_HOME/waveterm`**.
4. **`~/.config/waveterm`** — `path.join(app.getPath("home"), ".config", waveDirName)`.

Step 4 is the same expression on every platform. `app.getPath("home")` returns `$HOME`;
there is no `process.platform === 'darwin'` or `'win32'` branch anywhere in
`getWaveConfigDir`, which is why macOS follows the Unix path rather than
`Library/Application Support`, and why Windows uses `%USERPROFILE%\.config\waveterm`
rather than `%APPDATA%`. The function also `ensurePathExists`es the directory before
returning it, so the app creates the root on first run.

The app's own documentation states the current location plainly: "Wave's configuration
files are located at `~/.config/waveterm/`" and "The main configuration file is
`settings.json` (`~/.config/waveterm/settings.json`)", and closes with the legacy note:
"If you installed Wave pre-v0.9.0 your configuration file will be located at
`~/.waveterm/config/settings.json`. This includes all of the other configuration files
as well: `termthemes.json`, `presets.json`, and `widgets.json`."

AI modes are documented at the same root: "AI modes are configured in
`~/.config/waveterm/waveai.json`", editable with `wsh editconfig waveai.json`.

## What is verified, and what is not

- **Verified from source:** the four-step resolution order above
  (`emain/emain-platform.ts`, `getWaveConfigDir` and `getWaveHomeDir`; the export in
  `emain-wavesrv.ts`; the Go side in `pkg/wavebase/wavebase.go`,
  `CacheAndRemoveEnvVars` / `GetWaveConfigDir`).
- **Verified from the app's docs:** the `~/.config/waveterm/` root, the pre-v0.9.0
  legacy note, and `~/.config/waveterm/waveai.json`.
- **Verified from source:** the parts are named by the JSON tags on `FullConfigType` in
  `pkg/wconfig/settingsconfig.go` — `settings`, `mimetypes`, `defaultwidgets`,
  `widgets`, `presets`, `backgrounds`, `termthemes`, `connections`, `bookmarks`,
  `waveai` — each read as *defaults + `<part>.json` + `<part>/*.json`* through
  `readConfigPart`. Only `settings` and `waveai` carry the AI surface.
- **Not established:** the on-disk path of Wave's secret store, which the AI-mode docs
  use for `ai:apitokensecretname` (`wsh secret set OPENAI_KEY=…`, "Secrets are stored
  encrypted using your system's native keychain"). No path is recorded for it here and
  none is invented.
- **A corpus contradiction, now resolved:** `status-codes.md` listed `aipresets.json`
  among the parts that can emit a syntax error. `schema/aipresets.json` does exist in
  the repository, but no `FullConfigType` field carries the `aipresets` JSON tag — the
  part tags are `presets` and `waveai`. The schema file is unreferenced by the Go
  loader, so the `FullConfigType` list in `behaviours.md` is the correct one.

## Config structure sources

The exact repository files that define this client's config structure and format are
listed in `rust/configs/software.40-sources.md`. Those are the files to vendor as
fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original platform
documents belongs here (NEXT-BIG-THING.md parts 8-10).