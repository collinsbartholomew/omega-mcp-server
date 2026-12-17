# WRITABLE-SURFACE.md — the writers' contract

**Status:** research only. No source file edited, no cargo run.
**Date:** 2026-12-16 · **Model:** stepfun-ai/step-5-preview.

**Operator's requirement (verbatim):** "the tool must be able to write a fresh config, append to an existing config without conflict, and make any kind of settings to the software so long as the software has that setting available even plugins and mcps and also configuring custom/local plugins/mcps/models/etc."

**Scope:** the 42 folders in `rust/docs/software/` — the 41 inventoried clients plus `crush/` (the host runtime). All 42 covered.

## The counts that decide the work

- **195 writable-surface rows** across the 42 clients: **150 are W/W\*** (the tool may write them, W\* being hazard-flagged), **45 are O** (operator action — GUI, DB, encrypted, env-only, CLI-only, account), the rest R (read-only/state).
- **Only 5 of the 42 have existing writers** (crush, zed, codex, claude, goose — `clients.rs:1543-1590`). **37 need writers.**
- **47 merge hazards** across the clients: 20 clients rewrite their own config on launch, a strict-JSON comment rule affects 24, and 24 same-name/precedence conflicts exist.
- **22 clients cannot take a custom provider or model entry** through any file the tool can write; **10 cannot take a custom MCP entry at all.**
- The smallest proving slice: the JSON `mcpServers` renderer over Claude, Cline, Cursor, Windsurf and Continue — five FILE clients, one entry shape.

## The write discipline that applies to every row

From `PLUGIN-MCP-SURFACE.md`'s recommended path and `SOFTWARE-BEHAVIOUR-MATRIX.md` §0:

1. **Merge, never replace.** The tool owns a delimited block or a named section; everything else the operator or another tool wrote survives byte-for-byte.
2. **Back up before write.** `clients.rs`'s `backup_and_write` leaves `<path>.bak` beside the file.
3. **Refuse a malformed section.** The antigravity guard (`clients.rs:2035-2080`, error at `:2030-2031`) is the pattern: a non-object `mcpServers` is refused by name, not overwritten.
4. **Never consume the only copy of the evidence.** A file that does not parse is refused, not repaired by replacing it. goose and Void are the counter-examples: both destroy the evidence and continue.
5. **Set the client's own disable flag instead of deleting.** `disabled`, `enabled`, tabnine's enablement file, librechat's tombstone API. Never imitate copilot-cli's auto-removal of stale entries.
6. **Secrets by env-var reference or header, never inline** where the client refuses inline (Codex `mcp_edit.rs:39-56`).
7. **Default to the user-global file.** Project files need folder trust everywhere: gemini-cli, zed, copilot-cli, junie, kiro, claude-code, kilo, trae, tabnine.

## Citation shorthand

`beh:<slug>:<line>` → `rust/docs/software/<slug>/behaviours.md` · `PMS §n` → `PLUGIN-MCP-SURFACE.md` · `SBM §n` → `SOFTWARE-BEHAVIOUR-MATRIX.md` · `SRS` → `SOFTWARE-REPAIR-SURFACE.md` · `fix:<slug>` → `rust/configs/fixtures/<slug>/` · `src:` → a `repos-src/` vendored checkout · `inv` → `rust/configs/software.40.md` · `cw:` → `rust/crates/omega-autosvc/src/clients.rs`.

Legend for the write column: **W** = the tool may write it · **W\*** = writable but hazard-flagged (see Section C) · **O** = operator action required · **R** = read-only/diagnose · **D** = not established, do not guess.
---

## SECTION A — the writable surface

### The five clients that already have a writer

**crush — FILE (`cw:1318`).** Global `~/.config/crush/crush.json` + a `crushrc` sibling (`CRUSH_GLOBAL_CONFIG` sets the directory); system `/etc/crush/crush.json` lowest; project files walked to git root in order `.crushrc` > `crushrc` > `.crush.json` > `crush.json`; workspace data config `<data-dir>/crush.json` loads LAST and wins. In one directory **crushrc beats crush.json**, and the overlap warns `conflicting_keys` (`beh:crush:15-22`). Invalid JSON anywhere is **fatal, exit 1**, file named; unknown fields are silently dropped (plain `encoding/json`). `crushrc` is executed code — `$(...)` expands — a documented security caveat.

