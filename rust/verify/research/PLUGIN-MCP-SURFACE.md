# Plugin / MCP surface — research for all documented software clients

**Research date:** 2026-12-15 · **Status:** research only, no implementation, no file edited except this report.
**Operator's instruction (verbatim):** "another analysis will go for all the softwares their plugin and mcp system so that the tool and fully manage that aspect too without any issues like installing an mcp/plugin into a software from the market place or a custom setup too, but this will remain in research for now."

## Method and sources

1. Read every client's own `rust/docs/software/<NAME>/behaviours.md` first (all 42 files, 4 206 lines), as instructed.
2. Followed each behaviours doc's citations to the source it names:
   - the vendored checkouts under `repos-src/` (`claude-code`, `cline`, `continue`, `copilot-cli`, `copilot-cli-npm`, `gh-copilot`, `kilo-code`, `roo-code`) — read directly on disk;
   - `rust/configs/software.40.md`, `rust/configs/software.40-sources.md` (the inventories the folders were generated from);
   - `rust/configs/fixtures/` (the vendored schema fixtures);
   - public GitHub via Sourcegraph for clients not on disk (`charmbracelet/crush`, `openai/codex`, `google-gemini/gemini-cli`, `LibreChat-AI/LibreChat`, `janhq/jan`, `chatboxai/chatbox`, `anthropics/claude-code` feed/changelog).
3. Also read the tool's existing writer surface in Rust: `rust/crates/omega-autosvc/src/clients.rs` (`client_writers()` registry), `rust/crates/omega-settings/src/settings.rs` (per-client target types), `rust/crates/omega-autosvc/src/bridgemcp.rs` (the one MCP instance every client joins — daemon-hosted per AGENTS.md rule 59; a client-launched fallback serves its own stdio).

**Count note:** `ls rust/docs/software/` shows **42** folders, not 41. The 42nd is `crush/` — the agent runtime this very analysis runs under, which the docs index also lists. This report covers **all 42** so nothing is lost; verdict counts are given both including and excluding Crush.

**The 8 questions answered per client** (cited to a file:line or a doc URL each):

1. **MCP registration mechanism** — config file + exact path, CLI subcommand, settings key, GUI dialog, or account/server-side API; exact JSON key or command.
2. **Transport support** — stdio / sse / streamable http, which versions.
3. **Scope** — user-global, project-local, workspace, org-managed; precedence where more than one.
4. **Plugin / extension mechanism** — marketplace (named), directory of files, config entry, or nothing; public API or CLI install vs GUI-only.
5. **Custom setup** — can the operator add a custom MCP server or a custom model provider by hand, and through exactly what shape.
6. **Auth** — does an MCP server registration carry its own credential (env-var reference, inline key, OAuth), and where stored.
7. **Enable/disable** — can one server be disabled without deleting it, and how.
8. **Repair** — what the client does with a malformed registration (skip that server / fail startup / ask), cited.

**Verdict labels** (per client, one primary): `FILE`, `CLI`, `MARKETPLACE-GUI`, `API`, `UNKNOWN`, plus `NONE` for clients where the absence of an MCP surface is *established* (not merely unverified) — an honest label AGENTS.md rule 6 requires be documented rather than folded into UNKNOWN.

---
# PART 1 — PER-CLIENT SURFACES (42 clients)

## 1. Crush (the agent runtime itself; the 42nd folder, included for completeness)

1. **Registration:** the `mcp` key in `~/.config/crush/crush.json` (and its `crushrc` sibling): `MCPs map[string]MCPConfig` at `internal/config/config.go:744`, top-level field `MCP MCPs \`json:"mcp,omitempty"\`` at `config.go:1162` (verified on Sourcegraph, charmbracelet/crush). Entry shape `MCPConfig` at `config.go:232-241`: `command`, `args[]`, `env{}`, `type` (enum `stdio`|`sse`|`http`, required, default `stdio` — `config.go:223-230`), `url`, `disabled`, `disabled_tools[]`, `enabled_tools[]`, `timeout` (seconds, default 10). Shell-format channel: the `mcp add <name> --command <exe> --args …` builtin inside `crushrc` — already emitted by this tool at `rust/crates/omega-autosvc/src/clients.rs:1514-1519` (`mcp add omega --command <self> --args bridge --args mcp`, gated by `cfg.mcp_enabled`).
2. **Transports:** stdio, SSE, HTTP (`MCPStdio`/`MCPSSE`/`MCPHttp` at `config.go:227-230`).
3. **Scope:** user-global (`~/.config/crush/crush.json` + `crushrc`), project (`.crush.json`/`crush.json`/`.crushrc`/`crushrc` walked up to the git root), plus workspace data config `.crush/crush.json` (highest). Precedence: `/etc/crush/crush.json` → global `crush.json` → global `crushrc` → data JSON → plugins → project configs (crushrc > crush.json in one directory) — `rust/docs/software/crush/behaviours.md:15-22`.
4. **Plugin mechanism:** no marketplace. Config-driven extension points (`lsp`, `tools`, skills, a plugins layer in the merge chain) — `behaviours.md:19,22`.
5. **Custom setup:** yes, and the strongest in the set: `$providers`/`[providers]` + `[models]` in `crush.json`/`crushrc` with `base_url`, `api_key`, per-provider `models[]`, and `disable` — the only client with all four capabilities (a-d) per `rust/configs/software.40-sources.md:12-25`. Custom MCP server: the `mcp` map above.
6. **Auth:** per-server `env{}` (stdio) in the config file; a 401/403 on the first request triggers `Authorize` then one retry (`behaviours.md:58`, `internal/agent/tools/mcp/init.go:1458-1472`).
7. **Enable/disable:** `disabled: true` per server plus `disabled_tools`/`enabled_tools` allow/deny lists (`config.go:238-240`); three overlapping states via the `/mcp/disabled`, `/mcp/enabled`, `/mcp/config-disabled` endpoints (`behaviours.md:120`).
8. **Repair:** invalid JSON in any config file is fatal, exit 1, file named (`behaviours.md:35`); unknown fields are silently dropped (plain `encoding/json`, `behaviours.md:36`); a failing MCP server does not stop startup (per-server lifecycle).
**Verdict: FILE** (and already partly implemented in `omega-autosvc` clients.rs).

## 2. Claude Code

1. **Registration:** CLI + files. `claude mcp add <name> <command…>` / `--transport http <url>` / `--transport sse <url>`; `claude mcp add-json <name>` reads the server JSON from stdin (tokens stay off the command line); `claude mcp add-from-claude-desktop`; `claude mcp add --web` registers a remote server as a claude.ai connector (all in the changelog at `repos-src/claude-code/feed.xml`, entries v2.1.335 / v2.1.327). Files: `.mcp.json` at the project root (project scope, `mcpServers` map — `examples/settings/README-hipaa.md:20`, `managed-mcp-hipaa.json` shows the org shape), `~/.claude.json` (user scope, and local-scope servers; the file carries a lock so concurrent add/remove is serialized — `behaviours.md:138`), and `managed-mcp.json` deployed beside managed settings for orgs (`repos-src/claude-code/examples/settings/managed-mcp-hipaa.json:2`).
2. **Transports:** stdio, SSE, HTTP (per-server `timeout` in `.mcp.json`; the env rows distinguish "HTTP/SSE/connector servers" from "stdio/WebSocket" — `behaviours.md:90`).
3. **Scope:** local → project (`.mcp.json`) → user (`~/.claude.json`) → org (managed). Project servers need explicit approval before running, keyed to the exact server name (changelog: "Changed project (.mcp.json) MCP server approvals to match the server's exact name"); `--settings` and managed settings sit above user/project for most keys (`behaviours.md:40,45`).
4. **Plugin mechanism:** a real marketplace: `claude plugin install`, `enabledPlugins`, `extraKnownMarketplaces`, `strictKnownMarketplaces` (managed), and the managed allowlist keys `allowedChannelPlugins`/`blockedMarketplaces` (`behaviours.md:67,73` + `managed-settings.md#find-entries-claude-code-dropped`). CLI-installable, not GUI-only.
5. **Custom setup:** custom MCP server — yes, the files/CLI above. Custom model provider — no file channel: Anthropic-only via `ANTHROPIC_BASE_URL`/`ANTHROPIC_AUTH_TOKEN` env + `apiKeyHelper` (`rust/configs/software.40-sources.md:27-36`); this is a documented uniqueness case.
6. **Auth:** per-server `env{}` (stdio) or headers (remote) inside the registration file; connector/remote OAuth is account-side.
7. **Enable/disable:** `/mcp` management UI; org `deniedMcpServers`; `--bare` skips MCP discovery entirely so only command-line servers connect (`behaviours.md:186`).
8. **Repair:** `claude mcp add --scope project` refuses to overwrite a `.mcp.json` whose servers are listed at top level with no `mcpServers` key (changelog, v2.1.327) — a stop, not a silent clobber. Managed fallback tables: an invalid allowlist denies everything, an invalid denylist permits everything (`behaviours.md:67`).
**Verdict: FILE** (CLI also documented; the tool already merges an `omega` entry into the claude settings doc at `clients.rs:2381-2405`).

## 3. Codex CLI

1. **Registration:** `[mcp_servers.<name>]` tables in `$CODEX_HOME/config.toml` (default `~/.codex/config.toml`) — verified `codex-rs/config/src/mcp_edit.rs:10-29` (`load_global_mcp_servers` reads the `mcp_servers` table from `codex_home/config.toml`). CLI: `codex mcp add [OPTIONS] <NAME> (--url <URL> | -- <COMMAND>...)` (`codex-rs/cli/src/mcp_cmd.rs:101-103`), plus `codex mcp get/list/remove` (`mcp_cmd.rs:91-99, 768-770`) and `/mcp` in the TUI (`codex-rs/tui/assets/tooltips.txt:18-20`).
2. **Transports:** stdio (`command`/`args`/`env`) and URL transports (`url` + `headers`); `bearer_token_env_var` for the token. SSE is not in the verified surface.
3. **Scope:** user-global `~/.codex/config.toml` on top of a rich layer stack (package → admin → system `/etc/codex/config.toml` → cloud → user → profile → cwd → repo `.codex/config.toml` → runtime) — `behaviours.md:18`. Project/repo layers are loaded but **disabled** when untrusted, and a documented denylist keeps provider/endpoint keys out of project config (`behaviours.md:20-21`).
4. **Plugin mechanism:** `plugins` config key + org `strictEnabledPlugins`; no verified public marketplace.
5. **Custom setup:** yes for providers: `[model_providers.<id>]` with `base_url`, `env_key`, `wire_api` (`software.40-sources.md:38-49`). Custom MCP server: the table above.
6. **Auth:** env-var reference only — an inline `bearer_token` is **refused**: "`mcp_servers.{name}` uses unsupported `bearer_token`; set `bearer_token_env_var`" (`mcp_edit.rs:39-56`). `${VAR}` expansion applies per workspace for settings; `http_headers` on a provider carry static headers.
7. **Enable/disable:** `/mcp` lists servers; removal via `codex mcp remove` or the file. A per-server disable flag was not verified.
8. **Repair:** `--strict-config` turns unknown keys into a named error with file + text range (`behaviours.md:30`); bad TOML renders as `Error loading config.toml: …`, exit 1 (`behaviours.md:35`).
**Verdict: FILE + CLI** (both).

## 4. Cline

