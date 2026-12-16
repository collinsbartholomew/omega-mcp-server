# Copilot CLI — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** the agentic GitHub Copilot CLI (`@github/copilot`
1.0.125 / `github.com/github/copilot-cli`, docs + changelog + npm artifacts read
2026-12-14 — see `status-codes.md`), not the presumed `gh` wrapper and not the
Copilot Chat VS Code extension (documented in `rust/docs/software/copilot-chat/`).

## Config-resolution precedence

Settings resolve in this documented order (later overrides earlier):

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| 7-layer settings cascade | Built-in defaults → MDM managed settings → user settings (`~/.copilot/settings.json`) → repository settings (`.github/copilot/settings.json`) → local settings (`.github/copilot/settings.local.json`) → environment variables → command-line flags. | Any writer must respect the full chain; a flag always beats a repo file, a repo file beats user settings. | docs `reference/copilot-cli-reference/cli-config-dir-reference.md` §Configuration file settings (numbered list, verbatim order). |
| MDM exceptions | For `permissions.disableBypassPermissionsMode` an MDM `"disable"` always wins; managed `sandbox` values set a **floor** you cannot relax; `sandbox.failIfUnavailable` is admin-only; `strictPluginOnlyCustomization` restrictions cannot be relaxed by user/repo/local settings. | A user file cannot loosen a policy floor — a writer that mirrors only user settings under-reports the effective config. | same section. |
| MDM/server per-key resolution | MDM and server-managed settings are resolved **per key**: MDM wins for keys it sets, the server fills unset keys. Long-running sessions re-fetch and re-apply managed settings **hourly**. | Mid-session policy changes take effect without restart. | same, §MDM managed settings. |
| Cross-tool repo settings | The CLI also reads `.claude/settings.json` and `.claude/settings.local.json` for the shared cross-tool subset (`companyAnnouncements`, `disableAllHooks`, `enabledPlugins`, `extraKnownMarketplaces`, `hooks`). | A Claude-style repo file can change CLI behaviour. | same section note. |
| Repo settings fail-closed | Only the documented key set is repo-overridable; every other key is **silently ignored**. Merge policies are directional: `deniedUrls`/`disabledMcpServers`/`disabledSkills` are unions (repo can add, never remove); `respectGitignore` is tighten-only; `model`/`effortLevel`/`contextTier` replace. | Union keys accumulate; a repo cannot weaken a user restriction. | same, §Repository settings table. |
| `model`/`effortLevel`/`contextTier` overrides need trust | Those repo overrides apply only when the working directory is trusted. | In an untrusted folder the user's model choice stands. | same section. |
| Config directory resolution | `~/.copilot` by default; `COPILOT_HOME` replaces the **entire** path; `--config-dir=DIRECTORY` is the deprecated legacy override (documented precedence for `permissions-config.json`: `--config-dir` → `COPILOT_HOME` → default; only the first match loads). | Existing config/sessions/plugins do not follow `COPILOT_HOME`. | same, §Changing the location + §File location. |
| Cache directory is separate | Cache (marketplace caches, auto-update packages, ephemeral data) follows platform conventions and ignores `COPILOT_HOME`: macOS `~/Library/Caches/copilot`, Linux `$XDG_CACHE_HOME/copilot` or `~/.cache/copilot`, Windows `%LOCALAPPDATA%/copilot`; override with `COPILOT_CACHE_HOME`. | Deleting the cache directory never deletes config or sessions. | same section. |
| XDG migration | Previous XDG-based configuration locations are migrated to `~/.copilot` at startup when `COPILOT_HOME` isn't set. | First launch on an old install moves files; don't assume a pristine layout. | same, permissions-config §Location keys note. |
| Legacy permissions file | Older builds used an extensionless `permissions-config`; if the `.json` file is absent but the legacy file exists it is still honored. | Read legacy shape when writing permissions back-compat. | same, §File location note. |
| BYOK precedence | `providers.json` (default `~/.copilot/providers.json`, override `COPILOT_PROVIDERS_CONFIG`) **takes precedence over** the legacy `COPILOT_PROVIDER_*` environment variables when it declares any provider or model. | A writer that only writes env vars is overridden by the file. | same, §providers.json. |
| Auth credential precedence | `COPILOT_GITHUB_TOKEN` → `GH_TOKEN` → `GITHUB_TOKEN` → saved OAuth token (keychain service `copilot-cli`, or plaintext `~/.copilot/config.json` when no keychain). An env token silently overrides a saved `/login`; exception: in Codespaces a `ghu_`/`ghs_`-prefixed `GITHUB_TOKEN` does not beat a stored login. | Credential selection is invisible from the config file — check env first when diagnosing "wrong account". | docs `how-tos/copilot-cli/set-up-copilot-cli/authenticate-copilot-cli.md` §How Copilot CLI stores credentials (numbered list). |
| Host resolution | `copilot login --host` defaults: `COPILOT_GH_HOST` → `GH_HOST` → `https://github.com`. | Enterprise-cloud (data-residency) auth can be pinned independently of `gh`. | docs `cli-command-reference.md` §`copilot login` options. |
| Custom instructions combine | All custom-instruction files now **combine** instead of using priority-based fallbacks. | Every discovered instruction file is in context; there is no "winner". | docs `concepts/copilot-surfaces/copilot-cli.md` §Customizing. |
| MCP loading priority (highest→lowest) | `--additional-mcp-config` → plugin-provided servers → workspace `.mcp.json`/`.github/mcp.json` (loaded from the working directory upward to the Git root; requires the folder to be trusted) → `~/.copilot/mcp-config.json`. Same-name conflicts: higher priority wins. | Project config beats user config for same-named servers. | docs `cli-command-reference.md` §MCP server loading priority. |
| Agent vs. personal precedence (agents) | A personal agent (`~/.copilot/agents/*.agent.md`) beats a project-level agent with the same **ID** (filename); the `name` frontmatter does not control dedup, so same-name/different-ID agents both load. | Dedup is by ID, not display name. | docs `cli-config-dir-reference.md` §agents/. |
| Skill precedence | Project-level skills take precedence over personal skills (`~/.copilot/skills/<name>/SKILL.md`) sharing the same name; `skillDirectories`/`ignoredSkillsLocations` add/remove search paths. | A project can shadow a personal skill. | same, §skills/ + settings rows. |
| Plugin scoping | A plugin enabled only through a repo's `enabledPlugins` auto-installs in that repo but stays disabled globally; leaving the repo tears down its MCP server and deactivates its agents/skills for the session. | Plugin lifecycle is per-repository. | same, §Repository settings note. |
| Marketplace collisions | On a same-name marketplace collision: first-party marketplace wins, then a managed entry (which *replaces* the whole same-named user entry — including removing the user's `autoUpdate` opt-in), then the user's entry. | Managed config can silently drop a user opt-in. | docs `cli-config-dir-reference.md` `extraKnownMarketplaces` row. |

## Malformed-config behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| settings.json fails to read/parse/validate | Invalid values are **ignored** and a startup warning is shown on the timeline; details via `/settings` → **Problems** under **Maintenance** or `/config problems`; Enter opens the list, Ctrl+E opens the source file. | The CLI still starts with the valid subset — a wrapper must not treat the warning as a startup failure. | docs `cli-config-dir-reference.md` §settings.json. |
| Unknown top-level key in settings.json | Listed in **Problems** only (not the timeline, not stderr); `$schema` is tolerated and never reported. | Typos are silent on stderr; check `/config problems` in automation transcripts. | same. |
| settings.json symlink | `/settings` writes follow the symlink and update its target instead of replacing it with a regular file. | Dotfile-synced settings survive writes. | same. |
| Stale user settings in `config.json` | Any user settings left in `~/.copilot/config.json` are **ignored** — that file now holds only internal state (auth, installed plugins, trusted folders). | A legacy writer targeting `config.json` has no effect. | same, §config.json note. |
| permissions-config.json | Must be a JSON object; unknown fields may be ignored and removed by later writes; entries whose location path no longer exists are automatically removed; editing it while a session runs may cause unexpected behaviour. | Rewrite the whole file with schema-valid entries only. | same, §permissions-config.json + §Schema. |
| permissions-config directory entries | Each must be an absolute, non-empty, accessible directory; symlinks are resolved before comparison; UNC paths blocked unless extended-length local; case-insensitive on Windows, case-sensitive elsewhere; inapplicable entries are logged and skipped. | A bad entry degrades one rule, not the file. | same, §Directory matching. |
| Managed settings file security (POSIX) | File-based managed settings that are symlinks, not owned by root, or world-writable are **rejected**. | A shared-HOME admin setup fails closed. | same, §MDM managed settings sources note. |
| Managed `model` key shape | Older configs nesting `permissions.model` still work (runtime falls back when top-level `model` is absent). | Accept both shapes when reading; write top-level. | same, §File format note. |
| `.github/allowed_models.txt` | Invalid file → error before running; re-evaluated on `/cd`. `fallback:` must appear exactly once, must be an exact ID (not glob), and must itself match a configured glob; `!negation` unsupported. | No model runs while the allowlist is invalid. | same, §Repository-level models allowlist. |
| Workspace MCP config | An invalid server entry is skipped with `Warning: workspace MCP config "<path>": <message>` per entry; valid siblings keep loading; unreadable files or invalid top-level structure are ignored. | Partial validity is the norm for MCP files. | docs `cli-command-reference.md` §MCP server loading priority. |
| Enterprise MCP allowlist | Fail-closed: if the evaluate endpoint is unreachable/errors, non-default servers are **blocked** until verified; blocked servers print `MCP server "SERVER-NAME" was blocked by your enterprise "ENTERPRISE-NAME".` Built-in default servers are exempt. | Network failure to the policy endpoint removes your servers. | same, §Enterprise MCP allowlist. |
| `--mode`/`--plan` pairing | `--plan` cannot combine with `--autopilot`; any `--plan --mode MODE` other than `autopilot` is rejected. | Bad flag combos are startup failures. | docs `cli-command-reference.md` `--mode`/`--plan` rows. |
| `--max-autopilot-continues` | Non-negative integer only; `NaN`, negative, fractional, or scientific-notation values are rejected (default 5). | Validate before passing. | same, `--max-autopilot-continues` row. |
| `--session-id` | Resumes if an existing session/task matches; creates a new session **only** when the value is a valid UUID; names and ID prefixes never create. | Don't combine with `--resume`/`--continue`/`--connect` (they compete). | same, `--session-id` row. |
| `--add-dir` / `--plugin-dir` / `@file` | Must be existing (directory for `--add-dir`); relative paths resolve against the session working directory (`--resume`/`--worktree`/`-C`), regardless of option order; failures are immediate and mode-independent. | Resolve paths before launch, not inside the prompt. | same, `--add-dir=PATH` row. |
| `--extension-sdk-path` | Invalid paths fall back to the bundled `@github/copilot-sdk`. | Silent fallback; test overrides may not take effect. | same, `--extension-sdk-path` row. |

## Timeouts and limits

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Background-task wait timeout | `COPILOT_TASK_WAIT_TIMEOUT_SECONDS` — max seconds `-p` (and `-p --autopilot`) waits for pending background agents or shell commands before exiting: default `600`; `0` exits immediately without waiting. | A `-p` run can take 10 minutes past the model's last token. | docs `cli-command-reference.md` §Environment variables. |
| MCP sign-in renewal (Entra) | Stalled MCP sign-in renewals for Microsoft Entra time out after **45 seconds** instead of blocking later sign-in attempts for the same server. | One stuck OAuth server cannot wedge the session. | changelog 1.0.125: "Stalled MCP sign-in renewals for Microsoft Entra time out after 45 seconds…". |
| MCP tool-call waits | MCP tool calls no longer hang indefinitely while waiting for a server to start, restart, or reauthorize; stalled waits time out and cancellation takes effect promptly. | Tool timeouts are enforced, not infinite. | changelog 1.0.125 entry. |
| AI Credits session limit (soft) | `--max-ai-credits=N` / `/limits set max-ai-credits N` (min 30): at **90%** of the limit the next model call is a final response without tools (interactive prompts first); at the limit the agent stops cleanly. Soft = an in-progress response completes, so actual usage may slightly exceed the number. | Cost-capped runs can end mid-task with success-looking output. | docs `how-tos/copilot-cli/use-copilot-cli/set-session-limit.md`. |
| Usage-limit warnings | Warnings at 50% and 95% of capacity; weekly-limit warnings at 75% and 90%. | Early notice before a hard stop. | changelog 1.0.33 (2026-04-20) and an earlier weekly-warning entry (same release series). |
| statusLine refresh | Optional `refreshInterval` (1–2147483 s) re-runs the command on a timer; otherwise refresh-on-change only. | A hung status script does not block the session. | docs `cli-config-dir-reference.md` `statusLine` row. |
| Managed-settings refresh | Hourly re-fetch/re-apply in long-running sessions. | Policy lag is ≤1h. | same, §MDM managed settings. |
| OOM bias (Linux) | `COPILOT_CHILD_OOM_SCORE_ADJ` sets the `oom_score_adj` bias on spawned shell command trees (default `300`; range −1000–1000; `off` disables) so the OOM killer reaps runaway builds first. | The CLI survives its own child processes. | docs `cli-command-reference.md` §Environment variables. |
| Large tool output cap | `COPILOT_LARGE_OUTPUT_THRESHOLD_BYTES` — max UTF-8 size for tool output returned directly to the model; default `20480` (20 KiB). | Above the cap, output is not handed to the model verbatim. | same. |
| Command history | `commandHistoryMaxSize` 1–1000, default 50 (input history + Ctrl+R reverse search). | Bounded memory. | docs `cli-config-dir-reference.md` `commandHistoryMaxSize` row. |
| Subagent concurrency | `subagents.maxConcurrency` (plan-based; capped at 32) and `subagents.maxDepth` (default 6, capped 256) — honored only for usage-based billing plans; env overrides `COPILOT_SUBAGENT_MAX_CONCURRENT` (default 32, range 1–256) and `COPILOT_SUBAGENT_MAX_DEPTH` (default 4, range 1–128). | Note the documented default mismatch between the settings key (6) and its env override (4); the env ranges also differ from the setting caps — a writer must not assume one source of truth. | docs `cli-config-dir-reference.md` `subagents.maxConcurrency`/`subagents.maxDepth` rows vs `cli-command-reference.md` §Environment variables. |

## Concurrency and parallelism

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Multiple sessions | Sidebar hosts several sessions; `/exit` closes the current session and foregrounds the newest remaining one (quits only when it's the last); `/exit print` always tears down the CLI and offers a transcript dump; `/exit`/`/quit` can be queued with Ctrl+Q mid-turn. | One process, many concurrent sessions; shutdown is last-session-out. | docs `cli-command-reference.md` `/exit`,`/quit` row; docs `how-tos/copilot-cli/use-copilot-cli/work-with-multiple-sessions.md` §Stopping a session. |
| Fleet mode | `--fleet` (or a leading `/fleet` prompt) runs parallel subagent orchestration; requires a prompt from `-i`/`-p`/piped stdin and has no effect on its own. | Fan-out work is explicit, never implicit. | docs `cli-command-reference.md` `--fleet` row. |
| Autopilot continuations | `--max-autopilot-continues=COUNT` (default 5) caps automatic continuations outside an active autopilot objective; autopilot otherwise keeps working until `task_complete`. | Bounded autonomous loops. | docs `cli-command-reference.md` `--autopilot`/`--max-autopilot-continues` rows. |
| Subagent cap semantics | `maxConcurrency`/`maxDepth` honored only for usage-based billing users; ignored on other plans. | Plan type gates parallelism. | docs `cli-config-dir-reference.md` subagents rows. |
| Enqueued messages | Follow-up messages can be sent while Copilot is thinking; they queue and run after the current response. | No request is dropped by steering. | docs `concepts/copilot-surfaces/copilot-cli.md` §Steering the conversation. |

## Rate-limit and quota behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| `continueOnAutoMode` | Default `false`. When `true`: automatically switch to auto mode and retry on a per-model, weekly, or integration rate limit, and on Copilot rate-limit errors **without** a specific code. Does **not** apply to global rate limits or BYOK providers. | Distinguishes switchable limits from hard ones — routing must not auto-switch on a global limit. | docs `cli-config-dir-reference.md` `continueOnAutoMode` row; changelog 1.0.122 correction ("…a Copilot rate limit without a specific code also switches to auto mode") + `copilot help config` fix (same release). |
| Queued-message survival | Rate-limited sessions pause queued messages and automatically retry instead of dropping them (since 1.0.32). | A limit is a wait, not a failure, for queued work. | changelog 1.0.32 (2026-04-17). |
| Retry-after behaviour | Rate-limit errors show retry timing in user-friendly messages; resets ≥24h away are rendered in local time (since 1.0.121); reset times honour a colon-prefixed or file-path `TZ` on Unix for quota displays. | Parse the human message, not an HTTP header, on this path. | changelog 1.0.32/1.0.121 + quota-timezone entry. |
| WebSocket quota errors | Quota/spending-limit errors on the WebSocket path are reported **without** retrying them as server failures (1.0.107). | A quota stop is final; a 5xx is retryable — different classes. | changelog 1.0.107 (2026-11-06). |
| Attachment preservation | Binary attachments are kept intact when retrying after rate limits. | Retry is transparent for payloads. | changelog 1.0.107. |
| Fusion fallback on rate limit | When a rate limit switches the session to Copilot Fusion, `--blind` keeps the model hidden. | UI-level identity of the fallback is suppressed. | changelog 1.0.122 (2026-12-07). |
| Additional-spend budget | Launch shows the pay-as-you-go additional-usage budget; it refreshes after a request is rejected for hitting the spend limit, and a friendly message appears when the additional usage limit is reached. | Spend-limit rejections are first-class states. | changelog 1.0.64 (2026-06-23). |
| Quota display | `/usage` shows session and weekly quota progress bars; remaining requests shown as a rounded percentage; Free users see correct remaining usage; footer `/statusline` `quota` item is off by default, `ai-used` on. | Cost telemetry is per-session. | changelog 0.0.407 area + `copilot help billing` entry. |

## Streaming and output

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| `stream` setting / `--stream=MODE` | Default `on`; `--stream off` disables progressive rendering (waits for the full response). | A non-streaming consumer can opt out explicitly. | docs `cli-config-dir-reference.md` `stream` row; `cli-command-reference.md` `--stream` row. |
| `--output-format=json` | Emits JSONL (one JSON object per line); prompt mode emits a **final result record with an exit status even when a run fails early**. | A JSON consumer gets the exit status without parsing stderr. | docs `cli-command-reference.md` `--output-format` row; changelog 1.0.109 (2026-11-10). |
| Interrupted runs in JSON | Interrupted prompt-mode runs return non-zero exit status in **both** process and JSON output. | Consistent failure signalling. | changelog 1.0.107 (2026-11-06). |
| `-s`/`--silent` | Outputs only the agent response (no usage statistics) — the documented capture mode for scripting. | Clean stdout for pipelines. | docs `cli-command-reference.md` `-s, --silent` row. |
| Stream stall on Anthropic | Claude responses finish promptly once the model is done, even if the server keeps the stream open. | A long-lived idle stream is not a hang. | changelog 1.0.125: "Claude responses finish promptly once the model is done…". |
| HTTP/2 opt-in | `COPILOT_ENABLE_HTTP2=1|true` opts into HTTP/2 transport; HTTP/1.1 is the default. | Interop escape hatch. | docs `cli-command-reference.md` §Environment variables. |

## Session and state handling

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| State directory contents | `~/.copilot/session-state/<session-id>/` holds `events.jsonl` + workspace artifacts (plans, checkpoints, tracked files); `command-history-state/` for Ctrl+R; `session-store.db` (SQLite) for cross-session data (checkpoint indexing/search); `logs/process-{timestamp}-{pid}.log` per session. | Resume and search are local-file-based. | docs `cli-config-dir-reference.md` §session-state/ §logs/ §session-store.db. |
| Resume selectors | `--resume[=VALUE]` (ID, ID prefix, or exact case-insensitive name; falls back to the auto-generated summary when no name matches), `--continue` (most recent for repo+branch → repo → cwd → global), `--connect[=SESSION-ID]` (remote), `--session-id ID` (exact). | Each selector resolves differently; `--resume`/`--continue`/`--connect` conflict pairwise. | docs `cli-command-reference.md` option rows. |
| Non-TTY resume | Bare `--resume` needs a TTY picker; under `-p`, a non-TTY `-i`, or piped stdin with multiple sessions it **exits with an error** rather than starting a new session. | Automation must pass an explicit ID. | same, `-r, --resume` row. |
| Interrupted-session restore | Opt-in via `COPILOT_ENABLE_INTERRUPTED_SESSION_RESTORE=1` while the startup dialog is reworked; a session mid-turn automatically resumes its work once restored. | Off by default — a crashed agent does not silently continue. | docs `cli-command-reference.md` §Restoring an interrupted session. |
| Session sync | `remoteExport` (default `true`) syncs session history to the account when available; `--sync-session[=on|off]` overrides per run; syncing is **refused** when the org's cloud session-storage policy is off or undeterminable; `remoteSessions` (default `false`) controls remote control, a separate feature. | Deleting `session-state/` does not delete synced data; `/session delete` → "Delete local and synced data" does. | docs `cli-config-dir-reference.md` §session-state/ + `remoteExport`/`remoteSessions` rows. |
| Sharing | `--share=PATH` (default `./copilot-session-<ID>.md`) or `--share-gist` after a programmatic session; gists unavailable to EMUs and `*.ghe.com`; a failed export exits non-zero (1.0.71). | Export failure is a run failure. | docs `automate-copilot-cli/run-cli-programmatically.md`; changelog 1.0.71 (2026-07-16). |
| Context management | Auto-compaction as the context limit approaches; `/compact` (manual; Esc cancels); `/context` shows the token-usage breakdown; 1M-token context tier and reasoning levels cost more credits. | Long sessions self-manage; no manual pagination. | docs `concepts/copilot-surfaces/copilot-cli.md` §Automatic context management + §Model usage. |
| BYOK reasoning tokens | `COPILOT_STRIP_REASONING_ON_RESUME` defaults to stripping BYOK reasoning tokens on resume; set `0`/`false` to keep them. | Resumed BYOK sessions lose reasoning blocks by default. | docs `cli-command-reference.md` §Environment variables. |
| Model choice persistence | A `/model` choice takes effect immediately when idle (or at turn end), persists across resume of that session, and does not affect other sessions; `--model` beats a custom agent's model unless the agent sets `model-policy: required`. | Per-session model state is durable. | docs `how-tos/copilot-cli/use-copilot-cli/choose-a-model.md`. |
| Session status vocabulary | Sidebar indicators: green ● idle, purple ● pulsing (turn in flight), blue ● unread finished turn, yellow ● error/needs attention, gray ○ resumable, yellow `!` needs permission, yellow `?` awaiting an answer. Shapes (`!`,`?`,`○`) are the theme-independent cue. | A harness reading the UI should key on shape, not color. | docs `cli-command-reference.md` §Session status indicators. |

## Trust, permissions, and sandboxing

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Folder trust | Launching in an untrusted directory prompts to confirm trust before loading project config (MCP servers, plugin settings, hooks). `--trust-folder` grants one non-interactive session's trust without saving it; trust is separate from path permissions and sandboxing. | Workspace MCP servers load only in a trusted folder. | docs `concepts/copilot-surfaces/copilot-cli.md` §Trusted directories; `cli-command-reference.md` `--trust-folder` row. |
| Approval options | `--allow-tool`, `--deny-tool` (deny wins), `--allow-all-tools`, `--allow-all-paths`, `--allow-all-urls`, `--allow-all`/`--yolo`; arguments `'shell(COMMAND)'` (git/gh support first-level subcommand, `shell` alone = any shell), `'write'`, `'MCP_SERVER_NAME'` (server alone = all its tools). | Deny rules survive allow-all; enterprise restrictions always apply. | docs `concepts/.../copilot-cli.md` §Allowing tools + `cli-command-reference.md` rows. |
| Option-2 approvals | "Yes, and approve TOOL for the rest of the running session" approvals are restored on session resume; directory approvals and safety-review/policy-granted approvals are **not** restored. | Resumed sessions re-prompt for the non-restored classes. | docs `concepts/.../copilot-cli.md` §Allowed tools. |
| Assisted permissions | `--assisted-approval` (env `COPILOT_ASSISTED_APPROVAL`) / `/permissions assisted` / `/allow-all auto`: a model safety review auto-approves eligible requests; takes precedence over `--allow-all-tools` for non-interactive runs but never over `--allow-all-paths`/`--allow-all-urls`; requests still needing approval are **denied** in unattended runs; judge calls count as agent requests since 1.0.104 (no longer separate premium requests). | Unattended runs fail-closed on uncertain requests. | docs `cli-command-reference.md` `--assisted-approval` row; changelog 1.0.104 area. |
| `disableBypassPermissionsMode` | `"disable"` suppresses all allow-all options and the `/permissions allow-all` family at startup (with a policy warning); slash commands remain listed but are refused with an explanatory message. `"allow-auto-only"` blocks full escalation but permits `/allow-all auto`. | A hard policy floor for routing. | docs `cli-command-reference.md` §Restricting the allow-all options. |
| Sandbox floors | `--no-sandbox` is ignored when a managed policy enforces sandboxing; `/sandbox disable` works without a bypass prompt only when the managed policy sets just `sandbox.enabled` (effective `allowBypass: true`), and is refused when `allowBypass: false`; `sandbox.failIfUnavailable` blocks execution when the backend can't be established; an unreadable policy fails closed at the most restrictive level. | Sandboxing state can be forced regardless of user flags. | docs `cli-command-reference.md` §Enterprise-managed sandbox floor. |
| Sandbox network semantics | `allowOutbound` default true, `allowLocalNetwork` default false; `allowedHosts`/`blockedHosts` (exact host, IP, CIDR `/0`–`/32`…/`/128`, `*.example.com`; deny wins; CIDR host bits must be zero — `10.1.2.3/16` rejected with a suggestion); empty list adds no restriction; `localhost`/`127.0.0.1`/`::1` auto-exempt only when both outbound and local-network are on. macOS/Linux block direct connections to force the proxy; Windows relies on programs honoring proxy settings (and needs `allowLocalNetwork: true`). | Host-rule semantics differ per OS — a shared allowlist does not behave identically. | docs `cli-config-dir-reference.md` sandbox rows + §Host-rules notes. |
| Proxy client certificates | For `https://` proxies the CLI auto-selects an OS-managed mTLS identity (Windows `MY` store, macOS keychain, glibc-Linux NSS/PKCS#11; musl unsupported); read per request, no restart on rotation. | Certificate changes are picked up live. | same, §Proxy client certificates. |
| `COPILOT_ALLOW_ALL` | Truthy set: `true`, `1`, `yes`, `on`, `y` (case-insensitive, trimmed); falsey: `false`, `0`, `no`, `off`, `n`, empty. Exactly `true` **also trusts the working directory** (loading its skills, plugins, MCP servers, and shell-running hooks); other spellings only auto-approve tools. | The exact spelling changes the trust blast radius. | docs `cli-command-reference.md` §Environment variables. |
| Prompt-mode repo-code guards | `GITHUB_COPILOT_PROMPT_MODE_EXTENSIONS`, `GITHUB_COPILOT_PROMPT_MODE_REPO_HOOKS`, `GITHUB_COPILOT_PROMPT_MODE_WORKSPACE_MCP` default off (repo hooks also load when the folder is trusted or `COPILOT_ALLOW_ALL` is set). | Repository-controlled code does not run in `-p` unless opted in. | same. |
| Secret redaction | `GITHUB_TOKEN` and `COPILOT_GITHUB_TOKEN` values are redacted from output by default; `--secret-env-vars=VAR …` adds more; `copilot config` redacts secret values. | Tokens don't leak into transcripts/logs by default. | docs `cli-command-reference.md` `--secret-env-vars` + §Using `copilot config`. |

## Update behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Auto-update | `autoUpdate` default `true`: downloads CLI updates and updates first-party plugins at session start; `autoUpdatesChannel` (`stable` default / `prerelease`); `--no-auto-update` / `COPILOT_AUTO_UPDATE=false` also prevent a newer **cached** version from running instead of the installed one. | The binary can change under a wrapper between runs. | docs `cli-config-dir-reference.md` `autoUpdate`/`autoUpdatesChannel` rows; `cli-command-reference.md` `--no-auto-update` row. |
| Marketplace opt-in scope | An `extraKnownMarketplaces` `autoUpdate: true` opt-in applies only to interactive and `-p` sessions — SDK and server sessions don't auto-update — and is honored only in user or managed settings (repo-level values are ignored). | Server mode pins plugin versions. | docs `cli-config-dir-reference.md` `extraKnownMarketplaces` row. |
| Version pinning | `copilot update` installs latest; `copilot version` shows version and checks for updates; the programmatic reference documents pinning a version. | Deterministic builds need pinning. | docs `cli-command-reference.md` command table + `cli-programmatic-reference.md` (referenced "Pinning the CLI version"). |

## ACP / SDK server behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Transports | stdio (default; lifecycle tied to the spawning client — EOF on stdin shuts the server down; stdout reserved for NDJSON) or TCP (`--port N`, binds `127.0.0.1`, survives client disconnect; stdout free). Passing both `--stdio` and `--port` is rejected. | A bridge must pick one transport and never log to stdio stdout. | docs `acp-server.md` §Starting the ACP server + transport table. |
| Server-locked session options | `--available-tools`, `--excluded-tools`, `--effort` are stored at server start and applied to **every** session for any client; `session/new` cannot change them. | Per-request tool filtering must happen at launch. | docs `acp-server.md` §Options applied to every session. |
| Sandbox in ACP | Sessions honor saved sandbox settings and `--sandbox`/`--no-sandbox`, including on resume; a managed floor overrides `--no-sandbox`. | Same policy model as interactive. | same. |
| BYOK without GitHub login | ACP mode allows sessions with a configured BYOK provider (`COPILOT_PROVIDER_*` or a providers config file) to run **without** GitHub login, matching `-p`/interactive behaviour. | Auth is not required for BYOK paths. | same, overview. |
| Command advertisement | Supported slash commands arrive via the `available_commands_update` session notification (full snapshot after session create/load and on change); there is no on-demand fetch method; commands that open pickers/UIs never run over ACP. | A client must cache and replace its command list per notification. | docs `acp-server.md` §Using slash commands. |
| Container server | `ghcr.io/github/copilot-cli` (linux/amd64, linux/arm64) runs the CLI as a headless server on port 4321 for SDK clients; connect with `COPILOT_CONNECTION_TOKEN` (or `COPILOT_CONNECTION_TOKEN_GENERATE=true` for a trial); sessions use a separate GitHub token; `COPILOT_GITHUB_TOKEN` provides one default identity. | SDK deployments need two distinct credentials. | repo `README.md` §Container image (dated observation of the 1.0.125 release repo). |

## Not established

- **Retry/backoff constants for model-API calls.** The docs describe
  rate-limit *handling* (switch/pause/retry-queueing) but publish no max-attempts
  or backoff schedule for provider 5xx; the native binary is a Node SEA with a
  partly-compressed payload, so no constants could be extracted reliably.
- **Whether `429`/`Retry-After` headers from the model gateway are read
  directly.** Not documented for this client; no header-parsing behaviour is
  described in the docs or changelog (the statusline ci-status polling has its
  own fixed cadence instead).
- **Concurrency limits for interactive sessions** (how many sessions may run in
  one process before degradation): not documented.
- **The full slash-command table's behaviour contracts**: the reference lists
  commands and shortcuts, but per-command semantics (arguments, output shapes)
  are only partially documented; the ACP doc and `/help` output are the
  authoritative sources and were not exhaustively transcribed here.