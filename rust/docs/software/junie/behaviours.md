# Junie — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** Junie is two products and both are documented well enough
to answer the account-gated question concretely:

- **Junie CLI** — the docs at junie.jetbrains.com/docs publish the complete
  reference (flags, environment variables, config files, MCP, custom models,
  sandbox, guidelines), re-vendored on 2026-12-17 into `rust/configs/fixtures/junie/`
  (whole-page text extracts, sha256 per file; pages were revised since the 2026-12-14
  read — footer now 15 December 2026 — and the rows cite the current text by section
  heading). The launcher/installer is open source at github.com/JetBrains/junie
  (commit `cf897aed0b3d376e6905851a3cdefe4e6106eda6`, public repository; the
  2026-12-14 clone at `~/research/junie.git` is gone from that disk, so every
  `install.sh` citation below is checkable at
  https://github.com/JetBrains/junie/blob/cf897aed0b3d376e6905851a3cdefe4e6106eda6/install.sh).
- **The JetBrains IDE plugin / Air / web / mobile surfaces** — account-gated and
  closed; only documented behaviours are recorded.

**Junie is account-gated by default (JetBrains Account, `JUNIE_API_KEY`, or a
service account) but BYOK is a first-class, fully documented channel** — so unlike
the other account-gated clients in this folder, Junie *does* have provider config
files, env vars and flags. The channel matrix is the first section.

## The configuration channels Junie accepts, and how a provider is set through each

| Channel | What it is | How a provider is configured through it | Evidence |
|---|---|---|---|
| **1. BYOK flags/env per provider** | `--anthropic-api-key`, `--openai-api-key`, `--google-api-key`, `--grok-api-key` (xAI), `--meta-api-key`, `--openrouter-api-key`, `--litellm-url`/`--litellm-api-key`, plus `--provider <openai\|anthropic\|google\|xai\|meta\|openrouter\|copilot\|litellm>`. Env twins: `JUNIE_ANTHROPIC_API_KEY`, `JUNIE_OPENAI_API_KEY`, `JUNIE_GOOGLE_API_KEY`, `JUNIE_GROK_API_KEY`, `JUNIE_META_API_KEY`, `JUNIE_OPENROUTER_API_KEY`, `JUNIE_LITELLM_URL`, `JUNIE_LITELLM_API_KEY`. "Only the key for the provider of your selected model is required." | `junie --anthropic-api-key sk-... --model anthropic-claude-sonnet-5` — or set the env var in CI. | rust/configs/fixtures/junie/parameters.txt, rust/configs/fixtures/junie/environment-variables.txt (Provider API keys), rust/configs/fixtures/junie/byok.txt |
| **2. Custom model profiles (a real provider config file)** | JSON profiles in `$JUNIE_HOME/models/*.json` (user) and `.junie/models/*.json` (project); the filename is the profile ID, selected as `--model custom:<profile-id>`. Fields: `id` (required), `baseUrl` (**the complete endpoint URL — Junie does not append a path**), `displayName`, `providerName`, `apiType` (required), `apiKey` (omitted ⇒ no `Authorization` header), `auth{}`, `extraHeaders{}`, `extraBody{}`, `temperature`, `maxContextLength`, `efforts[]`, `defaultEffort`, `primaryModel{}`, `fasterModel{}`. Discovery: `--model-location <path>` (repeatable), `--model-default-locations` (default `true`), and the `model-locations`/`model-default-locations` keys in `config.json`. | `{"baseUrl":"https://api.openai.com/v1/chat/completions","id":"gpt-5","apiType":"OpenAICompletion","apiKey":"${OPENAI_API_KEY}"}` — this is the "every provider" channel. Four `apiType` dialects: `OpenAICompletion`, `OpenAIResponses`, `Google`, `Anthropic`. | rust/configs/fixtures/junie/custom-llm-models.txt |
| **3. `config.json` BYOK/proxies** | `~/.junie/config.json` (user) and `<project-root>/.junie/config.json` (project) support `byok` ("Default BYOK API keys for supported providers", e.g. `{"anthropic":"sk-ant-…","openai":"sk-…"}`) and `proxies` (an array of objects with `name`, `kind`, `api-url`, `headers`). | A checked-in team default for provider keys/proxies. | rust/configs/fixtures/junie/junie-cli-configuration.txt (Supported configuration fields) |
| **4. `auth` (command-based credentials)** | In a custom model profile, `auth{command, args, header, scheme, timeoutMs=5000, refreshIntervalMs=300000}` runs an external command and uses its trimmed stdout as a token. Cached per `(command,args,header,scheme)` with single-flight execution; a failed scheduled refresh keeps the previous token until a `401`/`403`; on `401`/`403` the token is refreshed **once** and the request retried **once**; header precedence is `auth` > `extraHeaders` > `apiKey`; requires Junie CLI newer than `26.12.1` build `4289`; `~/.junie/config.json` shared `auth` blocks are not supported; project profiles load only in a trusted project. *(The 2026-12-14 row added a "TTL order: `FACTORY_API_KEY_HELPER_TTL_MS` env → per-model `apiKeyHelperTtlMs` → 5-minute default" clause — that is **Droid's** `apiKeyHelper` vocabulary and appears on no junie.jetbrains.com page; Junie's documented cadence is `refreshIntervalMs` (default 300000, `0` = refresh only after 401/403), stated above.)* | The gateway/secret-manager channel (e.g. `gcloud auth print-access-token`). | rust/configs/fixtures/junie/custom-llm-models.txt#command-based-authentication |
| **5. MCP servers (tools, not models)** | `.junie/mcp/mcp.json` (project) and `~/.junie/mcp/mcp.json` (user); `mcpServers` with `command`/`args`/`env` (stdio) or `url`/`headers`/`timeout`/`oauth{clientId, callbackPort, useHostedCallback}` (HTTP). Discovery via `--mcp-location` (repeatable) and `--mcp-default-locations` (default `true`). | A provider/gateway reached as a tool source. | rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt |
| **6. Guidelines** | `JUNIE_GUIDELINES_FILENAME`/`--guidelines-filename`, `JUNIE_IDE_GUIDELINES`/`--ide-guidelines`, and the documented file order: `.junie/AGENTS.md` (used exclusively) → `AGENTS.md` + `.junie/playbook.md` + `.junie/rules/*.md` (concatenated) → `.junie/guidelines.md` (legacy). | Per-project instruction injection. | rust/configs/fixtures/junie/environment-variables.txt (Guidelines file) |
| **7. Hooks** | `config.json` `hooks` (shell commands on session lifecycle events), but "For safety, `hooks` and `brave` from the default project configuration file are ignored." | Side-effects on session events. | rust/configs/fixtures/junie/junie-cli-configuration.txt (Supported configuration fields) |
| **8. Action Allowlist + brave mode** | `~/.junie/allowlist.json` holds allowed/restricted commands and patterns; brave mode has three levels (`Off`, `Auto` — a safety classifier approves commands —, `On`) cycled with `/brave` or `Ctrl+B`; a `→ Always allow` action adds to the allowlist. | Approval behaviour for shell commands. | rust/configs/fixtures/junie/junie-cli.txt (Command approval) |
| **9. Sandbox** | `junie --sandbox` (or `/sandbox`) wraps every agent terminal command in `srt`; policy at `~/.junie/sandbox.json` (**the only file used — a project-local `.junie/sandbox.json` is ignored with a warning**) with `allowWrite`/`denyWrite`/`allowRead`/`denyRead`, `network.{unrestricted,allowedDomains,deniedDomains,allowUnixSockets,allowAllUnixSockets,allowSystemCertificateValidation}`, and dynamic path forms `${PROJECT_DIR}`, `${TMPDIR}`, `${GIT_DIR}`, `${GIT_COMMON_DIR}`, `${SSH_AUTH_SOCK}`, leading `~`. | The containment boundary around provider/agent side effects. | rust/configs/fixtures/junie/junie-cli.txt (Sandbox mode) |

**The account-gated part that remains:** inference billed through JetBrains
(`Continue with JetBrains account`, `JUNIE_API_KEY` / `--auth`, or
`JUNIE_SERVICE_ACCOUNT_ID`/`_SECRET`/`JUNIE_WORKSPACE_ID`) still serves only
JetBrains' own model catalog, with BYOK taking priority: "If a model is available
through both the BYOK API key and the JetBrains AI subscription, the BYOK key
takes priority, and the requests are billed to the provider."

## Precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Flags > env | "For settings that exist as both environment variables and command-line flags, command-line flags take priority" (`JUNIE_MODEL=sonnet` + `--model gpt` ⇒ `gpt`). | The CLI flag is the top layer. | rust/configs/fixtures/junie/environment-variables.txt (Configuration precedence) |
| `config.json` merge order (highest first) | 1 command-line flags, 2 inline JSON from `JUNIE_PROXY_CONFIG`, 3 `--config-location` files (later files override earlier), 4 `<project-root>/.junie/config.json` **when the project is trusted**, 5 `~/.junie/config.json`. | Repo config beats the user config. | rust/configs/fixtures/junie/junie-cli-configuration.txt (Configuration precedence) |
| `settings.json` is a separate channel | "There is no single global precedence across both channels: settings such as the model, provider, brave mode, and effort each resolve through their own consumer path, so a value from `config.json` does not simply override, or get overridden by, a value from `settings.json`." | Two independent channels; no single resolution. | same |
| `customizations.json` (lowest) | `~/.junie/customizations.json` ranks below env vars and flags: flags > env vars > `customizations.json` > built-in defaults. It is never created automatically and never loaded from the project. | Personal overrides last. | rust/configs/fixtures/junie/junie-cli-configuration.txt (Customizations JSON) |
| Explicit paths survive untrusted projects | "Paths supplied explicitly through CLI options or environment variables, including `--config-location`, remain enabled because the user selected them deliberately." | An explicit config file always loads. | rust/configs/fixtures/junie/junie-cli-configuration.txt (Project trust) |
| BYOK over subscription | BYOK takes priority over the JetBrains plan when both serve a model. | Cost is charged to the provider. | rust/configs/fixtures/junie/byok.txt (How it works) |
| Model availability depends on auth | "The selection of available models depends on your authentication method… With BYOK, only the provider-specific models are available." | Auth method gates the model list. | rust/configs/fixtures/junie/junie-cli.txt (Model and effort) |
| `--effort` requires a model | Requires `--model`, `JUNIE_MODEL`, `--agent`, or `JUNIE_AGENT`. | Effort alone is not a selector. | rust/configs/fixtures/junie/parameters.txt (`--effort`) |

## Project trust (the gate on repo-provided configuration)

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Three choices | `Keep untrusted` (isolated temporary project Junie storage), `Trust this project` (canonical project dir only), `Trust all projects in <parent>` (canonical parent and everything below). Paths are canonicalized and symlinks resolved; parent trust uses "path-aware containment rather than string-prefix matching". | Trust is per path, not per repo name. | rust/configs/fixtures/junie/junie-cli-configuration.txt (Project trust) |
| What an untrusted project loses | MCP servers, hooks, extensions, models, plans, demos, custom agents or commands, skills, root or project guidelines, project memory, and automatic migration/onboarding sources are **not** loaded; a writable temporary project Junie directory is used instead and MCP/skills/commands added during the session are removed when the process closes. Global sources under Junie Home remain enabled. | A cloned repo cannot change routing by itself. | same |
| Enforcement scope | "Interactive UI launches always resolve project trust… Non-interactive JSON, ACP, and Gateway launches (as well as child repository roots) also enforce project trust: if no valid trust marker or verified linked Git worktree trust exists, they keep the project untrusted and isolate `<project-root>/.junie` (printing a notice to `stderr` in headless runs when `.junie` files are skipped)." | Headless runs are gated too. | rust/configs/fixtures/junie/junie-cli-configuration.txt (Project trust); rust/configs/fixtures/junie/junie-headless.txt (Project trust) |
| CI opt-in | `--trust-project` / `JUNIE_TRUST_PROJECT=true` applies only to the current process, never writes markers, and still refuses to trust the user home directory. "Ambient `CI=true` is intentionally not auto-trusted because fork pull request workflows also set `CI=true` on untrusted checkouts." | Never infer trust from `CI`. | rust/configs/fixtures/junie/junie-headless.txt (Project trust) |
| Marker storage | Only a project-trust authentication key in macOS Keychain / Windows Credential Manager / Linux Secret Service, with an owner-only `authentication-key` file fallback inside the trust directory. Markers live under `<Junie Home>/trust` (default `~/.junie/trust`), one per exact-project or parent scope, and contain kind + canonical path but "cannot grant trust unless its integrity code matches that key". Nor the key nor markers are written to `settings.json` or the plaintext `secure_credentials.json` fallback. | Deleting a marker revokes trust on the next process. | rust/configs/fixtures/junie/junie-cli-configuration.txt (Project trust) |

## Malformed / unparseable config

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Unknown flag / option | The installer rejects unknown options (`ERROR: Unknown option: $1`, exit 1). No CLI parse-error behaviour is documented for `junie` itself. | — | JetBrains/junie @ `cf897aed` — `install.sh` (`usage()` parse loop: `Unknown option: $1`, then `usage >&2`, exit 1) |
| Invalid `efforts`/`defaultEffort` | The profile "fails validation on load"; `efforts` "must be non-empty and contain no blank names". | The profile is unusable, not partially applied. | rust/configs/fixtures/junie/custom-llm-models.txt |
| Unresolved `${VAR}` | The profile fails to load with an error naming the missing variable; references must match `${NAME}` (letter/underscore start, alphanumerics/underscore) and literal values without `${...}` are used as-is. | No partial secrets. | rust/configs/fixtures/junie/custom-llm-models.txt#environment-variables |
| Unknown keymap/customizations keys | Never crash: "valid defaults remain active and concise startup warnings are surfaced"; customizations keys of the wrong type "are ignored with a warning in the logs". | Degrades to defaults. | junie-cli-configuration.html |
| Malformed project config file | Not documented — no statement about an invalid `config.json`, `mcp.json`, or model profile beyond the specific validation rules above. | See Not established. | *(no page)* |

## Model profiles: merge semantics and wire behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Role inheritance | `primaryModel`/`fasterModel` inherit top-level properties; simple fields are replaced by the override; credentials (`auth`/`apiKey`) are **replaced as a whole**; `extraHeaders` merge case-insensitively (role wins); `extraBody` merges recursively for nested objects, otherwise the role value wins. | A role can change endpoint or key independently. | rust/configs/fixtures/junie/custom-llm-models.txt#merging-logic |
| `fasterModel` purpose | Internal helper tasks: "selecting the capabilities relevant to a task and, when no built-in JetBrains AI models are available, summarization. It runs with its `defaultEffort`." | Cheap models are used for helpers, not the main turn. | rust/configs/fixtures/junie/custom-llm-models.txt (Profile structure) |
| Capability guidance | The docs warn about weak models (ignoring instructions, malformed tool calls, looping, losing context) and recommend strong instruction following, reliable tool calling, coding focus, and a large context window; small models are "best kept for the `fasterModel` role". | Model quality gates whether the agent completes work. | rust/configs/fixtures/junie/custom-llm-models.txt (Choosing a capable model) |
| Effort wire mapping | OpenAI-compatible endpoints get `reasoning_effort` (chat completions) or `reasoning.effort` (Responses); `"none"` is sent when declared and sampling params are kept; for any other effort **both `temperature` and `top_p` are omitted**. Custom effort names are allowed (`turbo`, `deep`) and preserved on the wire. | Effort changes the request shape, not just a parameter. | rust/configs/fixtures/junie/custom-llm-models.txt (Wire format mapping) |
| `extraBody` | Merged into the top level of the request JSON; "If a key conflicts with a field Junie already sets (for example, `model` or `messages`), the `extraBody` value takes precedence". | A proxy tag can override a core field. | rust/configs/fixtures/junie/custom-llm-models.txt (Extra body) |
| `temperature` | Not sent by default; when set with a non-`none` effort it is omitted. Recommended values are listed per model family (DeepSeek 0, Gemini 1, Kimi 0.6–1, GLM 0.7, Qwen 0.6, MiMo 0.3) with a warning that `0` may cause looping. | A visible knob with documented defaults. | rust/configs/fixtures/junie/custom-llm-models.txt (Temperature) |
| `baseUrl` is absolute | "The `baseUrl` is used as the complete endpoint URL — Junie does not append a path to it." | Must include `/v1/chat/completions` etc. | rust/configs/fixtures/junie/custom-llm-models.txt (Example profiles) |
| Selection syntax | `--model custom:<profile-id>`; in the TUI custom models appear in the Custom tab after the built-in providers' tabs. | Custom models are namespaced. | rust/configs/fixtures/junie/custom-llm-models.txt (Using custom models) |
| Junie Local | "the JetBrains inference engine for macOS on Apple Silicon and Windows on NVIDIA RTX, whose installer writes the model profile for you" — the repo ships `local/models/*.json` profiles and `install.sh --local-model`. | A documented local-model path with a prewritten profile. | rust/configs/fixtures/junie/custom-llm-models.txt; JetBrains/junie `local/README.md`, `install.sh` (`install_local_model()` failure branch) |

## MCP behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| File locations | `.junie/mcp/mcp.json` (project) and `~/.junie/mcp/mcp.json` (user); "The files `.junie/mcp/mcp.json` and `~/.junie/mcp/mcp.json` configure Junie-only MCP servers, including Junie in ACP sessions." | Two scopes, project first when both define the same name ("If a Junie-local server and a client-provided server have the same name, Junie uses its local configuration"). | rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt |
| Default enable | Servers from the Installation Assistant or imported from `mcp.json` are enabled by default. | No enable step. | same |
| Local server working directory | "In a trusted project, configured local servers start from the project root. In an untrusted project, user-scope servers can still start. Junie CLI runs them from an isolated directory or Junie Home outside the project. Relative paths in local server commands resolve from the server's working directory." | The CWD of a stdio server changes with trust. | rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt (Add an MCP server) |
| Timeout | 60 s default per request (startup handshake, tool listing, and each tool call); `timeout` in ms, 1000–3600000. | A slow first `npx`/Docker start can exceed it. | rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt (Request timeout) |
| OAuth callback | Loopback `http://localhost:<port>/callback` on the first free port in `62345`–`62364`; `oauth.callbackPort` pins one; a busy pinned port fails immediately with the port and bind error; `useHostedCallback=true` requires the default range; without `clientId`, a custom port skips CIMD discovery and falls back to DCR. | Port policy is strict and documented. | rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt (OAuth callback port) |
| Credential identity | OAuth credentials key on `url` + custom `headers` + `oauth` settings, so "One authorization can serve projects, Git worktrees, and subagent directories with the same identity"; deleting a user-scope URL server "can remove old credentials" only when no remaining server in any locally known scope, custom folder, or extension shares the identity. | Credentials are shared across scopes with the same endpoint identity. | rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt (OAuth authorization) |
| Shared Air servers | `~/.jetbrains/mcp/mcp.json` for Air agents (a separate path from Junie's own). | Air and Junie do not share one file. | rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt (shared Air servers) |
| Reconnect rules | → Reconnect exists only for Failed/Inactive; → Authorize for Authorization required; → Approve for Approval required. | Recovery is status-specific. | rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt (Reconnect to an MCP server) |
| IDE database tools (EAP) | With Database Tools + SQL support and configured data sources, Junie auto-exposes `list_database_connections`, `test_database_connection`, `list_database_schemas`, `list_database_object_kinds`, `list_schema_objects`, `get_database_object_description`, `execute_sql_query`, `preview_table_data`, `list_recent_sql_queries`, `cancel_sql_query`; with no data sources or a late IDE probe "Junie omits these tools automatically so they do not consume context space". | Tool availability is environment-dependent. | rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt (JetBrains IDE database tools) |

## Sandbox, allowlist, approvals

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Sandbox scope | Terminal commands and native edit tools (`search_replace`, `create`, `apply_patch`, `undo_edit`) may write only to the project dir, git dir, temp dirs and a curated cache set (`~/.gradle`, `~/.m2`, `~/.npm`, …). Reads are unrestricted except `~/.ssh` (only `config` and `known_hosts`). Network is unrestricted by default. **"MCP servers, hooks, and operations performed directly by Junie CLI outside those tools are not isolated by this sandbox."** | The sandbox is not a complete containment. | rust/configs/fixtures/junie/junie-cli.txt (Sandbox mode) |
| `srt` hard limits | `srt` itself denies `.git/hooks`, `.git/config`, shell rc files, `.mcp.json`, and `.vscode`/`.idea`, so "`git remote set-url` therefore fail while the sandbox is on"; macOS blocks Unix sockets unless listed and denies Apple Events (so `open`/`osascript` fail). | Some commands can never be allowlisted. | same |
| Git in worktrees | git metadata lives outside the working tree, so Junie asks git where its directories are and allows them "after verifying that the external metadata belongs to the current worktree"; a separate git dir must set local `core.worktree` to the project path. | Worktree git operations work, but only with verification. | same |
| Go-based tools | Go binaries ignore `SSL_CERT_FILE` on macOS and validate through the system trust daemon, which the sandbox blocks (`tls: failed to verify certificate: x509: OSStatus -26276`); the default policy sets `network.allowSystemCertificateValidation: true`, and setting it `false` closes that channel. No effect on Linux. | `gh`/`kubectl`/`gcloud` work by default. | same |
| Per-command environment | `srt` gives each command a private `TMPDIR` plus proxy/cert variables; Junie strips them from the shell state between commands. | No env leakage between commands. | same |
| Brave mode memory | "your brave-mode preference is remembered separately for sandboxed and non-sandboxed sessions"; toggling `/sandbox` swaps the effective value; the default when sandbox is first enabled is `On`. | Two independent approval states. | same |
| Policy file immutability | The policy file "stays on the terminal sandbox's deny-write list"; the agent may edit it only with a native edit tool naming only `~/.junie/sandbox.json`, with a fresh `Allow once` for every change; "Manual edits outside Junie still require toggling `/sandbox` off and on before a new task (or restarting Junie); the active session never rereads unapproved content." | A repo cannot widen its own sandbox. | same |
| Action Allowlist | `~/.junie/allowlist.json`, editable by hand; brave mode `/brave` ⇄ `Ctrl+B`, three levels. | Command approval is file-backed. | rust/configs/fixtures/junie/junie-cli.txt (Command approval) |
| Allowed tools (headless) | `--allowed-tools` takes comma-separated built-in and MCP tool names (`mcp_<server>_<tool>`); "terminal tools always remain enabled"; non-interactive only. | Tool narrowing is available in CI. | rust/configs/fixtures/junie/parameters.txt (`--allowed-tools`) |
| Step limits | `--max-steps` "Takes precedence over the `MAX_STEPS` environment variable and the step limit setting." | A hard cap on iterations. | same |

## Sessions, state, environment, updates

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| `JUNIE_HOME` / `JUNIE_DATA` | `JUNIE_HOME` overrides `~/.junie`; `JUNIE_DATA` is where the managed launcher stores installed versions and update archives (default `~/.local/share/junie`). | Profiles move with the home dir. | rust/configs/fixtures/junie/environment-variables.txt (Configuration files) |
| Session storage | `events.jsonl` per session with a continuously updated `transcript.md` beside it; subagent transcripts in the session's `subagents` folder; `/history` for task history; `--session-id` / `junie://sessions/<id>` to resume; `--fork-session` to copy. | Session state is a first-class, addressable resource. | rust/configs/fixtures/junie/junie-cli.txt (View session transcript); rust/configs/fixtures/junie/parameters.txt |
| Session portability | `junie teleport-session <id>` packs a finished session (conversation, plan, checkpoints, **uncommitted code**) into a zip; `junie continue-session <zip>` unpacks it into a clean checkout of the same repo (`--project`, `--replace`). | Cross-machine session handoff. | rust/configs/fixtures/junie/parameters.txt (Commands) |
| Remote ship tokens | `JUNIE_SHIP_REVIEWER_TOKEN` / `JUNIE_SHIP_FIXER_TOKEN`; "passed only to Junie CLI's own `gh`, `glab` and `git` calls, never to shells the agents run"; GitHub App installation tokens supported. | Credential scoping for review automation. | rust/configs/fixtures/junie/environment-variables.txt (Remote ship) |
| Prompt usage log | `--log-prompt-usage` / `JUNIE_LOG_PROMPT_USAGE` appends each prompt's text (up to 100 lines), token count and cost to `<Junie Home>/logs/log-prompt-<date>-pid-<pid>.log`; disabled by default; "Interactive and ACP logging requires a local development build and excludes replayed completions". | The only per-prompt audit channel. | rust/configs/fixtures/junie/parameters.txt (`--log-prompt-usage`) |
| Update channels | Managed launcher: `--channel=release|eap` (only with `junie update`), `--use-version=<build>`, `--force`; one-shot `--eap/--nightly/--experimental/--release/--channel=<name>` installs another channel for a single launch and exports `JUNIE_SKIP_UPDATE_CHECK=1` for it; `config.json` `auto-update`; `--skip-update-check` / `JUNIE_SKIP_UPDATE_CHECK`. | Version pinning is documented and scriptable. | rust/configs/fixtures/junie/parameters.txt (Managed launcher options); JetBrains/junie @ `cf897aed` `install.sh` (one-shot channel flow) |
| Cache management | `junie cache` (disk usage), `junie cache clean [--dry-run] [--sessions]`. | Housekeeping commands. | rust/configs/fixtures/junie/parameters.txt (Commands) |
| Prompt history | "Junie CLI preserves your prompt history across all sessions and application runs", searched with `Ctrl+R`. | Cross-session state. | rust/configs/fixtures/junie/junie-cli.txt (Search the prompt history) |
| Non-interactive exit / output | `--output-format text|json|json-stream`, `--json-output-file`, `--input-format text|json`; JSON review/ship input shapes (`codeReviewTask`, `shipTask`) with defaults (`maxRounds` 3, `checksTimeout` 30m, `allowApprove` true, `allowHumanMention` true). | Structured CI output. | rust/configs/fixtures/junie/parameters.txt |
| Multi-session & worktrees | `/new` starts another live session in the same instance; existing sessions keep running and remain in Task history; parallel sessions use worktrees. | Concurrency is session/worktree-based. | rust/configs/fixtures/junie/junie-cli-worktrees.txt (Start another session) |
| Keymap resolution | `Auto` (default) starts from `default` and merges overlays by priority — `10` OS (`macos`, `windows` incl. WSL via `WSL_DISTRO_NAME`/`WSL_INTEROP`), `20` IDE (`jetbrains-ide`, `jetbrains-ide-macos`), `30` multiplexer (`tmux` via `$TMUX`, `zellij` via `$ZELLIJ`, `screen` via `$STY`), `100` custom drop-in overlays; presets may declare `extends`, `priority`, and `when {os, terminal, protocol, envPresent, envAbsent, envEquals}`. Unknown `os`/`terminal`/`protocol` values trigger startup warnings. `/settings` shows `Auto`/`Default`/built-in presets and custom keymaps from synced settings. | Terminal capability changes which shortcuts exist. | rust/configs/fixtures/junie/junie-cli-configuration.txt (Keymap selection and Auto mode) |

## Rate limits, retries, timeouts

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Model-request timeouts | Not published. No overall request timeout, idle timeout, or streaming timeout is documented for the CLI's LLM calls. | See Not established. | *(no page)* |
| Retry behaviour | Only the `auth` path is documented: on `401`/`403` the token is refreshed once and the request retried once; a failed scheduled refresh keeps the previous token. No model-level retry or backoff policy is published. | See Not established. | rust/configs/fixtures/junie/custom-llm-models.txt#command-based-authentication |
| MCP request timeout | 60 s per request by default; 1000–3600000 ms allowed. | The one documented timeout. | rust/configs/fixtures/junie/junie-cli-mcp-configuration.txt#request-timeout |
| `auth` command timeout | `timeoutMs` default 5000 ms; the process is killed and the request fails. | A bounded credential-minting budget. | rust/configs/fixtures/junie/custom-llm-models.txt#command-based-authentication |
| Token refresh cadence | `refreshIntervalMs` default 300000 ms (5 minutes); `0` = refresh only after `401`/`403`. | Bounded staleness. | same |
| Sandbox runtime check | Before enabling sandbox mode, "Junie starts the real runtime with the generated settings and checks that a controlled forbidden write is blocked. With network filtering enabled, it also checks that a direct connection to a local test listener is blocked. An intentionally unrestricted network is not reported as isolated. These are startup checks, not a proof against every possible escape." | A documented, bounded verification. | rust/configs/fixtures/junie/junie-cli.txt (Sandbox mode) |
| Review/ship rounds | `--ship --max-rounds` default 3 (positive whole number, nightly only); remote `checksTimeout` default 30m. | Bounded review-fix loops. | rust/configs/fixtures/junie/parameters.txt |
| Provider rate limits | Not documented — with BYOK, rate limits are whatever the provider enforces; Junie publishes no 429 handling. | See Not established. | *(no page)* |

## Not established

- **No exit codes for the `junie` command itself** (success/failure/auth) are published, and
  no headless exit-code contract exists.
- No request/stream timeouts, retry counts, backoff, or rate-limit handling for model calls.
- No HTTP status table: BYOK traffic is direct CLI→provider, and the JetBrains-served path
  publishes no statuses.
- Behaviour on malformed `config.json`/`mcp.json` (beyond the specific field rules) is not
  documented.
- The IDE plugin's settings schema (VS Code-style `Junie:*` configuration keys), Air, and the
  web/mobile surfaces were not readable from this host — junie.jetbrains.com/docs serves a
  redirect shell for `.html` paths reached through www.jetbrains.com/help/junie, and
  www.jetbrains.com/help/ai-assistant is unreachable — so their configuration surfaces are
  recorded only where the CLI docs describe them.
- No live run of `junie` was performed from this host (no account), and the installer was not
  executed.