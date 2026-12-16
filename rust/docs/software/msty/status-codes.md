# Msty — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Msty Studio is a closed-source GUI application (Tauri
desktop + a web app) with no CLI, so it has **no exit codes and no documented
HTTP status codes of its own** — it consumes provider APIs rather than serving
them, except for the local services below (Remote Tools connector, Vibe CLI
Proxy, Sidecar, Local AI/MLX engines), whose status codes the platform does not
publish. This table therefore records every **status state Msty surfaces to the
user** — license/entitlement states, feature-availability states, and the
documented failure conditions — from Msty's own documentation. What was checked
and not found is listed under "Not established"; nothing there is invented.

## Entitlement / account states surfaced to the user

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| Aurum-restricted feature | "Some provider types and options require Aurum. The app marks restricted choices." — a provider type or option that the current license cannot use is marked in the app | Info (with restriction) | Choose a non-restricted provider, or upgrade; a restricted choice is not an error | docs.msty.ai/studio/v3/managing-models/online-providers (source: `content/v3/2.managing-models/1.online-providers.md` in github.com/cloudstack-llc/msty-studio-docs, observed 2026-12-13) |
| License key required | "Add your license key to unlock paid features." — a licensed-only control is inactive without a key | Info | Enter the Aurum license key under Settings > License and Access | docs.msty.ai/studio/v2/settings/settings (`content/v2/10.settings/0.settings.md`, "License and Access") |
| License routing by key prefix | "If your Aurum License Keys begins with `MSTY-`" → subscription/invoices via the Stripe Customer Portal; otherwise via the Lemon Squeezy customer portal | Info | Use the portal matching the key prefix | docs.msty.ai/studio/v2/how-tos/manage-license (`content/v2/14.how-tos/0.manage-license.md`) |
| Activation management | License keys and device activations are managed in the Msty Activation Management Portal (or Lemon Squeezy for licences purchased on/before 21 Dec 2025) | Info | Deactivate a device there before moving the licence | `content/v2/14.how-tos/0.manage-license.md` |
| Enterprise vs release line | "Enterprise features are currently supported in Msty Studio 2.x. Msty Studio 3.x does not currently support Enterprise features." Latest supported Enterprise line: 2.9.11; automatic updates 2.x→3.x are disabled for Enterprise customers | Warning | Stay on the 2.x line for Enterprise features | docs.msty.ai/studio/v2/enterprise/overview (`content/v2/12.enterprise/0.overview.md`) |
| Platform/feature gating | "The available sections depend on the platform and enabled features. For example, local-engine controls appear on desktop." — a documented feature simply is not present on that platform | Info | Do not treat a missing control as a bug | docs.msty.ai/studio/v3/settings/settings (`content/v3/14.settings/0.settings.md`) |
| Web-app availability | "The web app has separate version and availability requirements" for Remote Tools; use the 2.x documentation when connecting from the 2.x web interface | Info | Match client version to docs version | docs.msty.ai/studio/v3/settings/remote-connections (`content/v3/14.settings/3.remote-connections.md`) |
| Plan-gated connector | "This feature requires access to Remote Tools on your plan." — the Remote Tools connector is unavailable on lower tiers | Info | Upgrade, or use local models directly | `content/v3/14.settings/3.remote-connections.md` |

## Documented failure conditions Msty reports (no numeric codes)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| Unsupported advanced option | "If you try to add them to a model that doesn't support them, they will be ignored or an error may be thrown." — an advanced parameter/provider option unsupported by the model is silently ignored or rejected upstream | Warning → Error | Check the provider's docs for supported settings; the rejection carries the provider's own status | docs.msty.ai/studio/v2/managing-models/advanced-configs (`content/v2/2.managing-models/7.advanced-configs.md`); v3 wording: "An unsupported option can cause the provider to reject a request" (`content/v3/2.managing-models/5.model-parameters.md`) |
| MCP tool does not connect | "If a tool does not connect — Recheck the URL or command, required values, and authentication. Use the tool's console to inspect errors. For command-based servers, verify the required executable is installed and reachable." | Error | Fix the server URL/command/credentials; inspect the tool's console | docs.msty.ai/studio/v3/toolbox/tools (`content/v3/11.toolbox/0.tools.md`) |
| Missing runtime or adapter | "If Msty reports a missing runtime or adapter, follow the setup guidance before starting the session." (Local AI as agent) | Error | Install/start the local service, then retry | docs.msty.ai/studio/v3/agent-mode (`content/v3/4.agent-mode/0.index.md`) |
| Local server unreachable | "The server must remain running and reachable while you use its models." — an external model server (Ollama/LM Studio/OpenAI-compatible) that goes down breaks its models | Error | Keep the server up; `localhost` means the machine running Msty | docs.msty.ai/studio/v3/managing-models/external-servers (`content/v3/2.managing-models/4.external-servers.md`) |
| Model discovery unavailable | "If model discovery is unavailable, add a custom model using the exact model ID recognized by the server." | Warning | Enter the exact model ID manually | `content/v3/2.managing-models/4.external-servers.md` |
| Azure fetch limitation | "**Azure OpenAI:** enter the deployment name as a custom model. Msty cannot fetch Azure deployment names." | Warning | The deployment name must be typed by hand | docs.msty.ai/studio/v3/managing-models/online-providers (`content/v3/2.managing-models/1.online-providers.md`) |
| Session history unavailable | "Session history depends on the selected agent; Msty shows a notice when it is unavailable." | Info | Resume is best-effort per agent | docs.msty.ai/studio/v3/agent-mode/sessions-and-permissions (`content/v3/4.agent-mode/1.sessions-and-permissions.md`) |
| Tool-call not guaranteed | "A successful connection does not guarantee every request will use a tool. The model chooses from the tools made available to it." | Info | A connected MCP server is not a guarantee the model calls it | `content/v3/11.toolbox/0.tools.md` |
| Data-loss states (web) | "Msty Studio saves data locally on your browser. This means that if you clear your browser cache or browser data, you will lose your Msty data." (web); Clear Data "will delete all of your data and cannot be undone"; restore "will replace all existing data" | Warning | Back up before clearing/restoring; export regularly | docs.msty.ai/studio/v2/settings/data-backups (`content/v2/10.settings/6.data-backups.md`) |

## Not established

- **Exit codes:** none exist to record — Msty Studio ships no command-line
  interface in its documentation (the only command shown is `open -a
  MstySidecar` to launch the Sidecar app, which has no documented exit codes).
  Checked: the full v2 + v3 documentation sets in
  github.com/cloudstack-llc/msty-studio-docs (fetched 2026-12-13).
- **HTTP status codes served:** the Remote Tools connector, Vibe CLI Proxy
  local service, Sidecar and the Local AI/MLX engines all serve local HTTP(S)
  endpoints (connection URLs, tunnel URLs, configurable ports), but Msty
  publishes no status-code list for them. Checked:
  `content/v3/14.settings/3.remote-connections.md`,
  `content/v3/2.managing-models/7.vibe-cli-proxy.md`,
  `content/v2/10.settings/0.settings.md` (service config sections).
- **HTTP status codes consumed:** Msty relays provider errors but publishes no
  mapping table (e.g. 429 → a specific Msty message); the only documented
  rate/limit surface is the `quotaManagement` advanced config
  (`tokensPerMinute`, `requestsPerDay`), documented in behaviours.md.
- License/entitlement error strings (e.g. what the app shows when activation
  fails) are not published in the docs.