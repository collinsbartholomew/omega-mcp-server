# Kiro — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** Kiro (AWS) is closed source, so this is the
**literal text its documentation quotes** — CLI stop/state messages, UI row
labels, exact command output lines, and the `/mcp` state strings. Where the docs
only describe a message in prose it is marked as a paraphrase. Sources are
kiro.dev pages in their Markdown twin form (`.md`), fetched 2026-12-14; snapshots
at `~/research/kiro-settings.md`. Nothing below was invented.

## Exit-code messages (verbatim)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| exit 4 | `mode "<mode>" is not offered by this session, stopping (exit 4)` | A local V3 run named a `--mode` the session does not offer. | Use an offered mode. | kiro.dev/docs/reference/exit-codes#requested-agent-or-mode-unavailable |
| exit 4 | `mode "<mode>" is not available in this cloud session, stopping (exit 4)` (Kiro "adds the reason when it has one") | Same, for a `--cloud` run. | Run locally, or pick another mode. | same |
| exit 4 | `mode "spec" is not available in this cloud session, stopping (exit 4) — spec modes run only in local sessions` | The documented concrete instance of the above. | Run spec mode in a local session. | same |
| exit 4 | `stopping (exit 4)` | Kiro CLI 2.37+: the agent is unavailable; for a V2-format agent the message also names `kiro-cli agent upgrade <directory>`. | Run the named upgrade command, then retry. | same |
| exit 1 | `in_process_command` with `details.tool` and `details.scriptPath` naming the tool | A session's shell ran a command that only runs as a tool. | Call the named tool. | kiro.dev/docs/reference/cli-commands |
| exit 3 | MCP startup failure under `--require-mcp-startup`; in a non-interactive V3 run this includes "a server failure, an undetermined startup state, or no reported status within 30 seconds" | A required MCP server did not come up in time. | Repair the server or drop the flag. | kiro.dev/docs/reference/exit-codes#requiring-mcp-servers |
| exit 0/1 | `mcp auth`: `0` when every server authenticated, `1` when any failed | CI preflight result. | Gate your pipeline on it. | kiro.dev/docs/mcp#managing-credentials-cli |
| hook 2 | `(PreToolUse only) Block tool execution; STDERR returned to LLM` | The hook vetoed the tool; its stderr goes to the model. | Read the stderr as the rejection reason. | kiro.dev/docs/reference/exit-codes#hook-exit-codes |
| hook other | `Hook failed; STDERR shown as warning` | A non-0, non-2 hook exit. | Warning only. | same |

## `/mcp` and MCP-panel state strings (verbatim)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| connected | `Connected · via <name>` with a tool count, e.g. `3 tools · via idp.example.com` | Server connected through the organization sign-in. | — | kiro.dev/docs/mcp/configuration#set-up-the-organization-sign-in (Verify) |
| org sign-in | `<name> · Signed in` (with your account when the provider reports one) | The **Organization sign-in** row after a successful IdP sign-in. | — | same |
| needs secret | `Needs the OAuth client secret` (row) · `client secret stored` · `Stored client secret refused` | The three client-secret states in a Kiro CLI V3 session. | Enter/replace the secret; verify the client ID+secret pair if refused. | same#enter-a-client-secret-in-the-cli |
| no IdP | `No organization sign-in set up` (IDE row, with an **Open MCP Config** button) · `Invalid setting` (invalid `identityProvider`; hover for the reason) | IdP not configured, or configured badly. | Fix `~/.kiro/settings/mcp.json`. | same |
| not granted | `Not granted by your organization` (IDE row, with **Check access again** after an admin grants access) | The org has not authorized the server for you. | Ask the admin; Kiro does not re-check automatically. | same (Security and trust) |
| enterprise mode | `No identity provider is available for enterprise sign-in.` | A server in `oauth.mode: enterprise` with no IdP configured. | Set up the IdP or change the mode. | same |
| setup success | `Set the organization sign-in for MCP servers in <path>` | `kiro-cli mcp idp setup` output on success. | — | same (Step 1) |
| disable | `disabled: true` on a server entry | Config retained, server not launched. | — | kiro.dev/docs/mcp/configuration#disabling-servers-and-tools |
| tools excluded | `The following tools have been excluded due to validation errors` | A tool name over 64 chars, not matching `^[a-zA-Z][a-zA-Z0-9_]*$`, or with an empty description. | Fix the server's tool spec. | kiro.dev/docs/mcp (Tool validation errors) |
| big description | `The following tools have large descriptions which may impact agent performance` | Description over 10,000 characters; the tool still works. | Shorten it. | same (Large description warnings) |
| syntax error | "a syntax error names its line and column… The message does not include the file's contents" (paraphrase of documented behaviour) | Invalid `mcp.json`. | Go to the named position. | kiro.dev/docs/mcp/configuration#troubleshooting-configuration |
| redirectUri error | "A `redirectUri` Kiro cannot serve is reported as a configuration error on the server rather than ignored" (paraphrase) | Bad port/host/scheme, or a query/fragment present. | Fix the value. | same#redirect-uri-formats |
| OAuth issuer | The docs do not quote a message; they describe the failure as an aborted discovery when the advertised authorization-server URL does not match the metadata `issuer` character-for-character (scheme, host, port, path, trailing slash). | Issuer mismatch. | Fix the metadata at the source. | same#oauth-issuer-mismatch |

