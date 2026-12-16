# Copilot CLI — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the agentic GitHub Copilot CLI (`@github/copilot`
1.0.125 / `github.com/github/copilot-cli`, read 2026-12-14 — see
`status-codes.md`); not the `gh`-wrapper the inventory row presumed, and not the
Copilot Chat VS Code extension (its verbatim strings live in
`rust/docs/software/copilot-chat/`). Sources: the GitHub docs raw files
(`content/copilot/...`), the repo `changelog.md` at 1.0.125, and the shipped npm
loader stub. Where the docs quote a message in a fenced `text` block, the text
below is verbatim including its line breaks; where the docs only *describe* a
message, the row says so and quotes only the stable nouns.

## Authentication messages (non-interactive; go to stderr with `Error:` prefix)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| refused startup (no credential) | `Error: No authentication information found.` + blank line + `Copilot can be authenticated with GitHub using an OAuth Token or a Fine-Grained Personal Access Token.` | No credential of any kind was found (no env token, no saved login). | Run `copilot login` or export `COPILOT_GITHUB_TOKEN` / `GH_TOKEN` / `GITHUB_TOKEN`. | docs `how-tos/copilot-cli/set-up-copilot-cli/troubleshoot-copilot-cli-auth.md` §No authentication information found (fenced `text` block, 2026-12-14). |
| refused startup (classic PAT only) | `Error: Classic Personal Access Tokens (ghp_) are not supported by Copilot.` + blank line + `The GITHUB_TOKEN environment variable contains a classic PAT.` + `Please use a Fine-Grained Personal Access Token or another authentication method.` + blank line + `To fix this, you can:` + `  • Replace the token in GITHUB_TOKEN with a fine-grained PAT` + `  • Unset GITHUB_TOKEN and run 'gh auth login' to authenticate` + `  • Unset GITHUB_TOKEN and start 'copilot', then use the '/login' command` | The only available credential is a `ghp_` classic PAT, which Copilot rejects outright. | Follow the named fix; the message always names the offending env var (here `GITHUB_TOKEN`, substituted per case). | same, §Classic Personal Access Tokens rejected. |
| 401 during validation | `Authentication token found but could not be validated.` followed by details about the error | The credential exists but failed validation — possibly a network/VPN block rather than a bad token. | Check the appended error, then the network; if the token is the problem, replace/unset the env var and restart. | same, §Token could not be validated. |
| 403 / policy | `Error: Access denied by policy settings` + blank line + `Your Copilot CLI policy setting may be preventing access. This can happen when:` + `  • Your organization has restricted Copilot access` + `  • Your Copilot subscription does not include this feature` + `  • Required policies have not been enabled by your administrator` + blank line + `To resolve this, visit your Copilot settings:` (URL follows) | Org/enterprise policy or missing license. | Check subscription and org settings; no retry will fix it. | same, §Access denied. |
| interactive warning (classic PAT present but other auth available) | `Classic Personal Access Tokens (ghp_) are not supported. GITHUB_TOKEN contains a classic PAT and will be ignored. Use /login to authenticate, or replace it with a fine-grained PAT.` | In an interactive session the classic PAT is *ignored* instead of fatal; the session continues. | Ignore-and-continue is safe; pick another auth method. | same file, §Classic PAT rejected — the docs mark this as "a warning like the following", so the first line is verbatim and the sentence shape is the documented form; env-var name is substituted. |
| `/login` with no system keychain | `System vault not available` (shown during `/login`, with an offer to store plaintext and a `No, cancel sign-in` option) | The OS credential store is unreachable. | Restore the keychain/Secret Service, accept plaintext (governed by `storeTokenPlaintext`, default `false`), or use an env token. | same, §Keychain access failure; docs `cli-config-dir-reference.md` `storeTokenPlaintext` row. |

