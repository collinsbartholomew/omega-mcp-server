# Cursor — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Cursor's own documentation no longer exists at a
Cursor-branded host — as of 2026-12-13 `docs.cursor.com` and `cursor.com/docs/*`
redirect into the xAI "Grok Build" documentation (`docs.grok.com/build/...`),
the product's successor documentation, which still documents the Cursor
surfaces (`~/.cursor/`, `cursor-agent`, `cursor.com`). This table therefore uses
(1) the current Grok Build documentation for the client's own error states and
its APIs, and (2) the live Cursor-branded repositories (`cursor/plugins`,
`cursor/terraform-provider-cursor`) for what the Cursor platform still documents
directly. That the original host is gone is itself recorded per row. A dated
observation backs each row; nothing is inferred from third-party mirrors.

## Client-side error states (editor / agent)

Source: docs.grok.com/build/agents-window/help/troubleshooting/agent-issues and
.../network (the pages that replaced Cursor's troubleshooting docs; fetched
2026-12-13; they still document Cursor-era paths).

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| "Agent Execution Timed Out" | "Grok Build's extension host didn't finish starting within 60 seconds, so Agent features couldn't initialize. The same root cause shows up as 'Timeout waiting for EverythingProvider' in network diagnostics." | Error (startup, 60 s) | Export logs (Main/Window/Extension Host), check Output → Extension Host; on managed machines add exclusions for endpoint-security software | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |
| "Timeout waiting for EverythingProvider" | Same extension-host startup failure, as reported by the network diagnostic | Error (startup) | Same as above | docs.grok.com/build/agents-window/help/troubleshooting/network |
| `<filename> is too large (4MB limit)` | Cloud Agent web attachment over the 4 MB limit (shown by `cursor.com/agents`) | Error (limit) | Reduce or split the file; see the cloud-agent attachment limits page | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |
| "suspicious activity" | "This message appears when your request is blocked as a security measure. VPNs can sometimes trigger it." | Error (security) | Turn off VPN; start a new chat; wait minutes; sign in with a different auth method (Google or GitHub) | docs.grok.com/build/agents-window/help/troubleshooting/network |
| Own-key rejection | "If a key is invalid or rejected by the provider, requests using that provider fail until you update or remove the key." | Error (auth) | Update or remove the key in Settings > Models | docs.grok.com/build/agents-window/help/models-and-usage/api-keys |
| Usage-limit notification | "You'll see a notification in the editor" when the included pool is exhausted | Info (quota) | Use prepaid credit, wait for the weekly reset, or upgrade | docs.grok.com/build/agents-window/help/models-and-usage/usage-limits |
| HTTP/2 proxy block | "Grok Build uses HTTP/2 for streaming responses. Some corporate proxies (like Zscaler) block HTTP/2." | Warning (network) | Settings > Network → **HTTP Compatibility Mode** = HTTP/1.1, then restart | docs.grok.com/build/agents-window/help/troubleshooting/network |
| Cloud Agent stuck "Loading…" on web | A secure web gateway (Cloudflare WARP, Zscaler, Netskope) "scanning `cursor.com` responses as downloads and holding the agent stream until it closes. The desktop app uses a different connection, so it is unaffected." | Warning (network) | Exclude `cursor.com` and `*.cursor.com` from TLS inspection and file scanning | docs.grok.com/build/agents-window/help/troubleshooting/network |
| DNS failure after VPN disconnect | "Grok Build can inherit DNS settings from a previously active VPN. If AI features or agents fail with DNS errors after disconnecting a VPN" | Error (DNS) | Fully restart Grok Build (a window reload is not enough) | docs.grok.com/build/agents-window/help/troubleshooting/network |
| Minimum version gate | A "Minimum version policy" troubleshooting page exists in the current docs | Warning (version) | Update; self-hosted diagnostics: `cursor-agent worker debug` | docs.grok.com/build/agents-window/help/troubleshooting/minimum-version; docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |
| Self-hosted pool diagnostic | "Check the Cloud Agents dashboard or call `GET /v0/private-workers/summary`" for capacity/run-start failures | Info (diagnostic) | Query that endpoint before scaling | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |

## HTTP status codes the platform serves (its own APIs)

Source: docs.grok.com/build/agents-window/api (Grok Build API overview; the same
page documents authentication and rate limits).

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| 429 (rate limit) | "All APIs implement rate limiting… the default is 20 requests per minute." On a 429, "the `X-RateLimit-Limit` header shows the limit that applied" | Error (rate limit) | Read `X-RateLimit-Limit`; per-endpoint budgets differ (table below in behaviours.md) | docs.grok.com/build/agents-window/api |
| 401/403 (auth) | "The Admin, Analytics, AI Code Tracking, and Bugbot APIs accept Basic Authentication" (API key as username, empty password); Cloud Agents API also accepts `Authorization: Bearer <key>`; "The Origin API uses Bearer credentials" | Error (auth) | Use the documented scheme per API; key formats: Admin `crsr_…`, Terraform provider accepts `key_`, `crsr_`, `grok_` | docs.grok.com/build/agents-window/api; github.com/cursor/terraform-provider-cursor README |
| Origin API scope rule | "Team Admin API keys with the `admin:*` scope do not authenticate to Origin" | Error (auth) | Use Origin CLI / personal key / app JWT for Origin | docs.grok.com/build/agents-window/api |

## Statuses the Cursor-branded repositories still document

Source: github.com/cursor/terraform-provider-cursor (README, fetched 2026-12-13;
pushed 2026-11-25) and github.com/cursor/plugins (fetched 2026-12-13).

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `CURSOR_TOKEN` unset/invalid | The Terraform provider's required setting: "Required. Raw `key_`, `crsr_`, and `grok_` API keys are exchanged for a session token automatically." | Error (auth) | Set a valid key; the provider exchanges it for a session token | github.com/cursor/terraform-provider-cursor README |
| `CURSOR_TEAM_API_KEY` missing | "Team Admin API key. Optional; needed only for Origin grants keyed by `user_email`." | Warning (scope) | Only set when using email-keyed grants | github.com/cursor/terraform-provider-cursor README |
| `CURSOR_ORGANIZATION_API_KEY` missing | "Organization Admin API key. Optional; needed only for Origin grants keyed by `group_name`." | Warning (scope) | Only set when using group-keyed grants | github.com/cursor/terraform-provider-cursor README |
| Hook failure | Plugin hooks run commands at lifecycle events (`afterFileEdit`, `afterAgentResponse`, `subagentStop`, `stop`); `stop` carries `"loop_limit": 3` in the official advisor plugin | Warning | A failing hook command is a per-event failure; loop_limit caps repeats | github.com/cursor/plugins (advisor/hooks/hooks.json) |

## Not established

- **Exit codes:** the editor has none (GUI). The successor Terminal UI (`grok`)
  and the legacy CLI (`cursor-agent`) exist, but the successor docs publish no
  exit-code table; the legacy `cursor-agent` CLI's exit codes were Cursor-era
  documentation that is no longer served. Checked:
  docs.grok.com/build/cli/reference (subcommand list, no exit codes),
  docs.grok.com/build/cli/headless-scripting, and the Cursor-branded GitHub
  repos. Recorded as absent rather than guessed.
- The original docs.cursor.com error-code/usage pages are only reachable through
  web archives, which were rate-limiting this workstation on 2026-12-13
  (HTTP 429 from web.archive.org; a snapshot list exists for
  docs.cursor.com/account/rate-limits, timestamp 20250626045154) — the
  successor pages above are the live equivalent and were used instead.