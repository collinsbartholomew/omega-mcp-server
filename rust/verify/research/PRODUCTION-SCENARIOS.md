# PRODUCTION-SCENARIOS.md — every use case the tool must survive

**Status:** research only. No source file edited, no cargo run, no build, no network.
**Scope:** the 100 provider families in `rust/docs/providers/` and the 42 clients in `rust/docs/software/`, read through the tool's own code.
**Operator's instruction, verbatim:** "implement every possible production use case scenario".

## The provability labels, and why they matter

- **PROVABLE** — a file written and read back, a loopback upstream on `127.0.0.1:0`, a temp home, a temp SQLite file. Runs on this host with no install.
- **NEEDS-CLIENT** — a real spawn or a real request against the client binary.
- **NEVER-HERE** — an encrypted blob, a GUI dialog, a live account API. **Named, not papered over.**

A scenario implied to be covered but not is worse than one known to be missing.

## The three-way split

| Group | Scenarios | Provable here | Needs the client | Never provable here |
|---|---|---|---|---|
| 1 — Provider-side | **119** (P-01…P-125) | 117 | 0 | 2 |
| 2 — Client-side | **78** (C-01…C-78) | 62 | 9 | 4 |
| 3 — Concurrency & lifetime | **27** (L-01…L-27) | 25 | 2 | 0 |
| 4 — Write-path | **30** (W-01…W-30) | 28 | 2 | 0 |
| 5 — Resource & platform | **18** (R-01…R-18) | 15 | 3 | 0 |
| 6 — Operator-action | **42** (O-01…O-42) | 33 | 0 | 9 |
| **TOTAL** | **314** | **280** | **16** | **18** |

**Never provable here, named:** an encrypted blob — Void's `void.settingsServiceStorageII` and its silent `defaultState()` reset, which no test can even read (C-57). A GUI — the JetBrains AI / Msty / Trae / Cursor dialogs (O-09…O-13) and the Roo Code / Warp secret stores (O-37, O-38). An account API — Windsurf, Copilot Chat, Amp, Codeium, ChatGPT Desktop, Tabnine's admin console (O-21, O-29…O-34). A live provider account — the real ban, the real 529 (P-125). An Msty restore that "replaces everything" (C-58).

---

## The defects the suite must assert as gaps, not pass over

**A test that silently agrees with a defect is worse than no test.** These are known and unlanded; the suite asserts the current shape and names the gap:

| ID | Defect | Scenario |
|---|---|---|
| E3 | `is_auth_label`'s substring arms over-match — a `400 invalid_api_key_format` benches the whole account | P-17 |
| E4b | `retry_after_from` uses `.find(...)` — **first-wins**, while the contract asks for the widest, so `set_retry_after` can *lower* the hint it relays | P-66 |
| R3 | A transport failure benches the whole account for the full cooldown, contradicting §4's "never the whole account" | P-106 |
| B2 | The Gemini `?alt=sse` form splits on the **last** colon, so a `:free` id truncates to the paid one — "the client asked for the free model and is served the paid one, at the paid price, with no annotation and no log" | P-99 |
| S1 | `mark_free` and `free_variants` disagree, so a `-free` id through a `Colon` family is served double-marked | P-100 |
| K3 | A client that opens a stream and stops reading holds its thread, its upstream socket and one of the 512 in-flight slots **forever**; `std::thread::scope` joins a corpse on shutdown | L-02, L-08 |
| K4 | The accept-loop's 503 is written on its own thread with no write timeout, and the in-flight check is a load-then-act race | L-09, L-10 |
| R2 | The fall-through claim is uncoordinated — two requests that both fell through can land on one account | L-18 |
| — | The daemon's soft memory ceiling is a **no-op**: `limits.rs` is not declared in `lib.rs`, and the compiled `apply_memory_limit` parses the limit and throws it away (`main.rs:47` does `let _ =`) | R-05 |
| D12 | The `config show` golden tests embed Unix paths and are ungated, so the suite cannot go green on Windows | R-12 |
| D13 | The fixture suite enforces Linux paths only; no test ties a code-resolved Windows path to the inventory | R-11 |
| — | `crush.db` file-level corruption is **code-complete and doc-empty**: `mediafix.rs` repairs content only, with no integrity check and no documented behaviour | C-66 |

