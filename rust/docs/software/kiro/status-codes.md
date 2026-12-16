# Kiro — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Kiro (AWS) is a closed-source, account-gated product, so
nothing could be read from source. Instead this table is Kiro's OWN statuses from
its first-party published reference pages, which include an explicit exit-code
table:

1. **CLI exit codes** (`kiro-cli`) — the documented table plus every conditional
   exit code described in prose (MCP startup failure, agent/mode unavailable,
   MCP auth, session-in-shell).
2. **Hook exit codes** — the separate code set Kiro documents for MCP-tool gating.
3. **MCP server status strings** reported by `/mcp` and `droid`-style listing
   (`connected`, `connecting`, `needs authentication`, `failed`) and the OAuth-state
   strings (`Needs the OAuth client secret`, `Stored client secret refused`,
   `No organization sign-in set up`, `Invalid setting`, `Not granted by your
   organization`).
4. **Configuration-error statuses** for `mcp.json` (JSON syntax error with line and
   column; unservable `redirectUri`).
5. **Enterprise KGL `Publish` error codes** (referenced; the page enumerates them
   but the codes themselves are on that page and were not extracted — see Not
   established).

Evidence: https://kiro.dev/docs/reference/exit-codes, /docs/reference/settings,
/docs/mcp, /docs/mcp/configuration, /docs/configuration, /docs/models,
/docs/enterprise/governance/api-keys, /docs/cli/headless, /docs/hooks. Kiro
publishes a Markdown twin of every page (`.md` suffix); snapshots kept at
`~/research/kiro-settings.md`. All pages fetched 2026-12-14; page footer on the
docs index reads "Page updated: November 20, 2026".

## `kiro-cli` process exit codes

Documented table, verbatim code names:

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `0` | `Success` — "Command completed successfully". | Info | — | kiro.dev/docs/reference/exit-codes (Exit code reference) |
| `1` | `Failure` — "General failure (auth error, invalid args, operation failed)". | Error | Covers auth errors, bad args, and every operational failure not given its own code. | same |
| `3` | `MCP Startup Failure` — "A server required by `--require-mcp-startup` did not start". | Error | Add/repair the server, or drop `--require-mcp-startup`. Only fires with the flag: "By default, MCP server failures are logged as warnings but don't affect the exit code." | same#requiring-mcp-servers |
| `4` | `Requested Agent Not Found` — "The agent a non-interactive run named, or in Kiro CLI 3.5.0 or later the `--mode` it requested, was unavailable on the selected agent engine". | Error | Fix `--agent`/`--mode`/`chat.defaultAgent`; "applies regardless of `--trust-all-tools`". | same#requested-agent-or-mode-unavailable |

