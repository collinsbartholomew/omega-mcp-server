# Trae — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** TRAE is a closed-source ByteDance IDE (no CLI, no
published error enum), but its official documentation publishes a complete
numeric error-code table with verbatim messages
(https://docs.trae.ai/ide/error-codes) — so this table is that table, row for
row, plus the account-state pages the same docs publish (device limit,
region restriction, plan quotas, throttling). This is exactly "the statuses it
surfaces to a user". Where the docs do not publish a code, the row says so.

## TRAE's own error codes (verbatim from the docs)

Source: https://docs.trae.ai/ide/error-codes (fetched 2026-12-13; the page's own
title is "Error codes - Documentation - TRAE" and its table columns are
"Error Code / Error Message / Cause & Solution"). TRAE has no CLI, so there are
no exit codes; every code below is an in-app error state.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| -1 | "Server error, please try again later." — TRAE's own service is unstable | Error (transient) | Retry; if repeated, check DNS/network reachability of TRAE's domains | docs.trae.ai/ide/error-codes |
| 600 | "Data access error, please try again later." — local database access timed out under concurrent tasks | Error (transient) | Reduce application windows and concurrent tasks, then retry | docs.trae.ai/ide/error-codes |
| 700 | "Request blocked by current network. Please check your network proxy or contact your network administrator to whitelist the following domain: {domain}" | Error (network policy) | Have the network admin allowlist the `{domain}` from the message | docs.trae.ai/ide/error-codes |
| 800 | "Insufficient disk space. Please free up disk space and try again." | Error (environment) | Free disk space on the device | docs.trae.ai/ide/error-codes |
| 976 | "Request timed out, possibly due to device screen shutdown causing process or network interruption. Please try again later" | Error (device sleep) | Keep the device awake during long tasks | docs.trae.ai/ide/error-codes |
| 979 | "Your input may contain sensitive words. Please check and resend." — input or code context tripped the profanity filter | Error (content) | Edit the input/open files; close unrelated files; resend | docs.trae.ai/ide/error-codes |
| 980 | "Service request failed, please check the system network proxy settings and try again." | Error (proxy) | Fix OS/IDE proxy settings | docs.trae.ai/ide/error-codes |
| 983 | "Message may contain sensitive words. Please check and resend." — model *output* tripped the filter | Error (content) | Rephrase instructions/context, or switch model | docs.trae.ai/ide/error-codes |
| 984 | "Incorrect model name, please verify it matches the provider's name." — custom-model name wrong/absent | Error (config) | Correct the model ID to the provider's exact name | docs.trae.ai/ide/error-codes |
| 986 | "No results. Please try again or ask your question in the Chat panel." — inline chat produced no valid response | Error (format) | Modify instructions/context and retry | docs.trae.ai/ide/error-codes |
| 987 | "Output is too long, please enter 'continue' to get more." — reply auto-truncated | Info (truncation) | Send/click "Continue" to resume generation | docs.trae.ai/ide/error-codes |
| 991 | "Model has heavy traffic. Please try again later." — docs: model returned a null response ("hallucination") | Error (transient) | Switch model or retry | docs.trae.ai/ide/error-codes |
| 992 | "Model response failed, please try again later." — stream interruption or data-format error | Error (transient) | Retry after a short wait | docs.trae.ai/ide/error-codes |
| 993 | "Model response timeout, please try again later." — network request timed out | Error (timeout) | Check local network; switch models if the model is overloaded | docs.trae.ai/ide/error-codes |
| 995 | "Request service timeout, please check your network configuration and try again." | Error (timeout) | Same triage: network first, then model load | docs.trae.ai/ide/error-codes |
| 997 | "Request service failed, please check your network configuration and try again." — enterprise gateway/proxy/VPN/certificate failure | Error (network) | Switch network (e.g. hotspot), disable VPN, or allowlist TRAE services | docs.trae.ai/ide/error-codes |
| 1001 | "Authentication error, please log in again and try again." — credentials expired | Error (auth) | Log out and log in again | docs.trae.ai/ide/error-codes |
| 1002 | "Authorization failed, please log in again and try again." — credentials expired | Error (auth) | Log out and log in again | docs.trae.ai/ide/error-codes |
| 2001 | "Request failed. Please try again later." — TRAE backend temporary instability | Error (transient) | Retry later | docs.trae.ai/ide/error-codes |
| 3003 | "Model Request failed, please try again later." — model services unstable | Error (transient) | Retry later | docs.trae.ai/ide/error-codes |
| 3004 | "The model is experiencing high traffic, please try again later" — **"The request triggered a rate limiting policy."** | Error (rate limit) | Retry off-peak; do not hammer | docs.trae.ai/ide/error-codes |
| 4001 | "Request failed. Please try again later." — TRAE server error | Error (transient) | Retry later; contact TRAE if persistent | docs.trae.ai/ide/error-codes |
| 4007 | "Request throttled. Please try again later." — **"The request triggered a rate limiting policy."** | Error (rate limit) | Retry during off-peak hours | docs.trae.ai/ide/error-codes |
| 4010 | "Risky account detected. You have been automatically logged out." | Error (security) | Log in again and secure the account | docs.trae.ai/ide/error-codes |
| 4011 | "AI Chat usage today has reached the limit." — daily AI chat count limit | Error (quota) | Retry tomorrow (or raise the plan) | docs.trae.ai/ide/error-codes |
| 4013 | "AI service is not available in the current region now." — IP-based region restriction | Error (region) | The service is restricted for the current region's IP | docs.trae.ai/ide/error-codes |
| 4015 | "Your request has been blocked due to risks associated with your account/IP address. If you think this is an error, please contact us via email feedback@mail.trae.ai." | Error (security) | Contact feedback@mail.trae.ai | docs.trae.ai/ide/error-codes |
| 4021 | "The number of sessions today has reached the upper limit, please come back tomorrow." — daily session cap | Error (quota) | Retry tomorrow | docs.trae.ai/ide/error-codes |
| 4022 | "Request failed. Please create a new session and try again." — context length exceeds the model's max token limit | Error (context) | Start a new chat and re-ask | docs.trae.ai/ide/error-codes |
| 4023 | "Model list has been updated. Please confirm and try again." — backend updated the model list | Info | Re-issue the request | docs.trae.ai/ide/error-codes |
| 4027 | "The argument schema for mcp tool is incompatible with current model. Please switch/fix the MCP server, or switch models." | Error (compatibility) | Switch model or fix the MCP server | docs.trae.ai/ide/error-codes |
| 4028 | "{original error information provided by the model provider}" — a custom model returned its provider's own error, forwarded verbatim | Error (relayed provider error) | Handle per the provider's message; this row is where the provider's status enters TRAE | docs.trae.ai/ide/error-codes |
| 4050 / 4051 / 4052 | "The request has timed out. Please try again later." — model resources tight; request queue timed out | Error (timeout/queue) | Retry off-peak | docs.trae.ai/ide/error-codes |
| 4054 | "Model Request failed, please try again later." — the request of a *custom* model failed | Error (config/provider) | Check the custom model service is available and the configuration is correct | docs.trae.ai/ide/error-codes |
| 7000 | "The current model does not support questions containing images." | Error (capability) | Remove images or switch to a vision-capable model | docs.trae.ai/ide/error-codes |
| 1000000 | "Unknown system error, please try again later." — client database exception | Error (transient) | Retry later; contact TRAE if persistent | docs.trae.ai/ide/error-codes |
| 2000000 | "Unknown system error, please try again later." — client database exception | Error (transient) | Same as 1000000 | docs.trae.ai/ide/error-codes |
| 4000002 | "Model thinking limit reached, please enter 'Continue' to get more." — reasoning rounds exceeded | Info (limit) | Give clearer instructions to reduce reasoning rounds | docs.trae.ai/ide/error-codes |
| 4000003 | "An error occurred during model processing. Please try again or switch the model." — model returned invalid JSON | Error (transient) | Retry or switch model | docs.trae.ai/ide/error-codes |
| 4000009 | "Loop was detected in the model and the request has been interrupted. Please retry or rephrase your input." — repeated tool calls | Error (loop guard) | Switch model or start a new chat | docs.trae.ai/ide/error-codes |
| 4000012 | "Loop was detected in the model and the request has been interrupted. Please retry or rephrase your input." — same content repeatedly generated; request proactively interrupted | Error (loop guard) | Modify input and retry, or switch model | docs.trae.ai/ide/error-codes |
| 4000100 / 4000101 | "Unknown system error, please try again later." — a task suspended >24h fails on resume due to cache expiry | Error (stale state) | Start a new task | docs.trae.ai/ide/error-codes |
| 8000001 | "Unknown system error, please try again later." — TRAE internal exception | Error (transient) | Restart TRAE; contact support if persistent | docs.trae.ai/ide/error-codes |
| 13000000 | "Tool call failed due to model hallucination. Try creating a new task to resolve it." | Error (hallucination) | Re-run the task in a new chat | docs.trae.ai/ide/error-codes |

