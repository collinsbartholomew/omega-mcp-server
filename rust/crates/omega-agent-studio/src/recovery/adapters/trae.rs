//! trae.rs — Trae: the closed-source ByteDance IDE whose configuration is the GUI.
//!
//! ## What the corpus establishes about Trae
//!
//! Trae publishes no CLI, no environment variable that relocates its tree, no
//! exit code and no HTTP status mapping (`trae/behaviours.md:118-119,132-133`,
//! `trae/status-codes.md:84-92`). What it does publish is a complete numeric
//! error-code table with verbatim messages
//! (`https://docs.trae.ai/ide/error-codes`, fetched 2026-12-13) and four file
//! surfaces: the project `.trae/mcp.json`, the project
//! `{project}/.trae/agents/{name}.md`, the user `~/.trae-cn/agents/{name}.md`,
//! and a permission-mode `global.json` whose **path is not published**
//! (`trae/behaviours.md:23-24,114-116`).
//!
//! The inventory row is blunt about the consequence: every config path is
//! UNVERIFIED, because "docs.trae.ai is JS-rendered; ByteDance closed-source"
//! (`rust/configs/software.40.md:31`). `software.40.md:94-95` states the rule
//! that follows from it: "No path was guessed to close a gap, because a wrong
//! path writes into a file that is not read." This adapter inherits that: it
//! names the surfaces the docs name, it resolves none of them from a guess,
//! and every condition the docs publish is either detected, reported, or named
//! with the operator's route out.
//!
//! ## The two vocabularies, kept apart
//!
//! **Software vocabulary — runtime blocks, crashes, errors** — is this file's
//! whole content. Every number in `trae/status-codes.md` is *Trae's own*
//! in-app state, not an HTTP status: a rate-limit policy (3004/4007), a queue
//! timeout (4050-4052), a stream interruption (992), a content filter
//! (979/983), a loop guard (4000009/4000012), a local database exception
//! (1000000/2000000). None of them is phrased as an HTTP status and none is
//! phrased as though the operator must buy something.
//!
//! **Provider vocabulary — status codes** — reaches Trae in exactly one place:
//! code 4028, "TRAE has forwarded the original error message from the provider
//! to you" (`trae/status-codes.md:57`). Behind that code the provider's own
//! status decides, from `rust/docs/providers/<FAMILY>/status-codes.md`: a 429
//! carrying an honoured `retry-after` or an overage status is a throttle a wait
//! clears; a spend-cap 429 marked `x-should-retry: false` is a hard block the
//! operator must clear and no wait and no account rotation helps; a 401/403 is
//! the credential; a 404 is a dead endpoint; and a payload rejection — too many
//! images, an oversized image, a prompt past the context window, malformed
//! base64, a parameter the model does not take — is the provider's payload
//! rule. **None of those is a Trae crash, and none of them is reported as one.**
//! Conversely, Trae's own account states (4011/4021 daily caps, the monthly
//! Basic Usage exhaustion, the On-Demand payment failure, the 3-device cap, the
//! region restriction, the plan that gates a model) are the operator's named
//! manual case: they name a destination and they never claim a client fault.
//!
//! ## Named but not detectable, and the absences
//!
//! Six of the fourteen classes are named in this adapter's posture lists and
//! detected by **no** predicate, because every artifact behind them is app-held
//! with no published path: `STATE-LOSS` (the suspended-task cache),
//! `SESSION-DB-CORRUPT` (the client database), `CREDENTIAL-INVALID` and
//! `PROVIDER-ENDPOINT-DEAD` (the Settings > Models store),
//! `PROVIDER-QUOTA-EXHAUSTED` (the account's own counters) and
//! `TRUST-APPROVAL-LOSS` (the first-time MCP authorization and the per-agent
//! selection). Naming them is the honest behaviour: a detector invented for an
//! app-held store would read a path nobody published, which is the wrong path
//! written into a file that is not read.
//!
//! Four classes are **established absences** rather than gaps, because the docs
//! state the absence themselves: `PATH-RELOCATED` and `ENV-CONFIG-INVALID`
//! ("Environment variables: **None documented** for TRAE itself"; the only
//! `START_MCP_TIMEOUT_MS`/`RUN_MCP_TIMEOUT_MS` values live *inside* a server's
//! `env`/`headers` map, not in the process environment —
//! `trae/behaviours.md:38,118`), `STALE-BACKUP` (no backup, quarantine or
//! rotation is documented), `LOCK-HELD` (no lock is documented) and
//! `SCHEMA-DRIFT` (no version marker or migration is documented for
//! `.trae/mcp.json`). A `PARTIAL-WRITE` hazard *is* real on the project file —
//! Trae publishes no atomic-write contract for it — so that class is named with
//! its operator action in [`operator_action`] rather than declared absent.
//!
//! ## What this module needs from shared code
//!
//! Each request is data this module already carries; the change is to let a
//! shared surface read it.
//!
//! 1. A **code-condition arm** in `classify.rs`, keyed by the client's own
//!    recorded code, so the 47 [`CODE_HANDLERS`] rows reach a report:
//!    `fn detect_client_code(artifact: &Artifact, probe: &Probe) -> Option<(FailureClass, Disposition)>`,
//!    reading a per-adapter handler table through a new
//!    `Artifact { code_handlers: &'static [CodeHandler] }` field, or through a
//!    per-client hook `adapters::trae::code_handler`.
//! 2. A **per-client operator action**, so `mcp.rs::operator_action` prints
//!    Trae's destination instead of a generic tail:
//!    `pub fn operator_action(client: &str, class: FailureClass) -> String`
//!    dispatching to `adapters::trae::operator_action(class)`.
//! 3. A **project-root input** to the recovery sweep, so
//!    [`project_mcp_artifact`] can be reached:
//!    `pub fn repair_in_project(adapter: &Adapter, artifact: &Artifact, project_root: &str, …)`.
//! 4. A **member enumeration** for a directory-shaped artifact, so
//!    `~/.trae-cn/agents/*.md` can be reported member by member (the same
//!    request `junie.rs` records for its `models/` directory): a `members` field
//!    or a `read_dir`-backed artifact kind.
//!
//! ## Contradictions and oddities found in the docs
//!
//! Recorded rather than smoothed over, because a later reader will hit them.
//!
//! 1. `README.md` marks every config path UNVERIFIED and the config format
//!    UNVERIFIED, while `behaviours.md:114-116` publishes four file paths and
//!    their formats. The behaviours file is the usable surface; the identity
//!    table is the weakest of the four files.
//! 2. `behaviours.md:22` says "No provider config *file* is needed or
//!    published", which is true of *models* and false of MCP — the same file
//!    then publishes three JSON file surfaces.
//! 3. The only documented user-level path is region-suffixed (`~/.trae-cn`),
//!    and the docs' own "Not established" section says so.
//! 4. `behaviours.md:49` records no retry/backoff policy while every transient
//!    code's remedy is "try again later" — so the tool must not add a retry loop
//!    of its own, and the wait is the operator's.
//! 5. The concurrency story contradicts itself across pages: 600 says "Reduce …
//!    concurrent tasks" while `behaviours.md:62` advertises 200 tool rounds per
//!    task and the actual bound is undocumented.
//! 6. Sandbox and Auto-Run describe opposite isolation stories
//!    (`behaviours.md:98-101`); the Auto-Run warning is the load-bearing text.
//! 7. `behaviours.md:112` documents Deepseek-4 as not supporting multimodal
//!    input, while `7000` is the only image-capability error and "Image Input
//!    Support" is an opt-in — so an image can be routed to a model that cannot
//!    take it.
//! 8. `messages.md:109-116` mixes real error codes with non-error UI copy in
//!    one catalogue; a matcher must not treat the UI strings as failures.
//! 9. `8000001` is the only code whose remedy is "Restart TRAE"
//!    (`messages.md:30`), while every neighbouring row says retry — the one
//!    licensed "restart the client" action in the corpus.
//! 10. `trae/behaviours.md:132-133` records that the codes are Trae's own
//!     numbering with no published HTTP mapping, and that a custom model's
//!     provider error arrives "verbatim under code 4028 rather than being
//!     mapped" — which is why [`CODE_HANDLERS`] holds no HTTP status at all and
//!     why 4028 defers to the provider's own status doc.
//!
//! ## Registration is not this file's job
//!
//! A module no `mod` declaration names is not compiled. The coordinator adds
//! `pub mod trae;` beside the other per-client modules and `trae(home)` to
//! [`super::all`]; until then this file is inert by design.

use crate::paths;
use crate::recovery::adapters::{Adapter, Artifact, Shape};
use crate::recovery::registry::FailureClass;

