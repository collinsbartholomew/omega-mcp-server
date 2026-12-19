# The omega taxonomy

Every capability the software carries, in three levels:

```
omega  →  capability / category  →  sub, the smallest chunk of related functionality
```

Written 2026-12-18 at the operator's request. His example was the provider path —
`provider → model / api / status-codes → their subs` — and he was explicit that it was
**an example, not the scope**:

> *"the ones i gave are reference cuz i know that we have much more in our software, thats why
> im asking you to categorize everything in that manner."*

> *"omega(first)-capability/category(two)-(sub and minimal of every chunk of related functionality)."*

So this covers all 40 crates, all 16 settings sections, the 8 MCP tools, and the 15 CLI
commands — not only the provider path.

**How to read it.** A level-2 entry is a thing the software *does*. A level-3 entry is the
smallest piece that can be changed, tested or configured on its own. Anything at level 3
that has no implementation is marked **`(none)`**, and anything implemented but wired to
nothing is marked **`(orphan)`** — because those two markers are where the work is.

---

## 1. `omega-provider` — the upstream

Everything the tool knows about where requests go.

### 1.1 `model` — what a model is

| Sub | State |
| --- | --- |
| `discovery` — list the provider's models | implemented |
| `context-size` — the input ceiling | **`(none)`** — the binary search that would find it was proven by hand, never encoded |
| `context-size-output` — the `max_tokens` ceiling | read from the catalog where published |
| `modality-image` — does it accept an image | implemented — a real 8×8 PNG, answer read |
| `modality-audio` | implemented structurally; unverifiable without an account |
| `modality-video` | implemented structurally; ditto |
| `modality-embeddings`, `rerank` | typed dispatch decides which surface a model speaks |
| `registration-gate` — does it earn registration | implemented — `probe_registers` |
| `display-name` — a better name where published | **`(none)`**, and deliberately lowest priority |
| `pricing` — what a request costs | read where 8 of 100 families publish it |
| `tier` — plan, allowance, reset | read where 3 of 100 publish an endpoint |
| `endpoint` — the per-model route | implemented; **the bridge does not use it** |
| `liveness` — does it answer at all | implemented |

### 1.2 `api` — what the provider speaks

| Sub | State |
| --- | --- |
| `wire-format` — chat / responses / anthropic / gemini / bespoke | **a string today**; six families ship empty by design |
| `auth-scheme` — bearer, named header, query `?key=`, signature, basic, none | 86 families bearer, 3 named header, 1 query, 3 signature, 1 basic, 3 none |
| `key-prefix` — `sk-`, `thk_`, `nvapi-`, `{id}.{secret}` | implemented |
| `catalog-shape` — what the model list actually returns | nvidia publishes four fields; only 8 families publish pricing |
| `route-shape` — which paths exist beyond chat | `/v1/systemone`, `/v1/decisions`, `/v1/models/{id}/runtime` |
| `error-envelope-shape` — where the code and message live | the discriminator for every hard block |

### 1.3 `status-codes` — what an answer means

| Sub | State |
| --- | --- |
| `classification` — who clears it | 117 rows over **29 of 100 families** |
| `clearer-time` — retry, bench, wait | implemented |
| `clearer-operator` — a hard block; action + destination | implemented; persisted across restart |
| `clearer-caller` — a payload violation; bench nothing | implemented |
| `hard-block-record` — the operator's route out | implemented |
| `provenance` — provider, edge, bridge, or unknown | implemented |
| `degraded-200` — an answer that lies about succeeding | implemented |
| `rows-for-71-families` | **`(none)`** — documented, no row |
| `rows-for-nvidia` | **`(none)`** — despite three measured shapes |
| `operator-overridable` — `set_family_rules` | **`(orphan)`** — no caller |

### 1.4 `account` — the credential

| Sub | State |
| --- | --- |
| `discovery` — `<PROVIDER>_AGENT_<n>` from the environment | implemented |
| `validation` — prefix check, degrade one account not the run | implemented |
| `rotation` — spread across a family's accounts | implemented |
| `bench` — stand one down, pair-scoped | implemented |
| `tier-cache` — the account-state file | **`(none)`** — Go had `saveAccountState`; Rust has no write path, so the bridge reads a frozen file forever |
| `quota-exhausted` — the blocked record | implemented |

### 1.5 `family` — the provider itself

| Sub | State |
| --- | --- |
| `seed` — the built-in row | 101 seeds: 100 documented families plus AgentRouter |
| `liveness-flag` — `live: false` for a dead family | 9 families |
| `base-url`, `wire_api`, `health_caveat` | implemented |
| `extra-headers` — a WAF family's required headers | implemented for AgentRouter |
| `free-marker` — how a family spells "free" | `:free`, `-free`, both, or none |

