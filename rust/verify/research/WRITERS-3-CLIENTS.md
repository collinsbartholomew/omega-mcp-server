# WRITERS-3-CLIENTS — writer path + backup logic, cross-checked against the client

**Client audited: crush** (one of claude-code / codex / crush). Read-only audit; no builds or tests run.

**Authority:** `rust/docs/software/crush/` (README.md identity table, behaviours.md, messages.md),
plus the vendored client source the docs cite — `.oss-src/crush/` (charmbracelet/crush checkout on disk).
Writer side: `rust/crates/omega-agent-studio/src/clients.rs` (`write_crushrc`, `write_crushrc_bridge`,
`install_crushrc_managed_file`, `backup_and_write`), `rust/crates/omega-agent-studio/src/files.rs`
(`atomic_write`), `rust/crates/omega-settings/src/paths.rs` (`crush_rc_path`),
`rust/crates/omega-settings/src/defaults.rs` (crush target + inventory seed).

## What the writer writes (baseline)

- Default target path: `crush_rc_path(home)` — `CRUSH_GLOBAL_CONFIG` returned verbatim, else
  `~/.config/crush/crushrc` (Windows: `%USERPROFILE%\.config\crush\crushrc`);
  wired as the target default at `omega-settings/src/defaults.rs:1441`. Default rotation is
  `"bridge"` (`defaults.rs:1446`), so the bridge writer is the normal path.
- `crushrc`: a bash shebang header (when new) + a managed block whose only content is
  `source '<dir>/omega-models.sh'` (`clients.rs:1356-1359`).
- `omega-models.sh` (beside the crushrc): bridge mode emits optional `mcp add omega …` plus per-family
  `provider add … --base-url http://host:port/v1 --api-key <token> --discover-models false` and per-model
  `model add <family>/<id> …` (`clients.rs:1545-1588`); direct mode emits a bash credential-scraping
  loop, `option request-timeout N`, and `provider add … --api-key "$KEY_VAR"` plus `source` of
  `<config_dir>/<provider>-models.rc` (`clients.rs:1401-1498`).
- The inventory pipeline does **not** double-write crush: the crush channel is
  `McpChannel/ProviderChannel::OwnWriter` (`clients.rs:1924-1935`), so `writers/crush.rs`
  (the `crush.json` `mcp`-map writer) never runs for it in the normal flow.

## Finding 1 — `CRUSH_GLOBAL_CONFIG` is treated as a file; crush documents and implements it as a directory
*(config location wrong on any platform; the atomic-write path can break an install that already works)*

Writer — `rust/crates/omega-settings/src/paths.rs:150-156`:

```rust
if let Ok(override_dir) = env::var("CRUSH_GLOBAL_CONFIG")
    && !override_dir.is_empty()
{
    // The override points at a config file the operator chose.
    return override_dir;
}
```

The comment asserts file semantics. The client says otherwise:

- `rust/docs/software/crush/behaviours.md:15` — "`CRUSH_GLOBAL_CONFIG` (which sets the *directory*;
  the JSON sibling name is still `crush.json`)".
- Vendored source `.oss-src/crush/internal/config/load.go:1630-1635` —
  `GlobalConfig()` returns `filepath.Join(crushGlobal, "crush.json")`; `load.go:1640-1643` —
  `shellConfigSibling` puts `crushrc` in that same directory.
- `rust/verify/research/WRITABLE-SURFACE.md:41` agrees ("`CRUSH_GLOBAL_CONFIG` sets the directory").

So omega writes the shell-script crushrc **to the path the operator chose for a directory**:

- Override already exists as a directory (the working-install case): `atomic_write`
  (`rust/crates/omega-agent-studio/src/files.rs:331-366`, temp file + `rename`) fails renaming a file
  onto a directory on every platform → every sync errors and omega's providers never reach crush.
  Loud failure, no corruption — but the relocation feature is permanently broken for that operator.
- Override does not exist yet: `backup_and_write` (`clients.rs:290-331`) → `atomic_write` **creates a
  regular file at the chosen directory path**. crush then resolves `<file>/crush/crush.json` and
  `<file>/crush/crushrc` → `ENOTDIR`, which is *not* `os.IsNotExist`; per `behaviours.md`
  ("Missing files are skipped … an unreadable one is fatal (`failed to open config file %s`)";
  vendored `load.go:1362-1367`) crush aborts with exit 1 at startup. omega's own write bricks the
  client, and the file it leaves at that path is never read by crush (wrong name, wrong place).

