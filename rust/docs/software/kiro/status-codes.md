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
3. **MCP row-state strings** reported in `/mcp` and the IDE MCP panel, in Kiro's own
   vocabulary: `Connected · via <name>`, `Signed in`, `Invalid setting`,
   `Not granted by your organization`, `No organization sign-in set up`,
   `No identity provider is available for enterprise sign-in.`, `Needs the OAuth
   client secret`, `client secret stored`, `Stored client secret refused`, and the
   `disabled: true` entry state. *(The 2026-12-14 row set carried Droid's
   `connected`/`connecting`/`needs authentication`/`failed` vocabulary here; those
   strings are on no kiro.dev page and were removed — see Not established.)*
4. **Configuration-error statuses** for `mcp.json` (JSON syntax error with line and
   column; unservable `redirectUri`).
5. **Enterprise KGL `Publish` error codes** (referenced; the page enumerates them
   but the codes themselves are on that page and were not extracted — see Not
   established).

Evidence: https://kiro.dev/docs/reference/exit-codes, /docs/reference/settings,
/docs/mcp, /docs/mcp/configuration, /docs/configuration, /docs/models,
/docs/enterprise/governance/api-keys, /docs/cli/headless, /docs/hooks — all
public, and all re-vendored on 2026-12-17 into `rust/configs/fixtures/kiro/`
(whole-page Markdown twins, sha256 per file). Rows cite the vendored file plus
the page's own section heading; the docs index page footer read "Page updated:
November 20, 2026" on the 2026-12-14 fetch.

## `kiro-cli` process exit codes

Documented table, verbatim code names:

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `0` | `Success` — "Command completed successfully". | Info | — | rust/configs/fixtures/kiro/reference.exit-codes.md §Exit code reference |
| `1` | `Failure` — "General failure (auth error, invalid args, operation failed)". | Error | Covers auth errors, bad args, and every operational failure not given its own code. | rust/configs/fixtures/kiro/reference.exit-codes.md §Exit code reference |
| `3` | `MCP Startup Failure` — "A server required by `--require-mcp-startup` did not start". | Error | Add/repair the server, or drop `--require-mcp-startup`. Only fires with the flag: "By default, MCP server failures are logged as warnings but don't affect the exit code." | rust/configs/fixtures/kiro/reference.exit-codes.md §Requiring MCP servers |
| `4` | `Requested Agent Not Found` — "The agent a non-interactive run named, or in Kiro CLI 3.5.0 or later the `--mode` it requested, was unavailable on the selected agent engine". | Error | Fix `--agent`/`--mode`/`chat.defaultAgent`; "applies regardless of `--trust-all-tools`". | rust/configs/fixtures/kiro/reference.exit-codes.md §Requested agent or mode unavailable |

Additional exit codes documented in prose on the same and other pages:

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `1` | *(removed — no Kiro source)* | **This row was Droid's behaviour.** The `in_process_command` failure code and its "tool-only command run inside a session's shell exits 1" contract appear on no kiro.dev page; Kiro's own table names only `1` = "General failure (auth error, invalid args, operation failed)" and its CLI-commands page documents no such family. | Read stderr; `1` covers it. | rust/configs/fixtures/kiro/reference.exit-codes.md §Exit code reference |
| (no exit code) | `/mcp auth` — Force re-authentication when a token is expired or invalid | An in-session slash command (`^A`), documented beside `/mcp cancel-auth` (`^X`) and `/mcp logout` (`^R`). **This row was Droid's contract**: no `kiro-cli mcp auth` command and no 0/1 exit-code contract exists in Kiro's docs. | Re-authenticate from inside a session. | rust/configs/fixtures/kiro/mcp.configuration.md §Managing credentials (CLI); rust/configs/fixtures/kiro/reference.slash-commands.md §`/mcp auth` |
| `0` (block preview) | *(removed — no Kiro source)* | **This row was Droid's rule-checker contract** ("a *block* decision is still exit 0"), cited at `kiro.dev/docs/autonomy-and-safety/permission-rules` — a Droid docs path that **404s on kiro.dev**. Kiro publishes no permission-rule checker command and no such exit-code semantics; its documented rejection mechanism is the deny-overrides algorithm at evaluation time, not a checker. | Nothing to gate on. | rust/configs/fixtures/kiro/permissions.md §How it works; rust/configs/fixtures/kiro/configuration.md §Resolving conflicts |

## Hook exit codes (separate code set)