---

## 2. `omega-routing` — the bridge

What happens to a request once it is allowed.

### 2.1 `request-lifecycle`

| Sub | State |
| --- | --- |
| `prepare` — validate before any provider call | implemented — rule 16 |
| `payload-preflight` — refuse what the provider would reject | implemented |
| `resolve-model` — the client's spelling to the served id | implemented |
| `route` — pick an account | implemented |
| `relay` — the provider's bytes unchanged | implemented — rule 17 |
| `queue` — hold a rate limit instead of dropping it | implemented |
| `queue-announce` — tell the operator it was queued | **`(none)`** — silent today |
| `served-announce` — report it went through | **`(none)`** |

### 2.2 `limits`

| Sub | State |
| --- | --- |
| `throttle-gate` — the sub-5-second window | implemented, tunable |
| `bench-scope` — pair versus account | implemented |
| `retry-after` — the widest of several headers | implemented |
| `overload-stand-down` — a 5xx's short bench | implemented |
| `hard-block-never-queues` | implemented |
| `queue-capacity`, `queue-retries` | implemented, tunable |

### 2.3 `surfaces` — the shapes a client speaks

| Sub | State |
| --- | --- |
| `chat-completions` | implemented |
| `responses` | implemented |
| `gemini` — `?key=`, its own error shape | implemented; **no roster check before this session's fix** |
| `health` | **`(orphan)`** — serves a hardcoded body; `check_all` has zero callers |

### 2.4 `catalog`

| Sub | State |
| --- | --- |
| `fold` — merge the provider's answer into state | implemented |
| `allowlist` — which models a client may name | implemented |
| `models-policy` — free-only versus all | implemented; was hardcoded `"all"` |
| `refresh` — re-read on a timer | implemented |

---

## 3. `omega-software` — the 42 clients

Everything the tool knows about the software it configures.

### 3.1 `config-integration`

| Sub | State |
| --- | --- |
| `path-resolution` — where the client keeps config | 28 fixture corpora, 42 inventory rows |
| `reader/writer-agreement` — do they name the same file | **tested** — `config_sources.rs`, 6 tests |
| `dead-paths` — cline, roo-code | **pinned as defects** that must remain `disagrees` |
| `merge` — insert without destroying the operator's keys | implemented |
| `backup` — snapshot before writing | implemented |
| `idempotence` — a second write changes nothing | implemented |

### 3.2 `recovery` — when a client breaks

| Sub | State |
| --- | --- |
| `artifacts` — what the client owns | 20 adapters |
| `failure-classes` — the 14 classes | implemented |
| `detector` — does it fire | implemented |
| `verb-ceiling` — what the tool may do about it | implemented — report-only where writing is forbidden |
| `hard-block-route-out` — the exact action and destination | implemented |
| `daemon-sweep` — find a broken session automatically | **`(none)`** — reachable only from a manual `repair`; rule 47's last clause is unimplemented |
| `writer-callers` | **`(orphan)`** — 25 writer modules, 173 green tests, **zero production callers** |

### 3.3 `marketplace-and-plugins`

| Sub | State |
| --- | --- |
| `install` — a GUI-only marketplace install | reported, not performed |
| `mcp-registration` — the client's server list | implemented per client |
| `trust` — approval state | partially; the detector is fingerprint-shaped only |

---

## 4. `omega-config` — the operator's control

### 4.1 `settings`

16 sections: `autoservices`, `media_fix`, `providers`, `feed`, `logging`, `server`,
`database`, `storage`, `nvidia`, `mcp`, `job`, `update`, `bridge`, `limits`, `memory`,
`clients`, `agents`.

| Sub | State |
| --- | --- |
| `env-overlay` — `OMEGA_*` overrides | implemented; **it overrides the file, which is how probing became impossible to enable** |
| `validation` — advisory versus refusal | implemented |
| `reload` — pick up an edit without restart | implemented |
| `show` — render the effective document | implemented; byte-exact golden |
| `redact` — secrets masked on display | implemented |

### 4.2 `mcp`

| Sub | State |
| --- | --- |
| `enable` — the master switch | **`false` on this machine**, which is why four memory tools were never seen |
| `tools` — the 8 registered | implemented |
| `provider_status` — the ninth | **`(none)`** |
| `plugin_install` | implemented |

---

## 5. `omega-feedback` — telling the operator what happened