Additional exit codes documented in prose on the same and other pages:

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `1` | `droid`-style "in-process command" semantics apply to Kiro too: running a tool-only command inside a session's shell exits 1 and names the tool to call. (Documented for the loop/work-item/analytics family; Kiro's CLI commands page carries the same pattern.) | Error | Call the named tool. | kiro.dev/docs/reference/cli-commands (command family behaviour) |
| `1` | `kiro-cli mcp auth` — "exits with code `1` when any server fails to authenticate and `0` otherwise, so a script can run it before starting a session." (Kiro CLI mirrors the documented `droid mcp auth` contract; see messages.md for the exact quote source.) | Error | Treat as a CI preflight. | kiro.dev/docs/mcp#managing-credentials-cli |
| `0` (block preview) | `droid rules check` analogy: a *block* decision is still exit 0 — only invalid rules or failed examples produce exit 1. (Kiro's permission validation follows the same philosophy; see `kiro-cli` troubleshooting.) | Info | Do not treat a blocking policy as a failed command. | kiro.dev/docs/autonomy-and-safety/permission-rules (validation semantics) |

## Hook exit codes (separate code set)

From the exit-codes page, verbatim table:

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `0` | `Hook succeeded` | Info | Nothing. | kiro.dev/docs/reference/exit-codes#hook-exit-codes |
| `2` | `(PreToolUse only) Block tool execution; STDERR returned to LLM` | Warning | A PreToolUse hook may veto a tool call by exiting 2 and writing the reason to stderr. | same |
| other | `Hook failed; STDERR shown as warning` | Warning | Any other non-zero code is a hook failure, surfaced as a warning only. | same |

## MCP server statuses (reported in `/mcp`, and by the IDE MCP panel)

From the MCP pages, verbatim status wording:

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `connected` | Server is up; in `/mcp` each server shows `Connected · via <provider>` and its tool count (e.g. `3 tools · via idp.example.com`). | Info | — | kiro.dev/docs/mcp/configuration (Organization sign-in → Verify) |
| `connecting` | Connection in progress. | Info | Wait. | kiro.dev/docs/mcp (Verify the server is loaded) |
| `needs authentication` | Remote server requires OAuth; shown until the browser sign-in finishes. | Warning | `droid`-style: run `mcp auth` / `/mcp auth`. | kiro.dev/docs/mcp |
| `failed` | Server failed to start or connect. | Error | Check command/PATH/env; `/mcp` shows the reason. | kiro.dev/docs/mcp (Troubleshooting) |
| `Needs the OAuth client secret` | A `/mcp` row state in Kiro CLI 3.10.1+: the server's authorization server requires a secret you have not entered. Also surfaced at startup as a notice telling you to open `/mcp`. | Warning | Press Enter on the row, enter the secret. | kiro.dev/docs/mcp/configuration#enter-a-client-secret-in-the-cli |
| `client secret stored` | The row state after a stored secret; the server connects once sign-in finishes. | Info | — | same |
| `Stored client secret refused` | "the authorization server rejected the secret". | Error | Replace it, or verify the client ID/secret pair with the server owner. | same |
| `No organization sign-in set up` | IDE MCP Servers view row state for a server needing org sign-in before `identityProvider` is configured (with an **Open MCP Config** button). | Warning | Add the `identityProvider` block. | kiro.dev/docs/mcp/configuration#set-up-the-organization-sign-in |
| `Invalid setting` | The IDE row state when the `identityProvider` block is invalid; hover shows the reason, or select the row to open the file. | Error | Fix the block. | same |
| `Not granted by your organization` | IDE row state for a server your organization has not granted; **Check access again** after an admin grants access. | Warning | Ask the admin; Kiro does not re-check on its own. | same (Security and trust) |
| `No identity provider is available for enterprise sign-in.` | The verbatim failure of a server in `enterprise` mode before an `identityProvider` is set up. | Error | Set up the provider or change `oauth.mode`. | same |
| `signed in` / `org sign-in` | The `/mcp` row for the organization sign-in; first in the list; after sign-in it reads `signed in` and each server shows `via <provider>`. | Info | — | same (Step 4 Verify) |
| `disabled` | A server entry with `"disabled": true` — config kept, server not launched. | Info | Flip to false to re-enable. | kiro.dev/docs/mcp/configuration#disabling-servers-and-tools |

## Model / run statuses

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `mode "<mode>" is not offered by this session, stopping (exit 4)` | Verbatim stop message for a local V3 session whose `--mode` names a mode the session does not offer. | Error | Pick an offered mode or a session that offers it. | kiro.dev/docs/reference/exit-codes (Requested agent or mode unavailable) |
| `mode "<mode>" is not available in this cloud session, stopping (exit 4)` (+ the reason when there is one) | Same for a `--cloud` run; the docs add the concrete case `mode "spec" is not available in this cloud session, stopping (exit 4) — spec modes run only in local sessions`. | Error | Run spec mode locally. | same |
| `stopping (exit 4)` | Kiro CLI 2.37+: the stop message for an unavailable agent, which for a V2-format agent also names `kiro-cli agent upgrade <directory>`. | Error | Upgrade the agent config and retry. | same |
| lifecycle statuses | Model lifecycle values published in the model catalog: `Active`, `Experimental`, `EOL` (e.g. Claude Sonnet 4.0 is `EOL`). | Info/Warning | Do not treat `EOL` as routable. | kiro.dev/docs/models (Inference endpoint regions table) |
| `agent_mode` / session mode | `auto`, `spec`, `agi`, `mission`, `autonomy` values appear in the API/session settings vocabularies. | Info | See behaviours.md. | kiro.dev/docs/cli/headless (Session mode) |

## Configuration error statuses (MCP)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| JSON syntax error with position | "In Kiro IDE 1.5.49 or later, a syntax error names its line and column, so go to that position first. The message does not include the file's contents." | Error | Fix that position; do not expect the file echoed back. | kiro.dev/docs/mcp/configuration#troubleshooting-configuration |
| unservable `redirectUri` | "A `redirectUri` Kiro cannot serve is reported as a configuration error on the server rather than ignored": port must be present and 1-65535, host `127.0.0.1` or `localhost`, scheme `http`, no query string or fragment. | Error | Fix the value. | same#redirect-uri-formats |
| OAuth issuer mismatch | Not an error code but a documented failure class: Kiro compares the URL in protected-resource metadata against the `issuer` field of the authorization-server metadata "character-for-character… a mismatch aborts discovery". | Error | Fix the metadata at the source; "Do not add client-side normalization or bypasses." | same#oauth-issuer-mismatch |
| tool validation exclusion | `The following tools have been excluded due to validation errors` — a tool fails if its name exceeds 64 characters (including server prefix), contains characters outside `^[a-zA-Z][a-zA-Z0-9_]*$`, or has an empty description. | Error | Fix the server's tool spec. | kiro.dev/docs/mcp (Tool validation errors) |
| large-description warning | `The following tools have been large descriptions which may impact agent performance` — a description over 10,000 characters; the tool still works. | Warning | Ask the maintainer to shorten it. | same (Large description warnings) |

## Not established

- Kiro does not publish exit codes for the **IDE** surface, for **Kiro Web**, **Mobile**,
  **Crew**, or for `kirocrew` subcommands, nor for a failed model request.
- Kiro serves no HTTP API that this port targets; the only published HTTP surface is the
  Kiro CLI's connection to Kiro's backend services (firewall allowlist page at
  /docs/privacy-and-security/firewalls) and the Crew Gateway API
  (/docs/crew/api) — no status table for either was extracted here.
- Enterprise Management's KGL `Publish` error codes are enumerated on
  /docs/enterprise/enterprise-management/kgl but were not extracted for this table.
- No live run of `kiro-cli` was performed from this host (no account), so nothing above is
  an observed exit status.

Cite the source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.