# Amazon Q

**Slot in the inventory:** `Amazon Q` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.aws/amazonq/` — the Q home directory, with these documented files: `cli-agents/*.json` (global custom agents), `mcp.json` (global MCP servers), `knowledge_bases` (the retrieval surface), and legacy `profiles/` (auto-migrated to `cli-agents/` on first startup). The IDE surface uses `~/.aws/amazonq/agents/default.json`. Workspace twins: `.amazonq/cli-agents/` and `.amazonq/mcp.json`. The CLI resolves `HOME`/`USERPROFILE` for path resolution. Cited: `behaviours.md` → *The configuration channels Amazon Q accepts* → channel 2 "Custom agent config (the extension surface)", channel 4 "MCP config files", channel 5 "Auth profiles"; and *Configuration resolution and precedence* → the rows **"Two agent scopes"** and **"MCP loading priority"**; and *Sessions, state, and streaming* → the row **"Knowledge bases"**. **Still unestablished: the filename of the `q settings` database** — it "lives under the Q home directory; the exact filename was not located" (`behaviours.md` → *Not established*). |
| Config path (macOS) | `~/.aws/amazonq/` — the same documented home and files; the CLI resolves the platform's home directory (`HOME`/`USERPROFILE`) for path resolution, and no per-OS variant of the Q home is published. Cited: `behaviours.md` → *The configuration channels Amazon Q accepts* → channels 2, 4, 5; and channel 6 "CLI flags & env" (the CLI "reads `HOME`/`USERPROFILE` for path resolution"). |
| Config path (Windows) | `~/.aws/amazonq/` — same documented home and files (the CLI's own `util/paths.rs` is cited for the global `mcp.json` and agent directories; the Windows form resolves through `USERPROFILE`). Cited: `behaviours.md` → *The configuration channels Amazon Q accepts* → channels 2 and 4, both citing `util/paths.rs` for the global paths. |
| Config format | **JSON** for the documented files — agent profiles (`cli-agents/*.json`), `mcp.json`, and `agents/default.json` — plus a separate `q settings` key/value database whose **format and filename are not established** ("a key/value settings database … the exact filename was not located"; typed booleans, numbers and strings, edited with `q settings open`). Cited: `behaviours.md` → *The configuration channels Amazon Q accepts* → channel 1 "`q settings` (a real config store)"; *Not established* → the settings-database-path bullet. |
| Schema documentation | https://docs.aws.amazon.com/amazonq/ (the .md twins reachable from docs.aws.amazon.com/amazonq/latest/qdeveloper-ug/*) |
| Has a providers/model-list section | **No — and that is the documented finding, not a gap.** "**Amazon Q IS account-gated** … There is no provider key, no base URL for a third party, and no custom-model file." `q settings` has **no provider section**: the only endpoint-shaped keys are `api.qService` and `api.codeWhispererService`, which redirect Q to a *custom/enterprise Q service endpoint* (flipping `is_custom_endpoint()` and skipping the profile ARN) rather than to a third-party provider, and there is no key field. Model IDs come only from Amazon's `ListAvailableModels` API. Cited: `behaviours.md` → *The configuration channels Amazon Q accepts* → channel 1 (the **Gap** cell) and channel 3; plus the **"The gap, concretely:"** paragraph. |
| Source repository | — |
| License | proprietary |

## What is verified, and what is not

- **The file paths are documented** — `~/.aws/amazonq/` on every platform, with
  `cli-agents/*.json`, `mcp.json`, `knowledge_bases`, legacy `profiles/` and the IDE's
  `agents/default.json`, plus workspace twins under `.amazonq/`
  (`behaviours.md` → *The configuration channels Amazon Q accepts* → channels 2, 4, 5;
  *Configuration resolution and precedence* → **"Two agent scopes"**,
  **"MCP loading priority"**). The old reason — "AWS docs pages returned no config-path
  content" — described the fetch, not the finding: the CLI is open source and
  `util/paths.rs` is the cited source.
- **What is genuinely unestablished, and stays UNVERIFIED on purpose:**
  1. the `q settings` database's **filename** — the docs say it "lives under the Q home
     directory; the exact filename was not located" (`behaviours.md` → *Not established*);
  2. Amazon Q's own HTTP status table, rate-limit headers and per-minute quotas;
  3. the CLI's command reference, chat commands and troubleshooting pages, which were
     unreachable from this host (`behaviours.md` → *Not established*).
- **No provider section** — a documented finding: `q settings` has no key field and no
  third-party base URL; `api.qService`/`api.codeWhispererService` point at a custom *Amazon
  Q* endpoint, not a provider (`behaviours.md` → *The configuration channels Amazon Q
  accepts* → channel 1's Gap cell).
- See `rust/configs/software.40.md` for this row's state.

## Config structure sources

The exact repository files that define this client's config structure and format
are listed in `rust/configs/software.40-sources.md`. Those are the files to
vendor as fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original
platform documents belongs here (NEXT-BIG-THING.md parts 8-10).
