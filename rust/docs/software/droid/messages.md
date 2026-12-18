# Droid — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** Droid (Factory AI) is closed source, so this is the
**literal text its documentation quotes** — CLI stdout/stderr formats, API error
envelope fields, and the prose-quoted UI messages — plus the FAQ-page answer text
that the docs ship as `schema.org/FAQPage` structured data. Quoted verbatim where
the docs quote it; marked as a paraphrase where they only describe it. Fetched from
docs.factory.ai and re-vendored on 2026-12-17 into `rust/configs/fixtures/droid/`
(`droid-cli.cli-reference.md`, `model-independence.byok.md`,
`enterprise.hierarchical-settings-and-org-control.md`, and — excerpted —
`api-reference.sessions.excerpt.md`); rows cite the vendored file plus the page's own
section heading, because the corpus's URL fragments have partly gone stale.

## CLI stdout / stderr formats (documented shapes)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| exit 0 | `{"ok": true, "data": {...}}` on stdout | A `droid loop` / `work-item link` / `analytics` command succeeded. | Parse stdout as one JSON object. | rust/configs/fixtures/droid/droid-cli.cli-reference.md §Run loop, work item, and analytics commands |
| exit 1 | `{"ok": false, "code": "...", "error": "...", "details": {...}}` on stderr (details "sometimes") | Command failure with one of the codes in status-codes.md. | Match on `code`. | same |
| unknown command | "A command group that is not enabled for your organization fails with an unknown-command error" (paraphrased, not quoted) | The org has not enabled that command group. | Enable it, or treat as 404-like. | same |
| startup failure | plain-text error on stderr instead of JSON, "such as a settings file it cannot read" | Droid could not start. | Read stderr as text. | same |
| exit 1 | `in_process_command` (code), with `details.tool` and `details.scriptPath` naming the tool to call | The command was run where it only runs as a tool. | Call `details.scriptPath` (e.g. `tools.loop.create`). | same |
| `droid computer list` (JSON) | `{"ok": true, "data": {"serviceAccount": …, "computers": [{id, name, providerType, thisMachine, status}], "environments": {"ok": true, "items": [...]} \| {"ok": false, "error": …, "status": …}}}` | The documented result shape; `data.environments.ok` false means the Environment **lookup failed**, not that none exist, and the top-level `ok` can still be true. | Check `data.environments.ok` before reading `items`. | rust/configs/fixtures/droid/droid-cli.cli-reference.md §Read the JSON result |
| `droid computer list` (human) | A table with `COMPUTER`, `STATUS`, `PROVIDER`, `ID` columns; current machine marked `(this machine)`; Environments table with `ENVIRONMENT`, `STATUS`, `SCOPE`, `LAUNCHABLE`, `ID` and `LAUNCHABLE` = `yes`/`no`. | Human-readable inventory. | Use `--human` only in interactive use; scripts should read JSON. | rust/configs/fixtures/droid/droid-cli.cli-reference.md §Read the human output |
| (no computers, human) | `No computers registered for service account "<name>".` | The selected service account has no computers. (With no service account selected, "it prints a message instead: how to register this machine".) | Register a computer. | same |
| (Environment lookup failure, human) | `Factory Environments could not be listed (HTTP <status>: <error>).` — or `Factory Environments could not be listed (<error>).` "Without an HTTP status" | The Environments lookup failed while the computer list still succeeded. | Retry or ignore; computers are unaffected. | same |
| `droid rules check` | `--json` "Print the report as one JSON object, including rule diagnostics and, when requested, decision and match details." | Rule validation/preview report. | Exit 0 even when the preview says block; exit 1 on invalid rules or failed examples. | rust/configs/fixtures/droid/droid-cli.cli-reference.md §Check permission rules |
| `droid rules check` (wrapper) | `--file` accepting "a full settings wrapper is not accepted" (paraphrased: "which rejects a full settings wrapper") | `droid rules check --file` wants a rules file, not settings.json. | Pass rules only. | same |
| `droid update` (npm install) | "Running `droid update` from an npm installation reports that auto-update is unavailable." | npm builds ship with in-process updaters disabled. | Pin via npm version. | rust/configs/fixtures/droid/droid-cli.cli-reference.md §Installation |
| update check | `droid update --check` — "check for an available update without installing it" | Update probe. | Use in CI to detect drift. | same |

## BYOK troubleshooting FAQ strings (verbatim question titles + answer text)