## Account / entitlement states (documented separately from the code table)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| Device limit reached | "A TRAE account can be signed in on up to 3 devices at the same time." Clients counting: TRAE, TraeWork Desktop, TRAE Mobile ("TraeWork Web does not count"). Clicking Log in at the limit "takes you to the Device limit reached page… click Sign out to sign out of your account on one or more other devices". Signing out a device signed into multiple clients signs all of them out | Warning (page state) | Sign out another device; count = 3, not per-client | docs.trae.ai/ide/device-limit |
| Region restriction | "AI service is not available in the current region now." (error 4013) plus the "Supported countries and regions" page | Error | Nothing to fix client-side; region is IP-decided | docs.trae.ai/ide/error-codes; docs.trae.ai/ide/supported-countries-and-regions |
| Plan quota exhausted | "After your monthly Basic Usage is exhausted, you will no longer be able to use AI chat." On-Demand Usage: "Only Lite, Pro, Pro+, and Ultra users can use the On-demand Usage feature"; each accumulated $3 triggers payment; settlement on toggle-off and at membership end; "If payment fails, you will not be able to continue using TRAE's AI services. The system backend automatically retries payment every 3 minutes." | Error (quota) → Warning | Enable On-Demand Usage or wait for the monthly reset | docs.trae.ai/ide/on-demand-usage |
| Free-tier model lock | New plans table: the $0/month plan's "Model selection" is "Auto mode only" | Info (tier state) | A paid tier is required for manual model selection | docs.trae.ai/ide/new-plans-and-billing |
| Model list updated | Backend model-list update surfaces as code 4023 | Info | Re-issue the request | docs.trae.ai/ide/error-codes |
| Privacy mode off | "Privacy mode is only effective when your TRAE account is logged in. Once logged out, Privacy mode is no longer active." | Info | Keep the account logged in for privacy mode to apply | docs.trae.ai/ide/privacy-mode |

## Not established

- TRAE publishes no CLI, so there are **no exit codes** to record.
- The codes above are all TRAE publishes: a verbatim copy of its error-codes
  table plus the account-state pages. TRAE does not publish an HTTP-status
  mapping for its backend (the docs give codes, not HTTP statuses), and for a
  custom model the provider's own error arrives verbatim under code 4028 rather
  than being mapped — so the provider's 401/429 shapes are documented in the
  provider's folder, not here.
- The internal names of the code (e.g. what the codebase calls 4007) are not
  published; only the number and message are.