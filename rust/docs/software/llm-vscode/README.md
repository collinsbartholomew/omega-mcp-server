# llm-vscode

**Slot in the inventory:** `llm-vscode` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | **No config file of its own.** Every setting is a VS Code configuration property under the `llm.*` namespace, read with `vscode.workspace.getConfiguration("llm")` — so the file that holds this client's configuration is the **host editor's** `settings.json` (Global/user scope for the `llm.configTemplate` write target), not any file llm-vscode owns. Cited: `behaviours.md` → *Config resolution and precedence* → the rows **"Configuration surface"** and **"Template write target"**. The credential is not in that file at all: the `Llm: Login` token lives in VS Code's secret storage (`ctx.secrets`, key `apiToken`), or may be inherited from `~/.cache/huggingface/token` (`behaviours.md` → *Credential handling and rate limits* → the rows **"Token storage"** and **"Token sources"**). |
| Config path (macOS) | **No config file of its own** — the same `llm.*` namespace in the host editor's settings, with editor precedence (workspace settings override user settings by VS Code's own rules). Cited: `behaviours.md` → *Config resolution and precedence* → **"Configuration surface"**. The host file's own path is the editor's convention, not this client's documentation, so no path is asserted. |
| Config path (Windows) | **No config file of its own** — same (`behaviours.md` → *Config resolution and precedence* → **"Configuration surface"**; **"Template write target"** for the Global scope write). |
| Config format | **JSON — the host editor's `settings.json`**, in the `llm.*` namespace. llm-vscode contributes no file of its own; the tokens are typed VS Code properties with defaults, so "no config-file parse errors exist" and a bad `llm.tokenizer` path/repo surfaces as `invalid tokenizer path` / `invalid repository id` at request time. Cited: `behaviours.md` → *Config resolution and precedence* → the row **"Malformed/missing config"**; *Request behaviour, timing, streaming* → the row **"LSP transport"** (the bundled `llm-ls` binary path and port are config too). |
| Schema documentation | — per this folder's old text, **this was wrong**: the repository is `github.com/huggingface/llm-vscode` (Apache-2.0) plus `github.com/huggingface/llm-ls`, and `package.json` `contributes.configuration.properties` publishes the full settings list. Cited: `behaviours.md` → *Config resolution and precedence* → **"Configuration surface"** ("the full list is in `package.json` `contributes.configuration.properties`"). |
| Has a providers/model-list section | **Partial — no section, but a full provider configuration through three settings.** `llm.backend = "openai"` + `llm.url` + `llm.modelId` express any OpenAI-compatible base URL and model id (documented as "any OpenAI compatible API (e.g. llama-cpp-python)"), with `llm.requestBody` merged verbatim into the POST body for provider-native parameters and `llm.contextWindow` + `llm.tokenizer` for sizing. There is **no provider list and no enabled flag** — one provider at a time — and the bearer token is never in the file. Cited: `behaviours.md` → *The operator's "every provider" test — what llm-vscode DOES accept* → channel 1 "Backend + URL + model (the primary channel)" and the closing *"**Gap:**"* line ("none for OpenAI-compatible providers"); *Config resolution and precedence* → the rows **"Backend selection"** and **"Custom endpoint"**. |
| Source repository | github.com/huggingface/llm-vscode (+ github.com/huggingface/llm-ls) |
| License | Apache-2.0 |

## What is verified, and what is not

- **No config file of its own — the client is configured through the host editor's
  settings.** All settings are `llm.*` properties in VS Code's `settings.json`
  (`behaviours.md` → *Config resolution and precedence* → **"Configuration surface"**),
  the `llm.configTemplate` write target is the Global (user) settings
  (**"Template write target"**), and the credential never enters that file — it lives in
  VS Code secret storage under key `apiToken`, or is inherited from
  `~/.cache/huggingface/token` (**"Token storage"**, **"Token sources"**).
- **The host editor's own settings file IS now established (2026-12-17).** VS Code's
  documentation, `docs/configure/settings.md` → *Settings JSON file* → *User
  settings.json location*, states it verbatim:
  - **Windows** `%APPDATA%\Code\User\settings.json`
  - **macOS** `$HOME/Library/Application\ Support/Code/User/settings.json`
  - **Linux** `$HOME/.config/Code/User/settings.json`

  The workspace file is project-relative at `.vscode/settings.json` under the opened
  folder, and VS Code also writes a **per-profile** user settings file at
  `%APPDATA%\Code\User\profiles\<profile ID>\settings.json` (macOS
  `$HOME/Library/Application Support/Code/User/profiles/<profile ID>/settings.json`,
  Linux `$HOME/.config/Code/User/profiles/<profile ID>/settings.json`) — created only
  when a setting is modified for that profile. So for a non-default profile the `llm.*`
  keys live in the profile's file, not the default one, and `getConfiguration("llm")`
  resolves through VS Code's own precedence: default ← user ← profile ← workspace ←
  folder. Source: `microsoft/vscode-docs` `docs/configure/settings.md`; the extension
  side is `huggingface/llm-vscode` `src/extension.ts`
  (`vscode.workspace.getConfiguration("llm")`, and
  `config.update(key, val, vscode.ConfigurationTarget.Global)` in
  `handleConfigTemplateChange`) and `package.json`
  (`contributes.configuration.properties` — every key is `llm.*`).
- **The old "repo not found" reason was wrong and is corrected:** the repositories are
  `github.com/huggingface/llm-vscode` (Apache-2.0) and `github.com/huggingface/llm-ls`,
  and every row in this folder's `behaviours.md` cites them
  (`behaviours.md` → *Config resolution and precedence* → **"Configuration surface"**;
  the closing note to *The operator's "every provider" test*).
- **What is genuinely not established**, so the question is on record: concurrency
  limits (one request per keystroke-pause, no parallel cap), session/state handling
  beyond the LSP document map and the secret store, and MCP — which is a documented
  **absence** ("no MCP surface exists in either repository"), per
  `behaviours.md` → *Not established*.
- See `rust/configs/software.40.md` for this row's state.

## Config structure sources

The exact repository files that define this client's config structure and format
are listed in `rust/configs/software.40-sources.md`. Those are the files to
vendor as fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original
platform documents belongs here (NEXT-BIG-THING.md parts 8-10).
