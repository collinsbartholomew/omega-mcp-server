# CATALOGUE-FROM-PROMPTS — expanding the capability catalogue from the prompt record

**Date:** 2026-12-20 · **Method:** read-only. Full reads of `TOTAL-PROMPTS.MD` (8,115
lines, all 939 prompts), `rust/verify/audit/PROMPTS-BACKLOG-FINAL.md` (1,085 lines),
`NEXT-BIG-THING.TXT`/`.md`, `PROMPTS-2026-12-17.md`, `PROJECT-PATH.md`,
`OMEGA-CATALOGUE.md`, `OMEGA-TAXONOMY.md`, `ARCHITECTURE-COMPONENT-CRATES.md`,
`RECOVERY-REGISTRY-DESIGN.md`, `PLUGIN-MCP-SURFACE.md`. Rule 22 honoured: the prompt
record is untouched; every citation is a line number plus the operator's own words.

## Source corrections

- `PROMPT-BACKLOG-FINAL.md` is at `rust/verify/audit/`, not the repo root.
- `PROMPTS-2026-12-17.md` does **not** carry the component-crate design, an
  "omni-setting" requirement, the live-feedback surface, or a media-generation
  clarification. The term "omni-setting" appears nowhere in the repo (grep-verified).
  The component-crate instruction is quoted only in
  `ARCHITECTURE-COMPONENT-CRATES.md`; the live-feedback quote only in
  `OMEGA-CATALOGUE.md` / `OMEGA-TAXONOMY.md`. Media generation traces to
  `TOTAL-PROMPTS.MD` itself.

## 1. Correction the record forces: capabilities 7 and 8 ARE named

The catalogue's headers say `omega-media-generation` is "**the capability no prompt
names**" and `omega-media-assembly` is "**the second capability no prompt names**", and
its open question says "no rule mentions them". True of `AGENTS.md`'s rules, **false of
the record**:

- `TOTAL-PROMPTS.MD:21` — *"Research NVIDIA NIM API endpoints for media generation…
  FLUX.1-dev, FLUX.1-schnell… Microsoft TRELLIS, Cosmos3 Nano, Stable Video Diffusion…
  Magpie TTS ZeroShot and Nemotron Voicechat audio endpoints."*
- `:258` — *"the most importants aspects are the media handling and the production
  readiness so continue"*
- `:314` — *"feed the media generation model and it has multiple api eys so that if on
  is no longer functioning or limited the next can be used"*
- `:15` — *"Research FFmpeg integration with Go for media production… mix audio tracks…
  assemble video from image sequence + audio"*
- `:194` — *"Timeline assembly: the data model for a timeline (clips, tracks,
  transitions, fades, ducking envelopes), how `assemble_timeline` and `export_video`
  should behave"*
- `:3944-3951` — the seven production tools ordered as real implementations

**Consequence:** open question 1 ("Does media production and assembly ship?") is
half-answered — the operator asked for both by name. The remaining question is only
whether the **Rust port** ships them. The "no prompt names" headers should be corrected
in the catalogue.

## 2. Capabilities the record names that the catalogue does NOT have

Traceability: **[T]** operator words in the record; **[R]** research-level; **[P]** partial.

### N1. `omega-recovery` — the central capability **[T]**
The catalogue scatters recovery across `omega-media` and `omega-client.failure`.
The record names it as the tool's central purpose:

- `RECOVERY-REGISTRY-DESIGN.md:6` — operator verbatim: *"we need one central tool
  mcp/plugin that will handle all our insoftware operations… it should be able to
  recover the agent from any provider/softtware issues unless it is something that a
  user has to do manually like subscription."*
- `TOTAL-PROMPTS.MD:928` — *"can you add it to the tool so that it can detect when ever
  this error occurs in any of the crush session all over the system and fix it
  automatically"*
- `:932` — *"dont make it separate let the autoservice project that we have here also
  handle that one too"*
- `:944` — *"the tool should be able to detect any crush project so that it will be
  able to monitor them for that issue and fix it properly"*
- `:3380` — *"when the tool is shutdown by force it should have a separate config
  recovery servce specifically meant for reverting the configs back to the mcp:false
  path"*
- `PROMPTS-2026-12-17.md:23` — *"when i said software errors and crashes and the rest
  i meant things like the db corruption in crush data for example and other software
  runtime errors too"*

| Category | Subs | State |
| --- | --- | --- |
| `classes` | the 14 failure classes | **1 of 14 built**; `runner.rs` hardcodes ConfigCorrupt |
| `adapters` | 42 declarative client adapters | specced; 20 exist, unreachable end to end |
| `posture` | auto vs report-only; 3 licensed auto classes | specced |
| `surfaces` | CLI `repair`, status file, MCP `recovery` tool | partial |
| `tool-self-recovery` | config-recovery unit reverting to `mcp:false` | built |
| `evidence-invariant` | *"A repair never consumes the only copy of the evidence"* | design law |
| `daemon-sweep` | automatic detection in the daemon pass | **`(none)`** |

