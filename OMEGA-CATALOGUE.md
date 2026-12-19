# The omega capability catalogue

**Written 2026-12-18.** The operator asked for the full catalogue before anything is built:

> *"i need you one more time to go through the entire prompts and [find] whats still missing
> from the current ones you specified, any capability that i must have mentioned. we need to
> get the full catalogue before we begin."*

> *"omega(first)-capability/category(two)-(sub and minimal of every chunk of related
> functionality)… im expecting a long list of that patter"*

Four agents were dispatched to mine the prompt records and all four died on provider errors.
This catalogue is built from three sources that were reachable directly:

1. **`AGENTS.md`'s 60 rules** — which are the prompt record already distilled. Its own header
   says so: *"Every direct behavioural instruction from the project's prompt history, expounded
   into the rule a contributor must follow here."* Re-deriving from 8,115 lines of raw record
   what 60 rules already state was the wrong approach.
2. **The 40 crates**, 16 settings sections, 8 MCP tools and 15 CLI commands.
3. **This session's instructions**, in `PROMPTS-2026-12-17.md`.

---

## The naming scheme

```
omega-<capability>-<category>
```

`omega-provider-api` = omega + `provider` (capability) + `api` (category). The taxonomy and the
crate names are the same tree.

A **capability** is a domain of the software. A **category** is a kind of knowledge within it.
A **sub** is the smallest chunk that can be changed, tested or configured on its own.

---

## 1. `omega-provider` — the upstream

Rules 8, 38, 39, 51 bind this capability.

| Category | Subs | Source |
| --- | --- | --- |
| `model` | discovery, context-size (input **and** output — two ceilings), modality-image/audio/video/embeddings/rerank, display-name, liveness, per-model route, registration-gate | rules 38, 39 |
| `api` | wire-format, auth-scheme, credential-placement, routes, error-envelope | his example |
| `status` | codes, classification (Time/Operator/Caller), resolution, explanation, provenance | rule 51 |
| `account` | key-discovery, validation, rotation, tier, quota-exhausted | rule 45 |
| `family` | seeds, liveness flag, base-url, health-caveat, extra-headers | rule 39 |

**Rule 38 is the load-bearing one:** *"Capability is probed, never hardcoded… A hand-written
table of model names, categories or capabilities is a bug, not a shortcut."*

---

## 2. `omega-client` — the 42 software

| Category | Subs | Source |
| --- | --- | --- |
| `config` | path-resolution, read, write, merge, backup, idempotence, format | rule 44 |
| `failure` | classes, detection, verbs, route-out, evidence-preservation | rule 47 |
| `capability` | what it registers, MCP servers, plugins, trust | rule 44 |
| `marketplace` | installs, GUI-only limits | rule 51 |

**Rules that bind it:** 40 (*"never rewrites what it does not own"*), 44 (*"all available
providers are populated into every software's config"*), 47 (*"sessions that break are
detectable and recoverable"*), 56 (*"a client's config directory is never an installation
requirement"*).

---

## 3. `omega-routing` — what the bridge knows

| Category | Subs | Source |
| --- | --- | --- |
| `limits` | throttle-gate, bench-scope, queue, retry-after, overload-stand-down, hard-block-never-queues | rules 14, 41, 42 |
| `surfaces` | chat-completions, responses, gemini, health | rule 11 |
| `catalog` | fold, allowlist, models-policy, refresh | rule 17 |

**Rule 42 is the whole queue's warrant:** *"A busy or overloaded provider is waited out, not
propagated."* **Rule 16:** *"never burn a provider call on a request the bridge can reject
itself."*

---

## 4. `omega-feedback` — telling the operator what happened

The capability his fourth concern named, and the only one with **no implementation at all**.

> *"we need something that connects to the software itself to perform actions like providing a
> live realtime feedback on everything the bridge is doing… so that we dont silently handle
> everything… everything must be configurable"*

| Category | Subs | State |
| --- | --- | --- |
| `verdict-records` | what the rotation learned | built, **orphan** — zero non-test callers |
| `lifecycle-events` | what happened to this request | **`(none)`** |
| `journal` | structured log lines | **`(none)`** — `eprintln!` beside the ring instead |
| `surface` | the tool the agent reads | **`(none)`** |
| `configuration` | per-channel knobs | **`(none)`** |

**"Connects to the software itself"** — not to the bridge. It reaches the *client*, through
whatever channel the software has. That is why it sits outside the provider path: it is not
provider knowledge.

---

## 5. `omega-config` — the operator's control

| Category | Subs | State |
| --- | --- | --- |
| `settings` | 16 sections, env-overlay, validation, reload, show, redact | built |
| `mcp` | the 8 tools, enable, plugin-install | built; **`mcp.enabled` is `false` here** |
| `tunables` | every knob rule 46 promises | built for the bridge; **`(none)` elsewhere** |

**Rule 46:** *"The user can turn every part of the tool off… defaults stay in force until the
user changes them."*

---

## 6. `omega-media` — images, audio, video

| Category | Subs | State |
| --- | --- | --- |
| `probe` | send real bytes to learn what a model accepts | built |
| `strip` | remove images from a stored session | built — the DB sweep |
| `strip-on-request` | prevent a screening rejection in flight | **`(none)`** — deferred |
| `db-repair` | a corrupt session database | built; content-only |

---

## 7. `omega-media-generation` — **the capability no prompt names**

Found by surveying the codebase, not the record. Three workspace-member crates that **nothing
imports**:

| Crate | What it is |
| --- | --- |
| `omega-providers-adapters` | `GenerationRequest`, `Provider::Generate`, `GetJobStatus` |
| `omega-provider-nvidia` | `NVIDIAAdapter` — flux, TRELLIS, Cosmos, TTS, ASR |
| `omega-providers-registry` | a served-model catalogue; its `served.rs` duplicates the bridge's `served_id` |

**This is a whole product surface** — image, video, 3D and audio generation — and no rule in
`AGENTS.md`'s 60 mentions it. Either it was understood and never needed writing down, or it
arrived with the Go port unasked.

---

## 8. `omega-media-assembly` — **the second capability no prompt names**

| Crate | What it is |
| --- | --- |
| `omega-production` | `Assembler`, `Timeline`, `Clip`, `ffprobe.go`, `store.go` |
| `omega-quality` | *"Minimums a production asset has to meet to be deliverable"*, `MediaSpecFromProbe` |

Video assembly: timelines, clips, ffprobe metadata, deliverability gates. **A cinematic
production pipeline**, which `TOTAL-PROMPTS.MD`'s research prompts hint at (narration, TTS,
image-to-video) but no rule states as a capability.

