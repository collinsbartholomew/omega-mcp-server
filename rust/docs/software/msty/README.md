# Msty

**Slot in the inventory:** `Msty` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | **None exists.** No Msty file names a provider, a base URL or a key on any platform — the answer is absence, not the absence of research. Cited: `behaviours.md` → *Config resolution and precedence* → the row whose behaviour is **"No provider config file"**; the *"Gap, stated plainly"* paragraph ("there is no Msty file (path, format, or schema) that names a provider, a base URL, or a key"); *Not established* → "Desktop app-data directory paths for Msty Studio itself are not published". |
| Config path (macOS) | **None exists** — same. The only file-shaped credential Msty documents anywhere is the Sidecar proxy's own `.token` in its app-data dir (`~/Library/Application Support/MstySidecar`), which authenticates the proxy, not a model provider (`behaviours.md` → *What Msty DOES accept* → channel 5, "Msty Sidecar Local AI Proxy"). |
| Config path (Windows) | **None exists** — same. Sidecar's `.token` lives at `%APPDATA%\MstySidecar` and is the one exception, still not a provider list (`behaviours.md` → *What Msty DOES accept* → channel 5). |
| Config format | **None.** Providers live in the app's own store, managed through **Settings > Model Providers > Add Provider**; the only portable, file-shaped artifact is a parameter-preset JSON, and presets carry no credentials (`behaviours.md` → *Config resolution and precedence* → the **"Presets"** row). |
| Schema documentation | https://docs.msty.ai/ (JS-rendered; the v2/v3 content markdown twins are the citable source, per `behaviours.md`) |
| Has a providers/model-list section | **No** — a GUI surface, not a section. Eight documented channels, none of them a file: (1) an OpenAI-compatible endpoint, (2) external model servers (Ollama Remote / LM Studio / OpenAI-compatible), (3) Msty Nexus (device-code OAuth), (4) the Vibe CLI Proxy for coding-assistant accounts, (5) the Msty Sidecar Local AI Proxy, (6) named in-app **Environments** (no OS-level env-var contract exists), (7) Enterprise org-level policy, (8) per-model advanced-parameter JSON. Cited: `behaviours.md` → *The operator's "every provider" test — what Msty DOES accept*, channels 1–8. |
| Source repository | — |
| License | proprietary |

## What is verified, and what is not

- **No config file exists, and that is the finding.** `behaviours.md` establishes the
  absence directly ("No provider config file"; *"Gap, stated plainly"*), so this folder's
  Identity table states absence rather than `UNVERIFIED`. `UNVERIFIED` would understate
  what the research settled.
- The one genuinely open question is the on-disk path of Msty Studio's own app-data
  directory, which the docs do not publish (only the Sidecar dir is named, and it is not
  a provider list). Recorded in `behaviours.md` → *Not established*.
- See `rust/configs/software.40.md` for this row's state; the README and the inventory
  now agree, because both read the same `behaviours.md`.

## Config structure sources

The exact repository files that define this client's config structure and format
are listed in `rust/configs/software.40-sources.md`. Those are the files to
vendor as fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original
platform documents belongs here (NEXT-BIG-THING.md parts 8-10).
