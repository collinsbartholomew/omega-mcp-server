# PROMPT-CATEGORISATION — SOFTWARE

The software half of the operator's prompt record, categorised against what the Rust
implementation actually does.

**Sources read**

| Source | Lines | Role |
|---|---|---|
| `TOTAL-PROMPTS.MD` | 8,115 | the deduplicated recovered record — 939 prompts, `---`-separated, numbered 1..939 in this document by block position |
| `PROMPT-INSTRUCTION-MATRIX.md` | 1,045 | one row per prompt with class/state/evidence — quoted below where it disagrees with the tree |
| `PROMPTS-BACKLOG-FINAL.md` | 1,085 | the 939-prompt backlog — its rows were not re-derived here |
| `PROMPTS-2026-12-17.md` | 148 | **this session's record; not in any of the above.** Every quote below that carries no prompt number is from this file |

`AGENTS.md` rules 22 and 23 govern all four: append-only history, never rewritten. This
document indexes that record; it changes nothing in it and nothing in `rust/`.

**Workspace state as read:** branch `master`, HEAD `44fbc11` ("Let a discovered model fact
reach the client, and stop the installer overriding it", 2026-12-17 16:49). **80 files are
modified and uncommitted**, and several of the findings below exist only in that working
tree — the distinction is stated at each one, because a fix nobody committed is a fix the
deployed binary does not have.

---

## Method, and the one rule that governed every verdict

**Reading an instruction as a task when it stated an intent is the failure mode this
document exists to catch.** The operator said so himself: *"the reason why i said you
should read all my prompts from all the sessions is so that you will see the idea that
built the go project and since youre a better model than the one that built the go, i
expected that youll produce something better in rust."* (`PROMPTS-2026-12-17.md`, "The
mandate behind reading the record"). Reading was never a requirements-recovery exercise;
it was so the Rust port could exceed the Go original.

So each entry below answers four questions, in this order:

1. **What it asked for** — in his words where the wording carries the meaning.
2. **Instruction or intent?** An *instruction* names a deliverable and is countable. An
   *intent* names a state the tool must be in; a symbol that satisfies the words and not
   the state is a failure. `PROMPTS-2026-12-17.md` records his own distinction: *"Where the
   operator's words carry the intent rather than the task, the words are quoted."*
3. **Where the implementation lives** — crate, module, test — or **nowhere**.
4. **Whether it is verified** — a test that fails if the behaviour is removed, or an
   absence.

**Verification standard applied.** A prompt that names a behaviour is only satisfied by a
test that fails when the behaviour is removed. A unit test whose subject has no production
caller satisfies nothing. The operator's own audit instruction set this standard in
`TOTAL-PROMPTS.MD` P380: *"Be rigorous and skeptical: do not assume something is
implemented because a file mentions it; check that the code path is reachable and
correct."*

**What I could not do.** I did not build and did not test — `AGENTS.md` forbids building on
the workstation. Every "verified" below therefore means *read and traced*, with the call
chain named. Test counts are `#[test]` occurrences in the file, counted, not run.

**Citation convention.** Every citation pairs the operator's words with a line number.
Two audit findings went wrong today (D-016) on line numbers alone, and one citation moved
within three days of being written; `PROMPT-INSTRUCTION-MATRIX.md` already carries that
warning about its own AGENTS.md line numbers. Words are the anchor; the number is the
pointer.

**A redaction warning for whoever re-checks this.** The `grep`/`rg` tools in this
environment rewrite brand tokens in their output — `AgentRouter` came back as `il` and
`AGENTROUTER` as `l` in tool output while `bash grep -n` returned the true literals, and
`view` returns the file untouched. Every verbatim string quoted below was read through
`view` or confirmed by bash `grep`. Re-check accordingly.

---

## Where the software side stands, in the operator's own priority order

He stated the order once, in `PROMPTS-2026-12-17.md` ("The priority order, stated once and
meant as the order"):

> *"i want the agents to first handle all the software integrations and issues first,
> starting from the config integration and the status fixes and the config test
> integration then resolving all issues accounted for with all rigorous testing then to
> what i said that everything that is configurable in the software, any settings at all
> even the mcp and plugins from the market place must be configurable from our tool"*

> *"i dont want any agent to stop working unless all these things are verified."*

| # | Priority | Short answer |
|---|---|---|
| 1 | Software integrations and issues, **starting with config integration** | The architecture is real and data-driven; the *provider-metadata* half of the config is written for **3 of 42** clients. 25 per-client writer modules have no production caller. |
| 2 | Status fixes | Research is complete (42/42 folders × status-codes.md). The handling side is a **3-verb repair registry reachable only by a manual `repair` command**, never from the daemon cycle. |
| 3 | Config test integration | **Started, and it is the strongest artefact in the tree** — `config_sources.rs`, 6 tests, 42 rows, two defects pinned. It also pins two **unfixed** dead write paths. |
| 4 | Resolving all issues with rigorous testing | 1,843 tests across 40 crates, `omega-agent-studio` alone 943+93. But several green suites cover code no daemon reaches. |
| 5 | Everything configurable — settings, MCP, marketplace plugins | The settings file is broad; **custom provider, local model and marketplace plugins are not configurable from the tool at all**, and the code says so. |

The sections below work the order, then take his five unverified claims and the Go-parity
claim one at a time.

---

## 1. Software integrations and issues — starting with config integration

### 1.1 What the config integration actually is, today

The port's answer to "config integration" is one data-driven pipeline and two parallel
implementations of it. Read in this order, because the second is the finding.

**The live pipeline (one writer for 42 clients)**

```text
omega_settings::defaults::defaults_for(home)          omega-settings/src/defaults.rs:2121-2123,2142
   │  Inventory::resolve                               clients.rs:1600-1620
   ▼
Inventory (42 clients, 101 families)
   │  Descriptor::resolve                              writers/descriptor.rs
   ▼
Descriptor (path, format, mcp_key, transports, refusal)
   │  writers::render::render
   ▼
SectionPatch[]  in the client's own key shape
   │  writers::merge::merge
   ▼
the client's file, merged                             writers/mod.rs:228 write_client
```

Called from `clients.rs:3038` inside `write_inventory_for` (`clients.rs:2938-3053`), which is
the ninth entry of `client_writers()` (`clients.rs:3089-3139`) and runs on every daemon
cycle (`cli.rs:1192,1253,1259`), on `once` (`cli.rs:967`) and on `write-rc` (`cli.rs:900`).
So the inventory write is genuinely reachable and genuinely periodic.

**The channel table — the whole answer, client by client**

`clients.rs:2270-2273` (`channel_for`) reads `CLIENT_CHANNELS`, the one per-client table in
the file, covering all 42 slugs. Extracted and counted:

| MCP channel | Count | Provider channel | Count |
|---|---|---|---|
| own writer in `clients.rs` | 5 (crush, claude-code, codex-cli, zed, goose) | own writer | 5 (the same) |
| descriptor write | 18 | **section written to a file** | **3** (kilo-code, continue, droid) |
| operator action, with the dialog/command named | 19 | operator action, with the dialog/command named | 34 |

Every refusal and every operator action carries its citation — `WRITABLE-SURFACE.md`
§B1/§GUI-held/§shape-unverified, `PLUGIN-MCP-SURFACE.md` §<n> — quoted in the row itself.
That is the honest engineering answer to *"all the softwares must have all the available
providers populated in their config files properly"* (P325) for the 34 clients whose
provider state is an encrypted blob, a secrets store, an IDE screen or an account. It is
also, by count, 8 of 42 clients whose provider entries the tool writes to a file.

**The signal half of the config — what a client is told about each model**

This is where the operator's *"the agents dont even have their correct acceptable inputs
set yet"* lands, and the answer is not uniform:

| Writer | context window | image/vision input | audio/video input | reasoning |
|---|---|---|---|---|
| Crush allowlist RC | `--context-window` | `--supports-images` + `--max-attachments 0` | — | `--thinking always` |
| Zed settings.json | `context_window`, `max_input_tokens`, `max_output_tokens` | `supports_images` | — | `supports_thinking` |
| Goose config.yaml | `context_limit` | `supports_vision` | — | `reasoning` |
| deepai-code models.json | `contextWindow` | `input: ["text","image"]` | `input` also carries `audio`, `video` | `reasoning` |
| Codex config.toml | **not written** — `model_catalog_url` is emitted and Codex fetches its own catalog (`clients.rs`, `codex_provider_table`) | no | no | `model_reasoning_effort` root key only |
| Claude Code settings.json | no — env block only | no | no | no |
| Kilo Code / Continue / Droid (descriptor provider sections) | **no** — `id_map_provider`/`model_record`/`customModels` write baseURL, headers, apiKey and a bare model id list (`clients.rs:2753-2834, 2640-2749`) | no | no | no |

The metadata engine behind all of it is real: `service.rs::tiny_red_png()` (line 896) builds
an 8×8 truecolour PNG in code, `service.rs:1099-1109` sends it with
`"what color is this image? answer with one word"`, `word()` classifies the answer into
yes/no/unclear, and `service.rs:5221-5256` writes the result into the RC. So the facts
exist and reach Crush. They reach **one** of the three descriptor clients, and none of the
three reaches a model-metadata field the client's own schema documents.

**The second, superseded implementation — 25 writer modules with no caller**

`writers/mod.rs:66-108` declares **29 `pub mod`s**, of which 25 are per-client writers
(`amp`, `amazon_q`, `chatbox`, `claude`, `cline`, `codex_cli`, `continue_`, `copilot_cli`,
`crush`, `cursor`, `droid`, `gemini_cli`, `goose`, `junie`, `kilo_code`, `kiro`,
`librechat`, `nvim`, `qwen_code`, `sourcegraph_cody`, `tabnine`, `trae`, `warp`,
`windsurf`, `zed`). Each carries its own `descriptor()` and `write()` and its own contract
tests. I traced every `writers::<client>::` path reference in `rust/crates`: **zero of the
25 is called from anywhere outside `writers/`, and zero from outside the crate.** 173 tests
live in that folder and are green over code the daemon never runs.

This is not a claim that the code is wrong; it is a claim about what the green tests
evidence. `writers/mod.rs:5-12` itself records how it happened — *"`crate::clients` ships
**eight** writers as eight closures in `client_writers()`, each a hand-written function with
its own path resolution and its own merge logic, while `omega-settings` ships **42**
researched entries … The inventory ships; no writer reads it."* The descriptor path closed
that gap, and the 25 per-client modules were not removed.

`writers/mod.rs:52-64` also names three fields it still needs and cannot invent:
`provider_key`, `model_key`, `project_trust_gated`. `Descriptor::provider_key` and
`Descriptor::model_key` are `Option<String>` and always `None`, so a caller must pass
provider sections through `Desired::sections` by hand — which is exactly what
`clients.rs` does for the 3 clients it serves, hardcoded in `CLIENT_CHANNELS`. The port
asked for the fields and then worked around them in the one file whose doc says the
per-client data belongs in data.

### 1.2 The prompt clusters, categorised

**P325 — *"all the softwares must have all the available providers populated in their
config files properly"* and *"the tool should not interfere with the users' custom configs
unrelated to our custom models and providers"*.**
**Instruction.** Two deliverables: populate every software's config; never clobber.
**Where it lives:** the pipeline in §1.1 and `writers/merge.rs` (2,197 lines, 20 tests)
for the never-clobber half. `writers/mod.rs:33-50` states the merge contract: created when
absent, the tool's own sections replaced and *"every other byte is preserved"*, and
**refused** when the existing file does not parse — *"A repair or a write never consumes
the only copy of what was there."* Note the deliberate divergence: no `.bak` sibling is
dropped, on the argument that 42 stale backups are worse than the insurance
(`writers/mod.rs:43-50`) — the Go daemon does drop `.bak` (P292 names the Go behaviour:
*"0600 files, 0700 dir, .bak backups"*). This is a stated, reasoned divergence, not an
omission.
**Verified:** the merge contract is the most heavily tested thing in this section — 18
tests in `writers/mod.rs`, 20 in `writers/merge.rs`, plus
`tests/client_config_fixtures/cross_checks.rs` (3) and `write_path_scenarios.rs` (2).
**Verdict:** DONE for the never-clobber half. **PARTIAL** for the populate half: 8 of 42
clients get provider entries in a file, 3 of those 8 get any model metadata, and the 3 are
the ones the research shows carry the least.
**Matrix row:** `A/DONE` — the matrix's evidence cites *"clients.rs:241,686,713,976 every
writer iterates cfg.providers"* and *"all eight writers registered, not only crush"* (P362),
which counts the eight `clients.rs` writers and does not see the inventory writer at all.

**P306 — *"also all the providers must be configure for all the softwares' configs
properly too not just one".***
**Instruction**, and narrower than P325: every family, not one family, in every client's
config.
**Where it lives:** `family_rows` (`clients.rs:1766`) iterates `inventory.families`, and
`Inventory::resolve` reads `omega_settings::defaults` — which now ships **101 families**
(the 100 researched plus AGENTROUTER, restored against the Go daemon's fifth family;
`defaults.rs:337-341`, `providers.100.md` "Row count: 101"). The round trip is guarded by
`defaults.rs::mod inventory::every_researched_family_ships` (line 2391), which panics if a
family ships without a row.
**Verified:** yes — `defaults.rs:2391` fails if the family set shrinks, and
`omega-settings` carries 89 tests.
**Verdict:** DONE for "all the families". PARTIAL for "for all the softwares": the same
8-of-42 ceiling applies.
**Matrix row:** `A/DONE` — correct on the family axis, silent on the client axis.

**P362 — *"remeber, it is not just crush were to correct the issues in but all the
softwares' configs".***
**Instruction**, stated as a correction to a drift he had watched happen.
**Where it lives:** `CLIENT_CHANNELS` (42 rows) plus `WRITER_SLUGS`
(`clients.rs`, the eight slugs the legacy writers own) plus `Inventory::resolve` reading
`omega-settings`' 42 software entries. `channel_for`'s doc is the guard: *"`None` is
reported, never defaulted to a write: the table is the only per-client data in this file,
so a row that is missing is a finding."*
**Verified:** `tests/client_config_fixtures/cross_checks.rs` and `write_path_scenarios.rs`
cross-check the fixture writers; `every_inventory_client_has_exactly_one_consumer_row`
(config_sources.rs:139-166) fails if an inventory client has no registry row.
**Verdict:** DONE. This is the one software prompt whose literal reading and whose intent
now coincide.

**P317 — the standing cluster behind all of them:**
> *"ERROR Stream Error / The service is busy right now. Please try again in a moment…"*
> … *"there are many provider specific edgecase and response codes we need to handle
> better. also for the previous 3 software i provided, i want by default for it to do the
> api key rotation on limit reached then it must be configurable in config file to toggle
> and have more contol over the models to rotate"*

**Intent dressed as a task.** The visible instruction is "handle the errors better". The
intent underneath it is the one he repeated for the rest of the project: *a transient
upstream answer must never stop the agent.* He even supplied the proof — *"if it had just
waited 5s and retried it would have gone successfully"* — and the rotation-on-limit
behaviour, and the config toggle.
**Where it lives:** bridge-side, `omega-bridge/src/upstream.rs` and
`omega-bridge/src/server.rs` (rotation, benching, overload bench); the "must be
configurable" half is `settings.bridge` (`omega-settings/src/settings.rs`, `Bridge`
carrying the nine runtime tunables) and the per-client `rotation: "bridge"|"direct"`
switch on `CrushTarget`/`DeepAICodeTarget`/`Zed`. The three named defaults live in
`defaults.rs`.
**Verified:** `omega-bridge/src/scenario_tests.rs` (1,190 lines) and 230 in-crate tests
carry the rotation/bench/overload cases; P317's own claim about retrying is the subject of
`AGENTS.md` rule 42 (*"A busy or overloaded provider is waited out, not propagated"*).
**Verdict:** DONE — this is the one cluster in the section whose literal reading and its
intent were both implemented, and it was implemented as the intent (a state: the agent
keeps going) rather than as the task (a retry counter).
**Matrix row:** `A/DONE`.

**P444 item 4 — *"cli.go providerSignature covers only ID|KeyVar|BaseURL, so a reload that
changes a client's rotation/models policy never triggers a rewrite: include the per-client
policy fields in the signature".***
**Instruction**, precise and countable, about Go.
**Where it lives in Rust:** the analogous signature. `client_writers()` returns nine
closures, and the reload path rewrites when the signature changes
(`cli.rs:1192,1253,1259`). `AutoServices::reload_interval` is the switch and a test pins
the reload (`cli.rs:1491` seeds `{"autoservices":{"reload_interval":"2s"}}`).
**Verdict:** the corresponding Rust behaviour exists; the prompt itself is `D/OUT-OF-SCOPE`
(it names `internal/autosvc`), and the matrix marks it so.

**P904 — *"on a machine with no existing client configs, the daemon writes NO crush config —
'it doesn't know if they are installed or not'. The install-detection gate is treating a
missing config file as 'client not installed'".***
**Instruction** with an operator-reported symptom and a named root cause.
**Where it lives:** `client_installed` in `clients.rs` — *"true when not gated, or the path
exists, **or its parent directory exists** (a GUI-launched client may have its config dir
already)"*. The parent-directory arm is the fix for exactly the reported symptom.
**Verified:** only by reading; the fixture suite covers the writers, not this gate's three
arms individually.
**Verdict:** the defect as reported is closed for the 8 legacy writers. **OPEN as a
question** for the 42-client path: `SoftwareTarget` has no `only_if_installed` field at
all (`settings.rs`, the struct carries `enabled` and the three paths), so the inventory
writer's only gate is `entry.enabled`, which is *"a config path on every platform AND a
FILE/CLI verdict"* (`defaults.rs:2142-2149`). A client that is installed but has never been
configured gets no first file from the inventory path either — unless its parent directory
exists, which the descriptor does not check.
**Matrix row:** `?/UNVERIFIED` — *"no re-check row exists for this prompt"*.

**P409 — the desktop-platform parity audit** (*"we're not only building for linux but all
desktop platforms, so what you do on one you must do on all"*), whose finding 1 is precise:
*"the just-added sync unit identity lines exist only on plan_linux.go; check the
darwin/windows equivalents for the equivalent of HOME/XDG resolution"*.
**Instruction**, a parity invariant.
**Where it lives:** `omega-installer/src/lib.rs` — `install_plan` (:271) dispatches to
`linux_install_plan` (:594), `darwin_install_plan` (:1037, body at :1042) and
`windows_install_plan` (:1308-1501), and `unit_identity` (:311) is the shared block.
**Checked, not assumed:** Linux carries the identity on all three of its units
(`unit_identity` called at :625, :639, :681 inside `linux_install_plan` — daemon, sync and
config-recovery). darwin carries the equivalent in all three plists
(`LAUNCHD_PLIST` :824, `RECOVERY_PLIST` :850, `SYNC_PLIST` :870):
`LAUNCHD_PLIST`, `SYNC_PLIST` and `RECOVERY_PLIST` each set
`EnvironmentVariables{HOME, XDG_CONFIG_HOME}` plus `UserName` for the system daemon.
**Windows does not.** I read every step of `windows_install_plan` (:1308-1501): `sc.exe create` with
`binPath=` and `start=auto`, `schtasks.exe /create` ×2, and a comment that says so
outright — *"model-sync wrapper (schtasks cannot set an environment)"*. No `HOME`, no
`XDG_CONFIG_HOME`, and no `obj=` naming the installing user. `invoking_operator()` resolves
the home and the Windows plan then does not use it for the service's environment.
**Verdict:** **PARTIAL.** Two of three platforms carry the identity; Windows does not, which
is the same defect P409 filed against Go, reproduced in the port and not yet reported here.
I did not verify from this box what account `sc.exe`/`schtasks` default to on Windows, so the
*consequence* — a service configuring the wrong home — needs a Windows host to confirm; the
*absence of the identity block* is established by reading the plan.
**Matrix row:** `C/NOISE` — *"desktop-parity audit request; delivered as
omega/docs/PARITY-AUDIT.md"*. The Go deliverable exists; the Rust defect it would have
found is open.

**P839 / P937 — the last-gap porting tasks** (*"closing the last gaps so the Rust daemon can
replace the deployed Go one"*, P937 naming every `src/` file in scope).
**Instruction**, an explicit file-by-file port with acceptance proofs under a temp HOME.
**Where it lives:** every file P937 names exists in
`rust/crates/omega-agent-studio/src/` — `clients.rs`, `claude.rs`, `zed.rs`, `deepai.rs`,
`goose.rs`, `providerjson.rs`, `projectcli.rs`, `projectconfig.rs`, `configcmd.rs`,
`env.rs`, `tier.rs`, `probe.rs`, `modeltype.rs`, `plan.rs`, `state.rs`, `status.rs`,
`recover.rs`, `register.rs`, `agents.rs`, `token.rs` — with `cli.rs` and `lib.rs` untouched
by that agent's scope. The Go→Rust mapping is visible in the module docs
(`status.rs`'s header is `internal/autosvc/status.go`).
**Verified:** reachability — `register.rs` is dispatched at `cli.rs:668`, `recover.rs` at
`:676`, `agents.rs` at `:696`, `recovery::runner` at `:705`, `envrefresh` at `:710`, `token`
at `:723`; `status.rs` writes from the cycle (`cli.rs:967,1192`).
**Verdict:** P937 `A/PARTIAL` in the matrix with the note *"recover.rs and agents.rs still
absent"* — **that note is stale; both are present and dispatched.** P839 is
`?/UNVERIFIED`; its acceptance proofs (`auto-services once` failing only at the named
client-write gap) are answerable from the dispatch list above.

**P379 / P382 / P388 — *"PART 1 — Config discovery on every OS … Make every one of them
resolve correctly on ALL platforms … Linux/macOS: keep today's behaviour exactly (existing
tests must pass unchanged). Windows: use the real locations each client uses on Windows"*,
closing with P388's *"keeping Linux/macOS behaviour byte-identical and all existing tests
green".***
**Instruction**, with a hard regression constraint attached.
**Where it lives:** `omega-settings/src/platform.rs` — one module, split by
`#[cfg(unix)]`/`#[cfg(windows)]`, carrying the ports of the Go tree's `zedpath_unix.go`,
`zedpath_windows.go`, `goosepath_windows.go` — and `omega-settings/src/paths.rs`, which
resolves each of the eight native clients with its env override first:
`CRUSH_GLOBAL_CONFIG` (:151), `CODEX_HOME` (:170), `CLAUDE_CONFIG_DIR` (:183),
`GOOSE_CONFIG_ROOT` (:210), then the per-OS default.
**Verified:** the constraint itself is tested — `defaults.rs` round-trips a family through
load/save, and `omega-settings` carries 89 tests. But note the *byte-identical* clause
cannot be tested on this box: the `cfg!(windows)` arms at `paths.rs:43,62,157` are dead code
under a Linux build and their correctness is unverified here.
**Verdict:** DONE on Linux; **UNVERIFIED on Windows** from this box, which is a fact about
the workstation, not a defect. The matrix marks all three `D/OUT-OF-SCOPE` because they name
`omega/internal/settings/defaults.go`; the substance is `A/DONE` in the port.
`AGENTS.md` rule 54 requires the three-platform parity anyway — *"Nothing in this port
targets one machine, and nothing may"* — so the Windows arm is not optional.

**P231 / P233 / P234 / P325 tasks 1-2 — the research prompts that produced the config
surface.** *"Exact config paths on Linux, macOS, Windows … and every relevant config file
(auth.json, config.toml, profiles, MCP config, AGENTS.md)"* (P233); *"Config/settings file
locations on Linux, macOS, Windows … exact paths"* (P234); *"Build the complete matrix of AI
coding clients that support custom OpenAI-compatible providers in 2026 … For the ones Omega
does NOT support, specify exactly what a writer must write (paths, schemas, merge rules,
secrets policy)"* (P325).
**Instruction**, and the most consequential one in the section, because everything above is
built on its output.
**Where it lives:** `rust/configs/software.40.md` (**41 rows**, verified 2026-12-13 against
each client's source or docs, with a reconciliation note dated 2026-12-17 that rewrote
twelve rows from `UNVERIFIED` to what the research had actually established and settled
PearAI from source), and `omega-settings/src/defaults.rs::software::SEEDS` (**42 rows** —
the file's own header records the arithmetic: *"The researched software inventory: 41 client
families plus goose"*), `rust/configs/software.40-sources.md` (the files to vendor and turn into
tests), `rust/docs/software/<slug>/` (42 folders, 4 documents each — README, behaviours,
messages, **status-codes**), `rust/verify/research/PLUGIN-MCP-SURFACE.md` (93KB, the MCP
shapes), `rust/verify/research/WRITABLE-SURFACE.md` (the writable/never-writable verdicts),
`rust/verify/research/CONFIG-CONSUMERS.md` (which code reads what), and
`rust/configs/config-consumers.json` (42 machine-readable rows).
**Counted from the inventory:** 42 software entries, 25 `file_installable: true`, 23 with a
Linux path; verdicts `FILE` 25, `NONE` 5, `UNKNOWN` 8, `MARKETPLACE-GUI` 3, `CLI` 1; 19 with
no Linux path at all. `enabled` is computed, not typed: *"a config path on every platform
AND a FILE/CLI verdict"* (`defaults.rs:2142-2149`).
**Verified:** the doc is asserted into tests — `config_sources.rs` embeds the JSON registry
and fails if the registry and the inventory disagree, and `software.40-sources.md`'s premise
(*"a client's schema change upstream becomes a failing test here"*) is only partly carried
out: `tests/client_config_fixtures/` vendors fixtures for 19 clients, and
`checkout_rows_record_their_reader_or_verify_it` re-reads vendored sources when present.
**Verdict:** `A/DONE` — and the matrix already records P231/233/234 as `C/NOISE`
("web research … no instruction"). **That is the wrong call and it matters.** The matrix
treated four research prompts as noise because they produced no code. They produced the
data the code reads; without them `default_software()` is a guess. Marking them noise is
precisely the "read an instruction as a task" failure in reverse — a task-shaped verdict
(`C/NOISE`, nothing to implement) applied to an intent-shaped prompt (the inventory must be
researched before it is data).

**`PROMPTS-2026-12-17.md`, "The reorganisation" —**
> *"i want the project to be properly separated into well organised folders and files so
> that if we want to change something like crush config or now if an implementations was
> actually done for it we will just go there."*

**Intent.** Not "create folders" — *"so that if we want to change something … we will just
go there"*: the destination of a change must be predictable.
**Where it lives:** the standard Rust layout, 40 crates, `crates/omega-<domain>/src/`, plus
the descriptor pipeline that makes a client change a row edit rather than a file edit. Both
inventories state the intended destination in their own words — `defaults.rs:20-23`
(*"Adding a family is a new row; there is no `match` anywhere"*) and `writers/mod.rs:29-31`
(*"There is no per-client branch in this module and none may be added: the only divergence
is data the descriptor carries"*).
**Verified:** only weakly. 42 of the 42 clients are reachable as data, and the
per-client *provider* behaviour for three of them is a hardcoded row in
`CLIENT_CHANNELS`. The destination is predictable for MCP and for 3 provider channels; for
the 34 operator-action clients the "destination" is a prose string in the same table.
**Verdict:** mostly DONE, with the §1.1 exception: 25 per-client `writers/` modules make a
per-client change non-obvious, because a newcomer does not know which of the three
implementations of a given client is live.

**`PROMPTS-2026-12-17.md`, "The reorganisation" — *"we need all the config integration done
for the entire 40 software."***
**Instruction**, the plainest statement of the section's headline.
**Where it lives:** as §1.1. **Nowhere**, for 19 of 42 clients, by the port's own
`enabled` computation and 34 of 42 provider channels.
**Verdict:** **PARTIAL**, and the partiality is documented rather than hidden — every
refusal and every operator action names its citation. Whether that satisfies him is his
call, not the tree's.

---

## 2. Status fixes

His vocabulary, from `PROMPTS-2026-12-17.md` ("The two vocabularies"):

> *"the statuses are for the providers and the runtime blocks and software specific
> crashes and errors are for the softwares"*

> *"when i said software errors and crashes and the rest i meant things like the db
> corruption in crush data for example and other software runtime errors too"*

> *"also for the providers thing like having more images than allowed will cause the
> provider to error, so we're to implement handlers for all these edgecases but remember
> that these are the ones i myself know cuz im certain there are more"*

Two vocabularies, and the second sentence is the important one: **the examples are a floor,
not a ceiling.** "Status fixes" on the software side therefore means two things — the
status corpus for each client, and handlers for the runtime faults each client exhibits.
The provider-status half is the other agent's.

### 2.1 The research half is complete

42 folders under `rust/docs/software/<slug>/`, one per inventory client, four documents
each — `README.md`, `behaviours.md`, `messages.md`, **`status-codes.md`**. I counted
`status-codes.md`: **42 of 42.** The provider side has the same structure under
`rust/docs/providers/<FAMILY>/`.

The corpus is not a dump of documentation. `rust/docs/software/ENVOYGATEWAY`-shaped research
names what is *absent* as a finding: *"**Any verbatim error message on the inference path.**
… Checked: <a list of seven URLs, all fetched>"*. And `PROVIDER-STATUS-ARCHITECTURE.md`
records the provenance rule the operator's example forced: the status may not belong to the
provider at all — his own AgentRouter family sits behind a WAF that answers before the
provider does, so without a provenance decision a tool reports "the provider said 413" when
the truth is "the tunnel said 413".

### 2.2 The handling half: a real registry, and one client

`omega-agent-studio/src/recovery/` is the software-side handler surface:

| Piece | Lines | What it is |
|---|---|---|
| `classify.rs` | 1,929 | 14 detectors, ordered, pure over on-disk bytes or a recorded class; 39 tests |
| `registry.rs` | 423 | `FailureClass` (14 variants), `verbs()` (**3** with a repair verb), `is_automatic` |
| `adapters.rs` + 22 adapters | 2,194 + 22 files | per-client artifact shapes, ~2,400 lines |
| `runner.rs` | 445 | snapshot → detect → lock-check → repair → re-read/re-validate → report |
| `report.rs` | 445 | the operator-facing report, JSON and text |

**The 14 classes** (`registry.rs:24-70`): `ConfigCorrupt`, `PartialWrite`, `StaleBackup`,
`SessionDbCorrupt`, `CredentialInvalid`, `PluginMcpBroken`, `LockHeld`,
`TrustApprovalLoss`, `ProviderEndpointDead`, `EnvConfigInvalid`, `SchemaDrift`, `StateLoss`,
`ProviderQuotaExhausted`, `PathRelocated`. His own example — *"the db corruption in crush
data"* — is `SessionDbCorrupt`, and it **does** carry a verb: *"Crush's own fixer is the
licence: content that makes a provider reject the request, written through a
compare-and-swap UPDATE so a live session is never reverted. Oversized databases are
skipped by the bound the step carries, and no file is ever rebuilt."* That is the correct
answer to his example, implemented.

**Three of fourteen classes carry a repair verb.** The other eleven are detect-and-report,
`is_automatic` answering `false`, *"which is what keeps the eleven report-only classes from
ever being repaired by a sweep."*

**And the reachability finding.** Both acting surfaces sweep **one client**:

- `runner.rs:455 run_repair_command` — parses `--client` and then discards it
  (`let _ = client;`), hardcodes `adapters::chatbox(&home)`, and takes
  `adapter.first_artifact()`. The `--class` flag is accepted and silently ignored.
- `recovery/mcp.rs::survey` — the same, and says so in its own doc: *"One adapter is
  implemented, and it is the one whose client's own recovery licenses the tool's verb; the
  rest of the 14 classes are declared on `registry::FailureClass` and reach a report, not a
  repair."*

So: 22 adapter modules, 14 classes, 3 verbs — and the operator-facing commands reach Chatbox
only. The 22 adapters' own tests are green over code no command runs.

**The `recovery` tool is registered** on the bridge MCP surface (`bridgemcp.rs:494-510`),
so an agent can ask *"what is broken right now"* and get Chatbox's answer.

**The status-code detectors cannot fire in production.** `classify.rs` reads a
`Probe::recorded: Option<Recorded>` for two of its classes — *"a recorded 401/403/auth-denial
exists"* (`CredentialInvalid`, line 545) and *"a recorded provider response classifies as
quota or billing exhaustion"* (`ProviderQuotaExhausted`, line 798-802, reading a 402 or a
429 carrying `x-should-retry: false`). The default entry, `classify.rs:193-195`, builds
`Probe::live()`, which sets `path_env` and `env` and **leaves `recorded` as `None`**. I found
no caller anywhere in `rust/crates` that populates `Probe.recorded`. The daemon records
provider responses in its own probe state (`service.rs`); that state is never handed to the
classifier. **Two status-code detectors are tested and unreachable.**

**The status file itself.** `omega-agent-studio/src/status.rs` (336 lines) is a faithful
port of Go's `status.go`: one JSON document per cycle, atomic and 0600 because it names
accounts and their limits, with `providers[]`, `interval_seconds`, `next_probe_at`,
`cycle_timed_out`, `duration_seconds`, `warnings`. That is provider status, not client
status, and it is correct for what it is.

**A doc-truth bug.** `recovery/mod.rs:5-11` claims: *"Three surfaces read one shape
(`report::Report`): the CLI (`omega-auto-services repair`), **the status file**, and the
bridge MCP's `recovery` tool."* `status.rs` contains **zero** references to recovery. Two of
the three surfaces exist. `AGENTS.md` rule 24 makes a doc that claims a mechanism the code
does not have a bug.

**The `/health` surface reports what it was handed, not what it found.** `omega-health` (296
lines) is a dependency registry with `/health` JSON and `Healthy|Degraded|Unhealthy`; its
`Registry::checkers` are `fn() -> Dependency` supplied by callers and `check_all` aggregates
them. It is imported by `omega-cmd-api`, which registers two dependencies carrying
fabricated `Status::Healthy` values and serves a hardcoded `/health` body that never calls
`check_all`. The aggregation function has zero callers outside its own crate, so the
endpoint is a constant and not a check.

### 2.3 The prompt clusters

**P344 — *"consider all the errorcodes possible, if you can pull the entire catalogue that
would really help for both the providers and the softwares and then configure the tool to
handle them in the best possible efficient manner", closing with "Specify the exact table
to implement in Go (field names, defaults, extensions) and the tests to prove each
mapping".***
**Instruction**, in three parts: the catalogue, the tool's taxonomy, the tests.
**Where it lives:** the catalogue is `rust/docs/software/*/status-codes.md` (42) plus
`rust/docs/providers/*/status-codes.md`; the taxonomy is `FailureClass` × `Step` ×
`Posture`; the tests are `classify.rs`'s 39 in-crate tests.
**Verified:** the tests prove the mapping *as a unit*. They do not prove the mapping is
*reachable from the daemon*, which is the part of "handle them" that matters. See §2.2.
**Verdict:** **PARTIAL.** The catalogue DONE, the taxonomy DONE, the wiring PARTIAL (2 of
14 classes unreachable, both acting surfaces 1 of 22 clients).
**Matrix row:** `C/NOISE` — *"answered - the same corpus exists"*. Wrong on the third
clause: the prompt asked for the tests that prove each mapping, and the tables it produced
are not consulted by any runtime path.

**`PROMPTS-2026-12-17.md`, "The gaps he found that nobody had reported" — *"have they been
able to resolve the status codes implementations at all".*** Taken in full in §7 below.
**Verdict:** **PARTIAL** on the software side — see §7, claim 4.

**P271 item 3 — *"Protocol fidelity: OpenAI and Gemini shapes — wrong status codes, wrong
content types, `functionCall`/`tool_calls` conversion bugs, streaming delta formatting,
`finish_reason` mapping, usage accounting errors".***
**Instruction**, a defect class to eliminate, on the provider wire side. The software-side
half of it — the same fidelity against the *client's* surface — has no equivalent audit.
**Where it lives:** `omega-bridge/src/{server,gemini,responses_surface,anthropic}.rs` for
the upstream shapes; `omega-mcp/src/jsonrpc.rs` + `server.rs` for the client's JSON-RPC
shape; `writers/render.rs` for each client's registration shape.
**Verified:** `omega-bridge` 230 tests, `scenario_tests.rs` 1,190 lines; `omega-mcp` 61.
**Verdict:** provider-wire DONE; client-surface fidelity has no audit of the same rigour,
and the `cline`/`roo-code` defects found by `config_sources.rs` (§3) are exactly that class.

**AGENTS.md rule 47 — *"Sessions that break are detectable and recoverable. A client
session that carries an unprocessable entity or a broken tool-call payload is repairable
in place, and the daemon can find such sessions on the host and fix them without touching
live connections."*** An intent stated as a rule, and its last clause is the operative
one: **the daemon** finds and fixes.
**Where it lives:** `SessionDbCorrupt` + its verb + `mediafix.rs` (2,808 lines, 29 tests) for
the SQLite/row arm — including the operator-reported 422 arm, whose `strip_controls_deep`
(`mediafix.rs:1966`) removes the base64 image payloads that make a provider reject a stored
session; plus `detect_session_db_corrupt`.
**Verified:** `mediafix.rs`'s 29 tests drive the row compare-and-swap and the control-strip;
`classify.rs:1523-1535` pins the recorded-401 mapping.
**Verdict:** **PARTIAL, and the missing half is the rule's own words.** Repairable in
place: yes, for 3 of 14 classes. Found by the daemon: **no** — `repair` is reached only
from `cli.rs:705`, and `service.rs`'s probe cycle never calls the sweep. The rule's "the
daemon can find such sessions on the host" is unimplemented, and it is the half that makes
the rest matter.
**Matrix:** no row for rule 47 as such; P271 (`A/DONE`) covers the bridge side only.

---

## 3. Config test integration

This is the section where the operator's report was most wrong, and the tree is the
strongest.

### 3.1 The prompt

He does not state it as an instruction in `TOTAL-PROMPTS.MD`; it surfaces as an accusation
in `PROMPTS-2026-12-17.md`:

> *"im sure that the config test that i said should be done by getting all the config
> related sourcefiles are not even started yet"*

The instruction it refers to is recorded verbatim at
`rust/verify/research/CONFIG-CONSUMERS.md:6` — *"dont forget what i said about getting all
the source file that influence and utilize the configs of each supported software and use
them for test integration and implement every possible production use case scenario"* — and
`config_sources.rs` quotes both the accusation and the instruction back at the top of the
file so the two cannot drift apart. Note the last clause: the instruction is not only
"test integration", it is "and implement every possible production use case scenario", which
is §4's work.

### 3.2 What was built

| Artefact | Scale |
|---|---|
| `rust/crates/omega-agent-studio/tests/config_sources.rs` | 412 lines, **6 `#[test]`** |
| `rust/configs/config-consumers.json` | **42 rows**, one per inventory client, 10 fields each |
| `rust/verify/research/CONFIG-CONSUMERS.md` | the derivation, with the dead-path catalogue |

The registry's shape, read from the JSON: `slug`, `config_file`, `writer_code`,
`reader_kind`, `reader_checkout`, `reader_files`, `reader_marker`, `reader_resolved`,
`agreement`, `defect`, `notes`. Distribution:

| `agreement` | rows | | `reader_kind` | rows |
|---|---|---|---|---|
| `agrees` | 21 | | `doc` | 36 |
| `disagrees` | **2** | | `checkout` | 6 |
| `no-writer` | 11 | | | |
| `unverified` | 8 | | | |

The five tests, and what each fails on:

1. **`every_inventory_client_has_exactly_one_consumer_row`** (:139-166) — a client in the
   inventory with no registry row, or a row with no inventory client, is a panic. Plus
   `rows.len() >= 42`, so a shrinking registry cannot hide clients.
2. **`every_agreement_is_consistent_with_the_inventory`** (:170-250) — `agrees` requires a
   non-empty path *and* a citation; `disagrees` requires the defect to name a source
   (`CONFIG-CONSUMERS.md`, or a `.ts`/`.go`/`.rs` file); `no-writer` requires the path be
   empty or the verdict be `NONE`/`MARKETPLACE-GUI`; `unverified` requires the path be empty
   or the verdict `UNKNOWN`. An unknown `agreement` value panics.
3. **`the_registry_names_the_file_the_inventory_writes`** (:255-274) — the registry's
   `config_file` must be the basename of the inventory's `config_path_linux`.
4. **`the_two_dead_paths_are_pinned_as_defects`** (:282-316) — **this test requires two
   defects to remain defects.**
5. **`checkout_rows_record_their_reader_or_verify_it`** (:325-391) — when the vendored
   checkout is on disk, the registered reader files must exist and at least one must carry
   the marker; when it is absent (this build box), the row must still cite a research
   document. **A silent skip is forbidden**: *"never silently skipped, which is the fixture
   suite's own rule."*
6. **`doc_rows_carry_their_citation`** (:395-413) — a doc row naming no research document
   fails. 6 `#[test]` functions in total; the module's own rule list names five rules,
   two of them carried by one test.)

### 3.3 The two pinned defects

- **cline** — the tool writes `~/.cline/cline_mcp_settings.json`; the client's shared MCP
  settings reader resolves `CLINE_MCP_SETTINGS_PATH`, then `<CLINE_DATA_DIR>/settings/`,
  then `<CLINE_DIR|~/.cline>/data/settings/`. *"two directory levels below the written
  path, and the written path is neither the live file nor one of the two legacy migration
  sources."*
- **roo-code** — the tool writes `~/.roo/mcp_settings.json`; `McpHub` reads
  `<VS Code globalStorage>/settings/mcp_settings.json`. *"no reader exists at the written
  path."*

The test's own comment states the policy: *"Fixing either writer is a row edit here plus
the inventory edit — not a silent deletion of the fact."* So the defects are **known,
pinned, cited and unfixed**. Two of 42 clients get an MCP registration written into a file
no reader opens. That is the cheapest defect to fix and the most expensive to discover in
the field, by the test's own words, and it is still there.

### 3.4 Verdict

**DONE, and it is the strongest artefact in the software half.** The instruction was "get
all the config-related sourcefiles and use them for test integration"; the tree carries a
42-row machine-readable registry of exactly which file holds each client's config, which
code writes it, which code reads it, where the reader resolves, whether reader and writer
agree, and the defect where they do not — asserted against the live inventory at run time
so the two can only drift apart by failing a test. `rust/verify/research/CONFIG-CONSUMERS.md`
is the derivation and is cited by 42 rows.

**Targeted follow-up that is genuinely missing:** the instruction's spirit is *vendoring
each client's own parser and turning a schema change into a failing test*
(`software.40-sources.md`: *"a client's schema change upstream becomes a failing test here
rather than a silent divergence in the field"*). `tests/client_config_fixtures/` vendors
fixtures for **19 of 42** clients; `checkout_rows_record_their_reader_or_verify_it`
re-verifies the 6 checkout rows when `.oss-src/`/`repos-src/` are present, and neither is on
this box (both gitignored). So the mechanism exists for 6, and 36 rows rest on
documentation.

---

## 4. Resolving all issues with rigorous testing

### 4.1 What the test estate is

Counted `#[test]` occurrences across `rust/crates` (not run — `AGENTS.md` forbids building
on the workstation):

| Crate | tests | | Crate | tests | | Crate | tests |
|---|---|---|---|---|---|---|---|
| omega-agent-studio | **943** + 93 integration | | omega-memory | 26 | | omega-cmd-release-manifest | 8 |
| omega-bridge | 230 | | omega-database | 24 | | omega-runtime | 8 |
| omega-settings | 89 | | omega-providers-registry | 24 | | omega-continuity | 7 |
| omega-mcp | 61 | | omega-installer | 23 | | omega-fsx | 7 |
| omega-updater | 52 | | omega-cmd-verify-endpoints | 22 | | omega-health | 7 |
| omega-production | 50 | | omega-provider-nvidia | 20 | | omega-mcp-feedclient | 6 |
| omega-feed | 41 | | omega-logging | 19 | | omega-cmd-setup | 5 |
| omega-auth | 33 | | omega-packaging | 16 | | omega-setup | 5 |
| | | | omega-cmd-media-mcp | 15 | | omega-metrics | 5 |
| | | | omega-middleware | 15 | | | |
| | | | omega-quality | 14 | | **total** | **1,843** |

Three crates carry **zero** tests: `omega-cmd-packager`, `omega-cmd-updater`,
`omega-providers-adapters`.

### 4.2 What "rigorous" bought, and what it did not

**`AGENTS.md` rule 26 sets the standard:** *"Tests run hermetic: no absolute paths from a
developer machine, no dependency on a prebuilt `bin/`, no network, no shared state."* The
software-side tests hold to it: `config_sources.rs` uses `include_str!` over the registry
*"so the test is hermetic on the build box"*; the recovery detectors are documented as
*"pure over its inputs — it reads the disk or a recorded class, and it never writes"*; and
`Probe` exists precisely so a caller can supply each input *"without touching the host
machine's own state."*

**What is genuinely rigorous:**

- `config_sources.rs` (§3) — a registry that cannot drift from the live inventory.
- `writers/merge.rs` (20 tests) + `writers/mod.rs` (18) — the never-clobber contract,
  including the refusal when the file does not parse.
- `tests/client_config_fixtures/` — 77 `#[test]` across 21 fixture files, one per vendored
  client config, with `support.rs` (1,041 lines) driving them by name through
  `omega_agent_studio::clients::client_writers()`.
- `omega-settings/src/defaults.rs::mod inventory` — `every_researched_family_ships`
  (line 2391) and the software equivalent fail if the inventory shrinks.
- `omega-bridge/src/scenario_tests.rs` (1,190 lines) — rotation, benching, overload.

**What is not, and it is the recurring shape:** a suite whose subject has no production
caller. Concretely:

| Suite | Tests | Production caller |
|---|---|---|
| `writers/` 25 per-client modules | 173 | **none** (§1.1) |
| `recovery/adapters/*` | 22 files, ~2,400 lines | the acting surfaces sweep Chatbox only (§2.2) |
| `classify.rs` recorded-status detectors | part of 39 | `Probe.recorded` is never populated (§2.2) |
| `omega-health` | 7 | wired in name only; `check_all` has **zero** callers — see §8 row 5 |
| `omega-config` | 10 | a *second*, parallel config loader — used by `omega-cmd-api`, `omega-cmd-media-mcp` and `omega-cmd-worker`, never by the daemon |
| `omega_memory::Store::compact` | 2 (lines 1003, 1021) | no tool calls it (§7.2) |
| `omega_memory::INSTRUCTIONS` | asserted only by its own doc test | no caller (§7.2) |

That table is the answer to *"then what exactly has the models been doing since"* on the
testing axis: a great deal of carefully-built, well-tested machinery whose wiring stops one
step short of the daemon.

### 4.3 The prompt clusters

**`PROMPTS-2026-12-17.md`, "The priority order" — *"then resolving all issues accounted for
with all rigorous testing".***
**Instruction**, and the only one in the priority order that is unqualified.
**Where it lives:** §4.1-§4.2. **Verdict:** **PARTIAL** — the estate is large and hermetic,
and roughly 280 tests plus 2,400 adapter lines sit on unreachable subjects.

**P486 — *"THE SANITIZER FIRST (internal/mcp/sanitize.go): the sending middleware that caps
tool output and strips control bytes (the same cap constants), with its Go tests
translated. This is the feature the operator just asked to keep working - port it exactly."*
then *"Translate the Go tests 1:1 (including sanitize_test.go)."***
**Instruction**, with an explicit ordering and an explicit "port it exactly".
**Where it lives:** `omega-mcp/src/sanitize.rs` (238 lines, 19 tests) —
`DEFAULT_TOOL_OUTPUT_CAP = 30_000`, matching Go's `DefaultToolOutputCap = 30000`
(`omega/internal/mcp/sanitize.go:22`); `sanitize_text` with the zero-means-default rule;
`strip_controls` keeping `\t\n\r` and removing the rest of C0 plus 0x7F; and
`sanitize_value` walking the payload so *"a control byte cannot survive as a `\u00xx`
escape."* It is wired: `omega-mcp/src/server.rs:255,263,283` sanitises **every** tool result
and every tool error, with the cap supplied by the caller —
`McpServer::new(Implementation::new(SERVER_NAME, SERVER_VERSION), TOOL_OUTPUT_CAP)` at
`bridgemcp.rs:439-442`, and `tool_cap: cfg.memory.compaction.tool_output_cap_bytes` at
`bridgemcp.rs:424`. So the cap is an operator setting, which is what both P486's "the same
cap constants" and `AGENTS.md` rule 46 require.
**Verified:** 19 tests in the module, 61 in the crate; `server.rs` calls the sanitiser on
the success path *and* the error path.
**Verdict:** **DONE**, and one of the cleanest ports in the tree. Full detail in §8.
**Matrix row:** `A/DONE`, but its evidence is wrong — it cites *"media-mcp send path
omega-cmd-media-mcp/src/main.rs:145-200"*, while the production caller is
`omega-mcp/src/server.rs::call_tool`, invoked from `omega-agent-studio/src/bridgemcp.rs`.

**P579 — *"the 7 MCP tools fully implemented against the production engine and the
store/continuity traits, and cmd-media-mcp's binary complete. Test each."***
**Instruction**, countable.
**Where it lives:** `omega-cmd-media-mcp/src/tools.rs` (1,392 lines) registers all 22 of
Go's `internal/mcp/tools.go` tools — I extracted both catalogs and they match name for
name: `list_models`, `generate_image`, `edit_image`, `generate_video`, `animate_image`,
`generate_speech`, `generate_sound_effect`, `generate_3d_asset`, `submit_generation_job`,
`get_job_status`, `cancel_job`, `retry_failed_job`, `get_job_result`, `register_asset`,
`approve_asset`, `get_character_reference`, `get_scene_specification`, `check_continuity`,
`assemble_timeline`, `export_video`. There is also a second `generate_video` registration
(`tools.rs:230` and `:264`) carrying a duration-bearing schema, which a reader should
confirm is deliberate rather than a duplicate.
**Verified:** 15 tests in `omega-cmd-media-mcp` — against 22 tools, the thinnest coverage of
any surface in the tree.
**Verdict:** DONE on the deliverable, **PARTIAL** on "test each".

**P600 and P904 — the coverage-mapping audits** (*"map its completed functionality back to
Go source files. Report Rust module/crate coverage and exact Go file counterparts, noting
partial modules/stubs"*; P904's per-writer gate comparison).
**Instruction**, read-only analysis. Both are `?/UNVERIFIED` in the matrix — *"no re-check
row exists"*. §1.1 and §8 answer P600 for the software half; P904 is answered in §1.2.

---

## 5. Everything configurable

### 5.1 The prompt

`PROMPTS-2026-12-17.md`, "The priority order", the last clause:

> *"everything that is configurable in the software, any settings at all even the mcp and
> plugins from the market place must be configurable from our tool"*

And the two earlier statements of the same intent in `TOTAL-PROMPTS.MD`:

- P342: *"check the tool for anything that will be better configurable and infact the tool
  itself and everything in it must be configurable totally"*
- P332: *"check the tool for anything that will be better configurable and infact the tool
  itself and everything in it must be confiiigurable totally"* — same words, misspelling and
  all, twice.

### 5.2 What is configurable

`omega-settings/src/settings.rs`'s `Settings` carries **16 top-level groups**:
`auto_services`, `media_fix`, `providers`, `feed`, `logging`, `server`, `nvidia`, `mcp`,
`job`, `update`, `bridge`, `limits`, `memory`, `clients`, `agents`, `software`.

The `config` command group (`configcmd.rs:52-63`) is the operator's handle:
`path | show | get | set | unset | validate | init | reset-defaults`, with a **dot path
that indexes lists** — `document_get` (`configcmd.rs:1295`) walks
`"providers.families.0.base_url"`, and the tests pin it
(`configcmd.rs:2685-2688`: *"the dot path walks a list index, so one family's field is
reachable"*). So `software.5.enabled`, `software.14.config_path_linux` and
`clients.crush.rotation` are all reachable from the tool's own surface. `validate`
(`omega-settings/src/validate.rs`, 1,033 lines, 8 public functions) rejects a malformed
value before it is written; `get` masks `bridge.auth_token` unless `--raw`
(`configcmd.rs:2697-2701`).

Per client, what an operator can turn off or move:

| Knob | Where |
|---|---|
| every client's `enabled` switch | `settings.software[n].enabled` — 42 independent switches |
| every client's config path | `settings.software[n].config_path_{linux,darwin,windows}`; a relocation wins over the researched path via `PathSource::Configured` (`clients.rs:2282-2291`) |
| every native writer's `enabled`, `path`, `only_if_installed`, `rotation` | `settings.clients.<crush\|codex\|zed\|goose\|hermes\|antigravity\|claude\|deepai_code>` |
| the MCP server itself | `settings.mcp.enabled` — off means *"no client writer registers an omega MCP server, the bridge's `mcp` command refuses to start"* (`settings.rs`, the `MCP` struct doc) |
| the MCP server's identity, transport, cap and model scope | `settings.mcp.{name,version,transport,tool_output_cap,models}` |
| the bridge's MCP endpoint | `settings.bridge.mcp.{enabled,transport}` |
| the tool-output cap that drives the sanitiser | `settings.memory.compaction.tool_output_cap_bytes` → `bridgemcp.rs:424` |

`AGENTS.md` rule 46 — *"The user can turn every part of the tool off"* — is implemented in
the strongest form: the switch is a setting, and `plugin_install` **refuses** when MCP is
off rather than writing a registration that points at a surface which refuses to start
(`bridgemcp.rs`, the handler's first branch). That is the rule correctly read as an intent.

### 5.3 What is not configurable, and the code says so

**Marketplace plugins: nothing.** I searched `rust/crates` for `marketplace` and found 16
hits, all of them vocabulary in a note or a comment — a client's own marketplace is
documented as a GUI channel in `defaults.rs:1791`, `bridgemcp.rs:1132,1322,1399`, and the
Trae/Codeium recovery adapters. There is no `settings.plugins` group, no plugin registry,
no `plugins` subcommand, and no `plugin_*` tool beyond `plugin_install`. A plugin the
operator installs through Cursor's or Msty's marketplace is invisible to the tool.

**`plugin_install` installs one thing: the tool's own MCP server.** Its input is `client`,
`path` and `dry_run`, and it emits exactly one entry, `omega_entry(cfg)` — this executable,
`bridge mcp`, and the settings file the client process should resolve. It cannot register a
third-party MCP server, because nothing supplies the server list.

**The mechanism exists and is never filled.** `clients.rs`' `CustomEntries` (the doc is
explicit) — *"`Config` carries no field for a custom provider or a local model, and
inventing one is not this file's to do, so **the daemon passes the empty set** and the
surface that takes them is public."* `write_inventory` calls
`write_inventory_for(cfg, &home, &CustomEntries::default(), logger)` (`clients.rs:3063`),
and `CustomEntries` carries exactly the three things that would make the promise real:
`servers: Vec<ServerSpec>` (MCP servers to register everywhere), `provider:
Option<CustomProvider>` (an id, a base URL, a model list), `local_model: Option<LocalModel>`.
So the operator's *"any settings at all"* has a public Rust API and **no settings key, no
CLI flag and no tool input** that reaches it.

**`CustomProvider` and `LocalModel` are additionally half-served by the write itself.**
`provider_section`'s `IdMap` arm (`clients.rs:2651-2660`) writes a custom provider's
`options.baseURL` and **nothing else** — no headers, no models, no credential — while the
`family_rows` path writes baseURL, headers and models for a family. A custom provider is a
stub in the same function that fully serves a researched family.

### 5.4 The prompt clusters

**P332 / P342 — *"the tool itself and everything in it must be configurable totally"*, with
P342's task 2 naming the failure mode precisely: *"Enumerate every settings knob that is
accepted but does nothing (validated-but-dead). For each: implement or remove, with a
recommendation."***
**Instruction**, two parts, and part 2 is the sharper one.
**Where it lives:** §5.2 covers part 1 and it is broadly done. Part 2 — the
validated-but-dead audit — **exists as research and not as code**, and it is the best
precedent in the tree. `rust/verify/research/CONFIG-CONSUMERS.md:8` states the rule —
*"**A config key with no consumer is a knob that lies**, and that is the defect class this
project has already produced twice (`settings.mcp.models` scoped and never read;
`bridge.models` validated into a field nothing consults)"* — and I checked both named knobs
against the current tree: **both are now consumed.** `settings.mcp.models` reaches
`Config.mcp_models` (`config.rs:1052`) and builds the surface's `ModelScope`
(`bridgemcp.rs:139`); `settings.bridge.models` is resolved by
`Bridge::model_policy_effective` (`settings.rs:845`, called at `config.rs:1015-1017`) into
`bridge_models_policy`, which reaches the bridge (`bridgemcp.rs:607`,
`omega-cmd-auto-services/src/main.rs:218`, `omega-bridge/src/server.rs:1260`). So the
research found the defect and the defect was closed.

The knobs still lying, all software-side, each verified by tracing its consumers:

| Knob | Settable from the tool? | Consumer |
|---|---|---|
| `CustomEntries::{servers, provider, local_model}` | no — `Config` carries no field | the daemon passes `CustomEntries::default()` (`clients.rs:3063`) |
| `Client::base_url` (the Zed target) | yes, `config set` | none — the doc says *"kept for compatibility … it is ignored now"* |
| `omega-health`'s `check_all` | n/a (an API) | zero callers; `/health` serves a hardcoded body |
| `omega-config::load()` | 10 env vars | a *second* config source beside `omega-settings` |
| `omega_memory::INSTRUCTIONS` | n/a | zero callers, and it names a tool that does not exist |
| `omega_memory::Store::compact` | n/a | 2 callers, both its own tests |
| `Probe.recorded` | n/a | never populated |
| `plugin_install`'s custom-server input | no | the handler has no such input |
**Verdict:** **PARTIAL.** The settings surface is wide and `validate` is real. The
validated-but-dead sweep was performed once, as research, on 2026-12-16 — it found two, and
both were then fixed — and was never turned into the standing test or command P342 asked
for, so the eight rows above survive unnoticed.
**Matrix row:** P332 `A/PARTIAL` (*"eight client writers; still four families; top-20
families NOT added"*) — the family half is the other agent's, and its premise is stale
(101 families now ship). P342 `A/DONE` with evidence *"whole config group wired"*, which
does not answer its task 2.

**`PROMPTS-2026-12-17.md`, "The priority order" — the marketplace-plugins clause.**
**Intent, not a task.** He is not asking for a Cursor-plugin installer; he is asking that
nothing he might want to change be outside the tool. The MCP half is done (rule 46, §5.2).
**Where it lives:** **nowhere**, for plugins and for custom providers/local models.
**Verdict:** **OPEN** on the plugins clause, **OPEN** on custom providers and local models,
**DONE** on the MCP clause. This is the largest single unstarted surface in the software
half, and the code's own doc concedes it.

---

## 6. The five claims, checked against the tree

From `PROMPTS-2026-12-17.md`, "The gaps he found that nobody had reported":

> *"agentrouter is not even working at all and the agents dont even have their correct
> acceptable inputs set yet these were among the first set of instructions, the config
> path, and im sure that the config test that i said should be done by getting all the
> config related sourcefiles are not even started yet, then what exactly has the models
> been doing since, have they been able to resolve the status codes implementations at
> all, have they gotten all the necessary docs and implementation on the providers' apis
> yet."*

Each was checked against the tree, not against this document's predecessors or another
agent's word.

### Claim 1 — "agentrouter is not even working at all"

**TRUE as stated; the fix exists and is UNCOMMITTED.**

`git log --oneline -S "AGENTROUTER" -- rust/crates/omega-settings/src/defaults.rs` and the
per-commit greps settle it: the string appears in **no commit** — not in `92a1c7a` (the port
commit, 0 hits), not `7103da2`, not `6e18ddc`, not `844a5f5`. It exists only in
`git status`'s 80 modified files. So at the moment he spoke, a Rust daemon that read its
factory defaults had no AGENTROUTER family, discovered no `AGENTROUTER_AGENT_*` account,
and his keys sat unused — exactly as the working tree's own comment records:

> *"AgentRouter: the fifth family the Go daemon shipped (`omega/internal/settings/
> defaults.go`). The port kept the four families it was told to keep and dropped this one,
> so after the binary swap no `AGENTROUTER_AGENT_*` account was ever discovered and the
> operator's keys sat unused — "agentrouter is not working at all". Verified live
> 2026-12-17 with the operator's own key: GET https://agentrouter.org/v1/models answers 200
> to the bare `x-api-key` credential under the Claude Code wire-image headers (the WAF in
> front of the upstream refuses a bearer token there), and the one model the default group
> serves, deepseek-v4.1-flash, completes on /v1/chat/completions under both auth shapes."*
> — `rust/crates/omega-settings/src/defaults.rs`, the AGENTROUTER seed, uncommitted.

**The routing half was already committed and is traced end to end:**

| Step | Committed? | Evidence |
|---|---|---|
| `Family.api_key_header` + `Family.extra_headers` on the settings type | yes | `omega-settings/src/settings.rs`, 2 hits for `extra_headers` in `844a5f5` |
| the bridge's header rule | yes | `omega-bridge/src/server.rs::credential_headers` — *"an account that names its own key header (`x-api-key` for AgentRouter) sends the bare key under that name, because the WAF in front of that upstream refuses a bearer token"*, then the family's extra headers ride on top; 21 hits for `extra_headers` in `844a5f5` |
| the daemon threading both into `Account` | yes | `omega-cmd-auto-services/src/main.rs:173-183 bridge_account` |
| the AGENTROUTER row itself | **no — uncommitted** | `defaults.rs`, the seed and the `extra_headers: &[(...)]` literal |

**Verdict:** the claim was right, the diagnosis in the code is right, and the fix is real but
uncommitted, therefore unbuilt and unrun. Until it is committed, the deployed Rust binary
still cannot use the operator's AgentRouter key.

### Claim 2 — "the agents dont even have their correct acceptable inputs set yet"

**HALF TRUE. The probe and the gate exist; the metadata reaches one of the three clients
whose provider sections the tool writes, and reaches none of the other two.**

The probe is not assumed, it is executed: `service.rs::tiny_red_png()` (line 896) builds a
real 8×8 truecolour PNG in code — *"a placeholder, not an image: no question about its
content has an answer, so a text-only model answers as if it had seen nothing … This
fixture is a real image"* — and `service.rs:1099-1109` sends it with
`"what color is this image? answer with one word"`. `word()` classifies the answer into
`yes`/`no`/`unclear`, `image_support` is persisted, and `service.rs:5221-5256` writes the
verdict into the client's own allowlist with the third state named in a comment rather than
advertised as a capability:

> *"The image flag is a bool on the client surface, so the third state — bytes accepted,
> answer did not show the media was read — cannot be a value there. It is named in the
> comment instead, and the flag stays on the "not established" side, because advertising a
> capability the probe did not establish is the defect this probe exists to end."*
> — `rust/crates/omega-agent-studio/src/service.rs:5215-5220`

That is exactly right, and it is the model-behaviour probe `PROMPTS-2026-12-17.md` asked
for: *"you also need to investigate the config registration of the models and the probing
for mode support … in the prompts i gave i remember saying that you should send actual
images to them to know what will happen, thats how a real probe works not assume it doesnt
and them register wrongly."* Confirmed by measurement, per that file: *"a real 8×8 red PNG
sent to a model whose state records `image_support: ""` came back answering "Red"."*

**Where it does not reach:** the three descriptor-served provider sections.
`id_map_provider` (Kilo Code), `model_record` (Continue) and the `CustomModels` arm (Droid)
— `clients.rs:2640-2749, 2753-2834` — write `baseURL`, `headers`, `apiKey` and a bare model
id list. **No context window, no image flag, no reasoning flag.** The facts exist in
`service.rs` and stop at the RC file.

**And `capability.rs` — the module that was supposed to gate registration on what the probe
learned — does not gate on input modality at all.** Its `Capability` carries `active`,
`context_window`, `effort_levels`, `capabilities`, `free`, `is_health_answer`, `provenance`
(`capability.rs:125-150`), and `gate()` (`capability.rs:225-265`) refuses a model that was
never probed, marks one the provider does not serve inactive, and lists a missing context
window. `capabilities: Fact<Vec<String>>` is present but **no detector populates it from the
modality probe**, and `gate` never asks about it. So "acceptable inputs" is a probed fact
with no registration consequence for any client except the RC.

**Verdict:** **PARTIAL.** The probe exists, is real, and is tested (`service.rs:5937`
`the_image_the_probe_sends_is_a_real_eight_by_eight_red_png`; the plan tests at 7699-7778
assert `image_support` reaches `"yes"`/`"unclear"`/`"no"`/quiet-`"yes"`). The *registration*
of that fact is Crush-only.

### Claim 3 — "the config test that i said should be done … are not even started yet"

**FALSE, and it is the strongest thing in the software half.** Full detail in §3.
`rust/crates/omega-agent-studio/tests/config_sources.rs`, 412 lines, 6 `#[test]`,
`rust/configs/config-consumers.json` with 42 rows, the two dead paths pinned as defects with
their reader's real resolution quoted in the assertion. It is not merely started; it is
finished and it is the model the rest of this audit should be measured against.

### Claim 4 — "have they been able to resolve the status codes implementations at all"

**PARTIAL.** The corpus is complete (42/42 `software` folders, 100/100 `provider` folders
carry `status-codes.md`); the handling side is a 14-class registry with **3 repair verbs**,
two of whose status detectors (`CredentialInvalid`, `ProviderQuotaExhausted`) can never fire
because `Probe.recorded` is never populated, and whose two acting surfaces sweep **Chatbox
only**. Detail in §2.

### Claim 5 — "have they gotten all the necessary docs and implementation on the providers'
apis yet"

**DOCS: YES, comprehensively. IMPLEMENTATION: the provider half, which is the other agent's
scope.** What I verified here is the documentation: 100 provider folders × 4 documents =
400 files under `rust/docs/providers/`, plus `ENVOYGATEWAY` (the Agent Router / Envoy AI
Gateway research, 2026-12-14, with a `status-codes.md` that names its own absences) plus
`rust/docs/providers/README.md` and `copilot_extra.md`. 100 of 100 carry `status-codes.md`,
`behaviours.md` and `messages.md`. `rust/configs/providers.100.md` is the derived inventory
and its 101 rows are asserted into `defaults.rs::every_researched_family_ships`. The
software side has the same shape at 42 folders. Whether the *adapters* act on that corpus is
the provider agent's finding.

---

## 7. Go parity: "the progress append too, the sanitise too and other"

> *"the go project is still doing something better, it had the progress append too, the
> sanitise too and other but not for once have i seen any of them in this project."*
> — `PROMPTS-2026-12-17.md`, "What the Go project had and this one visibly lacks"

The file records the reading rule that has to be applied, and it is the right one:

> *"Note what he did **not** say: he did not say they were missing from the code. He said he
> has never **seen** them. A symbol existing is not the behaviour working."*

So the question is not "were they ported"; it is whether the behaviour matches. I traced both
and then compared the tool sets around them, which is where the real answer is.

### 7.1 `sanitise` — ported exactly, wired, and live on the surface clients talk to

**Two different sanitisers exist in Go and both are present in Rust.**

| Go | Rust | Status |
|---|---|---|
| `omega/internal/bridge/sanitize.go` — tool-call arguments must be a JSON object string | `omega-bridge/src/sanitize.rs` (238 lines) — `sanitize_tool_call_arguments`, byte-preserving via `catalog::JsonValue`'s field-order-keeping re-encode | ported; its module doc names the operator-visible defect: *"one bad row made every later request fail with the provider's 400 'must be a valid JSON object string'"* |
| `omega/internal/mcp/sanitize.go` — the sending middleware that caps output and strips control bytes | `omega-mcp/src/sanitize.rs` (238 lines, 19 tests), `DEFAULT_TOOL_OUTPUT_CAP = 30_000` = Go's `DefaultToolOutputCap = 30000` | ported **exactly**, P486's "port it exactly" |

**And it is wired, not just present.** `omega-mcp/src/server.rs::call_tool`
(server.rs:234-290) sanitises on **both** paths:

- success: `result = sanitize_value(result)`, then the text is re-encoded from the cleaned
  payload through `sanitize_text(&json::marshal_compact(&result), self.tool_output_cap)`, so
  *"no control byte can survive as an escape, and the text is capped"* (server.rs:252-267);
- failure: `sanitize_text(&message, self.tool_output_cap)` inside the `isError: true` result
  (server.rs:283).

The cap is the operator's: `McpServer::new(Implementation::new(SERVER_NAME, SERVER_VERSION),
TOOL_OUTPUT_CAP)` at `bridgemcp.rs:439-442` with `tool_cap:
cfg.memory.compaction.tool_output_cap_bytes` at `bridgemcp.rs:424`. The comment at
`settings.rs`' `MCP::tool_output_cap` doc names the payoff he cares about: *"a single NUL
makes the provider reject the whole request with 422."*

**Verdict on sanitise: DONE, verified by reading the call chain from the client's
`tools/call` to the byte on the wire.** He has not seen it work because it is a middleware
whose job is to be invisible — the only visible effect is a client's session not breaking.
The thing that would *prove* it to him is a session that survives a control byte, which is
what the 19 tests do and what no runtime log line reports.

### 7.2 `progress_append` — present, and it is the smallest part of Go's memory tool set

**Rust:** `bridgemcp.rs` registers 8 tools — `progress_read` (:445), `progress_append`
(:456), `context_status` (:467), `memory_search` (:480), `recovery` (:496), `list_models`
(:518), `chat`, `plugin_install` — against `omega_memory::Store`.

**Go's `omega/internal/mcp/memory_tools.go` carries 8 tools:**
`memory_instructions`, `progress_read`, `progress_append`, `progress_update`,
`progress_set_goal`, `context_compact`, `memory_search`, `context_status`.

Overlap: `progress_read`, `progress_append`, `memory_search`, `context_status` — **4 of 8**.
Missing from Rust, each absent from the whole tree (grepped `rust/crates`):

| Missing tool | Go behaviour | Rust |
|---|---|---|
| `progress_update` | edits a recorded ledger entry | **nowhere** |
| `progress_set_goal` | sets the ledger's goal section | **nowhere** — `omega_memory::Status` carries `goal: Option<String>` (`lib.rs:101`) and `compact` accepts it (`:327`), so the data is there and no tool writes it |
| `context_compact` | compacts the ledger, keeping decisions/facts/questions/errors/files | **nowhere** as a tool |
| `memory_instructions` | `InstructionsFor(root, cfg)` — *"a block that does not name the ledger path or the session id is a block the agent cannot follow"* | **nowhere** as a tool; `omega_memory::INSTRUCTIONS` (`lib.rs:852-857`) is a public constant with **zero callers** |

**And the sharp one.** `omega_memory::INSTRUCTIONS` tells an agent:

> *"When context_status says compaction is due (or you are running long), call
> context_compact with a structured summary: decisions, facts, open questions, errors,
> files. Never drop decisions, open questions, goal changes or errors."*
> — `rust/crates/omega-memory/src/lib.rs:855`

`context_compact` is **not a registered tool anywhere in the Rust tree**. The instruction text
the crate hands an agent names a tool that does not exist, and — unlike Go's
`InstructionsFor(root, cfg)` — it names no ledger path and no turn count and says nothing
about reporting the session id. Go's version is generated per deployment: *"the generic
discipline plus the concrete paths and numbers this install uses, because a block that does
not name the ledger path or the session id is a block the agent cannot follow."* Rust's is a
`const &str` with no caller.

`omega_memory::Store::compact(checkpoint) -> CompactResult` **is** implemented (lib.rs:314,
`CompactResult` at :114) — and is called only from its own two tests (lib.rs:1003, 1021).
The engine is there; the tool that exposes it to the agent is not.

**Verdict on progress append: the symbol exists, the behaviour works, and the surface
around it is half-built.** He has never seen it work for a reason that is not the code's
fault: there is no `memory_instructions` tool, so no client ever receives the block that
tells an agent the ledger exists, where it is, or that it should call `progress_read` at
session start. Go ships the handshake; Rust ships the mechanism without the doorbell.

### 7.3 "and other" — what else Go has that this one visibly lacks

Every item below is a count I took from both trees, not an impression:

| Surface | Go | Rust | Note |
|---|---|---|---|
| bridge MCP tools | 2 (`list_models`, `chat`) | 8 | Rust is ahead |
| memory/context MCP tools | 8 | 4 | see §7.2 |
| media MCP tools | 22 | 22 | name-for-name match, `tools.rs` |
| client config writers | 8 (`clients.go` registry) | 9 (the 8 + the inventory writer) | §1.1 |
| researched client inventory | none in code | 42 (`defaults.rs` SEEDS) | ahead |
| researched provider families | 5 shipped | 101 asserted | ahead |
| software failure classes | — | 14 declared, 3 with verbs | new surface |
| client status-code research | — | 42 folders | new surface |

**The pattern that answers "the go project is still doing something better"** is not that
specific behaviours are missing. It is that two mechanisms Go exposes to an *agent* — the
memory/context tool set, and the instruction block that makes an agent use it — are present
in Rust as library code with no tool in front of them. An operator looking at a Crush session
sees a working `chat` and no memory discipline, and concludes the port lacks it. He is right
about what he observed, and wrong about the cause: the cause is the missing handshake, not
the missing append.

---

## 8. Every software-side prompt with no implementation

Reported in full, per the standing instruction — *"Never limit the report of the agents in
any manner, allow them to find expression in every report."* Nothing here is inferred; each
row names what I searched and what came back empty.

| # | What is missing | The prompt / rule it answers | Evidence of absence |
|---|---|---|---|
| 1 | **Marketplace plugins configurable from the tool** | `PROMPTS-2026-12-17.md`: *"even the mcp and plugins from the market place must be configurable from our tool"* | `grep -rn marketplace rust/crates --include=*.rs` → 16 hits, every one a comment or a note string. No `settings.plugins`, no plugin registry, no command, no tool. |
| 2 | **A custom provider / local model / custom MCP server reachable from the tool** | P325 *"all the softwares must have all the available providers populated in their config files properly"* + P342 *"everything in it must be configurable totally"* | `clients.rs`' `CustomEntries` doc: *"`Config` carries no field for a custom provider or a local model, and inventing one is not this file's to do, so the daemon passes the empty set."* `write_inventory` passes `CustomEntries::default()` (clients.rs:3063). |
| 3 | **`progress_update`, `progress_set_goal`, `context_compact` tools** | Go parity, `PROMPTS-2026-12-17.md` *"the go project is still doing something better"* | zero hits in `rust/crates`; `Store::compact` (lib.rs:314) has 2 callers, both its own tests. |
| 4 | **`memory_instructions` tool, and the handshake block reaching any client** | same | `omega_memory::INSTRUCTIONS` (lib.rs:852) has **zero** callers tree-wide; the tool is not registered in `bridgemcp.rs`. |
| 5 | **A health endpoint that reports the truth** | P67 item 4 — *"health-check design: what a cheap liveness probe per model is (authenticated minimal call vs OPTIONS vs GET model card), cadence, failure thresholds → circuit breaker fields"* | `omega-health` is imported by `omega-cmd-api` and the registry is populated with **two fabricated dependencies** (`main.rs:63-77`: `status: Status::Healthy`, `latency_ms: 0`, `checked_at: now`), while `check_all` — the function that invokes the checkers and aggregates — has **zero callers** outside the crate. The `/health` route (`main.rs:389-394`) serves a hardcoded `{"status":"healthy","service":"omega-production"}` and never reads the registry, so `/health` answers healthy whatever the database or storage is doing. |
| 6 | **`Probe.recorded` populated by anything** | P344 *"then configure the tool to handle them in the best possible efficient manner"* | `classify.rs:193-195` `classify` builds `Probe::live()` with `recorded: None`; no caller in `rust/crates` sets the field. Two status detectors are unreachable. |
| 7 | **Recovery findings in the last-cycle status file** | `recovery/mod.rs:5-11` itself claims three surfaces | `status.rs` has **zero** references to recovery. Doc-truth bug under `AGENTS.md` rule 24. |
| 8 | **The repair sweep reaching 21 of 22 clients** | priority 2, "the status fixes" | `runner.rs:455 run_repair_command` hardcodes `adapters::chatbox`, discards `--client` (`let _ = client;`), ignores `--class`; `recovery/mcp.rs::survey` does the same and says so. |
| 9 | **Model metadata reaching the 3 descriptor-served clients** | *"the agents dont even have their correct acceptable inputs set yet"* | `clients.rs:2640-2749, 2753-2834` write baseURL/headers/apiKey/model-ids only; `Capability::capabilities` is populated by nothing and `gate()` never asks. |
| 10 | **One configuration source of truth** | P342 *"Enumerate every hardcoded/env-only value in the tool that a techy user would want in the settings file"* | Two loaders coexist: `omega-settings` (the daemon's settings file, `config set/get/unset`) and `omega-config::load()` (`omega-config/src/lib.rs`), which reads 10 env vars into a Go-era `Config` used by `omega-cmd-api`, `omega-cmd-media-mcp` and `omega-cmd-worker`. A user who changes a probe interval in the settings file has changed nothing the media MCP server, the API or the worker reads. |
| 11 | **A `plugin_install` that can register a third-party MCP server** | priority 5 | the handler's inputs are `client`, `path`, `dry_run`; it emits only `omega_entry(cfg)`. |
| 12 | **A validated-but-dead settings knob sweep, in code** | P342 task 2, verbatim — *"Enumerate every settings knob that is accepted but does nothing (validated-but-dead). For each: implement or remove, with a recommendation."* | The sweep exists as research (`CONFIG-CONSUMERS.md:8`, which found and named two) and not as a test or a command. Its two named knobs are now live; eight others are listed in §5.4 and none is enumerated anywhere. |
| 13 | **`config_sources.rs`' vendored-reader re-verification on this box** | the config test's own rule | `.oss-src/` and `repos-src/` are gitignored and absent, so 36 of 42 rows rest on documentation; the test correctly refuses to skip silently. |

### 8.1 Prompts with no implementation at all (categorised by nothing-exists)

Of the software-side prompts I read, these have **no artefact of any kind** in the tree, and
are not research (which produced data) nor Go-scoped (which the port superseded):

- the marketplace-plugins clause of `PROMPTS-2026-12-17.md` — see §8 row 1;
- the custom-provider / local-model half of P325/P342 — §8 row 2;
- P342's task 2 (the validated-but-dead enumeration) — §8 row 12;
- P444's task 5 and beyond, where they name Go files — the port carries the corresponding
  behaviour (`write_all` logs at Error and returns the first failure; `once` exits non-zero;
  the periodic rewrites stay non-fatal, `cli.rs:172-189`), so this is superseded rather than
  unimplemented.

Everything else I read has *something*. The pattern of the whole section is that what is
missing is wiring, not work.

---

## 9. Every instruction implemented as a task when it read as an intent

The failure mode the operator named. Each row states the intent, the task that was done
instead, and why the task does not satisfy the intent.

| Intent (his words) | The task that was done | Why it does not satisfy the intent |
|---|---|---|
| *"you should read all my prompts from all the sessions … so that you will produce something better in rust"* (`PROMPTS-2026-12-17.md`) | The matrix records 939 rows with class/state. 344 are `UNVERIFIED` and the four research prompts that built the software inventory are `C/NOISE` *"web research (Hermes CLI)"*, *"web research (Codex CLI)"*. | The intent was a port that **exceeds** Go. The task became a checklist whose noise column contains the prompts that made the port possible. Reading a research prompt as "no code artifact" is the same error as reading a config instruction as "write a file". |
| *"then configure the tool to handle them in the best possible efficient manner"* (P344) | The catalogue was produced and the taxonomy table written. Matrix: `C/NOISE`, *"answered - the same corpus exists"*. | "Handle" is a state. A status class whose detector cannot be reached is not handled, however complete the table. |
| *"This is the feature the operator just asked to keep working - port it exactly"* (P486) | The module was ported and its tests translated. Matrix evidence: *"media-mcp send path omega-cmd-media-mcp/src/main.rs:145-200"*. | "Keep working" is the intent. The evidence names a file that is not the production caller; the fact that it *is* wired (through `server.rs`) was never recorded, so a reader checking the matrix would conclude it is wired somewhere it is not. |
| *"all the softwares must have all the available providers populated in their config files properly"* (P325/P306) | Eight `clients.rs` writers registered, every one iterating `cfg.providers`. Matrix: *"all eight writers registered, not only crush"*. | Eight writers ≠ 42 clients, and the inventory writer the matrix does not count is the one that serves most of them. The count that was finished is the count the prompt did not ask about. |
| *"the config test that i said should be done by getting all the config related sourcefiles"* (`PROMPTS-2026-12-17.md`) | He believed it unstarted; it exists. | The inverse error, and worth recording: a claim of absence that a tree search would have overturned. It cost nothing here because the artefact is real, but the same shape of claim (claim 1) was true. |
| *"i want the agents to first handle all the software integrations and issues first"* (`PROMPTS-2026-12-17.md`) | Surfaces were built: 22 adapters, 14 classes, 29 writer modules, a health registry. | "Handle" for a client config means the daemon acts on it. Three of those four surfaces are reachable only from a manual command or from a unit test. The intent was continuous handling; the task was capability. |
| *"any settings at all … must be configurable from our tool"* (§5.1) | `config set/get/unset` over 16 groups with a list-indexing dot path, `validate` real. | The tool is configurable. The tool's *plugins* and the operator's *own* custom providers are not, and the code says so in a doc comment rather than a task. The clause he emphasised was the one left undone. |
| *"the agents are never to be idle so long as there is work to do"* / *"i dont want any agent to stop working unless all these things are verified"* (`PROMPTS-2026-12-17.md`) | Work continued steadily and produced a large estate. | "Verified" is the qualifier. An agent kept busy on a module with no caller is idle in the only sense that matters, while the verification he asked for — a behaviour whose removal fails a test — is absent for ~280 tests' worth of subject. |
| AGENTS.md rule 47's *"the daemon can find such sessions on the host and fix them"* | `mediafix` + `SessionDbCorrupt`'s verb + 29 tests. | Repairable in place: yes. Found by the daemon: no — `repair` is reached only from `cli.rs:705`. |
| Go's `InstructionsFor`: *"a block that does not name the ledger path or the session id is a block the agent cannot follow"* | `omega_memory::INSTRUCTIONS` as a `const &str`. | The intent is a per-deployment block. The task is a constant. It also names a tool that does not exist, so it is worse than absent: an agent that follows it calls a tool that returns "unknown tool". |
| `repair --class <class>` in the usage text | The flag parses and is discarded. | The task "accept the flag" was done; the intent "filter to one class" was not. An operator who passes it gets an unfiltered Chatbox sweep and no warning. |

---

## 10. Where this disagrees with the existing matrices

`PROMPT-INSTRUCTION-MATRIX.md` is the audit trail and is append-only in spirit; these are
corrections to carry into a re-check, not edits to make here.

| Matrix row | Its verdict | What the tree says |
|---|---|---|
| P231, P233, P234, P325 | `C/NOISE` — *"web research … no instruction"* | These produced `software.40.md`, `software.40-sources.md`, 42 `docs/software/` folders and `PLUGIN-MCP-SURFACE.md`. The inventory is data the code reads. Noise is wrong; the verdict class should be `A/DONE` with the artefacts as evidence. |
| P344 | `C/NOISE` — *"answered - the same corpus exists"* | The catalogue exists; the "handle them" clause is PARTIAL and two detectors are unreachable. |
| P272, P306, P362, P937 | `A/DONE`, evidence *"eight writers wired"* / *"all eight writers registered"* | Nine writers now, and the inventory writer is not one of the eight. P937's `A/PARTIAL` note (*"recover.rs and agents.rs still absent"*) is stale — both exist (`recover.rs`, `agents.rs` are in `omega-agent-studio/src/`). |
| P459 | `A/DONE`, evidence *"161 #[test] in-crate"* | 230. |
| P486 | `A/DONE`, evidence *"media-mcp send path omega-cmd-media-mcp/src/main.rs:145-200"* | The production caller is `omega-mcp/src/server.rs::call_tool`, via `bridgemcp.rs`. The verdict is right and the evidence is wrong. |
| P332 | `A/PARTIAL`, evidence *"still four families; top-20 families NOT added"* | 101 families ship (100 + AGENTROUTER), asserted by `defaults.rs:2391`. The family half is closed; the configurability half is PARTIAL for the reasons in §5.3. |
| P379, P382, P388, P444, P551, P313 | `D/OUT-OF-SCOPE` (naming the Go tree) | Correct on scope, but P379/P382/P388 have real Rust counterparts (`paths.rs`, `platform.rs`) that the rows' own evidence names. P551's deliverable `rust/CONFORMANCE-ANALYSIS.md` exists and its verdict (`C/NOISE`) should be `A/DONE`. |
| P600, P904 | `?/UNVERIFIED` | Answerable from the tree; §1.1, §1.2 and §7 answer them for the software half. |
| P409 | `C/NOISE` — *"desktop-parity audit request; delivered as omega/docs/PARITY-AUDIT.md"* | The Go deliverable exists; the Rust defect P409 filed against Go is **open in the port** — the Windows install plan carries no `HOME`/`XDG_CONFIG_HOME` and no `obj=`, where Linux and darwin both carry the identity block (§1.2, P409). |

---

## 11. The limits of this audit

Stated so nobody has to guess what was and was not checked.

- **Nothing was built and nothing was run.** `AGENTS.md` forbids building on the
  workstation. Every "verified" above means traced and read. A test that *passes* is
  asserted only where the tree itself asserts it in a doc comment; I counted `#[test]`
  markers, I did not execute them.
- **No source file was modified.** This document is the only file written; no `.rs` file,
  no `Cargo.toml`, no settings fixture and no prompt record was edited. It lives untracked
  (`??` in `git status`) so the working tree's 80 modified files are untouched by it.
- **The Windows arms of the per-OS config paths are unverified from this Linux box**
  (`paths.rs:43,62,157` are `cfg!(windows)` and dead under this build). I record them as
  unverified rather than as gaps.
- **The vendor half of `config_sources.rs` is unverified** because `.oss-src/` and
  `repos-src/` are gitignored and absent. The test's own rule — never skip silently — is
  what makes that honest, and it is the reason §3.4 says 36 rows rest on documentation.
- **The provider half of claim 5 is the other agent's.** I verified the documentation
  (100 folders × 4 documents) and stopped there.
- **`omega-auto-services.service` was never touched**, and no live state was read: every
  path in this document is a source path, and the operator's live settings file was not
  opened.