---

## Group 1 — provider-side conditions (119 scenarios)

The bridge's answer to every row is `limit_scope`, `limit_scope_with_body`, `short_stand_down`, `retry_after_from`, `carries_completion` and the rotation. Every row is provable against a loopback answering a chosen status/body/header set, with a real family cited so the test is not arbitrary.

### §1.1 The 402 family — P-01…P-10

Venice's 402 is an **x402 crypto challenge**, not a balance error; Baseten/ArcEE/Cline/Featherless/Friendli/Gemini/Cerebras answer 402 for exhausted credits; OpenRouter splits by `limit_source` (`openrouter_in_flight_budget` is TRANSIENT with a Retry-After, `openrouter_credits` is PERMANENT); Chutes' 402 "may depend on the private chute owner's balance, not the caller's"; AimLAPI's mint reservation; Cloudflare Gateway codes `2052`/`2021`/`400 2044`; Cohere's monthly billing cap; **DMXAPI's billing exhaustion arrives as the token/group quota 403, not a dedicated balance code**; CoArena's two surfaces.

### §1.2 403 vs 400-for-missing vs 401-for-wrong — P-11…P-18

**AI21 answers 400 for a *missing* credential** — the one place a family's undocumented status changes the verdict, via `limit_scope_with_body`. AI21's 401 is for a *wrong* key. Novita answers 403 for both missing and bad; ZenMux answers **403 to a request with no credential at all** (live-probed); Sarvam/Scaleway/OVH auth failure is 403. The negative control: a genuinely malformed 400 benches **nothing**. LocalAI's missing and wrong key return an **identical body**, so the tool must check key presence first.

### §1.3 529 platform-overload vs 429 account-throttle — P-19…P-33

IONOS splits `529 server_overloaded` ("Capacity is currently exhausted across the entire service… does not mean your contract has exceeded its quota") from `user_overloaded`. Nebius: "a 529 is not cured by slowing down, and a 429 is not cured by retrying into a busy endpoint." **OVH's 529 is NOT ESTABLISHED** — the registry must ship a hole, not a row. Cloudflare Workers' daily 10,000-neuron allocation; Anthropic's spend-cap 429 with **no retry-after**, terminal until the calendar; OpenAI splitting by `error.code`; Qianfan's eleven codes; Kimi Coding's "six of the nine 429 messages are non-retryable"; **NanoGPT's auth-throttle 429 that "is not a throughput limit"**, reclassified from a reason header; Perplexity's "requests rejected with a 429 are not billed".

### §1.4 200-OK-while-serving-nothing — P-34…P-41

**Gemini's `models.list` answers 200 for any key that exists** — "a 200 from models.list doesn't guarantee inference calls are enabled". Twenty families answer a keyless catalog 200 (CHUTES, CLINE, DEEPINFRA, FEATHERLESS, HELICONEGATEWAY, KILOCODE, NANOGPT, NOVITA, OLLAMACLOUD, OPENCODEZEN, OPENROUTER, OPPER, OVH, REQUESTY, SAMBANOVA, SARVAM, VENICE, VERCELAIGATEWAY, WAFER, ZENMUX). Local servers with open health routes: TGI, llama.cpp, SGLang, LocalAI, Ollama/vLLM, LM Studio, GPT4ALL. **LLM7 is the one family where a keyless 200 IS the serving answer.** DMXAPI's `/models` (no `/v1`) answers 200 with the relay panel's **HTML**, not a catalog.

### §1.5 The retrospective 429 (Envoy) — P-42…P-48

