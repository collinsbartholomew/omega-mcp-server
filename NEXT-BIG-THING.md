# NEXT-BIG-THING

**Source:** `NEXT-BIG-THING.TXT` (the verbatim record — kept at the repository root).
*(Corrected 2026-12-16 by the doc-truth audit: this line claimed the instruction was
"recovered verbatim in `TOTAL-PROMPTS.MD`". It is not — no phrase of the TXT appears
in the 939 prompts (grep: "100 of the top provided", "supper fast and parallel",
"status codes of all the providers" — all zero hits). The recovery gap is real and
tracked as item A2 of `rust/verify/audit/PROMPTS-BACKLOG-FINAL.md`; the TXT file is
the record until the prompt record absorbs it.)*
**Received:** 2026-12-13. **Status:** open, worked bit by bit.

This is the largest single instruction in the prompt history. It is one dense
paragraph naming ten deliverables, so it is broken out here into individually
verifiable work items with the order they will be attempted. The operator's
constraint on this batch: *"the implementations must be taking bit by bit cuz
thet are a large undertaking"*.

Nothing in this file replaces a rule in `AGENTS.md`. Where a delivery would
conflict with rules 34/35 (no deploy while the port is incomplete) or rule 26
(hermetic tests), the conflict is resolved in favour of the safety rules and
recorded here, as rule 48 requires.

---

## The instruction, broken into its ten parts

| # | Deliverable | Depends on |
|---|---|---|
| 1 | Every agent checks **every part of the project** for what is wrong and where a better approach exists | — |
| 2 | **The bridge is high priority**: super fast, parallel processing | — |
| 3 | **Every feature spread across all supported softwares and providers** so long as they support it | 2 |
| 4 | **100 of the top providers** supported | 6 |
| 5 | **40 of the top softwares** supported | 6 |
| 6 | For open-source softwares: read their **repos for every config-affecting source file** and every perfect setup for all providers/models, identifying every **model class and tier** | — |
| 7 | Those config source files are **downloaded into the project and integrated as tests** — "a strict direction and must follow" | 6 |
| 8 | A **documentation folder per provider and per software** holding all its docs | 6 |
| 9 | **Every status code of every provider** researched and documented, with the reason for each info/error/warning | 6 |
| 10 | Every behaviour a software reports in any scenario that affects agentic work, documented from the original platform | 6 |

## Order of work

The dependency order is 1 → 2 → 6 → 4/5 → 3 → 7 → 8/9/10. Parts 9 and 10 are
research-bound and run in parallel with the code work once the provider and
software inventories (6) exist, because they are the inputs.

## Standing instruction on the workflow

The operator has said, repeatedly and in several forms, that these instructions
will keep arriving and must be followed one by one without any being missed: see
rule 48 of `AGENTS.md`, the `PROMPT-INSTRUCTION-MATRIX.md` per-prompt table
(939 prompts, each classified), and `rust/docs/providers/PROGRESS.md`. A new
clarification from the operator is appended here in the same commit that
implements it.

| Wave | Parts | Scope | Why now |
|---|---|---|---|
| 1 | 1, 2 | Project-wide defect audit; bridge speed and parallelism | The bridge is named high priority and everything else routes through it |
| 2 | 6 | Provider and software inventories as data: 100 + 40 | Everything downstream needs the list before it can be built |
| 3 | 4, 5 | Family/software tables from the inventories | Data, not code (rules 8, 38, 39) |
| 4 | 3 | Feature parity across every software and provider | Needs both inventories |
| 5 | 7 | Config source files vendored as tests | Needs the software inventory |
| 6 | 8, 9, 10 | Documentation folders and status-code catalogues | Research-bound, runs alongside 3-5 |

## What "supported" must mean here

A provider or software is only "supported" when all of these hold, per rules
38-39 (capability is probed, never hardcoded; providers and models are data):

1. It is a **settings entry**, not a branch in code: one more row in
   `providers.families` / the client table, no new `match` arm.
2. Its **capabilities are probed** before registration, never written by hand.
3. Its **config writer is real**: the files it actually reads, at the paths it
   actually uses, on every platform it ships (rule 7).
4. Its **status codes and messages are documented** in its own folder (parts
   9-10) with the reason for each.
5. It has a **test that proves the config round-trips** (part 7).

A provider counted without those five is a name in a list, which is the
"documented seam is not a completion" failure rule 33 names.

## Operator clarification 2 (2026-12-13), recorded verbatim

> "when the agents gather the config related files, and the provider api
> documentation and the status codes and messages and other related infos like i
> said (remember that they must get everything, no exceptions even if a bit
> insignificant), the config writing must pass all the tests and the writing must
> be able to configure anything by the users command meaning that the
> configuration of the software itself will be 100% supported but only by command
> so maybe through the commandline and every software must support every provider
> no matter what ad every provider every software. there must be so much test to
> emulate every single behaviour to achieve production bug proof. document these
> and ill still provide others later"

Five things this changes, and each supersedes something recorded above.

### 1. Completeness of the research: no exceptions

"they must get everything, no exceptions even if a bit insignificant". The
`software.40-sources.md` and the per-folder docs may no longer omit a file or a
behaviour because it looks minor. A header name, a retry hint, a concurrency
default, a pagination cursor, an undocumented-but-observed status: all of it is in
scope. The test for whether something was gathered is not "does it matter" but
"did the platform document it".

