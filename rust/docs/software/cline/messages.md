# Cline — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used (SOFTWARE):** messages Cline itself emits or rewrites —
host-side error rewrites, CLI stderr lines, storage/log texts, and the strings
its hub serves. Upstream provider bodies are deliberately excluded except where
Cline quotes or matches them verbatim (the detectors below are the recognition
surface a relay must reproduce).

**Sources:** repository at `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/repos-src/cline`
(commit `df56020eed56a6f375e39f04746968d41d0b4df6`, 2026-12-13; read 2026-12-14).
Evidence paths below are relative to that repository root. License Apache-2.0.

## Credential and key messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| missing-key rewrite | `Missing API key for provider "<providerId>". Add credentials in Settings, or switch providers.` — or, when the provider id is unknown, `Missing API key for the active provider. Add credentials in Settings, or switch providers.` | Body matched /\b(?:missing\|no)\s+authorization\s+header\b\|\bauthorization\s+header\s+is\s+required\b/i | Supply a key (env or settings) or switch provider | `apps/vscode/src/sdk/provider-credential-error.ts:1-13` |
| credential rejected (401/403, BYOK) | `Provider "<providerId>" rejected the configured credentials. Re-enter the API key in Settings → API Configuration (checking it is the right kind of key for this provider), or switch providers.` followed by a blank line and `Provider response: <raw body>` (the trailing part is omitted when the body is empty) | A BYOK provider rejected the key; the raw body alone is a dead end (Mistral answers an identical `{"detail":"Invalid API Key"}` for wrong/empty/wrong-scope keys) | Re-enter the key; do not retry unchanged | `apps/vscode/src/sdk/provider-credential-error.ts:15-27` |
| account sign-in required | `Unauthorized: Please sign in to Cline before trying again.` | The Cline-account provider needs an interactive sign-in | Sign in, then retry | `apps/vscode/src/shared/ClineAccount.ts:98`; matched in `apps/vscode/src/services/error/ClineError.ts:286` |
| logged-out UI state | `Whoops looks like you're logged out – click below to sign in` (with a "Sign in to Cline" button); once logged in the row shows `(Click "Retry" below)` instead | Usage-billing provider is unauthenticated | Sign in or retry | `apps/vscode/webview-ui/src/components/chat/ErrorRow.tsx` (auth branch) |

## Model / endpoint messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| model-not-found (Anthropic bare label) | `Model "<id>" was not found. The model may be retired or unavailable on your account, or the model ID or base URL may be wrong. Check the model ID and base URL in API Configuration settings, or switch to a different model, then retry.` | Raw body matched `^\s*model:\s*(\S+)\s*$` | Fix model id/base URL | `apps/vscode/src/sdk/message-translator.ts:2669-2686`; `apps/vscode/src/services/error/ClineError.ts:28-34` |
| model-not-found (text match) | `<raw message> The model may be retired or unavailable on your account, or the model ID or base URL may be wrong. Check the model ID and base URL in API Configuration settings, or switch to a different model, then retry.` (guidance appended) | Message matched /\bmodel\b[^.,;:]*\b(not[ _]?found\|does not exist\|no such model\|unknown model)\b/i | Fix model id/base URL | `apps/vscode/src/sdk/message-translator.ts:2688-2693` |
| not-found shown from status alone | `The model or endpoint was not found. The model may be retired or unavailable on your account, or the model ID or base URL may be wrong. Check the model ID and base URL in API Configuration settings, or switch to a different model, then retry.` | 404/405/410 with no recognizable text; the guidance is added only when the message does not already carry it | Fix model id/base URL | `apps/vscode/webview-ui/src/components/chat/ErrorRow.tsx` (notFoundGuidance); `apps/vscode/src/services/error/ClineError.ts:28-34` |
| Vertex global endpoint | `<raw> This model does not support the Vertex AI global endpoint. Switch Google Cloud Region from "global" to a specific region (e.g. "us-east5") in API Configuration settings, or choose a different model, then retry.` | providerId is `vertex` and the body says not available/supported/found in region/location … `global` (also `/\bregion:\s*global\b/i` and the `locations/global` + not-found/no-access/permission-denied shapes) | Change region or model | `apps/vscode/src/sdk/message-translator.ts:2661-2716` |
| free promotion ended (CLI) | `Free model promotion ended\nThe free promotion for this model has ended and it is no longer available.\nSelect another model to continue.\nOpen the model selector with /model.` | A `cline-free/` model's promotion ended; the id is gone from the catalog | Pick another model | `apps/cli/src/utils/cline-pass-errors.ts:44-52` |