/// Trae — the client with one project-scoped file surface and three GUI-held
/// ones, so the verb ceiling is *report* for every class except the project
/// `mcp.json`'s parse.
///
/// ## Why nothing self-heals here
///
/// Trae documents no restore, no quarantine, no backup walk and no
/// reset-to-default. The corpus's automatic licences are each licensed by a
/// client's own documented recovery (`RECOVERY-REGISTRY-DESIGN.md` §4): Chatbox
/// walks its `config-backup-*` set newest-first, Claude Code quarantines with a
/// timestamp, qwen-code preserves to `.corrupted`. Trae has none of the three,
/// so `self_heals` is empty and no class is ever repaired without the
/// operator's toggle. A repair that needed a licence this client does not give
/// would be the tool inventing behaviour — rule 33's "a function that exists to
/// be filled in later" in its most expensive form.
///
/// ## Why the project file is the only parse-shaped artifact
///
/// `Settings > Models` is the model store and "No provider config *file* is
/// needed or published: the UI form is the storage"
/// (`trae/behaviours.md:22`). The Custom Model form — API Format, Custom
/// Request URL, Model ID, Display Name, API Key — lives inside the app, and
/// `trae/behaviours.md:121-126` states the gap plainly: closing it "would need
/// TRAE to publish an import/export for model connections … Neither exists in
/// the current documentation." So the model store is named as `GuiHeld`, which
/// is the shape whose verb ceiling is a report with the exact dialog to open.
pub fn trae(home: &str) -> Adapter {
    let cn_root = trae_user_agents_root(home);
    Adapter {
        slug: "trae",
        display: "Trae",
        artifacts: vec![
            Artifact {
                // The one file surface, and it is **project**-scoped: the recovery
                // sweep is home-scoped, so the artifact carries no path until a
                // project root is handed in by a caller that has one
                // (`trae_project_mcp_path`). An empty path is the honest encoding —
                // a relative `mcp.json` would write into the working directory.
                id: "project-mcp",
                path: String::new(),
                shape: Shape::Json,
                gate_installed: true,
                // The registrations ride under Trae's own `mcpServers` map, the
                // same key the writers module renders
                // (`writers/trae.rs:144`, `software.40`-derived entry).
                mcp_entry_key: Some("mcpServers"),
                // No backup set is declared: Trae documents no backup, no
                // quarantine and no rotation, so there is nothing owned to prune
                // and `backups: None` keeps the CONFIG-CORRUPT verb on the design's
                // required negative path — it reports "no valid backup exists"
                // rather than restoring from a neighbour the client never wrote.
                ..Artifact::bare()
            },
            Artifact {
                // The global/marketplace channel is app-held and its internal
                // `mcp.json` format "is not documented"
                // (`trae/behaviours.md:134-135`), which is why the inventory ships
                // no user-global path and `writers/trae.rs:78-87` refuses a
                // user-scope write by name. `GuiHeld` is the shape whose verb
                // ceiling is a report with the exact dialog to open.
                id: "global-mcp",
                path: String::new(),
                shape: Shape::GuiHeld,
                gate_installed: false,
                ..Artifact::bare()
            },
            Artifact {
                // The model store. "Model configuration lives in
                // Settings>Models … the UI form is the storage"
                // (`trae/behaviours.md:22`) and the Custom Model form is the
                // channel for *any* OpenAI-compatible or Anthropic-compatible
                // provider (`:110`). The tool may never write it: the docs state
                // there is no import/export to target (`:121-126`).
                id: "model-store",
                path: String::new(),
                shape: Shape::GuiHeld,
                gate_installed: false,
                // Presence-only evidence: the Custom Model form's API Key is the
                // credential, and an empty one is what condemns it. No detector
                // reads a `GuiHeld` path today, so this is named rather than
                // pretend-detected; a store the tool cannot open is reported with
                // the exact dialog, never blanked to make the client start.
                credential_keys: &["API Key"],
                ..Artifact::bare()
            },
            Artifact {
                // The user-subagent root, the only home-scoped path the docs
                // name. Shape is `IdeProperty` rather than `Json` or `GuiHeld`
                // because the *paths* are published and the *document format* is
                // not: writing one means guessing the host's serialisation, which
                // is exactly the verb ceiling the shape's doc comment names. The
                // artifact reports; it never writes.
                id: "user-subagents",
                path: cn_root,
                shape: Shape::IdeProperty,
                // Only touch it when the client is installed: `client_installed`
                // resolves the path's parent, so an absent `.trae-cn` skips
                // rather than creating a tree no client reads.
                gate_installed: true,
                ..Artifact::bare()
            },
        ],
        // Nothing self-heals: Trae documents no restore, no quarantine, no backup
        // walk and no reset-to-default, so no class carries the automatic licence
        // the design's §4 requires. An empty list is the honest answer, and it is
        // what keeps a sweep from "repairing" by inventing behaviour.
        self_heals: vec![],
        // What stops the client outright: `SOFTWARE-BEHAVIOUR-MATRIX.md:84` classes
        // Trae FATAL(parse) — "A space in the stdio `command`, **or** a
        // custom-model failure", with `.trae/mcp.json` as the artifact. The parse
        // faces (an unparseable project file, an unresolvable or space-bearing
        // command) are the same documented failure at two levels, so both classes
        // are named here.
        fatal: vec![FailureClass::ConfigCorrupt, FailureClass::PluginMcpBroken],
        // What Trae hides, because the client shows a code and the tool cannot
        // see the artifact behind it. Each is named with the reason it is silent
        // rather than merely listed:
        //
        // * `STATE-LOSS` — "A task that has been suspended for an extended period
        //   (for example, more than 24 hours) fails to execute upon resumption due
        //   to cache expiration" (`trae/status-codes.md:67`, codes
        //   4000100/4000101). The session store is app-held with no published
        //   path, so the class is named and never detected by mtime.
        // * `SESSION-DB-CORRUPT` — 1000000/2000000 are "a client database
        //   exception" and 600 is a local-database access timeout under
        //   concurrency (`trae/status-codes.md:27,61-62`). Same reason: no path.
        // * `CREDENTIAL-INVALID` — the API Key lives in the Settings > Models
        //   form, and Trae's own validation is a call it makes at add time: "If
        //   the connection fails, the window will display error messages and logs
        //   returned by the provider" (`trae/behaviours.md:76`). The tool cannot
        //   presence-check an app-held store, and a revoked key surfaces only as
        //   a relayed provider error under 4028.
        // * `PROVIDER-ENDPOINT-DEAD` — the Custom Request URL is GUI-held, so a
        //   dead endpoint "surface[s] as [an] ordinary request failure"
        //   (`SOFTWARE-BEHAVIOUR-MATRIX.md:162` names Trae 4054 as the canonical
        //   false positive for a "repair the config" pass).
        // * `PROVIDER-QUOTA-EXHAUSTED` — 4011/4021 are daily caps, the monthly
        //   Basic Usage exhaustion and the On-Demand payment failure are
        //   documented without a code (`trae/behaviours.md:88-89`), and none is
        //   machine-readable from the host.
        // * `TRUST-APPROVAL-LOSS` — "All external MCP server connections require
        //   your explicit authorization the first time"
        //   (`trae/behaviours.md:100`), and tool availability is per agent
        //   (`:41`), so a correctly-registered server silently does not route for
        //   an agent that never selected it.
        degrades_silently: vec![
            FailureClass::StateLoss,
            FailureClass::SessionDbCorrupt,
            FailureClass::CredentialInvalid,
            FailureClass::ProviderEndpointDead,
            FailureClass::ProviderQuotaExhausted,
            FailureClass::TrustApprovalLoss,
        ],
        unresearched: false,
    }
}

/// A path under an already-resolved root, or nothing when there is no root.
///
/// `crate::paths::join` cleans a joined path and drops empty elements, so
/// `join(&["", ".trae"])` would clean to the *relative* `.trae` and write into
/// the working directory. A target with no root is not a target, so the empty
/// case is answered with an empty string and every caller skips it (rule 54 —
/// no absolute path from any one machine, and no relative one either).
fn path_under(root: &str, relative: &[&str]) -> String {
    if root.is_empty() {
        return String::new();
    }
    let mut parts: Vec<&str> = Vec::with_capacity(relative.len() + 1);
    parts.push(root);
    parts.extend_from_slice(relative);
    paths::join(&parts)
}

/// The user-subagent root, resolved per platform from the caller's home.
///
/// The docs quote it verbatim: "User: `~/.trae-cn/agents/{my_agent}.md`
/// (macOS/Linux) / `%userprofile%/.trae-cn/agents/{my_agent}.md` (Windows)"
/// (`trae/behaviours.md:115`). `%userprofile%` *is* the home the caller
/// resolves, so one `join` serves all three platforms and there is no
/// `cfg(windows)` branch (rule 54). The `-cn` infix is quoted as-is: the docs'
/// own "Not established" section records that "Whether `~/.trae-cn` … has a
/// non-CN counterpart is not stated in the pages fetched"
/// (`trae/behaviours.md:137-138`), so a non-CN root is **not** guessed — a
/// guessed root would write an agent definition where no client reads it.
fn trae_user_agents_root(home: &str) -> String {
    path_under(home, &[".trae-cn", "agents"])
}

/// The project `.trae/mcp.json`, the one writable file surface Trae documents.
///
/// "Create an mcp.json file in the `.trae/` directory under the project root"
/// and "TRAE will automatically load the relevant MCP server configuration
/// from this file" — but only after the operator toggles Settings > MCP →
/// "Enable Project MCP" (`trae/behaviours.md:23`). The root is the *project*
/// root, which the caller supplies; the recovery sweep is home-scoped, so the
/// adapter's own artifact carries no path until a project root is handed in.
pub fn trae_project_mcp_path(root: &str) -> String {
    path_under(root, &[".trae", "mcp.json"])
}

/// The model form. The destination for every custom-model, key, model-ID and
/// request-URL remedy, because "the UI form is the storage".
pub const DESTINATION_MODELS: &str = "Settings > Models";

/// The MCP panel. The destination for the global/marketplace channel, the
/// project-MCP enablement toggle and the per-agent tool selection.
pub const DESTINATION_MCP: &str = "Settings > MCP";

/// The diagnostics channel Trae documents for a failing server: "Output panel
/// (⌘⇧U / Ctrl+Shift+U), channel 'MCP Server Host'; or the server list's gear
/// icon → Logs" (`trae/behaviours.md:42`).
pub const DESTINATION_MCP_LOGS: &str =
    "the Output panel (⌘⇧U / Ctrl+Shift+U), channel \"MCP Server Host\", or the server list's gear icon → Logs";

/// The plan and billing surface: the daily/monthly quota reset, the plan that
/// gates a model, and the On-Demand Usage toggle.
pub const DESTINATION_BILLING: &str =
    "TRAE's plan and billing page (docs.trae.ai/ide/new-plans-and-billing) and the On-Demand Usage page (docs.trae.ai/ide/on-demand-usage)";

/// The device cap page, which signs an account out of another client.
pub const DESTINATION_DEVICE_LIMIT: &str = "the \"Device limit reached\" page → Sign out";

/// The region page. Region is IP-decided and "Nothing to fix client-side".
pub const DESTINATION_REGIONS: &str =
    "TRAE's \"Supported countries and regions\" page (docs.trae.ai/ide/supported-countries-and-regions)";

/// The one address the docs give for a blocked account: 4015's own text.
pub const DESTINATION_SUPPORT: &str = "feedback@mail.trae.ai";

/// What a documented condition needs from the world, which is the whole
/// distinction the two vocabularies exist to protect.
///
/// A `Wait` is cleared by time and is **never** reported as a rejection or an
/// account problem — 3004 and 4007 are the sharp case: "The request triggered a
/// rate limiting policy. You can try again during off-peak hours."
/// (`trae/behaviours.md:87`). An `Account` needs the operator to change
/// something outside the tool and names the destination. An `Environment` is
/// the host's network, proxy, disk, device or IP. A `Runtime` is the client's
/// own machinery. A `Guard` is a control the client applies on purpose — a loop
/// detector, a truncation, a content filter — and must not be "repaired".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    /// Time clears it. The documented remedy is to try again, or to try again
    /// off-peak. Benching an account for it is the mistake the class exists to
    /// prevent.
    Wait,
    /// The operator's own account, plan, quota, spend, device or region state.
    Account,
    /// The host: network allowlist, proxy, disk space, a sleeping device, or an
    /// IP-decided region.
    Environment,
    /// Trae's own runtime: the stream, the model, the MCP transport, the
    /// app-held stores.
    Runtime,
    /// A limit Trae applies deliberately — a loop guard, an output truncation, a
    /// content filter, a thinking-round cap, a context overflow.
    Guard,
}

/// One condition Trae documents that the tool cannot clear on its own, with the
/// exact action and the exact destination the operator must go to.
///
/// This is rule 51 in data form: "a status that is documented but not reachable
/// from that surface is an unfinished requirement", so every entry carries a
/// `destination` a report can print. `class` is `None` where the registry's
/// fourteen classes do not describe the condition — naming it honestly beats
/// forcing it into the nearest class, and the entry still reaches a report.
#[derive(Clone, Copy, Debug)]
pub struct HardBlock {
    /// The stable id a test and a report both name.
    pub id: &'static str,
    /// The registry class, when one describes this.
    pub class: Option<FailureClass>,
    /// What the operator must do, in the docs' own terms.
    pub action: &'static str,
    /// Where they must go, named as the docs name it.
    pub destination: &'static str,
    /// The doc line that licenses the verdict.
    pub evidence: &'static str,
}

