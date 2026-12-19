# The component-crate architecture

Written 2026-12-18 from two design agents' verified source reads. The operator asked for
reusable component crates the whole app consumes, not modules inside one binary:

> *"omega-provider-api (all api formats for all providers set in place) is used by
> omega-bridge for handling rewuest… omega-provider-status (all statuses defined by all
> providers) can be used by omega-bridge. just goes on and on"*

> *"youre still routing everything in one direction, its not just for the bridge but also
> settings and other funtionalities too"*

---

## The knot, and the one answer to it

The dependency problem: *a component crate must reach the bridge without (a) the bridge
importing settings, or (b) settings importing the bridge.*

**Component crates are dependency-free std leaves that import no omega crate.** Both
consumers import the leaf. Neither ever touches the other. The centre is the only place
settings data crosses into the bridge, and it crosses **as data**.

```
        omega-provider-api   omega-provider-status   omega-provider-models
            (std-only leaves — zero dependencies)
                 ↑        ↑          ↑        ↑           ↑        ↑
                 |        |          |        |           |        |
           omega-bridge   |    omega-settings |           |        |
                 ↑        |          ↑        |           |        |
                 └────────┴── omega-agent-studio (CENTRE) ─┴────────┘
                               imports bridge + settings + all three leaves
                               probes (I/O), folds the catalog, wires the bridge
```

The constraint that forces this shape is verified, not assumed:

| Crate | Dependencies |
| --- | --- |
| `omega-bridge` | **ureq only** — no serde anywhere; JSON is hand-rolled |
| `omega-settings` | **zero dependencies** — hand-written `json.rs`/`decode.rs` |
| `omega-agent-studio` | depends on **both**, plus serde |

A component crate that named serde would break `omega-settings`' dependency-free shape and
drag a serialization stack into the bridge, which `omega-feed` also imports. **The two
constraints are the same constraint.**

---

## The three crates

### `omega-provider-api` — the shape of the conversation

**Owns:** wire-format and auth-scheme **enums** rather than strings; the free-marker
vocabulary; the error-envelope readers (`error.details.error_code`,
`error.metadata.limit_source`, `error.code`, `error.type`); the route shape; and the
shipped per-family table — *"all api formats for all providers set in place."*

**Does not own:** what an answer *means* (that is status), model capabilities (that is
models), or the request itself (the bridge's I/O).

**The defect it fixes:** `Account` has **no `auth` field**, so the eight non-bearer
families — GEMINI `query`, BEDROCK/OCI/HUNYUAN `signature`, SPARK `basic`, OLLAMA/GPT4ALL/
LLM7 `none` — are all forwarded with a wrong `Authorization: Bearer`. And
`forward_chat_attempt` hardcodes `{base_url}/chat/completions` for every family.

### `omega-provider-status` — what an answer means

**Owns:** the row types, the `Clearer`/`Provenance`/`LimitScope` vocabularies, the
**117 shipped rows**, and `classify` — because `classify` is a **pure function over data**.
It matches rows against an observation; adding a fact is adding a row, never a `match` arm.
So rule 39 holds and the classifier travels with its rows.

**Does not own:** the bench map, the rotation, the queue, the `StreamTap`, the journal, or
the operator's *override* rows (those are settings').

**The rule this establishes:** *the leaf owns "what does this answer mean"; the bridge owns
"what do I now do about it."* The `Verdict` is the boundary object that crosses.

### `omega-provider-models` — what a model is

**Owns:** the `Fact<T>` provenance discipline, `Capability`, the registration gate, the
**four-state `MediaVerdict` as a type**, the **two ceilings as distinct facts**, and
served-id resolution.

**Two things it makes structural:**

- `MediaVerdict` becomes a **shared type**, so the four states cannot be collapsed by a
  string compare again. Today the producer knows `{Reads, Rejected, AcceptedButUnread,
  Unknown}` and the consumer holds a bare string — the defect fixed today, which nothing
  currently prevents from returning.
- The **output ceiling** (1048576) and the **input ceiling** (~2M tokens) become two facts
  with separate provenance. Today `ModelState.context_window` conflates them and the input
  ceiling has **no field at all**.

**Does not own:** a table of model capabilities — **rule 38 forbids it**. Model
capabilities are probed, never hardcoded. It holds the vocabulary and the gate.

---

## Three is the right number

`amy` considered and rejected four candidate fourth crates, with reasons:

- **`omega-provider-family`** — a family row is not a kind of knowledge, it is a **bundle**
  of kinds. Rule 39 says a family is a settings entry.
- **`omega-provider-catalog`** — served-id resolution is model identity; it folds into models.
- **`omega-provider-account`** — auth *scheme* is api format; key *discovery* is I/O, the
  centre's job. Nothing std-pure is left.
- **`omega-provider-probe`** — probe shapes exist to establish model facts.

**Where "goes on and on" actually goes on:** not into more provider crates, but into the
**other surfaces** — a future `omega-client-*` family for the 42 clients, which is
`PROJECT-PATH.md` Phase 2's "one directory per client."

---

## The single-source rule

Each shipped table has **one source**: the leaf. Settings **seeds its operator copy by
calling the leaf**, never re-transcribing.

That ends the drift `PROVIDER-STATUS-ARCHITECTURE.md` §2 option (d) was rejected for — the
built-in default and the operator's editable copy cannot disagree, because the editable
copy starts life *as* the built-in one.

---

## The prerequisite, stated plainly

**The component→bridge data path is buildable now. The feedback half is not.**

Two blockers, both verified:

1. **Two bridge instances.** `cmd-auto-services — bridge_runtime` builds the serving one;
   `bridgemcp.rs — bridge_for` builds a **separate** one for MCP. Bench state is
   per-instance; only `omega-blocked.json` is shared. A status tool on either reports a
   truth that is incomplete.
2. **`Server::stop` sets `stopped = true` and nothing resets it.** I verified the
   `.store(true)` call appears exactly once. So the HTTP bridge **cannot rebind after the
   first accepted config change** — an operator's edit does not reach a serving bridge.

Fix both, and the answer to "which instance does the knowledge land on?" becomes: **the
one the centre builds.**

---

## Order of work

| Step | What | Why first |
| --- | --- | --- |
| **0** | One instance + a working rebind | Blocks everything that reports or reloads |
| **1** | `omega-provider-status` | The rows already exist — a relocation, not new knowledge — and it closes the orphaned `set_family_rules` |
| **2** | `omega-provider-api` | Touches the forwarding path; slightly more invasive |
| **3** | `provider_status`, the ninth MCP tool | The operator's live feedback; needs step 0 |
| **4** | The writers | Already orphans — 173 tests, zero callers — and the largest ready-made consumer |

Plus one wiring rule that matters more than the crates: **a single resolver builds the
bridge's `Config`/`Account`, and both construction sites call it.** Today a new field dies
between `bridge_account` and `bridge_for`, which is the mechanism behind every dead-knob
defect this session.

---

## What stays honest

The boundary test, so nobody pushes knowledge into a leaf: a fact belongs in a component
crate only if it is (1) a *kind* of provider knowledge with its own vocabulary, (2) consumed
by two or more of {centre, bridge, settings, writers, recovery, media, feed}, and (3)
expressible as std data plus a pure function.

Anything needing I/O, mutable state, a settings file, or a trait object is **not** a
component-crate fact.