## Rate-limit / quota messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| rate-limit row | `<errorMessage>` then `Request ID: <request_id>` when a request id is known | `ClineErrorType.RateLimit` rendering; the provider's own words are shown verbatim | Back off and retry | `apps/vscode/webview-ui/src/components/chat/ErrorRow.tsx` (RateLimit branch); id extraction in `apps/vscode/src/services/error/ClineError.ts:118-124` |
| not subscribed (SDK + CLI) | `No access to ClinePass subscription models yet. Subscribe to ClinePass, the low cost open weights model coding plan: <appBaseUrl>/dashboard/subscription?personal=true` | Body matched the not-subscribed detector; `<appBaseUrl>` is environment-resolved, so only the path is fixed | Subscribe or switch provider | `sdk/packages/llms/src/providers/errors.ts:40-51,119-124`; `apps/cli/src/utils/cline-pass-errors.ts:24-28` |
| org inference restriction | `Organization accounts cannot use ClinePass subscriptions. Go to /account -> change account to switch to your personal account for ClinePass` | An org account tried an individual inference subscription | Switch to a personal account | `sdk/packages/llms/src/providers/errors.ts:7-8,61-70,126-131` |
| ClinePass limit (CLI) | `ClinePass limit reached\n<detail>\nSwitch to Cline usage-based billing and retry with the Cline provider.\nInteractive CLI: open the model selector with /model, choose Cline, then retry.\nHeadless CLI: rerun with --provider cline.` (empty lines dropped) | Message bounded by `you have reached your` … `clinepass limit` … `please try again later.` | Switch to usage-based billing or wait | `apps/cli/src/utils/cline-pass-errors.ts:30-39`; `sdk/packages/llms/src/providers/errors.ts:9-11,132-138` |
| daily free-model limit (CLI) | `Daily free model limit reached\nYou've reached today's free usage limit for this model.\nTry again in <resetTime> or select another model.\nOpen the model selector with /model.` — or `Try again later or select another model.` when no `try again in ` marker exists | Message contains `free limit reached on model` | Wait for reset or pick another model | `apps/cli/src/utils/cline-pass-errors.ts:55-64`; `sdk/packages/llms/src/providers/errors.ts:12-13,148-162` |
| insufficient credits detail | `You have run out of credits.` (fallback when the structured `insufficient_credits` payload carries no message) | `code === "insufficient_credits"` with a numeric `current_balance` | Buy credits (the payload carries `buy_credits_url`) | `apps/vscode/src/sdk/message-translator.ts:2834-2848` |

## CLI stderr texts

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 1 | `invalid timeout "<value>" (expected integer >= 1)` | `--timeout` was not an integer ≥ 1 | Fix the flag | `apps/cli/src/main.ts:810-814` |
| 1 | `invalid auto-approve value "<value>" (expected "true" or "false")` | `--auto-approve` was not a boolean | Fix the flag | `apps/cli/src/main.ts:803-808` |
| (warn, exit stays 0) | `[warn] ignoring invalid --retries value "<value>" (expected integer >= 1)` | Bad `--retries` is ignored, not fatal | Optionally fix the flag | `apps/cli/src/main.ts:816-821` |
| 1 | `JSON output mode requires a prompt argument or piped stdin` | `--json` with nothing to run | Pass a prompt or pipe stdin | `apps/cli/src/cli.e2e.test.ts:184-193` (observed stderr) |
| 1 | `interactive mode is not supported with --json` | `--json` + interactive | Drop one flag | `apps/cli/src/runtime/interactive/preflight.ts:6-9` |
| 1 | `interactive mode requires a TTY (stdin/stdout must both be terminals)` | Interactive launch without a TTY | Attach a TTY or run headless | `apps/cli/src/runtime/interactive/preflight.ts:10-15` |
| 1 | `connect accepts only one of --stop, --restart or --cleanup-instance` | Mutually exclusive connect modes | Keep one | `apps/cli/src/main.ts:444-448` |
| 1 | `connect --cleanup-instance requires a channel` / `connect --restart requires a channel` | Channel-scoped flags without a channel | Pass the channel | `apps/cli/src/main.ts:449-452,463-466` |