/// Every documented hard block this client has, each with its route out.
///
/// The MCP surface first, because it is the part of Trae the tool can read:
/// the project file is JSON on disk, so a registration that will not parse or
/// will not resolve is *detectable*, and the global channel beside it is the
/// GUI-held one where the tool's contribution is the exact entry to paste.
pub const HARD_BLOCKS: &[HardBlock] = &[
    HardBlock {
        id: "project-mcp-not-loaded",
        class: Some(FailureClass::PluginMcpBroken),
        action: "Toggle Settings > MCP → \"Enable Project MCP\": Trae loads \
                 `.trae/mcp.json` only after it, so a correct file beside an \
                 untoggled setting routes nothing.",
        destination: DESTINATION_MCP,
        evidence: "trae/behaviours.md:23",
    },
    HardBlock {
        id: "global-mcp-store",
        class: Some(FailureClass::PluginMcpBroken),
        action: "Paste the JSON into Trae's own mcp.json through the panel \
                 (\"Create from Market\", \"Create Manually\", or \"Raw Config \
                 (JSON)\"). The tool does not guess a global path or a format: \
                 the internal name/format is not documented, and a user-scope \
                 write already refuses by name (`writers/trae.rs:78-87`).",
        destination: DESTINATION_MCP,
        evidence: "trae/behaviours.md:24,134-135",
    },
    HardBlock {
        id: "stdio-command-with-space",
        class: Some(FailureClass::PluginMcpBroken),
        action: "Use a path with no spaces: the command \"must be located in the \
                 system PATH or use the full path\" and \"must not contain \
                 spaces, otherwise parsing errors will occur\". Move the binary \
                 or wrap the path in `args`.",
        destination: "the `command` field of the registration — the project `.trae/mcp.json`, or Settings > MCP for the global channel",
        evidence: "trae/behaviours.md:36",
    },
    HardBlock {
        id: "stdio-command-unresolvable",
        class: Some(FailureClass::PluginMcpBroken),
        action: "Install the binary or give its full path. For a marketplace \
                 server marked \"Local\", \"NPX or UVX needs to be installed \
                 locally\" first.",
        destination: "the host's PATH and toolchain; then the `command` field of the registration",
        evidence: "trae/behaviours.md:36,40",
    },
    HardBlock {
        id: "remote-url-not-http",
        class: Some(FailureClass::PluginMcpBroken),
        action: "Use a valid HTTP or HTTPS URL: `url` is required and must be a \
                 valid URL, with `headers` carrying any `Authorization: Bearer …`.",
        destination: "the `url`/`headers` fields of the registration",
        evidence: "trae/behaviours.md:37",
    },
    HardBlock {
        id: "unsupported-variable-reference",
        class: Some(FailureClass::PluginMcpBroken),
        action: "Replace the reference: \"Currently, only ${workspaceFolder} is \
                 supported\", and it is replaced with the project root at server \
                 start. Any other `${…}` is passed through literally, so the \
                 command resolves to something absent.",
        destination: "the `command`, `args` and `env` fields of the registration",
        evidence: "trae/behaviours.md:39",
    },
    HardBlock {
        id: "tool-schema-model-mismatch",
        class: Some(FailureClass::PluginMcpBroken),
        action: "Switch models or fix the MCP server: \"The argument schema for \
                 mcp tool is incompatible with current model.\" (code 4027).",
        destination: "the model picker for the model side, or the server's registration for the schema side",
        evidence: "trae/status-codes.md:56",
    },
    HardBlock {
        id: "local-cloud-runtime-split",
        class: None,
        action: "Register the server in the runtime that matches the task kind: \
                 \"Local: Local MCP server can only be used in local and \
                 worktree tasks. Cloud: Cloud MCP server can only be used in \
                 cloud tasks.\" One server entry cannot serve both.",
        destination: "the MCP server's runtime setting in the Agent window's Settings > MCP panel",
        evidence: "trae/behaviours.md:35",
    },
    HardBlock {
        id: "first-time-mcp-authorization",
        class: Some(FailureClass::TrustApprovalLoss),
        action: "Approve the server once when Trae prompts: \"All external MCP \
                 server connections require your explicit authorization the \
                 first time.\" The tool never re-grants an approval — a re-prompt \
                 is the client being correct, and an auto-grant would be a silent \
                 policy change.",
        destination: "Trae's in-app authorization prompt for that MCP server, reached from the Settings > MCP server list",
        evidence: "trae/behaviours.md:100",
    },
    HardBlock {
        id: "per-agent-mcp-selection",
        class: Some(FailureClass::TrustApprovalLoss),
        action: "Enable the server, and the tools within it, for the agent that \
                 must use it: the built-in \"Agent\" has them \"automatically \
                 added\" and is enabled or disabled \"on its edit page\", while a \
                 custom agent needs them selected \"In the Tools - MCP section of \
                 the Create Agent panel\". A globally configured server is \
                 invisible to an agent that never selected it.",
        destination: "the agent's edit page, or the Create Agent panel → Tools - MCP",
        evidence: "trae/behaviours.md:41",
    },
    HardBlock {
        id: "custom-model-store",
        class: Some(FailureClass::CredentialInvalid),
        action: "Add or repair the model in the form: Settings > Models → Add \
                 Model → Custom Model (API Format, Custom Request URL, Model ID, \
                 Display Name, API Key), or a Preset model provider with its API \
                 Key. Trae validates the key by calling the provider's API — \
                 \"If the connection fails, the window will display error \
                 messages and logs returned by the provider\" — and the model is \
                 not added. The tool never writes this store: the docs state \
                 there is no import/export to target, so there is no entry to \
                 paste either.",
        destination: DESTINATION_MODELS,
        evidence: "trae/behaviours.md:22,76,110,121-126",
    },
    HardBlock {
        id: "custom-request-url",
        class: Some(FailureClass::ProviderEndpointDead),
        action: "Verify and repoint the Custom Request URL, then re-check the \
                 Model ID and the API Key. A full URL or a base URL are both \
                 accepted — \"TRAE appends the request path based on the selected \
                 API format\" — so a base URL pasted as a full URL (or the \
                 reverse) is the commonest cause. The tool never rewrites a \
                 correct config because the endpoint behind it died: code 4054 \
                 is the canonical false positive for a \"repair the config\" \
                 pass, and a dead endpoint is reported, not repointed.",
        destination: DESTINATION_MODELS,
        evidence: "trae/behaviours.md:78,110; RECOVERY-REMAINING-CLASSES.md §5",
    },
    HardBlock {
        id: "client-database-exception",
        class: Some(FailureClass::SessionDbCorrupt),
        action: "Retry later and reduce concurrency; if the exception persists, \
                 contact Trae support. Codes 1000000 and 2000000 are \"a client \
                 database exception\" and 600 is a local-database access timeout \
                 under concurrent tasks. The store is app-held with no published \
                 path, so the tool neither opens it nor rebuilds it — never \
                 rebuild a database from rows, and never delete one to make the \
                 client start.",
        destination: "Trae's client data directory (path not published); support contact for a persistent exception",
        evidence: "trae/status-codes.md:27,61-62",
    },
    HardBlock {
        id: "suspended-task-cache-expiry",
        class: Some(FailureClass::StateLoss),
        action: "Start a new task: \"A task that has been suspended for an \
                 extended period (for example, more than 24 hours) fails to \
                 execute upon resumption due to cache expiration\" (codes \
                 4000100/4000101). The tool never restores or rewrites a session \
                 store it cannot see, and never triggers a revert to recover one.",
        destination: "the new-task control in the Agent window",
        evidence: "trae/status-codes.md:67; trae/behaviours.md:69",
    },
    HardBlock {
        id: "monthly-quota-exhausted",
        class: Some(FailureClass::ProviderQuotaExhausted),
        action: "\"After your monthly Basic Usage is exhausted, you will no \
                 longer be able to use AI chat.\" Enable On-Demand Usage, or wait \
                 for the monthly reset.",
        destination: DESTINATION_BILLING,
        evidence: "trae/behaviours.md:89; trae/status-codes.md:77",
    },
    HardBlock {
        id: "on-demand-payment-failure",
        class: Some(FailureClass::ProviderQuotaExhausted),
        action: "Fix the payment method. Each accumulated $3 triggers a payment, \
                 settlement happens when On-Demand is toggled off and at \
                 membership end, and \"If payment fails, you will not be able to \
                 continue using TRAE's AI services. The system backend \
                 automatically retries payment every 3 minutes.\" Only Lite, Pro, \
                 Pro+ and Ultra plans can use On-Demand at all.",
        destination: DESTINATION_BILLING,
        evidence: "trae/behaviours.md:89; trae/status-codes.md:77",
    },
    HardBlock {
        id: "device-limit-reached",
        class: None,
        action: "Sign out of the account on one or more other devices: \"A TRAE \
                 account can be signed in on up to 3 devices at the same \
                 time.\" The count is across TRAE, TraeWork Desktop and TRAE \
                 Mobile — TraeWork Web does not count — and signing out a device \
                 signed into several clients signs all of them out.",
        destination: DESTINATION_DEVICE_LIMIT,
        evidence: "trae/status-codes.md:75; trae/behaviours.md:92",
    },
    HardBlock {
        id: "region-restricted",
        class: None,
        action: "Nothing to fix client-side: the region is decided by the IP \
                 address (code 4013, \"AI service is not available in the current \
                 region now.\").",
        destination: DESTINATION_REGIONS,
        evidence: "trae/status-codes.md:51,76",
    },
    HardBlock {
        id: "account-risk-blocked",
        class: None,
        action: "For 4010, log in again and secure the account — Trae logged you \
                 out because it flagged a risk. For 4015, the request was blocked \
                 for an account/IP risk and the docs' only remedy is to contact \
                 Trae by email. Neither is a client fault, and neither is cleared \
                 by waiting.",
        destination: DESTINATION_SUPPORT,
        evidence: "trae/status-codes.md:49,52",
    },
    HardBlock {
        id: "model-not-available-on-plan",
        class: None,
        action: "Choose a model the plan allows, or raise the plan: \"Some models \
                 are available only after you upgrade to the new plan\", and the \
                 $0/month plan's model selection is \"Auto mode only\".",
        destination: DESTINATION_BILLING,
        evidence: "trae/behaviours.md:90; trae/status-codes.md:78",
    },
    HardBlock {
        id: "custom-model-disabled",
        class: None,
        action: "Enable it: \"after disabling, the model will remain on the model \
                 management panel but will not appear in the model list of the \
                 chat input box.\" A model that is configured but disabled is \
                 invisible to selection.",
        destination: DESTINATION_MODELS,
        evidence: "trae/behaviours.md:80",
    },
    HardBlock {
        id: "auto-mode-excludes-custom-models",
        class: None,
        action: "Disable Auto mode to use custom models: \"After enabling the \
                 Auto mode, the system will not use the custom models added by \
                 you.\" In Auto mode the system picks a built-in model by \
                 \"response speed, performance, and resource usage\".",
        destination: "the Auto mode switch in the model picker",
        evidence: "trae/behaviours.md:91; trae/messages.md:101",
    },
    HardBlock {
        id: "privacy-mode-requires-login",
        class: None,
        action: "Stay logged in: \"Privacy mode is only effective when your TRAE \
                 account is logged in. Once logged out, Privacy mode is no longer \
                 active.\" An account state changes data handling mid-session.",
        destination: "Trae's account sign-in",
        evidence: "trae/behaviours.md:28; trae/status-codes.md:80",
    },
    HardBlock {
        id: "network-allowlist",
        class: None,
        action: "Have the network administrator allowlist the `{domain}` the \
                 message names: \"Request blocked by current network. Please \
                 check your network proxy or contact your network administrator \
                 to whitelist the following domain: {domain}\" (code 700). The \
                 domain is interpolated in the message, so the report quotes it \
                 rather than naming a fixed host.",
        destination: "the operator's network proxy or firewall allowlist — the domain is in Trae's own message",
        evidence: "trae/status-codes.md:28",
    },
    HardBlock {
        id: "proxy-misconfigured",
        class: None,
        action: "Fix the system or IDE proxy settings and retry: \"Service \
                 request failed, please check the system network proxy settings \
                 and try again.\" (code 980).",
        destination: "the OS/IDE proxy settings",
        evidence: "trae/status-codes.md:32",
    },
    HardBlock {
        id: "enterprise-gateway",
        class: None,
        action: "Switch network (a hotspot), disable the VPN, or have Trae's \
                 services allowlisted: \"Request service failed, please check \
                 your network configuration and try again.\" (code 997 — an \
                 enterprise gateway/proxy/VPN/certificate failure).",
        destination: "the operator's network administrator and the VPN/proxy configuration",
        evidence: "trae/status-codes.md:41",
    },
    HardBlock {
        id: "disk-full",
        class: None,
        action: "Free disk space on the device and retry: \"Insufficient disk \
                 space. Please free up disk space and try again.\" (code 800).",
        destination: "the device's own disk — no client surface exists to change",
        evidence: "trae/status-codes.md:29",
    },
    HardBlock {
        id: "device-slept",
        class: None,
        action: "Keep the device awake during long tasks: \"Request timed out, \
                 possibly due to device screen shutdown causing process or \
                 network interruption\" (code 976). A host that sleeps mid-run \
                 also leaves the task to age into the 24-hour cache expiry above.",
        destination: "the device's power/sleep settings",
        evidence: "trae/status-codes.md:30; trae/behaviours.md:51",
    },
    HardBlock {
        id: "sandbox-default-deny",
        class: None,
        action: "Declare the path writable or change the permission mode. \"Read \
                 and write permissions inherit the current user's permissions; \
                 when read-write and read-only permissions conflict, read-only \
                 permissions take precedence\", root \"/\" is read-only by default \
                 and \"all directories not explicitly declared as writable are \
                 read-only\". The read-write allowlist excludes `.trae`, \
                 `.vscode` and `.git` inside the project.",
        destination: "the permission-mode configuration — \"Custom configurations are managed through the `global.json` file\" — whose own path is **not published**, plus the sandbox's writable-directory allowlist (Settings > permission mode)",
        evidence: "trae/behaviours.md:26,101,103,116",
    },
    HardBlock {
        id: "untrusted-project",
        class: None,
        action: "Trust the folder: \"Ensure all project files in the workspace \
                 are from trusted sources to avoid security risks from malicious \
                 configuration files\" — the project `.trae/mcp.json` and the \
                 project agents are executable policy, not inert data. This is \
                 the same gate `writers/trae.rs` keeps `Required` before it \
                 writes a project file.",
        destination: "the workspace trust prompt in Trae",
        evidence: "trae/behaviours.md:27",
    },
    HardBlock {
        id: "subagent-shadowing",
        class: None,
        action: "Rename one of them: \"A project subagent overrides a user \
                 subagent with the same name\", and \"For multiple subagents with \
                 the same name of the same type… only the first loaded subagent \
                 takes effect. Later ones are ignored.\" A shadowed subagent \
                 silently disappears, which no registry class describes today.",
        destination: "`{project}/.trae/agents/{name}.md` (project, wins) and `~/.trae-cn/agents/{name}.md` (user)",
        evidence: "trae/behaviours.md:25,115",
    },
    HardBlock {
        id: "compaction-once-per-chat",
        class: None,
        action: "Use the manual Compact button after the single automatic \
                 compaction: \"when the context used exceeds the allowed context \
                 window, the system will automatically trigger context compaction \
                 once\". Compaction is available only to the built-in \"Agent\" \
                 and agents with Max mode enabled — every other agent gets none.",
        destination: "the Compact button in the chat; Max mode for a non-Agent agent",
        evidence: "trae/behaviours.md:66-67",
    },
    HardBlock {
        id: "max-mode-caps",
        class: None,
        action: "Plan for the caps rather than fighting them: \"a single task \
                 supports up to 200 rounds of tool invocation\", \"Up to 750 \
                 lines can be read at a time\", and the context window expands \
                 \"to a maximum of 1M\" in Max mode. The same numbers are \
                 per-model overrides for a custom model's Tool Call Rounds and \
                 Context Window settings.",
        destination: "the Max mode switch; Settings > Models → Tool Call Rounds / Context Window (Token)",
        evidence: "trae/behaviours.md:62-64",
    },
    HardBlock {
        id: "model-series-rewrites",
        class: None,
        action: "Leave the series' values alone: hyperparameters and context \
                 limits are silently rewritten per Model Series — GPT-5 fixes \
                 Temperature at 1, TopP at 0 and TopK at 50; Gemini-3 sets 0.1 / \
                 0.9 / 50; Deepseek-4 enables thinking by default and \"does not \
                 support multimodal Input (such as images)\". Sampling is coerced \
                 into Temperature [0, 2], Top P [0, 1], Top K [1, 100].",
        destination: DESTINATION_MODELS,
        evidence: "trae/behaviours.md:112-113",
    },
    HardBlock {
        id: "auto-run-bypasses-checks",
        class: None,
        action: "Keep Auto-Run off unless the workspace is trusted: \"When using \
                 the agent, commands are always auto-run outside the sandbox\" \
                 when command mode is Auto-Run, and \"This mode bypasses all \
                 security checks.\" Deletions still land in the OS recycle bin.",
        destination: "Settings > Conversation → Auto-Run",
        evidence: "trae/behaviours.md:98-99,104",
    },
    HardBlock {
        id: "max-mode-cost",
        class: None,
        action: "Leave Max mode off for everyday work: \"Enabling Max mode will \
                 significantly increase costs, as it requires processing a much \
                 larger number of context tokens.\"",
        destination: "the Max mode switch",
        evidence: "trae/behaviours.md:62; trae/messages.md:107",
    },
];