## Run-time and policy messages (interactive timeline, or stderr under `-p`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| rate-limit switch prompt | `Switch to Copilot Fusion mode?` (previously `Switch to auto mode?`) | A rate limit (or the `continueOnAutoMode` path) offers to switch the session's model routing. | Accept to continue on Fusion/auto; decline to wait. The rate-limit error itself now names the same mode as this dialog. | changelog 1.0.108 (2026-11-09) "copilot help limits now quotes the rate-limit prompt as local sessions show it, \"Switch to Copilot Fusion mode?\", instead of \"Switch to auto mode?\""; 1.0.109 "Rate-limit errors now name the same mode as the switch dialog (Copilot Fusion mode or auto mode) instead of \"auto model\"". |
| rate-limit error (body) | Shows the *type* of limit reached ("session rate limit", per-model, weekly, integration) plus retry timing; resets ≥24h away are rendered in the local time zone. | Specific limit class + when it clears. | Wait for the stated reset, switch mode, or enable `continueOnAutoMode`. | changelog 1.0.34 (2026-04-20) "Rate limit error message now says \"session rate limit\" instead of \"global rate limit\""; 1.0.32 "Rate limit error messages now show specific context based on the type of limit reached" and "…show retry timing in user-friendly messages"; 1.0.121 (2026-12-04) local-time-zone resets. |
| SDK session creation | `Session was not created with authentication info or custom provider` — **legacy text**: since 1.0.57 the underlying reason (e.g. GitHub API rate limit) is surfaced instead. | Old message hid the real cause; new builds replace it. | If you still see this string on an old binary, suspect auth-token validation failure. | changelog 1.0.57 (2026-06-01): "Surface the underlying reason … instead of the misleading \"Session was not created with authentication info or custom provider\" message." |
| managed policy overrides a setting | Warning on the interactive timeline (or stderr under `-p`) stating the behaviour comes from policy enforcement, not a broken option | An MDM/server-managed value won over your setting. | Use `/sandbox status` / `/sandbox policy`; contact the admin. | docs `cli-command-reference.md` §Enterprise-managed sandbox floor ("the CLI shows a warning in the interactive timeline (or on stderr when using `-p`) so it is clear that the behavior comes from policy enforcement rather than the option failing to work"). |
| allow-all suppressed by policy | A policy warning at startup when `--allow-all-tools`/`--allow-all-paths`/`--allow-all-urls`/`--allow-all`/`--yolo` are suppressed; slash commands that would enable allow-all are "refused with an explanatory message". | `permissions.disableBypassPermissionsMode: "disable"` is active. | Drop the allow-all flags; ask the admin for `"allow-auto-only"` if assisted permissions suffice. | docs `cli-command-reference.md` §Restricting the allow-all options. |
| unrecognized `disableBypassPermissionsMode` value | Warning written to the log; the value is treated as an alias of `"disable"`. | Typo in a security key — fails closed. | Fix the value; expect deny-by-default until then. | docs `cli-config-dir-reference.md` `permissions.disableBypassPermissionsMode` row. |
| sandbox policy undeterminable | Fail-closed notice explaining the policy couldn't be determined and to wait for it to resolve (same wording is used for the unsupported-host startup warning). | Managed sandbox policy unreadable. | Wait for policy resolution; sandboxing is enforced at its most restrictive level meanwhile. | docs `cli-command-reference.md` §Enterprise-managed sandbox floor ("If a device has a managed policy that could not be read, the CLI fails closed…"). |
| `/sandbox disable` under managed policy | A message that sandboxing is enforced by the managed policy and can't be disabled. | `sandbox.allowBypass: false` under a managed floor. | Leave sandboxing on. | docs `cli-command-reference.md` §Enterprise-managed sandbox floor. |
| invalid `.github/allowed_models.txt` | Rejected "with an error before running" (on `/cd` the policy is re-evaluated). | Malformed allowlist (e.g. missing `fallback:`, glob fallback, negated `!pattern`). | Fix the file; no fallback model is applied while invalid. | docs `cli-config-dir-reference.md` §Repository-level models allowlist. |
| `--resume` picker unavailable | Exits with an error when bare `--resume` is used with `-p`, a non-TTY `-i`, or piped stdin and multiple sessions exist — no new session is started silently. | The picker needs a TTY; the CLI refuses to guess. | Pass `--resume=SESSION-ID` or use `--continue`. | docs `cli-command-reference.md` `-r, --resume[=VALUE]` row. |
| `--add-dir` bad path | Fails startup immediately with a flag-specific error (missing path, or a regular file). | Path validation. | Pass an existing directory; relative paths resolve against the session working directory. | docs `cli-command-reference.md` `--add-dir=PATH` row. |
| `COPILOT_PLAN_THEN_AUTOPILOT` ignored | A warning that the environment variable was ignored when an explicit `--mode`/`--autopilot`/`--plan` option is also passed. | Explicit options win. | Remove one of the two sources. | docs `cli-command-reference.md` §Plan-then-autopilot. |
| `autoTier: "fast"` | Falls back to `"balance"` with a warning. | The `fast` tier is no longer selectable. | Set an accepted tier. | docs `cli-config-dir-reference.md` `autoTier` row. |
| settings.json unreadable/invalid | A startup warning on the timeline naming that invalid values were ignored; details via `/settings` → **Problems** under **Maintenance**, or `/config problems` (Enter opens the list, Ctrl+E opens the source file). Unknown top-level keys are listed in **Problems** (never timeline/stderr); `$schema` is tolerated and never reported. | Malformed settings file — the CLI keeps running with the valid subset. | Fix the file at the reported source; no restart is required for `/settings` writes. | docs `cli-config-dir-reference.md` §settings.json. |
| statusLine command failure | Logs a warning once per continuous failure episode and leaves the status line blank (detail with `--log-level all`). | The custom status command failed to spawn, exited non-zero, or didn't receive the session JSON. | Fix the script; the session is unaffected. | docs `cli-config-dir-reference.md` `statusLine` row. |
| `allowed_directories` entry unusable | Logs a warning and skips that entry. | A permissions-config directory is missing/UNC/inaccessible (or case-mismatched on Windows). | Fix the path; other entries still apply. | docs `cli-config-dir-reference.md` §Directory matching. |
| missing project instructions | `💡 No copilot instructions found. Run /init to generate a copilot-instructions.md file for this project.` | No `copilot-instructions.md` in the repo. | Run `/init` or `copilot init`. | docs `cli-command-reference.md` §Project initialization (verbatim in a blockquote). |
| enterprise MCP block | `MCP server "SERVER-NAME" was blocked by your enterprise "ENTERPRISE-NAME".` + `Contact your enterprise administrator to add this server to the allowlist.` | A configured non-default server failed the enterprise allowlist check (fail-closed also when the evaluate endpoint errors). | Ask the admin to allowlist the fingerprint; built-in default servers are exempt. | docs `cli-command-reference.md` §Enterprise MCP allowlist (fenced `text` block). |
| workspace MCP partial-invalid | `Warning: workspace MCP config "<path>": <message>` — printed once per skipped invalid server entry | One bad entry in `.mcp.json` / `.github/mcp.json`. | Fix that entry; valid siblings keep loading; unreadable/invalid-structure files are ignored entirely. | docs `cli-command-reference.md` §MCP server loading priority. |
| sandbox enabled by policy (unrequested) | Warning when a managed policy enables sandboxing in a session you did not request — including when the policy arrives after startup (server-managed settings only exist post-login); omitted if your own settings or `--sandbox` already asked for it. | Policy turned sandboxing on. | Inspect `/sandbox status`. | docs `cli-command-reference.md` §Enterprise-managed sandbox floor. |
| `/exit print` | Always tears down the CLI and offers to dump the transcript. | Explicit quit-and-export request. | Accept the dump offer to save the transcript. | docs `cli-command-reference.md` `/exit`,`/quit` row. |
| `copilot app` deep-link failure | Falls back to opening the app's download page in a browser, or prints the URL to open manually when no browser is available. | The Copilot app deep link couldn't be handled. | Open the printed URL. | docs `cli-command-reference.md` command table (`copilot app` row). |