These are the only first-party error explanations Droid publishes; they are
shipped as `FAQPage` structured data on the BYOK page.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| selector | **Model not appearing in selector** — "Check JSON syntax in `~/.factory/settings.json`" · "Settings changes are detected automatically via file watching" · "Verify all required fields are present" | A custom model did not load. | Fix JSON; confirm all required fields (`model`, `provider`). | rust/configs/fixtures/droid/model-independence.byok.md §Troubleshooting (FAQPage structured data) |
| startup error | **"Invalid provider" error** — "Provider must be exactly `anthropic`, `openai`, `generic-chat-completion-api`, or `bedrock-converse`" · "Check for typos and ensure proper capitalization" | The `provider` value is not one of the four supported types. | Fix the value; note this exact-match rule is the strongest provider gate in Droid. | same |
| auth | **Authentication errors** — "Verify your API key is valid and has available credits" · "Check that the API key has proper permissions" · "Confirm the base URL matches your provider's documentation" · "If using `apiKeyHelper`: run the command yourself from your home directory and confirm it exits 0 and prints a valid token to stdout. A failed command enters a short cooldown, and Droid ignores `apiKeyHelper` in project and folder settings." | Provider rejected the credential. | Follow the checklist; remember `apiKeyHelper` is stripped from project/folder settings. | same |
| local model | **Local model does not connect** — "Ensure your local server is running (e.g., `ollama serve`)" · "Verify the base URL is correct and includes `/v1/` suffix if required" · "Check that the model is pulled/available locally" | A local OpenAI-compatible endpoint is unreachable or misaddressed. | Fix `baseUrl`; note the `/v1/` suffix requirement. | same |
| quota | **Rate limiting or quota errors** — "Check your provider's rate limits and usage quotas" · "Monitor your usage through your provider's dashboard" | Upstream 429/quota. | Raise provider limits; Droid gives no retry guidance. | same |
| missing env var | "If a referenced variable is not set, Droid fails fast with a clear error naming the missing variable instead of sending the literal `${VAR_NAME}` to AWS." (paraphrase of documented behaviour) | `${VAR_NAME}` interpolation failure. | Set the variable. | rust/configs/fixtures/droid/model-independence.byok.md §Environment variable interpolation |
| requestMetadata limits | "Droid checks these limits per model, at request time… A violation fails only that model with a message naming the offending key, rather than invalidating your whole settings file." | Bedrock `requestMetadata` constraints (≤16 entries; keys 1-256 chars; values ≤256 chars; charset `[A-Za-z0-9 :_@$#=/+,.-]`). | Fix the offending key; other models keep working. | rust/configs/fixtures/droid/model-independence.byok.md §Request metadata |
| requestMetadata shape | "If the block itself cannot be represented at all (not an object of string values, or two keys that collapse onto the same name after `${VAR_NAME}` expansion), Droid logs a warning naming the key, drops `requestMetadata` for that model, and keeps the rest of your settings." | Malformed `requestMetadata`. | Read the warning; the rest of the config survives. | same |
| AWS region | "If none of these supply a region, Droid fails fast with a clear error rather than silently defaulting, so requests never target a region the workspace did not choose" | Bedrock region unresolved (`AWS_REGION` → `AWS_DEFAULT_REGION` → profile region). | Set one of the three. | rust/configs/fixtures/droid/model-independence.byok.md §Region resolution |

## Settings / config behaviours expressed as documented prose

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| org settings unavailable | "Droid logs the failure and does not fall back. It treats org policy as unavailable, so plugin and marketplace changes are refused until the file is fixed. A broken admin deployment is **not** silently bypassed." (about a system-managed `settings.json` that is unreadable, malformed, or fails schema validation) | A hard-stop rather than degraded mode. | Fix the file. | rust/configs/fixtures/droid/enterprise.hierarchical-settings-and-org-control.md §System-managed settings file |
| org model restriction note | "Model restrictions still apply to models Factory serves, because Factory checks them on each model request, but not to custom models Droid calls directly." (when no saved org settings exist) | Without org settings, allowlists stop applying to BYOK. | Ensure org settings load, or accept the gap. | rust/configs/fixtures/droid/enterprise.hierarchical-settings-and-org-control.md §When Factory cannot be reached |
| MCP policy | "When enforcement is enabled, a server must match at least one entry; an empty or absent allowlist blocks all servers, even if a project or user configures them." | `mcpPolicy.enabled: true` with an empty allowlist = MCP off. | Add allowlist entries. | rust/configs/fixtures/droid/enterprise.hierarchical-settings-and-org-control.md §MCP (mcpPolicy property) |
| managed settings schema note | "Every property is optional; omit any field you do not need to set." | The org-managed settings schema is fully optional. | — | rust/configs/fixtures/droid/enterprise.hierarchical-settings-and-org-control.md §Org-managed settings schema |
| permission rules | "Invalid definitions and failing examples prevent managed-settings saves. For local files, invalid rules can instead be skipped at runtime, so always run the checker." | Local invalid rules are skipped silently; org ones block the save. | Run `droid rules check`. | rust/configs/fixtures/droid/enterprise.hierarchical-settings-and-org-control.md §Manage permission rules |

## API error envelope fields

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 4xx/5xx | `{"detail": "…", "status": <number>, "title": "…", "metadata": {…}, "requestId": "…", "code": "…", "displayToUser": true\|false, "error": {…}}` — `detail` "Human-readable error message", `title` "HTTP status title", `requestId` "Request identifier to include when contacting support", `code` "Stable machine-readable error code, when one applies", `displayToUser` "True when `detail` is curated copy that is safe to show users". | The documented error object; `error` repeats the same fields "for clients that only read `body.error`". | Read `detail` only when `displayToUser` is true; always send `requestId` to support. | rust/configs/fixtures/droid/api-reference.sessions.excerpt.md (error envelope + response blocks 400–504) |
| 415 | `{"message": "Request validation error", "errors": [ … ]}` with `errors` described as "Framework validation issues, when available". | The one envelope that is not the standard shape. | Read `errors[]`. | rust/configs/fixtures/droid/api-reference.sessions.excerpt.md (415 response block) |

## Not established

- Droid does not publish its runtime log lines, TUI banner text, or per-exception stderr
  strings; nothing above was reconstructed for them.
- No verbatim text is published for provider-originated errors (upstream 401/429/5xx), so
  there is no way to map Droid's rendering of a provider failure.
- No live run of `droid` and no API call were performed from this host (no account), so
  nothing here is an observed capture.