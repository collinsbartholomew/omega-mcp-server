# CONFIG-CONSUMERS.md — the reader side of all 42 clients

**Status:** research only. No source file edited, no cargo run, no build, no network.
**Date:** 2026-12-16 · **Model:** stepfun-ai/step-5-preview.

**The operator's instruction, verbatim:** "dont forget what i said about getting all the source file that influence and utilize the configs of each supported software and use them for test integration and implement every possible production use case scenario"

**What this document is.** `WRITABLE-SURFACE.md` maps the *writer* side: 195 rows the tool may write. This maps the **consumer** side — for every one of the 42 clients, the source that *reads* a written value and *acts* on it. **A config key with no consumer is a knob that lies**, and that is the defect class this project has already produced twice (`settings.mcp.models` scoped and never read; `bridge.models` validated into a field nothing consults). The test-integration target is therefore **the reader, not the writer.**

---

## The two findings that matter most

**These are files the tool writes and no reader ever opens.** They are the cheapest defects to fix and the most expensive to discover in the field.

| # | Client | The path implied by our docs | Where the reader actually is |
|---|---|---|---|
| 1 | **roo-code** | `~/.roo/mcp_settings.json` | **No reader exists at that path.** `McpHub.getMcpSettingsFilePath()` resolves to `<VS Code globalStorage>/settings/mcp_settings.json`, relocatable by the `roo-cline.customStoragePath` setting. `~/.roo/` holds only the CLI's `cli-settings.json`. |
| 2 | **cline** | `~/.cline/cline_mcp_settings.json` | The real path is `CLINE_MCP_SETTINGS_PATH` else `<CLINE_DATA_DIR>/settings/cline_mcp_settings.json`, and `CLINE_DATA_DIR` defaults to `~/.cline/data`. **Two directory levels below the documented path.** |

Both were read directly from the vendored checkouts this session, not inferred.

---

## Which clients have a source checkout

**7 of 42** have real source on disk and were read directly: **crush** (Go, `.oss-src/crush`, 1,286 files), **codex-cli** (Rust, `.oss-src/codex`, 2,690 `.rs` files), **claude-code** (TS mods only — the bundled `cli.js` is absent), **cline**, **continue**, **roo-code**, **kilo-code** (all TS, full repos).

**1** has a shipped binary but no extractable source: **copilot-cli** (a 249 MB ELF; the JS payload was not unpacked under the memory guard).

**34** have no source on this disk. Their claims are doc-cited and tagged as such.

**Confirmed: the second tree the fixture READMEs cite — `/home/omega/@OMEGA/repos-src/` (chatbox, cherry-studio, gemini-cli, openhands, open-webui, anythingllm, qwen-code, void) — does not exist.** Ten clients' consumer rows are doc-cited, not file-verified.

---

## The defect ledger — keys parsed with no consumer (20 rows)

Beyond the two dead paths above:

| Client | The key | What the reader actually does |
|---|---|---|
| **crush** | `options.request_timeout` | The jsonschema tag says `default=60`; the Go constant is `120`. **A schema that misstates the runtime default by 2×.** |
| **claude-code** | `modelSettings` element shape | Named in the precedence rules but the element shape is not established in any source on disk. |
| **zed** | `capabilities.*` subfields; `theme` | `OpenAiCompatibleModelCapabilities` is named, its fields are not in the excerpt; per-key `Option` + `unwrap_or_default` drops unknowns silently. |
| **gemini-cli / qwen-code** | any context-window key | **The client has no such key.** A guessed window is a dropped field. |
| **codex-cli** | `model_catalog_url` → `/v1/models` | "must serve the Codex-native catalog format, NOT the public `/v1/models` API" — parse succeeds, semantics wrong. |
| **codex-cli** | unknown keys without `--strict-config` | `serde_ignored` runs **only** under strict mode, so a typo is silent by default — "the opposite of the flag's name". |
| **cline** | `requestTimeoutMs` | Persisted, but consumed **for the Ollama provider only**. "Not yet a universal knob." |
| **roo-code** | `roo-cline.apiRequestTimeout` | Consumed by the OpenAI-compatible base, but **router subclasses construct their client without a timeout kwarg** — router requests inherit the SDK default. |
| **qwen-code** | `model.maxWallTimeSeconds` / `maxToolCalls` | "`qwen serve` / ACP sessions do **not** consult" them — they apply only to single-shot `qwen -p`. Parsed on one surface, ignored on another. |
| **kilo-code** | `mcp.timeout` | Schema comment says 5000 ms; the behaviours row records 30 000 ms. **Two live defaults.** |
| **wave** | `ai:*: true` | `MergeAiSettings` **replaces** the whole inherited AI block rather than merging — a part file setting `ai:*` wipes `ai:baseurl`, `ai:apitoken`. |
| **chatbox** | `providerOptions` (flat legacy) | "cleared on writes"; the live form is `providerOptionsByModel`. Write-only. |
| **copilot-cli** | `permissions-config.json` stale entries | **Auto-removed by later writes** — the client deletes what a writer preserved. |
| **tabnine** | project vs home `mcp_servers.json` | "The documentation does not specify precedence." **Genuinely unknown**, not "no precedence". |
| **openhands** | `LLM_*` fields that fail to cast | `load_from_env` **drops** the field silently, while `extra="forbid"` makes an *unknown* field an error. **Two opposite failure modes for the same class of mistake.** |
| **windsurf** | `mcp_config.json` schema | The path is documented; the schema page is no longer served. |

