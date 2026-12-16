# ChatGPT-Desktop — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** "everything that affects agentic work" for the ChatGPT
desktop app means: how the app is configured and with what precedence, its
session/state handling, its usage/rate-limit and tier behaviour, its transport
(WebSocket/TLS) requirements, what it does when the account (its only
credential) is invalid or over-limit — and, because this is one of the
account-gated clients, the last section answers concretely what the desktop app
**does** accept: its Codex view reads the same `~/.codex/config.toml` the Codex
CLI reads (documented to cover the "Codex desktop app"), the app honours a
ChatGPT account and its workspace policies, and there is no app-level provider
file for ChatGPT models. Every row cites help.openai.com (fetched 2026-12-13);
the gap is stated, not hidden.

## Configuration and precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| No provider config for ChatGPT models | The app has no provider/base-URL/key surface for its own models: identity is the ChatGPT account sign-in; model choice is a picker, and availability is entitlement/policy-driven | A port cannot add a ChatGPT-model provider by editing a file; the account is the only channel | help.openai.com/en/articles/10258669; help.openai.com/en/articles/20001625 |
| Codex view configuration (the file channel) | "This setup supports local Codex workflows in: **Codex CLI**, **Codex desktop app**, **Codex VS Code extension**" — `~/.codex/config.toml` with `model = "openai.gpt-5.6-sol"`, `model_provider = "amazon-bedrock"`, `[model_providers.amazon-bedrock.aws] {region, wire_api = "responses"}`; "The OpenAI-hosted API is not in the request path." | The desktop app's Codex side can be pointed at Amazon Bedrock — a documented, citable provider channel for this app | help.openai.com/en/articles/20001253 |
| Version floor for that channel | "Codex desktop app or VS Code extension version 26.429.30905 or later" (CLI 0.128.0+) | Older desktop builds cannot use the Bedrock config | help.openai.com/en/articles/20001253 |
| Credential resolution order | "Codex checks authentication in this order: 1. `AWS_BEARER_TOKEN_BEDROCK` 2. AWS SDK credential chain" — "If `AWS_BEARER_TOKEN_BEDROCK` is set, Codex uses it first." "Do not use `OPENAI_API_KEY` for this configuration." | Env var beats the AWS SDK chain; a stale `OPENAI_API_KEY` is explicitly not consulted | help.openai.com/en/articles/20001253 |
| Config schema ownership | The `~/.codex/config.toml` schema (`[model_providers.<id>]`, `env_key`, `wire_api`) is Codex CLI's; the desktop app is documented to read the same file, and the schema itself is documented in the codex-cli folder of this port (`rust/docs/software/codex-cli`, source: github.com/openai/codex) | A writer that produces a valid Codex CLI provider config is documented to reach the desktop app's Codex view | help.openai.com/en/articles/20001253; openai/codex `docs/config.md` |
| Model availability is server/workspace-decided | "In a managed workspace, model availability can depend on workspace settings and role-based access controls. A model that is available to another member might not be available to you." "This navigation update does not change your workspace's existing access permissions, security settings, governance controls, or spend model." | Config cannot override workspace policy; the effective model list is per-workspace | help.openai.com/en/articles/10258669; help.openai.com/en/articles/20001276 |
| Malformed/unknown settings | Not documented for the app itself. For the shared Codex config, the CLI's strict config rejects unknown fields — that behaviour is documented under codex-cli and is not separately re-documented for the desktop app | A malformed `config.toml` fails the Codex view through the CLI's own rules | openai/codex `codex-rs/core/src/config/schema.rs` (see rust/docs/software/codex-cli); app-side behaviour not published |

## Session / state handling

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Per-conversation length limit | "You've reached the maximum length for this conversation" — "This limit applies to one conversation, even on a paid plan." Recovery: "Branch in new chat" from an earlier reply, or "New chat" + paste the key passages | Long agentic runs must be segmented by design; the client does not auto-compact | help.openai.com/en/articles/7996703 |
| Chat branching | "Continue from an earlier reply… The new chat includes the conversation up to that reply. Later messages stay in the original chat." / "A branch that starts near the end of a long chat can hit the limit again." | Branching preserves prefix state, not suffix state | help.openai.com/en/articles/7996703 |
| Project context | "Members of a shared project can see its sources." — a reply can be saved via "Add to project sources" and re-used by a new chat in the same project | Project-scoped context survives chat replacement | help.openai.com/en/articles/7996703 |
| Cross-surface sync | "Cloud Work chats sync across web, mobile, and desktop. Work chats started on web or mobile appear in the desktop app… Codex is not selectable on web or mobile, but supported desktop Codex chats can be accessed from the **Remote** tab in the ChatGPT mobile app." | State is account-synced for Chat/Work; Codex sessions are desktop-only with mobile read access | help.openai.com/en/articles/20001276 |
| Temporary chat | Documented collection article: temporary chat "handles personalization, chat history, model improvement, and retention" differently, and "what changes when you save a chat" | Retention/routing of data changes per mode | help.openai.com/en/articles/8914046 |
| Account separation | Account switching: "up to 2 separate ChatGPT accounts at a time… Only one account is active at a time. Each account keeps its own chats, files, memory, settings, and subscriptions." Rolling out on iOS/Android; web supports all plan types; Enterprise owners "can allow or block account switching" | Two accounts max signed in; per-account state is isolated | help.openai.com/en/articles/20001068 |

