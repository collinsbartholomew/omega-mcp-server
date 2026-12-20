# CATALOGUE-FROM-RULES.md — capabilities the 60 rules establish that `OMEGA-CATALOGUE.md` misses

**Source:** `AGENTS.md`'s 60 rules (rules 1–59 plus 38a, across nine sections).
**Baseline:** the 13 capabilities `OMEGA-CATALOGUE.md` names — `omega-provider`,
`omega-client`, `omega-routing`, `omega-feedback`, `omega-config`, `omega-media`,
`omega-media-generation`, `omega-media-assembly`, `omega-feed`, `omega-session`,
`omega-observability`, `omega-memory`, `omega-delivery`.

**Method.** Walked every non-constraint rule and asked whether it names a domain the
thirteen do not cover. Constraint rules (6, 7, 9, 10, 22–37, 49, 50, 53, 54, 57, 58)
bind every capability and are excluded, as the catalogue itself states. A grep of
`OMEGA-CATALOGUE.md` confirms it never names *sync*, *config-recovery*, *mint*,
*roster*, *resolve*, *corpus*, *daemon-hosted*, *stdio*, *ProtectSystem/ReadWritePaths*,
or the MCP *surface* as a domain, and it cites **none** of rules 12, 13, 15, 38a, 43,
48, 52, 55, 59.

---

## A. Rule-traceable capabilities the catalogue omits

### A1. `omega-service` — the running system-tied service  *(rules 1, 3, 5, 56)*

The catalogue's `omega-delivery.install` collapses the whole runtime into one line.
Rule 1 names **three distinct units with three distinct jobs**, and rules 3/5/56 add
identity, sandboxing and startup ordering that no catalogue line carries.

**Establishing rule — rule 1:**
> "**The daemon is a system-tied service, never a session one.** It installs as
> `omega-auto-services.service` (+ `-sync.timer` + `-config-recovery.service`), not a
> user unit and not a tmux/session process."

| Category | Subs | Rule |
| --- | --- | --- |
| `omega-service-daemon` | the system-tied `run` unit; never root; `User=`/`Group=` resolved from the installing operator | 1, 5 |
| `omega-service-sync` | the periodic model-sync cycle (`-sync.timer` → `once`); the cycle lock | 1, 3 |
| `omega-service-config-recovery` | the `-config-recovery.service` unit | 1 |
| `omega-service-identity` | unit identity — **rule 5:** "The binary must never run as root while managing the operator's files." | 5 |
| `omega-service-sandbox` | `ProtectSystem=full`, `ReadWritePaths` naming only the tool's own state — **rule 56** | 56 |
| `omega-service-startup` | atomic swap, bridge binds **before** the cycle lock, second daemon fails fast — **rule 3** | 3 |

**Both readings.** (a) A new capability `omega-service` — the *running* service
topology, distinct from `omega-delivery` which is about *shipping the artifact*.
(b) Missing categories/subs under `omega-delivery.install`. Grounded in
`omega/internal/installer/plan_linux.go`.

### A2. `omega-mcp-surface` — the daemon-hosted MCP/plugin surface  *(rules 59, 51)*

The catalogue has MCP only as a **config toggle** (`omega-config.mcp`). It never names
the **surface itself** — the long-lived, daemon-hosted instance every client joins, and
the stdio fallback. Rule 59 is entirely uncited.

**Establishing rule — rule 59:**
> "**The MCP surface is daemon-hosted, and a client-launched instance serves its own
> stdio.** The daemon binds the MCP port and hosts the one instance for its whole life,
> so every client's `bridge mcp` joins a long-lived surface instead of starting one
> that dies with its launcher…"

| Category | Subs | Rule |
| --- | --- | --- |
| `omega-mcp-surface-hosting` | daemon binds the MCP port; one instance for the daemon's whole life | 59 |
| `omega-mcp-surface-stdio` | client-launched instance serves the launcher's stdin/stdout beside its TCP accept loop | 59 |
| `omega-mcp-surface-join` | every client's `bridge mcp` joins the shared instance | 59 |
| `omega-mcp-surface-tools` | the tools the surface serves | 51, 59 |

