# Software-inventory fixture — `settings.software`

The reviewed artifact behind the software invariants in
`rust/crates/omega-settings/src/defaults.rs` (`mod inventory`). It is **not a
dependency**: the port reads it, and a client the code drops is a client this
document still carries.

## What this fixture is

The per-client **MCP registration shapes** the writers must render, one row
per distinct shape rather than all 42. The full table is `software::SEEDS` in
`defaults.rs`; duplicating 42 rows here would be a second source of truth that
drifts. What is pinned here is the set of registration shapes and transport
sets a client can take.

| slug | shape it pins | evidence |
|---|---|---|
| `crush` | the `mcp` map with `command`/`args`/`env`/`type`, all three transports | `rust/verify/research/PLUGIN-MCP-SURFACE.md` §1 (`internal/config/config.go:232-241`) |
| `claude-code` | the shared `mcpServers` map, project `.mcp.json` + user `~/.claude.json` | §2 (`examples/settings/managed-mcp-hipaa.json`) |
| `zed` | `context_servers` — the only client whose top-level key differs | §10 (outlier 1); `rust/docs/software/zed/behaviours.md:118` |
| `goose` | `extensions:` with `type ∈ builtin\|platform\|stdio\|streamable_http`, **no SSE** | §43 (outlier 4); `rust/docs/software/goose/behaviours.md:84-88` |
| `codex-cli` | `[mcp_servers.<name>]` TOML tables, inline `bearer_token` refused | §3 (outlier 6); `codex-rs/config/src/mcp_edit.rs:39-56` |
| `kilo-code` | the `mcp` typed union with `command` as ONE array | §6 (outlier 5); `packages/core/src/v1/config/mcp.ts` |
| `continue` | an `mcpServers` **array** in YAML, plus per-server JSON files | §7; `packages/config-yaml/src/schemas/mcp/index.ts` |
| `windsurf` | the `mcpServers` map whose remote arm's URL key is `serverUrl` | §9 (outlier, shared-shape cluster) |
| `librechat` | a project-root `librechat.yaml` with no home-directory path, so the entry is disabled | §35 (outlier 7); `LibreChat-AI/LibreChat/docs/mcp-overrides.md` |
| `aider` | an established absence, labelled `NONE` rather than `UNKNOWN` | §11 (outlier 11) |
| `void` | `MARKETPLACE-GUI`: state is in an encrypted blob, no file to write | §17 (outlier 2) |

`invalid.settings.json` is the document the port must refuse: a software entry
whose config path is a bare relative name (it would resolve against the
daemon's working directory — the failure `rust/configs/software.40.md` names
as "a wrong path writes into a file that is not read"), an unknown transport,
and a provider family that reuses another family's `<PREFIX>_AGENT_<n>`
environment stem.

## Sources

- `rust/configs/software.40.md` — the 41-row inventory, verified 2026-12-13.
- `rust/docs/software/<slug>/` — the four-document research for every client.
- `rust/verify/research/PLUGIN-MCP-SURFACE.md` — the MCP registration
  mechanism, transport support and automation verdict for all 42 folders,
  dated 2026-12-15. It establishes 25 FILE clients (24 excluding Crush).
- `rust/crates/omega-settings/src/settings.rs` — `SoftwareTarget`, the field
  set this document decodes into.

Client schemas are vendored per client under their own fixture directory
(`rust/configs/fixtures/<client>/`); this directory holds only the inventory
shapes the settings layer owns.