### N2. `omega-mcp` — the MCP server as a product surface **[T]**
The catalogue carries MCP only as a category under `omega-config`. The record names the
MCP **server** as its own deliverable:

- `TOTAL-PROMPTS.MD:1874` — *"if a software doesnt support ustom providers then i want
  you to create a production ready mcp server in our tool that is very fast and
  efficient and multithreaded"*
- `:3248` — *"i realised we're still using the providers directly instead of the tools
  mcp by default so fix that too"*; `:3316` — *"the mcp should be the default"*
- `:2905` — *"the user has the option to turn of the mcp server from the config too and
  just use the config population only"*; `:2913` — *"the use can also choos what goes
  through the mcp when its all the way from provider to model level customisation"*
- `:4099` — *"the mcp server startup is to be instant too"*
- `:4381` — *"return the sanitizzzzzzzze functinality"*
- `PLUGIN-MCP-SURFACE.md:4` — *"all the softwares their plugin and mcp system so that
  the tool and fully manage that aspect too… installing an mcp/plugin into a software
  from the market place or a custom setup"*

| Category | Subs | State |
| --- | --- | --- |
| `server` | JSON-RPC framing, stdio + HTTP, thread-per-connection, instant startup, one daemon-hosted instance | built |
| `tools` | memory tools (**Go ships 8, Rust ships 4 + recovery**), the ninth `provider_status`, the limits tool, `recovery`, `list_models`/`chat` seam | partial |
| `sessions` | per-connection session key | **hardcoded `"default"`** |
| `scope` | `mcp_models` ModelScope | built |
| `sanitization` | tool-result cap + control-byte strip; tool-call arguments | built |
| `plugins-and-marketplace` | the 42 clients' plugin/MCP surface | research complete; install reported not performed |

**Recommendation:** promote `omega-mcp` to a capability; leave `omega-config.mcp` as the
enable/toggle category.

### N3. `omega-daemon` — the service itself: cycles, tickers, supervision, locks **[T]**
The catalogue's `omega-delivery` covers the systemd unit; nothing covers the **running
daemon**.

- `:2892` — *"make the tool a full blown system service that will restart when you kill
  it… if it had just waited 5s and retried it would have gone successfully."*
- `:3300` — *"it must run like a normal system service not something that is user tied"*
- `:683` — *"i want the config models repopulation to be more periodic cuz a new model
  just arrived and it hasnt reached my config"*
- `:948` — *"put a checking interval of every 60s then the disovery will also be
  something to run every 60s instead of having a watcher"*
- `:4095` — instant startup, *"dont use sleeps"*
- Audit 568/578: *"service supervision P0 unported"*

| Category | Subs | State |
| --- | --- | --- |
| `cycles` | probe/plan/state, repopulation tickers, limit recheck, media-fix, model-list refresh | built |
| `supervision` | auto-restart of failed services/agents, rerun scheduling | **P0 open** |
| `lock-choreography` | daemon lock, bridge-binds-before-lock, `acquireLockWait` | built |
| `startup-order` | build→stop→install→start, catalog-before-bind, instant startup | built |
| `resource-caps` | memory ceiling, sweep budgets, 60 s intervals | built |

### N4. `omega-project` — per-project configuration **[T]**
The record itself uses the word "capability":
- `:2745` — *"The project-config capability: hidden protected config at the root of any
  project with an agent folder, backup, restore, manual generate"*
- `:2863` — *"projectconfig.go provides the per-project config capability"*
- Audit A13: *"`sync_project_configs` is an empty stub"*

| Category | Subs | State |
| --- | --- | --- |
| `project-config` | hidden protected config at project root; backup; restore; generate | built |
| `project-sync` | daemon-side sync across configured roots | **empty stub** |
| `project-cli` | the `project` command group | built |

### N5. `omega-auth` — credentials and the bridge token **[T, judgment call]**
- `:1344` — *"move all my keys to the env (~/.zshrc) and set them as something like
  NVDIA_AGENT_(NUMBER)"*
