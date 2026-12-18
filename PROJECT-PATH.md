# The path for this project

Written 2026-12-17 after an audit that answered the operator's question directly:
*"some of the go implementation were below standards which lead to the creation of
this port … but the go beats the rust in many areas and even got the model
registration contexts properly."*

This file is the order of work. It is not a wish list; every item below is a
defect that has been observed, measured, or proven by sending real bytes.

---

## The one finding that organises everything else

**The port carries Go's parsing and not Go's judgement.**

Go's `catalogEntry` and the Rust reader both handle `endpoint`,
`context_window`, `context_length`, `max_output_tokens`, `pricing`,
`capabilities.vision`. The parsing is there in both. What differs is what happens
next.

Go's `probe.go:700` has **`probeChatMedia`** — it sends an actual image, audio and
video to establish what a model accepts, with a per-modality deadline because
*"media models answer slowly, and a hung endpoint must not hold a provider slot
for the whole cycle context."*

Rust has no equivalent. It reads `capabilities.vision`, and when a provider does
not publish that field it records nothing.

### The proof, measured today

A real 8×8 red PNG, built from scratch, sent to a model whose state file says
`image_support: ""`:

```
qwen/qwen4-35b-a3b:                     ACCEPTED an image -> said '**Red**'
nvidia/nemotron-3.5-super-vl-120b-a12b: ACCEPTED an image -> said 'Red'
```

Both models see images correctly. Every client config the tool writes says
`--supports-images false`. **The tool is telling clients a false thing about a
fact it could have established with one cheap call.**

The same shape appears in the endpoint field. Go's comment states the reason that
field exists:

> *"probing it on /chat/completions would 404 and **drop a working model from the
> allowlist**"*

A sweep of nvidia's 33 listed models found **16 returning 404**. Rust stores the
per-model `endpoint` and probes `/chat/completions` regardless, so those 16 look
broken. They may simply live on another route.

**So the rule for this project: a published field is a hint to verify, not a
fact to record.** Where the port stops at reading, it is wrong in a way no test
would catch, because the value is *present* and merely *unexamined*.

---

## Phase 1 — make the tool stop lying to clients

**Corrected 2026-12-17 after `boris-categorise-provider-prompts` verified the tree.**
Three of the four rows below were written as open defects and are now **implemented**;
the fourth is fixed in the working tree, unverified. The table records what is true
rather than what was true when this file was written.

| # | Defect | State |
| --- | --- | --- |
| 1 | **Image support is never probed.** | **Implemented.** `service.rs — media_probe_body` builds a real 8×8 red PNG from scratch — zlib stored blocks, PNG chunks, CRC32, ADLER32, base64 — and `probe_chat_media` sends it with a per-modality deadline on the model's own route. `classify_media_answer` **reads the answer**, not the status, and yields three states: `Reads`, `Rejected`, `AcceptedButUnread`. The shipped test `the_image_the_probe_sends_is_a_real_eight_by_eight_red_png` pins the bytes. `capabilities.vision` is explicitly a floor the probe still outranks. **Not measured live**: the daemon's deadlock prevents a cycle, and the color-marker reading can only be validated by real answers. |
| 2 | **Audio and video support are never probed.** | **Implemented**, structurally. A real RIFF/WAVE (PCM, mono, 8 kHz, 16 silent samples) and an MP4 container with well-formed box headers and no essence — documented honestly as such, because the probe's question is whether the bytes are accepted. Their verdicts stay unverifiable until an account that takes them exists. |
| 3 | **The per-model endpoint is stored and not used to probe.** | **Narrower than recorded, and now fixed for the media probe.** The daemon honours it — `Prober::route` serves the per-model route to both the liveness and the media probe. What remains unused is the **bridge**. For nvidia's 16-of-33 404s specifically: nvidia publishes only four fields, so `catalog.endpoints` is empty and every route is `/chat/completions`; what saves a model is the **typed dispatch** (`classify_model` → embeddings / rerank / genai-host, chat as fallback). A chat-classified model that 404s everywhere is genuinely not routed with that key. |
| 4 | **The refusal message names the wrong reason.** | **Fixed in the working tree, unverified.** `Descriptor::resolve` now branches on which of the two `enabled` conditions failed — a `NONE` verdict names the verdict and cites rule 40, while a genuinely missing path names **which columns** are empty. |

**What Phase 1 originally missed, and matters more than any row above:** the probe's
per-modality deadline was **dead code**. `Prober::media_timeout` was written by
`set_media_timeout` and read nowhere; `media_probe_timeout` had no default at all, so it
was zero. `PROMPTS-BACKLOG-FINAL.md:254` recorded this and nobody fixed it. Go's
`mediaProbeContext` is dead code there too. The default is now five minutes and the
deadline is read inside `probe_chat_media`.