/// One hard block by its id, or `None` when the id names nothing.
pub fn hard_block(id: &str) -> Option<&'static HardBlock> {
    HARD_BLOCKS.iter().find(|block| block.id == id)
}

/// Every hard block that maps to a registry class, so a report for a finding in
/// that class can print the client's own route out instead of a generic tail.
///
/// The per-client destination is the whole point: `mcp.rs`'s `operator_action`
/// is class-shaped and generic today, and `RECOVERY-REMAINING-CLASSES.md` §1's
/// three arms name exactly this gap ("each below names the per-client
/// destination the docs give, to replace the generic tail"). This function is
/// the data the coordinator wires in; it is complete whether or not the wiring
/// has landed.
pub fn hard_blocks_for_class(class: FailureClass) -> Vec<&'static HardBlock> {
    HARD_BLOCKS
        .iter()
        .filter(|block| block.class == Some(class))
        .collect()
}

/// One published Trae error code, with what it needs from the world.
///
/// The docs publish a complete table with verbatim messages
/// (`trae/status-codes.md:26-69`), so the tool can answer a code rather than
/// guess at one. `message` is quoted from the table — a report should be the
/// client's own words and not the tool's paraphrase. `code` is the *client's*
/// own numbering: there is no exit code (no CLI) and no HTTP status
/// (`trae/status-codes.md:84-92`), so an `i64` carries the one negative value
/// the table holds (`-1`).
#[derive(Clone, Copy, Debug)]
pub struct CodeHandler {
    pub code: i64,
    pub message: &'static str,
    pub disposition: Disposition,
    pub class: Option<FailureClass>,
    pub action: &'static str,
    pub destination: &'static str,
    pub evidence: &'static str,
}

