# Sourcegraph Cody — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Settings surface | VS Code settings under the `cody.*` namespace (contributes.configuration): `cody.serverEndpoint` (string), `cody.codebase` (string), `cody.customHeaders` (object, default `{}`), `cody.suggestions.mode` (enum `autocomplete`/`auto-edit`/`off`, default `autocomplete`), `cody.autocomplete.triggerDelay` (number, default 0), `cody.autocomplete.languages` (object, default `{'*': true}`), `cody.commandCodeLenses`, `cody.chat.preInstruction`, `cody.chat.defaultLocation` (enum `sticky`/`sidebar`/`editor`), `cody.edit.preInstruction`, `cody.codeActions.enabled`, `cody.commandHints.enabled`, `cody.experimental.*`, `cody.debug.verbose`, `cody.debug.filter`, `cody.autocomplete.advanced.provider` (enum `default`/`experimental-ollama`), `cody.autocomplete.formatOnAccept`, `cody.autocomplete.disableInsideComments`, `cody.experimental.foldingRanges` (enum `lsp`/`indentation-based`, default `all`), `cody.autocomplete.experimental.graphContext`, `cody.autocomplete.experimental.fireworksOptions`, `cody.autocomplete.experimental.ollamaOptions` (default `{url: 'http://localhost:11434', model: 'deepseek-coder:6.7b-base-q4_K_M'}`), `cody.rules.enabled`, `cody.mcpServers` (object, default `{}`), `cody.net.mode` (enum `auto`/`byok`/`vscode`, default `auto`), `cody.net.proxy.endpoint`, `cody.net.proxy.skipCertValidation`, `cody.net.proxy.cacert`, `cody.auth.externalProviders` (array, default `[]`) | Config precedence: VS Code settings (user/workspace) with these defaults; Cody reads endpoint/codebase/headers from there | Cody `vscode/package.json` (contributes.configuration) |
| Workspace config file | `.vscode/cody.json` (workspace config) is a supported surface alongside settings | Workspace files can carry Cody config | Cody repo tree (`.vscode/cody.json` present) |
| Config plumbing | `vscode/src/configuration.ts` reads `CONFIG_KEY.serverEndpoint` and a hidden `override.serverEndpoint` setting; the shared `lib/shared/src/configuration.ts` declares `serverEndpoint`/`customHeaders` as the config contract | A hidden override exists for the endpoint; the effective endpoint is `cody.serverEndpoint` (or the hidden override) | Cody `vscode/src/configuration.ts` (lines 91, 202) |
| Custom headers | `cody.customHeaders` (default `{}`) is an object of header name → value applied to Cody's requests | Per-deployment headers without code changes | Cody `vscode/package.json`, `lib/shared/src/configuration.ts` |
| Autocomplete mode | `cody.suggestions.mode` switches between classic autocomplete, auto-edit and off; `cody.autocomplete.triggerDelay` (ms, default 0) gates the request | Suggestion latency is user-tunable; `auto-edit` routes to a different model path | Cody `vscode/package.json` |
| Autocomplete language gating | `cody.autocomplete.languages` is a map of language id → boolean, default `{'*': true}` | Per-language enable/disable of completions | Cody `vscode/package.json` |
| Ollama autocomplete option | `cody.autocomplete.advanced.provider = 'experimental-ollama'` with `cody.autocomplete.experimental.ollamaOptions` (`url`, `model`, and documented Ollama parameters: mirostat 0-2, num gpu layers default 1 on macOS for Metal, etc.) | A local model can serve suggestions instead of the gateway | Cody `vscode/package.json` (ollamaOptions + docs comments), `lib/shared/src/configuration.ts` (lines 369-470) |
| Network mode | `cody.net.mode` ∈ `auto`/`bypass`/`vscode` (default `auto`) plus `cody.net.proxy.endpoint`, `cody.net.proxy.skipCertValidation`, `cody.net.proxy.cacert` | Proxy/TLS behaviour is a first-class setting; `skipCertValidation` disables cert checks | Cody `vscode/package.json` |
| External auth providers | `cody.auth.externalProviders` (array, default `[]`) | Additional auth providers can be registered | Cody `vscode/package.json` |
| MCP servers | `cody.mcpServers` (object, default `{}`) | MCP servers are configured in settings | Cody `vscode/package.json` |
| Rules | `cody.rules.enabled` (default false) | Rules support is opt-in | Cody `vscode/package.json` |
| Rate-limit wire contract | Cody's gateway answers 429 with `retry-after` (seconds or date) and Cody's fixtures also set `x-ratelimit-limit`; the client parses `retry-after` as seconds when all-digits, else as a date, and carries `limit`/`upgradeIsAvailable` in the error payload | Limit handling must accept both Retry-After forms | Cody `lib/shared/src/sourcegraph-api/errors.ts`, `vscode/test/fixtures/mock-server.ts` |
| Retry/backoff | No retry/backoff loop was found in the paths read; the only "retry" affordance is the chat UI's `Try again` action (retry without code context) after an API-version error | Do not assume Cody retries limits itself | Cody `vscode/webviews/chat/ErrorItem.tsx`, `lib/shared/src/sourcegraph-api/errors.ts` (no retry code found) |
| Streaming | Chat completions stream as SSE (`event: completion` / `event: done` frames in the fixtures; the property is `completion` for api-version ≤ 1 and `deltaText` above) | SSE frame parsing depends on the negotiated API version | Cody `vscode/test/fixtures/mock-server.ts` (lines 259-336) |
| Fixture endpoints | The e2e mock exposes `/.api/client-config`, `/.api/completions/stream`, `/.api/completions/code`, `/.test/completions/triggerRateLimit[/free\|/pro\|/enterprise]` | The gateway surface Cody expects: client-config + completions/stream + completions/code | Cody `vscode/test/fixtures/mock-server.ts` |
| client-config flags | `/.api/client-config` returns `chatEnabled`, `autoCompleteEnabled`, `customCommandsEnabled`, `attributionEnabled`, `attribution`, `modelsAPIEnabled` (when server-sent LLMs are configured), `userShouldUseEnterprise` | Feature gating is server-driven | Cody `vscode/test/fixtures/mock-server.ts` (lines 391-410) |
| Auth path | Dotcom/enterprise auth via `lib/shared/src/auth` (+ referral tokens); `AvailabilityError` vs credential errors are distinguished deliberately | An unreachable endpoint is not an auth failure | Cody `lib/shared/src/sourcegraph-api/errors.ts` |
| Token storage | The Cody Agent's secret storage implements VS Code's `SecretStorage`: `AgentStatelessSecretStorage` keeps secrets in a per-process in-memory map, and `AgentClientManagedSecretStorage` delegates to the agent process over the JSON-RPC channel (`secrets/get`, `secrets/store`, `secrets/delete`) — so the agent binary owns the secret bytes, not the extension. | Credential custody for the Cody Agent is the agent process, reached through a documented RPC surface. | Cody `agent/src/AgentSecretStorage.ts` in `sourcegraph/cody-public-snapshot` (the reachable Cody source — `sourcegraph/cody` itself 404s; see the note below) — classes `AgentStatelessSecretStorage` and `AgentClientManagedSecretStorage` |
| Error identity across module boundaries | `isRateLimitError` accepts both `instanceof RateLimitError` and `name === 'RateLimitError'` because `instanceof` failed in `autocomplete/execute` — the class is re-exported across bundles | Rate-limit detection must not rely on `instanceof` alone | Cody `lib/shared/src/sourcegraph-api/errors.ts` (comment at `isRateLimitError`) |
| Telemetry events | The chat rate-limit e2e expects events including `cody.abuseUsageLimitCTA:shown` and `cody.extension:installed`, `cody.auth.login:firstEver`, etc. | Rate-limit display is itself an instrumented event | Cody `vscode/test/e2e/chat-rateLimit.test.ts` |