Fix direction: return `join(&[override_dir, "crushrc"])` and correct the comment.

## Finding 2 — `XDG_CONFIG_HOME` is ignored: the writer targets `~/.config/crush/crushrc`, crush reads `$XDG_CONFIG_HOME/crush/crushrc`
*(config location wrong on any platform; reported as success while the client never reads it)*

Writer — `rust/crates/omega-settings/src/paths.rs:157-163`: the non-Windows branch is
`join(&[home, ".config", "crush", "crushrc"])` with no XDG lookup anywhere in `crush_rc_path`.
The inventory seed repeats the hardcoded default (`omega-settings/src/defaults.rs:1547-1549`), and
`writers/crush.rs:136-141` asserts the same XDG-unaware path in its test.

Client:

- `rust/docs/software/crush/behaviours.md:15` — global config is
  `$XDG_CONFIG_HOME/crush/crush.json` **or** `~/.config/crush/crush.json`; `behaviours.md:17` —
  the `crushrc` sibling is looked for *next to* that JSON path, i.e. in the same XDG-resolved directory.
- Vendored source `.oss-src/crush/internal/home/home.go:49-52` —
  `Config() = cmp.Or(os.Getenv("XDG_CONFIG_HOME"), filepath.Join(Dir(), ".config"))`, consumed by
  `GlobalConfig()`/`shellConfigSibling` (`load.go:1630-1643`).

Consequences whenever `XDG_CONFIG_HOME` is set (standard XDG practice; systemd user units often set it):

- crush reads `$XDG_CONFIG_HOME/crush/crushrc`; omega writes `~/.config/crush/crushrc`. The managed
  block is never loaded, yet every sync logs `client config written` (`clients.rs:326-329`) — a false
  success report with no error anywhere.
- omega splits its own artifacts across two config bases: the direct-mode writer sources per-provider
  model lists from `cfg.config_dir` (= `auto_services.config_dir`, which *is* XDG-aware:
  `omega-settings/src/defaults.rs:58-71` → `omega-agent-studio/src/config.rs:988`; used at
  `clients.rs:1482-1485`), so `*-models.rc` files land in `$XDG_CONFIG_HOME/crush/` while
  `crushrc` + `omega-models.sh` land in `~/.config/crush/`. Note the asymmetry: omega honors
  `XDG_CONFIG_HOME` for its own settings file (`paths.rs:287-302 settings_path`) but not for the
  crush target.

Fix direction: mirror crush's resolution — `first_non_empty(XDG_CONFIG_HOME, <home>/.config)/crush/crushrc`
— in `crush_rc_path`, the seed rows, and the `writers/crush.rs` test expectation. (The Windows branch
matches the README identity table and crush's `home.Config()` there; it has the same XDG blind spot,
which matters less in practice.)

## Finding 3 — the emitted block carries values crush does not accept or honor the way the writer assumes
*(structure the client silently rejects; added unconditionally on the default bridge path)*

**(a) `--reasoning-effort max` — outside crush's documented set, no load-time validator, silently dropped.**
`crush_bridge_model_line` (`rust/crates/omega-agent-studio/src/clients.rs:1273-1277`):
thinking models get `--thinking always` (valid), reasoning models get `--reasoning-effort max`.
Crush's documented set is `low|medium|high`:
vendored `.oss-src/crush/internal/shellconfig/model.go:92` usage
`[--reasoning-effort low|medium|high]` and `internal/config/config.go:80` jsonschema
`enum=low,enum=medium,enum=high`. The flag has **no validator** (`model.go:82`), so `max` is stored
verbatim as `reasoning.default_effort_level` — no error at load, which is worse:
`internal/agent/coordinator.go:630-633` applies the effort only when
`slices.Contains(levels, effort)`, and omega never declares `--reasoning-level` (effort tiers) for
these models, so `max` is filtered out and the intent ("run this model at maximal reasoning") never
reaches the model. The runtime path (`config.go:1292-1307 ValidateReasoningEffort`, used at
`internal/app/app.go:586` / `internal/cmd/run.go:710`) rejects any effort not in the model's declared
levels. Net: every reasoning model omega registers loses its effort silently.