/// Every code Trae publishes, with its disposition, its action and its
/// destination — or its explicit "a wait clears this".
///
/// The first block is the one the two-vocabulary rule exists for. Codes 3004
/// and 4007 both state plainly that "The request triggered a rate limiting
/// policy" with the remedy "You can try again during off-peak hours"
/// (`trae/behaviours.md:87`). That is a **limit**, not a rejection: it is never
/// reported as an account condition, never benched, and never rotated away
/// from, because a wait clears it.
pub const CODE_HANDLERS: &[CodeHandler] = &[
    CodeHandler {
        code: -1,
        message: "Server error, please try again later.",
        disposition: Disposition::Wait,
        class: None,
        action: "Retry. If it repeats, check DNS and network reachability of \
                 Trae's domains — the docs name this Trae's own service being \
                 unstable, not the operator's account.",
        destination: "none — a retry clears it",
        evidence: "trae/status-codes.md:26",
    },
    CodeHandler {
        code: 600,
        message: "Data access error, please try again later.",
        // Contention, not corruption: a local-database access *timeout* under
        // concurrent tasks. `LOCK-HELD` is the class for a lock whose holder is
        // dead, and a live holder is healthy, so this stays a wait with the
        // client's own remedy.
        disposition: Disposition::Wait,
        class: None,
        action: "Reduce the number of application windows and concurrent tasks, \
                 then retry. The concurrency bound itself is undocumented \
                 (\"bounded in practice by an undocumented limit\").",
        destination: "none — reducing concurrency clears it",
        evidence: "trae/status-codes.md:27; trae/behaviours.md:61",
    },
    CodeHandler {
        code: 992,
        message: "Model response failed, please try again later.",
        disposition: Disposition::Wait,
        class: None,
        action: "Retry after a short wait: an interruption or data-format error \
                 in the returned stream.",
        destination: "none — a retry clears it",
        evidence: "trae/status-codes.md:38; trae/behaviours.md:54",
    },
    CodeHandler {
        code: 991,
        message: "Model has heavy traffic. Please try again later.",
        disposition: Disposition::Wait,
        class: None,
        action: "Switch model or retry: the docs describe the model returning a \
                 null response.",
        destination: "the model picker, if switching is preferred over waiting",
        evidence: "trae/status-codes.md:37",
    },
    CodeHandler {
        code: 993,
        message: "Model response timeout, please try again later.",
        disposition: Disposition::Wait,
        class: None,
        action: "Check the local network first, then switch models if the model \
                 is overloaded.",
        destination: "the operator's own network settings",
        evidence: "trae/status-codes.md:39",
    },
    CodeHandler {
        code: 995,
        message: "Request service timeout, please check your network configuration and try again.",
        disposition: Disposition::Wait,
        class: None,
        action: "The same triage as 993: check the local network first, then \
                 switch models if the model is overloaded — the network request \
                 timed out.",
        destination: "the operator's own network settings",
        evidence: "trae/status-codes.md:40",
    },
    CodeHandler {
        code: 2001,
        message: "Request failed. Please try again later.",
        disposition: Disposition::Wait,
        class: None,
        action: "Retry later: Trae's backend was temporarily unstable.",
        destination: "none — a retry clears it",
        evidence: "trae/status-codes.md:44",
    },
    CodeHandler {
        code: 3003,
        message: "Model Request failed, please try again later.",
        disposition: Disposition::Wait,
        class: None,
        action: "Retry later: the model services were unstable.",
        destination: "none — a retry clears it",
        evidence: "trae/status-codes.md:45",
    },
    CodeHandler {
        code: 3004,
        message: "The model is experiencing high traffic, please try again later",
        // The sharpest two-vocabulary case in the whole table: a **rate
        // limiting policy**, whose remedy is off-peak retry. Never an account
        // condition, never a rejection, never benched.
        disposition: Disposition::Wait,
        class: None,
        action: "Retry during off-peak hours. \"The request triggered a rate \
                 limiting policy.\" No wait-free remedy exists, and no account \
                 change would help.",
        destination: "none — off-peak retry is the documented remedy",
        evidence: "trae/status-codes.md:46; trae/behaviours.md:87",
    },
    CodeHandler {
        code: 4001,
        message: "Request failed. Please try again later.",
        disposition: Disposition::Wait,
        class: None,
        action: "Retry later; contact Trae if it persists. A Trae server error, \
                 not the operator's account.",
        destination: DESTINATION_SUPPORT,
        evidence: "trae/status-codes.md:47",
    },
    CodeHandler {
        code: 4007,
        message: "Request throttled. Please try again later.",
        // The twin of 3004: the same rate-limiting policy, the same remedy.
        disposition: Disposition::Wait,
        class: None,
        action: "Retry during off-peak hours. \"The request triggered a rate \
                 limiting policy.\" This is a limit, not a rejection: it is never \
                 reported as an account condition, and no wait-free remedy \
                 exists.",
        destination: "none — off-peak retry is the documented remedy",
        evidence: "trae/status-codes.md:48; trae/behaviours.md:87",
    },
    CodeHandler {
        code: 4050,
        message: "The request has timed out. Please try again later.",
        disposition: Disposition::Wait,
        class: None,
        action: "Retry off-peak: model resources were tight and the request \
                 queue timed out.",
        destination: "none — off-peak retry is the documented remedy",
        evidence: "trae/status-codes.md:58",
    },
    CodeHandler {
        code: 4051,
        message: "The request has timed out. Please try again later.",
        disposition: Disposition::Wait,
        class: None,
        action: "The same queue-timeout condition; retry off-peak.",
        destination: "none — off-peak retry is the documented remedy",
        evidence: "trae/status-codes.md:58",
    },
    CodeHandler {
        code: 4052,
        message: "The request has timed out. Please try again later.",
        disposition: Disposition::Wait,
        class: None,
        action: "The same queue-timeout condition; retry off-peak.",
        destination: "none — off-peak retry is the documented remedy",
        evidence: "trae/status-codes.md:58",
    },
    CodeHandler {
        code: 4000003,
        message: "An error occurred during model processing. Please try again or switch the model.",
        disposition: Disposition::Wait,
        class: None,
        action: "Retry or switch the model: the model returned invalid JSON.",
        destination: "the model picker",
        evidence: "trae/status-codes.md:64",
    },
    CodeHandler {
        code: 4023,
        message: "Model list has been updated. Please confirm and try again.",
        disposition: Disposition::Wait,
        class: None,
        action: "Re-issue the request: the backend updated the model list. This \
                 is an information state, not a failure.",
        destination: "none — a re-issued request clears it",
        evidence: "trae/status-codes.md:55,79",
    },
    CodeHandler {
        code: 8000001,
        message: "Unknown system error, please try again later.",
        disposition: Disposition::Wait,
        class: None,
        // The one code whose documented remedy is a client restart rather than a
        // retry. Named as such because it is the only licensed "restart the
        // client" action in Trae's table.
        action: "Restart Trae, then contact support if it persists: an internal \
                 exception.",
        destination: "the Trae application itself",
        evidence: "trae/status-codes.md:68; trae/messages.md:30",
    },
    // ---- the account's own state: the operator's named manual case. Each names
    // a destination and none is ever phrased as a client crash.
    CodeHandler {
        code: 1001,
        message: "Authentication error, please log in again and try again.",
        disposition: Disposition::Account,
        class: Some(FailureClass::CredentialInvalid),
        action: "Log out and log in again: the credentials expired.",
        destination: "Trae's account sign-in",
        evidence: "trae/status-codes.md:42",
    },
    CodeHandler {
        code: 1002,
        message: "Authorization failed, please log in again and try again.",
        disposition: Disposition::Account,
        class: Some(FailureClass::CredentialInvalid),
        action: "Log out and log in again: the credentials expired.",
        destination: "Trae's account sign-in",
        evidence: "trae/status-codes.md:43",
    },
    CodeHandler {
        code: 4010,
        message: "Risky account detected. You have been automatically logged out.",
        disposition: Disposition::Account,
        class: Some(FailureClass::CredentialInvalid),
        action: "Log in again and secure the account: Trae flagged a risk and \
                 logged you out. A re-login is the remedy, but the risk itself \
                 is the account's to clear.",
        destination: "Trae's account sign-in and account security settings",
        evidence: "trae/status-codes.md:49",
    },
    CodeHandler {
        code: 4011,
        message: "AI Chat usage today has reached the limit.",
        // A daily cap that resets tomorrow. `PROVIDER-QUOTA-EXHAUSTED`, and
        // explicitly *not* the rate-limit pair above: no off-peak retry clears a
        // daily counter, so the destination is a plan change or the reset.
        disposition: Disposition::Account,
        class: Some(FailureClass::ProviderQuotaExhausted),
        action: "Wait for the daily AI-chat counter to reset tomorrow, or raise \
                 the plan. Never benched and never reported as a client fault.",
        destination: DESTINATION_BILLING,
        evidence: "trae/status-codes.md:50; trae/behaviours.md:88",
    },
    CodeHandler {
        code: 4015,
        message: "Your request has been blocked due to risks associated with your account/IP address. If you think this is an error, please contact us via email feedback@mail.trae.ai.",
        disposition: Disposition::Account,
        class: None,
        action: "Contact Trae by email: the request was blocked for an \
                 account/IP risk and the docs name no client-side remedy. Not a \
                 client crash, and no wait clears it.",
        destination: DESTINATION_SUPPORT,
        evidence: "trae/status-codes.md:52",
    },
    CodeHandler {
        code: 4021,
        message: "The number of sessions today has reached the upper limit, please come back tomorrow.",
        disposition: Disposition::Account,
        class: Some(FailureClass::ProviderQuotaExhausted),
        action: "Come back tomorrow: the daily session cap has been reached.",
        destination: DESTINATION_BILLING,
        evidence: "trae/status-codes.md:53; trae/behaviours.md:88",
    },
    // ---- the host's environment. The report names what to change on the host,
    // and never claims the client is broken.
    CodeHandler {
        code: 700,
        message: "Request blocked by current network. Please check your network proxy or contact your network administrator to whitelist the following domain: {domain}",
        disposition: Disposition::Environment,
        class: None,
        action: "Have the network administrator allowlist the `{domain}` the \
                 message interpolates. The domain is quoted from the client's \
                 own text rather than named as a fixed host.",
        destination: "the operator's network proxy or firewall allowlist — the domain is in Trae's message",
        evidence: "trae/status-codes.md:28",
    },
    CodeHandler {
        code: 800,
        message: "Insufficient disk space. Please free up disk space and try again.",
        disposition: Disposition::Environment,
        class: None,
        action: "Free disk space on the device and retry.",
        destination: "the device's own disk — no client surface exists to change",
        evidence: "trae/status-codes.md:29",
    },
    CodeHandler {
        code: 976,
        message: "Request timed out, possibly due to device screen shutdown causing process or network interruption. Please try again later",
        disposition: Disposition::Environment,
        class: None,
        action: "Keep the device awake during long tasks. A host that sleeps \
                 mid-run also leaves the task to age into the 24-hour cache \
                 expiry reported under 4000100/4000101.",
        destination: "the device's power and sleep settings",
        evidence: "trae/status-codes.md:30; trae/behaviours.md:51",
    },
    CodeHandler {
        code: 980,
        message: "Service request failed, please check the system network proxy settings and try again.",
        disposition: Disposition::Environment,
        class: None,
        action: "Fix the system or IDE proxy settings and retry.",
        destination: "the OS/IDE proxy settings",
        evidence: "trae/status-codes.md:32",
    },
    CodeHandler {
        code: 997,
        message: "Request service failed, please check your network configuration and try again.",
        disposition: Disposition::Environment,
        class: None,
        action: "Switch network (a hotspot), disable the VPN, or have Trae's \
                 services allowlisted: an enterprise gateway, proxy, VPN or \
                 certificate failure.",
        destination: "the operator's network administrator and the VPN/proxy configuration",
        evidence: "trae/status-codes.md:41",
    },
    CodeHandler {
        code: 4013,
        message: "AI service is not available in the current region now.",
        disposition: Disposition::Environment,
        class: None,
        action: "Nothing to fix client-side: the region is decided by the IP \
                 address. The remedy is the supported-regions page, not a config \
                 change.",
        destination: DESTINATION_REGIONS,
        evidence: "trae/status-codes.md:51,76",
    },
    // ---- Trae's own runtime. The two that matter most are 4028, where the
    // provider's vocabulary enters, and 4054, which the corpus names as the
    // canonical false positive for a "repair the config" pass.
    CodeHandler {
        code: 1000000,
        message: "Unknown system error, please try again later.",
        // The one code family that is database *corruption* rather than
        // contention. The store is app-held with no published path, so the class
        // is detected from the recorded code and reported — never rebuilt.
        disposition: Disposition::Runtime,
        class: Some(FailureClass::SessionDbCorrupt),
        action: "Retry later, reduce concurrency, and contact Trae if it \
                 persists: \"a client database exception\". The store is \
                 app-held with no published path, so the tool neither opens it \
                 nor rebuilds it — never rebuild a database from rows, and never \
                 delete one to make the client start.",
        destination: "Trae's client data directory (path not published); support contact for a persistent exception",
        evidence: "trae/status-codes.md:61",
    },
    CodeHandler {
        code: 2000000,
        message: "Unknown system error, please try again later.",
        disposition: Disposition::Runtime,
        class: Some(FailureClass::SessionDbCorrupt),
        action: "The same as 1000000: a client database exception. The app-held \
                 store has no published path, so the tool reports it and will \
                 never rebuild it from rows.",
        destination: "Trae's client data directory (path not published); support contact for a persistent exception",
        evidence: "trae/status-codes.md:62",
    },
    CodeHandler {
        code: 4000100,
        message: "Unknown system error, please try again later.",
        disposition: Disposition::Runtime,
        class: Some(FailureClass::StateLoss),
        action: "Start a new task: the suspended task failed on resumption \
                 because its cache expired. The tool never restores or rewrites \
                 a session store it cannot see.",
        destination: "the new-task control in the Agent window",
        evidence: "trae/status-codes.md:67; trae/behaviours.md:69",
    },
    CodeHandler {
        code: 4000101,
        message: "Unknown system error, please try again later.",
        disposition: Disposition::Runtime,
        class: Some(FailureClass::StateLoss),
        action: "The same stale-task condition: start a new task.",
        destination: "the new-task control in the Agent window",
        evidence: "trae/status-codes.md:67",
    },
    CodeHandler {
        code: 984,
        message: "Incorrect model name, please verify it matches the provider's name.",
        disposition: Disposition::Runtime,
        class: None,
        action: "Correct the Model ID so it equals the provider's exact model \
                 name. The docs also warn that a wrong model name surfaces here \
                 for a custom model whose request failed.",
        destination: DESTINATION_MODELS,
        evidence: "trae/status-codes.md:34; trae/behaviours.md:77",
    },
    CodeHandler {
        code: 986,
        message: "No results. Please try again or ask your question in the Chat panel.",
        disposition: Disposition::Runtime,
        class: None,
        action: "Modify the instructions or context and retry; the inline chat \
                 produced no valid response.",
        destination: "the Chat panel, for a question that fits it",
        evidence: "trae/status-codes.md:35",
    },
    CodeHandler {
        code: 4027,
        message: "The argument schema for mcp tool is incompatible with current model. Please switch/fix the MCP server, or switch models.",
        // A registered server and the chosen model disagree. The registration is
        // the repairable half; the model is the selectable one.
        disposition: Disposition::Runtime,
        class: Some(FailureClass::PluginMcpBroken),
        action: "Switch models, or fix the MCP server's tool argument schema. \
                 Diagnose in Trae's own MCP log first.",
        destination: DESTINATION_MCP_LOGS,
        evidence: "trae/status-codes.md:56",
    },
    CodeHandler {
        code: 13000000,
        message: "Tool call failed due to model hallucination. Try creating a new task to resolve it.",
        disposition: Disposition::Runtime,
        class: None,
        action: "Re-run the task in a new chat: the model hallucinated the tool \
                 invocation, so the payload could not be processed.",
        destination: "the new-task control in the Agent window",
        evidence: "trae/status-codes.md:69; trae/messages.md:95",
    },
    CodeHandler {
        code: 4054,
        message: "Model Request failed, please try again later.",
        // The corpus's canonical false positive: a custom-model request failed,
        // and the docs attribute it to the service or the configuration, not to
        // Trae. A repair must report this, never rewrite a correct config.
        disposition: Disposition::Runtime,
        class: None,
        action: "Check the custom model service is available and the \
                 configuration is correct: the Custom Request URL (a full URL or \
                 a base URL — \"TRAE appends the request path based on the \
                 selected API format\"), the Model ID, and the API Key. The \
                 provider's own error text arrives verbatim under code 4028; \
                 read it before changing anything. The tool never repoints a \
                 config because the endpoint behind it died.",
        destination: DESTINATION_MODELS,
        evidence: "trae/status-codes.md:59; trae/behaviours.md:78,110; SOFTWARE-BEHAVIOUR-MATRIX.md:162",
    },
    CodeHandler {
        code: 4028,
        message: "{original error information provided by the model provider}",
        // The seam between the two vocabularies. Behind this code the PROVIDER's
        // own status decides, from rust/docs/providers/<FAMILY>/status-codes.md.
        // Classifying it as a Trae failure would report a client crash for the
        // provider's answer, and classifying every 429 as a limit would bench an
        // account for a throttle.
        disposition: Disposition::Runtime,
        class: None,
        action: "Classify by the provider's own status, not by Trae's: a 429 \
                 carrying an honoured `retry-after` or an overage status is a \
                 throttle a wait clears; a spend-cap 429 marked \
                 `x-should-retry: false` is a hard block the operator must clear \
                 and no wait and no account rotation helps; a 401/403 is the \
                 credential; a 404 is a dead endpoint (report, never rewrite); \
                 and a payload rejection — too many images, an oversized image, \
                 a prompt past the context window, malformed base64, or a \
                 parameter the model does not take — is the provider's payload \
                 rule, classified from rust/docs/providers/<FAMILY>/status-codes.md. \
                 None of these is a Trae crash, and a provider rate limit is \
                 never reported as one.",
        destination: "the custom-model entry in Settings > Models, where Trae relays the provider's own text; the provider's own status-codes doc for the classification",
        evidence: "trae/status-codes.md:57; trae/behaviours.md:79",
    },
    CodeHandler {
        code: 7000,
        message: "The current model does not support questions containing images.",
        // The client-side face of a provider payload limit: the model has no
        // vision capability, and Trae routes the image anyway.
        disposition: Disposition::Runtime,
        class: None,
        action: "Remove the images or switch to a vision-capable model. \"Image \
                 Input Support\" is a per-model opt-in — \"the model itself must \
                 support vision understanding\" — and the Deepseek-4 series \
                 \"does not support multimodal Input (such as images)\".",
        destination: DESTINATION_MODELS,
        evidence: "trae/status-codes.md:60; trae/behaviours.md:81,112",
    },
    // ---- Trae's own guards. These are limits the client applies deliberately,
    // so the tool reports them and never "repairs" past them: breaking a loop
    // guard or a content filter would be the client's safety decision undone.
    CodeHandler {
        code: 979,
        message: "Your input may contain sensitive words. Please check and resend.",
        disposition: Disposition::Guard,
        class: None,
        action: "Edit the input, or close unrelated files: the docs attribute \
                 this to the input or the code context tripping the profanity \
                 filter, then resend.",
        destination: "the operator's own input and open files — no client setting changes it",
        evidence: "trae/status-codes.md:31; trae/messages.md:73",
    },
    CodeHandler {
        code: 983,
        message: "Message may contain sensitive words. Please check and resend.",
        disposition: Disposition::Guard,
        class: None,
        action: "Rephrase the instructions or context, or switch model: the \
                 model's *output* tripped the filter. Not a client fault, and \
                 never worked around by disabling a safety control.",
        destination: "the operator's own prompt, or the model picker",
        evidence: "trae/status-codes.md:33; trae/messages.md:74",
    },
    CodeHandler {
        code: 987,
        message: "Output is too long, please enter 'continue' to get more.",
        disposition: Disposition::Guard,
        class: None,
        action: "Send or click \"Continue\": the reply was truncated \
                 automatically, and resuming is an explicit continuation rather \
                 than a re-run.",
        destination: "the chat's Continue control",
        evidence: "trae/status-codes.md:36; trae/behaviours.md:52",
    },
    CodeHandler {
        code: 4000002,
        message: "Model thinking limit reached, please enter 'Continue' to get more.",
        disposition: Disposition::Guard,
        class: None,
        action: "Give clearer instructions to reduce the reasoning rounds, or \
                 enter \"Continue\" to continue the same run.",
        destination: "the chat's Continue control",
        evidence: "trae/status-codes.md:63; trae/behaviours.md:53",
    },
    CodeHandler {
        code: 4000009,
        message: "Loop was detected in the model and the request has been interrupted. Please retry or rephrase your input.",
        disposition: Disposition::Guard,
        class: None,
        action: "Switch model or start a new chat: Trae interrupted the request \
                 itself after repeated tool calls. A bench must expect mid-run \
                 aborts here rather than treat them as a transport failure.",
        destination: "the model picker, or a new chat",
        evidence: "trae/status-codes.md:65; trae/behaviours.md:70",
    },
    CodeHandler {
        code: 4000012,
        message: "Loop was detected in the model and the request has been interrupted. Please retry or rephrase your input.",
        disposition: Disposition::Guard,
        class: None,
        action: "Modify the input and retry, or switch model: the same content \
                 was generated repeatedly and the request was proactively \
                 interrupted.",
        destination: "the operator's own input, or the model picker",
        evidence: "trae/status-codes.md:66",
    },
    CodeHandler {
        code: 4022,
        message: "Request failed. Please create a new session and try again.",
        // The context-overflow face of a payload limit: the request exceeded the
        // model's maximum tokens. The remedy is a new session or a wider window,
        // never a smaller prompt sent blindly.
        disposition: Disposition::Guard,
        class: None,
        action: "Start a new chat and re-ask. For a custom model, raise \
                 \"Context Window (Token)\" — max input tokens per request and \
                 output tokens per response, defaulting to Trae's own values \
                 when left empty — or enable Max mode, which expands the window \
                 \"to a maximum of 1M\" for the built-in Agent.",
        destination: "the chat's new-session control; Settings > Models → Context Window (Token)",
        evidence: "trae/status-codes.md:54; trae/behaviours.md:62,64",
    },
];