"Token usage is charged **after** the response completes" — the request that crosses the limit **succeeds**; the **next** is refused. The log must attribute the 429 to the last admitted request, "a maintainer reading the log will chase the wrong request". An admitted stream is never cut off. `controller.quotaRateLimitFailureModeDeny: false` means **"a 429-free deployment may be unenforced, not unconstrained"**. A `perModelQuotas` entry whose `modelName` doesn't match the route's override is **silently not applied**. QuotaPolicy (denied when **all** buckets exhausted) and usage-based limiting (denied when **any** exceeded) produce the same 429 meaning two opposite things. `shadowMode` performs every check and enforces nothing.

### §1.6 429+Retry-After honoured vs ignored — P-49…P-67

LocalAI answers 429 **with** Retry-After instead of queueing, while its chats layer absorbs a cold load up to 15 min — two patience profiles on one server. TGI refuses at 128 concurrent with **no Retry-After**, and a well-formed and a malformed request are indistinguishable from the status. text-generation-webui has **no rate limit of any kind**. Ollama queues on memory (`OLLAMA_MAX_QUEUE` default 512 → 503 above it). vLLM's numeric limits are **not documented**. DigitalOcean: Retry-After overrides the projection, with 250-500 ms jitter. OpenAI SDKs cap the wait (Java/Ruby retry after 8 s even when `Retry-After: 56`). Anthropic sends retry-after on most 429s but **never on the spend cap**. Featherless omits both hints "when there is no reliable wait estimate". **Wafer already retries internally before sending the first byte, so a 429 means those retries didn't succeed.**

### §1.7 429-before-auth (Qianfan) — P-68…P-69

`GET /models` answers **429 before auth**, observed live unauthenticated. `rate_limit_before_auth: true` means a keyless 429 is **not evidence about the key**. The gateway envelope has **no `error` object and no `type`** — a second envelope the classifier must read.

### §1.8 LiteLLM's fallback exhaustion — P-70…P-77

"the gateway re-raises the original exception. The status code you receive are those of the **first** model group's failure, not the last fallback's." A group whose primary fails 500 and whose fallback fails 503 returns **500**. The `x-litellm-*` headers exist **only on success**, so a failed chain must be reconstructed from `error.message`. Per-model limits are failover-able by default; a key/customer limit "refuses the fallback too". Redis-less multi-worker: "each worker counts on its own".

### §1.9 A provider that answers 200 on every route — P-78…P-79

**GitHub Models** — retired 30 July 2026, but the host answers a plain-text `OK` **on every route including `POST /chat/completions`, with or without a credential**. `liveness_is_health_answer: true`; `carries_completion` fails on plain text; the pair is benched and rotation continues. **Hyperbolic** — every inference request returns `404 code 40401` unconditionally while `GET /` answers 200.

### §1.10 Credential shape and header placement — P-80…P-91

The operator's live `AGENTROUTER` family: the WAF refuses a bearer token, `/v1/models` only answers to the Claude Code wire-image headers. A client's own `Authorization` is **replaced**, never leaked upstream. `?key=` is accepted **on the Gemini surface alone**. AimLAPI: "**never put a credential in the URL**". Auth precedes routing (Ark, Zhipu, Qianfan). Dual-header families (TokenHarbor, ZenMux, CoArena, OpenCodeZen, OpenRouter). Token-credential families that must not be presented as key-rotatable (Bedrock SigV4, VertexAI OAuth, WatsonX IAM, Hunyuan TC3). **Hunyuan's `AuthFailure.SignatureExpire` allows five minutes of clock skew** — a drifting clock produces auth failures that look like credential failures.

### §1.11 The nested model id — P-92…P-100

NVIDIA's two-slash `nvidia/moonshotai/kimi-k3.1-pro`; OpenRouter's `<author>/<slug>` with `:free` suffixes; TokenRouter publishing **both** free spellings in one catalog; ZenMux's `model_slug:provider_slug` pinning; CloudflareWorkers' three-segment `@cf/<author>/<model>`; Opper's tier endpoints as first-class ids; VercelAIGateway's `-fast` suffix variants and `vmc/` virtual models.