| Category | Key path | Format | Write |
|---|---|---|---|
| providers | `providers.<id>` = {id, name, type, base_url, api_key, disable, discover_models, models[]} | JSON map | **W** |
| models | `providers.<id>.models[]` = {id, name, pricing{input,output}, context_window, default_max_tokens, reasoning{thinking}, capabilities{vision,audio}} | list | **W** |
| MCP | `mcp.<name>` = {command, args[], env{}, type∈stdio\|sse\|http, url, disabled, disabled_tools[], enabled_tools[], timeout} | JSON map | **W** |
| options | `options.{request_timeout, max_background_jobs, auto_summarize_threshold, server_detach_grace, prompts[]}` | scalars/list | **W** |
| env | top-level `env{}`, applied before providers | map | **W** |
| saved selection / auth | `crush.db`, keyring | SQLite/keychain | **R** |

**claude-code — FILE (`cw:2336`).** Highest→lowest: managed (remote → MDM/OS policy → `managed-settings.d/*.json`) > CLI `--settings` > project local `.claude/settings.local.json` > shared project `.claude/settings.json` > user `~/.claude/settings.json`. **Strict JSON — `//` comments and trailing commas are syntax errors** (`beh:claude-code:62`). Lists merge across scopes EXCEPT four ordered keys (`fallbackModel`, `modelPicker`, `availableModels`, `modelSettings`) which take the whole value from the highest file. Unparseable `~/.claude.json` is quarantined to `~/.claude/backups/.claude.json.corrupted.<timestamp>` and those accumulate with no pruning.

| Category | Key path | Write |
|---|---|---|
| permissions | `permissions.{allow[],deny[],ask[]}` + the bypass/blocking scalars | **W** |
| hooks | `hooks` (event→handler maps) | **W** |
| env block | `env{}` — project/local **cannot** set `CLAUDE_CONFIG_DIR` or OTel vars | **W\*** |
| model chain | `model`, `fallbackModel[]`, `modelPicker[]`, `availableModels[]`, `modelSettings`, `effortLevel` | **W** |
| apiKeyHelper | `apiKeyHelper` (shell command, cached 5 min, sent as both X-Api-Key and Bearer) | **W** |
| retention | `cleanupPeriodDays` (default 30) | **W** |
| plugins | `enabledPlugins`, `extraKnownMarketplaces` (user/project); managed = **O** | **W** |
| MCP (project) | `.mcp.json` → `mcpServers.<name>` | **W** |
| MCP (user/local) | `~/.claude.json` `mcpServers`, lock-serialised | **W\*** |
| managed policy | `managed-settings.json`, `allowedMcpServers`, `sandbox` | **O** |
| providers/models | **no file channel** — Anthropic-only via env + `apiKeyHelper` | **O** |

**codex-cli — FILE + CLI (`cw:2217`).** `$CODEX_HOME/config.toml` (default `~/.codex`; must exist and be a directory or hard startup failure). Layer stack: package defaults → admin → `/etc/codex/config.toml` → cloud → user → profile → cwd → tree → repo `.codex/config.toml` → `-c` flags. **Project/repo layers are disabled when untrusted**, and `PROJECT_LOCAL_CONFIG_DENYLIST` refuses `openai_base_url`, `chatgpt_base_url`, `model_provider`, `model_providers`, `notify`, `profile`, `otel` and the `experimental_realtime_*_base_url` keys from project config (`beh:codex-cli:20-21`). Unknown keys are silently dropped unless `--strict-config`. **No backup/restore — any rewrite is from nothing.**

| Category | Key path | Write |
|---|---|---|
| model selection | `model`, `model_provider`, `model_reasoning_effort` | **W** (user layer only) |
| providers | `[model_providers.<id>]` = {name, base_url, wire_api, model_catalog_url, env_key, http_headers, request_max_retries, stream_max_retries, …} | **W** |
| MCP | `[mcp_servers.<name>]` stdio {command, args[], env{}} \| url {url, headers{}, bearer_token_env_var}; **inline `bearer_token` refused** | **W** |
| profiles | `profile`, `[profiles.<name>]` | **W** |
| features | `[features.*]` (validated key names) | **W** |
| tui / notify / otel | `[tui]`, `notify`, `otel` | **W** (user layer) |
| trust | project trust levels, patched into the **user** config | **W\*** |
| credentials | `cli_auth_credentials_store`; `.credentials.json` | **W** key / **R** file |

