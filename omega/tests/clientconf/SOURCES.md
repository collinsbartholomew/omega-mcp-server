# Client configuration sources

These are the configuration files each supported client ships, fetched from
the client's own repository at the pinned refs below. They are the contract
the writers are tested against: `internal/autosvc/clientconf_test.go` runs
every generated config through the client's real loader when the client is
installed (Crush and goose are), and through these files' documented shapes
otherwise.

Nothing here is a clone: one config file per client, so the harness can be
audited against the exact release it was pinned to.

| Client | File | Source |
|---|---|---|
| Crush | `crush/schema.json` | https://raw.githubusercontent.com/charmbracelet/crush/main/schema.json |
| Codex CLI | `codex/config.schema.json` | https://raw.githubusercontent.com/openai/codex/main/codex-rs/core/config.schema.json |
| goose | `goose/declarative_providers.rs`, `goose/provider-types-base.rs` | https://raw.githubusercontent.com/aaif-goose/goose/main/crates/goose/src/config/declarative_providers.rs and .../crates/oi-kit-provider-types/src/base.rs |
| Antigravity CLI | `antigravity/settings.schema.json` | https://raw.githubusercontent.com/google-gemini/gemini-cli/main/schemas/settings.schema.json (Antigravity is a Gemini CLI fork and shares this settings shape) |

## Notes per client

- **Crush** — the crushrc is executable Bash with crush's own `provider add`
  / `model add` / `mcp add` builtins; the JSON schema covers the legacy
  `crush.json` form and the same provider/model fields. The strongest check is
  the binary: `crush models` fails with `model add: provider "coarena" does not
  exist` when a model id references an undeclared provider, which is exactly
  the failure a wrong writer emits.
- **Codex CLI** — `wire_api` accepts only `"responses"` since 0.174, a
  provider's credential is an env var *name* (`env_key`, never a literal), and
  the model list comes from `model_catalog_url` (a Codex-native catalog), not
  from `/v1/models`. `[model_providers.<id>.auth]` and `env_key` are mutually
  exclusive.
- **goose** — `DeclarativeProviderConfig` carries `api_key_env` (the name of an
  environment variable) and no literal key; `auth.command` runs a command that
  prints the credential, and the two are mutually exclusive. A provider file
  alone is not enough: goose also needs `config.yaml`'s `active_provider` and
  that provider's `model`, which is what `writeGooseActive` maintains.
- **Antigravity** — `customModelsConfig.customModels[].modelName` is a
  `gemini-api://<base>/models/<id>` URL; the ids must be resolvable by the
  endpoint named in `GOOGLE_GEMINI_BASE_URL`, so they are family-qualified for
  the bridge.

## Clients without a public config file

Claude Code (Anthropic) and the deepai-code app (pi) are closed source, so
their writers are checked against the documented shapes: Claude Code's
`settings.json` `env` block (`ANTHROPIC_BASE_URL`, `ANTHROPIC_AUTH_TOKEN`) and
pi's `models.json` provider entries (`baseUrl`, `apiKey` as a `$VAR`
reference) plus the literal credential in its 0600 `auth.json`. Zed and Hermes
are checked against their documented settings shapes the same way.