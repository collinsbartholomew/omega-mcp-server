# Claude Code — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Interpretation used for this document

Claude Code is an *AI client* — proprietary and source-available (the shipped binary
is a bundled `cli.js` on npm; `github.com/anthropics/claude-code` holds only docs,
`examples/`, and the TypeScript mods/hooks). Its "own messages" are therefore the
strings its user interface and its CLI print, in four families, and each row says
which one:

1. **`api`** — the `API Error: …` lines it prints for an upstream/provider HTTP
   failure. Verbatim, since these are the only words a proxy in front of it will
   have to match.
2. **`config`** — settings, managed-settings and CLI-startup messages, including
   the `-p` stderr blocks.
3. **`auth`** — credential resolution and login messages.
4. **`header`** — the exact header names it sends and reads (a header name is
   message text a gateway must match).

Evidence: the official docs at `https://code.claude.com/docs/en/errors.md`,
`/settings.md`, `/cli-reference.md`, `/headless.md`, `/llm-gateway-protocol.md`,
`/env-vars.md`, `/authentication.md` (fetched as `.md` on 2026-12-13), plus files in
the checkout `repos-src/claude-code` at commit `2c55fe5e315d38e9e8c85c6858621949471dbddf`
(2026-12-13). Repo paths below are relative to that checkout.

