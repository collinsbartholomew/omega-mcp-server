# Trae — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** TRAE is closed-source with no CLI and no published error
enum, but its documentation publishes the exact message strings verbatim
(https://docs.trae.ai/ide/error-codes) — so this table is the message catalogue in
its own words, grouped by what a caller must recognise (transient vs quota vs
auth vs network vs MCP vs content-filter vs custom-model relay). Codes are
repeated here so a message can be matched without opening status-codes.md;
status-codes.md holds the cause/solution text for each. `{…}` marks an
interpolated field exactly as the docs show it.

## Transient / service-side messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| -1 | "Server error, please try again later." | TRAE's own service is unstable | Retry; check domain reachability if repeated | docs.trae.ai/ide/error-codes |
| 600 | "Data access error, please try again later." | Local DB access timed out under concurrent tasks | Reduce windows/concurrent tasks | docs.trae.ai/ide/error-codes |
| 2001 | "Request failed. Please try again later." | Backend temporary instability | Retry later | docs.trae.ai/ide/error-codes |
| 3003 | "Model Request failed, please try again later." | Model services unstable | Retry later | docs.trae.ai/ide/error-codes |
| 4001 | "Request failed. Please try again later." | TRAE server error | Retry later; contact TRAE if persistent | docs.trae.ai/ide/error-codes |
| 992 | "Model response failed, please try again later." | Stream interruption or data-format error | Retry after a short while | docs.trae.ai/ide/error-codes |
| 4000003 | "An error occurred during model processing. Please try again or switch the model." | Model returned invalid JSON | Retry or switch model | docs.trae.ai/ide/error-codes |
| 1000000 | "Unknown system error, please try again later." | Client DB exception | Retry later | docs.trae.ai/ide/error-codes |
| 2000000 | "Unknown system error, please try again later." | Client DB exception | Retry later | docs.trae.ai/ide/error-codes |
| 8000001 | "Unknown system error, please try again later." | Internal exception | Restart TRAE | docs.trae.ai/ide/error-codes |

## Rate-limit / quota / queue messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 3004 | "The model is experiencing high traffic, please try again later" | Docs state plainly: "The request triggered a rate limiting policy." | Retry off-peak; bench must not treat as rejection of the route | docs.trae.ai/ide/error-codes |
| 4007 | "Request throttled. Please try again later." | "The request triggered a rate limiting policy." | Retry during off-peak hours | docs.trae.ai/ide/error-codes |
| 4050 | "The request has timed out. Please try again later." | Model resources tight; queue timed out | Retry off-peak | docs.trae.ai/ide/error-codes |
| 4051 | "The request has timed out. Please try again later." | Same queue-timeout condition | Retry off-peak | docs.trae.ai/ide/error-codes |
| 4052 | "The request has timed out. Please try again later." | Same queue-timeout condition | Retry off-peak | docs.trae.ai/ide/error-codes |
| 4011 | "AI Chat usage today has reached the limit." | Daily AI chat count cap | Retry tomorrow | docs.trae.ai/ide/error-codes |
| 4021 | "The number of sessions today has reached the upper limit, please come back tomorrow." | Daily session cap | Retry tomorrow | docs.trae.ai/ide/error-codes |
| quota exhaustion (no code) | "After your monthly Basic Usage is exhausted, you will no longer be able to use AI chat." | Plan quota exhausted state | Enable On-Demand Usage (Lite/Pro/Pro+/Ultra only) | docs.trae.ai/ide/on-demand-usage |
| payment failure (no code) | "If payment fails, you will not be able to continue using TRAE's AI services. The system backend automatically retries payment every 3 minutes." | Billing retry loop documented as 3-minute automatic retries | Fix payment; manual refresh retries | docs.trae.ai/ide/on-demand-usage |

## Auth / account-security messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 1001 | "Authentication error, please log in again and try again." | Expired credentials | Log out/in | docs.trae.ai/ide/error-codes |
| 1002 | "Authorization failed, please log in again and try again." | Expired credentials | Log out/in | docs.trae.ai/ide/error-codes |
| 4010 | "Risky account detected. You have been automatically logged out." | Security risk on the account | Log in again, secure the account | docs.trae.ai/ide/error-codes |
| 4015 | "Your request has been blocked due to risks associated with your account/IP address. If you think this is an error, please contact us via email feedback@mail.trae.ai." | Account/IP risk block | Email feedback@mail.trae.ai | docs.trae.ai/ide/error-codes |
| device limit (page) | "Device limit reached" page; "click Sign out to sign out of your account on one or more other devices" | 3-device cap hit | Sign out another device | docs.trae.ai/ide/device-limit |

## Network / environment messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 700 | "Request blocked by current network. Please check your network proxy or contact your network administrator to whitelist the following domain: {domain}" | Firewall block | Allowlist `{domain}` | docs.trae.ai/ide/error-codes |
| 800 | "Insufficient disk space. Please free up disk space and try again." | Out of disk | Free space | docs.trae.ai/ide/error-codes |
| 976 | "Request timed out, possibly due to device screen shutdown causing process or network interruption. Please try again later" | Device slept mid-task | Keep device active | docs.trae.ai/ide/error-codes |
| 980 | "Service request failed, please check the system network proxy settings and try again." | Proxy misconfig | Fix proxy settings | docs.trae.ai/ide/error-codes |
| 993 | "Model response timeout, please try again later." | Network request timed out | Check network; switch models | docs.trae.ai/ide/error-codes |
| 995 | "Request service timeout, please check your network configuration and try again." | Network request timed out | Check network; switch models | docs.trae.ai/ide/error-codes |
| 997 | "Request service failed, please check your network configuration and try again." | Enterprise gateway/proxy/VPN/cert failure | Switch network; disable VPN; allowlist TRAE services | docs.trae.ai/ide/error-codes |
| 4013 | "AI service is not available in the current region now." | IP-region restriction | Region is IP-decided | docs.trae.ai/ide/error-codes |

## Content-filter messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 979 | "Your input may contain sensitive words. Please check and resend." | Input/open-file tripped profanity rules | Edit input or close unrelated files | docs.trae.ai/ide/error-codes |
| 983 | "Message may contain sensitive words. Please check and resend." | Model *output* tripped the filter | Rephrase, or switch model | docs.trae.ai/ide/error-codes |

## Model / custom-model / MCP messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 984 | "Incorrect model name, please verify it matches the provider's name." | Custom-model name wrong | Match the provider's exact model name | docs.trae.ai/ide/error-codes |
| 986 | "No results. Please try again or ask your question in the Chat panel." | Inline chat produced nothing usable | Modify instructions/context | docs.trae.ai/ide/error-codes |
| 987 | "Output is too long, please enter 'continue' to get more." | Auto-truncated reply | Send "continue" | docs.trae.ai/ide/error-codes |
| 991 | "Model has heavy traffic. Please try again later." | Docs: model "gave a null response" | Switch model or retry | docs.trae.ai/ide/error-codes |
| 7000 | "The current model does not support questions containing images." | No vision capability | Remove images or switch model | docs.trae.ai/ide/error-codes |
| 4022 | "Request failed. Please create a new session and try again." | Context exceeds the model's max token limit | Start a new chat | docs.trae.ai/ide/error-codes |
| 4023 | "Model list has been updated. Please confirm and try again." | Backend model-list update | Re-issue request | docs.trae.ai/ide/error-codes |
| 4027 | "The argument schema for mcp tool is incompatible with current model. Please switch/fix the MCP server, or switch models." | MCP tool schema/model mismatch | Switch model or fix the MCP server | docs.trae.ai/ide/error-codes |
| 4028 | "{original error information provided by the model provider}" | Custom-model provider error, forwarded verbatim | Handle per the provider's message | docs.trae.ai/ide/error-codes |
| 4054 | "Model Request failed, please try again later." | Custom model request failed | Check service availability and configuration | docs.trae.ai/ide/error-codes |
| 4000002 | "Model thinking limit reached, please enter 'Continue' to get more." | Reasoning rounds exceeded | Clearer instructions; continue | docs.trae.ai/ide/error-codes |
| 4000009 | "Loop was detected in the model and the request has been interrupted. Please retry or rephrase your input." | Repeated tool calls | Switch model / new chat | docs.trae.ai/ide/error-codes |
| 4000012 | "Loop was detected in the model and the request has been interrupted. Please retry or rephrase your input." | Same content repeatedly generated | Modify input; switch model | docs.trae.ai/ide/error-codes |
| 4000100 | "Unknown system error, please try again later." | Suspended >24h task fails on resume (cache expiry) | New task | docs.trae.ai/ide/error-codes |
| 4000101 | "Unknown system error, please try again later." | Same stale-task condition | New task | docs.trae.ai/ide/error-codes |
| 13000000 | "Tool call failed due to model hallucination. Try creating a new task to resolve it." | Hallucinated tool invocation | Re-run in a new chat | docs.trae.ai/ide/error-codes |

## Documented UI strings that are not error codes

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Auto mode | "After enabling the Auto mode, the system will not use the custom models added by you." | Auto mode excludes custom models from routing | Disable Auto mode to use custom models | docs.trae.ai/ide/auto-mode |
| Auto-Run | "It is recommended not to enable 'Auto Run' mode unless necessary. This mode bypasses all security checks and may result in high-risk operations being executed without warning." | Warning text for command auto-run | Keep auto-run off unless trusted | docs.trae.ai/ide/auto-run-and-security |
| Auto-Run MCP | "All external MCP server connections require your explicit authorization the first time." | First-connect authorization requirement | Approve each new server once | docs.trae.ai/ide/auto-run-and-security |
| Privacy mode | "Privacy mode is only effective when your TRAE account is logged in. Once logged out, Privacy mode is no longer active." | Privacy depends on login state | Stay logged in | docs.trae.ai/ide/privacy-mode |
| MCP disclaimer | "MCP servers are built and maintained by third parties. TRAE does not review or endorse these servers and is not responsible for their behaviour, any failures of MCP server calls, or the data they return." | Vendor disclaimer | Vet servers yourself | docs.trae.ai/ide/model-context-protocol |
| Sandbox note | "The current security policy does not involve network access." + "when read-write and read-only permissions conflict, read-only permissions take precedence" | Sandbox scope statement | Do not assume network isolation | docs.trae.ai/ide/sandbox |
| Max mode | "Enabling Max mode will significantly increase costs, as it requires processing a much larger number of context tokens." | Cost warning | Leave off for everyday work | docs.trae.ai/ide/max-mode |

## Not established

- TRAE's non-error UI strings (buttons, panels, onboarding copy) are not
  catalogued by the platform as messages; only the strings above are published
  as documentation text.
- No CLI stderr strings exist (no CLI), and no message catalogue beyond the
  error-codes page is published. Checked: the full English documentation set at
  docs.trae.ai/ide/* via the site's own rendered pages (fetched 2026-12-13).