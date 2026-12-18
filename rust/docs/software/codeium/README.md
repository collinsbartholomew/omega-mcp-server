# Codeium

**Slot in the inventory:** `Codeium` in `rust/configs/software.40.md`
**Verification date:** 2026-12-13 · **Method:** see the inventory row

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | **No standalone config file.** All state lives in IDE properties, not in a file the plugin owns: the API key is the persisted property `codeium.api_key` (`PERSISTED_API_KEY_NAME`), and the per-language on/off map is the JSON string `codeium.language_configuration` in the same `PropertiesComponent`. Cited: `behaviours.md` → *Config resolution and precedence* → the rows whose behaviours are **"API key storage"**, **"Per-language enable map"**, **"IDE settings file"**. The one file the plugin owns is the JetBrains `Storage` component `CodeiumSettings.xml`; its on-disk path is not published, so no path ships here. |
| Config path (macOS) | **No standalone config file** — same properties, same absence of a path. Enterprise endpoint override is two properties (`com.codeium.apiServerUrl` / `com.codeium.portalUrl`), not a file (`behaviours.md` → *Config resolution and precedence* → "Enterprise endpoint override"). |
| Config path (Windows) | **No standalone config file** — same properties. On Emacs the equivalent is `codeium-enterprise t` + `codeium-portal-url` / `codeium-api-url` elisp variables, plus optional auth-sources (`machine codeium.com login apikey secret …`) (`behaviours.md` → "Emacs equivalent", and *What Codeium DOES accept* → channel 4). |
| Config format | **None of the plugin's own.** The only file-shaped store is an IDE `Storage` XML (`CodeiumSettings.xml`: `chatInlayEnabled`, `indexingEnabled`, `indexingMaxFileCount`), whose path is unpublished; everything else is an IDE property or an Emacs lisp variable. Cited: `behaviours.md` → *Config resolution and precedence* → the row whose behaviour is **"IDE settings file"**. |
| Schema documentation | https://docs.codeium.com (now serves Devin docs; the OSS plugin sources are the citable basis) |
| Has a providers/model-list section | **No** — there is no model/provider selection surface in the plugin: it sends the API key and the service chooses the model. The only endpoint configuration is the enterprise portal/API URLs, which point the whole client at one deployment rather than selecting among providers. Cited: `behaviours.md` → *"**Gap, stated plainly:**"* paragraph in *The operator's "every provider" test — what Codeium DOES accept*. |
| Source repository | — (the OSS sources are github.com/Exafunction/CodeiumJetBrains and github.com/Exafunction/codeium.el) |
| License | proprietary |

## What is verified, and what is not

- **Established absence, not UNVERIFIED.** `behaviours.md` records that the plugin's
  state is IDE properties (`codeium.api_key`, `codeium.language_configuration`) and that
  the only file it owns is the `CodeiumSettings.xml` IDE `Storage`, whose path is
  unpublished. The config-path cells therefore say "no standalone config file" rather
  than "unknown".
- **What is genuinely not established**, and why the cells above carry no path: the
  on-disk location of `CodeiumSettings.xml`, and whether the closed-source,
  marketplace-only VS Code plugin reads any file-based config at all — only the OSS
  JetBrains and Emacs plugins were inspected (`behaviours.md` → *Not established*).
- The config *format* cell stays honest for the same reason: an IDE `Storage` XML is
  named, but its schema and path are not published, so nothing is asserted beyond the
  component name.
- See `rust/configs/software.40.md` for this row's state.

## Config structure sources

The exact repository files that define this client's config structure and format
are listed in `rust/configs/software.40-sources.md`. Those are the files to
vendor as fixtures and turn into tests (NEXT-BIG-THING.md part 7).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original
platform documents belongs here (NEXT-BIG-THING.md parts 8-10).
