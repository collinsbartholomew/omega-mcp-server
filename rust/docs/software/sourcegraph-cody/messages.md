# Sourcegraph Cody — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

All strings are verbatim from the Cody repository (TypeScript/Kotlin sources and
the shipped webview components), verified 2026-12-13.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Rate limit (user-visible body) | `You've used all of your {feature} for {the month\|today}.` — `the month` when `upgradeIsAvailable`, else `today` | The monthly/daily quota for autocompletions, chat messages and commands, or Agentic Chat is exhausted | Show the quota; the heading below carries the CTA | Cody `lib/shared/src/sourcegraph-api/errors.ts` (`RateLimitError.userMessage`) |
| Rate limit (retry hint) | `Usage will reset {formatRelative(retryAfterDate, now)}` (when < 7 days) or `Usage will reset in {formatDistanceStrict(...)} ({'P'} at {'p'})` | The reset time derived from `retry-after` (seconds or HTTP-date) | Display alongside the limit message | Cody `lib/shared/src/sourcegraph-api/errors.ts` (`formatRetryAfterDate`) |
| Rate limit (heading) | `Unable to Send Message` (h1) with a `Learn More` button — hidden for `Agentic Chat` (no Learn More for that feature) | The chat error item shown for a `RateLimitError` | Recognise the heading, not a raw 429 | Cody `vscode/webviews/chat/ErrorItem.tsx` (`ctaText`), `vscode/test/e2e/chat-rateLimit.test.ts` (`getByRole('heading', { name: 'Unable to Send Message' })`) |
| Rate limit (premium-model fallback variant) | `Usage limit of premium models reached, switching the model to Gemini Flash.` + ` You can continue using Gemini Flash, or other standard models.` | When the `FallbackToFlash` feature flag is on, the limit is reported together with an automatic model switch | Expect the next turn to run on Gemini Flash | Cody `vscode/webviews/chat/ErrorItem.tsx` (`useFeatureFlag(FeatureFlag.FallbackToFlash)`) |
| Generic chat failure | `Request Failed: ` + the error message (or `Unknown error` when the message is empty) | Any non-rate-limit chat error | The prefix identifies the generic bucket | Cody `vscode/webviews/chat/ErrorItem.tsx` (`RequestErrorItem`) |
| API version failure | message containing `unable to determine Cody API version` → action `Try again` (tooltip `Retry request without code context`, reruns with `{repositories: false, files: false}`) | Cody could not determine its API version against the endpoint | Offer the context-free retry | Cody `vscode/webviews/chat/ErrorItem.tsx` (`isApiVersionError`) |
| Network failure | `Request to {url} failed with {status} {statusText}: {content}` | Any non-2xx from a Cody request | Read the embedded status | Cody `lib/shared/src/sourcegraph-api/errors.ts` (`NetworkError`) |
| Auth: unreachable | `Network Error: Sourcegraph is unreachable` (`AvailabilityError`, `showTryAgain = true`) | Endpoint unreachable — explicitly *not* a credential problem | Retry; check network | Cody `lib/shared/src/sourcegraph-api/errors.ts` |
| Auth: invalid token | `Invalid Access Token: The access token is invalid or has expired` (`InvalidAccessTokenError`) | Credential rejected | Re-auth | Cody `lib/shared/src/sourcegraph-api/errors.ts` |
| Auth: enterprise-user | `Enterprise User Authentication Error: Based on your email address we think you may be an employee of {enterprise}. To get access to all your features please sign in through your organization's enterprise instance instead. If you need assistance please contact your Sourcegraph admin.` (`EnterpriseUserDotComError`) | A dotcom login that belongs to an enterprise employee | Switch to the org instance | Cody `lib/shared/src/sourcegraph-api/errors.ts` |
| Auth: proxy challenge | `Tap Your YubiKey to Authenticate: Your device's authentication expired and must be renewed to access Sourcegraph on your organization's network.` (`NeedsAuthChallengeError`) | A proxy re-auth challenge (CODY-4695) — the message is deliberately specific | Retry after completing the challenge | Cody `lib/shared/src/sourcegraph-api/errors.ts` |
| Auth: config/provider | `Auth Config Error: {message}` (`AuthConfigError`) / `External Auth Provider Error: {message}` (`ExternalAuthProviderError`) | Auth configuration or external-provider failure | Fix the auth config | Cody `lib/shared/src/sourcegraph-api/errors.ts` |
| Auth status | `Not authenticated` (thrown by `currentAuthStatusAuthed`) | A call requiring auth happened without it | Force the auth flow | Cody `lib/shared/src/auth/authStatus.ts` (line 70) |
| Repo name | `Cody could not extract repo name from clone URL {cloneURL}` | The workspace remote URL is not parseable | Fix the git remote | Cody `lib/shared/src/utils.ts` |

## Not established

- **The construction site of `RateLimitError`** (which fetch path throws it) was
  not located; only the class and its consumers are cited.
- **The Cody Agent (newer `agent/` TypeScript + Rust binary) message strings** were
  not extracted.
- **Cody CLI console output** was not inspected (the CLI sources live in
  `agent/src` + a Rust binary that was not cloned).