/// One code's handler, or `None` when the code is not one Trae publishes.
///
/// The negative case is deliberate: an unpublished code is answered with
/// `None` rather than guessed at, because the corpus's own rule is that a guess
/// plus a write is data loss. The caller reports "no documented handler for
/// this code" and quotes the client's own message.
pub fn code_handler(code: i64) -> Option<&'static CodeHandler> {
    CODE_HANDLERS.iter().find(|handler| handler.code == code)
}

/// A code's disposition, or `None` for a code Trae does not publish.
pub fn code_disposition(code: i64) -> Option<Disposition> {
    code_handler(code).map(|handler| handler.disposition)
}

/// The project `mcp.json` artifact with its path resolved, for a caller that
/// has a project root.
///
/// The adapter's own `project-mcp` artifact carries no path, because the
/// recovery sweep is home-scoped and a project file is not under home. This is
/// the same record with the path the docs name, so a project-scoped sweep has
/// something real to classify rather than a guess. An empty root still resolves
/// to nothing (rule 54).
pub fn project_mcp_artifact(root: &str) -> Artifact {
    Artifact {
        id: "project-mcp",
        path: trae_project_mcp_path(root),
        shape: Shape::Json,
        gate_installed: true,
        mcp_entry_key: Some("mcpServers"),
        ..Artifact::bare()
    }
}

/// Why a stdio `command` will not survive Trae's own parser, or `None` when it
/// will.
///
/// The docs' rule is unusually precise and unusually cheap to honour: the
/// command "must be located in the system PATH or use the full path" and
/// "**must not contain spaces, otherwise parsing errors will occur**"
/// (`trae/behaviours.md:36`). `writers/trae.rs:90-105` already skips such a
/// registration by name rather than handing the client a file it cannot parse;
/// this is the read-side of the same rule, and it names the hazard so a report
/// quotes the client's reason rather than the tool's paraphrase.
pub fn command_parse_hazard(command: &str) -> Option<&'static str> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Some(
            "the command is empty; Trae requires it to be in the system PATH or a full path",
        );
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Some(
            "a space in the command is a documented parse failure (trae/behaviours.md:36)",
        );
    }
    None
}