### §1.12 Transport failure and dead hosts — P-101…P-106

LAMBDA has **no DNS record**; ANYSCALE's Endpoints service is sunset; YI01 answers **410 `model_service_closed`** on `/v1/models` while chat answers 400; GITEEAI's old base 302-redirects to the **website** (a liveness probe following it gets a 200 from a website).

### §1.13 Billing timing and cost models — P-107…P-119

KILOCODE charges **before** the response; Envoy charges **after**. ZenMux bills a **cancelled stream**, and its billing data must be queried **3-5 minutes later**. NANOGPT: "a missing record does not mean zero cost". IONOS's `499` bills the generated tokens while `502` does not. TOKENROUTER has **seven** billing units; WAFER has **three** rate components at micro-cent precision. BEDROCK: "a quota-shaped 429 does not mean money was spent". **HUNYUAN has ten distinct billing-state codes**, each naming its own console destination — "a router that treats all of them as auth failure will send the operator to the wrong console page".

### §1.14 Not established — the rows that must ship as holes — P-120…P-125

OVH's 529; CHUTES' Retry-After; GEMINI's REST Retry-After; charge timing for ~80 of the 100 families (**rule 38 forbids inferring it**); VERTEXAI's base URL. And `provider-probes.json` is a probe-**caveat** list of three families, **not** a base-URL→dead map — it omits ANYSCALE and LAMBDA entirely, so the dead-provider registry must be derived from the four READMEs that state it in prose.
---

## Group 2 — client-side conditions (78 scenarios)

The verdict vocabulary is `HEAL` / `EAT` / `FATAL` / `DESTROY`. The tool's own rule: **merge never replace, back up before write, refuse a malformed section, never consume the only copy of the evidence, set the disable flag instead of deleting, secrets by env-var reference, default to the user-global file.**

### §2.1 `HEAL` — the client repairs itself; the tool must not interfere (C-01…C-20)

claude-code copies an unparseable file to `~/.claude/backups/.claude.json.corrupted.<timestamp>` and those **accumulate with no documented pruning**. Chatbox walks backups **newest-first** and copies the first valid one over the broken file, but its `migrateSettings` ends in a strict Zod parse that **throws** — the case it cannot self-heal. Cline writes via temp+rename with `wx` at `0o600`, so "readers never observe a half-written JSON file", and migrates legacy files **never overwriting**. Qwen-code preserves to `<path>.corrupted` (original bytes, same mode) and rewrites the live file to `{}`. Zed's `settings_backup.json` is **one generation** and must never be read as current. avantenvim renames a corrupt state file to `.bad` and **keeps it** — "the model to copy". Warp's `/tui-migrate-setup` copies settings and MCP definitions but **never credentials or OAuth state**.

### §2.2 `EAT` — the client swallows the fault (C-21…C-42)

**Copilot-cli puts its problems only in `/settings` → Problems → Maintenance or `/config problems`** — nothing on stderr, so the tool is the client's only visible alarm. It also **auto-removes** stale `permissions-config.json` entries, lossy by design, and the tool must not imitate it. **Open-WebUI's `AUDIT_LOG_LEVEL` typo silently disables audit logging** — falls back to `AuditLevel.NONE` with no operator-visible error. AnythingLLM's `ANYTHINGLLM_MAX_RETRIES` typo silently becomes **0, disabling SDK retries**. Gemini-cli collects invalid settings as startup warnings, not a crash. Droid **skips an invalid local permission rule at runtime** — "a broken local rule silently disappears". Codeium's server disconnect returns an **empty list** and degrades silently. Cherry-Studio's `DATA_INCONSISTENT` (409) is **not retryable** — "requires investigation or data repair".

### §2.3 `FATAL` — the client refuses to start (C-43…C-55)