---

## The four clients that DESTROY the evidence

`SOFTWARE-BEHAVIOUR-MATRIX.md` §0.3 requires the tool never imitate these:

- **goose** — `load_write_config` returns an **empty mapping** when the file is missing or unparseable, so a read-modify-write proceeds from empty and **silently overwrites**.
- **chatbox** — `clearInvalidConfig: true` clears the file, then repopulates from the newest valid backup.
- **qwen-code** — a workspace-scope parse failure preserves to `<path>.corrupted` and **rewrites the live file to `{}`**.
- **cline** — `readFromDisk()` catches the parse error and returns `{}`; "a malformed config reads as **empty**, never throws."

---

## The three-way split

### A. Provable with only this repo

1. **Shape conformance against the client's own schema.** For the 7 checkout clients the writer's output can be fed through the client's *actual* decoder: `jsons.Merge` + `json.Unmarshal` (crush), `ConfigRecover.recover` (kilo), `McpSettingsSchema.safeParse` (cline, roo-code), the three `continue` MCP shapes, `SettingsSchema.parse` + the 9-step migration chain (chatbox), the DB CHECK constraints (cherry-studio), `configSchema.strict()` (librechat).
2. **Precedence and merge rules** for all 16 layered clients.
3. **Failure taxonomy** — which file kills the run, which drops a layer, which rewrites to `{}`, which is quarantined.
4. **Strict-mode rejection** — `--strict-config` (codex), `extra="forbid"` (openhands), `configSchema.strict()` (librechat), zod refinements (cline, roo-code).
5. **Vendored-fixture regression** — the 19 fixtures under `rust/configs/fixtures/`, already wired to `client_config_fixtures.rs`.
6. **The two dead-path assertions above** — the cheapest and most valuable tests in this document.

### B. Needs the client installed

Every MCP server spawn; every provider dial and key-resolution order (the keychain paths in gemini-cli and zed, `apiKeyHelper` in claude-code and droid, crush's 5 s key test); every hot-reload watcher; every debounce window (cline and roo-code 500 ms, jan's 500 ms whole-file rewrite); managed/MDM layers.

### C. Never provable here — named, not implied

1. **Encrypted or keychain-held credentials** — void's blob, zed's keychain, gemini-cli's `HybridTokenStorage`, crush's keyring, warp's secure storage, droid's keyring OAuth, jan's `mcp_oauth.json`, tabnine's server-side keys, amp's "stored encrypted and never returned by this API".
2. **Account-side / subscription state** — chatgpt-desktop ("the account is the configuration"), windsurf, cursor, copilot-chat, kiro's fixed catalogue, tabnine's monthly cap, trae's entitlement tiers, msty's licence.
3. **Server-decided policy** — droid's model policy and 15 s org fetch, librechat's admin overlays and tombstones, copilot-cli's hourly managed re-fetch.
4. **The second source tree** — 10 clients' rows are doc-cited, not file-verified.
5. **The closed binary** — copilot-cli's 7-layer merge cannot be read from a 249 MB ELF under this host's memory guard.
6. **Product gaps no test can close** — gemini-cli and qwen-code have no base-URL channel; amazon-q has no key field; kiro has "no `base_url`, no provider API key, and no custom-model entry anywhere"; aider, codeium, llm-vscode, wave and chatgpt-desktop have no MCP surface; pearai's path is unverified. **These are named absences, and the correct behaviour is a status answer with its citation — not a write into a shape nobody reads.**

---

## What test integration should do with this

1. **Target the reader, not the writer.** The first test for every client is "feed the writer's output through the client's own decoder."
2. **Add the two dead-path assertions first.** A config file written where no reader opens it.
3. **Refuse the four evidence-destroying fallbacks** — snapshot and stop.
4. **For the 12 account-gated and 5 GUI-held clients, ship the operator action with its citation** — the dialog name, the JSON to paste, the CLI command.
5. **Name the unprovable column in the test file itself**, so a green suite is never mistaken for coverage of an encrypted blob, a GUI-held store, or an account-side API.