From the exit-codes page, verbatim table:

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `0` | `Hook succeeded` | Info | Nothing. | rust/configs/fixtures/kiro/reference.exit-codes.md §Hook exit codes |
| `2` | `(PreToolUse only) Block tool execution; STDERR returned to LLM` | Warning | A PreToolUse hook may veto a tool call by exiting 2 and writing the reason to stderr. | rust/configs/fixtures/kiro/reference.exit-codes.md §Hook exit codes |
| other | `Hook failed; STDERR shown as warning` | Warning | Any other non-zero code is a hook failure, surfaced as a warning only. | rust/configs/fixtures/kiro/reference.exit-codes.md §Hook exit codes |

## MCP server statuses (reported in `/mcp`, and by the IDE MCP panel)

From the MCP pages, Kiro's own verbatim row-state wording (three Droid-vocabulary rows removed, marked as such):

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `connected` | Server is up; in `/mcp` each server shows `Connected · via <provider>` and its tool count (e.g. `3 tools · via idp.example.com`). | Info | — | rust/configs/fixtures/kiro/mcp.configuration.md §Set up the organization sign-in (Verify) |
| *(no Kiro string)* | `connecting` — **removed cross-client contamination.** This status word is Droid's MCP vocabulary; no kiro.dev page publishes a `connecting` state. Kiro's documented `/mcp` row states are the organization-sign-in strings below plus `disabled: true`. | — | Do not map on this word for Kiro. | rust/configs/fixtures/kiro/mcp.configuration.md §Set up the organization sign-in |
| *(no Kiro string)* | `needs authentication` — **removed cross-client contamination.** Droid's MCP status word again; Kiro's documented equivalents are the row states `No organization sign-in set up`, `Invalid setting`, `Not granted by your organization` and the client-secret states below. | — | Use the Kiro row states below. | rust/configs/fixtures/kiro/mcp.configuration.md §Set up the organization sign-in, §Enter a client secret in the CLI |
| *(no Kiro string)* | `failed` — **removed cross-client contamination.** Droid's MCP status word; Kiro's docs give no generic `failed` server state. Its failure evidence is per-symptom (tool-validation exclusions, troubleshooting guidance), not a status enum. | — | Read the troubleshooting section. | rust/configs/fixtures/kiro/mcp.md §Troubleshooting, §Tool validation errors |
| `Needs the OAuth client secret` | A `/mcp` row state in Kiro CLI 3.10.1+: the server's authorization server requires a secret you have not entered. Also surfaced at startup as a notice telling you to open `/mcp`. | Warning | Press Enter on the row, enter the secret. | rust/configs/fixtures/kiro/mcp.configuration.md §Enter a client secret in the CLI |
| `client secret stored` | The row state after a stored secret; the server connects once sign-in finishes. | Info | — | same |
| `Stored client secret refused` | "the authorization server rejected the secret". | Error | Replace it, or verify the client ID/secret pair with the server owner. | same |
| `No organization sign-in set up` | IDE MCP Servers view row state for a server needing org sign-in before `identityProvider` is configured (with an **Open MCP Config** button). | Warning | Add the `identityProvider` block. | rust/configs/fixtures/kiro/mcp.configuration.md §Set up the organization sign-in |
| `Invalid setting` | The IDE row state when the `identityProvider` block is invalid; hover shows the reason, or select the row to open the file. | Error | Fix the block. | same |
| `Not granted by your organization` | IDE row state for a server your organization has not granted; **Check access again** after an admin grants access. | Warning | Ask the admin; Kiro does not re-check on its own. | same (Security and trust) |
| `No identity provider is available for enterprise sign-in.` | The verbatim failure of a server in `enterprise` mode before an `identityProvider` is set up. | Error | Set up the provider or change `oauth.mode`. | same |
| `signed in` / `org sign-in` | The `/mcp` row for the organization sign-in; first in the list; after sign-in it reads `signed in` and each server shows `via <provider>`. | Info | — | rust/configs/fixtures/kiro/mcp.configuration.md §Set up the organization sign-in (Step 4 Verify) |
| `disabled` | A server entry with `"disabled": true` — config kept, server not launched. | Info | Flip to false to re-enable. | rust/configs/fixtures/kiro/mcp.configuration.md §Disabling servers and tools |