/// Whether a value carries a variable reference Trae will not expand.
///
/// "Currently, only `${workspaceFolder}` is supported", and it is replaced with
/// the project root at server start (`trae/behaviours.md:39`). Any other
/// reference is passed through literally, so the command resolves to something
/// absent — which surfaces as an MCP server that never starts, not as a config
/// error. An unclosed `${` cannot expand either. No environment passthrough
/// exists beyond the literal `env` map.
pub fn variable_reference_is_unsupported(value: &str) -> bool {
    let mut rest = value;
    while let Some(start) = rest.find("${") {
        let after = &rest[start + 2..];
        let Some(end) = after.find('}') else {
            // An unclosed reference is not a reference the client can expand.
            return true;
        };
        if &after[..end] != "workspaceFolder" {
            return true;
        }
        rest = &after[end + 1..];
    }
    false
}

/// Whether a remote registration's URL is one Trae will reject.
///
/// "`url` (required, valid HTTP/HTTPS URL)" (`trae/behaviours.md:37`), with
/// `headers` carrying any `Authorization: Bearer …`. The shared
/// `Probe::url_parses` accepts any scheme, so the HTTP/HTTPS restriction is a
/// per-client fact and lives here rather than in the shared detector.
pub fn transport_url_is_invalid(url: &str) -> bool {
    let trimmed = url.trim();
    let Some(rest) = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
    else {
        return true;
    };
    let authority = rest.split('/').next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or(authority);
    host.split(':').next().unwrap_or("").is_empty()
}