The capability the operator's fourth concern named. Nothing here is silent by design.

| Sub | State |
| --- | --- |
| `verdict-records` — what the rotation learned | implemented, bounded ring |
| `lifecycle-events` — what happened to this request | **`(none)`** |
| `journal-drain` — structured log lines | **`(none)`** — `eprintln!` beside the ring instead |
| `surface` — the tool the agent reads | **`(none)`** — `provider_records()` has zero non-test callers |
| `redaction` — never a body value | structural, not a knob |
| `per-channel-knobs` | **`(none)`** |

**Gated by a prerequisite:** the daemon runs **two** bridge instances, so a channel on the
wrong one reports a truth nobody routes through. And `Server::stop` sets `stopped = true`
with **no reset path** — the HTTP bridge cannot rebind after the first config reload.

---

## 6. `omega-media` — images, audio, video

| Sub | State |
| --- | --- |
| `probe` — send real bytes to learn what a model accepts | implemented |
| `strip` — remove images from a stored session | implemented — the DB sweep |
| `strip-on-request` — prevent a screening rejection in flight | **`(none)`** — deferred by the operator |
| `db-repair` — a corrupt session database | implemented; content-only |
| `oversized-skip` — a database over the byte cap | implemented; **the operator's 949 MB archive is skipped by it** |

---

## 7. `omega-memory` — the agent's own notebook

| Sub | State |
| --- | --- |
| `progress-append` | implemented |
| `progress-read` | implemented |
| `progress-update` — edit by stable id | **`(none)`** |
| `progress-set-goal` | **`(none)`** |
| `context-compact` | **`(none)`** |
| `context-status` | implemented |
| `memory-search` | implemented — current ledger only, so compacted content is unretrievable |
| `memory-instructions` | **`(none)`** — and `INSTRUCTIONS` tells agents to call a tool that does not exist |
| `redact-on-write` | **`(none)`** — Go redacts every write; secrets land in the clear |
| `cross-process-lock` | **`(none)`** — concurrent clients lose updates |
| `ledger-rollover` | **`(none)`** — Go rolls at 1 MB; Rust grows unbounded |

Go ships **8** memory tools; Rust ships **4**.

---

## 8. `omega-session` — continuity and jobs

| Sub | State |
| --- | --- |
| `continuity` — carry a session across restarts | crate exists |
| `jobs` — scheduled work | crate exists |
| `circuit` — break a failing dependency | crate exists |
| `quality`, `production` | crates exist |

---

## 9. `omega-delivery` — shipping the tool

| Sub | State |
| --- | --- |
| `install` — the systemd unit, per platform | implemented |
| `update` — signed, verified before applying | implemented |
| `package` — deb, rpm, homebrew | implemented |
| `sign` — Ed25519 detached signatures | implemented |
| `windows-installer` | **no `HOME`/`XDG_CONFIG_HOME`, no `obj=`** — reproducing the defect P409 filed against Go |

---

## 10. `omega-foundation` — what everything else stands on

| Sub | State |
| --- | --- |
| `logging` — structured, with DSN redaction | implemented; `find_dsn` byte-slicing panicked, fixed |
| `fsx`, `fslock` — atomic writes, locks | implemented |
| `database`, `storage` | crates exist |
| `health`, `metrics`, `middleware` | crates exist |
| `auth`, `version`, `runtime` | crates exist |
| `feed` — the model feed | crate exists |
| `providers-registry`, `providers-adapters`, `provider-nvidia` | **`(orphan)`** — three crates wired into nothing |

---

## What the markers mean

**`(none)`** — asked for, not built. 28 entries.

**`(orphan)`** — built, tested, and **connected to nothing**. The most dangerous category,
because the tests pass. Four entries: the writers, `provider_records()`, `set_family_rules`,
and three provider crates.

**The pattern behind both:** the data layer declares things the decision layer does not
implement. Six `Artifact` fields were write-only until this session; `provider_records()`
has no caller; 173 writer tests pass against zero callers. **A passing test proves the code
works, not that anything uses it.**

---

## The five capabilities the operator named, placed

| His words | Level 2 | Level 3 |
| --- | --- | --- |
| provider path → model | `omega-provider.model` | discovery, context-size, modality-*, display-name |
| → api | `omega-provider.api` | wire-format, auth-scheme, catalog-shape, error-envelope-shape |
| → status-codes | `omega-provider.status-codes` | classification, clearer-*, rows-for-71 |
| live realtime feedback | `omega-feedback` | every sub **`(none)`** |
| everything configurable | `omega-config` | env-overlay, validation, reload, show, redact |