- `:3254` — *"one endpoint http://127.0.0.1:8091/v1, one credential (the bridge token)"*
- `:3363` — *"be able to register the envs by running somthing like
  omega-auto-services register([provider(\"name-of-provider\") key(\"apikey\")], ...)"*
- `:2700` — *"env var references not literal keys where the client supports them"*

| Category | Subs | State |
| --- | --- | --- |
| `key-discovery` | `<FAMILY>_AGENT_<N>` env names, gap-tolerant | built |
| `bridge-credential` | token generation, export to shell rc / Windows registry | built unix; **Windows HKCU never done** |
| `credential-placement` | env references vs literal keys per client | built per writer |
| `surface-auth` | header credential sources, `?key=` Gemini only, constant-time compare | built |

**Judgment call:** the record never labels this a capability. If preferred, fold into
`omega-routing` + `omega-provider.account` + `omega-client.config` — but the catalogue
should say so explicitly, because today it names none of the three threads.

### N6. `omega-agents` — persistent agent registration **[P]**
- `:3363` — *"you must create 10 permanent persistent agents that you will use all the
  time"*
- `:3439` — *"agents (feed agent registration / 10 persistent agents)"*
- `:314` — feed keys *"used by different agents at a time"*
- Audit 460/527: `agents.rs` landed

Caveat: most "agents" instruction is workflow (the operator's fleet → rules 29-32),
which the catalogue correctly treats as constraints. What is traceable as a product
surface is the `agents` command, persistent registration, and feed agent-assignment.

### N7. `omega-api` — the product's own REST surface **[R]**
- `:213` — *"The HTTP API: a REST surface mirroring the same service layer (not the MCP
  layer)… an OpenAPI 3.1 spec generated from the same source of truth."*
- `:509` — *"cmd/api currently stub handlers returning canned JSON — propose real REST:
  GET /v1/models, POST /v1/jobs…"*
- `:9` — the project was conceived as *"MCP server + HTTP API + worker"*

Distinct from `omega-routing.surfaces` (the bridge's client-facing wire). `omega-cmd-api`
exists but is *"minimal by design"*.

### N8. `omega-dashboard` — the UI **[R]**
- `:310` — *"whats else is missing from the project apart for ui"*
- `:279` — *"Dashboard design (TypeScript + React): project overview, shot board, asset
  review, model registry admin, job monitor…"*

### N9. `omega-billing` — cost/quota ledger and licensing gate **[R]**
- `:173` — *"a cost/quota ledger (tokens, seconds, images), per-project budgets, and an
  approval gate before spending above a threshold."*
- `:302` — *"a per-model 'commercial use: unknown|allowed|restricted' registry field
  with a production gate that BLOCKS use of unverified models in final export"*
- `:608` — C2PA manifests, pre-release checklist

## 3. Category/sub gaps inside the existing 13

| Capability | Missing sub | Operator words + lines | State |
| --- | --- | --- | --- |
| `omega-routing` | `warmup` | `:3337` — *"some models take very long to respond so always give them warmups… and the warm up must be done efficiently in parallel"* | built |
| `omega-routing` | `limits-surface` | asked 239/255; withdrawn `:4161` — *"remove the limit status from the tool, its really interrupting"* | removed by operator decision |
| `omega-routing` | `same-family-spread` | `:3316` — *"spread requests between all available providers properly (same providers not all togethers -- nvidia1-… not nvida - coarena)"* | built |
| `omega-routing` | `id-resolution` | `:7623` — *"full model registory (nested provider like the nvidia prefix hosting other providers)"*; `:7641` — *"ONLY the FULL ids are used"* | built |
| `omega-config` | `migration` | `:2892` — *"take the current config values from the users machine and then use them to generate the new ones"* | **not in the catalogue** |
| `omega-client` | `env-refresh` | `:3363`, `:3418-3424` | built unix; **Windows HKCU never done** |
| `omega-client` | `first-write-on-fresh-machine` | `:7758` — *"if there are no existing configs… the tool doesnt write one"* | built |
| `omega-client` | `managed-file-split` | `:7933` — *"write the models setup in a different file and then import into the configs"* | built |
| `omega-client` | `behaviour-emulation` | `:3316` — *"every single file that is re;ated to the configuration should be integrated into our tool for testing to be able to emulate the real behaviour"* | 20 of 42 fixtures vendored; **22 never done** |
| `omega-provider` | `messages-and-behaviours` corpora | `:3167` — *"consider all the errorcodes possible, if you can pull the entire catalogue"* | corpora exist (4,206 lines); catalogue names codes not the corpora |
| `omega-memory` | `instructions-surface` | `:1878` — *"for our mcp, it must impelemted too"* | `memory-instructions` **`(none)`** |
| `omega-delivery` | `package` channels | `:3563` — *"the deb/rpm/MSI/Homebrew package channels and release signing"* | .zip + .pkg never done |
| `omega-delivery` | `version-identity` | `:6745-6843` — build.rs stamps version/commit/date | built |
| `omega-feed` | `agent-assignments` | `:314` — *"the thre can be used by different agents at a time"* | built |

## 4. The 109 verdict changes — capability drops flagged

Source: `rust/verify/audit/PROMPTS-BACKLOG-FINAL.md` §B — 71 class misclassifications +
38 state corrections.

**DROPS:**

1. **743 (C → A/OPEN)** — the only formally open prompt, and the largest drop. Re-read as
   an instruction: `TOTAL-PROMPTS.MD:6449` — *"you'll have to do 7 research and
   implementation stages, create the todos and add them all properly but you must
   complete one stage part is completed success fully and then run the tool for
   omegacode and th other projects that are supported."* The seven stages were **never
   recorded anywhere**. Whatever capabilities they named are **lost** unless the
   operator restates them.
2. **927 / 934 / 939 (prompt recovery)** — the record gap dropped a whole instruction
   cluster. `NEXT-BIG-THING.TXT` is **absent** from the 939 recovered prompts, and so
   is the central-tool recovery instruction. Capabilities at risk because they never
   entered the record the catalogue was built from: part 2 (bridge fast + parallel),
   part 3 (*"every feature must be spread across all supported softwares and providers"*
   — feature parity, named nowhere in the catalogue), part 6 (*"identifying every model
   class and tiers"*), part 7 (vendored config tests), parts 9/10 (status-code +
   message + behaviour documentation), plus the central-tool instruction naming
   `omega-recovery`. **A catalogue built from `TOTAL-PROMPTS.MD` alone inherits this
   gap — and this catalogue did.** Also `:8024` — *"sorry but it is 3 seesions not two"*.
3. **865 (D → A/DONE) + the live-session cluster (all B/DEFERRED)** — the operator's
   live asks were reinterpreted as offline-only. `:944` — *"detect any crush project so
   that it will be able to monitor them for that issue and fix it properly"*; `:1016` —
   *"checking the currently running sessions"*; `:7356` — *"the session just stop like
   the agents stop working without any errors"*. The capability survives only as an
   **offline** sweep; the `daemon-sweep` sub is `(none)`. Mitigating: the operator
   later rescinded parts himself (`:1028`, `:1036`), so the reinterpretation is partly
   operator-sanctioned — but rule 47's *detect* clause remains owed.

**Documented override:** 307/308 — `COARENA live:false` overrides *"set them all up
immediately"* (`:2825`). Defensible on maintenance_mode probe evidence; a deviation
from the literal instruction.

**Verified no-drop:** the rest of the 109, including the 47 RUSTPORT prompts (superseded
by `PROMPTS-2026-12-17.md:36-38` — *"i expected that youll produce something better in
rust"*), and the 28 PARTIAL→DONE.

**Pattern risk:** the two reinterpretations that nearly cost capabilities (743,
927/939) were both *"looks like flow control / already done"* calls. The audit's own
guard — *"an UNVERIFIED row is a task with a named reason, not a resting state"* — is
the rule the catalogue should inherit when it marks any sub `(none)`.

## 5. What could not be determined

1. **The seven stages of prompt 743** — never recorded anywhere.
2. **The live-feedback instruction's source prompt** — the quote the catalogue
   attributes to "the operator's fourth concern" appears in **no recovered record**.
3. **The component-crate instruction's source prompt** — quoted only in
   `ARCHITECTURE-COMPONENT-CRATES.md`.
4. **"omni-setting"** — the term appears nowhere in the repository. Nearest
   instructions: `:1352` (*"modify the even rutime values in the entire software"`) and
   `:3039` (*"the tool itself and everything in it must be confiiigurable totally"*).
5. **`PROMPTS-2026-12-17.md`'s contents** — 148 lines, none of the four things the
   task description attributed to it.
6. **Whether dashboard / REST API / cost ledger ship in the Rust port** — undetermined.
7. **41 vs 42 clients** — a moving target; the catalogue should state which count it means.

## 6. Summary count

- **9 capabilities the record names that the catalogue lacks:** `omega-recovery` [T],
  `omega-mcp` [T, promote from config category], `omega-daemon` [T], `omega-project`
  [T], `omega-auth` [T, judgment call], `omega-agents` [P], `omega-api` [R],
  `omega-dashboard` [R], `omega-billing` [R].
- **16 category/sub gaps** inside the existing 13.
- **2 catalogue claims corrected** — capabilities 7 and 8 ARE named by the record.
- **109 verdict changes reviewed; 3 groups flagged**, 1 override, rest no-drop.
- **4 instructions quoted in derived docs but absent from the recovered record** — the
  record's own recovery is the root cause; until it lands, any catalogue built from
  `TOTAL-PROMPTS.MD` alone will keep missing them.
