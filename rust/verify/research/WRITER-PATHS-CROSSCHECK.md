# Writer path cross-check — what the writers resolve against where the clients read

**Scope.** Every config path the writers resolve: `omega-settings/src/paths.rs` (the
per-client resolvers), `omega-settings/src/platform.rs` (the platform-split Zed/goose
resolvers), `omega-settings/src/defaults.rs` (`defaults_for` → the `Clients` defaults and
the `software::SEEDS` inventory table), `omega-agent-studio/src/clients.rs` (the eight
`write_*` writers, `route`/`route_for`/`configured_writer_path`, `daemon_home`, and the
credential exports), and `omega-agent-studio/src/writers/descriptor.rs`
(`Descriptor::resolve`, `platform_path`, `expand_path` — the path the inventory-driven
writer actually writes to).

**Authority.** `rust/docs/software/<client>/` only. Where a client has no folder, the
finding says so rather than guessing.

**Method.** One client per finding. Each finding names the symbol that resolves the path,
the symbol that writes it, and the documented behaviour that contradicts it.

**Excluded as already fixed:** Zed's `api_key` in `settings.json`, Claude Code's
user-scope MCP living in `~/.claude.json`. Both are confirmed fixed in the code and are
not re-reported; finding 6 and finding 7 below are about *where* the fixed code writes,
not about what it writes.

---

## 1. Zed — the macOS settings path is the data directory, not the config directory

**Resolves:** `omega_settings::paths::zed_settings_path`, whose
`cfg!(target_os = "macos")` arm returns
`<home>/Library/Application Support/Zed/settings.json`. Its own comment justifies this by
pointing at "the Darwin column of this crate's own software inventory (`defaults.rs`, the
`zed` row)".

**Inventory:** `omega_settings::defaults::software::SEEDS`, the `zed` row's `darwin`
column, carries the same `~/Library/Application Support/Zed/settings.json`. It reaches the
disk through `descriptor::Descriptor::resolve` → `platform_path` (`Platform::Darwin` from
`Platform::from_triple("macos")`) → `descriptor::expand_path` → `writers::write_client` →
`descriptor.can_write`.

**Writes:** on macOS, twice — `clients::write_zed` through `cfg.zed_settings_path` (which
`defaults_for` fills from `zed_settings_path`), and `clients::write_inventory_for` through
the SEED row. `write_zed_settings_from_data` calls `fs::create_dir_all` on the parent, so
the directory is materialised if it does not exist.

**Zed reads:** `docs/software/zed/behaviours.md` carries a row headed
*"macOS config dir is `~/.config/zed`, **not** `~/Library/Application Support/Zed`"*,
citing Zed's `crates/paths/src/paths.rs` `config_dir()`, with the effect column stating
plainly: *"A port that writes the macOS path from the README lands in a directory Zed
never reads."* The same file's user-settings row gives
`~/.config/zed/settings.json` on macOS **and** Linux, and its derived-dirs row puts
`~/Library/Application Support/Zed` under `data_dir()` — the data tree, not the config
tree.

**The contradiction is inside the repo.** `zed/README.md`'s Identity table is the row that
says Application Support; the SEED was built from the README, and the behaviours document
— which is the one that cites Zed's source — says the opposite. Two other resolvers in
this codebase already agree with the behaviours document and disagree with the SEED:
`omega_settings::platform::default_zed_settings_path` (the `#[cfg(unix)]` arm) returns
`<home>/.config/zed/settings.json` on macOS, and `clients::recovery::adapters::zed` uses
`home_path(home, ".config/zed")`. So the crate holds three answers and the two that feed
writes are the wrong ones.

**Effect.** On macOS both write paths put `settings.json` inside Zed's data directory,
which Zed does not read as settings. The provider registrations never take effect, and the
writer logs `zed settings written` with the path.

---

## 2. Zed — `XDG_CONFIG_HOME` is ignored by the resolver that feeds the default