This also closes the earlier escape hatch where a row was marked UNVERIFIED and
left. An UNVERIFIED row is a **task with a named reason**, not a resting state.

### 2. The config writing is command-driven and total

"the writing must be able to configure anything by the users command … the
configuration of the software itself will be 100% supported but only by command".

So the universal interface is the command line, not a file. A user must be able
to configure **everything** the software can express through a command — every
provider entry, every model entry, every flag — and the config *files* the
writers produce are one output of that command, not the interface itself. Where
a client takes no config file at all, the command is still the requirement: it
either drives the client's own CLI, or it writes what that client does read, or
the gap is named and cannot be worked around.

### 3. Every software supports every provider, without exception

"every software must support every provider no matter what ad every provider
every software".

This supersedes the "0 of 4 — account-gated, cannot take a config file" rows
recorded earlier in `software.40.md` as an accepted ceiling. They are no longer an
excuse; they are work items. For an account-gated client the support may be
through whatever the client *does* accept — its env, its CLI, its plugin, its
account-level API — but "it has no config file" no longer ends the question.

### 4. The tests must emulate every behaviour

"there must be so much test to emulate every single behaviour to achieve
production bug proof".

This is a corpus, not a coverage percentage. Each behaviour documented in
`rust/docs/**/behaviours.md` gets a test that drives the bridge or the writer
through that behaviour and asserts the routing decision it produces: a transient
overload benches and retries, a permanent rejection refuses, a moved family
answers with the new route, a maintenance_mode family is not enabled. The
documented table is the test plan.

### 5. The gate is now explicit

"the config writing must pass all the tests". The acceptance gate for the
config-writing path is therefore:

1. every documented behaviour has an emulating test, and every test passes;
2. every software can be configured entirely by command;
3. every software supports every provider, or the exception is named with the
   reason and the work that would close it;
4. the research is complete with no UNVERIFIED row left resting.

## Operator clarification (2026-12-13), recorded verbatim

> "we'er building a full agent routing studio so no limit and even the crush needs the research
> too so everything will be standard. so proceed. but i said that each of the softwares and
> providers will have their pwn docs folder were all the information i talked about will be kept"

Two things this changes:

1. **No ceiling on the count.** "100 providers" and "40 softwares" are the *first* tranches, not a
   cap. The inventory is a superset of what the port supports today and it grows by adding rows.
   The same applies to softwares: the 41 named are the start, and the account-gated ones still get
   a folder even though they can never take a config file.
2. **Crush is not special.** The operator's standing rule 6 makes every implementation universal and
   not client-specific, so Crush gets the same research, the same folder, and the same standard as
   every other client. Treating it as the reference client would be the defect rule 6 names.

## The documentation layout (parts 8, 9, 10)

Every provider and every software gets its **own folder**, under:

```
rust/docs/providers/<PREFIX>/      # OPENAI, ANTHROPIC, NVIDIA, OLLAMA, OPENROUTER, ...
rust/docs/software/<NAME>/         # crush, claude-code, codex-cli, continue, zed, ...
```

Each folder holds the same four documents, so a reader (human or agent) finds the same thing in the
same place everywhere:

| File | What it carries |
|---|---|
| `README.md` | Identity: the `Family` row or client row from the inventory, the verification date and method, the live-probe result, and what remains unverified |
| `status-codes.md` | **Every** status code the provider or software returns, with the reason for it — what an info, an error and a warning each mean, and what the caller must do |
| `messages.md` | The literal message text or shape the provider or software returns, mapped to the status code that carries it, so a message can be recognised rather than guessed at |
| `behaviours.md` | Everything else that affects agentic work: rate limits and their headers, retry semantics, streaming behaviour, concurrency, tier transitions, timeouts, pagination, and every scenario the original platform documents |

The rule the operator set, restated: **so long as it is documented in the original platform, it must
be documented here.** An undocumented behaviour is not a small omission; it is the class of gap that
makes a routing decision wrong.

## Rule 6 tension, recorded

Rule 6 requires every implementation to be universal, not model- or
provider-specific. Parts 4/5/6 are the opposite pressure: 100 named providers
and 40 named softwares, each with its own config shape and its own status
codes. The resolution: the **per-provider data is data** (settings entries and
documented tables), and the **code paths stay one**. A new family must need no
code change; a new software must need no code change beyond registering its
writer. Where a software genuinely cannot be expressed in the shared shape
(rule 6's "genuine uniqueness case"), that case is documented where it is.

## Network and hermeticity

Rule 26 keeps the *tests* hermetic. Parts 6-10 are research and documentation
work that cannot be hermetic, so they are split: research happens out of band
(web search, repo reads), and what lands in the repo is (a) data tables, (b)
vendored config fixtures, and (c) tests that read those fixtures from disk.
No test reaches the network, and no vendor file is a credential.

## What is explicitly out of scope

- Deploying, installing, restarting or pushing anything (rules 34, 35). The
  release checklist in `PROMPT-INSTRUCTION-MATRIX.md` still governs that.
- Byte-parity with the Go binary: the Go tree is not the reference.
- Re-deriving the 939 recovered prompts: they are audited and tracked.

## Tracking

Each wave appends its measured state here as it closes, with the same rule 24
discipline: a doc that claims a mechanism the code does not have is a bug.