## CLI settings output (documented formats)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| settings read | `kiro-cli settings list` (plain text), `--format json`, `--format json-pretty` | Documented output formats. | Parse `json` in scripts. | kiro.dev/docs/reference/settings#output-formats |
| settings source | "`kiro-cli settings` and `/settings` name the file as the source of a value that comes from it" (about `KIRO_DEFAULT_SETTINGS`) | The tool tells you which layer a value came from. | Use it to debug precedence. | same#environment-variables |
| scope correction | "If the key exists only in the other scope, Kiro reports the scope and prints the corrected deletion command." | You deleted in the wrong scope. | Run the printed command. | same#settings-scopes |
| invalid boolean | "`telemetry.enabled` and `codeWhisperer.shareCodeWhispererContentWithAWS` accept only lowercase `true` or `false`. Values such as `False`, `off`, `no`, and `0` are rejected and are not saved." | A rejected boolean value. | Use lowercase true/false. | same#telemetry-and-privacy |
| idempotent rename | "Renaming a server also asks you to sign in again." | OAuth sign-in is bound to the server's name plus where it is declared. | Re-authenticate after a rename. | kiro.dev/docs/mcp/configuration#oauth-authentication |

## Model / run messages (verbatim or documented paraphrase)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| fallback | "When a model is unavailable or refuses a request, Kiro can move the turn to a fallback model, and the transcript names the model that answered." | A fallback was used; the transcript says which model answered. | Read the transcript to know which model served the turn. | kiro.dev/docs/models#model-fallback-notices |
| fallback end | "A model that is unavailable and has no fallback set ends the turn with an error." | No fallback configured and the model is unavailable. | Set a fallback (`/model fallback`). | same |
| fallback scope | "A fallback for an unavailable model applies only to that turn; Kiro returns to your selected model on the next one. After a refusal, the conversation stays on the fallback model." | Fallback semantics differ by cause. | Don't assume a sticky switch. | same |
| API-key sessions | "API-key sessions cannot read or save your fallback settings. A vendor-recommended fallback, if available, applies only to refusals, not model unavailability." | Fallback config is unavailable to API-key (CI) sessions. | Expect no fallback in automation. | same |
| harness notice | "interactive V3 launches then show a notice while any agents still need upgrading" (with `chat.enableAutoAgentUpgrade: false`) | A notice that V2-format agents still need upgrading. | Run the upgrade or re-enable auto-upgrade. | kiro.dev/docs/reference/settings (`chat.enableAutoAgentUpgrade`) |

## Not established

- Kiro publishes no catalogue of CLI stderr strings for auth failures, network failures, or
  provider errors, and no verbatim text for what the agent says when a model request fails.
- No verbatim text is published for the Kiro CLI's startup banner, greeting, or session
  notices beyond the ones quoted above.
- No live run of `kiro-cli` was performed from this host (no account), so nothing here is an
  observed capture.