1. **Registration:** `cline_mcp_settings.json` under `~/.cline/` on **all** platforms (`GlobalFileNames.mcpSettings = "cline_mcp_settings.json"` — `repos-src/cline/apps/vscode/src/core/storage/disk.ts:23`; `~/.cline` from `getClineHomePath()` — `behaviours.md:29`); overridable with `CLINE_MCP_SETTINGS_PATH` (`behaviours.md:28`). The VS Code install keeps it at `<globalStorage>/saoudrizwan.claude-dev/settings/cline_mcp_settings.json`. Shape: `{"mcpServers": {name: {...}}}` (created that way in `src/services/mcp/McpHub.ts:500-505`). CLI channel: `cline mcp add` writes the nested form `{"transport": {"type": …}, …}` which the reader normalises to flat (`apps/vscode/src/services/mcp/schemas.ts:55-81`).
2. **Transports:** stdio (`type:"stdio"`, `command`, `args[]`, `cwd`, `env{}`), `sse`, `streamableHttp` — `schemas.ts:31-49, 69-71`.
3. **Scope:** user-global (`~/.cline`); no project-scope MCP file documented (rules/skills live in the workspace instead — `behaviours.md:29`).
4. **Plugin mechanism:** none in-product; the extension itself is in the VS Code marketplace.
5. **Custom setup:** yes: `settings/providers.json` with an OpenAI-compatible base URL + key (`rust/configs/software.40.md` row 4).
6. **Auth:** per-server `env{}` (stdio) / `headers{}` (remote) in the file; `oauth` and `metadata` fields are preserved as-is when written by the CLI (`schemas.ts:25-30`).
7. **Enable/disable:** `disabled: true` per server plus `autoApprove[]` (`schemas.ts:17-19`).
8. **Repair:** reads are deliberately tolerant — "a malformed optional timeout must not reject every MCP server" (`schemas.ts:11-14`); the timeout resolver never throws and degrades per-request (`behaviours.md:39-40`); the settings file is created atomically (temp + `fs.link`, `EEXIST` tolerated) so concurrent first runs never clobber (`behaviours.md:41`); per-server timeout default 60 s, min 1, max 3600 (`sdk/packages/shared/src/mcp.ts:10-12`).
**Verdict: FILE + CLI** (both; vendored schema fixture exists at `rust/configs/fixtures/cline/`).

## 5. Roo Code

