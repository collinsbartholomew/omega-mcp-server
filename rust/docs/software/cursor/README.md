# Cursor

**Slot in the inventory:** `Cursor` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.cursor/` — the documented global home-folder surface: `~/.cursor/mcp.json`, `~/.cursor/hooks.json`, `~/.cursor/skills/`, `~/.cursor/agents/`, `~/.cursor/commands/`, `~/.cursor/plugins/local/` (the last "if local plugin imports are allowed"). Project scope: `.cursor/mcp.json`, `.cursor/rules/*.mdc`. The legacy CLI (`cursor-agent`) reads the same files except `~/.cursor/agents/`; **hosted Cloud Agents read none of them**, and a self-hosted worker reads them on the worker machine. Cited: `behaviours.md` → *Config resolution and precedence* → the rows **"Per-surface file table"**, **"Home-folder files are per-machine"**, **"Project vs global MCP"**. Terminal UI home: `GROK_HOME`, default `~/.grok`, "Home for config, auth, sessions, skills, plugins, and logs". |
| Config path (macOS) | `~/.cursor/` — the docs describe the global files as "Create `~/.cursor/mcp.json` in your home directory" without a per-OS variant, so the same documented form applies. Cited: `behaviours.md` → *Config resolution and precedence* → **"Project vs global MCP"**. `GROK_HOME` default `~/.grok` for the Terminal UI. |
| Config path (Windows) | `~/.cursor/` — no Windows-specific form is printed in the successor documentation, so no Windows variant is asserted here (the doc says "in your home directory"). Cited: `behaviours.md` → *Config resolution and precedence* → **"Project vs global MCP"**; the gap is recorded rather than filled with a guess. |
| Config format | **JSON** (`mcp.json`, `hooks.json`), **Markdown** (`.mdc` rules, `SKILL.md` agents/skills/commands, plugin manifests) and **TOML** for the Terminal UI's `config.toml`, which carries `[mcp_servers]` and `[compat.cursor]`. **The old cell's "VS Code fork; JSON settings presumed" was wrong** — the product is not documented as a VS Code settings fork, and the format is established from the file surface, not presumed. Cited: `behaviours.md` → *Config resolution and precedence* → the rows **"`.mdc` vs `.md` rule split"** and **"Surface note"**; and *MCP registration* → **"Config shape"**. §One caveat: the docs name `config.toml` and `GROK_HOME` separately; they do not print a single joined path, so `~/.grok/config.toml` is an inference this table does not make. |
| Schema documentation | https://docs.cursor.com (now redirects to the live successor docs at docs.grok.com/build) |
| Has a providers/model-list section | **No file-based provider section — that is the documented finding.** BYOK is a Settings > Models GUI form for five fixed providers (OpenAI, Anthropic, Google, Azure OpenAI, AWS Bedrock); "Grok Build does not store your API key" and there is no documented editor file holding a base URL + key. The closest documented custom-endpoint channel is the Terminal UI's `GROK_MODELS_BASE_URL` (model list read from `{base}/models`), with `GROK_MODELS_LIST_URL` and `GROK_XAI_API_BASE_URL` overrides and `XAI_API_KEY` for headless auth. Cited: `behaviours.md` → *The operator's "every provider" test — what Cursor DOES accept* → channel 1 "Per-provider API keys", channel 3 "Custom inference base URL (Terminal UI)", and the *"**Gap, stated plainly:**"* paragraph. |
| Source repository | — |
| License | proprietary |

## What is verified, and what is not

- **The file surface is documented** — `~/.cursor/mcp.json`, `hooks.json`, `skills/`,
  `agents/`, `commands/`, `plugins/local/`, plus per-surface scope rules and the fact that
  hosted Cloud Agents read none of them (`behaviours.md` → *Config resolution and
  precedence* → **"Per-surface file table"**). `grok inspect [--json]` is the documented
  way to see the merged result.
- **No provider file exists — a finding, not a gap.** BYOK is a GUI form for five fixed
  providers and the key is not persisted locally; the custom-endpoint channel is a
  Terminal UI environment variable, not a file (`behaviours.md` → *"**Gap, stated
  plainly:**"*).
- **What is genuinely not established**, so the question is on record: the
  `~/.grok/config.toml` joined path (the docs name `GROK_HOME`'s default and the
  `config.toml` file separately but never print the joined path), the Windows form of
  `~/.cursor/`, client-side retry/backoff parameters, and local-run concurrency limits
  (`behaviours.md` → *Not established*).
- See `rust/configs/software.40.md` for this row's state.

## Config structure sources

The exact repository files that define this client's config structure and format
are listed in `rust/configs/software.40-sources.md`. Those are the files to
vendor as fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original
platform documents belongs here (NEXT-BIG-THING.md parts 8-10).
