# Copilot Chat — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

All strings below are verbatim from the shipped `github.copilot-chat@0.48.1`
VSIX (`package.json`, `dist/extension.js`, pulled and read 2026-12-13). Placeholders
`{0}`/`{1}` are the extension's own `l10n.t` argument slots; `[Learn More]({1})`
links to `https://aka.ms/github-copilot-rate-limit-error` on every rate-limit
message. Note: placeholders resolve `retryAfter` seconds through a humanizer
(`<90` → `"N seconds"`, ≤5400 → `"M minutes"`, else `"H hours[ M minutes]"`).

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Agent mode limit | `Sorry, you have exceeded the agent mode rate limit. Please switch to ask mode and try again in {0}. [Learn More]({1})` | `agent_mode_limit_exceeded` | Switch modes | `github.copilot-chat@0.48.1` `dist/extension.js` (rate-limit message builder) |
| Model overloaded / upstream limited (Auto) | `Sorry, the upstream model provider is currently experiencing high demand. Please try again in {0}. [Learn More]({1})` | `model_overloaded` or `upstream_provider_rate_limit` on the Auto model | Wait | same |
| Model overloaded / upstream limited (non-Auto) | `Sorry, the upstream model provider is currently experiencing high demand. Please try again in {0} or consider switching to Auto. [Learn More]({1})` | Same, non-Auto | Wait or switch to Auto | same |
| Session limit (free/individual/pro) | `You've hit your session rate limit. Please upgrade your plan or wait {0} for your limit to reset. [Learn More]({1})` | `user_global_rate_limited` on free/individual/individual_pro plans | Upgrade or wait | same |
| Session limit (other plans) | `You've hit your session rate limit. Please wait {0} for your limit to reset. [Learn More]({1})` | `user_global_rate_limited` on other plans | Wait | same |
| Weekly limit (with absolute reset, Auto) | `You've reached your weekly rate limit. Please wait for your limit to reset on {0}. [Learn More]({1})` | `user_weekly_rate_limited` with `retryAfter`; `{0}` is a locale date-time built as `{month, day, hour, minute}` | Wait until the date | same |
| Weekly limit (with absolute reset, non-Auto) | `You've reached your weekly rate limit. Please switch to the Auto model to continue working or wait for your limit to reset on {0}. [Learn More]({1})` | Same, non-Auto | Switch to Auto or wait | same |
| Weekly limit (relative, Auto) | `You've reached your weekly rate limit. Please wait {0} for your limit to reset. [Learn More]({1})` | `user_weekly_rate_limited` without `retryAfter` | Wait | same |
| Weekly limit (relative, non-Auto) | `You've reached your weekly rate limit. Please switch to the Auto model to continue working or wait {0} for your limit to reset. [Learn More]({1})` | Same, non-Auto | Switch to Auto or wait | same |
| Per-model limit (Auto) | `You've hit the rate limit for this model. Please try again in {0}. [Learn More]({1})` | `user_model_rate_limited` on Auto | Wait | same |
| Per-model limit (non-Auto) | `You've hit the rate limit for this model. Please try switching to Auto or try again in {0}. [Learn More]({1})` | Same, non-Auto | Switch to Auto or wait | same |
| Integration limit | `Sorry, GitHub Copilot Chat is currently experiencing high demand. Please try again in {0}. [Learn More]({1})` | `integration_rate_limited` | Wait | same |
| Generic rate limit (Auto) | `Sorry, your request was rate-limited. Please wait {0} before trying again. [Learn More]({1})` | `rateLimited` with no recognised CAPI code, Auto | Wait | same |
| Generic rate limit (non-Auto) | `Sorry, your request was rate-limited. Please wait {0} before trying again or consider switching to Auto. [Learn More]({1})` | Same, non-Auto | Wait or switch to Auto | same |
| Monthly chat quota (free) | `You've reached your monthly chat messages quota. Upgrade to Copilot Pro or wait for your allowance to renew.` | `quota_exceeded` (incl. rewritten `free_quota_exceeded`) on the free plan | Upgrade or wait | same (`FTi`/quota message builder) |
| Premium quota (individual) | `You've exhausted your premium model quota. Please enable additional paid premium requests, upgrade to Copilot Pro+, or wait for your allowance to renew.` | `quota_exceeded` on individual | Enable paid requests/upgrade | same |
| Premium quota (individual_pro) | `You've exhausted your premium model quota. Please enable additional paid premium requests or wait for your allowance to renew.` | `quota_exceeded` on individual_pro | Same | same |
| Premium quota (org) | `You've exhausted your premium model quota. To continue working, switch to Auto. For additional paid premium requests, please reach out to your organization's Copilot admin or …` | Org plans | Switch to Auto / contact admin | same |
| Additional usage limit | `You cannot accrue additional premium requests at this time. Please contact [GitHub Support]({0}) to continue using Copilot.` | Additional-paid-request accrual blocked | Contact support | same |
| Auto-switch notice | `You have reached your additional usage limit for this month. We have automatically switched you to {0} which is included with your plan. [Configure additional spend]({1}) to keep going.` | `overage_limit_reached` — model auto-switched (individual plan; the org variant says "…contact your org…") | Configure spend or continue on the included model | same |
| Prompt filtered | `Sorry, your prompt was filtered by the Responsible AI Service. Please rephrase your prompt and try again. [Learn more](https://aka.ms/copilot-chat-filtered)` | `content_filter` on the prompt | Rephrase | same |
| Response filtered | `Sorry, the response was filtered by the Responsible AI Service. Please rephrase your prompt and try again. [Learn more](https://aka.ms/copilot-chat-filtered)` | Response-side filtering | Rephrase | same |
| Repo policy | `Document is blocked by repository policy` | A referenced document is blocked | Remove/replace the reference | same |
| Tool limit | `Tool limit exceeded ({n}/{128}). Click "Configure Tools" in the chat input to disable {n-128} tools and retry.` | Too many tools on a non-tool-search model | Disable tools | same |
| Prompt validation | `Prompt failed validation with the reason: {reason}. Please file an issue.` (reasons: `No messages provided`, `Invalid response token parameter`, `Function names must match ^[a-zA-Z0-9_-]+$`) | Request failed client-side validation | Fix the request | same |
| No choices | `Response contained no choices.` | A response arrived with zero choices | Retry | same |
| Version note | `Copilot Chat extension API version. Please upgrade Copilot Chat.` | API version mismatch between extension pieces | Upgrade the extension | same |
| Model list logs | `Copilot Chat known models list fetched successfully.` · `Copilot Chat known models list is not in the expected format. Defaulting to empty list.` | Remote known-models catalogue load | Empty list = wrong shape, not "no models" | same |
| Version banner (log) | `Copilot Chat Extension Version: {ext}, Completions Core Version: {core}` · `Copilot Chat: {version}, VS Code: {vscodeVersion}` | Diagnostic banner | — | same |
| Auth status (log) | `  Username: (not signed in) - check the GitHub Authentication output channel for more details` | Not signed in | Sign in | same |
| Unsupported tool type (warn log) | `Filtering out unsupported tool type: {json}` | A tool definition of an unsupported type was dropped from the request | Non-fatal; the request proceeds without that tool | same |
| Large file (warn) | `[FileSystemService] {path} is a LARGE file ({n}MB > 5MB)` | A selected file exceeds the 5 MiB read threshold | Expect performance impact | same |
| Large file (error) | `[FileSystemService] {path} EXCEEDS max file size. FAILED to read {n}MB > 5MB` | The file was refused | Split the file or exclude it | same |
| Auto-mode debug | `Auto-mode refresh unsupported: {message}` · `Auto-mode refresh unavailable` | Auto model routing could not refresh (a Node-fetch fallback covers network-process crashes) | Auto routing degrades gracefully | same |

## Not established

- **The `retryAfter`-humanizer's exact thresholds** were read as `<90` seconds →
  `"N seconds"`, ≤5400 → `"M minutes"`, else `"H hours[ M minutes]"`; the boundary
  conditions at exactly 90/5400 were not verified behaviourally.
- **Localized variants** (`package.nls.*.json`) exist for these strings; the
  en-US forms above are canonical.