---

## 9. `omega-feed` — the key pool

| Category | Subs | State |
| --- | --- | --- |
| `keypool` | `KeyHealth`, `KeyEntry`, `KeyPool` | built |
| `proxy` | request proxying | built |
| `catalog` | the model feed | built |

Distinct from `omega-provider`: a feed serves *keys*, not one provider's API.

---

## 10. `omega-session` — continuity and jobs

| Crate | What it is |
| --- | --- |
| `omega-continuity` | a `Querier` over `pgx`/`pgxpool` — DB-backed session continuity |
| `omega-jobs` | `JobStatus`, `JobManager` — DB-backed or in-memory orchestration |

Rule 47's "sessions that break are detectable and recoverable" touches this, but the recovery
registry is client-side, not session-state.

---

## 11. `omega-observability`

| Crate | What it is |
| --- | --- |
| `omega-metrics` | metrics |
| `omega-health` | `Registry`, `check_all` — **`check_all` has zero callers** |
| `omega-logging` | structured logging with DSN redaction |
| `omega-circuit` | circuit breaker |

---

## 12. `omega-memory` — the agent's notebook

| Sub | State |
| --- | --- |
| `progress-append`, `progress-read`, `context-status`, `memory-search` | built |
| `progress-update`, `progress-set-goal`, `context-compact`, `memory-instructions` | **`(none)`** — Go ships 8 tools, Rust ships 4 |
| `redact-on-write` | **`(none)`** — Go redacts every write; secrets land in the clear |
| `cross-process-lock` | **`(none)`** — concurrent clients lose updates |
| `ledger-rollover` | **`(none)`** — Go rolls at 1 MB; Rust grows unbounded |

---

## 13. `omega-delivery`

Rules 1-5, 18-21, 56.

| Category | Subs |
| --- | --- |
| `install` | the systemd unit per platform, atomic swap, restart under 5 s |
| `update` | signed, verified before applying, key pinned after release |
| `package` | deb, rpm, homebrew |
| `sign` | Ed25519 detached signatures |

---

## What the rules do NOT give a capability to

Rules 6, 7, 9, 10, 22-37, 49, 50, 53, 54, 57, 58 are **constraints, not capabilities** —
universal, cross-platform, hermetic tests, no stubs, resource caps, don't reinterpret. They
bind every capability rather than describing one.

Listing them as capabilities would have been a category error, and it is the error `OMEGA-TAXONOMY.md`
made when it invented `omega-foundation` and `omega-session` as though they were domains.

---

## The two open questions

**1. Does media production and assembly ship?** Capabilities 7 and 8 are eight crates of a
second product surface, and no rule mentions them. If yes, they belong in the catalogue. If
no, they are retirement candidates and cataloguing them enshrines code nobody wants.

**2. Which categories become crates first?** The design says three provider crates land, with
`omega-provider-status` first because its rows already exist. But the catalogue has thirteen
capabilities, and the client side — 42 clients, `omega-client-config` and `omega-client-failure`
— is where the writers' orphan lives.