**Resolves:** `paths::zed_settings_path(home, _lookup)`. The lookup parameter is accepted
and explicitly unused (the signature's doc says so: "the lookup argument is accepted and
ignored"); the non-Windows branch hardcodes `join(&[&base, ".config", "zed", "settings.json"])`.

**Feeds:** `defaults::defaults_for` calls `zed_settings_path(home, lookup)` for
`AutoServices.zed.path`, which becomes `Config::zed_settings_path` in
`omega-agent-studio/src/config.rs`, which is what `write_zed_settings_from` and
`write_zed_settings_from_data` read and write. The `lookup` argument is passed and thrown
away on the way.

**Zed reads:** `zed/behaviours.md`, user-settings row: *"`~/.config/zed/settings.json` on
macOS **and** Linux (`$XDG_CONFIG_HOME/zed/settings.json`)"*, citing Zed's `config_dir()`.
The same folder records `FLATPAK_XDG_CONFIG_HOME` as a Linux override of the config
category.

**The crate already contains the correct behaviour.**
`omega_settings::platform::default_zed_settings_path` honours `XDG_CONFIG_HOME` first and
falls back to `<home>/.config/zed`, and carries a test asserting it
(`default_zed_settings_path_honours_xdg_then_home`). `paths::zed_settings_path` does not
call it. Two resolvers for one file, one of them XDG-aware, and the XDG-blind one is the
one the daemon default uses.

**Effect.** An operator with `XDG_CONFIG_HOME` set (or running Zed under Flatpak) gets
`~/.config/zed/settings.json` written while Zed reads `$XDG_CONFIG_HOME/zed/settings.json`.
The inventory half has the same blind spot for a different reason — see finding 4.

---

## 3. Goose — the writer honours a variable goose does not have, and ignores the one it does

**Resolves:** `paths::goose_providers_dir`, which returns
`<GOOSE_CONFIG_ROOT>/custom_providers` when `GOOSE_CONFIG_ROOT` is set, and otherwise
`%APPDATA%\Block\goose\config\custom_providers` on Windows or `<home>/.config/goose/custom_providers`.

**Feeds:** `defaults::default_clients` → `Clients.goose.dir`, consumed by
`clients::write_goose`, `write_goose_bridge`, `write_goose_active`,
`goose_provider_path` and `goose_config_path`.

**Goose reads:** `docs/software/goose/behaviours.md`, root-override row:
*"`GOOSE_PATH_ROOT` — when set, the whole config/data/state/plugins tree moves under it;
it must be an absolute path (relative values are ignored)"*, with the effect
*"A sandboxed/relocated goose reads none of the default paths"*. `GOOSE_CONFIG_ROOT` does
not appear anywhere in the corpus; `goose/README.md` names `GOOSE_PATH_ROOT`,
`GOOSE_ADDITIONAL_CONFIG_FILES` and `/etc/goose/config.yaml` as the overrides read from
goose's `config/paths.rs`.

**What is right:** the Windows arm (`%APPDATA%\Block\goose\config\custom_providers`) and
the deliberate refusal to substitute `XDG_CONFIG_HOME` — `goose/behaviours.md` has a row
headed *"XDG is not used"* saying goose joins `.config/goose` directly off the home dir.
That row is correctly implemented.

**A third answer exists.** `omega_settings::platform::default_goose_providers_dir` (the
`#[cfg(unix)]` arm) ignores *both* variables by design, per its own comment. So the crate
has three resolvers for one directory and none of them agrees with the documented
relocation.

**The recovery registry already knows.** `clients::recovery::adapters::goose` declares
`relocation_vars: &["GOOSE_PATH_ROOT"]` with `default_roots: &[".config/goose"]` and a doc
comment naming it. The diagnostic half of the binary is correct about a variable the write
half ignores.

**Also in this writer:** `write_goose` resolves `route(cfg, "goose")` and uses it only for
the enabled gate and a divergence warning; every read, write and prune uses `target.dir`.
Note that `configured_writer_path` returns a *directory* for goose (`clients.goose.dir`)
while `WriterRoute::path` for the same slug is the inventory's *file*
(`~/.config/goose/config.yaml`) — the route type carries both kinds as if they were one,
which is what makes the divergence check compare a file against a directory-derived path.

**Effect.** An operator who relocates goose the way goose documents is ignored: the
provider files and `config.yaml` are written to the default tree and never read. Setting
the invented `GOOSE_CONFIG_ROOT` moves the writer's output and has no effect on goose at
all. *(Already recorded in `REAL-WORLD-WRITERS.md` §7; still unfixed in the code.)*

---

## 4. Crush — the two halves of the binary disagree about `XDG_CONFIG_HOME`

**The writer half is correct.** `paths::crush_rc_path` returns
`<CRUSH_GLOBAL_CONFIG>/crushrc` when the override is set (treated as a directory, which
matches `crush/behaviours.md`: *"`CRUSH_GLOBAL_CONFIG` (which sets the *directory*; the
JSON sibling name is still `crush.json`)"*), and otherwise
`$XDG_CONFIG_HOME/crush/crushrc` or `<home>/.config/crush/crushrc`. Both match the
documented chain — `home.Config()/crush/…` is *"`$XDG_CONFIG_HOME/crush/crush.json` or
`~/.config/crush/crush.json`"*, and the shell-config-sibling row confirms a `crushrc` is
looked for *next to* every JSON config path. `write_crushrc` writes
`route.resolve_path(&target.path)`, i.e. this path.

**The inventory half is not.** `defaults::software::SEEDS` carries the crush row as
`linux: "~/.config/crush/crushrc"`, `darwin: "~/.config/crush/crushrc"`,
`windows: "%USERPROFILE%\\.config\\crush\\crushrc"` — no XDG arm.
`descriptor::expand_path` expands only `~`, `%USERPROFILE%`, `%APPDATA%` and
`%LOCALAPPDATA%`; it has no XDG case and consults no environment variable. So
`write_inventory_for` → `write_client` writes at the literal `~/.config` path.

**Effect.** With `XDG_CONFIG_HOME` set, `write_crushrc` writes
`$XDG_CONFIG_HOME/crush/crushrc` and the inventory writer writes `~/.config/crush/crushrc`.
Crush reads the XDG one (per the documented `home.Config()`). Two files, one of them
unread, and both writers log success. The same blind spot in `expand_path` applies to
every `~/.config/...` SEED row whose client honours XDG — Zed (finding 2) and Kilo Code
(finding 5) are the two with documentary evidence in this corpus.

---

## 5. Kilo Code — the inventory row hardcodes a root the client overrides wholesale

**Resolves:** `defaults::software::SEEDS`, the `kilo-code` row:
`linux`/`darwin` `~/.config/kilo/kilo.jsonc`, `windows` `%APPDATA%\kilo\kilo.jsonc`,
expanded by `descriptor::expand_path` and written by `writers::write_client` through
`writers::kilo_code`.

**Kilo reads:** `docs/software/kilo-code/behaviours.md`, global-config-directory row:
*"`Global.Path.config` = `path.join(xdgConfig, "kilo")`, i.e. `~/.config/kilo` on
Linux/macOS. Overridden wholesale by `KILO_CONFIG_DIR`. The `make()` service returns
`Flag.KILO_CONFIG_DIR ?? Path.config`."* The same folder records that resolved XDG paths
are sanitised and that the state dir depends on whether `XDG_STATE_HOME` is set.

**Defect.** Neither relocation the client documents is consulted: the SEED row is a
literal string, and `expand_path` has no environment arm. An operator who sets
`KILO_CONFIG_DIR` — the documented wholesale override — gets the registration written
into `~/.config/kilo/kilo.jsonc`, which Kilo never opens. An operator who sets
`XDG_CONFIG_HOME` gets the same.

**Effect.** Silent wrong-location for a relocated Kilo. (`clients::recovery::adapters::kilo_code`
hardcodes the same `~/.config/kilo/kilo.jsonc` and `~/.local/share/kilo/kilo.db`, so the
diagnostic half shares the blind spot.)

---

## 6. Claude Code — the user-MCP file ignores both `CLAUDE_CONFIG_DIR` and `Config::home`

**The settings half is correct.** `paths::claude_path` returns
`<CLAUDE_CONFIG_DIR>/settings.json` when the variable is set, else `<home>/.claude/settings.json`.
That matches `claude-code/behaviours.md`: *"Config directory resolution | `CLAUDE_CONFIG_DIR`
when set, else `$HOME/.claude`, else `%USERPROFILE%\.claude` … `CLAUDE_CONFIG_DIR` also
relocates settings, session history and plugins"*, whose effect column says *"The port's
writer must honour `CLAUDE_CONFIG_DIR` before falling back to home."* `write_claude`
resolves through `route(cfg, "claude-code")`.

**The MCP half is not.** `clients::write_claude_user_mcp` — the function the fix moved the
registration into — hardcodes `join(&[&daemon_home(), ".claude.json"])`.

`daemon_home()` reads the *live* environment through `env::default_lookup` →
`omega_settings::home::resolve_home` (`HOME`, then `USERPROFILE`, then passwd). It never
consults `CLAUDE_CONFIG_DIR`, and it never consults `Config::home`, which
`clients::daemon_home_for` exists to prefer and which every `route()` call uses.

Two consequences, both verified in the code:

**(a) The two halves point at different roots under relocation.** With `CLAUDE_CONFIG_DIR`
set, `write_claude` writes the `env` block into the relocated settings file and
`write_claude_user_mcp` writes `mcpServers.omega` into `$HOME/.claude.json`. The corpus
does not establish that `.claude.json` stays in `$HOME` under a relocated config dir. What
it does establish cuts the other way: `behaviours.md` says the variable "also relocates
settings, session history and plugins", and `claude-code/messages.md` records Claude Code
itself announcing *"Two Claude Code config files exist: this run uses
/home/you/.claude/.config.json, not /home/you/.claude.json"* — i.e. the in-use state file
can live *inside* the config directory. The writer's assumption is at best unverified.

**(b) `Config::home`'s documented contract is broken.** The field's own doc in
`omega-agent-studio/src/config.rs` promises: *"The client writers resolve the
installations they configure from this, so a process whose `HOME` later changes under a
test (or under the operator's shell) still writes the directory the config was built
against, never whichever directory the process happens to land in."*
`write_claude_user_mcp` calls `daemon_home()`, not `daemon_home_for(cfg)`. The fixture
harness in `tests/client_config_fixtures/support.rs` builds
`Config { …, ..Default::default() }` — so `home` is the empty string — and points every
`ClientTarget.path` at a temp directory, but the MCP write goes to the real
`$HOME/.claude.json` of whatever machine runs the suite.

**Effect.** A relocated Claude Code gets its settings redirected and its MCP registration
left behind in the old home; a test run mutates the operator's real `~/.claude.json`.

**Stale rationale, same client.** `CLIENT_CHANNELS`' claude-code row still delegates the
MCP channel with the reason *"the daemon already merges the `omega` entry into
`settings.json`'s `mcpServers` alongside the env block"* — the exact statement the fix
removed. The delegation itself is still right (the own-writer owns the file), but the
reason now describes a bug.

---

## 7. Zed and goose credentials — the env delivery hardcodes POSIX rc files and a home that is not the config's home

**Symbols:** `clients::export_zed_key` and `clients::zed_provider_env_var`;
`clients::ensure_bridge_credential_export` (called from `write_goose_bridge`).

Both write a marked `export …` block into `<home>/.zshrc`, `.bashrc` and `.profile`.

**Three defects in the path resolution, all verified:**

1. **Different home.** `export_zed_key` calls `daemon_home()`; `ensure_bridge_credential_export`
   calls `std::env::var("HOME")` directly — not even `daemon_home()`, let alone
   `daemon_home_for(cfg)`. The bridge export therefore fails outright on a platform where
   `HOME` is unset and `USERPROFILE` is the documented source
   (`omega_settings::home::resolve_home` exists for exactly that case), returning
   *"no home directory to export the bridge credential into"* — which `write_goose_bridge`
   reduces to a warning and carries on.

2. **The export is invisible to the reader it is meant to feed.**
   `env::default_lookup` reads those same rc files, but only from `env::var("HOME")`, and
   only `break`s out of the loop when that is empty. When `daemon_home()` resolved through
   `USERPROFILE` or the passwd entry, the credential is written to a home the lookup never
   reads. The write and the read are anchored to two different sources of the same value.

3. **Per-platform variant hardcoded.** None of `.zshrc`, `.bashrc`, `.profile` exists on
   Windows. The loop `continue`s on `NotFound` for all three and the function returns
   successfully, so on that platform the credential is silently not delivered while the
   sync reports success. The corpus names no Windows mechanism for either client —
   `zed/behaviours.md` (*"Keys saved through Zed are stored in the system keychain, not in
   `settings.json`"*) and `goose/behaviours.md` (*"A GUI-launched goose inherits none of
   the shell's exports"*) — so the writer's only channel is the one that does not exist
   there.

**Effect.** The `<PROVIDER_ID>_API_KEY` export that replaced the Zed `api_key` field, and
the `OMEGA_BRIDGE_AUTH_TOKEN` export that goose's providers depend on, can both land in a
file nobody reads, on a platform where the file cannot exist, with a success log either way.

---

## 8. Antigravity — two paths inside `~/.gemini` that no document names

**Resolves:** `paths::antigravity_paths` → `~/.gemini/config/mcp_config.json` and
`~/.gemini/antigravity-cli/settings.json`. `defaults::default_clients` fills
`Clients.antigravity.path` and `.settings_path` from it; `write_antigravity` writes the
first and derives the second from `Path::new(&path).parent().parent()` when
`target.settings_path` is empty — i.e. it assumes the MCP config sits exactly two levels
under `~/.gemini` and reconstructs the settings path by arithmetic rather than by
resolution.

**Authority: none.** There is no `docs/software/antigravity/` folder, and
`defaults::software::SEEDS` has no `antigravity` row, so `clients::writer_gaps` reports
the slug as absent from the inventory. The nearest documented client is gemini-cli, which
shares the `~/.gemini` directory: `gemini-cli/behaviours.md` records user settings at
`~/.gemini/settings.json` (`Storage.getGlobalSettingsPath()`), and
`verify/research/PLUGIN-MCP-SURFACE.md` §12 records the registration as *"the
`mcpServers` map in `~/.gemini/settings.json`"*. The `gemini-cli` SEED row names
`~/.gemini/settings.json` too.

Neither `~/.gemini/config/mcp_config.json` nor `~/.gemini/antigravity-cli/settings.json`
appears anywhere in the corpus. `PLUGIN-MCP-SURFACE.md` mentions `mcp_config.json` only as
*this tool's* guard against a non-object `mcpServers` section, not as a researched client
path.

**Effect.** The writer targets two paths nothing verified, inside the directory a
*different* inventory row claims for a different file. Per the gemini-cli research the
registration belongs in `~/.gemini/settings.json`. If Antigravity is genuinely a separate
product, the inventory needs a row for it; if it is gemini-cli, both paths are wrong.

---

## 9. Hermes and deepai-code — hardcoded paths with no inventory row and no document

**Resolves:** `paths::hermes_paths` → `~/.hermes/config.yaml` + `~/.hermes/.env`;
`paths::deepai_code_path` → `~/.pi/agent`. Both feed `defaults::default_clients`.

**Authority: none for either.** No `docs/software/hermes/` or `docs/software/deepai-code/`
folder exists, and `defaults::software::SEEDS` carries no row for either slug, so
`clients::writer_gaps` reports both. Neither resolver honours an environment override or
`XDG_CONFIG_HOME`, unlike the crush/codex/claude resolvers beside them.

`clients::write_deepai` at least uses what it resolves
(`route.resolve_path(&target.path)` → `agent_dir`). `clients::write_hermes` and
`write_hermes_bridge` do not — see finding 10.

**Effect.** Unverifiable by construction. The gap is reported, which is the right
behaviour; the finding is that the report is the only defence, because the writers proceed
to write regardless of what the descriptor says.

---

## 10. Writers that resolve a route and then write somewhere else

`clients::route_for` / `route` / `WriterRoute::resolve_path` exist so that "the path a
writer writes is the path the inventory resolved, with the operator's relocation winning".
Five of the eight writers do that. Three do not:

| Writer | Resolves | Actually reads/writes |
|---|---|---|
| `write_crushrc` | `route.resolve_path(&target.path)` | same ✔ |
| `write_codex` | `route.resolve_path(&target.path)` | same ✔ |
| `write_claude` | `route.resolve_path(&target.path)` | same ✔ (but see finding 6 for the MCP half) |
| `write_antigravity` | `route.resolve_path(&target.path)` | same ✔ |
| `write_deepai` | `route.resolve_path(&target.path)` | same ✔ |
| `write_zed` | `route(cfg, "zed")` — enabled gate + divergence warning only | `cfg.zed_settings_path` ✘ |
| `write_goose` | `route(cfg, "goose")` — enabled gate + divergence warning only | `target.dir` ✘ |
| `write_hermes` / `write_hermes_bridge` | `path = route.resolve_path(&target.path)` — `client_installed` gate only | `target.path` ✘ |

**Effect.** For those three, `PathSource::Inventory`, `writer_gaps` and the divergence
warnings describe a write that did not happen. A relocation recorded in the inventory is
reported and not honoured. Today the damage is limited because `cfg.zed_settings_path`,
`Clients.goose.dir` and `Clients.hermes.path` are themselves filled from `defaults_for`,
which calls the same `paths.rs` resolvers — but that is coincidence, not design, and it is
precisely why findings 1 and 2 survive: the Zed writer's path and the inventory's Zed path
are two independent resolutions of one file, and they only agree by accident of which
resolver each happens to call.

---

## Verified clean (checked against the corpus, no defect found)

- **`paths::codex_path`** — `CODEX_HOME` treated as a directory with `config.toml`
  appended, else `~/.codex/config.toml`. Matches `codex-cli/behaviours.md`: *"`CODEX_HOME`
  | `~/.codex` when unset. When set, the value **must exist and must be a directory**"*
  and the layer-stack row naming `${CODEX_HOME}/config.toml` as the user layer. The SEED
  row's three columns match the README's Identity table.
- **`paths::claude_path`** — honours `CLAUDE_CONFIG_DIR` before falling back to home,
  exactly as the behaviours row's effect column demands. (The MCP half is finding 6.)
- **`paths::crush_rc_path`** — `CRUSH_GLOBAL_CONFIG` treated as a directory, `crushrc` as
  the sibling, XDG honoured. Matches both the global-config and shell-config-sibling rows.
- **`paths::settings_path`** (omega's own) — `OMEGA_SETTINGS_FILE`, then
  `XDG_CONFIG_HOME`/`~/.config`, then `omega/settings.json`. Self-consistent and tested.
- **`descriptor::expand_path`** — refuses rather than inventing when no home is known
  (`None`, not an empty path), rejects a leading `~user`, and expands
  `%USERPROFILE%`/`%APPDATA%`/`%LOCALAPPDATA%` correctly. Its limitation is the absence of
  an environment/relocation arm (findings 4 and 5), not the expansion itself.
- **Warp** — `writers::warp` writes both `~/.warp/.mcp.json` (app) and
  `~/.warp_cli/.mcp.json` (CLI), which is what `warp/behaviours.md` requires
  (*"The CLI reads MCP servers **only** from its global config file"*). The SEED row's
  home-directory path on every platform matches the cross-platform carve-out row.
- **Wave** — SEED row ships disabled (`verdict: NONE`, empty path columns), so no write is
  attempted despite `WAVETERM_CONFIG_HOME`/`XDG_CONFIG_HOME` relocating its root.
- **Amp, Chatbox** — SEED rows match their documents, including Chatbox's Electron
  userData path on macOS (`~/Library/Application Support/xyz.chatboxapp.ce/`), which is
  the case where Application Support *is* correct.

## Coverage notes (not path defects)

- **Zed gets no MCP registration from either path.** `CLIENT_CHANNELS` marks Zed's MCP
  channel `OwnWriter { writer: "zed settings" }`, delegating to `write_zed`; but
  `write_zed`/`write_zed_settings`/`write_zed_bridge` only ever write
  `language_models.openai_compatible.<id>`. `zed/behaviours.md` names the MCP channel as
  the top-level `context_servers` map, and the SEED row's own note says writing an
  `mcpServers`-shaped blob there "is a broken connection". Neither shape is written, so
  the delegation hands the channel to a writer that does not implement it.
- **`GOOSE_ADDITIONAL_CONFIG_FILES` and `/etc/goose/config.yaml`** are upstream of the
  user file in goose's chain and take *lower* precedence, so they are not write targets —
  but they are also unreported. A machine-level goose config that loses to the user file
  is invisible to every writer and to `writer_gaps`.
- **`clients::CLIENT_CHANNELS`' claude-code `why` string** is stale (finding 6).
