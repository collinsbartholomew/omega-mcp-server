# PROVIDER-STATUS-ARCHITECTURE.md — where per-provider status behaviour lives, and the path from an upstream answer to the operator

**Status:** design document. No source file edited, no cargo run, no service touched. Pure source reading plus the corpus.
**Date:** 2026-12-17 · **Author:** the special agent for architecture and the provider status path.
**Companion:** `ADAPTER-BUILD-TRACKER.md` owns the software half (the 20-client adapter build) and records the operator's two-vocabulary distinction. This document owns the provider half underneath it: the architecture of the status path itself.
**Citation rule (learned the hard way — DISPUTED.MD D-010 and D-016):** cite the **symbol and the behaviour**, never a line number. A line number is a claim about a file's history; the fleet edits these files continuously, so a citation that was true when written is stale by the time it is read. Every citation below is `file — symbol`.

**The operator's instruction this answers:**

> "verify the 100+ providers' implementations … all the provider specific instructions i gave and the implementation of the statuscodes with better info feeding and handling to prevent crashes or agent interruptio[n] unless it is a provider hard blocking like subscription … the statuses are for the providers and the runtime blocks and software specific crashes and errors are for the softwares"

---

## 0. The distinction, and the vocabularies that exist today

The operator drew one line:

| | **Provider** | **Software** |
| --- | --- | --- |
| Vocabulary | **Status codes** | **Runtime blocks, crashes, errors** |
| Hard block means | Subscription, plan, spend limit, revoked key | Corrupted config, destroyed evidence, GUI-only install, a held lock |
| Right verb | Tell the operator exactly what to change and where; never bench for a condition a wait would clear; never interrupt the calling agent | Detect, snapshot, repair in place where evidence is preserved; report the exact action otherwise |

The software side already has the architecture that line asks for: `recovery/registry.rs — FailureClass / Verb / Posture::{Report, Auto}` gives every software failure a class, a repair verb (or the honest absence of one), and a posture; `recovery/mcp.rs — Recovery` is the read-only MCP tool that answers "what is broken, what was repaired, and what the operator must do." The vocabulary is complete, the surface exists, the contract is `RECOVERY-REGISTRY-DESIGN.md`.

The provider side has **three vocabularies and no surface**:

1. **Bridge relay path** — `omega-bridge/src/upstream.rs — LimitScope {None, Account, Model}`, decided by `limit_scope(status)` and `limit_scope_with_body(status, body)`; `is_provider_trouble(status)` (`matches!(status, 500 | 502 | 503 | 504)`) picks the short stand-down; `is_auth_failure(body, status)` (`(401..=403)` plus the `is_auth_label` substring matcher over the envelope's `code`/`type`) picks the account scope. This vocabulary answers **what to bench**, not **what happened**.
2. **Daemon probe path** — `omega-autosvc/src/service.rs — ProbeResult {Ok, Dead, Auth, NotRouted, Transient, Overloaded}` from `do_probe_once` / `classify_gen_ai`, and `probeshape.rs — Liveness {Serves, NotServing, RateLimited, Rejected, Unknown}` with `Liveness::is_benched()`, consumed as `ModelListFailure {verdict, detail, retry_after}`. A **second, different** vocabulary for the same upstream answers.
3. **The corpus** — `PROVIDER-BEHAVIOUR-MATRIX.md` verdict labels (`LIES`, `TRUTHFUL-200`, `DEAD`, `RETRYABLE`, `TERMINAL`, `OPERATOR`, `NE`) and the per-family `rust/docs/providers/<FAMILY>/status-codes.md` tables, which already carry the operator's distinction per row ("Error (PERMANENT REJECTION)" vs "TRANSIENT OVERLOAD", plus the fix and the cited doc URL). **Markdown. No code reads it.**

None of the three has **hard block vs retryable** as a first-class concept. That absence is the whole of this document's subject.

---

## 1. The provider status path as it stands (verified against the current tree)

### 1.1 The relay path (per client request)

`omega-bridge/src/server.rs — Server::forward_chat` is the decision loop:

1. For each eligible account (`eligible_accounts`, least-used first): `upstream.rs — post(url, body, headers, stream, budget)` with `tunables.call_timeout` bounding buffered calls.
2. Transport failure → `bench_scope(pair, LimitScope::Model, tunables.overload_bench)` → rotate (`BRIDGE-CONTRACT.md §4`: a bench is scoped to the pair, never the account).
3. Status → scope: buffered bodies go through `limit_scope_with_body(status, bytes)`; **streams go through `limit_scope(status)` only** — a stream's body is never classified.
4. The **body-gating flaw**: `limit_scope_with_body` consults the body *only where the bare table says `None`*. Every status the table decides — 429 → `Model`, 402 → `Account` (via the `401..=403` arm of `is_auth_failure`), ≥500 → `Model` — is decided **without ever reading the body or the headers**.
5. Silent 200 defence: a 2xx with no completion (`upstream.rs — carries_completion`) benches the pair for the short stand-down and answers `SILENT_UPSTREAM_STATUS` (502) — the lying-health-answer defence, code-only.
6. Scope `Account|Model` → bench (`short_stand_down(retry_after, overload_bench)` for provider trouble; `throttle_gate(retry_after, throttle_gate)` for a pair-scoped, time-cleared 429 — a gate, not a window; `cooldown` for every other limit), log to **`eprintln!`**, rotate on. Account scope sets `limited`.
7. After the loop: a `last` provider answer is relayed with the widest `Retry-After` (`set_retry_after`); `limited` → bridge-owned 429 (`limit_message`); nothing answered → bridge-owned 503 (`unavailable_message` over `ineligible_reasons`, the §4 shape: *account, until-time, (provider limit) / (model limit)*).
8. **The rate-limit queue** (2026-12-17): when the walk ends with only pair-scoped, time-cleared 429s, the request is *held* for the earliest gate rather than failed — bounded by `limit_queue` (the deadline), `limit_queue_capacity` (how many requests may wait at once; past it the rotation path answers at once, which is what the bridge always did) and `limit_queue_retries` (the re-offer bound, so a provider that keeps refusing cannot make the bridge burn unbounded calls — rule 16). A gate that does not fit the deadline (a stated `Retry-After` longer than the budget) is never waited: its answer relays with the provider's own hint. A hard block never queues: it returns before the queue arm sees it. `WalkOutcome::Served` ends the loop early and unchanged.

### 1.2 The probe path (daemon cycle)

`service.rs — do_probe_once`: 401/403 → `Auth`; 404/410 → `NotRouted`; 400/405/422 → `Dead` (after one `bump_max_tokens` retry); **429 → `record_limit(model, "rate")` + `Transient`**; **402 → `record_limit(model, "balance")` + `Dead`**; 503 → `Overloaded` (counted, waited out per rule 42); 5xx → `Transient`. The catalog leg goes through `probeshape.rs — classify_liveness(row, status, body)` over the shipped `provider-probes.json` rows (`liveness_is_health_answer` for githubmodels/hyperbolic, `rate_limit_before_auth` for qianfan), overridable by the operator via `ProbeShapes::override_with_settings`.

**The two brains disagree about the same answers.** The bridge files a 402 as Account-scope ("the key cannot get past it"); the daemon files it as `Dead` at model scope. The bridge files AI21's missing-credential 400 as Account (the body-consult arm of `limit_scope_with_body` — the one place a family's undocumented status changes the verdict); the daemon files a 400 as `Dead`. A spend-cap 429 is `Transient` ("wait it out", rule 42) to the daemon and a 30 s pair bench to the bridge — while the corpus says it is permanent until the month rolls over.