/// What a finding on this client asks the operator to do, in the docs' own
/// terms and with the destination named.
///
/// The two templates are quoted from `RECOVERY-REGISTRY-DESIGN.md` §4 — the
/// subscription one and the GUI-only-install one — and Trae is that design's own
/// cited instance of the second ("Trae's global/marketplace channel … 'Raw
/// Config (JSON)' into TRAE's own, internally-undocumented mcp.json"). This is
/// the per-client tail that replaces the generic one; every string closes with
/// the no-change sentence so a caller cannot mistake a report for a repair.
pub fn operator_action(class: FailureClass) -> String {
    match class {
        FailureClass::ProviderQuotaExhausted => format!(
            "Operator action required — Trae: the account's own quota is \
             exhausted (codes 4011 and 4021 are the daily AI-chat and daily \
             session caps; the monthly Basic Usage exhaustion and the On-Demand \
             payment failure are documented without a code). Documented \
             remedies: wait for the daily or monthly reset, raise the plan, or \
             enable On-Demand Usage. Destination: {DESTINATION_BILLING}. No \
             configuration change was made and none would help."
        ),
        FailureClass::ProviderEndpointDead => format!(
            "Operator action required — Trae: the custom model's request URL is \
             GUI-held, so the tool cannot write it. Open {DESTINATION_MODELS}, \
             edit the custom model's Custom Request URL (a full URL or a base \
             URL — Trae appends the request path from the selected API format), \
             then re-check the Model ID and the API Key. The provider's own error \
             text arrives verbatim under code 4028; the docs' state plainly \
             that there is no import/export for model connections, so there is \
             no entry to paste. No configuration change was made and none would \
             help."
        ),
        FailureClass::CredentialInvalid => format!(
            "Operator action required — Trae: the API Key lives in the \
             GUI-held Custom Model form, so the tool cannot check or write it. \
             Open {DESTINATION_MODELS} → Add Model → Custom Model (or a Preset \
             provider) and re-enter the API Key: Trae validates it by calling \
             the provider's API, and \"If the connection fails, the window will \
             display error messages and logs returned by the provider.\" Trae \
             will not re-add the model until the connection succeeds. No \
             configuration change was made."
        ),
        FailureClass::PluginMcpBroken => format!(
            "Operator action required — Trae: an MCP registration will not \
             serve. For the project channel the file is `.trae/mcp.json`, which \
             the tool owns and repairs under the evidence invariant — but only \
             after Settings > MCP → \"Enable Project MCP\" is toggled, because \
             Trae loads the file only then. For the global and marketplace \
             channels the store is app-held and its internal format is \
             undocumented, so the tool cannot write it: open \
             {DESTINATION_MCP} and paste the entry through \"Raw Config (JSON)\", \
             \"Create Manually\" or \"Create from Market\". Check the documented \
             hazards first: a space in the stdio `command` is a parse failure, \
             only ${{workspaceFolder}} expands, `url` must be HTTP/HTTPS, a \
             Local server serves only local and worktree tasks, and a server \
             needs its first-time authorization plus per-agent tool selection. \
             Diagnose in {DESTINATION_MCP_LOGS}. No configuration change was \
             made."
        ),
        FailureClass::TrustApprovalLoss => format!(
            "Operator action required — Trae: an approval the client requires is \
             missing. Approve the server once when Trae prompts — \"All external \
             MCP server connections require your explicit authorization the first \
             time\" — and enable the server and its tools for the agent that \
             must use it (the built-in Agent on its edit page, a custom agent in \
             Create Agent → Tools - MCP). Both are reached from {DESTINATION_MCP}. \
             The tool never re-grants an approval: a re-prompt is the client \
             being correct. No configuration change was made."
        ),
        FailureClass::StateLoss => format!(
            "Operator action required — Trae: a suspended task older than about \
             24 hours \"fails to execute upon resumption due to cache \
             expiration\" (codes 4000100/4000101). Destination: the new-task \
             control in the Agent window — start a new task. The session store is \
             app-held with no published path, so the tool neither restores it nor \
             rewrites it, and it never triggers a revert to recover one. No \
             configuration change was made."
        ),
        FailureClass::SessionDbCorrupt => format!(
            "Operator action required — Trae: a client database exception (codes \
             1000000/2000000; 600 is the concurrency variant). Destination: \
             {DESTINATION_SUPPORT} for a persistent exception — the store itself \
             is app-held with no published path. The tool neither opens it nor \
             rebuilds it: never rebuild a database from rows, and never delete \
             one to make the client start. Retry later and reduce the number of \
             windows and concurrent tasks first. No configuration change was \
             made."
        ),
        FailureClass::ConfigCorrupt => format!(
            "Operator action required — Trae: the project `.trae/mcp.json` does \
             not parse under the adapter's declared shape. Destination: \
             `<project-root>/.trae/mcp.json` itself, which is the only file the \
             tool could repair — and it will not, because Trae documents no \
             backup, quarantine or rotation, so nothing is licensed to restore \
             from. Restore it by hand, or delete it so Trae loads no project \
             servers. No configuration change was made."
        ),
        FailureClass::PartialWrite => format!(
            "Operator action required — Trae: the project `.trae/mcp.json` is \
             truncated, or a staging file sits beside it. Destination: \
             `<project-root>/.trae/mcp.json` (and any `.tmp`/`.new` sibling, \
             which is debris and never the live file). Trae publishes no \
             atomic-write contract for this file, so a half-written file is \
             observable. The tool left every byte as it was: re-write the file by \
             hand, or delete it so Trae loads no project servers. No \
             configuration change was made."
        ),
        other => format!(
            "Operator action required — Trae: {other} ({summary}). Destination: \
             the client's own documentation for the condition, or \
             {DESTINATION_SUPPORT}. No configuration change was made.",
            summary = other.summary(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The synthetic home every test resolves against: no machine's own home
    /// directory is ever written into a test (rule 26), and an unconfigured one
    /// is the case that must resolve to nothing rather than to the working
    /// directory.
    const HOME: &str = "/nonexistent-home";
    const PROJECT: &str = "/nonexistent-project";

    /// The artifact this adapter names, by id.
    fn artifact<'a>(adapter: &'a Adapter, id: &str) -> &'a Artifact {
        adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == id)
            .expect(id)
    }

    /// A path with either separator, so the assertion holds on every host.
    fn with_either_separator(path: &str) -> String {
        path.replace('/', &std::path::MAIN_SEPARATOR.to_string())
    }

    /// The adapter loads, is not an unresearched stub, and names the four
    /// surfaces the docs establish: one project file, two GUI-held stores, and
    /// the user-subagent root.
    #[test]
    fn the_adapter_names_the_documented_surfaces() {
        let adapter = trae(HOME);
        assert_eq!(adapter.slug, "trae");
        assert_eq!(adapter.display, "Trae");
        assert!(
            !adapter.unresearched,
            "trae's *behaviour* is documented even though its config paths are not"
        );
        assert_eq!(
            adapter.artifacts.len(),
            4,
            "the project file, the global store, the model store, the subagents"
        );
    }

    /// No class carries the automatic licence, because Trae documents no
    /// recovery of its own to license one (design §4: "the client's doc is the
    /// licence").
    #[test]
    fn nothing_self_heals_because_the_client_documents_no_recovery() {
        assert!(
            trae(HOME).self_heals.is_empty(),
            "no restore, no quarantine, no backup walk, no reset-to-default"
        );
    }

    /// The project file is the only parse-shaped artifact, and it carries the
    /// client's own registration key.
    #[test]
    fn the_project_file_is_json_under_mcp_servers() {
        let adapter = trae(HOME);
        let project = artifact(&adapter, "project-mcp");
        assert_eq!(project.shape, Shape::Json);
        assert_eq!(project.mcp_entry_key.as_deref(), Some("mcpServers"));
        assert!(project.gate_installed);
        assert!(
            project.backups.is_none(),
            "no backup set exists to own or to prune"
        );
    }

    /// The GUI-held stores are shaped as report-only, and the model store names
    /// the credential it may only presence-check.
    #[test]
    fn the_gui_held_stores_are_report_only() {
        let adapter = trae(HOME);
        for id in ["global-mcp", "model-store"] {
            let store = artifact(&adapter, id);
            assert_eq!(store.shape, Shape::GuiHeld, "{id} cannot be written");
            assert!(
                store.path.is_empty(),
                "{id} is app-held: no path is guessed to close the gap"
            );
        }
        assert!(
            artifact(&adapter, "model-store")
                .credential_keys
                .contains(&"API Key"),
            "the Custom Model form's key is the credential the docs name"
        );
    }

    /// The project file has no home-scoped root, so the adapter names none —
    /// a relative `mcp.json` would write into the working directory.
    #[test]
    fn the_project_file_has_no_home_scoped_root() {
        let adapter = trae(HOME);
        let project = artifact(&adapter, "project-mcp");
        assert!(
            project.path.is_empty(),
            "a project-scoped file is not under home, and guessing one is not allowed"
        );
    }

    /// The paths the docs *do* name resolve per platform, and an absent root
    /// resolves to nothing rather than to a relative path.
    #[test]
    fn the_documented_paths_resolve_per_platform() {
        assert_eq!(
            trae_user_agents_root(HOME),
            with_either_separator("/nonexistent-home/.trae-cn/agents"),
            "the CN-region root the docs quote verbatim, on the host's separator"
        );
        assert_eq!(
            trae_project_mcp_path(PROJECT),
            with_either_separator("/nonexistent-project/.trae/mcp.json"),
            "the project mcp.json"
        );
        assert!(
            trae_user_agents_root("").is_empty(),
            "an unconfigured home is not a target"
        );
        assert!(
            trae_project_mcp_path("").is_empty(),
            "an unconfigured project root is not a target either"
        );
    }

    /// A caller that has a project root gets the same record with a real path.
    #[test]
    fn a_project_root_resolves_the_project_artifact() {
        let project = project_mcp_artifact(PROJECT);
        assert_eq!(
            project.path,
            with_either_separator("/nonexistent-project/.trae/mcp.json")
        );
        assert_eq!(project.shape, Shape::Json);
        assert!(project_mcp_artifact("").path.is_empty());
    }

    /// The absences are established, not gaps: Trae publishes no relocation
    /// variable, no env surface, no retention window, no schema marker and no
    /// lock, so no artifact declares one.
    #[test]
    fn the_established_absences_are_not_guessed() {
        for artifact in &trae(HOME).artifacts {
            assert!(
                artifact.relocation_vars.is_empty(),
                "no environment variable relocates trae's tree"
            );
            assert!(artifact.env_rows.is_empty(), "trae has no env surface");
            assert!(artifact.retention_days.is_none(), "no retention window");
            assert!(artifact.schema.is_none(), "no schema version marker");
            assert!(artifact.lock_name.is_none(), "no documented lock");
            assert!(!artifact.resets_to_empty, "no documented reset-to-default");
        }
    }

    /// Rule 51 in test form: every hard block names a route out, and every one
    /// cites the doc line that licenses it. A block with an empty destination
    /// is a failure reported with nowhere to go.
    #[test]
    fn every_hard_block_names_a_route_out() {
        for block in HARD_BLOCKS {
            assert!(!block.action.is_empty(), "{} has no action", block.id);
            assert!(
                !block.destination.is_empty(),
                "{}: the surface must name the route out",
                block.id
            );
            assert!(
                block.evidence.starts_with("trae/"),
                "{}: {} is not a trae citation",
                block.id,
                block.evidence
            );
        }
    }

    /// The GUI-held channels name the exact dialog the corpus records for them.
    #[test]
    fn the_gui_held_channels_name_the_exact_dialog() {
        for id in [
            "global-mcp-store",
            "custom-model-store",
            "custom-request-url",
        ] {
            let block = hard_block(id).expect(id);
            assert!(
                block.destination.contains("Settings > "),
                "{}: {}",
                block.id,
                block.destination
            );
        }
        assert!(hard_block("no-such-block").is_none(), "no invented block");
    }

    /// Every code the docs publish has a handler, and the table is exactly the
    /// docs' table: no unpublished code is invented, and none is missing.
    #[test]
    fn every_published_code_is_handled_and_nothing_else_is() {
        let published: [i64; 47] = [
            -1, 600, 700, 800, 976, 979, 980, 983, 984, 986, 987, 991, 992, 993, 995, 997, 1001,
            1002, 2001, 3003, 3004, 4001, 4007, 4010, 4011, 4013, 4015, 4021, 4022, 4023, 4027,
            4028, 4050, 4051, 4052, 4054, 7000, 1000000, 2000000, 4000002, 4000003, 4000009,
            4000012, 4000100, 4000101, 8000001, 13000000,
        ];
        for code in published {
            let handler = code_handler(code).unwrap_or_else(|| {
                panic!("{code} is published by trae/status-codes.md and has no handler")
            });
            assert!(!handler.message.is_empty(), "{code}");
            assert!(!handler.action.is_empty(), "{code}");
            assert!(!handler.destination.is_empty(), "{code}");
        }
        assert_eq!(
            CODE_HANDLERS.len(),
            published.len(),
            "the table is the docs' table and nothing else"
        );
        assert!(
            code_handler(429).is_none() && code_handler(500).is_none(),
            "429 and 500 are *provider* statuses: they never enter this table, \
             because a client code is not an HTTP status"
        );
    }

    /// The two-vocabulary guard, in the sharpest form the table offers.
    ///
    /// 3004 and 4007 are a **rate limiting policy** whose remedy is an off-peak
    /// retry; 4011 and 4021 are **daily caps** that no retry clears. Reporting
    /// the first as the second would bench an account for a wait, and reporting
    /// the second as the first would send the operator to retry a counter that
    /// only resets tomorrow.
    #[test]
    fn a_rate_limit_is_a_wait_and_a_daily_cap_is_not() {
        for code in [3004, 4007, 4050, 4051, 4052] {
            let handler = code_handler(code)
                .unwrap_or_else(|| panic!("{code} is published by trae/status-codes.md"));
            assert_eq!(
                handler.disposition,
                Disposition::Wait,
                "{code}: the documented remedy is to try again off-peak"
            );
            assert!(
                handler.class.is_none(),
                "{code}: a limit is not an account condition and not a client crash"
            );
            assert!(
                !handler.action.contains("plan") && !handler.action.contains("quota"),
                "{code}: a limit never names a plan: {}",
                handler.action
            );
        }
        for code in [4011, 4021] {
            let handler = code_handler(code)
                .unwrap_or_else(|| panic!("{code} is published by trae/status-codes.md"));
            assert_eq!(handler.disposition, Disposition::Account, "{code}");
            assert_eq!(
                handler.class,
                Some(FailureClass::ProviderQuotaExhausted),
                "{code}"
            );
            assert!(
                !handler.action.contains("off-peak"),
                "{code}: a daily counter is not cleared by a wait: {}",
                handler.action
            );
        }
    }

    /// Code 4028 is the seam between the two vocabularies, and the handler says
    /// so: behind it the provider's own status decides, from the provider's own
    /// status-codes doc, and none of it is a Trae crash.
    #[test]
    fn a_relayed_provider_error_is_classified_by_the_provider() {
        let handler = code_handler(4028).expect("4028 is published");
        assert_eq!(handler.disposition, Disposition::Runtime);
        assert!(
            handler.class.is_none(),
            "the provider's own class decides here, not trae's"
        );
        assert!(
            handler.action.contains("rust/docs/providers/"),
            "the handler names where the provider's status is classified: {}",
            handler.action
        );
        assert!(
            handler.action.contains("x-should-retry: false"),
            "the spend-cap hard block is named, not folded into the throttle: {}",
            handler.action
        );
        assert!(
            handler.action.contains("too many images"),
            "the payload limits are named: {}",
            handler.action
        );
    }

    /// The database arm, which is the operator's own example: a client database
    /// exception is reported and never rebuilt, and the concurrency code beside
    /// it is contention rather than corruption.
    #[test]
    fn a_client_database_exception_is_reported_and_never_rebuilt() {
        for code in [1000000, 2000000] {
            let handler = code_handler(code)
                .unwrap_or_else(|| panic!("{code} is published by trae/status-codes.md"));
            assert_eq!(
                handler.class,
                Some(FailureClass::SessionDbCorrupt),
                "{code}: the client's own taxonomy names a database exception"
            );
            assert!(
                handler.action.contains("never rebuild"),
                "{code}: {}",
                handler.action
            );
        }
        let contention = code_handler(600).expect("600 is published");
        assert_eq!(
            contention.disposition,
            Disposition::Wait,
            "600 is a lock contention timeout, not corruption"
        );
        assert!(
            contention.class.is_none(),
            "a live holder is healthy; LOCK-HELD is for a dead one"
        );
    }

    /// The guards are reported and never "repaired" past: a loop detector, a
    /// content filter and a truncation are the client applying a control.
    #[test]
    fn the_clients_own_guards_are_reported_not_broken() {
        for code in [4000009, 4000012, 979, 983, 987, 4000002, 4022] {
            assert_eq!(
                code_disposition(code),
                Some(Disposition::Guard),
                "{code} is a control the client applies on purpose"
            );
        }
    }

    /// The action strings are the client's own: each names the destination and
    /// closes with the no-change sentence, so a caller cannot mistake a report
    /// for a repair.
    #[test]
    fn the_operator_action_names_the_destination_and_closes_honestly() {
        for class in [
            FailureClass::ProviderQuotaExhausted,
            FailureClass::ProviderEndpointDead,
            FailureClass::CredentialInvalid,
            FailureClass::PluginMcpBroken,
            FailureClass::TrustApprovalLoss,
            FailureClass::StateLoss,
            FailureClass::SessionDbCorrupt,
            FailureClass::ConfigCorrupt,
            FailureClass::PartialWrite,
        ] {
            let action = operator_action(class);
            assert!(
                action.starts_with("Operator action required — Trae"),
                "{class}: {action}"
            );
            assert!(
                action.contains("Settings > ")
                    || action.contains("Documented remedies")
                    || action.contains("Destination:"),
                "{class}: the action must name the route out — {action}"
            );
            assert!(
                action.ends_with("No configuration change was made.")
                    || action.ends_with("No configuration change was made and none would help."),
                "{class}: {action}"
            );
        }
    }

    /// The three per-entry hazards the shared detectors cannot know about.
    #[test]
    fn the_documented_registration_hazards_are_detected() {
        // A space in the command: the corpus's own FATAL(parse) row.
        assert_eq!(
            command_parse_hazard("/opt/my app/bin/trae-mcp"),
            Some("a space in the command is a documented parse failure (trae/behaviours.md:36)")
        );
        assert_eq!(
            command_parse_hazard("  "),
            Some("the command is empty; Trae requires it to be in the system PATH or a full path")
        );
        assert_eq!(command_parse_hazard("npx"), None, "a PATH name is fine");
        assert_eq!(
            command_parse_hazard("/usr/local/bin/trae-mcp"),
            None,
            "a full path without spaces is fine"
        );

        // Only `${workspaceFolder}` expands.
        assert!(!variable_reference_is_unsupported(
            "${workspaceFolder}/.trae/mcp.json"
        ));
        assert!(
            variable_reference_is_unsupported("${HOME}/bin/server"),
            "an environment reference is passed through literally"
        );
        assert!(
            variable_reference_is_unsupported("${workspaceFolder"),
            "an unclosed reference cannot expand"
        );
        assert!(
            !variable_reference_is_unsupported("${workspaceFolder}/a/${workspaceFolder}/b"),
            "the one supported reference, twice"
        );

        // `url` must be HTTP or HTTPS.
        assert!(transport_url_is_invalid("example.com/mcp"), "no scheme");
        assert!(transport_url_is_invalid("file:///etc/mcp.json"), "not HTTP");
        assert!(
            transport_url_is_invalid("https:///v1"),
            "an authority with no host"
        );
        assert!(
            !transport_url_is_invalid("https://mcp.example.com/v1"),
            "a valid HTTPS URL with a path"
        );
        assert!(
            !transport_url_is_invalid("http://127.0.0.1:8080/sse"),
            "a local HTTP URL with a port"
        );
    }
}
