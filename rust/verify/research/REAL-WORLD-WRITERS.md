# Real-world writers audit — what the config writers write vs what clients read

**Scope:** the eight `write_*` functions in `clients.rs` and the `ClientTarget` path/env/format data.
**Authority:** `rust/docs/software/<client>/` plus the vendored Zed schema-of-record in `rust/configs/fixtures/zed/`.

Every target ships `enabled: true, only_if_installed: false`, and `mcp_enabled` defaults to true — so every defect below is reachable on a default install.

---

## 1. Zed — the writer puts an API key in `settings.json`; Zed has no such field, forbids keys there, and authenticates from a derived env var

**Symbols:** `write_zed`, `write_zed_settings`, `write_zed_bridge`, `ZedProvider.api_key`.

**Writes:** every Zed provider is serialised into `language_models.openai_compatible.<id>` as `{ api_url, api_key, custom_headers, available_models[] }`. On the default bridge rotation `api_key` is `cfg.bridge_token` — the live bridge secret.

**Zed reads:** `rust/docs/software/zed/behaviours.md` — *"A written `settings.json` must never contain a key"*; keys saved through Zed live in the system keychain. The OpenAI-compatible key is **derived from the environment**: `<PROVIDER_ID uppercased>_API_KEY` (provider `omega` ⇒ `OMEGA_API_KEY`). The schema of record (`configs/fixtures/zed/schema.settings.rs`) confirms `OpenAiCompatibleSettings { api_url, available_models, custom_headers }` — **there is no `api_key` field**.

**Defect.** The writer emits a credential into a file Zed (a) never reads a key from and (b) is documented never to carry one, and never sets the `<PROVIDER_ID>_API_KEY` env var Zed actually uses. Net effect: the bridge token leaks in plaintext into `settings.json`, **and the provider still cannot authenticate**.

**Severity: High** — secret disclosure plus a provider that silently cannot authenticate, on the default bridge rotation.

---

## 2. Claude Code — the omega MCP server is registered under `mcpServers` in `settings.json`; Claude Code reads user MCP from `~/.claude.json`

**Symbols:** `write_claude`; `ClaudeTarget.mcp` (defaults `true`).

**Writes:** `mcpServers.omega = { command, args:["bridge","mcp"] }` into `~/.claude/settings.json`.

**Claude Code reads:** `rust/docs/software/claude-code/behaviours.md` — user- and local-scope MCP servers live in **`~/.claude.json`**; project scope in **`.mcp.json`**. `settings.json` carries settings (env, permissions, hooks, model), not MCP servers. The tool's own SEED note in `defaults.rs` says *"User-scope MCP lives in ~/.claude.json"*.

**Defect.** The `mcpServers` block is written to a file Claude Code does not read MCP from, so the omega MCP registration is **silently ignored** — dead on arrival, and enabled by default. `ClaudeTarget.mcp`'s own doc comment contradicts the client's documented storage.

**Severity: High** — a headline integration that does nothing, on by default.

---

## 3. Claude Code — `ANTHROPIC_BASE_URL` is rewritten unconditionally and `ANTHROPIC_AUTH_TOKEN` is stripped, breaking an install that already works

**Symbols:** `write_claude`, `CLAUDE_MANAGED_ENV_KEYS`.

**Writes:** removes `ANTHROPIC_BASE_URL` and `ANTHROPIC_AUTH_TOKEN` from the user's `env` block, then **always** re-inserts `ANTHROPIC_BASE_URL = <bridge base url>`, and re-inserts the token **only if `cfg.bridge_token` is non-empty**.

**Defect.** The redirect happens whenever the writer is enabled, with no guard that the bridge can serve. When `bridge_token` is empty the writer still points Claude Code at the bridge but removes the auth token and does not replace it — leaving Claude Code aimed at a credential-less endpoint. A previously working Claude Code (OAuth login, or its own gateway) is broken rather than left alone.

**Severity: High** — unconditional rewrite that breaks a working install.

---

## 4. Zed — model capability fields do not match Zed's schema; vision / thinking / reasoning metadata is silently dropped

**Symbols:** `ZedModel`; `write_zed_settings`, `write_zed_bridge`.

**Writes:** `{ name, display_name, max_tokens, max_input_tokens, max_output_tokens, context_window, supports_images, supports_thinking }`.