### 1.3 Where per-provider knowledge lives today

| Home | Shape | Reachable by the bridge? |
| --- | --- | --- |
| `rust/docs/providers/<FAMILY>/{status-codes,messages,behaviours}.md` + `PROVIDER-BEHAVIOUR-MATRIX.md` | prose tables with verdict labels, fixes, destinations, cited URLs | **No — human-only** |
| `omega-autosvc/provider-probes.json` via `probeshape.rs — SHIPPED_PROBE_SHAPES` (`include_str!`), `FamilyProbe` rows, `override_with_settings` | machine-readable, operator-overridable | **No — daemon-only** |
| `omega-settings — Family` fields: `free_marker`, `models` (per-family policy), `tier_url`, `health_caveat` (prose), `auth` (bearer/header/query/signature/basic/none), `api_key_header`, `extra_headers` | machine-readable settings data | **Partially — see §2** |
| `omega-bridge/src/catalog.rs — FREE_MARKERS` table + `free_marker(family)` + `FreeMarker::from_name` | in-bridge data table; `from_name` **takes a settings row unchanged** | Yes (it is in the bridge) — but nothing feeds it a row: the `Family.free_marker` doc comment says so plainly ("no binary reads this row today") |
| `omega-bridge/src/upstream.rs — limit_scope` + `is_auth_label` | in-bridge code table | Yes — generic, not per-family |

### 1.4 The data channels that already reach the bridge

The seam is narrower than its reputation. `omega-bridge` deliberately imports no settings crate (hermetic: std + ureq; `omega-feed` imports the bridge for its HTTP reader, so a settings dependency would drag the YAML stack into the feed too). **But the bridge already receives per-provider data**, through two construction sites:

- `omega-cmd-auto-services/src/main.rs — bridge_account` / `bridge_runtime`: builds `omega_bridge::Account {id, family, base_url, key, free_suffix, api_key_header, extra_headers}` and `Config {bind, port, auth_token, allow_anonymous, state_dir, accounts, cooldown, tunables}` from the daemon's settings view. `Account.extra_headers` exists *precisely* so family behaviour ("AgentRouter's `/v1/models` only answers to the Claude Code wire-image headers") rides "as settings data rather than as a table in a consumer's source."
- `omega-autosvc/src/bridgemcp.rs — bridge_for`: builds a **second, separate** `omega_bridge::Server` from the same config fields, for the MCP `list_models`/`chat` tools.
- `main.rs — bridge_tunables`: the thirteen operator knobs (`call_timeout`, `warmup_budget`, `overload_bench`, `throttle_gate`, `limit_queue`, `limit_queue_capacity`, `limit_queue_retries`, `accept_poll`, `max_connections`, `read_timeout`, `write_timeout`, `roster_ttl`, `models_timeout`), plus `Config::models_policy` — the resolved `bridge.models` the catalog fold applies per entry (it used to assume `"all"` under a NAMED GAP).