## Usage limits, rate limits, tier transitions

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Token-metered shared allowance | "Starting in December, Plus, Pro, and Business plans' usage allowance will be shared across ChatGPT and Codex… Your usage for ChatGPT and Codex will be measured in tokens… Instant chat will not draw from your usage." | One pool across surfaces; model choice changes burn rate ("More advanced models and complex tasks generally use more of your allowance") | help.openai.com/en/articles/20001625 |
| Limit visibility | "You will be able to see your combined remaining usage and reset times in Settings → Usage." | Reset time is user-visible; a bench can read the plan's own meter | help.openai.com/en/articles/20001625 |
| On hitting the limit | "If you reach your limit, you can wait for it to reset, upgrade your plan, or buy credits to continue using eligible features." Credits: "Credits pay for eligible usage after included limits are reached. They do not unlock models your plan cannot access, combine subscriptions, or transfer usage between accounts." | Exhaustion is a hard stop with three documented exits; credits do not widen model access | help.openai.com/en/articles/20001625; help.openai.com/en/articles/20001559; help.openai.com/en/articles/12642688 |
| Device/card policy as a routing gate | "Device limit reached": "you can't use that paid account on this device. You may see the warning when you sign in or be signed out after a later check"; applies to Go/Plus/Pro 100/200/500; Free and Business/Enterprise/Edu "do not count toward the limit"; "Device limits are separate from the number of accounts signed in at the same time"; "signing out of an account does not guarantee that another paid account becomes eligible" | Entitlement can expel mid-session — an agentic run can lose its account at any later check | help.openai.com/en/articles/20001559 |
| Automation friction | CAPTCHAs: "OpenAI uses CAPTCHAs in ChatGPT to help minimize bot activity and spam… you may encounter [them] when using ChatGPT on web, iOS, and Android." Suspicious Activity Alerts fire on "Unusual Sign-In Behavior", "Inconsistent Usage Patterns: Sudden spikes in activity", "Multiple Concurrent Sessions" | Automated-looking traffic is actively discouraged; a bench should expect CAPTCHAs/alerts, and "These alerts are often cautionary" but "may also impact your access to certain features" | help.openai.com/en/articles/8184038; help.openai.com/en/articles/10471992 |
| Tier → model availability | Plans gate models: the free tier is "Auto mode only" style restrictions per plan; "Additional new models become available after you upgrade" patterns (ChatGPT model access doc); "GPT-4o and additional models were deprecated in ChatGPT on February 13, 2026. These models will continue to be available in the API." | Model availability is a subscription state, and deprecations move per surface | help.openai.com/en/articles/20001051; help.openai.com/en/articles/10258669 |

## Transport, streaming, timeouts

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| WebSocket dependency | "Some ChatGPT and Codex features use secure WebSocket connections in addition to standard HTTPS requests. If your organization blocks WebSocket traffic by default, some features may stall, disconnect, or fail to stream updates correctly." ChatGPT: `wss://ws.chatgpt.com` — "Conversation updates and notifications". Codex: `wss://chatgpt.com/` — "Codex model sampling and streaming". TCP 443, `Upgrade: websocket` | Streaming and live updates ride WebSockets; a blocking proxy silently degrades the run | help.openai.com/en/articles/9247338 |
| Idle-timeout/frame-size policy | "If sessions connect but later stall or disconnect, check idle timeout and maximum frame or message-size policies for WebSocket traffic." | Long agentic turns can be cut by middlebox idle timeouts | help.openai.com/en/articles/9247338 |
| Domain allowlist | A published domain list for corporate networks (`*.chatgpt.com`, `*.openai.com`, `desktop.chat.openai.com`, `*.oaiusercontent.com`, `challenges.cloudflare.com`, `*.oaistatsig.com`, etc.) — "Please make sure that they are not blocked on your company network, and that any web/URL filtering is not responding with unexpected content" | A filtered response body (not a block) is itself a documented failure mode | help.openai.com/en/articles/9247338 |
| TLS inspection breaks the app | macOS desktop app: "Network configuration issue" alert incl. "Looks like [certificate] is the wrong SSL certificate..."; "SSL inspection / decryption on your network may lead to SSL errors and disrupt access to the app." | Corporate TLS inspection is a first-class documented outage cause for the desktop client | help.openai.com/en/articles/9247338 |
| Cloudflare Zero Trust | Dedicated article for the macOS/iOS apps | Zero Trust breaks app access until configured | help.openai.com/en/articles/10496569 |
| Upload limits | File downloads: "Ensure that the file downloaded is less than the file size limit of 512 MB"; "files generated by ChatGPT expire quickly" | Generated artifacts are ephemeral and size-bounded | help.openai.com/en/articles/7996703 |
| Voice transport (adjacent) | "ChatGPT Voice connects to OpenAI servers over UDP port 3478" (IP list at chatgpt-voice.json; TCP 443 fallback) | Only if voice is in scope | help.openai.com/en/articles/9247338 |

