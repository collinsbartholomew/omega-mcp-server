# Trae

**Slot in the inventory:** `Trae` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | **No provider config file exists** — model providers are stored inside the app, not on disk: "Model configuration lives in Settings>Models … No provider config *file* is needed or published: the UI form is the storage" (`behaviours.md` → *Config resolution and precedence* → the row whose behaviour is **"Model configuration lives in Settings>Models"**; and *"**Gap, stated plainly:**"* — "there is no TRAE *file* that holds a model provider's base URL + key"). The files TRAE **does** document are not provider config: project `.trae/mcp.json` (loaded only after the operator enables "Enable Project MCP"), project `{project_folder}/.trae/agents/{my_agent}.md`, and the user subagent home `~/.trae-cn/agents/{my_agent}.md`. Cited: `behaviours.md` → *Config resolution and precedence* → **"Project-level MCP file"**; *The operator's "every provider" test — what TRAE DOES accept* → channel 6 "Subagent files". |
| Config path (macOS) | **No provider config file** — same app-held Settings>Models store (`behaviours.md` → *Config resolution and precedence* → **"Model configuration lives in Settings>Models"**). Documented non-provider files: `.trae/mcp.json` (project) and the user subagent home `~/.trae-cn/agents/{my_agent}.md`, quoted verbatim for "macOS & Linux" (`behaviours.md` → *The operator's "every provider" test — what TRAE DOES accept* → channel 6 "Subagent files"; *Not established* → the `~/.trae-cn` bullet). Global MCP servers live in the Settings>MCP panel and TRAE's own `mcp.json`, whose **internal name/format is not documented** (`behaviours.md` → *Not established*). |
| Config path (Windows) | **No provider config file** — same app-held store (`behaviours.md` → *Config resolution and precedence* → **"Model configuration lives in Settings>Models"**). Documented non-provider files: `.trae/mcp.json` (project), `{project_folder}/.trae/agents/{my_agent}.md`, and the user subagent home `%userprofile%\.trae-cn\agents\{my_agent}.md` — the Windows form is printed verbatim alongside the macOS/Linux one (`behaviours.md` → *The operator's "every provider" test — what TRAE DOES accept* → channel 6 "Subagent files"). |
| Config format | **JSON** for the two documented file surfaces — project `.trae/mcp.json` (stdio `{command, args[], env}`; HTTP `{url, headers}`) and the permission `global.json` whose **path is not documented** ("Custom configurations are managed through the `global.json` file" — the name only) — plus **Markdown** for subagent files (`{my_agent}.md`). Cited: `behaviours.md` → *Config resolution and precedence* → **"Project-level MCP file"**; *MCP registration (the extension point)* → the rows **"stdio config shape"** and **"HTTP config shape"**; *The operator's "every provider" test — what TRAE DOES accept* → channel 7 "Permission config file" and channel 6 "Subagent files". No TOML, YAML or `.env` file is documented, and **no environment variables exist for TRAE itself** (*The operator's "every provider" test — what TRAE DOES accept* → channel 9 "Environment variables" — *"**None documented** for TRAE itself"*). |
| Schema documentation | — per this folder's old text, which understated it: the citable source is docs.trae.ai (fetched 2026-12-13), specifically `/ide/models`, `/ide/add-mcp-servers`, `/ide/subagents`, `/ide/permission-and-approval`, `/ide/error-codes` |
| Has a providers/model-list section | **No** — there is no file that holds it. The provider channel is a GUI form: Settings>Models → Add Model → **Custom Model** with **API Format** ("OpenAI Chat Completions" or "Anthropic Messages"), **Custom Request URL** (Full URL or base URL), **Model ID**, **Display Name**, **API Key**, and a validation call ("TRAE will call the provider's API to check whether the API key is valid"); plus preset providers with a key, per-model advanced settings and per-model enable/disable. Cited: `behaviours.md` → *The operator's "every provider" test — what TRAE DOES accept* → channel 1 "Custom Model (the primary channel)" and channel 2 "Preset providers with keys"; and the *"**Gap, stated plainly:**"* paragraph. |
| Source repository | — |
| License | proprietary |

## What is verified, and what is not

- **No provider config file exists — established, not unverified.** "there is no TRAE
  *file* that holds a model provider's base URL + key: the Custom Model form is stored
  inside the app, not on disk" (`behaviours.md` → *"**Gap, stated plainly:**"*;
  *Config resolution and precedence* → **"Model configuration lives in Settings>Models"**).
  The old reason — "docs.trae.ai is JS-rendered; ByteDance closed-source" — described the
  fetch; the research did establish the answer.
- **Non-provider files are documented and citable:** project `.trae/mcp.json` (gated
  behind the operator's "Enable Project MCP" toggle), subagent Markdown at
  `~/.trae-cn/agents/` and `%userprofile%\.trae-cn\agents\` (macOS/Linux/Windows) and
  `{project_folder}/.trae/agents/`, and a permission `global.json` (`behaviours.md` →
  *What TRAE DOES accept* → channels 6 and 7).
- **What is genuinely not established**, so the question is on record: the internal
  name/format of TRAE's own global `mcp.json` (the MCP server store), the path of
  `global.json`, whether `~/.trae-cn` has a non-CN counterpart, TRAE's own retry/backoff
  policy, and the HTTP status codes its backend returns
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
