# ChatGPT-Desktop — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the desktop app is closed-source with no message
catalogue in a repository, but OpenAI's help centre publishes the exact strings
its users see (the "Troubleshooting ChatGPT Error Messages" article is literally
a list of quoted messages). Every row below quotes a help-centre string
verbatim and maps it to the status state from status-codes.md that carries it.
Message-state pairs are cross-referenced there; the point of this file is that a
reader can match the string itself.

## Error / status messages (verbatim)

Source: https://help.openai.com/en/articles/7996703-troubleshooting-chatgpt-error-messages
unless another article is named (fetched 2026-12-13).

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| transient server/local | "Something went wrong." | Temporary server issue or local setup problem | Refresh, new chat, check status page, clear cache, incognito, disable extensions, disable VPN, switch network | help.openai.com/en/articles/7996703 |
| network | "A network error occurred." | Cannot reach OpenAI's servers | Disable VPN/proxy; disable Web Protect; private window; switch network | help.openai.com/en/articles/7996703 |
| network (WebSocket) | "An error occurred while connecting to the websocket." | Same, on the WebSocket transport | Same network triage | help.openai.com/en/articles/7996703 |
| security | "We detect suspicious activity." / "Unusual Activity Detected" | Traffic "may resemble automated or unusual behavior" | Disable flagged-IP VPNs, restart, private window, stop sharing the account, change password | help.openai.com/en/articles/7996703 |
| local interference | "There was a problem preparing your chat." | Extension or URL blocker interfered with loading | Disable script blockers; incognito | help.openai.com/en/articles/7996703 |
| generation failure | "There was an error generating a response." | ChatGPT "is unable to produce an answer" | Click Regenerate; restart; disable VPN; switch browser/network | help.openai.com/en/articles/7996703 |
| per-conversation limit | "You've reached the maximum length for this conversation" | Limit on one conversation, "even on a paid plan" | Branch in new chat from an earlier reply, or new chat | help.openai.com/en/articles/7996703 |
| hang | "Thinking…/Generating…/Working…" (endless spinner) | Response never completes | Wait 30–60s; Stop generating → Regenerate; new chat; hard refresh or "reload the desktop app"; sign out/in | help.openai.com/en/articles/7996703 |
| file/export | "Download failed" / "File Not Found" | Generated file missing/expired (or >512 MB) | Enable Code Interpreter for CustomGPTs; re-download promptly | help.openai.com/en/articles/7996703 |
| render failure | "Blank screen, frozen page, or endless loading" | App renders nothing | Hard refresh / force-reload desktop app; sign out/in; clear chatgpt.com site data | help.openai.com/en/articles/7996703 |
| onboarding | "Phone number required" | Desktop (Windows/macOS) verification demand | Add a mobile number from a supported country/region | help.openai.com/en/articles/7996703 |
| capacity | "Selected model is at capacity. Please try a different model" | Model temporarily unavailable even without a listed incident | Wait minutes and retry, or pick another model | help.openai.com/en/articles/10258669 |
| quota | "Usage limit reached" (shown beside a disabled option) | Model option disabled with a limit message/reset time | Wait until the reset time shown | help.openai.com/en/articles/10258669 |
| device policy | "Device limit reached" | Too many paid accounts used on one device; may appear at sign-in or on a later check | Use another permitted account; sign out via "Log into another account" | help.openai.com/en/articles/20001559 |
| card/device policy | "Too many subscriptions associated with this card or device. We can't complete this purchase," | Purchase blocked by device/card restriction (not a bank decline) | Use an existing permitted account; credits/resets don't clear it | help.openai.com/en/articles/20001559 |
| region | "OpenAI's services are not available in your country." | Unsupported country at sign-up/API key creation, or after travel to an unsupported region | Confirm the supported list; clear cache/cookies; another browser/incognito | help.openai.com/en/articles/7947663 |
| iOS device | "Unusual activity has been detected from your device. Try again later" | Device-level block (documented for iOS) | Sign out/in, reinstall, disconnect VPN, update; App Attest check in Safari | help.openai.com/en/articles/9247338 |
| TLS (macOS app) | "Network configuration issue" — "Looks like [certificate] is the wrong SSL certificate..." | SSL inspection/decryption on the network breaks the macOS desktop client | Disable SSL inspection for OpenAI domains; update app; involve IT | help.openai.com/en/articles/9247338 |
| upload network | Upload to files.oaiusercontent.com failure (screenshot; "asks you to check network access or contact your network administrator") | Network blocks the upload host | Allowlist `*.oaiusercontent.com` | help.openai.com/en/articles/9247338 |
| usage metering | Reset times in Settings → Usage | "You will be able to see your combined remaining usage and reset times in Settings → Usage." | Wait for reset / upgrade / buy credits | help.openai.com/en/articles/20001625 |

## Button / control labels the platform documents (recognition strings)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| recovery control | "Regenerate" | Retry the failed response | Click it after "There was an error generating a response." | help.openai.com/en/articles/7996703 |
| recovery control | "Stop generating" | Interrupts a hung completion | Click, then Regenerate | help.openai.com/en/articles/7996703 |
| session control | "Branch in new chat" (also shown as "Open new branch") | Continue from an earlier reply in a new chat | Use when a chat hits its length limit | help.openai.com/en/articles/7996703 |
| project control | "Add to project sources" | Save a reply's text into a project's Sources | Use to survive a full chat | help.openai.com/en/articles/7996703 |
| purchase flow | "Log into another account" | Offered after "Device limit reached" | Sign in with a permitted account | help.openai.com/en/articles/20001559 |
| app identity | "ChatGPT" vs "ChatGPT Classic" | The new desktop app vs the previous desktop app, which may both be installed | No migration required for Classic; new agent features are new-app only | help.openai.com/en/articles/20001276 |
| app navigation | "Chat" / "Work" / "Codex" | The three surfaces of the new desktop app on macOS and Windows; Recents holds Chat and Work; Codex "remains a separate view" | Choose per task; Codex history stays separate | help.openai.com/en/articles/20001276 |
| mobile relay | "Remote" tab (ChatGPT mobile app) | "supported desktop Codex chats can be accessed from the **Remote** tab in the ChatGPT mobile app" | Use to reach desktop Codex sessions from mobile | help.openai.com/en/articles/20001276 |

## Not established

- In-app toast/notification strings beyond those above (e.g. the exact quota
  banner text with a countdown) are not published verbatim; only "Usage limit
  reached" and the reset-time display are documented.
- The app's own HTTP error bodies are not published; the messages above are the
  user-visible surface. OpenAI's *API* error strings (e.g. "Rate limit reached
  for gpt-…") belong to the API/platform documentation and are not quoted here
  because the desktop app is documented through these app-level messages.