**zed — FILE (`cw:1642`).** `~/.config/zed/settings.json` on macOS **and** Linux — not `~/Library/Application Support/Zed`, which is data only (`crates/paths/src/paths.rs:64-65,122-142`); `%APPDATA%\Zed\settings.json` on Windows. `global_settings.json` merges ABOVE user. Objects merge key-by-key, **lists replace**. Project settings gated by `session.trust_all_worktrees` (default false). Parse failure keeps the previous good content in the store — **the file on disk is not what is in effect**. `settings_backup.json` is one generation, overwritten per write; never read as current. JSON with `//` comments is allowed. Unknown keys ignored.

| Category | Key path | Write |
|---|---|---|
| MCP | `context_servers.<id>` — **the one client whose top-level key is not `mcpServers`** | **W** |
| providers/models | `language_models.<family>.<id>` = {api_url, api_key?, available_models[], custom_headers}; reserved headers ignored with a warning | **W** |
| agent profiles | `agent.profiles.<name>.{enable_all_context_servers, context_servers.<id>.tools}` | **W** |
| trust | `session.trust_all_worktrees` (default false) | **W** |
| keybindings | keymap file + `keymap_backup.json` | **W** (separate file) |
| API keys | system keychain, never settings.json | **R/O** — "a written settings.json must never contain a key" |

**goose — FILE (`cw:3070`).** Chain: `/etc/goose/config.yaml` → each `GOOSE_ADDITIONAL_CONFIG_FILES` entry → `<config_dir>/config.yaml`. "Later entries take precedence … **the last entry is where changes will be written**". `GOOSE_PATH_ROOT` relocates the whole tree (absolute only). XDG is NOT used. Env beats file on exact UPPERCASE key match.

| Category | Key path | Write |
|---|---|---|
| active provider | `active_provider: <id>`, `providers.<id>.{enabled, configured, model}` — **goose refuses to start a session without an active provider** | **W** |
| MCP extensions | `extensions.<name>` = {type∈builtin\|platform\|stdio\|streamable_http (**SSE not supported**), cmd + args[] + env_keys[] + envs{} \| uri + headers{}, enabled, timeout, available_tools} | **W** |
| custom providers | `<config_dir>/custom_providers/<id>.json` = {name, engine, api_key_env (**an env var NAME — no literal-key field exists**), base_url, models[], headers, auth{command, timeout_seconds}} | **W** |
| secrets | `~/.config/goose/secrets.yaml`, only when `GOOSE_DISABLE_KEYRING` | **W\*** |

**goose's write path is the hazard the tool must not imitate:** `load_write_config` returns an empty mapping when the user file is missing or unparseable, so a read-modify-write proceeds from empty and **silently overwrites** (`SBM §0.3`: "never follow the client's empty-mapping write path — snapshot and stop").

---

### The smallest proving slice — five FILE clients sharing one `mcpServers` shape