## Model / run statuses

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `mode "<mode>" is not offered by this session, stopping (exit 4)` | Verbatim stop message for a local V3 session whose `--mode` names a mode the session does not offer. | Error | Pick an offered mode or a session that offers it. | rust/configs/fixtures/kiro/reference.exit-codes.md §Requested agent or mode unavailable |
| `mode "<mode>" is not available in this cloud session, stopping (exit 4)` (+ the reason when there is one) | Same for a `--cloud` run; the docs add the concrete case `mode "spec" is not available in this cloud session, stopping (exit 4) — spec modes run only in local sessions`. | Error | Run spec mode locally. | rust/configs/fixtures/kiro/reference.exit-codes.md §Requested agent or mode unavailable |
| `stopping (exit 4)` | Kiro CLI 2.37+: the stop message for an unavailable agent, which for a V2-format agent also names `kiro-cli agent upgrade <directory>`. | Error | Upgrade the agent config and retry. | rust/configs/fixtures/kiro/reference.exit-codes.md §Requested agent or mode unavailable |
| lifecycle statuses | Model lifecycle values published in the model catalog: `Active`, `Experimental`, `EOL` (e.g. Claude Sonnet 4.0 is `EOL`). | Info/Warning | Do not treat `EOL` as routable. | rust/configs/fixtures/kiro/models.md §Inference endpoint regions |
| session mode | Kiro's documented V3 session modes are `--mode default` and `--mode spec` (`vibe` is an alias of `default`); the flag applies to new and resumed runs, V2 runs ignore it, and a run that names `--agent` ignores `--mode` with a stderr warning. `--mode spec` in a `--cloud` run stops with exit code 4. | Info | See behaviours.md. | rust/configs/fixtures/kiro/cli.headless.md §Session mode |

## Configuration error statuses (MCP)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| JSON syntax error with position | "In Kiro IDE 1.5.49 or later, a syntax error names its line and column, so go to that position first. The message does not include the file's contents." | Error | Fix that position; do not expect the file echoed back. | rust/configs/fixtures/kiro/mcp.configuration.md §Troubleshooting configuration |
| unservable `redirectUri` | "A `redirectUri` Kiro cannot serve is reported as a configuration error on the server rather than ignored": port must be present and 1-65535, host `127.0.0.1` or `localhost`, scheme `http`, no query string or fragment. | Error | Fix the value. | rust/configs/fixtures/kiro/mcp.configuration.md §Redirect URI formats |
| OAuth issuer mismatch | Not an error code but a documented failure class: Kiro compares the URL in protected-resource metadata against the `issuer` field of the authorization-server metadata "character-for-character… a mismatch aborts discovery". | Error | Fix the metadata at the source; "Do not add client-side normalization or bypasses." | rust/configs/fixtures/kiro/mcp.configuration.md §OAuth issuer mismatch |
| tool validation exclusion | `The following tools have been excluded due to validation errors` — a tool fails if its name exceeds 64 characters (including server prefix), contains characters outside `^[a-zA-Z][a-zA-Z0-9_]*$`, or has an empty description. | Error | Fix the server's tool spec. | rust/configs/fixtures/kiro/mcp.md §Tool validation errors |
| large-description warning | `The following tools have been large descriptions which may impact agent performance` — a description over 10,000 characters; the tool still works. | Warning | Ask the maintainer to shorten it. | rust/configs/fixtures/kiro/mcp.md §Large description warnings |

## Not established

- Kiro does not publish exit codes for the **IDE** surface, for **Kiro Web**, **Mobile**,
  **Crew**, or for `kirocrew` subcommands, nor for a failed model request.
- Kiro serves no HTTP API that this port targets; the only published HTTP surface is the
  Kiro CLI's connection to Kiro's backend services (firewall allowlist page at
  /docs/privacy-and-security/firewalls) and the Crew Gateway API
  (/docs/crew/api) — no status table for either was extracted here.
- Enterprise Management's KGL `Publish` error codes are enumerated on
  /docs/enterprise/enterprise-management/kgl but were not extracted for this table.
- Kiro publishes **no** MCP server status enum of its own: the words `connecting` and
  `failed` as server states, and the CLI command `mcp auth` with a 0/1 exit contract,
  were carried in the 2026-12-14 table from **Droid's** documentation. They are on no
  kiro.dev page and were removed above; Kiro's documented evidence for a failed server
  is the per-symptom troubleshooting guidance (`/docs/mcp` *Troubleshooting*, *Tool
  validation errors*) rather than a status string.
- No live run of `kiro-cli` was performed from this host (no account), so nothing above is
  an observed exit status.

Cite the source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.