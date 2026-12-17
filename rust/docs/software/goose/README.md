# Goose

**Slot in the inventory:** no row in `rust/configs/software.40.md` — goose is the
writer-bearing OSS client of the port (`WriteGooseConfig` in
`rust/crates/omega-agent-studio/src/clients.rs`, ported from
`omega/internal/autosvc/goose.go`); this folder was created on 2026-12-13 to hold
its status/message/behaviour documents.
**Verification date:** 2026-12-13 · **Method:** goose source repository (GitHub
API trees / raw files) and goose's own documentation, both fetched live this day.

## Identity

| Field | Value |
|---|---|
| Config path (Linux) | `~/.config/goose/config.yaml` (providers also `~/.config/goose/custom_providers/<id>.json`) |
| Config path (macOS) | `~/.config/goose/config.yaml` (same layout) |
| Config path (Windows) | `%APPDATA%\Block\goose\config\config.yaml` (providers under `%APPDATA%\Block\goose\config\custom_providers\`) |
| Config format | YAML (`config.yaml`, `permission.yaml`, `secrets.yaml`) + one JSON file per declarative custom provider |
| Schema documentation | https://goose-docs.ai/docs/guides/config-files (source: `documentation/docs/guides/config-files.md` in the repo) |
| Has a providers/model-list section | yes — `providers:<id>:` (enabled/model/configured) + `active_provider`; declarative `custom_providers/*.json` with a full model list |
| Source repository | github.com/aaif-goose/goose (formerly github.com/block/goose) |
| License | Apache-2.0 |

## What is verified, and what is not

- Paths are verified from goose's own source: `crates/goose/src/config/paths.rs`
  (dirs via `directories`-style strategy: Linux/macOS `~/.config/goose`, Windows
  `Block/goose`), and the docs page quoted above for `config.yaml`,
  `custom_providers` and the Windows path.
- goose ignores `XDG_CONFIG_HOME` for its config dir: the vendored note in
  `omega/internal/settings/goosepath_unix.go` records that goose reads
  `~/.config/goose` directly, so the port must not substitute XDG.
- `GOOSE_PATH_ROOT` (source: `paths.rs` `path_root()`), `GOOSE_ADDITIONAL_CONFIG_FILES`,
  and `/etc/goose/config.yaml` (Windows `%PROGRAMDATA%\goose\config.yaml`) are all
  read from the same file.

## Config structure sources

- `crates/goose/src/config/base.rs` — `Config` (ordered `config_paths`, later
  entries take precedence; env vars override file values), secret storage
  (keyring / `secrets.yaml`), `ConfigError` enum.
- `crates/goose/src/config/declarative_providers.rs` +
  `crates/oi-kit-provider-types/src/base.rs` — `DeclarativeProviderConfig` /
  `ModelInfo` / `ConfigKey`: the exact JSON shape a custom provider file takes.
- `crates/goose/src/config/paths.rs` — path resolution.
- `crates/oi-kit-provider-types/src/retry.rs` — retry defaults and policy.
- `crates/oi-kit-providers/src/http_status.rs` + `api_client.rs` — HTTP status
  mapping, Retry-After handling, timeouts.
- `crates/goose-cli/src/cli.rs` — CLI surface, error strings, `process::exit(1)` sites.
- `documentation/docs/guides/config-files.md` and
  `documentation/docs/guides/environment-variables.md` — the documented schema
  and env surface.
- Vendored fixtures in this repo: `omega/tests/clientconf/goose/declarative_providers.rs`
  and `omega/tests/clientconf/goose/provider-types-base.rs` (pinned to goose
  main, see `omega/tests/clientconf/SOURCES.md`).

## Standard

This folder holds the same four documents as every other software: `README.md`,
`status-codes.md`, `messages.md` and `behaviours.md`. Anything the original
platform documents belongs here (NEXT-BIG-THING.md parts 8-10).