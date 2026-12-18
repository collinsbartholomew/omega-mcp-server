# PROMPT-CATEGORISATION-PROVIDERS.md — the provider half of the prompt record, categorised against what the implementation actually does

**Scope:** the **provider-side** prompts only — the 100+ provider families, the status codes,
the probing, the registration gate, and the model-capability instructions. The software half
(client configs, runtime blocks, crashes) is another agent's deliverable and is not covered here.

**Sources read:** `TOTAL-PROMPTS.MD` (8,115 lines, 939 deduplicated prompts — every citation below
gives the prompt number *and* its line range in that file, because a prompt number is only stable
against one reading of that file), `PROMPTS-2026-12-17.md` (this session's record, 148 lines, **not**
in `TOTAL-PROMPTS.MD`), `PROMPT-INSTRUCTION-MATRIX.md`, `PROJECT-PATH.md`, plus the corpus the
prompts produced: `rust/docs/providers/` (100 family folders), `rust/configs/providers.100.md`,
`rust/verify/research/PROVIDER-BEHAVIOUR-MATRIX.md`, `PROVIDER-STATUS-ARCHITECTURE.md`,
`REGISTRATION-PATTERNS.md`, and the `omega-*` crates that carry the behaviour.

**Status:** reading and writing only. No Rust source was modified, nothing built, no service touched.
No `cargo` command of any kind was run — every claim is a symbol read or a grep.