## Not established

- **Session/state handling, concurrency limits, and pagination** — not traced in
  the files read.
- **The Cody Agent (new client) behaviours** — the `agent/` TypeScript sources and
  the Rust binary were not inspected.
- **Cody CLI exit codes** — not found.

## Source reachability note (2026-12-17)

Every `Cody <path>` citation in this folder is a path in the Cody monorepo. As of
2026-12-17 `github.com/sourcegraph/cody` returns **404** — the monorepo is no longer
publicly reachable under that name. The paths still resolve in
**`sourcegraph/cody-public-snapshot`** (archived; contains `vscode/package.json`,
`lib/shared/src/…`, `vscode/src/configuration.ts`, `vscode/test/fixtures/mock-server.ts`,
`agent/src/AgentSecretStorage.ts` and `.vscode/cody.json` — every path cited here — and
was re-checked against this folder's rows on 2026-12-17: e.g. `errors.ts` really carries
the `isRateLimitError` comment about `instanceof` failing). Treat that snapshot as the
citation of record until a successor repository is published; a row whose path is absent
from the snapshot should be re-marked unverified rather than assumed.

One row was corrected on 2026-12-17 for **cross-client contamination**: the token-storage
row's second half ("the Copilot adapter path in codecompanion reads the same GitHub
Copilot credential files (`hosts.json`/`apps.json`/`auth.db`") was sourced from
codecompanion.nvim's adapter. Verified against the Cody snapshot: **no Cody source
references `hosts.json`, `apps.json` or `auth.db`** — Cody's own credential surface is the
`AgentSecretStorage` pair described in the row. The GitHub-Copilot credential-file lookup
is codecompanion.nvim's behaviour and is documented there
(`rust/docs/software/codecompanionnvim/behaviours.md`, messages.md), not here.