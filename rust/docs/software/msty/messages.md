# Msty — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** Msty Studio publishes its UI strings through its
documentation — every quoted line below is verbatim from a docs.msty.ai page
(source markdown in github.com/cloudstack-llc/msty-studio-docs, fetched
2026-12-13). Msty does not publish a message catalogue, a CLI's stderr strings,
or an API error schema, so the table is "the documented strings that a user (and
therefore the bridge) can meet", each mapped to the status state from
status-codes.md that carries it. Error text coming from a *provider* is relayed
by Msty unchanged and is not catalogued here — the only documented Msty-side
statement about that is quoted in the last row.

## Provider connection messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Provider form (info) | "API access and billing are managed by the provider. An Msty license does not supply a provider API key or include its usage charges." | Msty never supplies or proxies credentials; a licensed Msty can still have zero working providers | Configure a provider explicitly (see behaviours.md) | docs.msty.ai/studio/v3/managing-models/online-providers (`content/v3/2.managing-models/1.online-providers.md`) |
| OpenAI-compatible setup | "**OpenAI-compatible providers:** enter the inference endpoint required by that service. Many use a base URL ending in `/v1`." | The custom-endpoint prompt | Enter the full base URL including `/v1` | `content/v3/2.managing-models/1.online-providers.md` |
| Azure limitation | "**Azure OpenAI:** enter the deployment name as a custom model. Msty cannot fetch Azure deployment names." | Fetch Models will not list Azure deployments | Type the deployment name as a custom model | `content/v3/2.managing-models/1.online-providers.md` |
| BYO provider (v2) | "If your provider exposes an OpenAI-compatible API, you can connect it by using an OpenAI-compatible endpoint in Model Providers." (listed uses: "Self-hosted gateways / Enterprise AI platforms / Private inference endpoints that follow the OpenAI API format") | The documented any-provider channel | Add the endpoint under Model Providers | docs.msty.ai/studio/v2/managing-models/online-providers (`content/v2/2.managing-models/1.online-providers.md`) |
| External server reachability | "The server must remain running and reachable while you use its models. Use the address reachable from the computer running Msty; `localhost` refers to that computer." | A down local server breaks its models mid-session | Keep the server up; use a routable address | docs.msty.ai/studio/v3/managing-models/external-servers (`content/v3/2.managing-models/4.external-servers.md`) |
| Endpoint defaults | "**Ollama:** enter the service endpoint, commonly `http://localhost:11434`"; "**LM Studio:** use the server's API endpoint, commonly `http://localhost:1234/v1`. If its API authentication is enabled, enter the API key too." | The documented default endpoints (and that LM Studio may need a key) | Use the endpoint the server actually listens on | `content/v3/2.managing-models/4.external-servers.md` |
| Discovery fallback | "If model discovery is unavailable, add a custom model using the exact model ID recognized by the server." | Fetch Models failed/unsupported | Enter the exact model ID | `content/v3/2.managing-models/4.external-servers.md` |
| Vibe CLI Proxy onboarding | "Install the proxy and review and accept the notice shown in the app." | The proxy ships a notice that must be accepted before use | Accept after review | docs.msty.ai/studio/v3/managing-models/vibe-cli-proxy (`content/v3/2.managing-models/7.vibe-cli-proxy.md`) |
| Vibe CLI Proxy scope | "The proxy runs locally, while requests to connected models go to their providers." | The proxy is a local relay, not a Msty-hosted gateway | Expect direct provider auth | `content/v3/2.managing-models/7.vibe-cli-proxy.md` |
| Agent-mode model selection | "Gemini CLI applies model selection at session start; start a new session to use another model." | A per-agent quirk: model is fixed at session start | Start a new session to switch models | docs.msty.ai/studio/v3/agent-mode (`content/v3/4.agent-mode/0.index.md`) |

## Tool / MCP messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Tool connect failure | "If a tool does not connect — Recheck the URL or command, required values, and authentication. Use the tool's console to inspect errors. For command-based servers, verify the required executable is installed and reachable." | The documented MCP failure triage | Recheck URL/command/values/auth; inspect the tool console | docs.msty.ai/studio/v3/toolbox/tools (`content/v3/11.toolbox/0.tools.md`) |
| Tool availability caveat | "A successful connection does not guarantee every request will use a tool. The model chooses from the tools made available to it." | Connected ≠ called | No fix; design prompts that need the tool | `content/v3/11.toolbox/0.tools.md` |
| Per-server advice | "Use the configuration supplied by the MCP server's author. Authentication, required environment values, and installed dependencies vary by server." | No Msty-wide env contract; copy the author's config | Use the server author's config verbatim | `content/v3/11.toolbox/0.tools.md` |