**Zed reads:** the schema of record carries `name`, `display_name`, `max_tokens`, `reasoning_effort`, `capabilities`.

**Defect.** `max_input_tokens`, `max_output_tokens`, `context_window`, `supports_images`, `supports_thinking` are not fields Zed deserialises and are discarded; the fields Zed actually uses — `reasoning_effort` and `capabilities` (where image/thinking/reasoning support belongs) — are never written. Every model is registered without its capabilities.

**Severity: Medium** — capability metadata silently lost.

---

## 5. Antigravity — an unparseable `mcp_config.json` is silently replaced with a document holding only the omega server

**Symbols:** `write_antigravity`. No `rust/docs/software/antigravity/` folder exists.

**Defect.** `write_antigravity` reads the existing file inside an `if let Ok(...)` chain. If the file exists but does not parse, `doc` stays **empty** and execution falls through to `backup_and_write` with a document containing only `mcpServers.omega` — destroying every other MCP server and key in the file.

The siblings `write_deep_ai_code_models` / `write_deep_ai_code_auth` carry an explicit comment that this exact pattern "destroy[s] every other top-level key" and were changed to `return Err`. Antigravity was not given the same guard.

**Severity: Medium** — data loss; requires an already-unparseable file.

---

## 6. Hermes — an unparseable `config.yaml` is silently replaced with a document holding only `providers`

**Symbols:** `write_hermes`, `write_hermes_bridge`. No `rust/docs/software/hermes/` folder.

**Defect.** Same silent-overwrite-on-unparseable-input pattern as antigravity; unlike the zed/goose/deepai/claude/codex/crush writers it does not refuse.

**Severity: Medium** — data loss, narrow trigger.

---

## 7. Goose — the writer honours `GOOSE_CONFIG_ROOT`; goose relocates on `GOOSE_PATH_ROOT`

**Symbols:** `goose_providers_dir` (default of `GooseTarget.dir`).

**Writes:** `<GOOSE_CONFIG_ROOT>/custom_providers` when set.

**Goose reads:** `rust/docs/software/goose/behaviours.md` — the relocation variable is **`GOOSE_PATH_ROOT`**: *"when set, the whole config/data/state/plugins tree moves under it."* `GOOSE_CONFIG_ROOT` is not a goose variable at all.

**Defect.** An operator who relocates goose the way goose documents is ignored by the writer; the written providers/`config.yaml` are never read. Conversely, setting the invented `GOOSE_CONFIG_ROOT` moves the writer's output but has no effect on goose.

**Severity: Medium** — silent wrong-location, only for a relocated goose.

---

## 8. Crush — `CRUSH_GLOBAL_CONFIG` is treated as a file path; Crush treats it as a directory

**Symbols:** `crush_rc_path` (default of `CrushTarget.path`).

**Writes:** returns the value of `CRUSH_GLOBAL_CONFIG` **verbatim as the crushrc file path**.

**Crush reads:** `rust/docs/software/crush/behaviours.md` — `CRUSH_GLOBAL_CONFIG` "sets the *directory*; the JSON sibling name is still `crush.json`", and a `crushrc` is looked for *next to* every JSON config path.

**Defect.** The writer writes its shell block to `<dir>` itself (treating the directory as the file), while Crush reads `<dir>/crushrc`. The generated config is never read.

**Severity: Medium** — silent wrong-location, only when the override is set.

---

## Coverage notes (not defects)

- **codex-cli** — checked against its docs folder. The emitted keys are real; auth-mode exclusivity is respected; it writes the **user** `config.toml`; it refuses on a read failure. No defect. *(Runtime caveat: it sets `env_key = OMEGA_BRIDGE_AUTH_TOKEN` but no code in the write path exports that variable, unlike goose's `ensure_bridge_credential_export`.)*
- **gemini-cli** — has a docs folder and a `software::SEEDS` row but **no `write_*` writer**; it is not in `WRITER_SLUGS`.
- **deepai-code** — the merge helpers were already fixed to refuse on an unparseable file.
- `write_inventory` / `write_inventory_for` (the descriptor-driven, 42-client path) is a separate mechanism from the eight `ClientTarget` writers and was not part of this comparison.