Codex-cli exits 1 on a config-load failure, and **a typo'd `CODEX_HOME` is a hard startup failure, not a silent fallback** — with no backup, so any rewrite would be from nothing. Continue **throws** `Failed to parse config:` and aborts that source with no fallback to defaults; its migration marker is written **before** the callback, so a failed migration **never reruns**. Crush exits 1 on invalid JSON — "nothing else is loaded" — and **silently drops unknown fields**. Roo-code throws out of `loadSettings` on anything but ENOENT. Codecompanion **aborts early if the config contains `constants`**. **OpenHands errors at startup below `MIN_CONTEXT_WINDOW_TOKENS = 16384`** — "a wrong guess there is a startup failure, not a truncation". Aider's one bad model-settings entry kills the process.

### §2.4 `DESTROY` — the client's own recovery erases the evidence (C-56…C-64)

**Goose's `load_write_config` returns an empty mapping when the file is missing or unparseable, so a read-modify-write proceeds from empty and a corrupt user config is silently overwritten rather than repaired.** The tool **snapshots and stops**; it never follows that path. **Void's `_readState` catch sets `readS = defaultState()`** — a decrypt or JSON failure silently resets all provider settings with no message, and provider keys can vanish with no user-visible error. **Msty's restore "replaces everything"** — "the restore is the destructive act, not the repair". Kilo-code's `$schema` auto-injection **rewrites the file** on first load with failures swallowed, so a read-only config dir must not be assumed.

### §2.5 The session DB (C-65…C-78)

Crush's `crush.db` is single-connection serialised behind a file lock, and its **file-level** corruption recovery is **code-complete and doc-empty** — `mediafix.rs` repairs *content* (base64 media blobs, C0 control bytes) via compare-and-swap "so a live session is never reverted", with no integrity check. Copilot-cli restores Option-2 approvals on resume but **not** directory or safety-review approvals. Claude-code's `cleanupPeriodDays` deletes by policy, and **a resumed session silently loses its launch flags** — `--mcp-config`, `--plugin-dir`, `--add-dir`, `--settings`, `--fallback-model`, `--tools` are not restored.

---

## Group 3 — concurrency and lifetime (27 scenarios, L-01…L-27)

Two clients streaming with one stalled; `max_connections` (512) reached — the 503 is written on the accept loop's own thread with no write timeout (K4), and the in-flight check is a load-then-act race so a burst can exceed the cap; a panic in a later request on one connection stays inside the boundary (the cost: that client gets **no answer at all**, "the one thing a client cannot distinguish from a hung bridge"); pipelined requests both answer; a client pausing 600 ms mid-request is still answered; a daemon restart while the sync holds the cycle lock binds **before** the lock and waits up to 5 min; a `systemctl restart` landing mid-sweep over a multi-gigabyte `crush.db` — the unit carries **no `TimeoutStopSec`** and this host caps stops at **8 s**.

The bench matrix: a model's limit leaves that account serving every other model and every other account serving that one; 16 concurrent requests against 16 accounts assert `usages == [1; 16]`; a request that fails after selection **releases its claim**; two clients spelling one model differently share one bench.

**L-25 is the MCP lifetime test X-001's decision hinges on:** start the instance, kill the creator, spawn a second `bridge mcp`, assert the second answers a frame.

---

## Group 4 — write-path conditions (30 scenarios, W-01…W-30)

Absent file created; operator's own keys **and comments** preserved (JSONC); unparseable file **refused and untouched**; a non-object registration section **refused by name**; already-present answered `already-present`; a `.bak` beside every write; the three unverified clients reporting **status, not a writer**.

The same-name conflicts that defeat a naive merge: **kiro** (same-name entries override completely; a lower-scope `disabled:true` suppresses a higher-scope name), **copilot-cli** (managed **replaces** the user entry), **claude-code** (four ordered lists take the whole value from the highest file), **zed** (lists replace), **droid** (org-locked names: add, never edit), **continue** (arrays merge by identity — duplicate titles collapse), **wave** (part-dir files merged descending by name; `null` deletes), **kilo** (`null` propagates to every layered file), **crush** (crushrc wins over crush.json; the project `.crushrc` outranks everything), **goose** (env beats file on exact uppercase key), **librechat** (admin tombstones hide per principal).