## Storage / runtime texts

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| (log) | `[GlobalState] failed to read from <path>:` / `[Secrets] failed to write to <path>:` (name is the store label passed to the constructor) | A JSON store read threw (malformed file) or a write threw; the store degrades to its in-memory/empty state and does not crash | Treat the config as reset; see behaviours.md §malformed-config | `apps/vscode/src/shared/storage/ClineFileStorage.ts:78-101` |
| (throw) | `StateManager must be initialized before attempting to access state.` | Access before `initialize()` / after `dispose()` | Initialize first | `apps/vscode/src/core/storage/error-messages.ts:1` |
| (throw) | `StateManager has not been initialized` / `StateManager has already been initialized.` | `get()` before init; double `initialize()` | Fix lifecycle | `apps/vscode/src/core/storage/StateManager.ts:96,122` |
| (log) | `[StateManager] Failed to load task settings, defaulting to globally selected settings.` | Per-task `settings.json` unreadable; the run continues on global settings | Nothing — by design | `apps/vscode/src/core/storage/StateManager.ts:247` |
| (log) | `[StateHelpers] Failed to read global state from storage:` | Global-state batch read threw during initialize | Restart / repair the data dir | `apps/vscode/src/core/storage/utils/state-helpers.ts:82-84` |
| (throw) | `No fetch implementation is available. Pass one in the gateway or provider config.` | `ensureFetch` found no global `fetch` | Provide a fetch impl | `sdk/packages/llms/src/providers/http.ts:6-11` |
| (abort) | `Request timed out` | `fetchJson` aborted after `timeoutMs` (default 30 000 ms) | Retry or raise the timeout | `sdk/packages/llms/src/providers/http.ts:44-52` |
| (log) | `BannerService: Circuit breaker tripped` / `BannerService: Half-open recovery failed`, `will allow recovery attempt after 1 hour` | 3 consecutive banner-fetch failures opened the circuit breaker | Nothing — self-healing | `apps/vscode/src/services/banner/BannerService.ts:389-399` |

## Hub-served bodies

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 403 | `{"error":"unauthorized_browser"}` | Browser peer failed authorization | Re-authorize | `apps/cline-hub/src/server.ts:114` |
| 400 | `upgrade failed` | `/browser` WebSocket upgrade refused | Reconnect | `apps/cline-hub/src/server.ts:131` |
| 502 | `{"error":<message>}` (or `Failed to fetch marketplace catalog`) | Marketplace catalog fetch threw | Retry later | `apps/cline-hub/src/server.ts` (marketplace branch) |
| 404 | `not found` | Static asset miss | Fix the path | `apps/cline-hub/src/server/http.ts:174,188` |

## Detection strings a relay must recognize (not emitted verbatim)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| stream retry | `provider returned error` | The one statusless retry special-case (OpenRouter mid-stream) | Retry this stream | `sdk/packages/llms/src/providers/error-classification.ts:326-330` |
| overflow | messages matching /\bcontext\s*(?:length\|window\|limit)\b/i, /\bmaximum\s*context\b/i, /\b(?:input\s*)?tokens?\s+exceeds?\b/i, /\btoo\s*many\s+tokens?\b/i, /\binput\s+is\s+too\s+long\b/i, /\bprompt\s+is\s+too\s+long\b/i, /reduce\s+the\s+length\s+of\s+the\s+messages\s+or\s+completion/i, /requested\s+input\s+length\s+.*exceeds\s+.*maximum/i; vetoed by /rate[\s_-]?limit/i or /per[\s_-]?minute\b/i | Context-window overflow wording (OpenAI, OpenRouter, Anthropic, Cerebras, Bedrock, Vercel/Alibaba shapes) | Compact context | `sdk/packages/llms/src/providers/error-classification.ts:10-30,56-64` |
| rate limit | /rate[\s_-]?limit/i, /per[\s_-]?minute\b/i (veto list); host-side: `/status code 429/i`, `/rate limit/i`, `/too many requests/i`, `/quota exceeded/i`, `/resource exhausted/i` | Throughput/quota rejection, not size | Back off | `sdk/packages/llms/src/providers/error-classification.ts:56-64`; `apps/vscode/src/services/error/ClineError.ts:94` |

## Not established

- **Exact UI copy of the Entitlement / SpendLimit / ClinePassLimit /
  ClineFreeModelLimit / QuotaExceeded webview cards.** Their components render
  `details.message` passed through from the error payload; the literal card
  chrome lives in `apps/vscode/webview-ui/src/components/chat/` and was not
  enumerated. Checked `ErrorRow.tsx` (the dispatch site) only.
- **Any localized (non-English) message catalogue** — none found in-tree.
- **The full `cline doctor` / `cline auth` output text** — only the flag-error
  texts above were read; the commands' interactive copy was not extracted.