## Missing / invalid credential behaviour (the app's only credential is the account)

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Sign-in is the auth | "Phone number required" for the Windows/macOS app; account sign-in gates everything | No provider key exists to be missing for ChatGPT models — the account is the credential | help.openai.com/en/articles/7996703 |
| Expired/risky session | 1001/1002-equivalent states: "Authentication error, please log in again and try again." is documented for TRAE; for ChatGPT the analogous published states are "We detect suspicious activity." / "Unusual Activity Detected" and "Suspicious Activity Alerts" | An agentic run is ejected mid-session by security checks, not by a key rotation | help.openai.com/en/articles/7996703; help.openai.com/en/articles/10471992 |
| Bedrock credential absence | "If `AWS_BEARER_TOKEN_BEDROCK` is set, Codex uses it first. Otherwise, Codex falls back to the AWS SDK credential chain." | The Codex view fails only when neither the env var nor the AWS chain yields credentials | help.openai.com/en/articles/20001253 |
| Model-capacity failure | "Selected model is at capacity. Please try a different model" | Capacity is a per-model transient state; switching model is the documented remedy | help.openai.com/en/articles/10258669 |

## The operator's "every provider" test — what ChatGPT-Desktop DOES accept

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| 1. The Codex config file (the only file channel) | `~/.codex/config.toml` — documented as read by "Codex desktop app"; the Bedrock guide shows `model`, `model_provider`, and a provider block; the general `[model_providers.<id>]` schema (base_url, `env_key`, `wire_api`) is Codex CLI's documented schema | An **OpenAI-compatible or Responses-API provider** can be configured for the app's Codex view through this file — the concrete answer to "it has no config file" | help.openai.com/en/articles/20001253; openai/codex docs/config.md (schema in rust/docs/software/codex-cli) |
| 2. Environment variables for that path | `AWS_BEARER_TOKEN_BEDROCK` (first), then the AWS SDK credential chain: `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_SESSION_TOKEN`, `AWS_PROFILE`/named profile, `aws login`/SSO | Credentials enter by env/SDK chain, never in the file | help.openai.com/en/articles/20001253 |
| 3. Account-level identity | ChatGPT sign-in (Free/Go/Plus/Pro 100/200/500/Business/Enterprise/Edu); Sign in with ChatGPT extends the identity to external apps | The account selects the model catalogue | help.openai.com/en/articles/20001410 (Sign in with ChatGPT) |
| 4. Org-level policy | Workspace settings and RBAC: "model availability can depend on workspace settings and role-based access controls"; Enterprise owners can allow/block account switching; SSO/SCIM/User Management collections exist; "spend model" is workspace-governed | The effective provider/model set can be narrowed centrally | help.openai.com/en/articles/10258669; help.openai.com/en/articles/11750701; help.openai.com/en/collections/11585137-sso-scim-and-user-management |
| 5. Network-level policy | The allowlist article is aimed at IT admins (domains, WebSocket, Zero Trust, SSL inspection) | Network policy can silently remove features | help.openai.com/en/articles/9247338 |
| 6. MCP registration | **Not documented for the ChatGPT desktop app** in the help-centre pages fetched — no mcp.json path, no settings page for MCP servers is published for ChatGPT (MCP-style tool connections appear as "skills"/"plugins" content in the ChatGPT collection, and Codex-side MCP would follow the Codex CLI's documented config, not the app's) | Named gap: an MCP server cannot be registered through a documented ChatGPT-Desktop channel | Checked: help.openai.com/en/collections/3742473-chatgpt full index (fetched 2026-12-13); skill/plugin articles reference workspace-managed access, not a per-user config file |

**Gap, stated plainly:** for ChatGPT *models*, the app takes no provider config
at all — the account is the configuration. The one documented provider channel
is the Codex view's `~/.codex/config.toml` (Bedrock being the documented worked
example; the CLI's general `[model_providers.<id>]` schema is what makes it
per-provider). Closing the ChatGPT-side gap would need an OpenAI-published
provider/base-URL surface for ChatGPT models, which does not exist in the
documentation.

## Not established

- Retry/backoff: the app publishes no client-side retry parameters; the
  documented remedies are user actions (Regenerate, new chat, wait for reset).
- Concurrency limits: none documented (only CAPTCHA/Suspicious-Activity
  heuristics that punish "Multiple Concurrent Sessions" and "sudden spikes").
- Pagination/idempotency: not applicable/not documented for this client.
- The new desktop app's release/version channel (auto-update behaviour) is not
  documented in the fetched pages; only the coexistence of "ChatGPT" and
  "ChatGPT Classic" is.