### Phase 1's real remaining work — the context window

`boris` verified it is **`nowhere`**: no probe, no binary search, no `details.limit`
reader, no `Validation:` parser, and no field to hold the second limit the operator's own
measurement found.

Two facts are established and neither is encoded:

- `max_tokens` of 99,999,999 returns `Validation: Max tokens must not exceed 1048576` — the **output** ceiling
- a binary search on prompt size found the **input** ceiling at ~8.38M chars accepted / 8.39M rejected, about 2M tokens

`probeshape.rs — window_from_entry` reads a published field and nothing else. All ten
servable nvidia models report `1048576` identically, which suggests a **gateway ceiling**
rather than per-model windows — so encoding it as a model's context window would repeat
the defect this phase exists to end.

### The status table is 29% done, not nearly done

117 rows over **29 of 100 families**. `boris` read the gap out of each family's own
`status-codes.md` and found it **undercounted: 71 families have documented hard blocks
and no row**. NVIDIA carries **zero rows** despite three shapes the operator has
personally measured.

`set_family_rules` — the seam that would make the rows operator-overridable — **has no
caller**, and `provider_status` does not exist (`EXPECTED_TOOLS` is 8, not 9).

---

## Phase 2 — the config integration, all 40 clients

The operator's requirement, stated plainly: *changing something like crush's
config means going to one place.*

Today that knowledge is scattered across `clients.rs`, `configcmd.rs`, the
`writers/` modules, `recovery/adapters/`, and four markdown corpora — which is why
**five agents independently found the same README/behaviours contradiction** and
why three copies of the same JSONC stripper existed before one was consolidated.

The target is one directory per client, holding everything about it: how to read
its config, how to write it, what it can register, what its failures mean, and
where the evidence lives.

Phase 2 is done when a client's entire integration is findable in one place, and
a change to it touches one place.

**Blocked on the reorganisation**, which is why it is not phase 1.

---

## Phase 3 — status codes and the two vocabularies

`omega-bridge/src/verdict.rs` carries 117 shipped rules and classifies by who
clears the condition — `Time`, `Operator`, `Caller`. That work is real and green
at 219 tests.

What remains is the axis the operator drew:

> *"the statuses are for the providers and the runtime blocks and software
> specific crashes and errors are for the softwares"*

Provider statuses are done. Software runtime failures — a database whose
integrity check fails, a client that will not start, a session that breaks — are
covered by the 20 recovery adapters but **not reachable end to end**, because
Phase 2 has not put their configuration in one place.

---

## Phase 4 — everything configurable

The operator's requirement: *"everything that is configurable in the software,
any settings at all even the mcp and plugins from the market place must be
configurable from our tool."*

This includes the GUI-held clients — marketplace installs, IDE settings screens,
encrypted stores. For those the tool cannot write, and must therefore **report the
exact dialog to open**, per rule 51: a documented status that no surface can reach
is an unfinished requirement.

Phase 4 is done when every setting a client exposes is either writable by the
tool or reported with its exact route out.

---

## Phase 5 — rigorous testing, and no agent stops until it passes

The standard the operator set: *"i dont want any agent to stop working unless all
these things are verified."*

Two rules that came out of today and belong in the process:

- **A test that composes through shared code catches shared bugs.** `junie`'s test
  was the first to assert a composed path from `home_path`, which is how a defect
  affecting all 57 call sites was found after 22 adapters had already papered over
  it. A test that checks only its own module cannot see that.
- **A guess in a detector is worse than a named gap**, because a wrong route out is
  an action the operator takes on the tool's authority.

---

## What the port already does better than Go

Said plainly, because "the Go project was better" is not the whole truth and the
operator said so:

- **Bridge routing.** The rotation, the bench scopes, the pair-scoped stand-down,
  and the classification by who clears the condition are all newer and finer than
  what Go has.
- **Hard blocks as persisted records.** A blocked account survives a restart; Go's
  benches are in-memory only.
- **The clearer axis.** Time / Operator / Caller has no Go equivalent, and it is
  what stops a spend cap being retried forever.

The port is not behind everywhere. It is behind specifically on **establishing
facts about models** — and that is the phase 1 list above.

---

## Standing rules this file does not restate

`AGENTS.md` carries 58 rules. The three that govern everything above:

- **Rule 38** — capability is probed, never hardcoded. Phase 1 is this rule applied
  to modalities.
- **Rule 39** — providers and models are data, not code. A new fact is a row, not a
  branch.
- **Rule 51** — a documented-but-unreachable status is an unfinished requirement.
  Phases 2 and 4 are this rule.