**The two-brains fact.** The daemon runs two bridge `Server` instances: the serving one (`DaemonSurfaces::bridge` → `cli.rs — start_bridge` → `BridgeRuntime::{refresh_catalog, serve}` on the `omega-bridge` thread) and the MCP-tools one (`bridgemcp.rs — bridge_for`, called from `start_mcp_surface`'s runtime builder). Bench/rotation state (`AccountState::model_benches`) is **per-instance, in-memory**; only the persisted state files under `state_dir` are shared. An agent chatting through the MCP `chat` tool experiences a rotation state the HTTP bridge does not see, and a hard block recorded by one instance is invisible to the other. Any operator-truth design must either share the serving handle or persist the record — §4.4 does both.

---

## 2. Q1 — Where should per-provider status behaviour live, and can it reach `omega-bridge`?

**Plainly: the settings *crate* can never reach the bridge, and should not. Per-provider status *data* can reach it today, through the channel that already carries `extra_headers` and `free_suffix` — and the bridge's own `FreeMarker::from_name` proves the half-built door: it accepts a settings row unchanged; nobody hands it one.**

The options, weighed:

**(a) The bridge imports `omega-settings`.** Rejected. It breaks the bridge's hermeticity (159+ tests run against loopback with no settings tree), drags the YAML/decode stack into `omega-feed` (which imports the bridge for `http::read_request`), and inverts the port's direction: settings is the daemon's view of the world, the bridge is a library the daemon feeds. This is the option the seam exists to prevent.

**(b) A trait the bridge defines, settings/cmd implements** (`trait FamilyStatusPolicy { fn verdict(&self, obs: &Observation) -> Option<Verdict>; }`, `Config` holds `Arc<dyn FamilyStatusPolicy>`). Weighed seriously; **rejected as the primary mechanism**, for five reasons:
1. It puts arbitrary code execution on the per-answer hot path — a slow or panicking implementation stalls or unwinds rotation, and the bridge's contract (§11: a panic is contained, never fatal) would have to guard a *caller-supplied* callback per response.
2. Hermetic testability degrades: every bridge test that exercises a verdict needs a mock implementation; today's table tests are pure functions of `(status, body)`.
3. Rule 39 is normative: *"Providers and models are data, not code."* A trait impl is code. The operator cannot answer "what will the tool do on Anthropic's spend cap?" by reading the settings file — only by reading Rust in the cmd crate. The question this whole audit exists to make answerable becomes unanswerable again.
4. It buys generality the corpus does not need: **every per-family status fact in 100 families' documentation is expressible as a match over (status, header presence, body label) → (kind, scope, reason, action, destination)**. No computation, no signing, no I/O. (`Family.auth` already proves the point for the one fact that looked like behaviour — signature schemes are an *enumerated datum*, not a trait.)
5. Inspectability is the product: rule 51's surface must serve action+destination text. That text lives in data rows sourced from the corpus; a trait hides it behind an impl.

**(c) Data rows through `Config` — the option I would defend.** Settings owns the rows (shipped defaults seeded the way `defaults.rs — PROVIDER_SEEDS` seeds the 100 families, operator-overridable the way `ProbeShapes::override_with_settings` overrides probe rows); the cmd crate passes them to the bridge as plain data in `omega_bridge::Config` (a new `family_rules: Vec<FamilyStatusRule>` field, the rule type **defined in the bridge**); the bridge owns the decision algorithm and consults the rows before its generic table. Properties: the bridge keeps zero settings imports; the rows are inspectable in the settings file, countable by a pin test (the `PROVIDER_SEEDS` pattern — D-012 claim 8 counted exactly 100), overridable by the operator, and **one source of truth feeding three consumers** (bridge relay, daemon probe path, MCP status tool). The same rows retire `FREE_MARKERS` (M1's seam closes by feeding `FreeMarker::from_name` a row instead of a table) and give the corpus's `RETRYABLE/TERMINAL/OPERATOR` labels a machine form.

**(d) Extend the in-bridge embedded table** (the `FREE_MARKERS` / `provider-probes.json` pattern, copied into `omega-bridge`). Rejected as the *home* for status rules: not operator-overridable without a rebuild, a second copy of the corpus (the exact drift that produced M1 — a settings row whose doc comment claims a consumer that does not exist), and uncountable against the 100-family inventory. Embedded data is right for **shipped defaults** (versioned with the binary); settings is right for **the row an operator can change**.

**The smallest change that opens the seam** (option c, concretely):
1. `omega-bridge` gains one data type and one pure function: `FamilyStatusRule` + `classify(observation, rows) -> Verdict` (shapes in §3.3). No dependency, no trait, no I/O.
2. `omega_bridge::Config` gains `family_rules: Vec<FamilyStatusRule>` (default empty → today's behaviour exactly).
3. `omega-settings — Family` gains the status-rule fields (or a sibling `status_rules` section); `defaults.rs` seeds the rows the corpus establishes for the shipped families; `validate.rs` checks the match/then vocabulary.
4. **Both** construction sites pass the rows: `main.rs — bridge_runtime` and `bridgemcp.rs — bridge_for`. (Miss the second and the two brains diverge again — §1.4.)
5. `forward_chat` consults `classify` before `limit_scope_with_body`, on **every non-2xx**, not only where the table says `None` (§3.2).

That is one struct, one match, two wiring lines, and a settings section. It is the smallest change that makes the corpus's facts reachable by the code that acts on them — and it is the same shape the `extra_headers` precedent already runs.

---

## 3. Q2 — Is the current generic table the right shape at all?

**The table is right as a default and wrong as the whole design. It answers one question (what to bench) with an input (status, sometimes body) that cannot carry the facts the corpus documents (what happened, what the operator must do, whether waiting clears it).**

### 3.1 What the table answers well

`limit_scope` encodes truths that hold across providers: a transport failure is account-scope; a credential refusal is account-scope; a rate limit is per-model (rule 14/41 — "benching the account instead was the bug that made one busy model put the whole family offline"); 404/410/423 are pair-scope; ≥500 including 529 is the pair's queue depth. `is_provider_trouble` + `short_stand_down` implement rule 42 (waited out, not propagated). `is_auth_label`'s substring matcher carries the documented envelopes (AI21's undocumented 400, Helicone's `code`-as-status, ZenMux's dual-header family). As a **default classifier with a body-consult escape hatch**, it is good design and should survive.

### 3.2 What it cannot carry — four documented misclassifications in the current tree

Each is a corpus fact the status-only (or status-gated-body) input cannot express, verified against both sides this session:

1. **OpenRouter's transient 402 is benched at account scope for the full cooldown.** `OPENROUTER/status-codes.md` splits 402 by `error.metadata.limit_source`: `openrouter_in_flight_budget` → **TRANSIENT**, carries `Retry-After`, pair-level; `openrouter_credits` → add credits (permanent); "a 402 without the header is not a wait-and-retry case." The current code: `is_auth_failure`'s `(401..=403)` arm makes **every** 402 Account-scope, and `upstream.rs — limit_scope`'s comment asserts the premise ("Every provider that uses the status means something the account cannot get past") — a premise OpenRouter's own documentation falsifies. One busy in-flight-budget request therefore darkens the whole family for `cooldown` — the precise bug class rules 14/41 exist to prevent. The body (which carries `limit_source`) and the header (whose *presence* is the discriminator) are never read for a 402.
2. **Anthropic's spend-cap 429 is benched for 30 s and offered again, forever.** `ANTHROPIC/status-codes.md`: a 429 carrying `error.details.error_code = enforced_spend_limit_reached` with **no `retry-after`** is "the one 429 that is not overload — PERMANENT REJECTION until access resumes at 00:00 UTC on the first day of the next month… **Do not bench the route.** Pause work or move to a higher tier." The current code: 429 → `Model` bench for `cooldown` (30 s) → rotation re-offers the pair → the Anthropic SDK's *automatic retries* fail until the month rolls (the corpus says so) → **the agent's session burns on a loop the tool knows is futile**. The discriminator is a body field on a status the table decides before the body is read.
3. **Anthropic's org/workspace spend-limit 400 is passed through as a caller error.** Same corpus row: a 400 whose message is "You have reached your specified API usage limits…" (org) / "…workspace API usage limits…" (workspace) means *raise or remove the spend limit* — an operator action. The table files 400 as `None` ("the caller's to fix") and `forward_chat` relays it untouched, so the agent "fixes" a well-formed request and resends it into the same wall. An interruption loop shaped like a validation error.
4. **Venice's x402 401 is reported as a credential problem.** `VENICE/status-codes.md`: on the x402 path a 401 is a **signed-message** problem (nonce reused, or older than five minutes) — "sign a new message with a fresh nonce" — not a key problem. `is_auth_failure` files every 401 Account-scope, and the §4 message says "(provider limit)" on the key. Rule 43 ("every error message names the real cause") is violated by the vocabulary, not by the message formatting.

And one boundary to **name so nobody "fixes" it later**: `NANOGPT/status-codes.md` — a stream that fails mid-flight keeps 200 and carries an error frame with `finish_reason: "error"`. Classification happens **before relay**; once bytes are on the wire they are the provider's truth (rule 17). The classifier's reach is the pre-relay answer, by design. *(Correction, Part II §9.3: this boundary is real for the client-facing relay only. The tool's learning — record, bench, operator surface — must see mid-stream failures via the record-only frame tap; Part I setting this aside as a pure boundary was the blind spot the operator's payload-shape clarification exposed.)*

### 3.3 The input and output shapes the design needs

The table's *shape* (a default plus refinements) survives; its *input* and *output* do not.

**Input — an `Observation`, not a `(status, body)` pair.** The corpus's facts ride on all three channels: Anthropic's spend cap is identified by the **absence** of `retry-after`; OpenRouter's in-flight budget by its **presence** plus `limit_source`; NanoGPT reclassifies from a **reason header**; Qianfan's pre-auth 429 arrives in a gateway envelope with no `error` object at all. `retry_after_from` already reads headers for the bench arithmetic — the classifier simply never sees them:

```text
Observation { family, status, headers, body }        // assembled once in forward_chat
```

**Output — a `Verdict` with a kind axis beside the scope axis.** `LimitScope` stays (it is the bench vocabulary and the contract is built on it); the design adds what was always missing:

```text
Verdict {
    scope:  LimitScope,              // existing: None | Account | Model  (bench mechanics)
    kind:   FailureKind,             // NEW:     Retryable | ProviderTrouble | HardBlock(reason) | CallerError | Silent200
    reason: Option<ReasonCode>,      // NEW:     spend_cap | org_spend_limit | credits_exhausted | key_revoked | nonce_expired | …
}
```

`FailureKind` is not a new taxonomy invented here — it is the corpus's own verdict labels (`RETRYABLE / TERMINAL / OPERATOR`) made machine-readable, and it collapses distinctions the code already special-cases in prose (provider trouble vs limit; silent 200; AI21's body-consult) into one axis. The **kind**, not the status, then drives: bench length and re-offer policy (§4.2), the envelope's shape (§4.3), and the operator record (§4.4).

**The per-family rows** (settings data, option (c) of §2) refine the default per family, in a match language small enough to audit:

```text
FamilyStatusRule {
    family:  String,                       // "anthropic"
    when: {
        status:         Option<u16>,       // exact, or omit = any
        error_code:     Option<String>,    // substring of error.details.error_code / error.code / envelope "code"
        message:        Option<String>,    // substring of error.message
        header_present: Option<String>,    // e.g. "retry-after" — matches on presence; a companion flag matches absence
    },
    then: {
        kind:        Retryable | HardBlock | CallerError | ProviderTrouble,
        scope:       None | Pair | Account,
        reason:      String,               // machine code
        action:      String,               // operator text, verbatim from the corpus row: "raise or remove the spend limit"
        destination: String,               // where: the corpus-cited console/doc URL
    },
}
```

Matching order: **family rows first, generic table second, silent-200 defence unchanged** — and rows are consulted on **every non-2xx**, fixing the body-gating flaw (§3.2's four misclassifications are all statuses the table decided before the body was read). A family with no rows behaves exactly as today; the 100-family pin test (the `PROVIDER_SEEDS` pattern) keeps the shipped row count honest.

---

## 4. Q3 — The correct shape for "tell the operator the truth instead of interrupting them"

Two audiences, two channels, one verdict. The agent gets an answer it must not misread; the operator gets an action with a destination. The design walks one upstream answer through both.

### 4.1 Decision flow

```text
upstream answer
  → forward_chat assembles Observation {family, status, headers, body}
  → classify(observation, family_rules) → Verdict {scope, kind, reason}
       family rows first · generic table second · silent-200 unchanged
  → kind decides three things, in three places:
       (1) routing consequence   — bridge, bench_scope / blocked record
       (2) client answer         — bridge message layer
       (3) operator record       — daemon structured log + persisted record
```

### 4.2 Routing consequence — the bridge

- **Retryable / ProviderTrouble** — unchanged, and this is the "never interrupt" half of the operator's line: rotate (`eligible_accounts`), bench the pair (`bench_scope`, `short_stand_down` with the provider's own `Retry-After`), wait it out (rules 41/42). The client is answered with the relayed provider truth only when every account answered (`last`) — which is rule 17, and is not an interruption.
- **HardBlock** — the corpus's guidance is uniform in shape and opposite in mechanism to a bench: Anthropic's spend cap says *"Do not bench the route"*; OpenRouter's credits say *"add credits"*; Hunyuan's `ServiceNotActivated` says *"activate the service in the console."* A 30 s bench-retry loop is a lie about recoverability. So a HardBlock verdict writes a **blocked record** (pair- or account-scope, carrying `reason`) that keeps the pair/account out of rotation **until it is proven clear** — a 2xx completion on the pair, or the operator acting outside the tool — with no short-cycle re-offer. Mechanically this is the existing bench map with a long expiry plus the reason attached; the persisted form (§4.4) is what makes it survive a restart and become visible to the status surface.
- **CallerError** — unchanged: relay untouched, bench nothing (rule 16: never burn a provider call on a request the bridge can reject itself; the body-gating fix does not weaken this — a family row may only re-classify a 400 that *matches a documented spend-limit shape*, never a malformed-body 400).

### 4.3 Client answer — the bridge message layer

- A **retryable** condition keeps today's shapes: the relayed provider answer, or the bridge-owned 429 with `Retry-After` (`limit_message`), or the 503 "known but not served right now" (rule 12, contract §2).
- A **HardBlock** must not wear a retryable shape. The bridge-owned answer is a 503 (contract §2's roster semantics: known-but-not-served) whose message extends the §4/§43 shape with the action and the destination — `model <id>: <account> is hard-blocked (<reason>): <action> — <destination>` — plus structured envelope fields (`omega_kind: "hard_block"`, `omega_reason`, `omega_action`, `omega_destination`) that a well-behaved client runtime can read to **stop retrying and page a human**. **No `Retry-After` header**: there is nothing to wait for (Anthropic's own spend-cap 429 carries none; OpenRouter's docs say a headerless 402 "is not a wait-and-retry case"). A relayed provider answer stays pure (rule 17) — the provider's words are the truth — but the daemon has already recorded the verdict (§4.4), so the truth reaches the operator even when the agent only sees the relay.
- The **kind drives the message, never the status**: this is the structural fix for "a spend-cap 429 looks exactly like a rate limit." Two 429s, two answers, because the verdicts differ.

### 4.4 Operator answer — daemon record + the status surface

- **Structured record, not `eprintln!`.** Today every rotation switch is journal text (`forward_chat`'s `eprintln!` arms — finding M18) that no tool can consume. A HardBlock verdict must produce a structured record (family, account, model, reason, action, destination, timestamp) — via the daemon's `Logger` with `Attr`s where the daemon observes it, and **persisted under `state_dir`** beside `PersistedAccount`/`PersistedModel` where the bridge observes it. Persistence is what makes the record survive the restart that §5-H1 otherwise forces, and what lets both bridge instances read it.
- **The status surface — the missing ninth tool.** The MCP surface registers eight tools (`bridgemcp.rs — mcp_runtime`, pinned by `EXPECTED_TOOLS`): progress_read, progress_append, context_status, memory_search, recovery, list_models, chat, plugin_install. `recovery` is the software half's "what is broken and what the operator must do." **The provider half has no counterpart** — when Anthropic hits a spend cap, the operator's agent asks the surface "what is wrong?" and gets nothing; rule 51 is explicit: *"A status that is documented but not reachable from that surface is an unfinished requirement."* The design adds **`provider_status`** (ninth tool, read-only by the same construction as `recovery`): benched/blocked state per family and account, each with `reason`, `action`, `destination` — the action/destination text sourced from the same settings rows the bridge classified with, so the surface and the router can never disagree.
- **The two-brains prerequisite.** The tool must read the **serving** bridge's state. Today `start_mcp_surface(cfg, logger)` builds its own `Server` via `bridge_for(cfg)` (§1.4), so a freshly-built instance's empty bench map would answer. Either `DaemonSurfaces::bridge`'s handle is passed into the MCP runtime (one instance, one truth — also stops the duplicate catalog fetches), or the tool reads the persisted blocked records (§4.4) which both instances share. The design recommends **both**: the handle for live benches, the persisted record for durability and for the standalone `bridge mcp` fallback.

### 4.5 Where each decision is made (the table the mandate asks for)

| Decision | Made by | Input | Output |
| --- | --- | --- | --- |
| What happened (kind, reason) | bridge `classify` — family rows, then generic table | `Observation` | `Verdict` |
| What to bench, for how long, re-offer or not | bridge `bench_scope` / blocked record | `Verdict.scope/kind` | bench map + persisted record |
| What the agent sees | bridge message layer (relay stays pure per rule 17) | `Verdict.kind` + reasons | envelope + message (+ structured fields on HardBlock) |
| What the operator is told to do, and where | settings rows (action/destination text, corpus-sourced) | `Verdict.reason` | status surface + structured log |
| Whether software repair is warranted | recovery registry — **unchanged; provider verdicts never enter it** | software FailureClasses | Verb/Posture |
| The rows themselves | settings (shipped defaults seeded from the corpus; operator overrides) | `rust/docs/providers/<FAMILY>/status-codes.md` rows | `FamilyStatusRule` |

The last row is the corpus-to-code pipe this whole design exists to open: **benoit's family-by-family audit produces rows; the rows are data; the bridge, the daemon and the surface all read the same data.** The audit stops being a document exercise and becomes the inventory the tool runs on.

---

## 5. Q4 — Every path in the current code that could crash, or take the calling agent's session down

Swept this session against `omega-bridge/src/*` and `omega-autosvc/src/bridgemcp.rs` (symbols cited; the sweep excluded `#[cfg(test)]` code).

### 5.1 Contained today — verified, listed so nobody re-audits them

1. **Accept loop** (`server.rs — Server::run`): `accept` itself wrapped in `catch_unwind` (a refused thread spawn cannot silence the port); `WouldBlock` → `accept_poll` sleep; any other accept error logged, loop continues; a failed per-connection spawn is logged and the loop serves on.
2. **Per connection**: `catch_unwind` around `handle()`; `InFlightGuard` releases the slot even on panic; `max_connections` cap answered with a terminal 503 + `Retry-After: 1` (the head says `close` — the client never waits for a second answer).
3. **Locks**: the bridge uses poison-recovering `read_guard`/`write_guard` throughout; contract §11 ("no lock is ever unwrapped in the request path") holds — the sweep found **zero** `.unwrap()` on bridge lock paths.
4. **Parsing bounds**: `http.rs — read_request` caps (`MAX_HEADER_LINE` 8 KiB, `MAX_HEADERS` 100, head timeout); buffered bodies capped at `MAX_BUFFERED_BODY` (32 MiB); ureq runs with `http_status_as_error(false)` (a non-2xx never panics); buffered calls bounded by `timeout_global(call_timeout)`; the streaming agent bounds connect (10 s) and response head (120 s).
5. **MCP surface** (`bridgemcp.rs`): frames capped at `omega_mcp::server::MAX_FRAME` (1 MiB) with a named refusal (`oversized_frame`), pinned by tests; an oversized frame is refused and the connection closed **without draining** (the comment names the hang it avoids); `serve_mcp` wraps each connection in `catch_unwind`; `serve_launcher_stdio` ignores write errors (`let _ =`) so a client that closes stdout cannot crash the daemon thread; `join_instance` treats a timeout as "the instance is thinking" and any other transport error as `fail()` — a named stderr message and exit 1, **not a hang** — so a daemon restart surfaces to joining clients as a clear disconnect.
6. **The single `expect` outside bridge tests**: `http.rs — write_head`'s `stream.take().expect("stream present")` — guarded by one-write-per-response call discipline and contained by the per-connection `catch_unwind` (review finding N3; still true).

### 5.2 Remaining hazards — named, with severity and fix direction

- **H1 — Shutdown join chain (restart during a live stream).** `cli.rs — StartedBridge::stop` joins the `omega-bridge` thread, which is inside `Server::run`'s `thread::scope` — and a scope **joins every connection thread**. SSE streams are unbounded by design ("a stream runs exactly as long as the model keeps producing tokens"), and `stop()` documents "a connection already being handled runs to completion." The unit carries `MemoryMax`/`MemoryHigh`/`TasksMax` but **no `TimeoutStopSec`**, and the host caps stops at 8 s (`PRODUCTION-SCENARIOS.md` L-27/R-18). So a restart landing during a long stream hangs the stop past the cap → SIGKILL → the bridge port is down through the kill window and in-flight agent sessions die with it. Rule 3's "restart in under 5 seconds" is unachievable under this chain. **Fix direction:** a stop-aware stream relay (the chunk loop checks the `stopped` flag between chunks and drops the upstream reader), or an explicit `TimeoutStopSec` with the kill accepted and documented. Severity: high at deploy time, invisible until it bites.
- **H2 — The launcher's stdio is single-threaded and synchronous.** `serve_launcher_stdio` dispatches frames in one loop; an MCP `chat` call that streams from a wedged provider pins the launcher's **entire connection** — no other tool is answered until it returns. Buffered chat is bounded by `call_timeout`; a stream is not. A client with its own request timeout survives; one without hangs. **Fix direction:** a per-request deadline on the MCP `chat` tool, or dispatch on a scoped thread with the frame loop staying responsive. Severity: medium (client-side mitigation exists, the tool has none).
- **H3 — The in-flight cap is load-then-act.** `in_flight.load()` precedes the spawn; a burst can exceed `max_connections` by the race width. It degrades gracefully (the extra connections are served, not refused), so this is a bound-softness note, not a crash path. Severity: low.
- **H4 — `join_instance`'s `try_clone().expect("clone the instance socket")`.** Under fd exhaustion this panics the **joining client's own process** — the agent's MCP server dies with a panic instead of a named error. Client-side and rare, but it is the one `expect` on a machine-reachable path in the MCP surface and should be an error return with the `fail()` message. Severity: low.
- **H5 — ~150 poison-class `.lock().unwrap()` sites outside the bridge** (review finding N7: `omega-feed — keypool`, `omega-continuity — manager`, `omega-jobs`, `omega-production — store`, `omega-circuit`, `omega-metrics`, `omega-providers-registry — types`, …). Unreachable unless a thread panics while holding the lock — but when it happens, one contained panic poisons every later acquire, and the daemon's `service.rs` recovers via `mutex_guard` while these crates do not. Outside the status path, on the agent-session crash axis. **Named, not fixed here.** Severity: medium-tail.
- **H6 — `eprintln!`-only rotation logging (M18).** Not a crash; a starvation: the operator-truth path (§4.4) needs structured records, and today's rotation switches are journal text a status tool cannot consume. Fixed by the §4.4 design, not by a patch.
- **H7 — The semantic interruption (the operator's core concern, and the only one that is *always* live).** Today a hard block reaches the agent wearing a retryable shape: Anthropic's spend-cap 429 is relayed as a 429 the SDK **auto-retries** until the month rolls over (the corpus names this); the org spend-limit 400 is relayed as a caller error the agent "fixes" and resends; OpenRouter's transient in-flight 402 darkens the family for 30 s and comes back to be hit again. No crash, no log, no operator signal — just a session burning on a loop the tool's own corpus says is futile. **The §4 design is the fix**; until it lands, this is the highest-severity item on the list because it is the one the operator actually reported.
- **H8 — The two-brains split (§1.4).** Not a crash path; a truth path. MCP `chat`/`list_models` route through a different `Server` than the HTTP bridge: rotation state diverges, catalog fetches are duplicated, and any status surface built on `bridge_for` would report an instance nobody routes through. The §4.4 prerequisite fixes it.

---

## 6. What lands this design, in order

1. **The rows** — `FamilyStatusRule` in settings, shipped defaults seeded from the corpus for the families the inventory already ships (the `PROVIDER_SEEDS` pattern, count-pinned), operator-overridable. Benoit's audit feeds this; it is the inventory the tool runs on.
2. **The verdict** — `Observation`/`Verdict`/`classify` in `omega-bridge` (pure functions, no dependencies), consulted in `forward_chat` on every non-2xx before the generic table; `LimitScope` retained as the bench vocabulary; the body-gating flaw closed; headers finally an input.
3. **The hard-block mechanism** — blocked records (long expiry + reason, no short-cycle re-offer), the §4.3 envelope (action + destination in the message, structured fields, no `Retry-After`), the structured daemon record persisted under `state_dir`.
4. **The surface** — `provider_status` as the ninth MCP tool (read-only, `EXPECTED_TOOLS` updated), reading the **serving** bridge handle and the persisted records — which requires passing `DaemonSurfaces::bridge` into `start_mcp_surface` (the two-brains fix).
5. **The contract pass** — `BRIDGE-CONTRACT.md` §2/§4 extended for the hard-block envelope; and in the same pass, **C6 corrected**: §4 still says the short bench is "15 s" while `BridgeTunables::default().overload_bench` is 30 s (the code comment records the operator's ruling for the longer pause — the contract is the stale side; rule 24).
6. **The hazards** — H1 (stop-aware stream relay or `TimeoutStopSec`), H2 (MCP chat deadline), H4 (`expect` → named error) are small, independent, and should ride with whichever lane touches the file next; H5/H6 are named for the ledger.
7. **The tests** (hermetic, loopback, one per corpus shape — rule 28: each fixed misclassification ships the test that fails before and passes after): Anthropic spend-cap 429 (no `retry-after` + `error_code`) → HardBlock, no re-offer cycle, action+destination in the answer; Anthropic org 400 → HardBlock; OpenRouter in-flight-budget 402 (header present + `limit_source`) → Pair-scope Retryable, **not** Account; OpenRouter credits 402 → HardBlock; AI21 400 missing credential → Account (the existing body-consult behaviour, now row-expressed); Venice x402 401 → reason `nonce_expired`; NanoGPT reason-header reclassification; Qianfan pre-auth 429 envelope; Hunyuan `ServiceNotActivated` → action+destination; the 100-family row pin; the two-brains test (a block recorded by the serving instance is visible to the status tool).

**Verification note:** nothing in this document was compiled or run — per the standing order, builds and tests run on the build box (`OMEGA_BUILD_HOST=… ./rust/remote-test.sh check <crate>`), never on the workstation, and rust-analyzer is untrustworthy on this tree (D-014). Every claim above is a source read or a corpus citation, dated 2026-12-17.

## 7. What this document is not

- **Not an implementation.** No code was changed. The bridge/settings/MCP changes above belong to the implementer fleet, landed under D-011-style compiler verification on the build box — `cargo check` green does not mean the tests compile (D-017), so both targets are reported or neither is.
- **Not the family-by-family audit.** Benoit owns that; §4.5's last row is the pipe his rows land in.
- **Not a touch on the software half.** `recovery/adapters/` is the fifteen implementation agents' lane and was not read for editing purposes; the recovery registry is cited only as the shape the provider side should mirror, and §4.5 keeps the two vocabularies separate exactly as `ADAPTER-BUILD-TRACKER.md` demands.
- **Not a ledger entry.** DISPUTED.MD is the critic's; the findings this document surfaced that belong in the ledger (the OpenRouter 402 misclassification §3.2-1, the two-brains split §1.4, H1–H8, C6's current state) are named here for the critic to file, not filed here.

---

# PART II — The revision: payload-shape errors (2026-12-17, after the operator's clarification)

**Why this part exists as an addition and not an edit of Part I.** The operator clarified that his examples are a **floor, not a ceiling** — *"things like the db corruption in crush data for example and other software runtime errors too"* (software) and *"having more images than allowed will cause the provider to error, so we're to implement handlers for all these edgecases but remember that these are the ones i myself know cuz im certain there are more"* (provider) — and put a direct question to the `Observation` design: does it carry enough to classify a **payload-shape** error, or does it assume the failure is always expressible as a status? Part I is left standing with a correction pointer at §3.2's NanoGPT bullet, because a design document that silently rewrites its own history is the same defect this ledger exists to catch (D-010's lesson). The revision is recorded here, dated, with what was wrong.

## 8. The plain statement: `Observation` as proposed had the blind spot

**No — `Observation {family, status, headers, body}` does not carry enough, and yes, it assumed the failure is always expressible as a status.** Three things the operator named break the assumption, and the design as written in Part I handled none of them:

1. **The failure may be in what went out, not what came back.** "More images than allowed", "an image over the size cap", "malformed base64 or wrong content type" are request-payload facts. A response-only classifier can explain them only *after* burning the provider call — which rule 16 forbids where the bridge can reject the request itself ("Never burn a provider call on a request the bridge can reject itself"). Part I never designed the request-side observation point, even though the codebase already has the exact shape of one: `server.rs — prepare_chat` rejects a structurally invalid conversation before any upstream call ("the provider would burn a quota slot before refusing it with its own wording, and the caller learns the wrong thing from that") and `sanitize_tool_call_arguments` rewrites a forwarded shape the provider would refuse. `invalid_conversation` validates the messages array and the roles — **it never looks at a content part**. The image-count, image-size, base64 and content-type checks belong exactly there, and Part I was silent.
2. **The status may not belong to the provider.** The corpus states the operator's example verbatim: `ANTHROPIC/status-codes.md` — 413 `request_too_large`, "On the first-party API, **Cloudflare returns the 413 before the request reaches the API servers**." `DMXAPI` answers 200 with the relay panel's HTML; the operator's own live `AGENTROUTER` family sits behind a WAF that refuses a bearer token. Part I's `Observation` carried `headers` but never specified a **provenance** decision — and without it, an edge rejection benches an account for a provider that never answered, and the operator record says "provider said 413" when the truth is "the tunnel said 413."
3. **The answer may wear 200's clothing.** Part I §3.2 named NanoGPT's mid-stream error frame (a stream that fails keeps 200 and carries `finish_reason: "error"`) as a "boundary to name so nobody fixes it later — classification happens before relay." **That was half-wrong, and the operator's clarification is what shows it.** It is a boundary for the *client-facing relay* (rule 17: once bytes are on the wire they are the provider's truth, and the client sees the error frame itself). It is **not** a boundary for the *tool's learning*: the structured record, the bench decision and the operator truth can and should see depth-2 and depth-3 facts (a degraded buffered 200; a failed stream frame passing through the relay) without rewriting a single byte. Part I set this aside as a boundary; it is a first-class requirement, and the design was weaker for the setting-aside.

So the design is **revised, not defended**. The revision has four parts: a second observation point (§9.1), a provenance axis (§9.2), three depths of answer inspection (§9.3), and a kind axis the payload examples refined (§9.4). What survives from Part I unchanged: the data-rows-through-`Config` decision (§2 option c), the body-gating fix, the hard-block blocked-record and envelope design (§4), the two-brains prerequisite, and the hazard list (§5) — each now carrying one addition noted in place.

## 9. The revised design

### 9.1 Request side — preflight in `prepare_chat` (the second observation point)

`prepare_chat` already implements rule 16 for conversation *shape* (role validation, non-JSON refusal, roster-503 for known-but-unserved models, closest-served-id 404). The revision adds **payload rules** validated in the same place, before `forward_chat` spends a call:

- **Structural, family-agnostic checks:** base64 decodable; `image_url` is a valid `data:` URI where the family requires one (CEREBRAS rejects HTTPS image URLs outright); content type present and of an allowed set.
- **Per-family caps from the row data** (§9.5's channels): image count, per-side image dimensions, payload bytes. First rows are transcriptions of what the corpus already documents — `CEREBRAS/status-codes.md` 413 `ContentTooLarge` carries three documented messages ("Total request size exceeds maximum", "**Number of image inputs exceeds maximum**", "Image dimensions {width}x{height} exceed the 15000px per-side limit") **and per-plan caps** (Free Trial: 2 images per request, 10 MiB total; Developer: 10 per request, 10 MiB); `ANTHROPIC/status-codes.md` 413 carries the per-endpoint byte caps (Messages 128 MB, Batch 256 MB, Files 500 MB).
- **Per-account facts ride on `Account`** — the plan cap is a fact about *this key*, not the family (Cerebras' two plans differ), and `Account` is the channel that already carries per-key behaviour (`api_key_header`, `extra_headers`); `bridge_account()` and `bridge_for()` populate it. A plan is not probeable; the cap is settings data with corpus-sourced defaults and an operator override, exactly like `Family`'s other fields.
- **Context-window estimation consumes capability data** — `capability.rs — Capability.context_window: Fact<i64>` and the `Fact<T>` provenance discipline exist precisely so registration acts on what was probed (D-013: the gate has zero callers). Preflight is the second consumer that gives that gate a caller: an over-context request refused by the bridge with the learned window named costs nothing; refused by the provider it costs a call and lands as an ambiguous 400.
- **The verdict when preflight refuses:** `CallerError` with a specific reason and the constraint in the message ("this plan allows 2 images per request; the message carried 5") — rule 43's shape, no provider call burned, no quota slot spent, and the agent gets an actionable answer instead of a relayed 413 it will misread as transient.
- **Rewrite vs refuse:** `sanitize_tool_call_arguments` is the precedent for rewriting a shape the provider would refuse; preflight may rewrite only where the client's own documented behaviour sanctions it (a content-type spelling normalisation). It must **never** silently drop images to fit a cap — dropping content changes the answer, which is rule 17's territory, not a favour.
- **The bridge's own cap is a payload fact too.** `http.rs — MAX_REQUEST_BODY = 32 MiB` is a compiled constant ("mirroring the Go"), and the corpus documents Anthropic's Messages API at **128 MB**. A constant four times stricter than the provider refuses, with a bridge-owned 413, requests the provider would have accepted — and on the wire that 413 is indistinguishable from the provider's or the edge's (the provenance axis exists partly for this). The cap belongs in the same data channel as the per-family caps (or at minimum becomes a tunable), and every 413 the bridge emits itself must be recorded as provenance `bridge`, never `provider`.

### 9.2 The provenance axis — who answered

`Observation` gains a **provenance** decision derived from the answer itself: `provider | edge | bridge | unknown`.

- **Signals:** header signatures (`cf-ray`, `server: cloudflare`, `via`); body shape (HTML where a JSON envelope is expected — DMXAPI's 200-panel case); envelope shape (Qianfan's pre-auth 429 arrives in a gateway envelope with **no `error` object and no `type`** — `is_auth_failure`'s `error_label` extraction finds nothing to read, which is itself a signal); and construction (every bridge-emitted answer — `MAX_REQUEST_BODY`'s 413, `relayable_body`'s `upstream_empty_response` envelope, `SILENT_UPSTREAM_STATUS`'s 502 — is provenance `bridge` by definition, no detection needed).
- **Why it is load-bearing:** benching an *account* for an edge rejection punishes the provider for the tunnel; the operator record must say "rejected at edge" rather than attributing the proxy's words to the family; and rows may match on provenance (Anthropic's 413 row distinguishes first-party-Cloudflare from API-server answers). The transport-failure arm (`status 0 → Account`) already acknowledges that not every failure is the provider's; provenance generalises that honesty to answers that do arrive.

### 9.3 Three depths of answer inspection

- **Depth 1 — the envelope** (status + headers + `error_code`/`message` matchers): Part I's design; covers the structured provider errors (Anthropic's spend cap, OpenRouter's `limit_source` split, AI21's 400, Hunyuan's billing codes, Venice's x402).
- **Depth 2 — buffered content shape:** `upstream.rs — carries_completion` already implements the first predicate of this depth (a 2xx whose body is neither a JSON object nor an SSE frame is a lying health answer → silent-502; this is what catches DMXAPI's 200-HTML today). The revision extends the same row vocabulary to **degraded-200 predicates**: an `error` key inside a 2xx, `finish_reason: "error"`, empty choices on a 200, an expected modality missing from the answer. Still pre-relay for buffered answers, still zero extra calls.
- **Depth 3 — the stream frame tap:** a mid-stream error frame (NanoGPT: the stream keeps 200 and carries `finish_reason: "error"`) is visible only where frames are parsed. The relay already chunks the stream to write it (`relay_chunked`), so a **record-only tap** — parse SSE frames as they pass, write the fact to the structured record, never rewrite, never delay, never cut — gives the tool the same knowledge at the cost of one frame parse per streamed answer, bounded by the existing `MAX_FRAME` discipline. The `streaming_agent` starvation argument (a stalled client gets its own socket) is untouched: the tap reads what the relay was already going to read.
- **The boundary, stated correctly this time:** depth 3 is *knowledge, not intervention*. The bridge does not abort a stream the provider is still producing; "treat it as a failed request" (NanoGPT's corpus guidance) remains the client's decision, and the client is told the truth either way (rule 17). What changes is that the record, the bench decision and the operator surface can now learn from mid-stream failures instead of being blind to them.

### 9.4 The kind axis, refined by the payload examples: who clears it

The corpus forced a refinement Part I glossed. `CallerError` is not one bucket, and the real axis underneath `FailureKind` is **who can clear the condition**:

| clearer | kinds | what happens | corpus examples |
| --- | --- | --- | --- |
| **Time** | Retryable, ProviderTrouble, Silent200 | rotate, bench the pair, wait out (rules 41/42) | rate-limit 429s, 529 queues, GitHub-Models-style lying 200s |
| **Operator** | HardBlock(reason) | blocked record, action+destination, no re-offer cycle (§4.2) | Anthropic spend cap, OpenRouter credits, Hunyuan `ServiceNotActivated`, revoked key |
| **Caller** | CallerError(reason) | refuse preflight where known (§9.1); relay untouched where not; the row's message names the violated constraint | too many images, image over the dimension/size cap, bad base64, unsupported content type, image to a non-multimodal model, context overflow, ARK's `InputImageSensitiveContentDetected` policy refusal |

`Verdict` becomes `{scope, clearer, reason}` — `clearer: Time | Operator | Caller` subsumes Part I's `FailureKind` and makes the operator's two-vocabulary line **machine-checkable**: a verdict whose clearer is Operator must carry action+destination; a verdict whose clearer is Time must not (the §4.3 message rule, now derived from the axis instead of asserted per-kind). Scope (what stops being offered: pair/account/nothing) stays orthogonal, exactly as `LimitScope` is today.

Note what this does to the operator's examples: "more images than allowed" is **Caller**-clear, not Operator-hard-block — the fix is a different payload, not a console visit. The tool's job is to make that distinction exact: refuse preflight with the cap named when it knows the constraint (Cerebras' per-plan caps), relay the provider's words with the row's message attached when it does not, and never — in either case — bench an account for it. That is rule 14/41's "never bench an account for a condition a wait would clear" extended to "never bench an account for a condition the *caller* would clear."

### 9.5 The row vocabulary, extended — and why adding a row stays cheap

The operator's requirement: *"make it cheap to add a rule for one he has not thought of."* The channels a fact can live on, all covered by the match language:

**status · error_code substring · message substring · header present/absent · provenance · body-shape predicate · route/path**

(route/path earns its place: Qianfan's pre-auth 429 is on `/models`; DMXAPI's documented 404 fix is a *base-URL shape* signal; Anthropic's caps differ per endpoint — Messages vs Batch vs Files. A fact that is only true on one route must be sayable as one row.)

Cheapness properties, restated as requirements on the implementation:

1. **One row, one fact.** `when` fields are optional ANDs over the channel list; `then` is the fixed small vocabulary (clearer, scope, reason, action, destination). Adding a known fact = adding a row. It never touches Rust.
2. **Per-account facts ride on `Account`** (plan caps), the `extra_headers` pattern — populated at both construction sites.
3. **The system surfaces the rows it is missing.** When the bridge sees a non-2xx no row classifies to the corpus's satisfaction, or a 200 a depth-2/3 predicate flags, it writes a **redacted shape record**: family, status, provenance, route, envelope *keys*, error *codes*, header *names* — **never values**. The redaction is not optional polish: a 401 body can echo the key back (Hunyuan's own corpus example literally does — "Incorrect API key provided: `<key>`"), and a message can carry user content. Shape-only keeps the record safe to keep, and the discipline matches `omega-settings — redact.rs`'s existing role. These records are the backlog: the family audit (or the operator) turns each recurring shape into a row. **"I am certain there are more" is answered not by a cheap place to put known rules but by a mechanism that surfaces unknown ones as data.**
4. **Pinning against the audit.** A count test per family over the shipped row inventory (the `PROVIDER_SEEDS` pattern — D-012 claim 8 counted exactly 100 seeds the same way): a family whose corpus doc establishes facts but whose row count is zero fails the pin, so benoit's audit and the tool cannot drift apart silently.
5. **Hot reload inherits an existing mechanism.** The daemon's idle loop already restarts the bridge when config changes (`stopBridge(); startBridge(current)` — the Go `runCommand` shape, cited in `cli.rs`'s run loop), so edited rows take effect at the next config acceptance with no new machinery. Known existing cost, named so nobody is surprised: a bridge restart drops the in-memory bench map — which is precisely why §4.4's hard-block records are *persisted*, and why ordinary benches being lost on a config reload is survivable (they were always time-bounded).

## 10. Corpus evidence: the operator's floor examples are already documented

The first rows are **transcriptions, not inventions** — the audit exists; the pipe was missing:

- *"Having more images than allowed will cause the provider to error"* → `CEREBRAS/status-codes.md` 413 `ContentTooLarge`: "Number of image inputs exceeds maximum", per-plan caps (Free Trial 2 images / 10 MiB; Developer 10 / 10 MiB); `ANTHROPIC/status-codes.md` 413 `request_too_large`: per-endpoint byte caps (Messages 128 MB).
- *"Rejected at the edge before the provider's API sees it"* → `ANTHROPIC/status-codes.md` 413: "On the first-party API, Cloudflare returns the 413 before the request reaches the API servers." The provenance axis is a corpus fact, not a speculation.
- *"Malformed base64 or wrong content type"* → `CEREBRAS/status-codes.md` 400 `BadRequestError`, documented image-input causes: "`image_url.url` not a valid `data:` URI; an HTTPS image URL; corrupt base64/image; image content in an unsupported message role; image sent to a model without multimodal support" — with the guidance "Do not retry the same body."
- *Content-policy payload refusals* → `ARK/status-codes.md`: `InputImageSensitiveContentDetected` and the copyright-policy variant, PERMANENT REJECTION, "Change the input and retry" — Caller-clear with a policy reason, preflight-unknown (the bridge cannot judge sensitive content; only the provider can — so this is a depth-1 row, not a preflight check, and the design must not pretend otherwise).
- *Degraded 200s* → `NANOGPT` mid-stream error frames (§9.3 depth 3); `GITHUBMODELS`/`HYPERBOLIC` lying 200s (already defended by `carries_completion`); `DMXAPI` 200-HTML (same defence, depth 2).

## 11. Additional tests (rule 28 — each fails before the fix, passes after)

- **Preflight:** a 3-image request against a 2-image-cap account → bridge-owned refusal naming the cap, and the loopback upstream records **zero accepts** (the `Counting` harness in `upstream.rs`'s tests already counts accepts for exactly this kind of proof).
- **Provenance:** a 413 carrying `cf-ray`/`server: cloudflare` → the record says `edge`, the account is **not** benched; a provider 413 without edge signatures → the row's Caller message, pair-scope at most.
- **Depth 2:** a 200 whose body carries an `error` key → recorded and benched per row; never relayed as a success that clears the protecting bench.
- **Depth 3:** a stream carrying a `finish_reason: "error"` frame → the bytes reach the client **intact and undelayed** (assert the relay's purity), the record carries the failure, the pair bench follows the row.
- **Discovery redaction:** a 401 whose body echoes a fake key → the shape record exists and **contains no value from the body** (the test plants the secret and asserts its absence — the same discipline `redact.rs` ships).
- **Bridge cap:** a body above `MAX_REQUEST_BODY` and below the provider's documented cap → recorded as provenance `bridge`; after the cap becomes data, the provider's cap governs and the request relays.
- **Per-account caps:** the same request against two accounts with different plan caps → one refuses preflight, the other relays or passes.
- **Kind-axis invariant:** every Operator-clear verdict in the test corpus carries action+destination; every Time-clear verdict carries none (a property test over the shipped rows — the machine-checkable form of the operator's line).

## 12. What Part II changes in Part I's landing order (§6), and what it does not

The order gains a first step and one addition to the fourth: **0. the row vocabulary and the discovery record** (they are what every later step transcribes into), then the original 1–7 with §9's preflight folded into step 2 (both are `forward_chat`/`prepare_chat` changes landing together) and the `provider_status` tool (step 4) extended to answer with provenance and the discovery backlog. Nothing in Part I is retracted except §3.2's NanoGPT boundary note, which §9.3 corrects in place of record: *beyond the client-facing relay, yes; beyond the tool's learning, no — and the design now sees it.*