These five are the recommended first slice (`PLUGIN-MCP-SURFACE.md`'s recommended path, step 4): one renderer, five clients, one entry (`omega` = `<self exe> bridge mcp`).

| Client | File | Key | Notes |
|---|---|---|---|
| claude-code | `~/.claude.json` | `mcpServers` | lock-serialised; the client rewrites it |
| cline | `~/.cline/cline_mcp_settings.json` | `mcpServers` | `type∈stdio\|sse\|streamableHttp`; timeout default 60 s, min 1, max 3600; created via `fs.link` tolerating EEXIST |
| cursor | `~/.cursor/mcp.json` (+ project `.cursor/mcp.json`) | `mcpServers` | static OAuth `{CLIENT_ID, CLIENT_SECRET, scopes[]}`; interpolation `${env:NAME}`, `${userHome}`, `${workspaceFolder}` |
| windsurf | `~/.codeium/<channel>/mcp_config.json` | `mcpServers` | **channel-dependent home** — stable `windsurf/`, next `windsurf-next/`, insiders `windsurf-insiders/`; "a writer must not hardcode" |
| continue | `~/.continue/mcpServers/<name>.json` | one file per server, or `{mcpServers:{…}}` | `loadJsonMcpConfigs.ts:25-120` |

The remaining 20 FILE clients need the same renderer with a per-client key: Zed `context_servers`, amp `amp.mcpServers`, Sourcegraph Cody `cody.mcpServers`, crush `mcp` (+`type:"stdio"` required by its MCPConfig), kilo `mcp` with a local/remote union where `command` carries command+args in one array, codex `[mcp_servers.<name>]` TOML, goose `extensions:` YAML sequence, Continue's per-server file, chatbox `settings.mcp.servers[]`.

### The clients whose MCP surface is established but shape-unverified

`sourcegraph-cody` (`cody.mcpServers` exists, default `{}`, per-server shape not in the docs read) · `qwen-code` (gemini-lineage shape inherited, the fork's 704-line schema not fully read) · `tabnine` IDE agent (project-vs-home precedence undocumented) · `chatbox` (`settings.mcp.servers[]` element schema not pinned field-by-field) · `open-webui` (`TOOL_SERVER_CONNECTIONS` / `MACHINE_CONNECTIONS` not verified as the MCP channel).

These ship **status, not a writer** until a source establishes the surface. Writing into a shape you have not read is how a tool breaks a client.

### The clients with no MCP surface at all — established absence, not unverified

`aider` (`PMS §11`, inspected `args.py` and `sample.aider.conf.yml`) · `codeium` (`PMS §28`, full plugin tree inspected — "the plugin sends the API key and lets the service choose the model") · `llm-vscode` (`PMS §33`, "no MCP surface exists in either repository") · `wave` (`PMS §30`, no MCP in the cited Go sources) · `chatgpt-desktop` (`PMS §34`, "no mcp.json path, no settings page for MCP servers is published").

For these the tool reports the absence with its citation. A bare failure is a defect.

### The clients whose surface is GUI-held or encrypted — operator action, never a write

| Client | Where it lives | The exact action |
|---|---|---|
| void | encrypted VS Code Application-storage blob `void.settingsServiceStorageII` / `mcpUserStateOfName` | Settings → MCP; "a plain-text writer will not work" |
| jetbrains-ai | IDE-held; no on-disk path published | Settings \| Tools \| AI Assistant \| Model Context Protocol (MCP); "Import from Claude" exists |
| msty | app-held store | Toolbox → Tools → Add New Tool → STDIO/JSON → Test tool → Save |
| trae (global) | app-held; internal `mcp.json` format undocumented | Settings > MCP → Raw Config (JSON) |
| copilot-chat | no user-server registration key among its 177 settings | the host editor's MCP infrastructure |

The tool's contribution for these is producing the **exact entry to paste**, and naming the dialog. It never writes to the store.

---

## SECTION B — the clients that cannot take a custom entry

This is the operator's explicit requirement, and 22 clients cannot meet it through any file the tool can write. Each needs a different mechanism or an operator action, and each is a finding rather than a gap to paper over.

**B1 — custom provider / model / local model entries impossible:**

| Client | Why | Replacement |
|---|---|---|
| claude-code | Anthropic-only; no provider key in settings | `ANTHROPIC_BASE_URL`/`ANTHROPIC_AUTH_TOKEN` env + `apiKeyHelper` |
| gemini-cli | no base-URL channel at all | env + OS keychain; report the gap |
| amazon-q | "nothing in the product accepts a provider API key, a model catalogue entry, or a third-party base URL" | none — product gap |
| kiro | "no `base_url`, no provider API key, and no custom-model entry anywhere" | MCP-as-tool-source only |
| amp | no settings key and no env var for a provider key; Custom URL is account-side | account API / GUI / `amp config model-providers` |
| windsurf | account-gated; no local provider config file | account |
| copilot-chat | plan-gated; no provider config | host editor |
| chatgpt-desktop | "the account is the configuration" | account sign-in |
| codeium | "no model/provider selection surface in the Codeium plugin" | none — product gap |
| jetbrains-ai | custom providers exist but only through IDE forms | drive/report the dialogs |
| cursor | BYOK is GUI Settings > Models; chat models only | GUI; TUI `config.toml` for a base URL |
| msty | no provider config file; app-held + GUI wizard | report the dialog |
| void | encrypted blob; "a plain-text writer will not work" | GUI only; never attempt |
| cherry-studio | providers in **SQLite**, written rows start disabled, delete cascades | DB/GUI; `boot-config.json` for bootstrap only |
| tabnine | providers are server-side; per-user keys stored on the Tabnine server | admin console |
| open-webui | "no file-based provider list" | env `OPENAI_API_BASE_URLS`/`OPENAI_API_KEYS` |
| anythingllm | "no file-based provider list" | env `GENERIC_OPEN_AI_*` |
| openhands | env-only, strict `extra="forbid"` | env `LLM_BASE_URL`/`LLM_API_KEY` |
| aider | YAML may carry **only** `openai-api-key`/`anthropic-api-key` | env/`.env`; no MCP at all |
| qwen-code | custom endpoint only via env | env |
| codex-cli | custom providers yes, but no model-metadata list and no provider enabled-flag | file writer, user layer only — capability gap documented |
| pearai | everything unverified (stub) | do not write until the path is verified |

**B2 — custom MCP / plugin entries impossible:** void, jetbrains-ai, msty, copilot-chat, aider, codeium, llm-vscode, wave, chatgpt-desktop, and trae's global channel.

**Genuinely UNKNOWN (not "cannot")** — the MCP surface is unrecorded, and the writers must ship status rather than a writer: openhands, pearai, copilot-chat (user servers), avante.nvim, codecompanion.nvim, open-webui, anythingllm, cherry-studio.

---

## SECTION C — the merge hazards

**47 distinct hazards.** They are the reason "append to an existing config without conflict" is not a one-line merge.

### C1 — the 20 clients that rewrite their own config on launch or run

A tool write can be clobbered, or the client's rewrite can surprise the tool. The worst of these:

| Client | The rewrite |
|---|---|
| **goose** | `run_migrations`/`run_read_migrations` run on load **and on write**, upgrading key shapes in place; and `load_write_config`'s empty-mapping write path can **silently overwrite** a corrupt user config |
| **kilo-code** | `$schema` auto-injection **inserts and rewrites the file** on first load; one-time bash-permission migration writes `bash:"allow"`; legacy TOML imported once and unlinked |
| **cline** | StateManager persists on a **500 ms debounce** — a whole-store rewrite, up to 500 ms lost on a hard kill |
| **copilot-cli** | `permissions-config.json` stale entries are **auto-removed by later writes** — lossy by design, and the tool must not imitate it |
| **qwen-code** | corrupt workspace settings **rewritten to `{}`** (evidence kept in `.corrupted`) |
| **chatbox** | corrupt `config.json` → newest valid backup **copied over** the broken file; migrations end in a strict Zod throw |
| **zed** | `settings_backup.json`/`keymap_backup.json` overwritten per write — one generation |
| **claude-code** | `~/.claude.json` lock-serialised; unparseable file quarantined, backups accumulate with no pruning |
| **continue** | empty `config.yaml` **rewritten from defaults**; migration markers written BEFORE the callback, so a failed migration never reruns |
| **crush** | workspace `.crush/crush.json` is machine-written and **outranks the user config**; auto-reload re-reads after any write |

The rest: copilot-cli's hourly managed re-fetch, amazon-q's legacy profile migration, droid's `config.json` copied into `settings.json` on start, copilot-chat's `oldKey` migrations clearing the old key, codecompanion's migrations nil-ing the old key, roo-code's init-time migrations, jan's 500 ms debounced whole-file rewrite, wave's part-dir name-ordering, cherry-studio's v1→v2 migrator, warp's CLI hot-reload, open-webui's renamed-key fallbacks.

### C2 — the format rule

**Never emit a comment into a strict-JSON file.** claude-code settings ("a `//` comment or a trailing comma is a syntax error"), cline, roo, cursor, windsurf, copilot-cli, amazon-q, junie, kiro, chatbox, wave, tabnine are all strict JSON. Comments are preservable ONLY in JSONC (zed settings, kilo `kilo.jsonc`, amp `.jsonc`), YAML, TOML and Lua. And of those, the clients in C1 that rewrite the file themselves will drop any comment a writer preserved.

### C3 — the 24 precedence conflicts that defeat a naive merge

The ones that change what a writer must do:

| Client | Rule | What the writer must know |
|---|---|---|
| **kiro** | same-name MCP entries **override completely** (Agent > Workspace > Global); a lower-scope `disabled:true` **suppresses** the same name from a higher scope | writing "disable" in the user file is defeated by any project entry with the same name |
| **crush** | in one directory **crushrc wins over crush.json**; project `.crushrc` outranks everything the tool writes globally | the tool's crushrc writer must not assume the JSON sibling wins |
| **claude-code** | lists merge EXCEPT `fallbackModel`/`modelPicker`/`availableModels`/`modelSettings`, which take the whole value from the highest file | appending to an ordered list in a lower file is silently discarded |
| **kilo-code** | MCP entries merge by name with URL-retarget rules; `null` is a **delete sentinel that propagates to every layered file** | a delete the tool writes in one file is enforced across all — and vice versa |
| **codex-cli** | project layer **denylisted** for provider/endpoint keys; untrusted project layers disabled | a provider write into a repo `.codex/` is refused by design |
| **zed** | objects merge key-by-key, **lists replace** | a list-valued write replaces rather than appends across layers |
| **droid** | hard controls highest-wins (Org authoritative) vs session defaults most-local-wins; arrays union; **named arrays locked entries**, **objects locked keys** | the tool must add, never edit, org-locked names |
| **continue** | arrays merge **by identity** (`models` by `title`, commands by `name`) — duplicate titles collapse | the tool must not emit duplicate titles |
| **wave** | part-dir files merged **descending by name** (smallest name wins); `null` deletes; `ai:*:true` replaces the AI block | file naming decides precedence |
| **goose** | later chain entries win; **writes land in the last (user) entry**; env beats file on exact uppercase key | an exported env silently wins over any file write |
| **librechat** | admin config profiles merge over the file; tombstones hide per principal (stdio never hideable) | a file write can be hidden by an admin overlay |
| **copilot-cli** | `--additional-mcp-config` > plugin > workspace > user; marketplace collision first-party > managed > user, and managed **replaces** the user entry | plugin-provided servers outrank the user file |

The rest: tabnine's shallow merge, amazon-q's per-agent shadowing, amp's six user-or-managed-only keys, junie's two-file split with no cross-channel precedence, gemini-cli/qwen-code's trust-gated workspace layer, trae's first-loaded-wins shadowing, aider's later-file-wins, warp's independent app/CLI trees, copilot-cli's repo union keys, kiro's global-only `cli.json`.

---

## SECTION D — what is genuinely unknown

Listed rather than guessed. A writer that acts on a guess here breaks a client.

1. **pearai — everything.** `beh:pearai:1-11` is a stub; the schema is verified (`models[]` with apiKey/apiBase/contextLength/capabilities/engine) but the on-disk path is not. Ship `unresearched: true, artifacts: []`.
2. **trae — the global MCP store.** Its internal `mcp.json` format is undocumented; the project `.trae/mcp.json` IS writable after the Enable-Project-MCP toggle.
3. **msty — desktop paths.** App-data directory paths are not published; the OPFS layout is untraced.
4. **chatbox — storage beyond `config.json`** (sqlite/libsql + vector store) was not read.
5. **cline — `sessions.db` schema**; **copilot-cli — `session-store.db` recovery path**. Both named, not documented.
6. **sourcegraph-cody — `cody.mcpServers` entry schema** unverified; state/concurrency untraced.
7. **kilo-code — MCP timeout default discrepancy:** the schema comment says 5000 ms, the behaviours row records 30 000 ms. Recorded, not resolved.
8. **crush — `request_timeout` default 60 (jsonschema tag) vs 120 (Go constant)**, unresolved from source; and file-level `crush.db` corruption behaviour is code-complete and doc-empty.
9. **roo-code — fixture/behaviour discrepancy:** the fixture carries a `providerProfiles` block but the behaviours row says `cli-settings.json` "holds no credentials". Verify the live shape before writing profiles into the CLI file.
10. **Parse-failure behaviour undocumented** for amp, droid, windsurf, junie (project config), cursor (malformed MCP entry), chatgpt-desktop. "A guess plus a write is data loss."
11. **MCP surfaces unrecorded:** openhands, open-webui, anythingllm, cherry-studio, avante.nvim, codecompanion.nvim, copilot-chat (user servers), pearai.
12. **zed — the `theme` key** is not established in our sources; do not write it without verification.
13. **claude-code — cross-process lock on `settings.json`** is not established (only the `~/.claude.json` lock is documented).
14. **jan — the env-var name for the data folder** could not be substantiated; the PATH-RELOCATED citation was dropped.

---

## What the writers take from this

1. **A client is a settings entry, not a function.** 42 entries ship in `defaults.rs`; 5 have writers. The descriptor turns an entry into everything a writer needs — resolved per-platform path, format, MCP key, transports, trust requirement — and a client the inventory does not carry REFUSES rather than writing to a guessed path.
2. **The merge discipline is per-client, not global.** 47 hazards means "merge" is not one function: strict-JSON files get no comments, lists replace in zed but merge in claude-code except four keys, `null` deletes in kilo and wave, and org-locked names in droid are add-only.
3. **37 of 42 clients need a writer, and 22 of them cannot take a custom entry at all.** The tool's honest answer for those is the operator action with its citation — not a write into a shape it has not read.
4. **The smallest proving slice is five clients and one entry shape.** Claude, Cline, Cursor, Windsurf and Continue share `mcpServers`; one renderer serves all five, and the next twenty are per-client key variations rather than new code.