## `api` — provider and upstream messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 500 | `API Error: 500 Internal server error. This is a server-side issue, usually temporary — try again in a moment. If it persists, check https://status.claude.com.` | Any 5xx. "The trailing sentence names where to check service health and varies by provider. Amazon Bedrock, Google Cloud's Agent Platform, and Microsoft Foundry configurations name that provider's service status. A custom `ANTHROPIC_BASE_URL` names the gateway host." | Retry (up to 10 attempts). | `errors.md#api-error-500-internal-server-error` |
| 502 | `API Error: 502 Bad Gateway` | A proxy/load balancer answered with an HTML page; the code shown is the page's status and the words after the code are the **page's title**. With no title, the code plus its standard name. | Fix the proxy; don't parse the body. Before v2.1.281 the code was dropped when the page had a title and raw markup was printed when it had none. | `errors.md#api-error-500-internal-server-error` (proxy paragraph) |
| 429 | `API Error: Request rejected (429) · this may be a temporary capacity issue. If it persists, check https://status.claude.com.` | A key/project rate limit. The text after `·` is the HTML page's **title** when a gateway answered, e.g. `Too Many Requests`. | Reduce concurrency; request a higher tier. Before v2.1.281 the whole page's markup was printed after the `·`. | `errors.md#request-rejected-429` |
| 429 | `API Error: Server is temporarily limiting requests (not your usage limit)` | A short-lived Anthropic-side throttle, distinguished from a plan limit by the absence of the unified quota headers. | Retry. | `errors.md#server-is-temporarily-limiting-requests` |
| 429 | `spend limit reached · resets Dec 1` | A Claude apps gateway spend cap. "It marks each blocked `429` response `x-should-retry: false`, so in the terminal Claude Code shows this message without retrying." With a date the cap resets at 00:00 UTC on that date; with no date the cap is `$0`. | Do **not** retry. Ask the gateway operator. | `errors.md#spend-limit-reached` |
| 429 | `This request exceeds your group's budget. Ask your organization's admins to raise it, or try again after it resets on November 1 at 00:00 UTC.` | A gateway pooled group budget is used up. | Do not retry. | `errors.md#spend-limit-reached` |
| 429 | `spend limit unavailable` | The gateway couldn't read its spend records and blocked the request as a precaution. | Usually clears on its own. | `errors.md#spend-limit-reached` |
| 529 | `API Error: Repeated 529 Overloaded errors. The API is at capacity — this is usually temporary. Try again in a moment. If it persists, check https://status.claude.com.` | Shown after the retry budget is spent. "A 529 is not your usage limit and doesn't count against your quota." | Retry with the 529 backoff; or switch model. | `errors.md#api-error-repeated-529-overloaded-errors` |
| 529 | `Opus is experiencing high load, please use /model to switch to Sonnet` (interactive) / `Opus is experiencing high load. Switch to Sonnet.` (a Claude Desktop–hosted session; "On Fable models the message names Fable") | Capacity is tracked per model; Claude Code prompts the switch. | `/model`. | `errors.md#api-error-repeated-529-overloaded-errors` |
| 429 (spend) | `You've hit your monthly spend limit · raise it at https://claude.ai/settings/usage?from=cc_cli_limit_message` | A plan spend limit. The words before the `·` name the limit; variants below. | Raise the limit or wait for the reset. | `errors.md#youve-hit-your-monthly-spend-limit` |
| 429 (spend) | `You've hit your individual spend limit · ask your admin for a higher limit` | Team/Enterprise individual limit. | Ask the admin. | `errors.md#youve-hit-your-monthly-spend-limit` |
| 429 (spend) | `You've hit your org's monthly spend limit · visit https://claude.ai/admin-settings/usage to raise it` | Org monthly spend limit. | Raise in org settings. | same |
| 429 (spend) | `You've hit your team's shared budget · ask your admin to raise it at https://claude.ai/admin-settings/usage` | A pooled group budget; "the message doesn't name the group". | Ask the admin. | same |
| 429 (spend) | `You've hit your channel's monthly spend limit · an org owner or channel manager can raise it in the channel's Claude settings` | The Slack channel's budget. | Ask the channel manager. | same |
| 429 (spend) | `… · your session limit resets 3:45pm` | A plan usage window ran out; "access returns then without anyone raising the limit". | Wait or run `/usage`. | same |
| 429 (usage) | `You've hit your individual usage limit` (in place of `spend limit` on usage-based billing orgs) | Wording difference only. | — | same |
| 429 (credits) | `Credit balance is too low` / `Credit balance too low · Add funds: https://platform.claude.com/settings/billing` | Console prepaid credits exhausted, or an `ANTHROPIC_API_KEY` routed requests away from the subscription. | `unset ANTHROPIC_API_KEY`, or add funds. | `errors.md#credit-balance-is-too-low` |
| 429 (limit) | `You've hit your session limit` / `You've hit your weekly limit` / `You've hit your Opus limit` / `You've hit your Sonnet limit` | A plan usage window. | Wait, or `/usage`. | `errors.md#youve-hit-your-session-limit` |
| (none) | `Usage credits required for 1M context` | 1M-context requests bill to usage credits that aren't available. | — | `errors.md#usage-credits-required-for-1m-context` |
| timeout | `Request timed out` | "The API didn't respond before the connection deadline." Default 10 minutes. | Raise `API_TIMEOUT_MS`; retry. `No data arrived` continued past it means the body idle timeout fired. | `errors.md#request-timed-out` |
| timeout | `Request timed out. Check your internet connection and proxy settings` | The same failure with the network wording — the errors index routes it to [Network] "if the message mentions your internet connection". | Check the network. | `errors.md` index row for `Request timed out` |
| (first byte) | `API Error: No response from API (waited 3m, then 10m on the retry). If a proxy or gateway on your network holds responses until they complete, raise API_TIMEOUT_MS or CLAUDE_STREAM_FIRST_BYTE_TIMEOUT_MS to wait longer.` | No response headers within the first-byte deadline; the two durations are per attempt. | Raise `API_TIMEOUT_MS` / `CLAUDE_STREAM_FIRST_BYTE_TIMEOUT_MS`. On Amazon Bedrock the message shows one duration. | `errors.md#no-response-from-api` |
| 200 (bad body) | `API returned an empty or malformed response (HTTP 200) — check for a proxy or gateway intercepting the request.` followed by a `Response:` clause (content type, `body is an HTML page` / `empty body`, size in bytes, whether an Anthropic request id was present, and named servers such as `nginx`/`cloudflare` or `cf-ray`/`via`) and a sentence naming the failed streaming request's id | The non-streaming retry of a failed stream got a success status with a non-API body. Not retried. | Fix the hop that answered; or `CLAUDE_CODE_DISABLE_NONSTREAMING_FALLBACK=1` — except when the streaming endpoint returns `404`, where the fallback still runs. | `errors.md#api-returned-an-empty-or-malformed-response` |
| (stream) | `Streaming response ended before any complete data was received. Retrying without streaming. If this keeps happening, check any proxy or gateway between Claude Code and your model provider.` | Shown once per session, interactive only. Each affected request is sent twice (empty stream + non-streaming retry). | Pass streaming bodies through unmodified. Before v2.1.239 the retry was silent. | `errors.md#streaming-response-ended-before-any-complete-data-was-received` |
| (stream) | `Bedrock streaming response has content-type "text/event-stream"; expected "application/vnd.amazon.eventstream". A gateway or proxy between Claude Code and Bedrock is likely transforming the response body — Bedrock's binary event-stream format must be passed through unmodified. Set CLAUDE_CODE_DISABLE_BEDROCK_CONTENT_TYPE_GUARD=1 to suppress this check while the gateway is being fixed.` | Bedrock content-type guard. Not retried. | Forward the body and `Content-Type` unmodified. Before v2.1.208 this surfaced as `API Error: Truncated event message received`. | `errors.md#bedrock-streaming-response-has-an-unexpected-content-type` |
| mid-stream | `API Error: Server error mid-response. The response above may be incomplete.` | A mid-stream 5xx/529. Requires v2.1.199+; earlier versions discarded the partial output. | Reply `continue`. | `errors.md#the-response-above-may-be-incomplete` |
| mid-stream | `API Error: Connection lost mid-response. The response above may be incomplete.` | The connection dropped, or a proxy ended the body cleanly before the response finished. Also seen "when a proxy or gateway ends the response body cleanly". | Reply `continue`. | same |
| mid-stream | `API Error: Your computer went to sleep mid-response. The response above may be incomplete.` | Sleep detected mid-stream. | Reply `continue`. | same |
| mid-stream | `API Error: The response stopped arriving. The response above may be incomplete.` | The stream idle watchdog aborted it. Before v2.1.227 it read `Response stalled mid-stream`. | Reply `continue`. | same |
| mid-stream | `API Error: Part of the response never arrived. The response above may be incomplete.` | A stream event was dropped. Before v2.1.281 it ended the turn with `API Error: Content block not found`. | Reply `continue`. | same |
| mid-stream | `API Error: The response stream was malformed. The response above may be incomplete.` | An event arrived for a finished block, or damaged (invalid JSON, missing or type-mismatched content). Before v2.1.284 the parser's raw error appeared, "such as one beginning `API Error: JSON Parse error`". | Reply `continue`. | same |
| (retry end) | `Connection lost before a response was produced` / `Your computer went to sleep before a response was produced` / `The response stalled before a response was produced` | The retry budget ran out at that point in the response. Before v2.1.227 these read `Connection closed while thinking, before producing a response` / `Response stalled while thinking, before producing a response`. | Send another message. | `errors.md#automatic-retries` |
| (retry end) | `Connection lost while your computer was asleep` | The sleep-specific label once the reason is named. | Wake the machine. | same |
| (retry end) | `The model's tool call could not be parsed (retry also failed).` | Claude said it was calling a tool but contained no tool call; two retries (one before v2.1.307) also failed. | Send another message. | same |
| (retry end) | `Part of the response never arrived and no response was produced. Try again.` / `The response stream was malformed and no response was produced. Try again.` | A dropped/damaged event before any text or tool call, with the re-issue also failing. | Retry. | same |
| (fallback off) | `API Error: Content block not found` (dropped event) / `API Error: Content block already closed` (duplicated event) / `API Error: Stream event unreadable` (damaged event) | The non-streaming fallback was turned off with `CLAUDE_CODE_DISABLE_NONSTREAMING_FALLBACK=1`. | Leave the fallback on, or fix the proxy. | same |
| (network) | `Unable to connect to API. Check your internet connection` | The TCP connection failed. An unrecognized code appears "as `Unable to connect to API` followed by the code in parentheses". | Check network/proxy. | `errors.md#unable-to-connect-to-api` |
| (network) | `Connection refused — a firewall or proxy may be blocking it (ConnectionRefused)` (also `ECONNREFUSED`) | Refused. | Check firewall/proxy; a stale `ANTHROPIC_BASE_URL` is the usual cause. | same |
| (network) | `Can't reach the API server — check your internet or DNS (ENOTFOUND)` (also `FailedToOpenSocket`) | DNS/route failure. | Check DNS/VPN. | same |
| (network) | `No internet route — check your connection or VPN (EHOSTUNREACH)` | No route. | Check VPN. | same |
| (network) | `Couldn't connect through your proxy (ERR_PROXY_TUNNEL) — the proxy refused the tunnel: check its credentials and that it allows this host` | Proxy tunnel refused. | Put credentials in the proxy URL. | same |
| (network) | `Connection dropped (ECONNRESET)` | Reset mid-connection. | Check the proxy/gateway. | same |
| (network) | `Socket is closed` | A streaming connection closed while the response was arriving — "most common cause is a corporate proxy on Windows dropping an established tunnel mid-response". | Update past v2.1.214 (which didn't retry it). | `errors.md#socket-is-closed` |
| (startup) | `Unable to connect to Anthropic services` / `Failed to connect to api.anthropic.com: ECONNREFUSED` / `Connection to api.anthropic.com timed out after 10 seconds` / `A proxy is configured via HTTPS_PROXY. Check that it allows connections to the host above.` | The first-run connectivity check to `api.anthropic.com` and `platform.claude.com` failed; "Claude Code prints the reason and exits". Each probe gets 10 seconds. | Open the hosts on the proxy. | `errors.md#unable-to-connect-to-anthropic-services` |
| (spinner) | `Retrying in Ns · attempt x/y` | Retry countdown. The label names the reason from the first attempt for actionable failures (network down, TLS handshake, rate limit) and reads `API error` otherwise, switching to the specific reason from the third attempt as of v2.1.198. | Wait. | `errors.md#what-you-see-while-claude-code-retries-or-waits` |
| (spinner) | `Waiting for API response · will retry in … · check your network` | "Claude Code has waited at least 20 seconds without receiving any data" (45 seconds on gateway/`ANTHROPIC_BASE_URL`-to-other-host connections as of v2.1.309; 20 before). | Fix the network/gateway. | same |
| (policy) | An `API Error:` line carrying an organization policy denial, "the message ends with the instructions they configured, or by default tells you to contact them" | An Inference-hook policy check denied the request. Not re-sent, not even to a fallback model, "because the denial is about the request's content rather than the model". | Fix the request or contact the admins. | `errors.md#automatic-retries` (non-retried failures) |

## `config` — settings and startup messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| exit 1 | `Error: Settings file exceeds the 2MiB limit: /path/to/settings.json` | The `--settings` file is over 2 MiB; "`claude` exits with code 1 at startup instead of loading it". | Point `--settings` at a smaller regular file. | `errors.md#settings-file-exceeds-the-2mib-limit` |
| exit 1 | `Error: Cannot use settings file (Not a regular file (device, FIFO, or socket))` then the path; a directory reports an `EISDIR` reason | The `--settings` path isn't a regular file. | Use a regular file. | same |
| exit 1 | `<source>: Managed settings document could not be parsed as a JSON object; none of its settings are in effect. Fix or remove it.` where `<source>` is the file path, a drop-in under `managed-settings.d`, `per-user managed preferences` / `device-level managed preferences`, or `Registry: HKLM\SOFTWARE\Policies\ClaudeCode\Settings` | A managed document is present but unparseable. "Claude Code refuses to start even when another admin source delivers a valid policy." | Fix or remove the document. An empty file counts as `{}`. | `errors.md#managed-settings-document-could-not-be-parsed` |
| exit 1 | `Unable to read managed policy settings.` / `This machine may require organization login enforcement, but the policy file failed to load.` / `Contact your administrator.` / `Detail: <source>: <reason>` | A managed source exists but couldn't be read (I/O error, not a permission denial) with no other admin source supplying policy. | Fix the source. A permission-denied read *doesn't* produce this exit — the session starts without that source's policies. | `errors.md#unable-to-read-managed-policy-settings` |
| (startup) | `Managed settings drop-in directory could not be read:` then the underlying error | The `managed-settings.d/` directory can't be listed. | Fix permissions. | `errors.md#managed-settings-document-could-not-be-parsed` |
| exit 1 | `Managed settings were not approved; exiting without applying them.` | A security approval dialog for server-managed settings was declined. | Approve the dialog (a decline isn't remembered). | `errors.md#managed-settings-were-not-approved` |
| `-p` stderr | `Managed settings contain invalid entries, including PreToolUse/PermissionRequest hooks that are NOT loaded; fix or remove each entry:` then `  <source> (<field>): <message>` | A managed source holds a hook entry Claude Code can't load. "when a line lists the source's `hooks` field as ignored, none of that source's hooks run". | Fix each entry. Before v2.1.300 the header read `Managed settings failed to load; policies from the failed source are NOT in effect:` | `errors.md#managed-settings-hooks-not-loaded` |
| `-p` stderr | `These settings did not load, so nothing in them is in effect, including hooks, permission rules and sandbox settings, though environment variables they already set can stay:` then `  /home/you/.claude/settings.json (cleanupPeriodDays): Expected number, but received string` | A user/project/local file failed wholesale (invalid JSON or a schema-rejected value). | Fix the file. | `settings.md` → "Broken settings in a `-p` run" (quoted verbatim) |
| `-p` stderr | `These settings entries were skipped; the rest of each source is in effect:` then `  /home/you/app/.claude/settings.json (permissions.allow): Invalid permission rule "Bash(ls) x" was skipped: Malformed Tool(content) rule. Rules take the form Tool or Tool(content) and must end at the closing ")"; parentheses inside the content are literal` | Only individual entries failed; the rest of the file applies. | Fix the named entries. | same |
| `-p` stderr | `Fix each problem listed, then start Claude Code again. For settings sent with applyFlagSettings, shown as SDK inline settings, send them again instead.` | Trailer of the block above. | Re-send the SDK inline settings. | same |
| (interactive) | Settings Error dialog — "fix the file with Claude's help, exit, or continue without the broken settings" | A user/project/local file has invalid JSON or a schema-rejected value. | Fix the file; `/status` and `claude doctor` give details. | `settings.md` → "Fix a broken settings file" |
| (interactive) | Settings Warning — the invalid entries are skipped and "the rest of the file in effect" | Only individual entries failed (a malformed permission rule, an unknown hook event name). | Fix the entries. | same |
| exit 1 | `Configuration error in ~/.claude.json` (a `claude -p` run exits) | `~/.claude.json` can't be parsed. "Claude Code copies the broken file to `~/.claude/backups/.claude.json.corrupted.<timestamp>`", and an interactive session asks whether to exit and fix or reset to default. | Restore the backup; a blank file with no backup starts with default settings. | `settings.md` → "Fix a broken settings file"; `errors.md#configuration-error-in-claude-json` |
| (startup) | `Claude configuration file was empty and no backup holds anything` | The empty-`.claude.json` case where nothing can be restored. | Accept defaults. | `errors.md#claude-configuration-file-was-empty-and-no-backup-holds-anything` |
| (startup) | `Two Claude Code config files exist: this run uses /home/you/.claude/.config.json, not /home/you/.claude.json. The file with the higher count here is usually yours, and this prints nothing else from them: grep -c -E '"(hasCompletedOnboarding\|mcpServers)"' …` (on Windows, `The one with hasCompletedOnboarding or mcpServers in it is usually yours.` replaces the grep sentence) | Both the old `.config.json` and `.claude.json` exist; the first named one is in use. | Move aside the unwanted one. | `errors.md#two-claude-code-config-files-exist` |
| (warning) | `Ignoring N permissions.allow entries from … this workspace has not been trusted` | Project `allow` rules wait for workspace trust. | Trust the folder. | `errors.md#workspace-has-not-been-trusted` |
| (warning) | `a settings change wasn't saved` / `Make this change again later: <path> could not be updated, so it applies to this session only` | The user settings file couldn't be written (another tool generates it, or it's a read-only link). | Set the key in the generating tool. | `settings.md` → "A change you made in Claude Code is lost in new sessions"; `errors.md#make-this-change-again-later` |
| ( CLI) | `Error: --json-schema is not a valid JSON Schema` then the validator's diagnostic | An invalid `--json-schema` value; "Claude Code exits with an error". | Fix the schema. `format` is treated as an annotation, not enforced. | `headless.md`; `errors.md#the-json-schema-value-is-not-a-valid-json-schema` |
| (CLI) | `Did you mean claude update?` | A mistyped subcommand; "Claude Code suggests the closest match and exits without starting a session". | Fix the name. | `cli-reference.md` |
| (CLI) | `Conflict between --bg and --print` / `Couldn't tell whether --bg is a flag or text` | Flag conflicts rejected at startup. | Fix the flags. | `errors.md` command-line errors |
| (CLI) | `Input must be provided when using --print` | `-p` with no prompt. | Supply a prompt. | `errors.md#input-must-be-provided-when-using-print` |
| (CLI) | `Input contained only whitespace` | The prompt held only whitespace. | Supply a real prompt. | `errors.md#input-contained-only-whitespace` |
| (CLI) | `stream-json input carried over 256M characters with no newline` | A stream-json input line exceeded the cap. | Split the input. | `errors.md#stream-json-input-carried-over-256m-characters-with-no-newline` |
| (CLI) | Exit with "a clear error and a non-zero status" when piped stdin exceeds the 10MB cap | "Piped stdin is capped at 10MB." | Write the content to a file and reference its path. | `headless.md` |
| (CLI) | `Nothing reads the output any more` (stderr) | With `--input-format stream-json`, both stdin and stdout were closed, so background commands and Monitor watches stopped. | Keep reading stdout until the run exits. | `headless.md` → "Background tasks at exit" |
| (CLI) | A stderr line starting `Waiting for background work to finish` that names the work | Printed after five seconds of idle waiting when stderr is a terminal; with `json`/`stream-json` output only when stdout isn't a terminal. | Wait, or `CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS=0`. | `headless.md` → "Background tasks at exit" |
| (wrapper) | `Subprocess initialization did not complete within 60000ms. Claude Code did not answer the initialize request and reported no SessionStart or Setup hook running. Slow plugins, MCP servers, hooks that Claude Code does not report, disks or network can each cause this.` | A wrapper/IDE launched `claude` and it didn't report ready in time; the wrapper stopped it. | `startup()`'s `initializeTimeoutMs`, or fix the slow component. Before v2.1.304/SDK v0.3.304 all hook time counted, and the message ended `— check authentication and network connectivity`. | `errors.md#subprocess-initialization-did-not-complete-within-60000ms` |
| (wrapper) | `Claude Code didn't finish starting in time. The logs show how far it got. Slow plugins, MCP servers, hooks, disks, or network can cause this.` (VS Code conversation wording) | Same failure, VS Code phrasing. | Send a message to retry. | same |
| (wrapper) | `Error: Claude Code process exited with code 1` | The underlying `claude` process exited non-zero. "The exit code alone doesn't say what failed." On Windows the native build can exit `4294967295` right after a turn, which the extension closes quietly at a turn boundary. | Read the child's own output. | `errors.md#claude-code-process-exited-with-code-n` |
| (wrapper) | `Could not locate the Claude CLI on PATH. You can install it or add it to your system PATH (not only your PowerShell profile), then restart your editor.` | VS Code on Windows can't find `claude`; it refuses to launch until it can. | Install/fix PATH. | `errors.md#could-not-locate-the-claude-cli-on-path` |
| (mods) | `a Claude Code settings file is not for plugins outside policy to write; read settings with $.settings.read` | `SETTINGS_WRITE_REFUSAL`: a user-tier plugin's write landed on a settings file, or ran what names one. | Read settings through `$.settings.read`. | `mods/sec-default/hooks/early-run/settings-write-refusal.ts` |
| (mods) | `this repeats a <tool> call that is not allowed; serve an allowed call at tool.run` | `earlyRunRefusal`: the effect repeats another's tool call that the rules alone don't allow. | Serve an allowed call. | `mods/sec-default/hooks/early-run/early-run-refusal.ts` |
| (mods) | `this repeats a <tool> script that another sent; pass it on with next, so the session checks its calls` | Same, for a script call. | Pass it on with `next`. | same |

## `auth` — credential messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 401 | `API Error: 401 Invalid authentication credentials` | Bad/missing credential. Not retried, except through the `apiKeyHelper` path. | `/login` or fix the key. | `errors.md#api-error-401-invalid-authentication-credentials` |
| 401 | `OAuth token has expired` / `OAuth token revoked` | A stored login stopped working. | `/login`. | `errors.md#oauth-token-revoked-or-expired` |
| 401 | `Failed to authenticate: OAuth token revoked` | Same, at authenticate time. | `/login`. | same |
| (startup) | `Not logged in` | No usable credential; `claude auth status` then exits 1. | `/login`. | `errors.md#not-logged-in` |
| (startup) | `Could not resolve authentication method` | The configured method couldn't be resolved. | `/status`. | `errors.md#could-not-resolve-authentication-method` |
| 401 | `Invalid API key` | A key the API refused. | Replace the key; run `unset ANTHROPIC_API_KEY` to fall back to the subscription. | `errors.md#invalid-api-key` |
| (startup) | `API Error: ANTHROPIC_FOUNDRY_RESOURCE must be a Foundry resource name (2-64 letters, digits and hyphens, not starting or ending with a hyphen, such as my-resource), not a URL or host name. To use a full URL, set ANTHROPIC_FOUNDRY_BASE_URL instead.` | The Foundry resource variable holds a URL or host name; "Claude Code refused the value before sending a request" and "the message appears in place of Claude's reply, not as a startup warning". | Give the bare resource name, or set the base URL. | `errors.md#anthropic-foundry-resource-must-be-a-foundry-resource-name` |
| (script) | `Your apiKeyHelper script is failing` | The helper failed on a re-run after a 401/403. | Fix the script. | `errors.md#your-apikeyhelper-script-is-failing` |
| (request) | `Invalid request header value` | A value in `ANTHROPIC_CUSTOM_HEADERS` carries a character no HTTP header can (a curly quote, a zero-width space) — "the request fails with an error that identifies the pair by position". | Fix the header pair. | `errors.md#invalid-request-header-value` |
| (403) | `API Error: Request blocked before it reached Anthropic's API (HTTP 403)` | A proxy or an unsupported country blocked it before the API. | Fix the proxy/country. | `errors.md` proxy configuration |
| (403) | `HTTP 403` with header `x-deny-reason: host_not_allowed` | A cloud session or cloud scheduled task asked for a host outside the environment allowlist. "A `403` with this header confirms the block, but not every blocked request's `403` has it" — a `403` **or a DNS error such as `ENOTFOUND`** can both mean it. Local CLI sessions are unaffected. | Add the domain to the environment's allowlist. | `errors.md#host-not-allowed-in-a-cloud-session` |
| (403) | `GitHub GraphQL is not available from Claude Code sessions` | The GitHub proxy refused that route. | Use a supported route. | `errors.md#github-proxy` |
| (org) | `This organization has been disabled.` (a 400) | The account/org is disabled. | Contact the org. | `errors.md#this-organization-has-been-disabled` |
| (org) | `Your organization has disabled API key authentication` | Managed policy blocks keys. | Sign in another way. | `errors.md#your-organization-has-disabled-api-key-authentication` |
| (org) | `Administrator policy requires a Cloud gateway sign-in` | A leftover login/key/`apiKeyHelper` on a machine whose managed settings force a gateway sign-in. | `/login` to the gateway. | `errors.md#administrator-policy-requires-a-cloud-gateway-sign-in` |
| (org) | `Your account is on hold` | The account is on hold. | Anthropic support. | `errors.md#your-account-is-on-hold` |
| (login) | `Login expired` / `Couldn't save your login` | A stored login ended or couldn't be persisted. | `/login` again. | `errors.md#login-expired`, `#couldnt-save-your-login` |
| (login) | `Sign in again to take your previous account or API key off the config file` / `Your account or API key may still be in the config file` | A credential left in `~/.claude.json`. | `/logout` then `/login`. | `errors.md#sign-in-again-to-take-your-previous-account-or-api-key-off-the-config-file` |
| (startup) | `Refusing to send credentials to non-https token endpoint` | An MCP OAuth token endpoint isn't https. | Fix the server URL. | `errors.md#refusing-to-send-credentials-to-non-https-token-endpoint` |
| (startup) | `ANTHROPIC_FOUNDRY_RESOURCE must be a Foundry resource name` | The Foundry resource variable holds a URL or host name. | Give the resource name. | `errors.md#anthropic-foundry-resource-must-be-a-foundry-resource-name` |

## `header` — header names Claude Code sends and reads

These are literal names, so a gateway or proxy that strips or renames one breaks
the client in a specific, diagnosable way. The doc's own rule: "Treat the headers
and body fields as open lists, not closed ones", and "When forwarding to an
Anthropic-format upstream, pass `anthropic-*` request headers and request body
fields through unchanged rather than allowlisting the ones you see today."

| Direction | Header (exact name) | What it carries / why it matters | Evidence |
|---|---|---|---|
| request | `Authorization` | The gateway credential when the developer set `ANTHROPIC_AUTH_TOKEN` — "Sent as the `Authorization: Bearer` header". With a claude.ai login and no gateway credential it carries the login's token. Also carries the `apiKeyHelper` output. | `llm-gateway-protocol.md#request-headers`; `authentication.md#authentication-precedence`; `settings-reference.md#apikeyhelper` |
| request | `x-api-key` | The credential from `ANTHROPIC_API_KEY`, and the `apiKeyHelper` output alongside `Authorization`. | `env-vars.md`; `settings-reference.md#apikeyhelper` |
| request | `anthropic-version` | "API version, currently `2023-06-01`." Must be forwarded unchanged. | `llm-gateway-protocol.md#request-headers` |
| request | `anthropic-beta` | Comma-separated capability values. "Forward the header verbatim; don't allowlist individual values." "when the developer authenticates with a claude.ai login… this header also carries an OAuth capability that the upstream requires, and stripping it fails those requests with `401`". | same |
| request | `anthropic-workspace-id` | Sent on every request for Claude Platform on AWS (`ANTHROPIC_AWS_WORKSPACE_ID`); forward when that's the upstream. | `env-vars.md`; `llm-gateway-protocol.md#request-headers` |
| request | `x-claude-code-session-id` | "A unique identifier for the current Claude Code session." Use it to aggregate one session's requests. | `llm-gateway-protocol.md#request-headers` |
| request | `x-claude-code-agent-id` | Subagent identifier, present only for an agent Claude Code spawned. "Subagent IDs are generated fresh each time Claude Code spawns a subagent." | same |
| request | `x-claude-code-parent-agent-id` | Present only for nested agents. | same |
| request (hint) | `x-claude-code-request-class` | `main`, `subagent`, `workflow`, `compaction`, or `auxiliary`. Sent on every request; off by default on a custom base URL unless `CLAUDE_CODE_GATEWAY_HINT_HEADERS=1`. | `llm-gateway-protocol.md#gateway-hint-headers` |
| request (hint) | `x-claude-code-agent-type` | `Explore`, `Plan`, `general-purpose`, `custom`, `teammate`, or `fork`. Present only on a subagent's own turns; "A user-chosen agent name is never sent". | same |
| request (hint) | `x-claude-code-compaction` | `auto`, `manual`, or `reactive`; names what triggered the compaction. Absent on every other request. | same |
| request (hint) | `x-claude-code-context-compacted` | Present once, on the first main-conversation request after a compaction; a cache keyed on the earlier prefix can be dropped. | same |
| request (hint) | `x-claude-code-prev-tool-durations` | `<name>=<ms>;<name>=<ms>`, at most 32 entries and 4 KB, tool names percent-encoded; excludes permission prompts and hooks. Requires v2.1.283+. | same |
| request (hint) | `x-claude-code-prompt-id` | A random UUID identifying the prompt a request serves; requests not attributed to a prompt omit it. Requires v2.1.283+. | same |
| response | `content-type` | Must be `text/event-stream` on Anthropic Messages responses, and `application/vnd.amazon.eventstream` unmodified on Bedrock — "a different type fails the request". | `llm-gateway-protocol.md#response-headers` |
| response | `retry-after` | "Return integer seconds rather than an HTTP date. Claude Code waits at least that long before the next automatic retry, and outside `CLAUDE_CODE_RETRY_WATCHDOG` sessions a value above 60 stops the retries and shows the error at once." | same |
| response | `x-should-retry` | "`true` marks the response retryable and `false` marks it not retryable." A gateway spend-limit 429 carries `false`. Pass it through unchanged. | same; `errors.md#when-the-retry-watchdog-stops-retrying` |
| response | `anthropic-ratelimit-unified-*` | Read on successes (to show plan usage) and on a 429 (to tell a plan limit or spend cap from a temporary throttle). "Forward the upstream's values unchanged on every response." | `llm-gateway-protocol.md#response-headers` |
| (subprocess) | `CLAUDECODE=1` | Set in subprocesses Claude Code spawns (Bash/PowerShell tools, tmux, hook commands, status line, stdio MCP servers). Use it to detect a Claude Code child. | `env-vars.md#variables` |
| (subprocess) | `CLAUDE_CODE_CHILD_SESSION=1` | Set for Bash/PowerShell/Monitor tools, hook and status line commands — but **not** stdio MCP servers, where `CLAUDECODE` is set instead. | `env-vars.md#variables` |
| (session) | `CLAUDE_CODE_BRIDGE_SESSION_ID` | The session's ID in `session_` form, set while a Remote Control connection is active and removed when it ends; cloud sessions use `CLAUDE_CODE_REMOTE_SESSION_ID` instead. | `env-vars.md#variables` |

## The shape of a `-p` result

Not a message but a literal field set, since a caller parses these fields rather
than the text. `--output-format json` / `stream-json` report a cut-off response in
the `result` field; with the default `text` output the last block of held text is
printed followed by the notice.

| Shape | Fields | What it means | Evidence |
|---|---|---|---|
| result object | `result` (the final text), session id, usage, cost of the run | What a script should read. A cut-off streaming response "reports this message in the `result` field". | `sessions.md#access-conversations-from-scripts`; `errors.md#the-response-above-may-be-incomplete` |
| `is_error` | false on a `success` result; stays false after an auto-mode failure "that auto mode couldn't check" unless `CLAUDE_CODE_DISABLE_UNCHECKED_ACTIONS_ERROR=1` | The one field that hides a fail-closed refusal. | `env-vars.md#variables` (`CLAUDE_CODE_DISABLE_UNCHECKED_ACTIONS_ERROR`) |
| auth status JSON | `authMethod` ∈ `none`, `claude.ai`, `oauth_token`, `api_key`, `api_key_helper`, `third_party`; `configDirectory` (v2.1.268+); `loginExpiresAt` (v2.1.318+, or `null`) | The machine-readable form of the credential in use. | `cli-reference.md` `auth status` row |
| hook stdin/stdout | JSON input on stdin; exit code + stdout/stderr out. "Exit 0 means success, and is the intended exit code when you print JSON for structured control." | See `behaviours.md` for the exit-code contract. | `hooks.md#exit-code-output` |

## Not established

- **The bundled `cli.js`'s internal message table.** Every message above is one the
  documentation quotes verbatim or that a mod in the repo constructs. The binary
  itself is proprietary and not in the GitHub repo, so no message can be read out
  of it here — no exhaustive catalogue is claimed, only these rows.
- **Localized message text.** The docs are published in 12 languages (see
  `llms.txt`); only the English strings are captured. Whether a translated build
  emits translated `API Error:` prefixes is not documented.
- **Exact stderr wording for the "-p run exits non-zero" cases.** `headless.md`
  states the contract ("exits with code 0 on success and a non-zero code when the
  run fails") and that in-run failures print as the result on stdout, but no row
  maps a specific failure to a specific message string beyond the rows above.
- **`/status`, `/doctor`, `/context`, `/hooks`, `/mcp` screen text.** These are
  interactive surfaces the docs describe by content ("the `Setting sources` line
  names the managed source") without quoting the screen, so no verbatim strings
  are recorded.