## npm loader wrapper messages (`@github/copilot` bin stub, not the CLI itself)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| refused startup (no platform package) | `GitHub Copilot CLI: no platform package found. Reinstall with \`npm install -g @github/copilot\` to fetch the package for your platform.` (exit 1) | No optional platform dependency matched (e.g. linux musl without `@github/copilot-linuxmusl-<arch>`). | Reinstall the npm package. | `@github/copilot@1.0.125` `npm-loader.js` (dated observation, pulled 2026-12-14). |
| child killed by unforwarded signal | `GitHub Copilot native binary at <path> was terminated by signal <signal>.` (then exit 1) | The native binary died from a signal outside `SIGINT/SIGTERM/SIGHUP/SIGQUIT`. | Read stderr; forwarded signals instead re-raise on the wrapper (shell sees 130/143/129/131). | same file. |
| terminal restore | The stub writes the kitty/urxvt keyboard-enable sequence (`\x1B[<u\x1B[?1049h…`) to stdout on abnormal child termination when stdout is a TTY. | Terminal state restore after a signal death. | Nothing — cosmetic. | same file (`g` constant, `y()` helper). |

## Shell/tool messages surfaced by the CLI (routing-relevant shapes)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| failed shell command | The collapsed timeline row shows the command description plus its full exit status (kept whole even in narrow terminals and with long single-line output). | Non-zero child exit. | Read the exit status before assuming the agent failed. | changelog 1.0.109/1.0.110/1.0.121 rows on collapsed failed Shell rows and full exit status. |
| background command completion | The next message after stopping Autopilot includes the exit status of background commands that finish afterward, even with no output. | Detached command finished. | Interpret as informational. | changelog 1.0.123 (2026-12-08). |
| MCP stdio server writing to stdout | Non-JSON frames are silently dropped to protect the initialization handshake. | Badly behaved MCP server. | Fix the server to log to stderr. | docs `cli-command-reference.md` MCP section (paraphrase of the documented filter). |

## Not established

- **The exact rate-limit error body text.** The changelog documents which
  *kinds* of limits are named and that retry timing is shown, and quotes the
  switch prompt ("Switch to Copilot Fusion mode?"), but the full verbatim
  rate-limit error strings are not published; the binary is a Node SEA with a
  partly-compressed payload, so string extraction is inconclusive.
- **Whether the CAPI `failKind` taxonomy strings and plan-tiered quota messages
  (`user_global_rate_limited`, `free_quota_exceeded`, `overage_limit_reached`,
  …) appear in this client.** Verified absent for this client by: full-changelog
  search, docs search, and a plaintext grep of
  `@github/copilot-linux-x64@1.0.125` (finds `COPILOT_HOME` and "rate limit" but
  none of the taxonomy strings; payload partly compressed → indicative, not
  conclusive). They are established for **Copilot Chat** and documented in
  `rust/docs/software/copilot-chat/messages.md` from the shipped VSIX.
- **Any documented CLI exit-code/message table.** No single reference lists all
  messages above together; each row cites its own section.