**(b) `option request-timeout`: an operator-set `0` is silently rewritten to `1500`.**
`clients.rs:1445-1450` converts the configured duration to seconds and does
`if timeout <= 0 { timeout = 1500 }`, then emits the line unconditionally. `behaviours.md:27`
documents `options.request_timeout` as "Seconds; default 120 … **0 disables it**". An operator who
sets `request_timeout = 0` to disable the bound (per the client's docs) gets 1500 s forced on every
sync. (Negative values are "documented as invalid" per the same row — mapping those to a fallback is
defensible; `0` is not.)

### Secondary observations (same writers, not counted above)

- **Bare MCP command name.** The bridge writer registers
  `mcp add omega --command 'omega-auto-services' --args bridge --args mcp` with the hardcoded bare
  name `TOKEN_COMMAND_SELF` (`clients.rs:40`, emitted at `clients.rs:1549-1554` whenever
  `mcp_enabled` on the default bridge rotation). Every sibling writer resolves the real executable
  first — `omega_server` (`clients.rs:2671-2677`) and the antigravity writer (`clients.rs:3705-3707`)
  use `std::env::current_exe()` with the bare name only as fallback — and `writers/crush.rs`'s own
  test uses an absolute path (`writers/crush.rs:164`). If the daemon binary is not on the user's PATH
  (the systemd-service install case; see the empty-environment comment at `clients.rs:2463-2475`),
  crush's config loads but the `omega` MCP server fails to start on every client.
- **`provider add --type completions` is unverified** (`clients.rs:1478`, `clients.rs:1575`). Provider
  type is `catwalk.Type` with `default=openai` (vendored `internal/config/config.go:105`);
  `charm.land/catwalk/v3` is not vendored in `.oss-src`, so `completions` could not be checked
  against the type enum. If catwalk rejects unknown types, every omega provider misconfigures at
  request time. Vendor catwalk to close this.

## Verified sound (checked, no action)

- **The DSL is real.** crush registers the builtins the writer emits — `provider`, `model`, `mcp`,
  `lsp`, `permissions`, `hook`, `option`, `tool` (vendored `internal/shellconfig/register.go:22-29`) —
  and `crushrc` is interpreted by the embedded mvdan.cc/sh shell (`shellconfig/load.go`
  `LoadShellConfig`; `internal/shell/dispatch.go`), which executes external commands (the `grep` in
  the direct-mode scraping block works) and needs no system bash. The `#!/usr/bin/env bash` shebang
  is inert under that interpreter.
- **Flag surface matches** for `provider add` (`--name/--type/--api-key/--base-url/--discover-models`,
  `shellconfig/provider.go:56-64`), `model add` (`--name/--context-window/--default-max-tokens/
  --max-attachments/--supports-images`; `--thinking always` passes its validator, `model.go:69-75`),
  and `option request-timeout` (`options.go:277`). `mcp add` **without** `--type` is accepted —
  it defaults to `stdio` (`shellconfig/mcp.go:74-77`), matching `MCPConfig`'s default.
- **Backup/atomic-write machinery is sound on its own terms**: `atomic_write` is temp-file + chmod +
  write + fsync + rename + directory fsync, unlinks on failure, retries temp-name collisions
  (`files.rs:321-366`); `backup_and_write` keeps a one-generation `.bak` before overwriting and skips
  no-op syncs (`clients.rs:290-331`). The backup names (`crushrc.bak`, `omega-models.sh.bak`) match
  none of crush's config names (`.crushrc`/`crushrc`/`.crush.json`/`crush.json`, `behaviours.md:18`),
  so backups can never be loaded as config. The sole corruption vector on this path is Finding 1's
  write *location*.
- **Unreadable-file guard is correct**: `install_crushrc_managed_file` refuses to rewrite when the
  crushrc read fails with anything other than `NotFound` (`clients.rs:1340-1349`) — the
  read-failure-destroys-the-file hazard is closed.
- **Precedence handled**: the writer never touches `crush.json`; where both exist crushrc wins and
  overlap only warns `conflicting_keys` (`behaviours.md:20`; vendored `load.go:1413-1433`), and no
  second writer produces that overlap for crush (OwnWriter channel).
- The 1500 s default timeout value itself is omega policy (crush's default is 120 s,
  `behaviours.md:27`); only the `0`-rewriting behavior above is a mismatch.
