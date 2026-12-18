# JetBrains AI

**Slot in the inventory:** `JetBrains AI` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | **No config file exists.** "Provider keys, providers, MCP servers and rules are stored by the IDE; JetBrains publishes no on-disk config path for AI Assistant settings." Cited: `behaviours.md` → *Configuration resolution and precedence* → the row whose behaviour is **"No config file"**; corroborated by *Not established* → "**No config file path** for provider keys, MCP servers, or rules is published (all are IDE settings screens); the storage format is unknown." |
| Config path (macOS) | **No config file exists** — same. The one machine-local artifact the docs name is the IDE's own `mcp` log folder (per-server MCP logs), which is diagnostics, not configuration (`behaviours.md` → *Configuration resolution and precedence* → **"No config file"**; and *MCP tools (documented tool surface)* → the **"Tool invocation"** row's reference to the `mcp` folder under the IDE logs). |
| Config path (Windows) | **No config file exists** — same. Org-managed configuration arrives through JetBrains IDE Services / JetBrains Central, which "an administrator can preconfigure the MCP servers available to you and control whether you can add your own", and which "can set the AI provider for you and control whether you can connect your own models" — a policy channel, not a file (`behaviours.md` → *Configuration resolution and precedence* → the rows **"No config file"** and **"Org layer"**). |
| Config format | **None — the storage format is unknown and recorded as such.** The IDE holds every value on its own settings screens; the closest thing to a portable file shape documented anywhere is the MCP `Import from Claude` action, which reuses an existing Claude Desktop config, and the project rules file `.aiassistant/rules/*.md` created from the Rules settings screen (a Markdown instruction file, not a provider config). Cited: `behaviours.md` → *Configuration resolution and precedence* → **"No config file"**; *The configuration channels JetBrains AI accepts* → channel 8 (MCP servers) and channel 9 (Project rules). |
| Schema documentation | https://www.jetbrains.com/help/idea/ai-assistant.html (the citable twin is www.jetbrains.com/help/ai-assistant/, fetched 2026-12-14) |
| Has a providers/model-list section | **No file-based section — a GUI surface, nine channels.** All through `Settings \| Tools \| AI Assistant \| Providers & API keys`: (1) JetBrains AI (account), (2) Anthropic key, (3) Google (Vertex AI express key or ADC + Project ID + Location), (4) OpenAI key, (5) **any OpenAI-compatible endpoint** (`URL` + `API Key` + optional Tool calling + `Test Connection`), (6) local models (Ollama/LM Studio URL), (7) a separate AI Completion provider (`OpenAI Compatible` with `API key`, `Base URL`, `Model`, `Model context`, `Max output tokens`, `Prompt schema`), (8) MCP servers, (9) project rules in `.aiassistant/rules/*.md`. Cited: `behaviours.md` → *The configuration channels JetBrains AI accepts, and how a provider is set through each*, channels 1–9. No path, format or schema exists to write to — the table says so rather than "UNVERIFIED". |
| Source repository | — (closed-source IDE plugin, "AI Assistant 2026.3") |
| License | proprietary |

## What is verified, and what is not

- **No config file exists — established, not unverified.** `behaviours.md` records the
  absence directly (*Configuration resolution and precedence* → **"No config file"**) and
  again under *Not established* ("No config file path for provider keys, MCP servers, or
  rules is published (all are IDE settings screens); the storage format is unknown"). The
  previous "IDE-managed; no standalone config file verified" wording implied the question
  was open; it is closed.
- **The provider surface is documented and rich**, which is what makes this an honest
  uniqueness case rather than a hole: nine settings-screen channels including "any
  OpenAI-compatible endpoint" (`URL` + `API Key` + Tool calling) and a separate
  OpenAI-compatible AI Completion provider (`behaviours.md` → *The configuration channels
  JetBrains AI accepts*, channels 1–9).
- **What is genuinely not established**, so the question stays on record: the IDE's
  on-disk storage format and path, every retry/backoff/timeout/concurrency value for both
  the JetBrains AI service and BYOK, and MCP server `Failed`/`Starting` status labels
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