**Contents:** §1 the two-vocabulary rule · §2 provider-specific implementation · §3 the status-code
catalogue (117 rows, 29/100 families — the largest open gap) · §4 capability is probed, never
assumed (implemented, contra the last audit) · §5 probe-before-registration · §6 the context-window
requirement (**nowhere**) · §7 provider onboarding and the 101-family inventory · §8 live limits,
429 queues, rotation · §8A the smaller clusters (422, auth, onboarding, per-IP, "too many requests
should be ignored") · §9 model ids and the nested path · §10 the ledger · §11 what to do next ·
§12 what could not be determined.

**Citation rule.** Every implementation citation below is `file — symbol`, never a line number,
for the reason `PROVIDER-STATUS-ARCHITECTURE.md` records (D-010/D-016): the fleet edits these files
continuously, so a line number is a claim about a file's history. A prompt citation, by contrast,
**must** carry its line range — that is the point of the exercise — and each one is quoted in the
operator's own words wherever the wording carries the intent.

---

## 0. How to read this document

Per prompt or cluster, four things:

1. **What it asked for** — in the operator's words where the wording carries the meaning.
2. **Instruction or intent** — an instruction is a behaviour the code must have; an intent is a
   stated aim that shapes the work without being a testable requirement (the distinction this
   project keeps losing, per `PROMPTS-2026-12-17.md` §"The mandate behind reading the record").
3. **Where the implementation lives** — `file — symbol`, or **nowhere**.
4. **Whether it is verified** — a test or a measurement that would fail if the behaviour were absent,
   or `UNVERIFIED` where nothing on disk proves it.

**The headline, stated plainly:**

1. **The probing is not the gap. It is done.** `PROJECT-PATH.md` Phase 1 rows 1-3 — image support
   never probed, audio and video never probed, the per-model endpoint stored and not used — are
   **all three implemented** in the daemon (`service.rs — probe_chat_media`, `Prober::route`). The
   previous audit's "Rust has no equivalent" is stale. The per-model endpoint is still unused by the
   **bridge**, which is a narrower and different defect than the one recorded.
2. **The registration gate is done**, with the operator's own 33/16 NVIDIA sweep quoted in its doc
   comment.
3. **The status table is 29% done.** 117 rows over 29 of 100 families; the ~20 families named as
   gaps are confirmed and the true count is **71**. NVIDIA — the family the operator is on, with
   three shapes he has personally measured — carries **zero** rows.
4. **The context-window requirement has no implementation at all.** Not partial, not stale — there
   is no probe, no binary search, no validation-error parse, and no field to hold the second limit
   his measurement found.
5. **The `provider_status` surface does not exist**, and the MCP tools still run a second bridge
   instance, so a hard block reaches disk and not the other brain.

Of these five, only the **fourth** is *nowhere* — no symbol, no test, no field. The fifth's
vocabulary is fully implemented; only the surface that answers with it is absent. Everything else is
either done, done-for-29%, or a seam built and not fed (`set_family_rules`, `FreeMarker::from_name`).

---

## 1. The two-vocabulary rule — the provider/software split

> "the statuses are for the providers and the runtime blocks and software specific crashes and
> errors are for the softwares"
> — `PROMPTS-2026-12-17.md`, "The two vocabularies"

> "when i said software errors and crashes and the rest i meant things like the db corruption in
> crush data for example and other software runtime errors too"
> — `PROMPTS-2026-12-17.md`, "The two vocabularies"

> "also for the providers thing like having more images than allowed will cause the provider to
> error, so we're to implement handlers for all these edgecases but remember that these are the ones
> i myself know cuz im certain there are more"
> — `PROMPTS-2026-12-17.md`, "The two vocabularies"

**Class: instruction, standing.** Three statements, one axis, and the second is the one that matters:
the examples are a floor, not a ceiling.

### Where it lives

The provider vocabulary has a machine form and the software one does not share it:

- `rust/crates/omega-bridge/src/verdict.rs — Clearer {Time, Operator, Caller}` — the provider axis.
  Its doc comment states the operator's line as the design premise: a verdict whose clearer is
  `Operator` must carry an action and a destination; a verdict whose clearer is `Time` must not wear a
  hard-block shape; `Caller` is a payload violation ("more images than allowed" is Caller-clear, not
  an Operator hard block — the fix is a different request, not a console visit).
- `rust/crates/omega-bridge/src/verdict.rs — classify(observation, rows) -> Verdict` — the decision,
  consulted in `server.rs — forward_chat` on **every non-2xx** before the generic table
  (`limit_scope_with_body`). This closed the body-gating flaw the architecture design recorded: the
  generic table resolved 429, 401-403, 404, 410, 423 and ≥500 without ever reading a body, and every
  documented discriminator for those statuses lives in one.
- `rust/crates/omega-bridge/src/upstream.rs — LimitScope {None, Account, Model}` retained as the
  bench vocabulary underneath it.

The floor examples he named are each shipped as code:

| The operator's example | Where it is |
|---|---|
| "having more images than allowed will cause the provider to error" | `verdict.rs — AUDITED_FACTS`: CEREBRAS 413 rows matching the `ContentTooLarge` message substrings (`image inputs exceeds`, `per-side limit`) and HUNYUAN `imagecountlimitexceeded`, both Caller-clear; and the preflight path `server.rs — payload_violation` / `payload_cap_violation` with the per-account `PayloadPolicy` |
| "malformed base64 or wrong content type" | `server.rs — structural_payload_violation` (a `data:` URI that is not one, base64 that does not decode, a media type that is not an image) |
| "image sent to a model without multimodal support" | `server.rs — payload_violation`'s modality arm — with the caveat in §4.2 below, because the modality it reads is catalog-derived |
| "rejected at the edge before the provider's API sees it" | `verdict.rs — Provenance {Provider, Edge, Bridge, Unknown}` and `provenance_of` over the header signatures (`cf-ray`, `server: cloudflare`, `via`), so an edge 413 never benches an account for a provider that never answered |

**Verified.** `rust/crates/omega-bridge/src/scenario_tests.rs` carries the per-shape tests:
`anthropics_spend_cap_429_is_a_hard_block_not_a_bench_and_retry_cycle`,
`openais_credit_exhausted_429_hard_blocks_and_names_the_fix`,
`kimicoding_quota_429_hard_blocks_while_the_transient_class_still_retries`,
`heliconegateways_credits_429_hard_blocks_and_names_the_destination`,
`an_edge_answer_is_recorded_as_the_edges_and_benches_nothing` (provenance), and the
payload-shape tests at `scenario_tests.rs` ~1168 (`context_length_exceeded` from ARK's
`outofcontexterror`). `verdict.rs — every_audited_fact_is_shipped` is the count pin that stops
the shipped rows and the audit drifting apart.

### What is NOT implemented on this axis

**The status surface does not exist.** The architecture design named `provider_status` as the ninth
MCP tool serving the persisted hard-block records. It is not shipped:
`rust/crates/omega-agent-studio/src/bridgemcp.rs — EXPECTED_TOOLS` is `[&str; 8]` — `chat`,
`context_status`, `list_models`, `memory_search`, `plugin_install`, `progress_append`,
`progress_read`, `recovery`. No `provider_status`.

**The two-brains split is also still there.** The design named it ("an agent chatting through the MCP
`chat` tool experiences a rotation state the HTTP bridge does not see, and a hard block recorded by
one instance is invisible to the other"). `bridgemcp.rs — bridge_for` still constructs a **second,
separate** `omega_bridge::Server` for the MCP surface; `cli.rs — start_bridge` constructs the serving
one. Bench state is per-instance and in-memory. What *is* fixed is durability: a hard block survives
a restart because `server.rs — record` calls `persist_blocked`, writing
`BLOCKED_RECORDS_FILE` beside the daemon's provider state — but the MCP instance reads its own
in-memory copy, so the record reaches disk and not the other brain.

**Verdict: PARTIAL.** The vocabulary is machine-checkable and the floor examples are code; the
surface that answers "what happened, and who can fix it" for the caller is absent.

---

## 2. Provider-specific implementation — "most providers may have different ways of implementation"

> "remember that most providers may have different ways of implementation and handling so ensure
> provider specific fixes whenever and wherever possible"
> — `TOTAL-PROMPTS.MD` **prompt 242** (lines 1901-1903)

> "every implementation must never be model specifi if that implementation can go round all, same
> goes for softwares and configs and providers alike, so any solution must go round everything and
> pin it in all documentation"
> — `TOTAL-PROMPTS.MD` **prompt 393** (lines 3572-3574)

**Class: instruction.** Note the tension, which is deliberate on the operator's part and is the
reason for rule 6 of `AGENTS.md`: *universal unless a genuine uniqueness forces otherwise, and then
document where it is*.

### Where it lives

The provider-specific behaviour is data, not branches — which is rule 39 satisfied:

- `rust/crates/omega-settings/src/defaults.rs — PROVIDER_SEEDS` — **101 seeds**, one per family,
  each carrying `base_url`, `key_prefix`, `wire_api`, `free_marker`, `free_suffix`, `tier_url`,
  `legacy_glob`, `bare_first_id`, `health_caveat`, `live`. The four pre-existing families (NVIDIA,
  TOKENHARBOR, HMS, COARENA) keep their exact values so no existing deployment moves; the other 96
  follow `rust/configs/providers.100.md` row order; AGENTROUTER is the 101st.
- `omega-settings/src/defaults.rs — Family` fields for the per-family facts: `api_key_header`
  (AgentRouter's WAF refuses a bearer token, so the bare key goes under `x-api-key`),
  `extra_headers` (the three Claude-Code wire-image headers AgentRouter's `/v1/models` demands),
  `auth` (bearer / header / query / signature / basic / none as an **enumerated datum**), `health_caveat`
  (COARENA's `maintenance_mode` 503 carried as prose on the family so a bench that reads 5xx as
  transient does not wait out a closed service), `use_global_base_url`.
- `rust/crates/omega-agent-studio/src/probeshape.rs — FamilyProbe` rows, loaded from
  `omega-agent-studio/provider-probes.json` and overridable by the operator through
  `ProbeShapes::override_with_settings`. **Five rows ship**: `githubmodels`
  (`liveness_is_health_answer` — answers plain-text `OK` on every route), `hyperbolic` (same),
  `qianfan` (`rate_limit_before_auth` — its 429 arrives before auth), `xinference`
  (a model-detail context route `/v1/models/{id}/runtime`), `hms` (a status route `/api/status`).
- `rust/crates/omega-bridge/src/verdict.rs — AUDITED_FACTS` + the 11 hand-written rows — 106 + 11
  = **117 `FamilyStatusRule` rows** (see §3).

**Verified.** `defaults.rs — every_researched_family_ships` is the inventory pin (`assert_eq!(shipped.len(),
101, "the inventory is 100 families plus AGENTROUTER…")`), together with
`the_four_pre_existing_families_keep_their_exact_values`, `every_family_env_prefix_is_unique`
(prompt 235's "unique" env names), `every_family_prefix_is_a_legal_env_stem`,
`a_dead_family_is_off_because_of_its_flag_and_nothing_else`, `the_flagged_families_carry_their_corrected_values`,
and `gemini_is_the_only_family_with_a_query_string_credential`; `probeshape.rs —
a_row_is_data_a_new_family_opts_in_without_a_code_change` is the data-not-code proof;
`verdict.rs — every_audited_fact_is_shipped` is the row pin.

**Verdict: DONE for the families that have rows; OPEN for the 71 that have none** — see §3.
---

## 3. The status-code catalogue — the largest provider cluster, and the largest open gap

### 3.1 The instruction

> "aaaalso consider all the errorcodes possible, if you can pull the entire catalogue that would
> really help for both the providers and the softwares and then configure the tool to handle them
> in the best possible efficient manner"
> — `TOTAL-PROMPTS.MD` **prompt 343** (lines 3166-3168)

> "Build the most COMPLETE error-code catalogue possible for LLM API providers and AI client
> software… For each of these provider families, enumerate every documented HTTP status +
> provider-specific error code/type string… Include: status code, machine-readable code/type…,
> Retry-After semantics, and the correct CLIENT action (retry same key / rotate key / bench key /
> drop model / fail fast / pass through). Where a provider returns non-standard codes (NVIDIA 401
> JWT-serialization, 410 EOL, 503 Overloaded; 402 zero-balance at Token Harbor; 503 max_wait_ms at
> NVIDIA), document them explicitly… Design the tool's error taxonomy: a single Go enum/table
> mapping (family, status, code substring) to an action, with priorities… Specify the exact table
> to implement in Go… and the tests to prove each mapping."
> — `TOTAL-PROMPTS.MD` **prompt 344** (lines 3170-3180)

**Class: instruction, standing.** This is the prompt the whole provider-status architecture exists
to answer, and it is explicit about the output: a table, and a test per mapping.

### 3.2 Where the catalogue lives (the evidence base — DONE)

`rust/docs/providers/` — **100 family folders**, each carrying `README.md`, `status-codes.md`,
`messages.md`, `behaviours.md`, plus `PROGRESS.md` and `README.md` at the directory root. The
real-world layer above them is `rust/verify/research/PROVIDER-BEHAVIOUR-MATRIX.md`, which covers
every one of the 100 families across six scenario axes (health, billing, rate limit, credential,
failure triage, nested id) with a per-family coverage ledger and a **Section NE** for the pairs with
no citable evidence — recorded as holes rather than guessed.

**Verified.** `PROVIDER-BEHAVIOUR-MATRIX.md`'s own scope statement plus the coverage ledger
(100 rows, `H/B/R/C/F/N` marks).

### 3.3 Where the table lives (PARTIAL — 29 of 100 families)

`rust/crates/omega-bridge/src/verdict.rs`:

| | count |
|---|---|
| Hand-written `FamilyStatusRule` rows | **11** — OpenRouter ×3, VENICE, STABILITY, ANTHROPIC ×2, HMS, COARENA |
| `AUDITED_FACTS` tuples (dense form, built into rows by `build_shipped_rows`) | **106** |
| **Total shipped rows** | **117** |
| **Families with at least one row** | **29** |
| Family folders with **no** row | **71** |

The 29 families that carry rows: `openai, kimicoding, zhipu, zai, qianfan, dashscope,
dashscopeintl, ark, hunyuan, featherless, litellm, openrouter, nanogpt, aimlapi, cerebras,
stepfun, cloudflaregateway, cloudflareworkers, heliconegateway, upstage, tokenharbor, sarvam,
requesty, kilocode, anthropic, hms, coarena, stability, venice`.

Row-count leaders (where the corpus documented the most codes to split): QIANFAN 15, ZHIPU 14,
ZAI 14, KIMICODING 9, DASHSCOPE 9, DASHSCOPEINTL 9, ARK 6, HUNYUAN 4, OPENAI 3.

**Verified.** `verdict.rs — every_audited_fact_is_shipped` ("Every fact in `AUDITED_FACTS` reaches
the shipped table: the builder drops nothing") and `verdict.rs`'s shipped-rows pin at
`rows.len() >= 11 + AUDITED_FACTS.len()`. The per-row behaviour is asserted in
`scenario_tests.rs`.

### 3.4 The finding: ~71 families with documented hard blocks and no row

The brief names ~20 families whose corpus documents **a hard block wearing a transient's clothes
with no shipped row yet** — SAMBANOVA, MOONSHOT, XIAOMIMIMO, SPARK, OPENCODEZEN, ENVOYGATEWAY,
KONGAI, VERCELAIGATEWAY, OPPER, MISTRAL, FRIENDLI, TOGETHER, MINIMAXINTL, TOKENROUTER, CHUTES,
GEMINI, KILOCODE, NOVITA, ZENMUX, DMXAPI. **That is confirmed, and it is an undercount: the true
number is 71.** Each of the 20 below is a corpus row whose verdict the generic table gets wrong or
incomplete, read directly from `rust/docs/providers/<FAMILY>/status-codes.md`:

| family | the corpus row | what the generic table does instead |
|---|---|---|
| SAMBANOVA | 429 `insufficient_quota` — "an allowance ceiling, not a transient window… a retry without the tier change fails the same way" | 429 → `LimitScope::Model`, bench-and-rotate: a lie about recoverability |
| MOONSHOT | 429 when `error.type` is `exceeded_current_quota_error` is PERMANENT; 403 is an org IP-allowlist with "no client-side fix and no retry that changes the outcome" | 429 → Model rotate; 403 → Account with no action/destination |
| XIAOMIMIMO | 402 "Insufficient account balance"; 403 covers **two** causes (geo restriction, risk-control restriction) with one remedy — "Create a new API Key" | 402/403 → Account scope, but the remedy is not carried |
| SPARK | ten 400 codes (`10005`, `10013`, `10163`, `10224`…) in `error.code`, several policy-scope; 429 quota codes | 400 → `LimitScope::None` passed through; no reason code |
| OPENCODEZEN | `429 invite_quota_exceeded`; `403 missing_scope`/`insufficient_role`; and "**the trap**: PERMANENT REJECTION — everything else" | no row |
| ENVOYGATEWAY | a `429` from a **suspended tenant** (`requests_per_unit: 0`) is "a real zero limit and suspends the matching tenant; it does not mean 'use the fallback'" — PERMANENT REJECTION expressed as a 429 | 429 → Model rotate forever |
| KONGAI | every status is "PERMANENT REJECTION **unless the operator adds it to `failover_criteria`**"; the 413 default is `0` = no limit, so a deployment that never sets it never 413s | no row; the operator-configuration dependency is invisible |
| VERCELAIGATEWAY | `402` whose `type` **is not** `quota_for_entity_exceeded` → "Add AI Gateway Credits"; `402` with `quota_for_entity_exceeded` → a budget window that "clears on the budget's window" (daily/weekly/monthly/none) | 402 → Account via `is_auth_failure`'s `401..=403` arm; no split, no destination |
| OPPER | 402 is "a monthly calendar block, not an overload… **Adding credit does not clear a budget block because the limit applies to spend, not account balance**" — the exact inverse of the generic reading | 402 → Account, implying "add credit" clears it |
| MISTRAL | 402 carries **sixteen** codes (`2308` out of credits, `2303` API budget exhausted, `2314` needs a subscription, `2309`–`2313` spending limits on five scopes, `2300` monthly cap) | 402 → Account; the code and the remedy are not read |
| FRIENDLI | 429 is documented as "a tier ceiling, so persistent until the tier changes or the caller slows" | 429 → Model rotate |
| TOGETHER | 429 is TRANSIENT **when serverless** and "a quota ceiling when dedicated-endpoint GPU quota" — one status, two verdicts | 429 → Model rotate, no split |
| TOKENROUTER | management-plane 401/403; inference 401 with `code` as the **empty string** ("the HTTP status is the only numeric signal"); concurrency limit with **no status attached** | no row |
| CHUTES | 402 — "an account balance problem; private invocations may depend on the **private chute owner's** balance, not the caller's" | 402 → Account; cannot name whose balance |
| GEMINI | 402 `payment_required` — "**Don't retry: the request won't succeed**"; 400 `failed_precondition` = disabled billing | 402 → Account, no action |
| NOVITA | 403 is the documented status for a **missing or invalid API key** on the LLM surface (`INVALID_API_KEY`) — "the 401-shaped check misfiles here" | 403 handled generically, but the misfiling is not named |
| ZENMUX | three distinct 402 codes: `insufficient_credit`, `reject_no_credit`, `quote_exceeded` (the last "clears on the quota window") | 402 → Account, one verdict for three conditions |
| DMXAPI | 403 "Token group disabled… usually a token permission problem or the token's quota is used up"; 401 with the docs' own triage — "switch models to test whether your API key is correct; if other models work normally, contact the administrator" | no row; the "other models work" discriminator (a per-key, not per-model, condition) is invisible |

And the sharpest instance is the family the operator lives on:

**NVIDIA has no row at all.** The corpus and `docs/INSTRUCTIONS-FULL.md` both record the
operator's own live example:

> "router policy class \"default\" queue max_wait_ms limit reached (current=15000, limit=15000)",
> `"type":"Overloaded","code":503,"details":{"policy_class":"default","limit_kind":"max_wait_ms","current":15000,"limit":15000}}`
> — `TOTAL-PROMPTS.MD` **prompt 164** (lines 1047-1055), the operator quoting a live Crush TUI

This is a **per-model queue** (`max_wait_ms=15000`, policy class "default"), distinct from a rate
limit: `docs/INSTRUCTIONS-FULL.md` records the measurement that "the 503 `queue max_wait_ms` is
keyed by **model id** (per API key/account), not by source IP", and that the daemon's own probe
traffic (~288 probes every 2 min) was the cause of the cold models behind it. The generic table's
≥500 → `Model` pair bench for `overload_bench` (30 s default) is roughly the right scope but the
**cause** and the fix (stop probing that model so hard) are not carried, and the other two
documented NVIDIA shapes — the 401 `Invalid JWT serialization: Missing dot delimiter(s)`
(prompt 283, lines 2601-2606) and the 400 `Validation: Max tokens must not exceed 1048576` — have
no rows either. NVIDIA's own `rust/docs/providers/NVIDIA/status-codes.md` says the status catalogue
is **"Not established"** for the hosted API, which is honest about the docs and silent about the
three shapes the operator has personally measured.

### 3.5 Was this work asked for earlier and never done?

**Yes — and the record says so.** The prompt that asked for the table is 343/344 (2026-12-11 era
by its neighbours), which also asked for "the tests to prove each mapping". `PROMPT-INSTRUCTION-MATRIX.md`
row 344's own re-check verdict and the `PROVIDER-STATUS-ARCHITECTURE.md` design both record the
state at their dates: the corpus had the facts in prose with verdict labels ("PERMANENT REJECTION"
vs "TRANSIENT OVERLOAD") and **no code read it**. The rows that ship today (117, 29 families) are
that work, landed — `verdict.rs`'s header says plainly they are "the first transcriptions of the
corpus, not the whole inventory: benoit's family-by-family audit is what fills the rest, and a count
pin keeps the shipped rows and the audit from drifting apart". So this is **partially old work,
completed for 29% of the families, and the remaining 71 are known, named, and not done**. The
count pin (`every_audited_fact_is_shipped`) pins the *shipped* rows against each other; it does
**not** pin the shipped rows against the 100-family inventory, which is the pin the design asked
for and which is missing.

### 3.6 One structural divergence from the design

`PROVIDER-STATUS-ARCHITECTURE.md` §2 option (c) recommended the rows live in **settings**
(`providers.families` / a `status_rules` section), shipped as defaults the way `PROVIDER_SEEDS`
seeds the 100 families, and passed to the bridge as plain data through `Config`. The shipped
implementation is option (d): an **embedded table in the bridge**
(`verdict.rs — AUDITED_FACTS`), with a `set_family_rules` seam (`server.rs — set_family_rules`,
`Config.family_rules`) that **nothing calls**. `grep -rn set_family_rules` returns only the
definition. So the rows are not operator-overridable without a rebuild, they are a second copy of
the corpus, and they are uncountable against the inventory — the three reasons the design rejected
(d) as the home. The seam is built; the feed is not.

**Verdict: PARTIAL.** Evidence base DONE (100 families). Table PARTIAL (117 rows, 29/100 families,
the 20-family gap confirmed and undercounted). Settings-fed overridability OPEN (seam exists, no
caller).

---

## 4. Model capability is probed, never assumed — the session's central finding

### 4.1 The instruction, in three waves across the record

> "i want the tool to be able to know what kind of models its dealing with whenever it writing to
> the cofigs or testing whether its live or not so that it will use the correct end points and
> properly set the config"
> — `TOTAL-PROMPTS.MD` **prompt 85** (lines 705-707)

> "and also some models that support image inputs dont have it enabled"
> — `TOTAL-PROMPTS.MD` **prompt 104** (lines 794-796)

> "also the model discovering is still lacking, some models are being missed and the config entries
> are not giving the software the information to know whether the models accept media inputs or not
> and issues related to that aspect so expound it and research then fix properly"
> — `TOTAL-PROMPTS.MD` **prompt 296** (lines 2721-2723)

> "also the nvidia models jusk like i said before are still incomplete and the capablilities are not
> properly entered into the config like say image input and allthat which varies by configs too so
> fix that, a lot of the nvidia model are missing so ensure to find the issues and fix it properly"
> — `TOTAL-PROMPTS.MD` **prompt 304** (lines 2812-2814)

> "remember that in the beging of the tool creation that all the capabilities of the models must be
> probed before registration to ensure that it is valid instead of manually doing or blindly
> hardcoding values and the pressing concern also is that the more models are still missing so continue"
> — `TOTAL-PROMPTS.MD` **prompt 305** (lines 2816-2818)

> "you also need to investigate the config registration of the models and the probing for mode
> support, all the models say support for images are not available even though the models accept
> images. in the prompts i gave i remember saying that you should send actual images to them to know
> what will happen, thats how a real probe works not assume it doesnt and them register wrongly."
> — `PROMPTS-2026-12-17.md`, "Model capability must be probed, not assumed"

**Class: instruction, standing, and restated three times over the record** (85 → 104 → 296 → 304 →
305 → this session). The last statement is the operative one: *send actual bytes and read the answer*.

The measurement that settles it:

> "a real 8×8 red PNG sent to a model whose state records `image_support: ""` came back answering
> **'Red'**. The tool told every client `--supports-images false`."
> — `PROMPTS-2026-12-17.md`

### 4.2 Where the implementation lives — and it DOES live

This is the section where the previous audit is out of date. `PROJECT-PATH.md` Phase 1 rows 1-2 say
"**Image support is never probed**… Rust has no equivalent. It reads `capabilities.vision`, and when
a provider does not publish that field it records nothing." **Both halves of that are no longer
true.** The probe exists, it is wired into the live cycle, and the published-field reader it
describes is explicitly subordinated to it:

- `rust/crates/omega-agent-studio/src/service.rs — media_probe_body(model_id, modality)` builds a
  **real** 8×8 solid-red PNG (and a silent WAV, and a minimal MP4) from scratch — the doc comment
  names Go's `probeChatMedia` and says the fixtures are the port's own, not vendored placeholders.
  The image part is `{"image_url":{"url":"data:image/png;base64,<tiny_red_png>"}}` with the question
  "what color is this image? answer with one word".
- `service.rs — Prober::probe_chat_media(model_id, modality, deadline)` sends it, with
  **per-modality deadlines** (`media_deadline`, Go's `mediaProbeContext`) so "a slow media endpoint
  cannot hold a provider slot for the whole cycle", and on **the route this model is actually served
  from** (`api_url(&self.base_url, &self.route(model_id))`) — a model served from a named route is
  not media-probed on a route that would 404.
- `service.rs — classify_media_answer(modality, status, body)` and `read_media_answer(modality, text)`
  **read the answer**, not just the status: an image fixture that is solid red has one knowable
  answer, and the words a model uses for pure red (`red`, `crimson`, `scarlet`) are
  `MediaVerdict::Reads`. A silent WAV has the silence vocabulary. Video is structural (the fixture
  carries no essence a model could describe, so acceptance is all the bytes can establish).
- `service.rs — MediaVerdict {Reads, Rejected, AcceptedButUnread, Unknown}` — the **third state**,
  reported rather than collapsed: "the bytes were accepted and the answer did not show the media was
  read" is neither support nor refusal, and it is logged once per re-check window rather than
  silently becoming one of the two things it is not.
- `service.rs — compute_plan_timed_with_errors`'s `set_media_support` writes the verdict into
  `image_support` / `audio_support` / `video_support`, and an **inconclusive verdict keeps the
  previous cycle's word** — "a rate limit during one probe must not un-establish a fact an earlier
  probe paid for".
- The probe is **wired into the live cycle**: `service.rs`'s cycle builds `media_targets` from
  `models_to_probe` gated on `media_recheck_interval` and the absence of any prior verdict, and
  calls `prober.probe_all_full(&models_to_probe, concurrency, &media_targets, deadline, cancelled)`.
- The **published field is a floor, not a ceiling**: `service.rs` reads `capabilities.vision` from
  the provider's catalog into `catalog.vision`, and `apply_catalog_meta` turns that into
  `image_support = "yes"` **only when a probe has not already said `no`**. The test
  `a_declared_vision_capability_is_a_floor_and_the_probe_still_wins` pins exactly this: the declared
  model gets `yes` ("the provider's own statement is a fact, not a hint to ignore") and the
  probed-no model keeps `no` ("a conclusive probe beats the declaration: it sent the bytes").

The chain to the client: the daemon's state files carry `image_support`, the bridge reads them
through `server.rs — load_model_state` and `model_modalities(model)` (`image_support` non-empty →
`"image"`, and likewise audio and video; nothing established → `"text"`), and the catalog entry
carries `modalities` into `/v1/models` and into `payload_violation`'s modality arm.

**Verified.** `service.rs` carries the end-to-end tests, and one of them is the operator's proof
written down as an assertion: `the_image_the_probe_sends_is_a_real_eight_by_eight_red_png` (the
fixture is built from scratch and asserted to be exactly what the operator sent), plus
`a_model_that_reads_images_is_registered_as_taking_images` (the "Red" answer reaches
`image_support`), `a_model_that_takes_the_bytes_but_cannot_read_them_is_reported` (the third state),
`the_fold_records_what_the_probe_established_and_keeps_what_it_did_not` (an inconclusive verdict
keeps the prior word), `media_bytes_are_sent_only_for_the_models_the_fold_decided` (the
`media_targets` gating), `a_declared_vision_capability_is_a_floor_and_the_probe_still_wins`, and
`a_hung_media_endpoint_does_not_hold_the_cycle` (the per-modality deadline).

### 4.3 The one thing that makes the probe not run in the daemon process

`probing_enabled` defaults to **true** (`omega-settings/src/defaults.rs`), and the installer's
forced override was removed in commit `44fbc11` ("the installer then made probing impossible to turn
on. It wrote a fixed 'probing off' into every service unit it installed, and the environment overlay
is read after the settings file, so an operator who enabled probing in their settings had it
overridden on every start. The settings file is now the only place that decision lives").

But the *Linux* service units deliberately split it: the daemon unit carries
`Environment=OMEGA_PROBING_ENABLED=false` and the **sync** unit/timer carries
`=true` (`omega-installer/src/lib.rs — CONFIG_RECOVERY_UNIT`, `SYNC_UNIT`). So the modality probe
runs in `omega-auto-services once` on the timer (`cli.rs` — the `once` mode calls
`surfaces.service.run_cycle()` when `probing_enabled`), **not** in the long-lived daemon. That is a
deliberate architecture (probing is slow by design and must not tie up the serving process), and it
means `PROJECT-PATH.md`'s "Phase 1 is done when a client config states what the model **actually
does**" is gated on the timer interval, not on a restart.

### 4.4 The remaining gap on this axis

**The bridge never probes.** Everything above is the daemon. The bridge reads the state file the
daemon wrote; it sends no bytes of its own to establish a modality. Two consequences:

1. A model whose state file has never been probed (a family just discovered, or the sync timer has
   not fired since) has `modalities == ["text"]`, and `server.rs — payload_violation` will then
   **refuse a request carrying images** with "this request carries N image part(s) but model X
   accepts text; send text only". The refusal is honest about what the bridge knows, and it is the
   right shape for a condition the caller cannot clear — but it is a *preflight* refusal built on an
   *unestablished* fact, which is the shape of the defect the operator described.
2. The bridge's 8 MCP tools do not include a probe.

**Verdict: DONE in the daemon (the previous audit's "no equivalent" is stale), OPEN for the bridge.**

---

## 5. Probe-before-registration — the rule stated as pre-existing

> "i did say something that before a model is ever registered that it must respond to a probe with a
> valid message as a response"
> — `PROMPTS-2026-12-17.md`, "The probe-before-registration rule, stated as pre-existing"

> "the script is not discovery proof, models like deepseek are currently not available in crush but
> are currently reachable which should not be, all the models that are live and running must be
> accessible to crush so know why that is"
> — `TOTAL-PROMPTS.MD` **prompt 79** (lines 674-676)

> "no thats not it, i meant that deepseek was reachable but the service didnt capture it to register
> it in the config, meaning it skipped it entirely"
> — `TOTAL-PROMPTS.MD` **prompt 80** (lines 678-680)

> "but also one more thing, you should device a function or architecture that will know when new
> models come in, their context size and reasoning and whethere they're free or not maybe by
> prompting them to see if they error or something like that and esure that everything is perfected
> entired and setup into all the configs and are in perect health"
> — `TOTAL-PROMPTS.MD` **prompt 212** (lines 1270-1272)

**Class: instruction, standing.** Note the asymmetry prompt 212 sets up — discovery must *include*
a reachable model and *exclude* an unreachable one, and "maybe by prompting them to see if they
error" is the operator independently inventing the probe.

### 5.1 Where it lives — implemented, with the operator's own measurement in its doc comment

`rust/crates/omega-agent-studio/src/capability.rs — probe_registers(result, previously_ok) -> bool`:

```rust
pub fn probe_registers(result: Option<ProbeResult>, previously_ok: bool) -> bool {
    match result {
        Some(ProbeResult::Ok) => true,                                    // a completion: the only fresh registration
        Some(ProbeResult::Dead) | Some(ProbeResult::NotRouted) => false,  // the model is not servable on this key
        Some(ProbeResult::Auth) | Some(ProbeResult::Transient) | Some(ProbeResult::Overloaded)
        | None => previously_ok,                                          // an earlier cycle's fact stands
    }
}
```

Its doc comment restates the instruction **verbatim** and carries the measurement that motivated it:
"The sweep it came from found 33 listed NVIDIA models of which 16 answered 404, 10 a limit and 7 a
timeout — and the allowlist the tool wrote carried all of them: a request to one failed at the
provider instead of being routed around. The live proof is in the state files: 84 listed models, 16
ever `ok`, 59 failing models registered in `nvidia1-models.rc` anyway."

The caller is `service.rs`'s cycle (`if capability::probe_registers(results.get(id).copied(),
previously_ok)`), whose comment names the defect it replaced: `_ => available.push` — "which is how
59 models that never answered validly reached nvidia's client allowlists while the state file
recorded them as failures".

There are two gates, and they are different questions:

| gate | symbol | question |
|---|---|---|
| the **registration** gate | `capability.rs — probe_registers` | did this model answer a probe with a valid message? |
| the **shape** gate | `capability.rs — gate(&capability)` → `Registration::{MayRegister, NotProbed, Inactive, ShapeUnknown}` | are the facts a client needs established (context window, effort levels, capabilities)? |

`gate_catalog` in `service.rs` runs the shape gate over the allowed models. The `NotProbed` arm
("Never attempted is its own answer, and it comes first: everything below presupposes a probe
happened") and `ShapeUnknown(["context window"])` are the two states a published-field-only
implementation cannot see.

### 5.2 The 16-of-33 NVIDIA 404s — what the tree does and does not carry

**What the tree carries:**

- Per-model routes are **honoured by the prober**: `service.rs — Prober::route(model_id)` returns the
  catalog's own `endpoint` for that model, and the cycle wires `prober.set_routes(catalog.endpoints)`
  in two places (the main cycle and `runLimitRecheck`). `catalog.endpoints` is populated from the
  provider's own JSON (`entry.get("endpoint")`, service.rs ~1719). So a model served from
  `/v1/chat/completions` rather than `/chat/completions` — Go's documented reason for the field
  ("probing it on /chat/completions would 404 and drop a working model from the allowlist") — is
  probed on the right route. **This closes the PROJECT-PATH Phase 1 row 3 for the daemon.**
- A 404/410 is `ProbeResult::NotRouted` and therefore **never registers** (`probe_registers`), so the
  16 do not reach the allowlist. This is what prompt 400 ("and if bare is 404 then dddont use it")
  asked for.
- Models served only on a non-chat route are excluded with a named reason rather than registered as
  broken: `service.rs — non_chat_models()` + the cycle's exclusion loop writes
  `prior.excluded = true` and `last_error = "served only on POST <route>, not a chat model"`.

**What the tree does not carry:**

- **The bridge relays to `{base_url}/chat/completions` for every model.** `server.rs — forward_chat`
  builds `format!("{}/chat/completions", account.base_url.trim_end_matches('/'))` unconditionally.
  The `CatalogEntry` carries the route in the catalog fetch, and `refresh_catalog` filters out
  non-chat routes with `is_chat_route` (which accepts only `/v1/chat/completions`,
  `/chat/completions`, `/v1/completions`), so a model on any other route is **absent from the bridge
  catalog** — while the daemon, using the same `is_chat_route`, also excludes it from the allowlist.
  The two agree, which is the good news. The gap is that a model on a *chat* route with a different
  path is excluded and a model on `/v1/completions` is included but relayed to `/chat/completions`.
- **No live re-measurement of the 33/16 figure exists in the tree.** The number lives in a doc comment
  in `capability.rs`. Nothing probes NVIDIA's catalog today and counts.
- `omega-cmd-verify-endpoints` exists as a probe binary (`probe_model`, `probe_endpoint`), which is
  the operator's "verify-endpoints CLI" from the Go-era research; whether it is run against the
  33-model sweep is not established by anything on disk.

**Verdict: DONE** (the rule is implemented, with the measurement and the defect it replaced both
named), with one **OPEN** sub-item: the bridge has no per-model route.

---

## 6. The context-window requirement — the one instruction with no implementation at all

### 6.1 The instruction, in its strongest form

> "crush has no way of knowing their context windows so the auto summarize feature doesnt work on
> our custom provider"
> — `TOTAL-PROMPTS.MD` **prompt 141** (lines 951-953)

> "not like auto summarise but like compact the session, there should be a way to tel crush the
> context window of the model"
> — `TOTAL-PROMPTS.MD` **prompt 142** (lines 955-957)

> "also ensure that you putted the correct context sizes"
> — `TOTAL-PROMPTS.MD` **prompt 145** (lines 967-969)

> "and that the ability to do that actually exists in the config doc of crush so research properly"
> — `TOTAL-PROMPTS.MD` **prompt 146** (lines 971-973)

> "the context handling and thinking level needs work so fix that botn in crush and tokenhabor"
> — `TOTAL-PROMPTS.MD` **prompt 208** (lines 1252-1254)

And the requirement stated as a **system property**, not a lookup:

> "Hosted NIM / integrate.api.nvidia.com/v1: GET /v1/models lists model IDs, but it does not expose
> a usable context-length field… The deployed limit is often only revealed when a request is
> rejected: the HTTP 400 payload can include details.limit, e.g. limit: 262144. Tools that need the
> actual deployed context window therefore probe the endpoint or parse validation errors. TEST THE
> THEORY USING PYTHON"
> — `PROMPTS-2026-12-17.md`, "The context-window probe theory"

> "so there is no way to get accurate context size for all models…"
> — `PROMPTS-2026-12-17.md`

> "this is how we can get the real context of the models, send decreasing data sets to it, if it
> lands at a point and stops erring then we know that is the real limit… we will get 50 probes to get
> to the actual context size. that works for nvidia only since the rest do everything properly."
> — `PROMPTS-2026-12-17.md`

**Class: instruction, standing.** The last quote is the operative one, and the operator's own framing
of the whole requirement — *"a system that can independently handle that on its own using the
provider's api"* — is what it means concretely: **a 50-probe binary search against the live
endpoint**, not a documentation lookup, and not a value a human writes into a table. The line number
for that framing is not in `TOTAL-PROMPTS.MD` or `PROMPTS-2026-12-17.md` as recovered; the mechanism
quotes above are.

**The theory held, and it produced two limits, not one:**

> "Measured: `max_tokens` 99,999,999 → `Validation: Max tokens must not exceed 1048576`. A binary
> search on prompt size then found the **input** ceiling at ~8.38M chars accepted / 8.39M rejected —
> about 2M tokens, **beyond** the output ceiling. Two different limits."
> — `PROMPTS-2026-12-17.md`

### 6.2 What the implementation actually does — a published-field reader, and only that

`rust/crates/omega-agent-studio/src/probeshape.rs`:

- `window_from_entry(entry, fields)` — reads the first of `DEFAULT_CONTEXT_FIELDS`
  (`context_window`, `context_length`, `context_window.tokens`, `max_model_len`) that resolves to a
  **positive JSON number**. A string, an object, a zero or an absent field reads as `None`, "rather
  than as zero" — the test `the_window_reader_reads_the_documented_spellings` pins each spelling
  (DeepSeek's plain `context_window`, OpenRouter's `context_length`, LLM7's nested
  `context_window.tokens`, Wafer's `max_model_len`).
- `FamilyProbe::context_route` + `context_path` — a per-family secondary fetch for a family whose
  window is not in the catalog entry. **Two families ship with one**: `xinference`
  (`/v1/models/{id}/runtime` → `runtime_context_length`) and `hms` (`/api/status` →
  `model.context_length`).
- `service.rs — Prober::fetch_context_windows(catalog, ids, deadline)` performs that fetch, with a
  careful refusal: "The account-level answer… A list of more than one model cannot be attributed, so
  the answer is skipped rather than spread" (`ContextFetch::unattributable`).

The window then flows: `apply_catalog_meta` writes it into `ModelState.context_window`;
`meta_from_state`'s `context_windows` map; the writers emit it as `context_window` / `max_tokens` /
`contextLength` / `maxContextLength` per client. Commit `44fbc11` fixed the loss that was happening
there ("Twenty-three of twenty-seven model lines reached Crush with no context window… for a model
whose one-million-token window was sitting in the state file the whole time"), and
`server.rs — refresh_catalog` carries it into the bridge's `CatalogEntry.context`, which
`payload_violation` uses for the preflight overflow refusal.

### 6.3 The finding: **nowhere** in the tree is there a probe, a binary search, or a validation-error parse

Verified by grep across every `rust/crates/**/*.rs`:

- No binary search or bisection over prompt size. No `details.limit` reader. No
  `max_tokens must not exceed` parser. No `Validation:` handler. No code that sends a deliberately
  oversized request to learn a ceiling. The only occurrences of `1048576` in the tree are
  `capability.rs`'s test fixture, `clients.rs`'s expected-config tests, and `probeshape.rs`'s
  spelling test — all **test data**, not a probe.
- No distinction between an **input** ceiling and an **output** ceiling. `ModelEntry` has one
  `context_window` and one `max_output_tokens`; `effective_context_window()` prefers the probed
  value then falls back to `limits.max_input_tokens`. The operator's measurement — input ~2M tokens,
  output 1048576, **two different limits** — has nowhere to be recorded.
- `omega-bridge/src/server.rs — payload_violation` refuses a request whose `text_estimate` exceeds
  `entry.context`, using the **published** value. A model whose deployed input ceiling is lower than
  its published `context_length` (which is exactly the NVIDIA case the operator measured) is refused
  *late*, at the provider, after the call is burned.
- `ModelEntry.context_window`'s own doc says `0` means "the upstream published no number, which is
  not the same as 'unlimited'" — correct, and it means an unpublished window stays unestablished
  rather than being probed.

**Verdict: OPEN — nowhere.** This is the only provider-side instruction in this categorisation with
zero implementation. Everything the operator asked for on this axis exists as a doc lookup plus a
writer path; the *system that independently establishes the limit using the provider's api* does not
exist. The measurement that would drive it (8.38M chars / 8.39M rejected, and the
`Max tokens must not exceed 1048576` validation body) is recorded only in
`PROMPTS-2026-12-17.md` — no code, no state field, no test.

### 6.4 The research prompts around it (141-154) are answered but unbundled

Prompts 147, 150, 151, 153 are web-research requests for authoritative context windows for named
NVIDIA NIM ids, and 152/154 ask whether a given id is even a conversational model with a token
window. Those are **answered** (`docs/INSTRUCTIONS-FULL.md` records the table, e.g.
`moonshotai/kimi-k3.1-pro → 1048576`, `nvidia/nemotron-3.5-lightning-30b-a3b → 1048576`, and that
the `nvidia*.state.json` files now persist `context_window` from catalog-advertised values). But an
answer in a markdown table is not the instruction. `ModelType`/`classify_model` does carry the
chat-vs-not distinction (so a non-conversational id is not given a `context_window`), and prompt
101's "avoid loading models that are outside free nvidia enpoints" is handled by
`allowed_models` + `tier_eligible`. The **sizes themselves**, once published, are trusted forever.

**Verdict for the cluster: research prompts ANSWERED (C/NOISE by the matrix's own classification);
the probe-theory instruction OPEN.**

---

## 7. Provider onboarding, the family inventory, and free/pro marking

### 7.1 The instruction

> "we're going to add another setup now, but its coarena.ai, so ill provide the api keys then youll
> set it up like we did for the nvidial models so i want you to research and prepare"
> — `TOTAL-PROMPTS.MD` **prompt 181** (lines 1121-1123)

> "remember to enusre properly provider env names and unique ones too… the tool must be able to know
> if an api key is pro so that it will be able to mark models that are free or pro, and if key is
> free then only free models are to be registered and it should be configurable to register both fre
> and pro models but must be marked properly lie the :free approach."
> — `TOTAL-PROMPTS.MD` **prompt 235** (lines 1873-1875)

> "remember, some of the models are not free so the tool must be able to know which is free and
> which is not free just like the prompt i gave the crush agent for the tool to know if an api key
> if pro or not and the be able to prefix :free for free models"
> — `TOTAL-PROMPTS.MD` **prompt 309** (lines 2840-2842)

> "youre to add excellent support for the top 20 popular providers and agent software configs too,
> but you must research on all of them extensively before anyyy implementations."
> — `TOTAL-PROMPTS.MD` **prompt 332** (lines 3036-3040)

> "READ-ONLY web research… Research these five LLM API providers precisely enough to add each as a
> first-class provider family in a Go tool that probes catalogs and writes client configs… For EACH,
> report: (a) auth header and key prefix; (b) model-list endpoint and JSON shape (include exactly
> where context length, pricing, and capabilities live, with a real sample entry); (c) chat endpoint
> path(s) and whether the OpenAI Responses API exists; (d) free tier… (e) rate-limit semantics (429,
> Retry-After format); (f) distinctive quirks the tool must handle… (g) official docs URL. Cite a URL
> per fact. Be exact; the implementer will write code directly from this."
> — `TOTAL-PROMPTS.MD` **prompts 333-336** (lines 3042-3088) — twenty providers in four dispatches
> (OpenAI/Anthropic/Gemini/Mistral/Groq; OpenRouter/Together/Fireworks/DeepSeek/xAI;
> Cohere/Perplexity/Cerebras/SambaNova/Azure; Ollama/vLLM/LM Studio/llama.cpp/LocalAI)

**Class: instruction, standing** — the 100+ families are this cluster's deliverable.

### 7.2 Where it lives

- **The inventory: `omega-settings/src/defaults.rs — PROVIDER_SEEDS`, 101 entries.** Each is a
  `Seed {prefix, display_name, key_prefix, base_url, wire_api, free_marker, free_suffix, tier_url,
  legacy_glob, bare_first_id, has_pricing, ... }`, and `default_families()` is "the only thing that
  turns it into `Family`" — a new family is a settings row, never a branch (rule 39).
  `live: false` marks the nine families the research proves cannot serve: GITHUBMODELS (retired
  30 July 2026), HYPERBOLIC, YI01 (410 `model_service_closed`), LAMBDA, ANYSCALE,
  VERTEXAI, WRITER, LIGHTNINGAI, and COARENA (503 `maintenance_mode` on the 2026-12-13 probe **and**
  the operator's own "dont integrate the coarena yet just the preparation is enough" — prompt 183,
  lines 1131-1133 — so both reasons agree and the entry ships present but off).
- **The evidence: `rust/configs/providers.100.md`** — one row per family with the researched facts,
  and `rust/docs/providers/<FAMILY>/` with the four per-family docs. AGENTROUTER is the 101st
  family, restored with live-verified evidence for "agentrouter is not even working at all"
  (`PROJECT-PATH.md`'s §"the gaps he found").
- **Free/pro: `service.rs — refresh_account_tier` + `TierAnswer`** reads the family's `tier_url`
  (Token Harbor's allowance endpoint "names the plan, so the daemon's tier"), and
  `allowed_models(&catalog, &account, &policy, has_pricing)` applies the family/global
  `free_only` policy. `entry_is_free` + the free-marker logic decide the id.
- **The free marker is per-family data**: `omega-bridge/src/catalog.rs — FREE_MARKERS` (OpenRouter
  and TOKENHARBOR and HMS `:free`; ZENMUX `-free`; TOKENROUTER **both**, marked with the hyphen
  because "a `:free` id collides with the method separator the Gemini surface splits a model id on
  (`models/<id>:generateContent`)"); `FreeMarker::from_name` accepts a settings row unchanged, and
  `Family.free_marker` is the settings datum — but the doc comment says the consumer that reads that
  row does not exist yet, so `FREE_MARKERS` is the interim table. **Same seam, same state, as
  `set_family_rules`: built, unbuilt-to.**

**Verified.** `defaults.rs — every_researched_family_ships` is the 101-family pin (§2's verified
list); `service.rs`'s tier tests (`a_tier_endpoint_naming_a_pro_key_yields_tier_pro`,
`a_tier_endpoint_naming_a_free_key_reads_as_free`, and the `Tier::Unknown`-with-no-endpoint
crash-safety test); `server.rs — refresh_catalog_free_marker_follows_go_rule` and the `:free`-marker
test in the same module; `catalog.rs`'s `served_id` test pinning the exact two-slash case.

**Verdict: DONE** for the inventory (101 families as data) and for free/pro marking. The per-family
*status* facts are the part that is 29% done (§3).

---

## 8. Live limits, rate-limit queues, and key rotation

### 8.1 The instruction

> "also since the tool is always running in realtime it should know when a model has reached it lmit
> or the provider (api key) itself and update the configs properly and will keep monitoring it till
> its lifted and the mcp must use that too to do its rotation and other related tasks"
> — `TOTAL-PROMPTS.MD` **prompt 239** (lines 1889-1891)

> "if multiple keys are available i the env to rotate the keys properly for each model or something
> similar till usage limit is exceeded"
> — `TOTAL-PROMPTS.MD` **prompt 235** (lines 1873-1875)

> "also i realised we're still using the providers directly instead of the tools mcp by default so
> fix that too"
> — `TOTAL-PROMPTS.MD` **prompt 355** (lines 3247-3249)

> "listen even with the omega bridge it should be toggleable to say spread the providers an api key
> and rotat them all properly so ensure to keey that option"
> — `TOTAL-PROMPTS.MD` **prompt 363** (lines 3311-3313)

> "also i want the mcp to properly spread requests between all available providers properly (same
> providers not all togethers -- nvidia1-... not nvida - coarena) to prevent the overload errors and
> it should never silently fail from that error but immediately route to the next available api
> variant."
> — `TOTAL-PROMPTS.MD` **prompt 364** (lines 3315-3317)

> "ERROR Service Unavailable {"error":"no eligible account for stepfun-ai/step-5-preview"} fix the
> error and give the actual message as to what really happened from the error code but ensure that
> the mcp is properly routing the requests in even share across every apikey for that specific
> provider."
> — `TOTAL-PROMPTS.MD` **prompt 384** (lines 3486-3492)

> "listen, the limit of nvidia is per model not per key, the entire 5 nvidia providers are blocked
> even though only a few differnt models are running which shouldnt be… the routing should be more
> smarter for all the provider at the same time not just the nvida providers"
> — `TOTAL-PROMPTS.MD` **prompt 842** (lines 7161-7163), restated with the second live log at
> **prompt 843** (lines 7165-7175)

> "the too many request should be ignored."
> — `PROMPTS-2026-12-17.md`, "The gaps he found that nobody had reported"

### 8.2 Where it lives

**Live limit tracking.** `service.rs`'s probe path: 429 → `record_limit(model, "rate")` +
`Transient`; 402 → `record_limit(model, "balance")` + `Dead`; 503 → counted and waited out;
`set_model_limit` / `clear_model_limit` persist `limit_kind`/`limit_until`/`limit_reason`;
`limited_map(state, now)` derives the allowlist metadata with an until-time and a reason;
`unavailable_map` derives the rest. The writers read it as `AllowlistMeta.suppressed`, and a
suppressed model is dropped from the allowlist unless `keep_limited` — which is
`!cfg.drop_limited_models`, an operator toggle defaulting to **true** (`defaults.rs`:
`drop_limited_models: true`). This is what prompt 458 ("also remove the limit status from the tool,
its really interrupting", lines 4160-4162) asked for and it is implemented as *suppression*, not as
an emitted status line.

**Per-model, not per-key.** The bench scope is the pair, not the account, by design:
`omega-bridge/src/upstream.rs — LimitScope::Model` for 429 with the comment "a model's limit must
leave that account serving every other model and every other account serving that one", and
`bench_scope(pair, ...)` in `forward_chat`'s rotation. Prompt 842's complaint ("the entire 5 nvidia
providers are blocked even though only a few different models are running") is answered by
pair-scoping; what is NOT answered is that the pair is (account × model), so five accounts running
one model each is five separate pairs — but the *upstream* condition NVIDIA's `max_wait_ms` names is
per-**model** across accounts, which no scope vocabulary expresses. That is the same missing row as
§3.4.

**The rate-limit queue.** `server.rs — forward_chat`'s `WalkOutcome::Limited` arm holds a
pair-scoped 429 that **time clears** rather than failing immediately, bounded by
`BridgeTunables::limit_queue` / `limit_queue_capacity` / `limit_queue_retries`, "the earliest gate
that still fits the deadline: a request is held for the pair that recovers first, and never past the
budget it was given" — and it holds only the shapes it should: "not a hard block (the operator
clears those…), not an account-wide quota window… and not a gate longer than the deadline".
Operator-tunable end to end (`omega-settings` `bridge.limit_queue*` → `config.rs` →
`bridgemcp.rs — bridge_tunables` and the serving `bridge_runtime`).

**Even spread across a provider's keys.** `forward_chat` walks `eligible_accounts` least-used first
with the retry/rotation loop; `server.rs`'s tests cover the fairness property (a request that
answers 429 does not make the same account look least-used forever).

**Verified.** `upstream.rs`'s scope tests (`for status in [429, 404, 410, 500, 502, 503, 504]`),
`retry_after_accepts_seconds_and_an_http_date`, the OpenRouter in-flight-budget pair-bench test,
and `service.rs`'s limit-record tests.

**Verdict: DONE** for live limits, suppression, pair-scoping, rotation, and the 429 queue. **OPEN**
for the two things prompt 239 also asked and which are absent: "the mcp must use that too" (the
MCP surface is a second bridge instance, §1) and the per-model-across-accounts scope that prompt
842 describes.

---

## 8A. The remaining provider clusters, in one pass

These are the smaller provider-side clusters in the record. Each is categorised the same way.

### 8A.1 The 422 / content-safety cluster (2026-12-13 era)

> "Research: OpenAI-compatible API (like NVIDIA NIM integrate.api.nvidia.com/v1) returning 422 with
> base64 images in message history. Common causes: image too large, unsupported image format,
> content policy violation on image content (faces, people), or the API rejecting image_url content
> type in certain message arrangements. What are workarounds? Sending images as separate user
> messages vs tool results? Size limits? Does NVIDIA NIM support vision input via OpenAI chat
> completions format with image_url content parts? What is the max image size?"
> — `TOTAL-PROMPTS.MD` **prompt 123** (lines 872-876); see also **124** (lines 878-882, the
> `content safety screening` 422), **125** (lines 884-888, Crush's 422 handling), **127**
> (lines 894-896, "it also mostly happens when multiple images have been uploaded"), **128**
> (lines 898-900, "why not check the actual max image attachments of the nvidia providers before
> making any changes")

**Class: instruction** (128 — establish the cap before acting on it) wrapped around three research
prompts (123-125, answered).

**Where it lives.** The cap is per-account data, because the corpus says it is: `server.rs —
payload_cap_violation(facts, policy)` applies the account's own image-count and byte caps from
`PayloadPolicy`, and the rotation "tries the next account; if EVERY account is over its cap the
request is refused with the cap named" — never benched, because the condition is the caller's to
clear. CEREBRAS's per-plan caps (Free Trial 2 images / 10 MiB, Developer 10 / 10 MiB) and
ANTHROPIC's per-endpoint 128 MB are the corpus rows behind it. The structural checks
(`data:` URI, decodable base64, image media type) are `structural_payload_violation`.
ARK's `sensitivecontentdetected` / `riskdetection` and NANOGPT's `content_policy_violation` are
Caller-clear rows in `AUDITED_FACTS` with LimitScope::None — bench nothing.

**Verified.** `verdict.rs — payload_shape_rows_bench_nothing` and the content-policy tests in
`verdict.rs`'s test module (the planted fake-key redaction test is the same discipline
`redact.rs` ships).

**Verdict: DONE** for the caps and the classification; the *session-level* repair of a session that
has hit the 422 (prompt 135's "if it remains 1 image befor the error let it reset it properly") is
the software half's sanitise work and is not counted here.

### 8A.2 The auth-failure cluster

> "and i also get ERROR Unauthorized Header of type `authorization` was missing"
> — `TOTAL-PROMPTS.MD` **prompt 90** (lines 725-729)

> "unexpected status 401 Unauthorized: {"status":401,"title":"Unauthorized","detail":"Invalid JWT
> serialization: Missing dot delimiter(s)"}, url: https://integrate.api.nvidia.com/v1/responses,
> request id: e6515f4f… fix that real quick"
> — `TOTAL-PROMPTS.MD` **prompt 283** (lines 2601-2606)

> "Ran into this error: Authentication error: Authentication failed for
> https://coarena.ai/api/v1/chat/completions. Status: 401 Unauthorized. Response: No API key was
> sent. Send your Coarena key as "Authorization: Bearer coa_..." or "x-api-key: coa_..."."
> — `TOTAL-PROMPTS.MD` **prompt 352** (lines 3226-3230); **353** (lines 3232-3239) is 100milionseek's
> identical shape, **368** (lines 3331-3338) the 503 http2 timeout, **371** (lines 3348-3356) the
> bridge's own 401 plus a connection-refused, all pasted from Goose

**Class: instruction** — the credential must reach the provider in the shape the provider publishes,
and a credential refusal must not look like a caller error.

**Where it lives.** `server.rs — credential_headers(account, forwarded)` writes `Authorization:
Bearer <key>` by default, and for an account that names its own header it writes the **bare key**
under that name — AgentRouter's `x-api-key` plus the three Claude-Code wire-image headers, because
"the WAF in front of that upstream refuses a bearer token". `WITHHELD_UPSTREAM_HEADERS` strips the
client's own credentials so they never travel upstream. On the inbound side the bridge accepts
Bearer, `x-goog-api-key` and `x-api-key` headers, and a `?key=` **query** credential only on the
Gemini surface. The NVIDIA `Invalid JWT serialization` 401 and Coarena's "No API key was sent" 401
are both account-scope refusals under `is_auth_failure`; neither has a family row naming what to do
(§3.4).

**Verified.** `server.rs`'s auth tests (the query credential authorises the Gemini route and nothing
else; the bare key under a named header; the withheld headers).

**Verdict: DONE** for the credential shapes; **OPEN** for the per-family action-and-destination on
the refusals.

### 8A.3 The onboarding cluster — new providers and new keys

Prompts 181-207 (coarena, deepai, Token Harbor, 100milionseek), 263 ("finish the deepai setup
first… they don appear in crush yet"), 302-303 (100milionseek and six HMS keys), 307-308 (six coarena
keys), 187/196-207 (four Token Harbor keys, "only the free models"), 200/204-206 (nvidia5).

**Class: instruction, standing** — a provider the operator names becomes a family with its accounts
discovered from the env, its models probed, and its config written.

**Where it lives.** `PROVIDER_SEEDS` (101 rows) + `legacy_glob` (the `nim*.env`, `tokenharbor*.env`
globs that discover the operator's keys), `bare_first_id` (tokenharbor, not tokenharbor1), the
unique env-name convention (`NVIDIA_AGENT_<n>`, `COARENA_AGENT_1`, `HMS_AGENT_<n>`) which prompt
235 required be "proper… and unique", and the `live: false` flag for the nine families that cannot
serve. `PROJECT-PATH.md` records the AGENTROUTER restoration as the fix for "agentrouter is not even
working at all".

**Verdict: DONE** for the 101 shipped families; each individual onboarding prompt is C/NOISE by the
matrix's classification (a one-off account addition, answered), except where it carried a standing
rule (187's "only the free models" → `free_only`; 308's coarena deferral → `live: false`).

### 8A.4 The per-IP / per-key 429 cluster — the one the operator reasoned from first principles

> "listen, im the one that supplied the api keys and they are all from different acconts, and since
> they're being treated as one somehow suggests that it is ip based"
> — `TOTAL-PROMPTS.MD` **prompt 176** (lines 1101-1103)

> "but we can utilize the wireguard vpn go package to use 4 separate ips since i already have proton
> vpn authorized on my system whic supports wireguard"
> — `TOTAL-PROMPTS.MD` **prompt 177** (lines 1105-1107)

**Class: intent** — a hypothesis the operator tested and, by `docs/INSTRUCTIONS-FULL.md`'s own
measurement, **disproved**: "the 503 `queue max_wait_ms` is keyed by **model id** (per API
key/account), not by source IP… accounts *are* separate for the 429 rate limits… They are not
separate for the per-model queue." Nothing in the tree implements per-account egress IPs (no
WireGuard, no per-account tunnel), and nothing should: the measured cause is per-model queue
capacity.

**Verdict: SUPERSEDED by measurement.** The correct answer is the per-model scope in §8.2 plus the
missing NVIDIA row in §3.4. The wireguard idea is the case where following the prompt would have
been wrong.

### 8A.5 "The too many requests should be ignored"

> "the too many request should be ignored."
> — `PROMPTS-2026-12-17.md`, "The gaps he found that nobody had reported"

**Class: instruction** — read as: a 429 must never reach the operator as an agent interrupt.

**Where it lives.** `server.rs — forward_chat`'s rotation: a pair-scoped 429 that time clears is
held in the rate-limit queue (`WalkOutcome::Limited`, bounded by `limit_queue`); the client never
sees the provider's 429, and if every account is limited the bridge answers its **own** 429
(`limit_message_with_reason`) carrying the widest `Retry-After` — "a raw relayed 429 from the last
account would say the wrong thing". A Time-clear verdict is by construction "never an interruption"
(`Clearer::Time`'s doc). Prompt 458's "remove the limit status from the tool, its really
interrupting" is the same requirement from the other side and is implemented as allowlist
suppression (§8.2).

**Verified.** `server.rs`'s rotation tests and the 429-queue tests.

**Verdict: DONE.**

---

## 9. Model ids, the nested provider path, and the 404 that the Rust bridge had

### 9.1 The instruction

> "hello ERROR Not Found {"error":"unknown model"} once you fix this error then copy out all the
> prompts from this session…"
> — `TOTAL-PROMPTS.MD` **prompt 391** (lines 3553-3566)

> "nemotron-3.5-super-vl-120b-a12b instead of nvidia/nemotron-3.5-super-vl-120b-a12b, i thinks thats
> the issues and its not only from nemotorn alone"
> — `TOTAL-PROMPTS.MD` **prompt 397** (lines 3588-3592)

> "but we dont need the private variants if they are ot available on the key so allow the tool to
> resolve and no etries of a non available model, it must be from the regitry in the configs that the
> errors come from or a bug in the mcp"
> — `TOTAL-PROMPTS.MD` **prompt 396** (lines 3584-3586)

> "and if bare is 404 then dddont use it"
> — `TOTAL-PROMPTS.MD` **prompt 400** (lines 3602-3604)

> "Operator's requirement… the model entry and resolution must use the FULL registry id with its
> NESTED provider path, never collapsed to the last segment… CatalogEntry.Model must keep the FULL
> upstream id ("moonshotai/kimi-k3.1-pro"), never the bare "kimi-k3.1-pro"… Audit the existing Rust
> resolve() bare-fallback logic: anything that strips to the last segment, or that treats only the
> first segment as the family, will mis-resolve nested ids — make it prefix-based against the entry's
> own family."
> — `TOTAL-PROMPTS.MD` **prompts 885, 886** (lines 7630-7648)

> "Operator's correction to my last message — the resolution key is the FULL SERVED ID, not the full
> provider id. Final rule… The nested provider/provider/model shape appears ONLY when the upstream
> genuinely nests… Never fabricate a second segment, never collapse one… A request naming only the
> provider id without the family ("moonshotai/kimi-k3.1-pro") does NOT resolve: it answers 404 with
> the served-models list carrying the full nested ids. This is a deliberate operator decision that
> differs from Go's resolve… so document the deviation on the resolution function."
> — `TOTAL-PROMPTS.MD` **prompt 889** (lines 7658-7666)

**Class: instruction.** Note the four-corrections arc (883 → 884 "only the full" → 887 "the full
**served** id not full provider id" → 888 "provider/provider/model but only if it is actually
nested" → 889 the final rule). The final rule is a **deliberate divergence from Go**, which the
operator required be documented rather than silent.

### 9.2 Where it lives

- `rust/crates/omega-bridge/src/catalog.rs — served_id(family, upstream_id)` — "family + '/', then
  the upstream's own id **in full**, with any leading family prefix already on it stripped so the
  prefix appears exactly once. Nested ids (moonshotai/kimi-k3.1-pro) keep every segment."
- `catalog.rs — family_of(served_id)` — "the segment **before the first slash**", so a two-slash id
  still resolves to its family.
- `catalog.rs — is_chat_route` + `refresh_catalog`'s route filter — the non-chat-route exclusion.
- `server.rs — refresh_catalog` — the parallel fetch, one thread per deduped account, `Model`
  keeping the full upstream id, first-family-wins dedup, sorted order, and `retainAccountModels` on
  a fetch error ("one flaky provider never truncates the catalog").
- `catalog.rs — mark_free` + `FreeMarker` — the marker decided before the dedup check, an id that
  already carries a marker left alone.
- The deliberate divergence: `resolve` keys on the **served id alone**; the provider-id-only form
  answers 404 with the served-models list carrying the full nested ids. `PROJECT-PATH.md`'s Phase 1
  does not list this; it was a live 404 the operator hit ("unknown model moonshotai/kimi-k3.1-pro")
  and prompt 879 is the brief that closed it.

**Verified.** `server.rs — refresh_catalog_fetches_full_provider_ids`,
`refresh_catalog_filters_non_chat_routes`, `refresh_catalog_retains_on_fetch_failure`,
`refresh_catalog_free_marker_follows_go_rule`; `catalog.rs`'s `served_id` test pinning the exact
two-slash case. Prompt 882 specified the acceptance matrix (three forms resolving, the upstream
receiving the provider's own id, a non-existent model 404-ing with the served list).

**Verdict: DONE.**

---

## 10. Where the operator's own examples land — a short ledger

| the operator's words | prompt (lines) | instruction or intent | where it lives | verified |
|---|---|---|---|---|
| "the statuses are for the providers… software specific crashes and errors are for the softwares" | `PROMPTS-2026-12-17.md` | instruction | `verdict.rs — Clearer` / `Provenance`; `upstream.rs — LimitScope` | yes — `scenario_tests.rs`, `every_audited_fact_is_shipped` |
| "you should send actual images to them to know what will happen, thats how a real probe works" | `PROMPTS-2026-12-17.md` | instruction | `service.rs — media_probe_body` / `probe_chat_media` / `classify_media_answer` | yes — declared-vs-probed test |
| "before a model is ever registered that it must respond to a probe with a valid message" | `PROMPTS-2026-12-17.md` | instruction | `capability.rs — probe_registers` + `gate` | yes — `NotProbed`/`Inactive`/`ShapeUnknown` tests |
| "16 of nvidia's 33 listed models return 404… and are still being registered" | `PROMPTS-2026-12-17.md` | instruction | `probe_registers`'s `NotRouted` arm + `Prober::route` honouring per-model endpoints | yes (the doc comment carries the sweep) |
| "a system that can independently handle that on its own using the provider's api" | `PROMPTS-2026-12-17.md` | instruction | **nowhere** | no — see §6 |
| "The deployed limit is often only revealed when a request is rejected… probe the endpoint or parse validation errors" | `PROMPTS-2026-12-17.md` | instruction | **nowhere** | no — see §6.3 |
| "two different limits" (input ~2M vs output 1048576) | `PROMPTS-2026-12-17.md` | instruction | **nowhere** — one `context_window` field | no |
| "you alone should do this analysis" (context analysis) | `PROMPTS-2026-12-17.md` | intent | — | n/a |
| "ill also have you use 10x inkling-2-small to handle the 100+ providers' setup… use it to give them a well focused implementation instructions" | `PROMPTS-2026-12-17.md` | intent (a model-assignment choice) | `PROVIDER_SEEDS` = 101 families; `verdict.rs` = 29 families | the inventory yes, the status rows no |
| "the agents are never to be idle so long as there is work to do" / "i dont want any agent to stop working unless all these things are verified" | `PROMPTS-2026-12-17.md` | intent, standing | — | n/a |
| "Never limit the report of the agents in any manner" | `PROMPTS-2026-12-17.md` | intent, standing | — | n/a |
| "i want the agents to first handle all the software integrations and issues first" | `PROMPTS-2026-12-17.md` | intent (priority order) | the software half's deliverable | n/a |

---

## 11. What to do next, in the order the corpus asks for

1. **The count pin the design asked for and that does not exist.** A per-family row count over the
   shipped inventory, so a family whose corpus doc establishes facts but whose row count is zero
   fails the build. `verdict.rs — every_audited_fact_is_shipped` pins the shipped rows against each
   other; nothing pins them against `PROVIDER_SEEDS`'s 101. That pin would have caught all 71 gaps
   without an agent having to read 100 folders.
2. **The 20 named families first, then the rest of the 71.** Each needs one row per corpus fact,
   transcribed in the `AUDITED_FACTS` tuple form — the mechanism needs no new code. The families
   with the most facts to split (ZENMUX's three 402 codes, MISTRAL's sixteen, TOGETHER's dual-verdict
   429, VERCELAIGATEWAY's split 402, SAMBANOVA's `insufficient_quota`) buy the most correctness per
   row.
3. **NVIDIA's three measured shapes as rows** — the 503 `max_wait_ms` per-model queue (with
   `details.limit_kind` as the discriminator), the 401 `Invalid JWT serialization`, and the 400
   `Max tokens must not exceed` — because NVIDIA is the family the operator is on and the only one
   with zero rows.
4. **Feed `set_family_rules` from `Config`.** The seam exists and nothing calls it; that is what
   makes the rows operator-overridable and countable, and it is the design's own recommendation
   (`PROVIDER-STATUS-ARCHITECTURE.md` §2 option c vs the shipped (d)).
5. **Build the context-window prober.** It is the only provider instruction in this categorisation
   with no implementation at all. It needs: a validation-error reader (`details.limit`,
   `Max tokens must not exceed N`), a binary search over prompt size with a probe budget, and a
   second field for the **input** ceiling beside the existing `max_output_tokens`.
6. **`provider_status` as the ninth MCP tool, reading the serving bridge handle** — the two-brains
   fix and the surface the whole `Clearer` axis exists to serve.

---

## 12. What I could not determine from the tree

- **Whether the 33/16 NVIDIA sweep still holds today.** The number lives in a doc comment in
  `capability.rs`. No code or state file in the tree re-measures it, and I did not run a probe
  (no network, no builds, by the standing order).
- **Which of NVIDIA's 16 404s are non-chat-route models and which are genuinely dead.** The tree
  excludes non-chat routes and treats a 404 as `NotRouted`, so both cases end in "not registered" —
  which is the correct behaviour for both, but it means the diagnosis "they may simply live on another
  route" (`PROJECT-PATH.md`) is neither confirmed nor refuted by anything I read.
- **Whether the modality probe has run recently on this machine.** I read the wiring and its tests;
  I did not read the operator's state files, and a state file's contents would be operator data.
- **Any claim about the software half.** `ADAPTER-BUILD-TRACKER.md`, `RECOVERY-REMAINING-CLASSES.md`
  and the 20 client adapters are the other agent's deliverable and were deliberately not categorised
  here, beyond noting where the two halves touch (§1's missing status surface, §4's bridge-side gap).

**One boundary observation, offered rather than claimed.** `PROJECT-PATH.md` Phase 1 row 4 — the
refusal naming "the research did not establish its config path" for a client disabled because its
MCP verdict is `NONE` — appears to have moved: `writers/descriptor.rs`'s message now reads
`"{} ships disabled: the research did not establish its config path on {}, and a wrong path writes
into a file that is not read (verdict {}, PLUGIN-MCP-SURFACE.md)"`, with the verdict in the text. I
read the two call sites only to confirm the shape changed; whether the message is now always
*causally* correct (path missing vs verdict NONE vs both) is the software half's question and I did
not answer it.