1. **Registration:** `mcp_settings.json` in the settings directory — VS Code `globalStorage`, or the path set by `roo-cline.customStoragePath`, or `~/.roo` for the CLI (`src/shared/globalFileNames.ts:4`; `src/services/mcp/McpHub.ts:492-505` creates it as `{"mcpServers": {}}`).
2. **Transports:** Cline-compatible shape (stdio command/args/env/cwd; sse/streamableHttp url+headers) — inherited from the same MCP family; Roo's own transport union was not re-verified in this checkout.
3. **Scope:** user-global storage dir; `roo-cline.autoImportSettingsPath` pre-seeds profiles at activation (`behaviours.md:42-43`).
4. **Plugin mechanism:** none in-product (VS Code marketplace for the extension).
5. **Custom setup:** yes: provider profiles in the extension secret store + `roo-cline.*` settings keys (`behaviours.md:41`).
6. **Auth:** per-server env/headers in the file (same family as Cline).
7. **Enable/disable:** `disabled` per server (inherited schema — not re-verified in Roo's own schema file).
8. **Repair:** an unreadable profile store throws `Failed to read provider profiles from secrets` (no profiles load — `behaviours.md:51`); a malformed `cli-settings.json` (any error except ENOENT) throws out of `loadSettings` → exit 1 (`behaviours.md:55`); per-server MCP failure isolation not documented.
**Verdict: FILE.**

## 6. Kilo Code

1. **Registration:** the `mcp` map in the config files — global `~/.config/kilo/kilo.jsonc` (+ `kilo.json`, `opencode.json`, `opencode.jsonc`, `config.json` deep-merged in that read order — `behaviours.md:23-25`), project root `kilo.jsonc`, `.kilo/`/`.kilocode/` directories (`behaviours.md:33-34`). Schema: `packages/core/src/v1/config/config.ts:255-256` (`mcp` = record of `ConfigMCPV1.Info` or `{enabled}`) with the entry shapes in `packages/core/src/v1/config/mcp.ts`: local `{type:"local", command: [cmd, arg…], cwd, environment (or alias `env`), enabled, timeout}`, remote `{type:"remote", url, headers{}, oauth: {clientId, clientSecret, scope, callbackPort, redirectUri} | false, enabled, timeout}`.
2. **Transports:** local stdio (command **array**) + remote URL with OAuth or headers. SSE not in the schema.
3. **Scope:** 8 documented levels, lowest→highest: legacy Kilocode → remote well-known → global `~/.config/kilo` → `KILO_CONFIG`/`KILO_CONFIG_DIR` → project `kilo.jsonc` → `.kilo` dir → `KILO_CONFIG_CONTENT` inline → managed/enterprise (`behaviours.md:27-38`).
4. **Plugin mechanism:** none documented; MCP is the extension point.
5. **Custom setup:** yes: opencode-style `provider`/`agent` blocks in the same files (`software.40.md` row 6).
6. **Auth:** `environment`/`env` (stdio) and `headers{}` (remote) in the file, or per-server `oauth{}`.
7. **Enable/disable:** `enabled: false` per server, honored at load (`packages/opencode/src/mcp/index.ts:491, 632`).
8. **Repair:** invalid JSONC or schema failure is fatal **per source** and converts to a warning — the rest of the chain still loads (`behaviours.md:58-59`); a global-config failure falls back to `{}` with a warning (`behaviours.md:47`). Note a doc discrepancy: the schema comment says the MCP timeout defaults to 5000 ms while the behaviours row records `mcp.timeout` default 30 000 ms (`mcp.ts` vs `behaviours.md:100`) — recorded, not resolved.
**Verdict: FILE** (vendored checkout at `repos-src/kilo-code`).

## 7. Continue

1. **Registration:** two channels. (a) `mcpServers: []` array in `~/.continue/config.yaml` (or `config.json`) — schema `packages/config-yaml/src/schemas/mcp/index.ts`: stdio `{name, command, type:"stdio", args[], env, cwd}`; sse/http `{name, url, type: "sse"|"streamable-http", apiKey, requestOptions, connectionTimeout}`; consumed at `packages/config-yaml/src/schemas/index.ts:128-139, 161, 173`. (b) JSON files in `~/.continue/mcpServers/` (global) and `<workspace>/.continue/mcpServers/`, each either a claude-desktop-like `{mcpServers:{…}}` file or a single-server object (`core/context/mcp/json/loadJsonMcpConfigs.ts:25-43, 99-120`).
2. **Transports:** stdio, SSE, streamable-http (`type: z.union([z.literal("sse"), z.literal("streamable-http")])` — mcp/index.ts).
3. **Scope:** user-global (`~/.continue`) + workspace (`.continue/mcpServers`) — both load and accumulate.
4. **Plugin mechanism:** none in-product (VS Code/JetBrains extensions are the marketplace).
5. **Custom setup:** yes: `models[]` in config.yaml with `apiBase`/`apiKey`/`contextLength`/`capabilities` (`software.40.md` row 7).
6. **Auth:** `apiKey` field on an http/sse server; `env` on stdio; secrets resolve through a typed `SecretResult` (`local_env:` from `~/.continue/.env`, `process_env:`) — `behaviours.md:69`.
7. **Enable/disable:** not verified in the rows read (removal = delete the entry).
8. **Repair:** every connected MCP server's `errors[]` is pushed into the config-load errors as `fatal: false`; only `status === "connected"` servers contribute tools, slash commands and submenus — a broken MCP server degrades the config, never blocks it (`behaviours.md:48`).
**Verdict: FILE** (vendored checkout at `repos-src/continue`).

## 8. Cursor

1. **Registration:** `~/.cursor/mcp.json` (global, "applies only on the machine where it lives") and `.cursor/mcp.json` (project) — `mcpServers` map; stdio `{type:"stdio", command, args[], env{}, envFile}`, remote `{url, headers{}}`, static OAuth via an `auth` object with `CLIENT_ID`, `CLIENT_SECRET`, `scopes[]` (`behaviours.md:26, 39-41`). Interpolation: `${env:NAME}`, `${userHome}`, `${workspaceFolder}`, `${workspaceFolderBasename}`, `${pathSeparator}`, `${/}` (`behaviours.md:41`). Second dialect: the Terminal UI reads `[mcp_servers]` in `config.toml` and ships `grok mcp add`, and also reads `.cursor/mcp.json` for compatibility (`behaviours.md:44`); `grok inspect [--json]` shows the merged result (`behaviours.md:31`).
2. **Transports:** stdio, SSE, Streamable HTTP — all first-class, with OAuth (auth code + PKCE, RFC 9728/8707 resource indicator, fixed redirects `https://www.cursor.com/agents/mcp/oauth/callback` web / `http://localhost:8787/callback` desktop) (`behaviours.md:38, 42`).
3. **Scope:** project (`.cursor/mcp.json`) + user (`~/.cursor/mcp.json`) + team marketplace (org). Hosted Cloud Agents read none of the local files (`behaviours.md:45`).
4. **Plugin mechanism:** a marketplace — `cursor.com/marketplace` one-click install, `~/.cursor/plugins/local/` (only when local plugin imports are allowed), and team admins distributing servers through a team marketplace (`behaviours.md:25, 48`).
5. **Custom setup:** custom MCP server — the files above. Custom model provider — BYOK keys in Settings > Models (GUI), chat models only, key sent to the vendor backend on every request; a custom inference base URL exists for the Terminal UI (`behaviours.md:78-81`).
6. **Auth:** server `env{}`/`headers{}` in the file with `${env:}` interpolation, `envFile` (stdio only), static OAuth credentials, or the browser OAuth flow.
7. **Enable/disable:** not documented in the rows read (removal is entry deletion).
8. **Repair:** not documented for a malformed server entry; the extension host has a 60-second startup budget before "Agent Execution Timed Out" (`behaviours.md:68`).
**Verdict: FILE** (the marketplace one-click is the GUI path; the file is the automation path).
## 9. Windsurf

1. **Registration:** `~/.codeium/<channel>/mcp_config.json` — channel-dependent (stable `~/.codeium/windsurf/`, next `~/.codeium/windsurf-next/`, insiders `~/.codeium/windsurf-insiders/`) (`behaviours.md:41-42`, docs.devin.ai/cli/reference/configuration/read-config-from). `mcpServers` map; remote entries use `serverUrl` + `headers` per the integration docs (honcho `docs/v3/guides/integrations/mcp.mdx:136-151`) — note the vendor docs also accept `url` for the same server shape, so a writer should prefer the documented `serverUrl` key for Windsurf and `url` elsewhere.
2. **Transports:** stdio, Streamable HTTP, SSE, "plus OAuth for remote servers" (`behaviours.md:43`).
3. **Scope:** user-global per channel; the enterprise policy layer (Windows registry `Software\Policies\Windsurf\Devin`, macOS/Linux policy files) overrides every local setting (`behaviours.md:34`).
4. **Plugin mechanism:** none in-product (the editor is the product).
5. **Custom setup:** no local provider config — account-gated; the documented channels are the MCP file, project `.windsurf/*` files, global `~/.codeium/<channel>/*` files, enterprise policy files, the team dashboards/SCIM, and the Enterprise Analytics API with service keys (`behaviours.md:81-86`).
6. **Auth:** `headers{}` in the file (Bearer token) or OAuth; orgs can default-allow trusted integrations (`behaviours.md:45`).
7. **Enable/disable:** not documented per server (the agent prompts per MCP tool by default).
8. **Repair:** malformed/absent config is "not documented as an error state" — recorded as such (`behaviours.md:35`).
**Verdict: FILE.**

## 10. Zed

1. **Registration:** the `context_servers` map in `settings.json` — `~/.config/zed/settings.json` (Linux), `~/Library/Application Support/Zed/settings.json` (macOS), `%APPDATA%\Zed\settings.json` (Windows); local `{command, args, env}`, remote `{url, headers}` (`behaviours.md:118`; `assets/settings/default.json:3044-3045`; docs/src/ai/mcp.md). **This is the one client whose top-level key is not `mcpServers`.**
2. **Transports:** stdio + URL (native HTTP; SSE for legacy) — the honcho integration doc records "Native HTTP support requires Zed v0.214.5 or later".
3. **Scope:** user-global settings.json + project `.zed/settings.json`, gated by `session.trust_all_worktrees` (default false — an untrusted checkout's project settings, language servers and MCP servers are ignored) (`behaviours.md:111`); per-profile tool gating below that.
4. **Plugin mechanism:** Zed's own extension marketplace (GUI) — not covered by the rows read.
5. **Custom setup:** yes: `language_models` in settings.json with custom endpoints (`api_url`, `api_key`, `available_models` with `max_tokens`) (`software.40.md` row 10).
6. **Auth:** `headers{}` in the file, or the built-in MCP OAuth flow when no `Authorization` header is set — loopback callback, browser redirect, tokens in the keychain, then the server restarts with the new token (`behaviours.md:119`).
7. **Enable/disable:** per-profile `enable_all_context_servers` and `context_servers.<id>.tools` allowlists (`behaviours.md:120`); server status vocabulary `Starting/Running/Stopped/Error(text)/AuthRequired/ClientSecretRequired/Authenticating` (`behaviours.md:121`).
8. **Repair:** an MCP failure is a per-server status, "not an LLM failure; do not fold them together" (`behaviours.md:121`); a per-server `timeout` (default 60 s) bounds a tool call (`behaviours.md:79`).
**Verdict: FILE.**

## 11. Aider

1. **Registration:** **none exists.** No MCP rows anywhere in `behaviours.md`; the cited source paths (`aider/main.py`, `aider/args.py` — `software.40-sources.md:100-106`) define a config surface with no MCP key, and the full documented schema of record (`aider/website/assets/sample.aider.conf.yml`) has none either.
2. **Transports:** n/a.
3. **Scope:** n/a.
4. **Plugin mechanism:** none.
5. **Custom setup:** yes for providers (not MCP): `--openai-api-base <url>`, `--set-env <PROVIDER>_API_BASE=<url>`, `openai-api-key`/`anthropic-api-key` (the only two keys allowed in the YAML), `.aider.model.settings.yml` `extra_params`, `.aider.model.metadata.json` (`behaviours.md:26-32`).
6-8. n/a.
**Verdict: NONE for MCP** (established absence in the cited sources — recorded as a genuine uniqueness case, not left as UNKNOWN).

## 12. Gemini CLI

1. **Registration:** the `mcpServers` map in `~/.gemini/settings.json` (+ workspace `.gemini/settings.json`, `GEMINI_CLI_SYSTEM_SETTINGS_PATH`) — verified in-repo: `packages/core/src/config/config.ts:300-306` (`AgentOverride.mcpServers?: Record<string, MCPServerConfig>`), `packages/core/src/agents/types.ts:260-263`, and the policy surface `packages/core/src/policy/types.ts:354-365` (`mcp.excluded`/`mcp.allowed`/`mcp.autoAllowInHeadless`, `mcpServers: Record<string, {trust}>`). The `/mcp` slash command manages servers (`packages/cli/src/ui/commands/mcpCommand.ts:60-88, 418-436, 497-518`).
2. **Transports:** stdio + URL (http/sse) + OAuth — `server.oauth.enabled` in config, `/mcp auth <server>`, `MCPOAuthTokenStorage` keychain storage (`mcpCommand.ts:248-259`).
3. **Scope:** System defaults → user `~/.gemini/settings.json` → workspace `.gemini/settings.json` (trusted only) → system; documented "Workspace settings override user settings" (`behaviours.md:15-17`).
4. **Plugin mechanism:** extensions can ship MCP servers and an admin policy can block them (`blockedMcpServers` carries `extensionName` — `mcpCommand.ts:307-311`); the extension-install marketplace path was not verified.
5. **Custom setup:** no base-URL channel (documented gap: model + `GEMINI_API_KEY` + OS keychain only — `software.40.md` row 12; keychain service `gemini-cli-api-key` per `behaviours.md` API-key rows). Custom MCP server: the settings key above.
6. **Auth:** server `env{}`/`headers{}` in settings, or OAuth (keychain-backed).
7. **Enable/disable:** `McpServerEnablementManager` gives per-server enable/disable with a `--session` scope (`mcpCommand.ts:497-518`); policy `mcp.excluded`/`allowed` lists.
8. **Repair:** invalid JSON/validation issues are collected as startup **warnings**, not a crash (`behaviours.md:19`); a failing server's last error is surfaced in `/mcp` (`mcpCommand.ts:274-281`).
**Verdict: FILE.**

## 13. Qwen Code

1. **Registration:** the gemini-cli shape: `mcpServers` in `~/.qwen/settings.json` (`QWEN_HOME` override, lazy path getters — `behaviours.md:15-16`). The fork's 704-line `settingsSchema.ts` was not fully read (`behaviours.md:50-51`), so the key is recorded as gemini-lineage-inherited, not re-verified.
2. **Transports:** stdio + URL + OAuth (gemini lineage).
3. **Scope:** System Defaults → User (~/.qwen) → Workspace → System; later scopes win (`behaviours.md:14`).
4. **Plugin mechanism:** none documented (extensions/skills per gemini lineage).
5. **Custom setup:** OpenAI-compatible endpoints via env `OPENAI_API_KEY`/`OPENAI_BASE_URL` + model settings — "this is how a router points Qwen Code at a custom base URL, where gemini-cli has none" (`behaviours.md:40`).
6. **Auth:** env/headers in settings or OAuth (lineage).
7. **Enable/disable:** enablement-manager shape (lineage).
8. **Repair:** a corrupt **workspace** settings file is preserved to `<path>.corrupted` and rewritten to `{}`; all other scopes re-throw instead (`behaviours.md:17-18`); symlinked/linked files are refused auto-recovery (`behaviours.md:19`).
**Verdict: FILE.**

## 14. Amp

1. **Registration:** `amp.mcpServers` in `~/.config/amp/settings.json` (user) and `.amp/settings.json` (workspace); local stdio `{command (required), args[], env{}}`; remote `{url (required), headers{}, transport ∈ http|sse|http-first}`; `additionalProperties: false` per server; `${VAR_NAME}` interpolation anywhere in the block; `--mcp-config '<json>'` with `-x` adds a per-invocation server at the **highest** local precedence; skills may bundle `mcp.json` (recommended); account-side "remote definitions" via `amp mcp remote …` (`behaviours.md:86-93`, ampcode.com/docs/customize/mcp).
2. **Transports:** stdio (command), http (streamable), sse, plus `http-first` auto-detection.
3. **Scope:** `--mcp-config` → workspace `.amp/settings.json` → user `~/.config/amp/settings.json` → skills (`behaviours.md:91`); workspace servers need explicit `amp mcp approve` before running (`behaviours.md:95`); an orb reads none of the local files (`behaviours.md:96`); six settings (`amp.url`, `amp.proxy`, `amp.runner.env.enabled`, `amp.dangerouslyAllowAll`, `amp.mcpPermissions`, `amp.mcpTrustedServers`, `amp.workspaces`) are user-or-managed only (`behaviours.md:47`).
4. **Plugin mechanism:** skills are the package unit (with bundled `mcp.json`); the enterprise MCP registry allowlist is an admin surface (`behaviours.md:104`).
5. **Custom setup:** models are account-routed (no provider key — documented gap); the gateway is reachable as a *tool* source through MCP.
6. **Auth:** `${VAR}` interpolation into env/headers/url; `${amp:id-token}` header token for HTTPS servers; Amp Workload Identity JWTs (`--auth workload-identity`); OAuth via `amp mcp oauth login <name> --server-url … --client-id …` with redirect `http://localhost:8976/oauth/callback`, tokens in Amp's secret storage (`behaviours.md:88-89, 97`); remote-definition secrets by `--bearer-token-file`/`--oauth-client-secret-file` (never as argv).
7. **Enable/disable:** per-tool policies (Allow / Ask First / Disabled) checked **every call**; `amp.tools.disable` (not applicable to remote definitions) (`behaviours.md:99`); the workspace-approval state gates whole servers.
8. **Repair:** malformed `amp.mcpPermissions` rules are refused by the settings editor without saving (`behaviours.md:52`); a server blocked by the org registry reports `blocked-by-registry` (`behaviours.md:104`).
**Verdict: FILE + API** (local files for the automation path; remote definitions need the ampcode account API).

## 15. Droid (Factory AI)

1. **Registration:** `mcp.json` at three levels — user `~/.factory/mcp.json`, folder `.factory/mcp.json` (an ancestor directory), project `.factory/mcp.json`; one definition per server name; org-managed servers and the MCP policy always take precedence (`behaviours.md` "MCP file layering" row, docs.factory.ai/docs/harness/mcp#configuration-file). CLI: `droid mcp add <name> <urlOrCommand...> --type <stdio|http|sse>` with `--env KEY=VALUE` (stdio, repeatable) and `--header "KEY: VALUE"` (http/sse, repeatable) and `--no-oauth`; plus `droid mcp remove/auth/list/permissions {list,revoke,clear}` (`behaviours.md:87`).
2. **Transports:** stdio (default `--type`), http (Streamable HTTP, "the current MCP standard"), sse (legacy standalone HTTP+SSE) (`behaviours.md:86`).
3. **Scope:** user/project/folder authored levels plus an org `mcpPolicy` allowlist that always wins; `droid mcp add`/registry writes always go to the **user** config; project servers cannot be removed by CLI or `/mcp` (edit the file), and enabling/disabling a project server writes a copy into the user config with the new state (`behaviours.md` MCP-file row).
4. **Plugin mechanism:** plugins + marketplaces (`/docs/harness/plugins`, `strictEnabledPlugins`, `strictKnownMarketplaces`) — org-pinned; a plugin can carry an MCP server.
5. **Custom setup:** yes, the strongest provider file in the account-gated set: `customModels[]` in `~/.factory/settings.json` with `model`, `displayName`, `id` (must start `custom:`), `baseUrl`, `apiKey` (`${VAR_NAME}` interpolation, may not be empty), `apiKeyHelper` + `apiKeyHelperTtlMs`, `authMode` (`provider-default`/`bearer`), `provider` ∈ anthropic|openai|generic-chat-completion-api|bedrock-converse, `maxOutputTokens`, `maxContextLimit`, `reasoningEffort`, `enableThinking`, `extraArgs`, `extraHeaders`, `bedrock{…}` (`behaviours.md` channel-1 row; docs.factory.ai/docs/model-independence/byok#configuration-reference). Org-managed custom models cannot carry a static `apiKey`.
6. **Auth:** `--env`/`--header` or OAuth; `--no-oauth` stores `oauth: false`; OAuth tokens are stored globally in the system keyring (or fallback file), "not per project, so authenticating with a server in one project authenticates it everywhere" (`behaviours.md:89`).
7. **Enable/disable:** `/mcp off` disables every configurable server for the session (org-managed servers unaffected) (`behaviours.md:91`); the user-config copy mechanism above is the persistent switch.
8. **Repair:** `blockOnStartupLoad` (default false) decides whether slow servers delay a turn (`behaviours.md:101`); `mcpPolicy` with enforcement on and an empty allowlist blocks all servers (`behaviours.md:92`); no parse-error behaviour for `settings.json` is documented (`behaviours.md` "No documented behaviour for invalid JSONC").
**Verdict: FILE + CLI.**

## 16. OpenHands

1. **Registration:** **not established.** No MCP rows in `behaviours.md` (101 lines); the documented config surface is env (`LLM_*`, `OH_PERSISTENCE_DIR`) plus the Canvas self-host config (`config/defaults.json`, `config/features.json`). Checked: `rust/docs/software/openhands/behaviours.md` (full), `rust/configs/software.40-sources.md:120-127`, `software.40.md` row 16.
2-4. Unknown for MCP.
5. **Custom setup:** yes (not MCP): `LLM.load_from_env(prefix="LLM_")` maps every `LLM_*` var to a same-named field (`LLM_MODEL`, `LLM_API_KEY`, `LLM_BASE_URL`, `LLM_TIMEOUT`, `LLM_NUM_RETRIES`) (`behaviours.md:54`).
6. **Auth:** env/SecretStr fields on the LLM (`behaviours.md:61`).
8. **Repair:** strict model config (`extra="forbid"`) makes an unknown LLM field an error (`behaviours.md:60`); a context window below 16 384 tokens is a startup error (`behaviours.md:49`).
**Verdict: UNKNOWN for MCP** (what was checked: the full behaviours.md, the inventory rows; no MCP registration surface is recorded in any cited source).

## 17. Void

1. **Registration:** **no file.** MCP user state is carried inside the editor's **encrypted** Application-storage blob: `VOID_SETTINGS_STORAGE_KEY = 'void.settingsServiceStorageII'` (`StorageScope.APPLICATION`, `StorageTarget.USER`), and `VoidSettingsState` has six sections including `mcpUserStateOfName` (`behaviours.md:16, 24, 34`; `src/vs/workbench/contrib/void/common/voidSettingsService.ts:390-403`).
2. **Transports:** not established from the rows read.
3. **Scope:** per-install blob; no project/global MCP scope documented.
4. **Plugin mechanism:** the public VS Code marketplace (`product.json` `extensionsGallery.serviceUrl`) (`behaviours.md:57`).
5. **Custom setup:** `settingsOfProvider` (including `openAICompatible` with endpoint/apiKey/headersJSON) — but it lives in the same encrypted blob (`behaviours.md:24, 37`).
6. **Auth:** keys inside the encrypted blob; nothing in a plaintext file.
7. **Enable/disable:** `isHidden` per model is the model-level switch (`behaviours.md:28`); an MCP disable path was not verified.
8. **Repair:** a decrypt or JSON failure **silently resets all provider settings to defaults with no message** (`behaviours.md:21`).
**Verdict: MARKETPLACE-GUI** (genuine uniqueness: the config is an encrypted storage blob; a file writer cannot reach it).

## 18. PearAI

1. **Registration:** unverified — `behaviours.md` is a stub ("To be researched"); the app's `config.json` is opened by an editor command only and the full schema lives in the docs repo (`software.40.md:30, 66-67`; `rust/configs/software.40-sources.md` has no PearAI entry).
2-8. Unknown. The schema does verify `models[]` with `apiKey`, `apiBase`, `contextLength`, `capabilities`, `engine` (`software.40.md:30`), so the *provider* surface is a JSON file whose path is unverified.
**Verdict: UNKNOWN** (what was checked: `pearai/behaviours.md` (11 lines), `software.40.md` row 18 + notes; no MCP surface recorded anywhere).

## 19. Trae

1. **Registration:** `.trae/mcp.json` in the project root — loaded only after Settings > MCP → "Enable Project MCP" is toggled (`behaviours.md:23`; docs.trae.ai/ide/add-mcp-servers); global servers live in the Settings > MCP panel ("Create from Market", "Create Manually", or "Raw Config (JSON)" paste into TRAE's own `mcp.json`), plus a one-click "MCP server install links" page (`behaviours.md:24, 40, 43`).
2. **Transports:** stdio, SSE, Streamable HTTP (`behaviours.md:34`); in the Agent window each server is Local or Cloud (a server cannot serve both task kinds — `behaviours.md:35`).
3. **Scope:** project (`.trae/mcp.json`, opt-in) + global (app-held) + per-agent tool selection (`behaviours.md:41`).
4. **Plugin mechanism:** the MCP marketplace flow ("Create from Market") lands as JSON config — GUI-driven; no CLI/API verified.
5. **Custom setup:** custom model through the Settings > Models form (API format, request URL, model ID, API key, validation call, context window, tool-call rounds) — GUI only, no file (`behaviours.md:22, 76`). Custom MCP server: the project file above.
6. **Auth:** `env{}` (stdio), `headers{}` (HTTP, e.g. `Authorization: Bearer …`); `START_MCP_TIMEOUT_MS`/`RUN_MCP_TIMEOUT_MS` as env (stdio) or headers (HTTP); `${workspaceFolder}` is the **only** supported variable (`behaviours.md:36-39`).
7. **Enable/disable:** per-agent enable/disable of servers and of tools within them (`behaviours.md:41`).
8. **Repair:** a space in the stdio `command` is a documented parse failure (`behaviours.md:36`); logs live in the Output panel channel "MCP Server Host" (`behaviours.md:42`).
**Verdict: FILE (project) + MARKETPLACE-GUI (global/marketplace).**

## 20. Kiro (AWS)

1. **Registration:** `~/.kiro/settings/mcp.json` (global) and `.kiro/settings/mcp.json` (workspace), plus agent-level `mcpServers` in `.kiro/agents/*.json` / `~/.kiro/agents/` with `includeMcpJson` (`behaviours.md:30-31`; kiro.dev/docs/mcp/configuration). Local: `command`, `args[]`, `env{}` (`${VAR}` expansion, subject to "Mcp Approved Env Vars" approval), `disabled`, `autoApprove[]`, `disabledTools[]`, `timeout`/`timeoutMs`. Remote: `url` (HTTPS, or HTTP on localhost), `headers{}`, `env{}`, `oauth{clientId, clientSecret, issuer, redirectUri, clientMetadataUrl, oauthScopes, mode}`. CLI: `kiro-cli mcp add --name <n> [--scope global|--agent <a>] --command <c> --args <a> --env K=V` or `--url <u> --oauth-mode <mode> --oauth-client-id <id> --oauth-issuer <iss>`; `kiro-cli mcp idp setup/show/remove` (`behaviours.md:33-34`).
2. **Transports:** stdio + remote http/sse; OAuth modes `browser` (default) / `enterprise` / `auto` / `client-credentials` (V3).
3. **Scope:** Agent Config → workspace `.kiro/settings/mcp.json` → global `~/.kiro/settings/mcp.json`; same-name entries **override completely** (not merge); a lower-priority definition with `disabled: true` suppresses the same name from a higher scope (`behaviours.md:32`).
4. **Plugin mechanism:** none for plugins; "Powers" are global-only; hooks are the code extension point (`behaviours.md:35-37, 60`).
5. **Custom setup:** no provider config anywhere — "the docs never mention a base URL, a provider key, or a custom model" (`behaviours.md:40-45`); the gateway is reachable as a tool source.
6. **Auth:** `env{}` with `${VAR}` (IDE-approved), `headers{}`, or per-server `oauth{}` (DCR by default); org-wide sign-in via the top-level `identityProvider{issuer, clientId, …}` — accepted in the **user** `mcp.json` only, a workspace copy is ignored (`behaviours.md:34`).
7. **Enable/disable:** `disabled: true` per server, `autoApprove[]` (tool names, `"*"` = all), `disabledTools[]` (`behaviours.md:30`).
8. **Repair:** a syntax error names its line and column but is per-server, not a global ignore; a bad `redirectUri` is a per-server configuration error; a malformed MCP tool is **excluded with a message** and the server keeps working; hot reload reconciles only changed servers at the next idle boundary (`behaviours.md:62, 71, 73`).
**Verdict: FILE + CLI.**

## 21. Copilot CLI

1. **Registration:** `~/.copilot/mcp-config.json` (user; `COPILOT_HOME` replaces the whole path), workspace `.mcp.json` / `.github/mcp.json` (searched from the working directory upward to the git root; **requires the folder to be trusted**), the `--additional-mcp-config` flag, and plugin-provided servers — priority in that order (`behaviours.md:33`; docs `cli-command-reference.md` §MCP server loading priority). Repo settings can add to `disabledMcpServers` (a union key — a repo can add, never remove) (`behaviours.md:23`).
2. **Transports:** stdio + remote URL servers (the loading-priority row documents the file set; per-entry transport flags follow the MCP standard).
3. **Scope:** user (`~/.copilot/mcp-config.json`) → workspace (`.mcp.json`/`.github/mcp.json`, trusted only) → plugin → flag; MDM/managed settings above all; the enterprise MCP allowlist is fail-closed (`behaviours.md:53`).
4. **Plugin mechanism:** a marketplace: `extraKnownMarketplaces` (first-party > managed > user on name collision), `enabledPlugins`, `strictPluginOnlyCustomization`, per-marketplace `autoUpdate` opt-in honored in interactive and `-p` sessions only (`behaviours.md:36-37, 146`). The marketplace catalogs are remote; the *install* is a config-file write.
5. **Custom setup:** yes: `providers.json` (default `~/.copilot/providers.json`, override `COPILOT_PROVIDERS_CONFIG`) BYOK — "takes precedence over the legacy `COPILOT_PROVIDER_*` environment variables when it declares any provider or model" (`behaviours.md` BYOK-precedence row).
6. **Auth:** per-server env/headers in the MCP JSON; GitHub credential precedence `COPILOT_GITHUB_TOKEN` → `GH_TOKEN` → `GITHUB_TOKEN` → saved OAuth (keychain service `copilot-cli`); `GITHUB_TOKEN`/`COPILOT_GITHUB_TOKEN` are redacted from output by default (`behaviours.md` auth + secret-redaction rows).
7. **Enable/disable:** `disabledMcpServers`; `/mcp` management; in `-p` mode repo-controlled workspace MCP is off unless `GITHUB_COPILOT_PROMPT_MODE_WORKSPACE_MCP` is set (`behaviours.md:138`).
8. **Repair:** an invalid workspace server entry is skipped with `Warning: workspace MCP config "<path>": <message>` **per entry** and valid siblings keep loading; unreadable files or an invalid top-level structure are ignored (`behaviours.md:52`).
**Verdict: FILE.**

## 22. Copilot Chat (VS Code extension)

1. **Registration:** **no user-server registration surface** among the 177 contributed settings enumerated from `github.copilot-chat@0.48.1` — the only MCP keys are the built-in GitHub MCP server (`github.copilot.chat.githubMcpServer.{enabled,toolsets,readonly,lockdown,channel}`) and `chat.cli.mcp.enabled` for the CLI surface (`behaviours.md:33-34`). User-added MCP servers would reach the extension through the host editor's own MCP infrastructure — not verified from this workspace.
2-7. Unknown for user servers.
4. **Plugin mechanism:** the extension itself installs from the VS Code marketplace (GUI).
5. **Custom setup:** no (Copilot plan-gated; no provider config).
8. **Repair:** not established for the chat extension's settings.
**Verdict: UNKNOWN** (what was checked: the 177-key settings enumeration and the shipped bundle strings recorded in `copilot-chat/behaviours.md`; no `mcpServers`-shaped key exists in it).

## 23. Junie (JetBrains)

1. **Registration:** `.junie/mcp/mcp.json` (project; trusted projects only) and `~/.junie/mcp/mcp.json` (user); stdio `{command, args[], env{}}`, HTTP `{url, headers{}, timeout, oauth{clientId, callbackPort, useHostedCallback}}`; discovery via `--mcp-location` (repeatable) and `--mcp-default-locations` (default true) (`behaviours.md:31`; junie.jetbrains.com/docs junie-cli-mcp-configuration).
2. **Transports:** stdio + HTTP URL + OAuth.
3. **Scope:** project (trusted only) > user; an untrusted project loses MCP servers, hooks, models, skills and guidelines entirely (`behaviours.md:62`).
4. **Plugin mechanism:** none documented (IDE plugins are the extension surface).
5. **Custom setup:** yes, two file channels: (a) `$JUNIE_HOME/models/*.json` + `.junie/models/*.json` custom model profiles — `id`, `baseUrl` (**the complete endpoint URL; Junie appends no path**), `displayName`, `providerName`, `apiType` ∈ `OpenAICompletion`|`OpenAIResponses`|`Google`|`Anthropic`, `apiKey` (omitted ⇒ no Authorization header), `auth{command, args, header, scheme, timeoutMs=5000, refreshIntervalMs=300000}`, `extraHeaders{}`, `extraBody{}`, `temperature`, `maxContextLength`, `efforts[]`, `defaultEffort`, `primaryModel{}`, `fasterModel{}`; selected as `--model custom:<profile-id>`; (b) `~/.junie/config.json` + `<project>/.junie/config.json` with `byok` (per-provider keys) and `proxies[]` (`behaviours.md:28-30`).
6. **Auth:** `apiKey` or `${VAR}` (an unresolved variable fails the profile load, naming the variable); the `auth{command}` credential helper (single-flight, refreshed on a 401/403 with one retry); or per-server OAuth (`behaviours.md:73`).
7. **Enable/disable:** not documented per server (untrusted-project isolation is the coarse switch).
8. **Repair:** invalid `efforts`/`defaultEffort` → the profile fails validation on load; an unresolved `${VAR}` → the profile fails with the variable named; unknown keymap/customizations keys → startup warnings + valid defaults (`behaviours.md:72-74`).
**Verdict: FILE.**

## 24. Amazon Q Developer CLI

1. **Registration:** `~/.aws/amazonq/mcp.json` (global) and `.amazonq/mcp.json` (workspace) — `{"mcpServers": {name: {command, args, env, timeout}}}`; agent-level `mcpServers` in the agent JSON at `~/.aws/amazonq/cli-agents/` / `.amazonq/cli-agents/` (with `useLegacyMcpJson`); the IDE surface uses `~/.aws/amazonq/agents/default.json`; managed with `q mcp add` (`--command`/`--args`/`--env`) and `/mcp` (`behaviours.md:27, 29`; `util/paths.rs:44, 48, 60-61`).
2. **Transports:** stdio (`command`/`args`/`env`/`timeout`) is the verified surface; the `${env:...}` reference syntax exists in the MCP client's tests (`behaviours.md:29`).
3. **Scope:** agent `mcpServers` → workspace `.amazonq/mcp.json` → global `~/.aws/amazonq/mcp.json`; same-name servers in a higher scope win (`behaviours.md:46`); workspace agents override same-named global agents with a warning (`behaviours.md:45`).
4. **Plugin mechanism:** none — custom agents (`q agent create --name X -d .`) are the extension surface.
5. **Custom setup:** no provider config (documented gap: model IDs come from Amazon's `ListAvailableModels`; `api.qService`/`api.codeWhispererService` point at a custom **Q** endpoint, not a third party) (`behaviours.md:26, 34-39`). Custom MCP server: the files above.
6. **Auth:** per-server `env{}` / `timeout` (default 120 000 ms) in the JSON (`behaviours.md:69`).
7. **Enable/disable:** `/mcp` management; per-agent `mcpServers` inclusion is the scoping switch.
8. **Repair:** an unreadable MCP config logs `Failed to check MCP configuration, defaulting to enabled` and **continues with MCP enabled** — fail-open (`behaviours.md:56`); bad `--env`/`--args` flags return fix-it messages (`behaviours.md:57-58`); servers load in the background with a 5 s (interactive) / 30 s (non-interactive) init timeout, so tools appear progressively (`behaviours.md:68, 71`).
**Verdict: FILE + CLI.**
## 25. JetBrains AI Assistant

1. **Registration:** Settings | Tools | AI Assistant | Model Context Protocol (MCP): a JSON editor with `mcpServers` (`command`/`args` for STDIO or `url` for Streamable HTTP/SSE) plus Working directory and Server level (global or project); "Import from Claude" reuses an existing Claude Desktop config; org-managed via IDE Services / JetBrains Central, which can also forbid personal servers (`behaviours.md:31, 51`; jetbrains.com/help/ai-assistant/mcp.html).
2. **Transports:** Streamable HTTP ("both request/response and streaming interactions") + SSE for legacy servers + STDIO (`behaviours.md:31, 62`).
3. **Scope:** global or project per server (the Level column); the org layer can pin and forbid.
4. **Plugin mechanism:** agent skills ("install skills") and ACP-registry agents — "In JetBrains IDEs 2025.3.2 and later, you can also install ACP-compatible agents from the ACP registry. Using ACP agents does not require a JetBrains AI subscription" (`behaviours.md:89-90`).
5. **Custom setup:** yes, BYOK through settings forms: Anthropic/Google/OpenAI keys, any OpenAI-compatible endpoint (URL + API key + Tool-calling checkbox), or local Ollama/LM Studio — with per-feature model assignment (`behaviours.md:25-30`). Custom MCP server: the dialog above.
6. **Auth:** keys in the IDE's own store; MCP OAuth per server (auto-enable setting; per-server logs in the IDE's `mcp` log folder) (`behaviours.md:79`).
7. **Enable/disable:** the per-server start/stop checkbox; "Automatically enable new and changed MCP servers" setting (`behaviours.md:53, 79`).
8. **Repair:** no config file exists to malform; a failed server's recovery is manual and logged (`behaviours.md:56, 79`).
**Verdict: MARKETPLACE-GUI** (no published file path; IDE settings screens only).

## 26. Sourcegraph Cody

1. **Registration:** `cody.mcpServers` (object, default `{}`) in VS Code settings (`behaviours.md` MCP row; `vscode/package.json` contributes.configuration).
2. **Transports:** not established from the rows read.
3. **Scope:** VS Code settings (user/workspace) + the workspace file `.vscode/cody.json` (`behaviours.md` workspace-config row).
4. **Plugin mechanism:** the VS Code marketplace (the extension).
5. **Custom setup:** no — models are server-side via the Cody gateway; only `cody.serverEndpoint`, `cody.codebase` and `cody.customHeaders` exist (`behaviours.md` settings row; `software.40.md` row 38).
6. **Auth:** `cody.customHeaders` for per-deployment headers; Sourcegraph account/enterprise auth (`behaviours.md` auth row).
7. **Enable/disable:** not documented for MCP servers.
8. **Repair:** not documented for a malformed `cody.mcpServers`.
**Verdict: FILE** (a VS Code settings.json key — a file write; the entry schema is unverified).

## 27. Tabnine

1. **Registration:** four surfaces. Legacy CLI: top-level `mcpServers` in the legacy settings file — stdio `{command, args, env, cwd, timeout (default 600000 ms)}` or remote `{url, type, headers}` plus `trust`, `description`, `includeTools`, `excludeTools`. IDE Agent: `.tabnine/mcp_servers.json` (project) or `~/.tabnine/mcp_servers.json` (home). OpenCode plugin: top-level `mcp` in `~/.config/opencode/opencode.json` (personal), a project `opencode.json`/`opencode.jsonc`, or Tabnine's own `~/.tabnine/opencode/config/opencode.json` (`behaviours.md` row 7, 42-44). CLI: `tabnine mcp add/list/enable/disable/remove` (+ `--session` for enable/disable).
2. **Transports:** stdio (command) + remote URL (http/sse).
3. **Scope:** legacy CLI precedence System Settings > Workspace > User > System Defaults (deep-merged); MCP uses a **shallow merge** — workspace and user servers merge, same name → higher scope wins (`behaviours.md:41, 44`); plugin layering: personal global → project → Tabnine's own config (highest), read at startup (restart `tabnine` after editing) (`behaviours.md:42`).
4. **Plugin mechanism:** the "Tabnine Plugin for OpenCode" installs from the opencode/npm channel; reassigns the `tabnine` command and renames the legacy CLI to `tabnine-legacy` (`behaviours.md:108`).
5. **Custom setup:** self-managed (BYOK) models through a wizard GUI (provider list + model listing API; the base-URL field format is not documented — `behaviours.md:112, 123`); `TABNINE_HOST` for self-hosted backends.
6. **Auth:** `--env`/`--header` or OAuth; per-server `trust` auto-approves a trusted server's tools.
7. **Enable/disable:** **yes, explicitly** — a separate file `~/.tabnine/agent/mcp-server-enablement.json`; `tabnine mcp enable/disable <name>` with a `--session` flag for session-only changes; "Servers are enabled by default" (`behaviours.md:45`).
8. **Repair:** the IDE Agent's project-vs-home MCP precedence is undocumented (`behaviours.md:46`); a plugin-governance-blocked server "is removed for the session" (`behaviours.md:44`); the legacy CLI is EOL after 31 Dec 2026 (`behaviours.md:107`).
**Verdict: CLI** (FILE also available — the documented scripting channel is `tabnine mcp add`).

## 28. Codeium

1. **Registration:** **none.** The OSS plugin sources contain no MCP surface — the full JetBrains `src/main/kotlin` tree and `codeium.el` were inspected (`behaviours.md:55-57, 78-86`).
2-4. n/a.
5. **Custom setup:** no — the stated gap: "there is no model/provider selection surface in the Codeium plugin — the plugin sends the API key and lets the service choose the model" (`behaviours.md:70-76`). Enterprise self-hosted URLs (`com.codeium.apiServerUrl`/`com.codeium.portalUrl`, or the Emacs `codeium-api-url`/`codeium-portal-url`) are the only endpoint config.
6. **Auth:** the IDE property `codeium.api_key` (`behaviours.md:23`).
8. **Repair:** a corrupt `codeium.language_configuration` string breaks plugin startup (no error handling) (`behaviours.md:28`).
**Verdict: NONE.**

## 29. Warp

1. **Registration:** `~/.warp/.mcp.json` for the app — the home-directory path on **every** platform, shared by Stable and Preview channels — and `~/.warp_cli/.mcp.json` for the CLI; same `mcpServers` format; `/mcp` shows transport (stdio or HTTP/SSE) and tool counts with start/stop/retry (`behaviours.md:17, 43`; docs.warp.dev/terminal/settings/file-locations, docs.warp.dev/agents/cli/configuration).
2. **Transports:** stdio + HTTP/SSE (`behaviours.md:43`).
3. **Scope:** user-global per surface; app and CLI settings are **independent** trees; the CLI detects no project-scoped MCP files — "a real routing gap" (`behaviours.md:20, 43`).
4. **Plugin mechanism:** skills (`~/.agents/skills/`, project `.agents/skills/`); no marketplace documented.
5. **Custom setup:** yes: BYOK keys for OpenAI/Anthropic/Google in the device's secure storage, settable non-interactively with `--set-provider-api-key <provider>` / `--clear-provider-api-key <provider>` (piped stdin read when stdin is not a TTY); custom model routers as YAML in `~/.warp/custom_model_routers/` (team-synced too) (`behaviours.md:25-26, 30`).
6. **Auth:** OS secure storage per surface; `/tui-migrate-setup` copies global MCP definitions but **never** credentials or OAuth state (servers re-prompt) (`behaviours.md:44`).
7. **Enable/disable:** `/mcp` start/stop/retry per server (`behaviours.md:43`).
8. **Repair:** not documented for a malformed server entry; the CLI hot-reloads its settings (invalid value → log + default; unparsable file → defaults) (`behaviours.md:21`).
**Verdict: FILE.**

## 30. Wave (WaveTerm)

1. **Registration:** **none.** No MCP surface exists in the cited source files — the AI surface is `settings.json` (`ai:*` widget keys) plus `waveai.json` AI-mode presets (`behaviours.md:13-21`, `pkg/wconfig/settingsconfig.go`, `schema/waveai.json`).
2-4. n/a.
5. **Custom setup:** yes (not MCP): `waveai.json` modes with `ai:provider` ∈ google/groq/openrouter/nanogpt/openai/azure/azure-legacy/**custom** and `ai:apitype` ∈ google-gemini/openai-responses/openai-chat, with `$ENV:VAR`/`$ENV:VAR:fallback` substitution and live reload (`behaviours.md:16-22`).
6. **Auth:** `$ENV:` substitution carries secrets into the mode config at read time (`behaviours.md:16`).
8. **Repair:** all parse/read errors accumulate in `FullConfigType.ConfigErrors` (with `File` + `Err`) rather than aborting startup — "partial config is normal" (`behaviours.md:29`).
**Verdict: NONE for MCP** (established absence in the cited Go sources).

## 31. avante.nvim

1. **Registration:** **not established.** No MCP rows in `behaviours.md`; the documented agent surface is `acp_providers` (stdio agents — gemini-cli, claude-code, goose, codex, mistral-vibe, opencode, kimi-cli, pi, hermes, atomcode — managed by the official Rust SDK) (`behaviours.md:26-29`).
2. **Transports:** ACP stdio (not MCP).
4. **Plugin mechanism:** none.
5. **Custom setup:** yes: the `providers` table in the Lua `setup()` (endpoint, `api_key_name`, per-provider model list with per-model `context_window`), with `__inherited_from` chains (`software.40.md` row 31; `behaviours.md:15`).
6. **Auth:** `AVANTE_<NAME>` scoped env, then the provider's `api_key_name`, then `cmd:<command>` (exit-0, first stdout line, session-cached) (`behaviours.md:16`).
8. **Repair:** a corrupt state file is renamed to `.bad` and defaults are used — it self-heals (`behaviours.md:14`); an unknown `last_provider` in state removes the file and falls back (`behaviours.md:14`).
**Verdict: UNKNOWN for MCP** (checked the full behaviours.md; ACP is documented, MCP is not).

## 32. codecompanion.nvim

1. **Registration:** **not established.** No MCP rows in `behaviours.md`; the documented surface is the HTTP adapter catalogue (anthropic, azure_openai, copilot, deepseek, gemini, …, plus web-search adapters) and the ACP adapter catalogue (`behaviours.md:23-24`).
2. **Transports:** HTTP + ACP stdio (not MCP).
4. **Plugin mechanism:** none.
5. **Custom setup:** yes: the `adapters` table in the Lua `setup()` (model, endpoint, schema, context/token limits, capabilities) (`software.40.md` row 32).
6. **Auth:** `adapter.env` resolution — `cmd:<command>` (5000 ms default timeout), `file:<path>`, `os.getenv`, a dotted schema path, or the literal; `${var}` substitution in URLs/headers/bodies (`behaviours.md:14-15`).
8. **Repair:** deprecated keys migrate with one-time warnings; `constants` is a hard error (`behaviours.md:12-13, 30`).
**Verdict: UNKNOWN for MCP.**

## 33. llm-vscode

1. **Registration:** **none** — "MCP: not supported by this extension (it is a completion provider; no MCP surface exists in either repository)" (`behaviours.md:86-87`, verified against huggingface/llm-vscode + llm-ls).
2-4. n/a.
5. **Custom setup:** yes (not MCP): `llm.backend = "openai"` + `llm.url` + `llm.modelId` + `llm.requestBody` (arbitrary provider parameters, merged verbatim) — "any OpenAI compatible API" (`behaviours.md:63-68`).
6. **Auth:** the `Llm: Login` token in VS Code secret storage becomes the `Authorization: Bearer` for whatever `llm.url` names (`behaviours.md:49-51`).
8. **Repair:** no config-file parse errors exist (typed VS Code settings with defaults); a bad tokenizer path surfaces at request time (`behaviours.md:31`).
**Verdict: NONE.**

## 34. ChatGPT-Desktop

1. **Registration:** **not documented for the app** — "no mcp.json path, no settings page for MCP servers is published for ChatGPT"; the named gap after fetching the full help-centre index (`behaviours.md:84`). The one documented file channel is the Codex view reading `~/.codex/config.toml`, so `[mcp_servers.<name>]` there does reach the app's Codex side (`behaviours.md:25-30`).
2. **Transports:** n/a for the app; Codex-side via the Codex config (see Codex CLI, §3).
3. **Scope:** n/a for the app; model availability is workspace/RBAC-decided (`behaviours.md:29, 82`).
4. **Plugin mechanism:** none — skills/plugins are account/workspace-managed content, not user-installed files (`behaviours.md:84`).
5. **Custom setup:** no provider config for ChatGPT models — "the account is the configuration" (`behaviours.md:86-92`); the Bedrock worked example goes through the Codex config.
8. **Repair:** the shared Codex config follows the CLI's strict config (unknown fields rejected — `codex-rs/core/src/config/schema.rs`), which surfaces in the Codex view (`behaviours.md:30`).
**Verdict: NONE for the app** (documented gap); partial FILE through the Codex `~/.codex/config.toml` for the Codex view.

## 35. LibreChat

1. **Registration:** the `mcpServers` map in `librechat.yaml` (project root; `CONFIG_PATH` relocates it or remote-hosts it) — verified: `packages/api/src/admin/reentry.ts:68` (`MCP_SERVER_SECTIONS = ['mcpServers', 'mcpConfig']`, i.e. `mcpConfig` is the legacy alias) and `docs/mcp-overrides.md`. Entries: stdio (process-backed, shared by every user) or `{type, url, headers, oauth_headers, requestHeaders, customUserVars, timeout}`.
2. **Transports:** stdio + URL (http/sse).
3. **Scope:** the file is server/project-level; per-user servers live in the DB; admin config profiles (the `__base__` document + role/group/user documents written through `/api/admin/config`) merge over the file and can hide servers per principal (`docs/mcp-overrides.md:1-19`).
4. **Plugin mechanism:** Agent Plugins (explicitly "not part of `librechat.yaml`") and the tool manifest `app/clients/tools/manifest.json` (`behaviours.md:30`; mcp-overrides.md:60-61).
5. **Custom setup:** yes: `endpoints.custom[]` with `baseURL`, `apiKey`, `models[]` metadata (`software.40.md` row 47).
6. **Auth:** `headers`/`oauth_headers` in the file (Bearer), `customUserVars` `{{VAR}}` placeholders, or OAuth (tokens held server-side); removing an `oauth_headers` key also covers a later sign-in (`docs/mcp-overrides.md:134-160`).
7. **Enable/disable:** **yes, without deletion** — admin-API tombstones: `POST /api/admin/config/:principalType/:principalId/fields/tombstone` with `{ "fieldPath": "mcpServers.<name>" }` hides a server for those principals; `DELETE …/fields?fieldPath=…` restores it. stdio servers and a user's own servers are never hidden (`docs/mcp-overrides.md:9-11, 56-62`).
8. **Repair:** strict schema — unknown keys are rejected, logging the full issue list and exiting 1 unless `CONFIG_BYPASS_VALIDATION=true` (`behaviours.md:14`); `POST /api/admin/config/reload` answers 422 `CONFIG_RELOAD_INVALID` with the location of each issue and the process keeps its last good configuration (`docs/mcp-overrides.md:96-99`).
**Verdict: FILE + API** (the tombstone API is the org-scoping channel).

## 36. Open WebUI

1. **Registration:** **not established.** No MCP registration path appears in the cited source files (`backend/open_webui/env.py`, `backend/open_webui/config.py`); `TOOL_SERVER_CONNECTIONS` (JSON env) covers tool servers, not verified as the MCP channel (`behaviours.md:24-25`). Checked: the full behaviours.md, `software.40-sources.md:173-177`.
2-4. Unknown for MCP.
5. **Custom setup:** yes (not MCP): `OPENAI_API_BASE_URLS`/`OPENAI_API_KEYS` env — semicolon split, an empty element becomes the OpenAI default, keys aligned positionally, a mismatch silently yields no key (`behaviours.md:21-23`).
6. **Auth:** the env keys above (`OPENAI_API_KEYS`), or UI-managed provider credentials.
8. **Repair:** malformed JSON env configs log a warning and fall back to a default, never abort startup (`behaviours.md:24`).
**Verdict: UNKNOWN for MCP.**

## 37. AnythingLLM

1. **Registration:** **not established.** No MCP server-registration rows; the only MCP reference is the ApiKey scope (`mcp`, instance-wide) (`behaviours.md:36`). Checked: the full behaviours.md, `software.40-sources.md:179-183`.
2-4. Unknown for MCP.
5. **Custom setup:** yes (not MCP): `LLM_PROVIDER='generic-openai'` with `GENERIC_OPEN_AI_BASE_PATH`, `GENERIC_OPEN_AI_MODEL_PREF`, `GENERIC_OPEN_AI_API_KEY`, `GENERIC_OPEN_AI_CUSTOM_HEADERS` (CSV `Name:value`) (`behaviours.md:31-32`).
6. **Auth:** env keys / UI-managed providers; bearer keys in the `api_keys` table (`behaviours.md:36-38`).
8. **Repair:** a typo'd numeric env silently becomes the default (`behaviours.md:26, 34`); an invalid API-key scope list is an error rather than full access (`behaviours.md:36`).
**Verdict: UNKNOWN for MCP.**

## 38. Jan

1. **Registration:** `mcp_config.json` in the Jan data folder — the same file Jan Desktop reads, "so servers you configured in the app are available in the terminal with nothing further to do" (`janhq/jan/docs/src/pages/docs/agent/mcp.mdx:14-16`; `JAN_DATA_FILES` includes `mcp_config.json` — `behaviours.md:39`, `src-tauri/src/core/app/constants.rs`). CLI: `jan cli mcp add files --command npx --arg -y --arg my-mcp`, `jan cli mcp list`, `jan cli mcp remove` (mcp.mdx:135-139). Console `/mcp`: Space toggles the highlighted server, `a`/`e`/`d` add/edit/remove, and a newly added server **defaults to inactive** (persisted but not connected) (mcp.mdx:63-88).
2. **Transports:** stdio + remote http/sse (`url`); OAuth with provider-metadata discovery, dynamic client registration, auth-code + PKCE, loopback redirect, 5-minute wait, URL printed before waiting so a headless session can still finish (mcp.mdx:110-114).
3. **Scope:** one machine-wide file; per-project `[tools]` policy in `agent.toml` gates which MCP tools may run (mcp.mdx:187-201).
4. **Plugin mechanism:** an `extensions` subdir exists in the data layout (`behaviours.md:39`); no marketplace documented.
5. **Custom setup:** yes: `~/.jan/config.toml` `[providers.<name>]` tables (`api_key`, `base_url`, `models[]`, `api_type`, `headers` sent on every request) plus per-project `agent.toml [provider]` (project wins) (`behaviours.md:12-14`).
6. **Auth:** per-server `env{}`, applied last; a stdio server inherits Jan's environment **minus** Jan's own gateway credentials (`JAN_API_KEY`, `JAN_CUSTOM_HEADERS`, the provider's `<PROVIDER>_API_KEY`, `OTEL_EXPORTER_OTLP_*HEADERS`) (mcp.mdx:53-59). OAuth tokens go to the sibling `mcp_oauth.json` at `0600` — deliberately **not** in `mcp_config.json`; changing a server's `url` invalidates its tokens; removing a server clears them (mcp.mdx:120-133). A hand-set `Authorization` header wins and OAuth is never attempted (mcp.mdx:132-133).
7. **Enable/disable:** **yes** — `/mcp` Space toggles; "A newly added server defaults to inactive, so it is persisted but not connected until you toggle it on"; `jan cli mcp` toggle headlessly; `Clear authentication` disables credentials while leaving the server enabled (mcp.mdx:85-88, 102-103).
8. **Repair:** a server that fails to come up is reported in the transcript with the reason (`MCP: failed to connect to 'fetch': connection closed: initialize response`) and **the turn goes on without it**; a server that starts but never answers is given up on after `mcpSettings.toolCallTimeoutSeconds` (30 s default, set in `mcp_config.json`); if a connected server later fails to list tools, Jan advertises its **last known tools** instead of dropping it for that turn (mcp.mdx:26-49).
**Verdict: FILE + CLI.**

## 39. Msty

1. **Registration:** Toolbox → Tools → **Add New Tool** (name), then **HTTP** (server URL + auth: bearer token or OAuth) or **STDIO / JSON** (paste the server's command configuration); **Test tool** then **Save**. "MCP servers are stored in the app, not in a `mcp.json`-style file the bridge can write" (`behaviours.md:87`; docs.msty.ai/studio/v3/toolbox/tools).
2. **Transports:** HTTP + STDIO (`behaviours.md:87`).
3. **Scope:** app-held; state portability is export/import zips, not files the bridge can write (`behaviours.md:80`).
4. **Plugin mechanism:** none documented for MCP.
5. **Custom setup:** yes (not MCP): Settings > Model Providers > Add Provider → "OpenAI-compatible" → inference endpoint (many end in `/v1`) + API key → Fetch Models or Add Custom Model (`behaviours.md:95`); plus external Ollama/LM Studio servers, Msty Nexus (device-code OAuth), and the Vibe CLI Proxy for coding-assistant accounts (`behaviours.md:96-98`).
6. **Auth:** in-app credential forms (bearer token or OAuth per tool); provider keys per connection, rotatable without losing model selection (`behaviours.md:68, 87`).
7. **Enable/disable:** tools become callable only via a toolset, then a toolset selection in the conversation — two-step (`behaviours.md:88`); a configured provider can be hidden from the model selector (`behaviours.md:70`).
8. **Repair:** "Its command and dependencies must be available on the desktop" — a missing binary surfaces as a tool-connection failure (`behaviours.md:89`).
**Verdict: MARKETPLACE-GUI** (genuine uniqueness: no file-shaped MCP store).

## 40. Cherry Studio

1. **Registration:** **not established.** behaviours.md records "MCP config / `mcp.json` handling was not read" (`behaviours.md:53`); the provider/model store is SQLite (`user_provider`/`user_model` tables under `CHERRY_HOME = ~/.cherrystudio` / Electron userData) (`behaviours.md:16-31`).
2-4. Unknown for MCP.
5. **Custom setup:** yes in principle: a provider row needs either a `presetProviderId` or full endpoint config (apiHost, apiKeys array) — a DB write, not a file (`behaviours.md:16, 24`); a written provider row **starts disabled** (`user_provider.isEnabled` defaults false — `behaviours.md:20`).
6. **Auth:** `apiKeys[]` / `authConfig` in the DB row.
8. **Repair:** a malformed `CS_DEV_USER_DATA_SUFFIX` aborts startup rather than merging an isolated profile into the shared one (`behaviours.md:32-33`).
**Verdict: UNKNOWN** (what was checked: the full behaviours.md — MCP explicitly out of scope there — plus the sources inventory row; the on-disk store is SQLite, so a FILE verdict is unlikely but unverified).

## 41. Chatbox

1. **Registration:** `settings.mcp.servers[]` plus `settings.mcp.enabledBuiltinServers[]` in the settings store, persisted to `<userData>/config.json` (electron-store) — verified in-repo: `useMcpSettings` and the MCP settings panel read/write `mcp.servers` / `mcp.enabledBuiltinServers` (`chatboxai/chatbox src/renderer/components/InputBox/AgentModePanel.tsx:254-259, 887-916`); migrations retire builtin ids (`'sequentialthinking'` v5, `'edgeone-pages'` v6) from `enabledBuiltinServers` (`behaviours.md:32`).
2. **Transports:** not fully verified per entry (the panel supports HTTP and STDIO servers; builtin servers are premium-gated — AgentModePanel.tsx:892-899).
3. **Scope:** user-global (the Electron userData config.json); no project scope documented.
4. **Plugin mechanism:** none — builtin MCP servers ship in the app, premium-gated.
5. **Custom setup:** yes: `settings.providers` record (`apiKey`/`apiHost` per provider) + per-model settings with documented precedence over provider facts (`behaviours.md:40, 42`).
6. **Auth:** per-server fields inside the settings blob (keys ride in config.json — encryption not established).
7. **Enable/disable:** **yes** — `enabled` per server via `useToggleMCPServer` (AgentModePanel.tsx:258-259, 907-915).
8. **Repair:** `electron-store` `clearInvalidConfig: true` — an unparseable config is cleared and repopulated from defaults; on startup `config.json is invalid.` triggers a walk of the `config-backup-*` files newest-first, and the first valid backup is copied over the broken file (`use backup: <path>`); the startup validity check is JSON parseability only (`behaviours.md:16-19`).
**Verdict: FILE.**

## 42. Crush — see §1 (covered as client #1).

## 43. Goose

*(Goose was fully researched in the first pass — its `behaviours.md` carries a dedicated "MCP / extension registration" section — and is written here so all 42 folders are covered.)*

1. **Registration:** goose's own MCP client registration is the `extensions:` block of `config.yaml` — "A new MCP server is a YAML edit, not a separate file to write" (`behaviours.md:84`; `documentation/docs/guides/config-files.md:131-147`). Config chain: `/etc/goose/config.yaml` → `GOOSE_ADDITIONAL_CONFIG_FILES` entries → `<config_dir>/config.yaml` (`~/.config/goose` on Linux/macOS; `GOOSE_PATH_ROOT` relocates everything; XDG is **not** used) (`behaviours.md:21-25`). Per-extension fields: `bundled`, `display_name`, `enabled`, `name`, `timeout` (seconds), `type`, `available_tools` (empty = all tools).
2. **Transports:** `builtin`, `platform`, `stdio`, `streamable_http` — **"SSE is not supported; migrate old SSE configurations to `streamable_http`"** (`behaviours.md:85`). stdio shape `cmd` + `args` + `env_keys` + `envs`; streamable_http shape `uri` + `headers` + `env_keys` + `envs` (`behaviours.md:87-88`).
3. **Scope:** user-global config chain (system → operator → user); env beats file (exact key match, UPPERCASE) (`behaviours.md:23`); `GOOSE_PROVIDER`/`GOOSE_MODEL`/`GOOSE_PROVIDER__HOST`/`GOOSE_PROVIDER__API_KEY` override per process (`behaviours.md:26-27`).
4. **Plugin mechanism:** extensions are the plugin unit — installed as YAML entries, Desktop extension links (gated by the `GOOSE_ALLOWLIST` URL allowlist), or the Desktop GUI gallery (`behaviours.md:84, 91`).
5. **Custom setup:** yes, four documented channels, all reaching any provider: declarative provider config files, `GOOSE_PROVIDER__HOST`/`__API_KEY`/`__TYPE` env, secrets precedence env → keyring → `~/.config/goose/secrets.yaml` (keyring disable `GOOSE_DISABLE_KEYRING`), and `${VAR}`/`required: true` resolution in declarative providers (`behaviours.md:28, 76-77, 93`).
6. **Auth:** `env_keys`/`envs` per extension (explicit env passing), `headers` on remote extensions; secrets precedence env → keyring → `secrets.yaml`; a GUI-launched goose inherits none of the shell's exports, so the writer emits env names the shell rc files export or `auth.command` (`behaviours.md:28, 78, 87-88`).
7. **Enable/disable:** `enabled` per extension and `available_tools` per extension (`behaviours.md:86`); `GOOSE_TOOL_DEFERRAL: lookup` hides MCP tool schemas until requested (`behaviours.md:89`).
8. **Repair:** an unreadable/unparseable config file logs `Failed to load config {path:?}: {error}. Skipping.` and **that layer is dropped**, the rest still load (`behaviours.md:29`); the write path treats a corrupt user file as an empty mapping (a read-modify-write can proceed from empty) (`behaviours.md:30`); a missing `${VAR}` with `required: true` fails the provider (`behaviours.md:76`).
**Verdict: FILE.**

---

# PART 2 — THE ANALYSIS THE OPERATOR ASKED FOR

## SECTION SHARED SHAPE

**The largest cluster — and the one code path that covers most clients — is the "top-level `mcpServers` map in a JSON/YAML config file" shape.** Members (21 of 42):

`claude-code` (`.mcp.json` / `~/.claude.json` / `managed-mcp.json`), `cline` (`cline_mcp_settings.json`), `roo-code` (`mcp_settings.json`), `cursor` (`~/.cursor/mcp.json` + `.cursor/mcp.json`), `windsurf` (`~/.codeium/<channel>/mcp_config.json`), `copilot-cli` (`~/.copilot/mcp-config.json` + workspace `.mcp.json`), `amazon-q` (`~/.aws/amazonq/mcp.json` + `.amazonq/mcp.json`), `gemini-cli` + `qwen-code` (`mcpServers` in `settings.json`), `kiro` (`settings/mcp.json` + agent `mcpServers`), `junie` (`.junie/mcp/mcp.json` + `~/.junie/mcp/mcp.json`), `chatbox` (`settings.mcp` in `config.json`), `amp` (`amp.mcpServers` in `settings.json`), `tabnine` (`mcp_servers.json` + settings `mcpServers`), `crush` (the `mcp` map in `crush.json` — same entry shape, different key name), `jan` (`mcp_config.json`), `sourcegraph-cody` (`cody.mcpServers` in VS Code settings), `trae` (`.trae/mcp.json`), `continue` (the `mcpServers` array in `config.yaml` plus the claude-desktop-like JSON files under `.continue/mcpServers/`), `librechat` (`mcpServers` in `librechat.yaml`), `goose` (`extensions:` in `config.yaml` — same name→arm shape, goose's own key and arm names).

The shared **entry shape** across the JSON members: a name-keyed map whose value is a discriminated union of:

- **stdio arm:** `command` (or a `command`+`args` pair), `args[]`, `env{}` (name→value; env-var references or literal secrets), optionally `cwd`, `envFile`, `timeout`, `disabled`, `autoApprove[]`.
- **remote arm:** `url` (Windsurf: `serverUrl`) + `headers{}` (Bearer or custom), or an `oauth{}` block, `timeout`.
- **per-server filter arms:** `includeTools`/`excludeTools`, `disabled_tools`/`enabled_tools`, `autoApprove`/`disabledTools`, `trust`.

The shared **scope model**: a user-global file plus (where it exists) a project file that is discovered by walking to the git root, with same-name-wins precedence and trust gating; several add a flag channel (`--mcp-config`, `--additional-mcp-config`, `-x`) at the top.

**Second cluster (10 clients) — the `… mcp add` CLI:** `claude` (`claude mcp add` / `add-json` / `add-from-claude-desktop` / `add --web`), `codex` (`codex mcp add`), `cline` (`cline mcp add`), `crush` (`mcp add` in `crushrc`), `droid` (`droid mcp add`), `kiro-cli` (`kiro-cli mcp add`), `amazon-q` (`q mcp add`), `jan` (`jan cli mcp add`), `tabnine` (`tabnine mcp add`), `cursor` (`grok mcp add`). Same UX (name + command or URL + `--env`/`--header` + a transport selector), same repair semantics (validate, then write the canonical file).

**Third cluster (3 clients) — VS Code-settings-dwelling:** `sourcegraph-cody` (`cody.mcpServers`), `amp` (`amp.mcpServers`), and the editor-settings family generally — all reducible to "write a key into the host editor's settings.json".

**Smallest common denominator for the tool:** one descriptor `{name, stdio{command,args,env} | remote{url,headers}, enabled, timeout}` × one per-client *renderer* that places it under the client's key name in the client's file format. 21 of 42 clients need only the JSON renderer.

## SECTION OUTLIERS (documented uniqueness cases, per AGENTS.md rule 6)

1. **Zed — `context_servers`, not `mcpServers`.** The only client whose top-level key differs; writing an `mcpServers`-shaped blob into Zed's settings.json is a broken connection (honcho integration doc note; `rust/docs/software/zed/behaviours.md:118`).
2. **Void — encrypted storage.** MCP state lives in the encrypted VS Code Application-storage blob (`void.settingsServiceStorageII`, `mcpUserStateOfName`); no plaintext file exists, and a decrypt failure silently resets all settings (`behaviours.md:16-21, 34`).
3. **Warp — two files, two surfaces, no project MCP.** The app reads `~/.warp/.mcp.json`, the CLI reads only `~/.warp_cli/.mcp.json`, project-scoped MCP files are invisible to the CLI, and credentials never migrate (`behaviours.md:43-44`).
4. **Goose — `extensions:`, typed entries, and no SSE.** goose's MCP client registration is not `mcpServers` but the `extensions` block with `type ∈ builtin|platform|stdio|streamable_http`; **SSE is explicitly unsupported** ("migrate old SSE configurations to `streamable_http`") and env plumbing is `env_keys`/`envs` (`behaviours.md:84-88`).
5. **Kilo Code — `type: "local" | "remote"` unions with a command array.** `command` carries command+args in one array, `env` is an alias for `environment`, `oauth` is a structured object (or `false`), and 8 config layers feed the merge (`packages/core/src/v1/config/mcp.ts`; `behaviours.md:27-34`).
6. **Codex CLI — MCP inside the provider TOML, with token refusal.** `[mcp_servers.<name>]` shares `config.toml` with `[model_providers]`; an inline `bearer_token` is **refused** (`bearer_token_env_var` only); project layers are loaded-but-disabled when untrusted and a denylist keeps provider/endpoint keys out of repos (`codex-rs/config/src/mcp_edit.rs:39-56`; `behaviours.md:20-21`).
7. **LibreChat — server-side section + admin tombstones + shared stdio.** `mcpServers` in `librechat.yaml` with an admin API that can *hide* servers per principal without deleting them; stdio servers are process-backed and shared by every user, so they can never be hidden (`LibreChat-AI/LibreChat/docs/mcp-overrides.md:9-11, 56-62`).
8. **Amp — three local channels + a workspace-approval gate + account-side definitions.** `--mcp-config` > workspace > user > skills; workspace servers need `amp mcp approve`; remote definitions live on ampcode.com behind an account API; orbs read none of the local files (`behaviours.md:90-96`).
9. **Kiro — complete-override precedence + an org IdP channel.** Agent → workspace → global with same-name **override** (not merge); a top-level `identityProvider{}` block in the user `mcp.json` only; a sandbox that wraps stdio MCP servers (`behaviours.md:32-37, 71-73`).
10. **The no-file GUI cluster — Void, JetBrains AI, Msty.** Config lives in an encrypted blob, IDE settings screens, or an app-held store; "the bridge cannot write Msty's provider list the way it writes goose's or Crush's" (`behaviours.md:87, 104-110`).
11. **The no-MCP cluster — Aider, Codeium, llm-vscode, Wave, ChatGPT-Desktop (app).** Established absence in the cited sources, documented here so it is never mistaken for a missing feature (`aider`: no rows in the cited config paths; `codeium`: full plugin tree inspected; `llm-vscode`: "no MCP surface exists in either repository"; `wave`: no MCP in the cited Go sources; `chatgpt-desktop`: "no mcp.json path, no settings page … is published").
12. **Cherry Studio / OpenHands / Open WebUI / AnythingLLM / PearAI / Copilot Chat / avante.nvim / codecompanion.nvim — unverified.** No MCP registration surface is recorded in the cited sources; each is listed with what was checked rather than guessed (`software.40.md`'s UNVERIFIED discipline: "a wrong path writes into a file that is not read").
## SECTION AUTOMATION VERDICT

One primary verdict per client. Counts: **42 documented folders = 24 FILE + 1 CLI + 3 MARKETPLACE-GUI + 0 API + 8 UNKNOWN + 5 NONE, excluding Crush (41 clients)**; with Crush included it is **25 FILE** (Crush is already FILE).

| # | Client | Verdict | Mechanism the tool would use |
|---|--------|---------|------------------------------|
| 1 | Crush | **FILE** | `mcp` map in `~/.config/crush/crush.json`; already partially implemented (`clients.rs:1514-1519` crushrc `mcp add`) |
| 2 | Claude Code | **FILE** | `.mcp.json` (project) / `~/.claude.json` (user) `mcpServers` map; CLI `claude mcp add-json` as the alternative; already partly implemented (`clients.rs:2381-2405`) |
| 3 | Codex CLI | **FILE** | `[mcp_servers.<name>]` in `~/.codex/config.toml`; CLI `codex mcp add` |
| 4 | Cline | **FILE** | `~/.cline/cline_mcp_settings.json` `mcpServers`; CLI `cline mcp add` (nested `transport` form) |
| 5 | Roo Code | **FILE** | `mcp_settings.json` in the storage dir (`{"mcpServers": {}}`) |
| 6 | Kilo Code | **FILE** | `mcp` map in `~/.config/kilo/kilo.jsonc` / project `kilo.jsonc` / `.kilo/` |
| 7 | Continue | **FILE** | `mcpServers[]` in `~/.continue/config.yaml` + `~/.continue/mcpServers/<name>.json` |
| 8 | Cursor | **FILE** | `~/.cursor/mcp.json` + `.cursor/mcp.json` `mcpServers`; marketplace one-click is the GUI path |
| 9 | Windsurf | **FILE** | `~/.codeium/<channel>/mcp_config.json` `mcpServers` (remote key `serverUrl`) |
| 10 | Zed | **FILE** | `context_servers` map in `~/.config/zed/settings.json` (per-platform paths) |
| 11 | Aider | **NONE** | no MCP surface exists (established absence) |
| 12 | Gemini CLI | **FILE** | `mcpServers` in `~/.gemini/settings.json` (+ workspace `.gemini/settings.json`) |
| 13 | Qwen Code | **FILE** | `mcpServers` in `~/.qwen/settings.json` (gemini-lineage shape) |
| 14 | Amp | **FILE** | `amp.mcpServers` in `~/.config/amp/settings.json` / `.amp/settings.json`; remote definitions need the account API (noted, not chosen) |
| 15 | Droid | **FILE** | `~/.factory/mcp.json` + `.factory/mcp.json`; CLI `droid mcp add` |
| 16 | OpenHands | **UNKNOWN** | checked: full behaviours.md + inventory rows; no MCP registration surface recorded |
| 17 | Void | **MARKETPLACE-GUI** | MCP state is in the encrypted storage blob; no file exists to write |
| 18 | PearAI | **UNKNOWN** | checked: behaviours.md stub + inventory row; schema-only verification |
| 19 | Trae | **FILE** | `.trae/mcp.json` (project, after the Enable-Project-MCP toggle); global/marketplace is GUI |
| 20 | Kiro | **FILE** | `~/.kiro/settings/mcp.json` + `.kiro/settings/mcp.json` + agent `mcpServers`; CLI `kiro-cli mcp add` |
| 21 | Copilot CLI | **FILE** | `~/.copilot/mcp-config.json` + workspace `.mcp.json`/`.github/mcp.json`; `--additional-mcp-config` flag |
| 22 | Copilot Chat | **UNKNOWN** | checked: the 177-key settings enumeration; no user-server registration key |
| 23 | Junie | **FILE** | `.junie/mcp/mcp.json` + `~/.junie/mcp/mcp.json` |
| 24 | Amazon Q | **FILE** | `~/.aws/amazonq/mcp.json` + `.amazonq/mcp.json` + agent `mcpServers`; CLI `q mcp add` |
| 25 | JetBrains AI | **MARKETPLACE-GUI** | Settings → MCP dialog; org-managed via IDE Services; no file path published |
| 26 | Sourcegraph Cody | **FILE** | `cody.mcpServers` in VS Code settings.json |
| 27 | Tabnine | **CLI** | `tabnine mcp add/list/enable/disable/remove`; files (`~/.tabnine/mcp_servers.json`) also exist |
| 28 | Codeium | **NONE** | no MCP surface in the OSS plugin sources (established absence) |
| 29 | Warp | **FILE** | `~/.warp/.mcp.json` (app) + `~/.warp_cli/.mcp.json` (CLI) |
| 30 | Wave | **NONE** | no MCP surface in the cited Go sources (established absence) |
| 31 | avante.nvim | **UNKNOWN** | checked: full behaviours.md; ACP is documented, MCP is not |
| 32 | codecompanion.nvim | **UNKNOWN** | checked: full behaviours.md; adapters/ACP documented, MCP is not |
| 33 | llm-vscode | **NONE** | "no MCP surface exists in either repository" (established absence) |
| 34 | ChatGPT-Desktop | **NONE** | no documented MCP channel for the app; partial FILE via the Codex view's `~/.codex/config.toml` |
| 35 | LibreChat | **FILE** | `mcpServers` in `librechat.yaml` (+ admin tombstone API for org scoping) |
| 36 | Open WebUI | **UNKNOWN** | checked: full behaviours.md + sources row; no MCP registration surface recorded |
| 37 | AnythingLLM | **UNKNOWN** | checked: full behaviours.md + sources row; only the ApiKey `mcp` scope appears |
| 38 | Jan | **FILE** | `mcp_config.json` in the Jan data folder; CLI `jan cli mcp add` |
| 39 | Msty | **MARKETPLACE-GUI** | Toolbox → Tools → Add New Tool; "not a `mcp.json`-style file the bridge can write" |
| 40 | Cherry Studio | **UNKNOWN** | checked: full behaviours.md ("MCP config handling was not read"); store is SQLite |
| 41 | Chatbox | **FILE** | `settings.mcp.servers[]` in the Electron `config.json` |
| 42 | Goose | **FILE** | `extensions:` block in `~/.config/goose/config.yaml` |

**Tally:** FILE 25 (24 without Crush) · CLI 1 · MARKETPLACE-GUI 3 · API 0 (Amp and LibreChat have API channels alongside their FILE paths; none *requires* an account API to install a server) · UNKNOWN 8 · NONE 5. Total 42.

## SECTION RECOMMENDED PATH

**The seam already exists and is the right home.** `rust/crates/omega-autosvc/src/clients.rs` is a registry of per-client writers (`client_writers()` at `clients.rs:1566`) that already merge provider/model config **and** MCP registration into client files today:

- crush: `mcp add omega --command <self> --args bridge --args mcp` in the crushrc block (`clients.rs:1514-1519`);
- claude: an `omega` entry merged into the settings doc's `mcpServers` map, preserving existing entries (`clients.rs:2381-2405`);
- antigravity: `mcp_config.json` with a guard that refuses a non-object `mcpServers` section (`clients.rs:2035-2080`).

The gate is already a config key (`mcp_enabled`, `omega-autosvc/src/config.rs:508, 870`), the target shapes already model per-client paths and an MCP flag (`omega-settings/src/settings.rs` — `ClaudeTarget.mcp`, `ClientTarget`, `CodexTarget`, `GooseTarget`, …), the one shared MCP instance every client joins already exists (`bridgemcp.rs`: `mcp add omega …` is an idempotent join of one server), and the write discipline (backup-and-write, preserve unknown keys, refuse malformed sections) is already implemented.

**Recommended implementation path (4 steps):**

1. **One canonical descriptor + one renderer family, owned by `omega-autosvc` (a new `mcpclients.rs` module next to `clients.rs`, reusing `backup_and_write` and `client_installed`).** The descriptor is the shared shape from SECTION SHARED SHAPE:
   `McpServerSpec { name, transport: Stdio{command, args, env} | Remote{url, headers}, enabled, timeout_s, tool_filters }`, with secrets by **env-var reference or header only** — mirroring Codex's refusal of inline `bearer_token` (`mcp_edit.rs:39-56`), which is also the tool's own safety posture (AGENTS.md rule 15: no tokens in URLs).
2. **Renderer per format family, not per client:** (a) JSON `mcpServers` map (21 clients — the renderer takes only the key name and path list); (b) Zed's `context_servers` (the same renderer with one key rename); (c) TOML `[mcp_servers]` (Codex); (d) YAML `extensions:` (Goose); (e) YAML `mcpServers` array (Continue); (f) `mcp` typed-union (Kilo); (g) crushrc `mcp add` line; (h) VS Code settings key. Each renderer is ~40 lines and is unit-tested against the vendored fixtures in `rust/configs/fixtures/` (valid/invalid pairs — the existing pattern for claude/cline/codex/continue/zed/goose/wave/etc.).
3. **CLI cluster second, and only when the binary is present** (`client_installed` already gates writes): `claude mcp add-json` (stdin keeps tokens off argv), `codex mcp add`, `droid mcp add`, `kiro-cli mcp add`, `q mcp add`, `jan cli mcp add`, `tabnine mcp add`. Prefer the file path when the file exists; prefer the CLI only for clients whose file is unverified or whose CLI is the documented channel (Tabnine).
4. **The GUI cluster gets status, not a writer:** Void (encrypted blob), JetBrains AI (IDE screens), Msty (app-held store), Trae's global/marketplace channel — the tool reports "operator action required" with the exact documented dialog to open (AGENTS.md rule 6 uniqueness, documented per client in this report).

**Smallest first slice that proves the shape:** one writer, five targets, one test family.

- Add `write_json_mcp_servers` to `client_writers()` covering **Claude (`.mcp.json`/`~/.claude.json`), Cline (`cline_mcp_settings.json`), Cursor (`~/.cursor/mcp.json` + `.cursor/mcp.json`), Windsurf (`~/.codeium/windsurf/mcp_config.json`, key `serverUrl` for remote), Continue (`~/.continue/mcpServers/omega.json`)** — five clients, one renderer, one entry: `omega` = `{command: <current_exe>, args: ["bridge","mcp"]}` (exactly the line the crushrc writer already emits at `clients.rs:1517-1519`).
- Gate: existing `cfg.mcp_enabled`; paths: existing `ClientTarget.path` config (add the five target entries to `omega-settings` settings next to the existing ones).
- Fixtures: `rust/configs/fixtures/<client>/valid.*` + `invalid.*` for the five clients, mirroring the existing fixture pattern, plus tests that (a) an existing valid file keeps its other servers, (b) a malformed file leaves the new entry skipped with the client's own repair semantics (Cline/Copilot-CLI-style per-entry skip), and (c) a non-object `mcpServers` section is refused (the antigravity guard already written at `clients.rs:2040-2041`).
- That single slice demonstrates the universal mechanism (one descriptor → N renderers), covers the 5 most common clients, and leaves the remaining 16 FILE clients as table entries, not code.

**Cross-cutting client facts the writers must honor** (all cited above): workspace/project files need the folder trusted (gemini-cli, zed, copilot-cli, junie, kiro, claude-code) — the writer should default to the **user-global** file and only touch project files when the operator asks; same-name-wins precedence means the writer must merge, never replace; several clients refuse a project file from choosing credentials/commands (Codex's `PROJECT_LOCAL_CONFIG_DENYLIST`); enable-without-delete is a first-class per-server flag almost everywhere (`disabled`, `enabled`, the enablement file in Tabnine, the tombstone API in LibreChat), so the tool's removal path should set the flag rather than delete when the operator says "disable".

## Document notes

- **Folder count:** `rust/docs/software/` contains 42 folders; the operator's instruction and `rust/configs/software.40.md` say 41 clients. The extra folder is `crush/` (this analysis' own runtime, listed in the docs index too). This report covers all 42; verdict counts are stated both ways.
- **Section numbering:** PART 1 sections 1-41 follow the README/docs order with Crush pulled to §1; §42 restates Crush; **Goose is §43** (it was researched in the first pass and written last so all 42 folders are covered). In the SECTION AUTOMATION VERDICT table, Goose is the last row (42) — the row numbers are positional, not section numbers.
- **What was checked for each UNKNOWN** is stated inside that client's section (Aider/Codeium/llm-vscode/Wave/ChatGPT-Desktop are `NONE` — established absence — not `UNKNOWN`; the distinction is deliberate per AGENTS.md rule 6).
- Sources on disk: all 42 `rust/docs/software/*/behaviours.md` (4 206 lines), the 9 vendored checkouts under `repos-src/`, `rust/configs/software.40.md`, `rust/configs/software.40-sources.md`, `rust/configs/fixtures/`, and the tool's own writer surface (`rust/crates/omega-autosvc/src/clients.rs`, `rust/crates/omega-settings/src/settings.rs`, `rust/crates/omega-autosvc/src/bridgemcp.rs`). Sources off disk: public GitHub via Sourcegraph (charmbracelet/crush, openai/codex, google-gemini/gemini-cli, LibreChat-AI/LibreChat, janhq/jan, chatboxai/chatbox, anthropics/claude-code changelog).
- No client file outside this report was read-modified; no build or install was run.