Strict-JSON clients that must never receive a comment: claude-code, cline, roo, cursor, windsurf, copilot-cli, amazon-q, junie, kiro, chatbox, wave, tabnine.

Credential placement: codex refuses an inline `bearer_token` (the env-var reference instead); **zed's `settings.json` must never contain a key** — the system keychain holds it; codex's `PROJECT_LOCAL_CONFIG_DENYLIST` refuses provider keys from project config, because "project-local config comes from repository contents, so it should not get to choose where a user's credentials are sent".

---

## Group 5 — resource and platform conditions (18 scenarios, R-01…R-18)

A `crush.db` over `max_db_bytes` (256 MiB) is skipped untouched — and **four files on this host are 306 MB / 1.0 GB / 2.1 GB / 959 MB, all above the cap, so the sweep skips them today**. A mid-sweep stop over a multi-gigabyte DB exceeds the 8 s systemd cap.

**The daemon's own soft memory ceiling is a no-op**: `omega-runtime/src/limits.rs` is **not compiled** (`lib.rs` never declares `mod limits;`), and the compiled `apply_memory_limit` **parses the limit and throws it away** — `main.rs:47` does `let _ = apply_memory_limit(...)`.

The three install platforms: Linux (systemd, full hardening), macOS (launchd, **no failure hook** — "launchd has no failure hook" — and no hardening primitive), Windows (**LocalSystem when no account is set**, the recovery task runs as SYSTEM with no environment so it **reverts nothing**, `--user` silently ignored, uninstall leaves the sync job loaded, reinstall non-idempotent).

PATH-RELOCATED's sharp cases: openhands anchors a relative `OH_PERSISTENCE_DIR` to the **import-time CWD**; goose's `GOOSE_PATH_ROOT` must be absolute and it **does not read `XDG_CONFIG_HOME`**; librechat **fetches** a `CONFIG_PATH` matching `^https?://`; kiro ignores a relative path, filesystem root, home or an ancestor.

---

## Group 6 — operator-action conditions (42 scenarios, O-01…O-42)

The research counts **45 O-rows** in `WRITABLE-SURFACE.md`. For every one, the **exact action and destination** is what the tool must report; a bare failure is a defect.

**Subscription exhausted** — Kimi Coding's "the failure mode becomes spend rather than 429. A bench on such an account sees no rate wall at all"; MiniMaxIntL's three M-Plan codes with three different destinations; Anthropic's monthly spend cap pausing until the first of next month; OpenAI's "retrying billing, spend, or quota errors won't restore API access"; DASHSCOPE's tier boundary on a fixed calendar; ZenMux's subscription vs PAYG key prefixes.

**GUI-only marketplace install** — Void ("a plain-text writer will not work"), JetBrains AI (the MCP dialog, plus "Import from Claude"), Msty (Toolbox → Tools → Add New Tool), Trae's global channel (Raw Config JSON), Cursor BYOK (chat models only).

**Encrypted or database-backed** — Jan's `provider_secrets.enc`; Kiro's `~/.kiro/secrets.json` which "is readable only by you and **is not encrypted**"; Zed's system keychain; Cherry-Studio's SQLite rows where **a delete cascades to models and a written row starts disabled**; AnythingLLM and Open-WebUI's UI-plus-DB provider stores.

**Env-only** — OpenHands (`LLM_BASE_URL`/`LLM_API_KEY`, strict `extra="forbid"`), Qwen Code, Gemini CLI (no base-URL channel at all), Aider (YAML carries only two key names), avante/codecompanion (a Lua table no writer may rewrite), llm-vscode, Wave.

**Account-side** — Windsurf, Copilot Chat, Amp, Codeium, ChatGPT Desktop ("the account is the configuration"), Tabnine's admin console.

**CLI-only** — Warp's `--set-provider-api-key`, Copilot CLI's `providers.json`, Junie's `$JUNIE_HOME/models/*.json`, and the `mcp add` verbs for Tabnine/Jan/Amazon Q.
