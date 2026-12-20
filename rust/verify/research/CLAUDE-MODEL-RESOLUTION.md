# CLAUDE-MODEL-RESOLUTION

Question: does a Claude Code request 404 before it is ever translated, and is
there any existing mechanism that would map `claude-sonnet-4-5` (or an alias
like `sonnet`) to a served model?

**Verdict: CONFIRM.** A Claude Code request carrying its own default model name
dies with a 404 at `Server::resolve`, before any provider call — and no alias,
default-model, or fallback mechanism exists anywhere that could save it.

---

## Finding 1 — CONFIRM: the request 404s at `Server::resolve`; nothing ever
maps Claude's model vocabulary to a served id

The wire path for Claude Code is `Server::route` → `"/v1/messages"` →
`Server::handle_messages` (in `anthropic_surface.rs`):

1. `parse_anthropic_request` parses the body.
2. `anthropic_to_chat` translates the wire format — but copies the model
   **verbatim**: `("model", JsonValue::str(request.model.as_str()))`. There is
   no model-name translation step anywhere in either build; the field rides
   through unchanged.
3. `Server::prepare_chat` calls `Server::resolve`, which matches only:
   (a) the full served id (`entry_for` over `by_id`, `:free`/`-free` variants
   included), (b) `entry.model` (the upstream's provider id, e.g.
   `qwen/qwen4-35b-a3b`), (c) the served id minus its one family prefix.
   Against a catalog of ids like `nvidia/qwen/qwen4-35b-a3b`, neither
   `claude-sonnet-4-5-20250929` nor `sonnet` matches any of the three.
4. The roster rescue (`Server::roster_entry`, 503 `model_unavailable`) only
   fires for models the bridge **served before**; a Claude name can never enter
   the roster of a provider-id catalog.
5. So the request falls to the 404 branch: `ChatFailure { status: 404,
   code: "model_not_found" }` with `unknown_model_message`, rendered by
   `handle_messages` as the Anthropic envelope `not_found_error` via
   `anthropic_status`/`anthropic_error_type`.

The test `an_unknown_model_is_a_not_found_error` (anthropic_surface.rs) pins
exactly this: 404, `"type":"not_found_error"`, and
`upstream.quiet()` — "an unknown model is refused before the provider".

Precision on "before it is ever translated": in the **Rust** build the
wire-format translation (`anthropic_to_chat`) runs before resolution, but it
passes the model through untouched — so the model name is never translated, and
the 404 precedes any provider call. In the **Go** build
(`omega/internal/bridge/anthropic.go` + `bridge.go`'s `resolve`) resolution
literally runs before `anthropicToOpenAI`. Either way the substance holds: the
request dies at model resolution with 404, and no step exists that translates
Claude's model names.

Caveat worth stating: if an operator actually configured an Anthropic account,
`entry.model` would be `claude-sonnet-4-5-20250929` and pass (b) would match
the **full** id — but the alias `sonnet` would still 404, and the stated
premise (nvidia-family catalog) rules the whole case out.

## Finding 2 — No alias / default-model / fallback mechanism exists (searched)

Exhaustive search, all negative:

- `Server::resolve` (server.rs): exactly the three matching paths above; no
  alias table, no fuzzy match.
- `CatalogEntry` (catalog.rs): fields are id/family/model/free/label/context/
  max_output/modalities/image_verdict — no alias field. `served_id` only
  guarantees exactly one family prefix; `entry_for`/`free_variants` only handle
  the `:free`/`-free` spellings.
- `omega_bridge::Config` (server.rs): bind, port, auth_token, allow_anonymous,
  state_dir, accounts, cooldown, models_policy, tunables. No default-model or
  alias field — and `bridge_for` (bridgemcp.rs), the daemon's construction
  site, has no such knob in the settings file to plumb.
- `Server::roster_entry`: rescues only previously-served ids (see Finding 1).
- `Server::annotate_upstream_model` / `UPSTREAM_MODEL_KEY`: the **reverse**
  direction — it names a provider's silent model substitution in the answer;
  it is not an inbound alias.
- Daemon-side `agents.default_model` (omega-agent-studio) exists but is
  consumed **only by client-config writers**: `apply_agent_defaults` (sets
  `provider.primary` for Crush/Zed/Codex selection), `codex_account_model_bare`,
  `goose_bridge_model`. It never reaches the bridge.
- The Claude Code writer proves the gap is structural: `write_claude`
  (clients.rs) writes only `ANTHROPIC_BASE_URL` + `ANTHROPIC_AUTH_TOKEN`
  (`CLAUDE_MANAGED_ENV_KEYS`) plus the MCP registration — no model, and no
  `ANTHROPIC_MODEL` (the channel `rust/docs/software/claude-code/behaviours.md`
  documents would work). `writers/claude.rs` states it outright: "It does not
  write a provider or a model." So an installed Claude Code still sends its
  built-in default name.
- No `sonnet`/`opus`/`haiku` alias exists anywhere in crate source — only in
  docs, fixtures, and tests.
- Prior art: `REAL-WORLD-BRIDGE-FINDINGS.md` (Finding 1, secondary) already
  recorded this gap; this note confirms it against the code.

## Finding 3 — Smallest correct fix: a per-surface default on the bridge,
consulted only by the Anthropic Messages surface

Why the fix cannot live in `Server::resolve`: resolve is client-agnostic, and a
global default/fallback there would silently serve a substitute model to any
client that typos an id or uses a foreign vocabulary — destroying the
deliberate, actionable 404 (`unknown_model_message` listing served ids, plus
the route list on the OpenAI surface). One bridge serving many clients means
the default must be scoped to the client whose vocabulary it answers.

Smallest correct fix:

1. Add one field to `omega_bridge::Config` (e.g.
   `anthropic_default_model: String`; empty = today's behaviour exactly).
2. Consult it **only** in `Server::handle_messages` (anthropic_surface.rs):
   when the asked model does not resolve and the configured default is
   non-empty, serve the configured default instead of the 404.
   `/v1/messages` is the one wire that identifies a Claude-shaped client, so
   that surface is the specific home for the per-client default. This also
   covers every name that surface sends — including Claude Code's small/fast
   model slot — not just the main one.
3. Plumb it from the daemon settings through `bridge_for` (bridgemcp.rs), the
   same way `models_policy` is plumbed.

Response side needs no new work: `openai_to_anthropic`/`StreamAnthropic` echo
`call.model`, so substituting before `prepare_chat` makes the answer name the
model that actually served — honest, and within Claude Code's tolerance.

Complement (not the fix): `write_claude` already builds the `env` block; adding
`ANTHROPIC_MODEL` from `cfg.agents.default_model` would fix daemon-installed
clients with zero bridge changes, using Claude Code's documented precedence.
But it covers only installed clients — a hand-pointed `ANTHROPIC_BASE_URL`
still 404s — so it is a convenience layer on top of the bridge-side per-surface
default, not a substitute for it.
