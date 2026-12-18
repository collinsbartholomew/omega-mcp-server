# Copilot Chat

**Slot in the inventory:** `Copilot Chat` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | **No standalone config file.** All settings live in the host editor's VS Code `settings.json` under the `github.copilot.*` / `github.copilot.chat.*` namespace (177 contributed keys in `github.copilot-chat@0.48.1`), and precedence is VS Code's own: default ← user ← workspace ← folder. Cited: `behaviours.md` → *Behaviours* → the row whose behaviour is **"Settings namespace"**. The research established the *namespace*, not the host file's path on each platform — no path is asserted. |
| Config path (macOS) | **No standalone config file** — same VS Code `settings.json`, same namespace (`behaviours.md` → *Behaviours* → **"Settings namespace"**). The standard VS Code user-settings locations are the editor's convention, not this client's documentation, so they are recorded as unverified rather than invented. |
| Config path (Windows) | **No standalone config file** — same (`behaviours.md` → *Behaviours* → **"Settings namespace"**). |
| Config format | **JSON — the host editor's `settings.json`**, not a file this extension owns. Renamed settings migrate transparently through the framework's `registerConfigurationMigrations`, and a default that differs from `package.json` throws, so the key set is code-checked. Cited: `behaviours.md` → *Behaviours* → the rows **"Config migrations"** and **"Settings namespace"**. |
| Schema documentation | https://docs.github.com/en/copilot |
| Has a providers/model-list section | **No.** Model selection is a plan-gated picker (`github.copilot.selectedCompletionModel`, default `""`) and the picker disables models the plan/team settings do not allow; the auth backend is selectable (`advanced.authProvider`, default `"github"`) but no provider key, base URL or model-metadata list exists in the 177 keys. Cited: `behaviours.md` → *Behaviours* → the rows **"Model selection"**, **"Per-language enable"** and **"Auth provider"**. |
| Source repository | — (closed source; evidence is the shipped `github.copilot-chat@0.48.1` VSIX `package.json` + `dist/extension.js`) |
| License | proprietary |

## What is verified, and what is not

- **No standalone config file — established.** `behaviours.md` records that all 177
  enumerated settings live in the host editor's VS Code `settings.json` under
  `github.copilot.*` / `github.copilot.chat.*` and that precedence is VS Code's own
  (*Behaviours* → **"Settings namespace"**). The config-path cells say that instead of
  "unknown".
- **What is genuinely not established**, so that the next reader knows the question was
  asked: the on-disk path of the host editor's `settings.json` per platform (the research
  verified the *namespace*, not the editor's file location), and the extension's timeout
  values, exact concurrency limits and cloud-agent poll constants
  (`behaviours.md` → *Not established*).
- **No provider section** — that is a finding, not a gap: there is no base-URL, key or
  model-metadata list among the 177 keys; models are plan-gated server-side.
- See `rust/configs/software.40.md` for this row's state.

## Config structure sources

The exact repository files that define this client's config structure and format
are listed in `rust/configs/software.40-sources.md`. Those are the files to
vendor as fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original
platform documents belongs here (NEXT-BIG-THING.md parts 8-10).