**Both readings.** (a) A new capability `omega-mcp-surface`. (b) A `hosting`/`lifecycle`
category under `omega-config.mcp`. Grounded in `bridgemcp.rs` and
`PLUGIN-MCP-SURFACE.md`.

### A3. `omega-status-corpus` — the research knowledge base  *(rule 51)*

The catalogue cites rule 51 twice but never names the **corpus** rule 51 is about.

**Establishing rule — rule 51:**
> "**The status corpus exists to serve the operator, not the archive.** … **A status that
> is documented but not reachable from that surface is an unfinished requirement.**"

| Category | Subs | Rule |
| --- | --- | --- |
| `omega-status-corpus-provider` | `rust/docs/providers/**` (100 families) | 51 |
| `omega-status-corpus-software` | `rust/docs/software/**` (42 clients) | 51 |
| `omega-status-corpus-synthesis` | `SOFTWARE-REPAIR-SURFACE.md`, the recovery registry | 51, 52 |
| `omega-status-corpus-reachability` | every documented status must be reachable from the central surface | 51 |

**Both readings.** (a) A new capability `omega-status-corpus`. (b) The corpus is the
evidence behind `omega-provider.status` and `omega-client.failure`.

### A4. `omega-routing` is missing its roster / resolution / request-lifecycle categories  *(rules 12, 13)*

The catalogue's `omega-routing` has only `limits`, `surfaces`, `catalog`. It cites
neither rule 12 nor 13. (`OMEGA-TAXONOMY.md` *does* carry
`omega-routing.request-lifecycle`, so the catalogue dropped a category the taxonomy kept.)

**Rule 12:** "A model the bridge has served before is 'known but not served right now'
(a retryable 503), and only a never-served model is a 404 with the closest served ids."
**Rule 13:** "The served id carries exactly one family prefix; `Model` keeps the full id
the provider accepts… Resolution accepts the full served id and the upstream's full
provider id."

| Category | Subs | Rule |
| --- | --- | --- |
| `omega-routing-roster` | `SeenAt`/`mergeRoster`; known-but-unserved → retryable 503; never-served → 404 + closest ids | 12 |
| `omega-routing-model-resolution` | served-id shape; the two resolve passes; collapsed-segment → 404 | 13 |
| `omega-routing-request-lifecycle` | prepare, payload-preflight, resolve-model, route, relay, queue | 12, 13, 16 |

---

## B. Rules that name a capability *or* a sub — both readings

### B1. Bridge auth / token minting  *(rule 55 — uncited)*
"**The bridge is on by default, and its token is minted, not demanded.** … the settings
loader mints a random one and pins it in the settings file on first load."
**Readings.** (a) A sub `bridge-auth`/`bridge-bootstrap` under `omega-config` or
`omega-routing`. (b) A small capability of its own. Read as a **sub**.

### B2. Actionable error messages  *(rule 43 — uncited)*
"**Every error message names the real cause.** A 'no eligible account' answer that does
not say which account, which limit and until when is a defect."
**Readings.** (a) A sub of `omega-feedback` — which currently has **no rule source at
all**, so rule 43 would be its first warrant. (b) A sub of `omega-provider.status.explanation`.

### B3. Process rule — not a shipped-software capability  *(rule 48)*
"**Follow every prompt, one by one, and check each against the current scope.**"
A project-record rule; **do not add as a capability**. Noted only.

---

## D. Rules the catalogue does not cite but whose content it already covers

- **Rule 15** → already `omega-provider.api.credential-placement`.
- **Rule 38a** → already `omega-provider.model.registration-gate`.
- **Rule 52** → already `omega-client.failure.evidence-preservation`.

*Citation* gaps, not capability gaps.

---

## What could not be determined

1. Capability-vs-sub is genuinely ambiguous for rules 55, 43, 51, 1/3/5 — both readings given.
2. `omega-media-generation` and `omega-media-assembly` are already in the catalogue and
   flagged there as open questions; no ruling made on whether they should ship.
3. **`omega-feed` (catalogue 9) is not rule-traceable** — no rule names the key-pool/feed
   as a distinct domain. Noted for completeness.