## Licensing / entitlement messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Feature restriction | "Some provider types and options require Aurum. The app marks restricted choices." | A UI-marked entitlement boundary | Upgrade or choose an unrestricted option | docs.msty.ai/studio/v3/managing-models/online-providers (`content/v3/2.managing-models/1.online-providers.md`) |
| Licence prompt | "Add your license key to unlock paid features." | Paid features locked until a key is entered | Add the key in Settings > License and Access | docs.msty.ai/studio/v2/settings/settings (`content/v2/10.settings/0.settings.md`) |
| Licence portal routing | "If your Aurum License Keys begins with `MSTY-`, then you can manage your yearly subscription or view invoices through our Stripe Customer Portal" (otherwise the Lemon Squeezy Customer Portal) | Which billing portal owns the key | Use the matching portal | docs.msty.ai/studio/v2/how-tos/manage-license (`content/v2/14.how-tos/0.manage-license.md`) |
| Enterprise release notice | "Enterprise features are currently supported in Msty Studio 2.x. Msty Studio 3.x does not currently support Enterprise features." | Version-gated capability | Stay on 2.x for Enterprise | docs.msty.ai/studio/v2/enterprise/overview (`content/v2/12.enterprise/0.overview.md`) |
| Enterprise update policy | "Automatic updates from 2.x to 3.x are disabled for Enterprise customers, so existing Enterprise installations remain on the supported 2.x release line." | Upgrade suppression is deliberate | Do not force the 3.x upgrade | `content/v2/12.enterprise/0.overview.md` |
| Platform gating | "The available sections depend on the platform and enabled features. For example, local-engine controls appear on desktop." | Control absence is expected | Check platform support before debugging | docs.msty.ai/studio/v3/settings/settings (`content/v3/14.settings/0.settings.md`) |
| Plan gating | "This feature requires access to Remote Tools on your plan." | Connector is plan-gated | Upgrade to enable | docs.msty.ai/studio/v3/settings/remote-connections (`content/v3/14.settings/3.remote-connections.md`) |
| Web version note | "The web app has separate version and availability requirements. Use the 2.x documentation when connecting from the current 2.x web interface." | Docs are versioned with the app | Read the matching version's docs | `content/v3/14.settings/3.remote-connections.md` |

## Credential-handling messages (what the platform tells the operator)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Remote Tools URL | "The copied URL includes the connection token. Treat it like a credential and keep it out of screenshots, shared chats, and public documents." | The connector URL is a bearer credential | Never share it | docs.msty.ai/studio/v3/settings/remote-connections (`content/v3/14.settings/3.remote-connections.md`) |
| Environments | "Values are hidden by default. Use **Show values** only when you need to inspect them." / "Avoid putting real credentials in shared screenshots or example exports." / "Restoring replaces existing environments, so export the current set first if you want to keep it." / "The base environment cannot be deleted." | Environment variables are Msty's named-secret store, hidden by default | Export before restore; never screenshot | docs.msty.ai/studio/v3/workspaces/environment (`content/v3/13.workspaces/1.environment.md`) |
| Sidecar token | "You can set a custom token for Sidecar by adding a `.token` file to the Sidecar app data directory. On Mac, this is typically located at `~/Library/Application Support/MstySidecar`. On Windows, it is usually found at `%APPDATA%\MstySidecar`." + "echo -n $(openssl rand -hex 40) > ~/path/to/MstySidecar/.token" + "Then, restart Sidecar to apply the new token. This token will be used for both local connections and remote connections via tunneling." | The one documented on-disk credential file in the product | Create/restart; the same token covers tunneled access | docs.msty.ai/studio/v2/how-tos/sidecar (`content/v2/14.how-tos/4.sidecar.md`) |
| Browser caveats | "If you're connecting to Sidecar from a Brave browser, disable the shield for Msty Studio. If the shield is enabled, this will block Studio from successfully connecting to Sidecar." / "Safari web browser unfortunately has constraints which do not allow for direct access to Msty Studio Desktop or Sidecar." | Documented browser incompatibilities | Disable the Brave shield; use tunneling/Tailscale for Safari | `content/v2/14.how-tos/4.sidecar.md` |

## Data / session messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Web data location | "Msty Studio saves data locally on your browser. This means that if you clear your browser cache or browser data, you will lose your Msty data." | Web state is browser-local | Back up regularly | docs.msty.ai/studio/v2/settings/data-backups (`content/v2/10.settings/6.data-backups.md`) |
| Restore semantics | "Restoring data will replace all existing data." / "If you want to clear all of your data, you can do so by clicking the **Clear Data** button in the **Settings** section. This will delete all of your data and cannot be undone." | Destructive replace/clear | Export first | `content/v2/10.settings/6.data-backups.md` |
| Logs | "Clearing the log display is temporary; clearing the log file permanently deletes its entries." | Two distinct log-clearing actions | Clear display for readability only | docs.msty.ai/studio/v3/settings/settings (`content/v3/14.settings/0.settings.md`) |
| Lost & Found | "Very rarely, your browser may create a new database unexpectedly. When that happens, your previous workspaces may not appear in the app but **Lost & Found** can help you find and recover them easily." | Orphaned-workspace recovery path | Scan App Data / Scan Folder | docs.msty.ai/studio/v2/settings/lost-and-found (`content/v2/10.settings/7.lost-and-found.md`) |
| Agent session resume | "Session history depends on the selected agent; Msty shows a notice when it is unavailable." | Resume is agent-dependent | Check the agent's own session store | docs.msty.ai/studio/v3/agent-mode/sessions-and-permissions (`content/v3/4.agent-mode/1.sessions-and-permissions.md`) |
| Agent permissions | "**Allow Always** grants broader approval than a single action; use the wording and scope of the current request to decide." / "An operating mode can change what the agent is allowed to do. Review its description before switching modes, especially one that permits access outside the selected folder." | Permission escalation warnings | Read the request scope before allowing | `content/v3/4.agent-mode/1.sessions-and-permissions.md` |
| Missing runtime | "If Msty reports a missing runtime or adapter, follow the setup guidance before starting the session." | Local AI not runnable | Run the setup guidance | docs.msty.ai/studio/v3/agent-mode (`content/v3/4.agent-mode/0.index.md`) |

## Not established

- Msty's in-app error toast/strings (invalid API key, failed fetch, network
  error text) are not published; the docs only describe the *situations*, quoted
  above.
- No CLI stderr strings exist (no CLI), and no provider-error relay format is
  documented: "An unsupported option can cause the provider to reject a
  request" (`content/v3/2.managing-models/5.model-parameters.md`) is the
  platform's only statement about provider-side rejection.