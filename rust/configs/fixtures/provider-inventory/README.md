# Provider-inventory fixture — `providers.families`

The reviewed artifact behind the inventory invariants in
`rust/crates/omega-settings/src/defaults.rs` (`mod inventory`). It is **not a
dependency**: the port reads it, and a family the code drops is a family this
document still carries.

## What this fixture is

One row per *shape* the researched inventory contains, not all 100 rows. The
full table is `PROVIDER_SEEDS` in `defaults.rs`; duplicating 100 rows here
would be a second source of truth that drifts. What is pinned here is the set
of shapes a settings entry can take, so a decoder or a validator that stops
handling one of them fails a test instead of silently dropping the family.

| family | shape it pins | evidence |
|---|---|---|
| `OPENAI` | the bearer default, the most-shipped shape | `rust/docs/providers/OPENAI/` — probe 401 |
| `ANTHROPIC` | `auth: "header"` with `x-api-key`, and an empty `wire_api` (Messages, not chat) | `rust/docs/providers/ANTHROPIC/` — "probe:401 (x-api-key header required)" |
| `GEMINI` | `auth: "query"` — the ONLY family whose credential lands in a URL query string (AGENTS.md rule 15) | `rust/docs/providers/GEMINI/` — probe 403, key required |
| `AZUREOPENAI` | a second `header` family, `api-key`, on a per-resource base | `rust/docs/providers/AZUREOPENAI/behaviours.md` — "API key in the `api-key` HTTP header" |
| `BEDROCK` | `auth: "signature"` — SigV4, no key to send | `rust/docs/providers/BEDROCK/` — probe 400 on the OpenAI route |
| `SPARK` | `auth: "basic"` — base64 `APIKey:APISecret` | `rust/docs/providers/SPARK/` — probe 401 on `/v1/chat/completions` |
| `OLLAMA` | `auth: "none"` — a local runtime that ignores the key | `rust/docs/providers/OLLAMA/behaviours.md` — "Ollama ignores it" |
| `TOKENHARBOR` | `free_marker: ":free"` **with** a `tier_url` and `free_models_field` | `rust/docs/providers/TOKENHARBOR/behaviours.md` |
| `HMS` | `free_marker: ":free"` with **no** `tier_url` — the case that proves marking is not derived from the tier route | `rust/docs/providers/HMS/`, `rust/configs/providers.100.md` |
| `TOKENROUTER` | `free_marker: "both"` — the catalog publishes `-free` AND `:free` | `rust/docs/providers/TOKENROUTER/behaviours.md` (sitemap, fetched 2026-12-14) |
| `ZENMUX` | `free_marker: "-free"` — a dash-only catalog | `rust/docs/providers/ZENMUX/` (corrected 2026-12-14) |
| `SAMBANOVA` | `has_pricing: true` with no free-id suffix — free/paid from the pricing field | `rust/docs/providers/SAMBANOVA/` — probe 200, catalog carries pricing |
| `GITHUBMODELS` | a retired family: present, `enabled: false`, and a health caveat | `rust/docs/providers/GITHUBMODELS/behaviours.md` (docs.github.com, fetched 2026-12-14) |
| `HYPERBOLIC` | a decommissioned family whose root answers 200 | `rust/docs/providers/HYPERBOLIC/behaviours.md` (probe 2026-12-14) |
| `ENVOYGATEWAY` | a gateway that charges its budget **after** the response, on the documented loopback default | `rust/docs/providers/ENVOYGATEWAY/behaviours.md` (fetched 2026-12-14) |
| `LOCALAI` | a runtime that answers 429 rather than queueing | `rust/docs/providers/LOCALAI/behaviours.md` |
| `TGENWEBUI` | the corrected API port (5000, not the web UI's 7860) | `rust/docs/providers/TGENWEBUI/behaviours.md` (live run 2026-12-14) |
| `COARENA` | a family the operator deferred: present, `enabled: false`, paid catalog, `models: "all"` | `rust/docs/providers/COARENA/`, `rust/configs/providers.100.md` |

`invalid.settings.json` is the document the port must refuse: a family outside
the Gemini surface claiming `auth: "query"` (AGENTS.md rule 15), a second
family reusing an environment stem (`<PREFIX>_AGENT_<n>` is per family, so a
collision is a silent account mix-up), and an `auth: "header"` family that
names no header.

## Sources

- `rust/configs/providers.100.md` — the inventory, 100 rows, verified 2026-12-13.
- `rust/docs/providers/<FAMILY>/` — `README.md` (identity table),
  `status-codes.md`, `messages.md`, `behaviours.md`; every row cited to a doc
  URL or a dated probe.
- `rust/crates/omega-settings/src/settings.rs` — `Family`, the field set this
  document decodes into.

No upstream repository is vendored here: the provider inventory is the
project's own research, not a third party's schema.