# 7. Configuration reference

One file, complete defaults, environment overrides, live reload.

```sh
omega-auto-services config path        # where the file lives
omega-auto-services config init        # write every default
omega-auto-services config show        # effective values (defaults+file+env)
omega-auto-services config get autoservices.interval
omega-auto-services config set autoservices.interval 5m
omega-auto-services config unset autoservices.interval   # back to default
omega-auto-services config validate
omega-auto-services config reset-defaults --force
```

Precedence: **defaults < file < environment**. Unknown keys are rejected; `set`
validates before writing; invalid edits during runtime are ignored with a log
line and the running configuration stays.

## Sections

| Section | Highlights |
|---|---|
| `autoservices` | `interval`, `model_list_refresh_interval`, `probe_timeout`, `provider_timeout`, `models_timeout`, `concurrency`, `max_probe_concurrency`, `healthy_recheck_interval`, `media_recheck_interval`, `overload_cooldown`, `probing_enabled`, dirs, `goose`, `zed`, `reload_interval` |
| `media_fix` | `enabled`, `keep`, `threshold`, `interval`, `max_db_bytes`, `db_roots` |
| `providers` | `max_accounts`, `models` (`free_only`/`all`), `tier_recheck_interval`, `keys_file`, inline `accounts`, `families[]` (prefix, key_prefix, base_url, client_base_url, free_only, has_pricing, wire_api, tier_url, free_suffix, legacy_glob, enabled) |
| `limits` | `enabled`, `monitor_interval`, `model_cooldown`, `account_cooldown`, `honor_retry_after`, `drop_limited_models` |
| `bridge` | `enabled`, `bind`, `port`, `auth_token`, `allow_anonymous`, `rotation`, `cooldown`, `models` (`inherit`/`free_only`/`all`), `mcp.{enabled,transport}`. Codex is served by it, so the Codex writer needs a token |
| `memory` | `enabled`, `dir`, `redact`, `compaction.{after_turns,token_budget_pct,token_budget_tokens,keep_turns,tool_output_cap_bytes,strategy,model}` |
| `clients` | `codex` (enabled, path, only_if_installed, `base_url`, `chatgpt_accounts`, `reasoning_effort`), `goose` (enabled, dir, only_if_installed), `hermes` (…, env_path), `antigravity` (…, gemini_base_url) |
| `feed` | model feed server: enabled, port, auth token, CORS, rate limits, key pool |
| `logging` | `level` (debug/info/warn/error), `output` (stderr/stdout/path) |
| `server`, `database`, `storage`, `nvidia`, `mcp`, `job` | consumed by `api`, `worker` and `media-mcp` |
| `update` | `enabled`, `manifest_url`, `check_interval`, `auto_apply`, `allow_prerelease`, `require_checksum` |

## Environment equivalents (selection)

| Variable | Purpose |
|---|---|
| `<FAMILY>_AGENT_N` | credentials (authoritative) |
| `OMEGA_SETTINGS_FILE` | settings path |
| `OMEGA_PROBING_ENABLED` | media-fix-only mode |
| `OMEGA_INTERVAL_SECONDS`, `OMEGA_*_TIMEOUT_SECONDS`, `OMEGA_CONCURRENCY` | daemon cadence |
| `OMEGA_PROVIDERS_MODELS` | `free_only` or `all` |
| `OMEGA_LIMITS_*` | limit tracking knobs |
| `OMEGA_BRIDGE_*` | bridge bind/port/token/rotation/cooldown/models |
| `OMEGA_MEMORY_*` | memory and compaction knobs |
| `OMEGA_CODEX_*`, `OMEGA_GOOSE_*`, `OMEGA_HERMES_*`, `OMEGA_ANTIGRAVITY_*` | writer paths/enables |
| `OMEGA_CODEX_CHATGPT_ACCOUNTS` | comma-separated ChatGPT-plan account ids for the Codex writer |
| `OMEGA_GOOSE_DIR` | Goose `custom_providers` directory (default `~/.config/goose/custom_providers`) |
| `OMEGA_UPDATE_*` | self-update knobs |

## Live reload

```mermaid
sequenceDiagram
  participant U as You
  participant F as settings.json
  participant D as Daemon
  U->>F: edit / config set
  D->>F: poll every reload_interval (30s)
  D->>D: validate; on error log and keep old
  D->>D: apply intervals, limits, media fix,<br/>writers, bridge, logging
```

Reload happens without a restart; only a new settings *path* or a new binary
(update) needs a restart.

## Precedence examples

| Situation | Result |
|---|---|
| File sets `interval: 5m`, env sets `OMEGA_INTERVAL_SECONDS=120` | 2 minutes (env wins) |
| File sets `providers.models: "all"`, key is free | paid models still filtered at registration (tier gate) |
| `config unset autoservices.interval` | default 10 minutes returns |
| Invalid value via `config set` | rejected before the file is touched |