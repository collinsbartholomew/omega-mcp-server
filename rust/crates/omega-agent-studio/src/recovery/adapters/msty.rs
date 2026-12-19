//! msty.rs — Msty Studio: every surface is app-held, so every verb is a report,
//! and every report names the exact way out.
//!
//! Msty Studio is a closed-source GUI application (Tauri desktop plus a web app)
//! with **no command-line interface, no provider configuration file, and no
//! published app-data path**. `msty/README.md:10-13` records every config path
//! as UNVERIFIED, and `msty/behaviours.md:23` says why: providers are kept "in
//! the app's own store, managed through **Settings > Model Providers > Add
//! Provider**; no provider file format or path is published". The research files
//! agree: `rust/verify/research/WRITABLE-SURFACE.md` files it under B1 — "no
//! provider config file; app-held + GUI wizard — report the dialog" — and the
//! MCP surface under "app-held store" (`PLUGIN-MCP-SURFACE.md` §39: "MCP
//! servers are stored in the app, not in a `mcp.json`-style file the bridge can
//! write"). The only documented on-disk credential anywhere in the product is
//! the Sidecar connection token, a `.token` file in the Sidecar app-data
//! directory (`msty/behaviours.md:99`, `msty/messages.md:60`).
//!
//! ## Why the verb ceiling is report-only, and why that is complete
//!
//! No artifact this adapter names is text-shaped, so `shape_is_parseable` is
//! false for all six and there is no restore, reset, prune or rewrite to run
//! (AGENTS.md rule 33: a client the tool cannot write reports a status, and
//! that is a real behaviour, not a stub). The one class that carries an
//! automatic licence among those declared here — `SESSION-DB-CORRUPT`'s
//! compare-and-swap row repair — is licensed by the design for crush.db
//! content only, and Msty's store cannot even be opened: its desktop directory
//! is unpublished and its web state is a browser-held OPFS database. What the
//! surface must still carry is rule 51's route out: for every documented
//! failure the tool cannot repair, the exact action and the exact destination.
//! Those live here as data — [`MSTY_HARD_BLOCKS`] for Msty's own runtime
//! blocks, and [`msty_operator_action`] for the dialog a finding on one named
//! artifact points at — so the coordinator can wire them into `mcp.rs` and
//! `report.rs` without re-deriving them from prose.
//!
//! ## The two vocabularies, kept apart
//!
//! **Provider vocabulary — status codes** — belongs to the families in
//! `rust/docs/providers/<FAMILY>/status-codes.md`. Msty consumes provider APIs
//! and relays their errors verbatim: "Error text coming from a *provider* is
//! relayed by Msty unchanged" (`msty/messages.md:15-16`), and the platform
//! publishes no mapping of a 429 to a UI message
//! (`msty/status-codes.md:60-63`). So the rows tagged
//! [`MstySurface::ProviderRelay`] name payload, parameter and plan conditions as
//! the **provider's** answers, never as an Msty crash; no provider class is
//! declared against this client, and no account is benched for a client bug.
//! **Software vocabulary — runtime blocks, crashes, errors** — is everything
//! Msty itself does: an app-held store the tool cannot open, a one-token
//! credential, GUI-only install surfaces, a licence or plan gate, a local
//! service that is down, a state store whose restore is destructive. Those are
//! this file's whole content, tagged [`MstySurface::Client`]. A condition a wait
//! would clear — the client-side `quotaManagement` window, a 60-second request
//! timeout — is named as such and never benched; a hard block — licence key,
//! plan gate, org policy — names the destination it cannot be repaired from.
//!
//! ## The hard blocks, each with its exact action and destination
//!
//! [`MSTY_HARD_BLOCKS`] is the exhaustive enumeration: entitlement gates, the
//! plan-gated connector, the licence portals, the browser blocks, the one-token
//! credential, the destructive restore, the local services, the org-policy
//! states, and the conditions the docs do not publish but which plainly follow
//! from what they do. Each row carries its evidence; a row marked
//! `undocumented` says so in its own text rather than wearing a citation it
//! does not have.
//!
//! ## Classes deliberately NOT claimed
//!
//! Named, not guessed — a class declared without evidence is a detector that
//! fires on nothing: `CONFIG-CORRUPT` and `PARTIAL-WRITE` (no published file, no
//! documented staging temp), `SCHEMA-DRIFT` (no published schema or version
//! marker), `STALE-BACKUP` (no client-owned backup rotation; the export zip is
//! operator-triggered), `LOCK-HELD` and `PATH-RELOCATED` (no documented lock,
//! no documented relocation variable), `ENV-CONFIG-INVALID` (the platform
//! documents no OS-level env contract — variables are in-app records,
//! `msty/behaviours.md:100`), `TRUST-APPROVAL-LOSS` (agent-mode approvals are
//! offered by the agent, not stored by Msty as a contract,
//! `msty/behaviours.md:79`), and `PROVIDER-QUOTA-EXHAUSTED` (Msty's own
//! `quotaManagement` is a client-side ceiling, and provider 402/429s arrive as
//! relayed provider text — see the relay rows). Each absence is pinned by a
//! test so a later edit cannot claim a class the docs do not license.

use crate::recovery::adapters::{Adapter, Artifact, Shape, home_path};
use crate::recovery::registry::FailureClass;

/// Which vocabulary a [`HardBlock`] row belongs to.
///
/// The tag is load-bearing, not decoration: it is what keeps a provider status
/// from being reported as a client crash, and a client crash from being
/// reported as though the operator needed to change a provider account. The
/// two never mix, in either direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MstySurface {
    /// Msty's own runtime: blocks, crashes, errors, entitlement gates. The
    /// software vocabulary.
    Client,
    /// A provider status Msty relays verbatim. The provider vocabulary; the
    /// remedy is payload-, parameter- or plan-side at the provider, and the
    /// client's own config is not the defect.
    ProviderRelay,
}

/// One documented condition that will not clear on its own, with the route out.
///
/// Rule 51: a status that is documented but not reachable from the surface is
/// an unfinished requirement, so every row names the exact action and the exact
/// destination. `evidence` cites the doc line, or says `undocumented` plainly
/// when the condition is inferred from what the docs do establish — never a
/// borrowed citation.
#[derive(Clone, Debug)]
pub struct HardBlock {
    /// Which vocabulary the row belongs to.
    pub surface: MstySurface,
    /// The condition, in the client's own terms.
    pub condition: &'static str,
    /// What the operator must do, ending with the fact that the tool changed
    /// nothing (or that the edit named above is theirs, not the tool's).
    pub action: &'static str,
    /// The exact destination: the screen, dialog, file or portal to go to.
    pub destination: &'static str,
    /// Where the condition is documented, or `undocumented` when it is not.
    pub evidence: &'static str,
}

impl HardBlock {
    /// Whether the row's action ends with the no-change sentence the §4
    /// template requires, so a report never reads as a bare failure.
    pub fn says_the_tool_changed_nothing(&self) -> bool {
        self.action.contains("No configuration change was made")
            || self.action.contains("The tool changed nothing")
    }
}

/// Msty — the app-held client: six artifacts, none writable, and every class
/// declared from the client's own documented behaviour.
///
/// The artifact set is everything the corpus publishes. There is no `msty_home`
/// helper because there is **no documented Msty Studio home path at all**: the
/// README's identity table is UNVERIFIED for every platform
/// (`msty/README.md:10-13`) and the behaviours doc's "Not established" section
/// says the desktop app-data directory paths "are not published (only the
/// Sidecar dir … is)" (`msty/behaviours.md:117-119`). Unlike junie's, this
/// adapter has no single root to resolve under — the GUI-held artifacts
/// therefore carry no path, and `runner::repair` already treats an empty path
/// as "no target", which is exactly what an unpublished location is.
///
/// The classes declared are the ones the docs license, and the ones left off
/// are pinned by tests rather than by optimism: see the module doc's "Classes
/// deliberately NOT claimed".
pub fn msty(home: &str) -> Adapter {
    Adapter {
        slug: "msty",
        display: "Msty",
        artifacts: vec![
            Artifact {
                // The one documented on-disk credential in the whole product:
                // the Sidecar connection token, a `.token` file whose directory
                // `msty/messages.md:60` publishes for macOS and Windows only.
                // Shape::SecretStore is the presence-only ceiling — the tool
                // checks that the store is there and non-empty and never
                // writes it (design §2: a secret store "can only be checked
                // for presence and reported"). The detector's empty-store arm
                // is exactly cline's documented "logged out" shape.
                id: "sidecar-token",
                path: msty_sidecar_token_path_here(home),
                shape: Shape::SecretStore,
                gate_installed: true,
                credential_keys: &[".token"],
                ..Artifact::bare()
            },
            Artifact {
                // Provider credentials: "API access and billing are managed by
                // the provider. An Msty license does not supply a provider API
                // key or include its usage charges" (`msty/messages.md:22`), so
                // every connection carries its own key — entered per provider
                // through the app form ("Add your API key (and any required
                // endpoint details), then save", `msty/behaviours.md:68`) and
                // edited later through "update credentials, change the selected
                // models, or refresh the provider list". No file, so GuiHeld
                // and pathless: the CREDENTIAL-INVALID arm here is the re-entry
                // path the report names, never a write.
                id: "provider-keys",
                shape: Shape::GuiHeld,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // MCP registrations live in the app, not in a file: "MCP
                // servers are stored in the app, not in a `mcp.json`-style file
                // the bridge can write" (`msty/behaviours.md:87`). So the
                // PLUGIN-MCP-BROKEN arm is the documented triage, delivered
                // with the exact dialog (Toolbox > Tools > Add New Tool), and
                // the stdio prerequisite — "verify the required executable is
                // installed and reachable" (`:89`) — is a fact of the operator's
                // machine the tool cannot check without a registration to read.
                // No `mcp_entry_key`: there is no map key to name.
                id: "mcp-tools",
                shape: Shape::GuiHeld,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // Provider endpoints: every connection's endpoint — the
                // OpenAI-compatible inference endpoint ("Many use a base URL
                // ending in `/v1`", `msty/messages.md:23`), an external server
                // (Ollama `http://localhost:11434`, LM Studio
                // `http://localhost:1234/v1`, `:27`), a Msty Nexus connection
                // (`msty/behaviours.md:97`) or the Vibe CLI Proxy — is typed
                // into the app form and held in the app store, so there is no
                // `base_url` for the PROVIDER-ENDPOINT-DEAD detector to read:
                // this arm is the documented reachability rule and the dialog,
                // exactly the GUI report-only shape the class names for trae
                // (`RECOVERY-REMAINING-CLASSES.md` §5).
                id: "model-providers",
                shape: Shape::GuiHeld,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // Msty's session/state store: the desktop app's internal data
                // directory — "the desktop app has an app data directory and a
                // Lost & Found scan" (`msty/behaviours.md:29`) — or, on the web
                // app, the browser-held OPFS database ("saves data locally on
                // your browser", `:29`; `msty/messages.md:67`). The path is
                // unpublished (`msty/behaviours.md:117-119`), so the tool can
                // open neither and this is SESSION-DB-CORRUPT's report-only arm
                // with the client's own recovery named: Lost & Found's "Scan App
                // Data – searches the app's internal data directory"
                // (`msty/messages.md:70`). GuiHeld rather than Sqlite because a
                // shape claims what the tool can do with the bytes, and here it
                // cannot read any. No `db_error_code`: Msty's taxonomy names
                // none (`msty/status-codes.md`: the local services' status
                // codes are unpublished).
                id: "app-data",
                shape: Shape::GuiHeld,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // Msty's one-way state: Export Data produces a zip of all data
                // and restore is drag-and-drop that "will replace all existing
                // data" (`msty/messages.md:68`; `msty/behaviours.md:80`). That
                // is the STATE-LOSS irreversible set's msty entry
                // (`RECOVERY-REMAINING-CLASSES.md` §12): the tool reports it,
                // never triggers a restore, never deletes the store, never
                // prunes. No `retention_days`: the backup prompt interval is
                // documented as configurable with no published default
                // (`msty/behaviours.md:80`), so the report quotes "configurable,
                // default not published" rather than inventing a window.
                id: "export-restore",
                shape: Shape::GuiHeld,
                gate_installed: true,
                irreversible: true,
                ..Artifact::bare()
            },
        ],
        // No class may act without the operator's toggle: Msty documents no
        // recovery of its own over any artifact the tool can reach, so there is
        // no licence to inherit. (The verb's snapshot-first, re-validate-last
        // invariant is the runner's, not the client's.)
        self_heals: vec![],
        degrades_silently: vec![
            // The licensed install with zero working providers: nothing on disk
            // says a credential is missing, and the app shows a per-request
            // failure. The tool is the only alarm either surface has.
            FailureClass::CredentialInvalid,
            // A tool that does not connect, whose only evidence is the tool's
            // console inside the app (`msty/status-codes.md:37`).
            FailureClass::PluginMcpBroken,
            // A server that goes down breaks its models mid-session
            // (`msty/status-codes.md:39`) and nothing on disk marks the
            // endpoint. Decided offline against the dead-provider registry for
            // a custom endpoint whose host is in it, never from a live probe.
            FailureClass::ProviderEndpointDead,
            // The app-held store: corrupt, locked or orphaned, and visible only
            // through Lost & Found.
            FailureClass::SessionDbCorrupt,
            // The export/restore one-way state: irreversible, and the tool
            // never triggers it.
            FailureClass::StateLoss,
        ],
        // Nothing in the docs stops the client outright: a missing local
        // runtime takes the local models with it, a licence gate takes one
        // feature, a down server takes its models — none is a documented
        // startup crash. An empty `fatal` is a documentation fact, not an
        // optimism.
        fatal: vec![],
        unresearched: false,
    }
}

/// The Sidecar connection token's path, per platform.
///
/// `msty/messages.md:60` is the whole documented surface: "On Mac, this is
/// typically located at `~/Library/Application Support/MstySidecar`. On Windows,
/// it is usually found at `%APPDATA%\MstySidecar`." **No Linux path is
/// published**, and the behaviours doc repeats that the only published
/// directory is the Sidecar's (`msty/behaviours.md:117-119`), so the Linux
/// variant resolves to nothing rather than to a guessed `~/.config` or
/// `~/.local/share` tree — a guess plus a write is data loss (rule 33).
/// `%APPDATA%` resolves under the home the caller supplies, so no
/// machine-specific absolute path is written here (rule 54).
pub fn msty_sidecar_token_path(home: &str, macos: bool) -> String {
    if home.is_empty() {
        // An unconfigured home must not resolve to a relative path in the
        // working directory: a target with no home is not a target.
        return String::new();
    }
    if cfg!(windows) {
        home_path(home, "AppData/Roaming/MstySidecar/.token")
    } else if macos {
        home_path(home, "Library/Application Support/MstySidecar/.token")
    } else {
        String::new()
    }
}

/// The path on the host this binary was built for, which is what a real repair
/// runs against. A test drives the parameter form so every documented variant
/// is provable on whichever host compiles it.
pub fn msty_sidecar_token_path_here(home: &str) -> String {
    msty_sidecar_token_path(home, cfg!(target_os = "macos"))
}

/// The exhaustive rule-51 surface for Msty: every condition the docs record
/// that the tool cannot repair, plus the ones the docs do not publish but which
/// plainly follow, each with its exact action and destination.
///
/// The rows are in three groups, and the grouping is the two-vocabulary rule
/// made structural:
///
/// 1. **Entitlement, licence and platform gates** — Msty's own surfaces, each a
///    hard block whose destination is a screen, a portal or a policy owner.
/// 2. **Runtime blocks the client documents** — local services, unreachable
///    servers, the GUI-only install surface, the destructive restore, the
///    self-clearing windows named so the tool never benches or alarms them.
/// 3. **Provider relays** — the provider-vocabulary conditions Msty relays
///    verbatim, tagged [`MstySurface::ProviderRelay`]: the remedy is payload-,
///    parameter- or plan-side at the provider, and none is ever reported as a
///    client crash or benched as a client condition.
///
/// Rows whose evidence reads `undocumented` are inferred from what the docs do
/// establish and say so in their own text — an honest "not published" is a
/// finding, a borrowed citation is a fabrication.
pub const MSTY_HARD_BLOCKS: &[HardBlock] = &[
    // ----------------------------------------------- entitlement, licence, plan
    HardBlock {
        surface: MstySurface::Client,
        condition: "A provider type or option requires Aurum and the current \
                    licence cannot use it",
        action: "Choose a non-restricted provider type or option, or unlock the \
                 feature with an Aurum licence key; a restricted choice is \
                 marked in the app and is not an error. The tool changed \
                 nothing; the choice is a UI edit.",
        destination: "Settings > Model Providers > Add Provider (restricted \
                     choices are marked in the app)",
        evidence: "msty/status-codes.md:23; msty/messages.md:45",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "A licensed-only control is inactive because no key is entered",
        action: "Enter the Aurum licence key to unlock the paid features. The \
                 tool changed nothing; the key is entered through the app.",
        destination: "Settings > License and Access",
        evidence: "msty/status-codes.md:24; msty/messages.md:46",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "The licence needs billing, invoice or device-activation \
                    management",
        action: "Manage the yearly subscription or view invoices in the portal \
                 that owns the key — an `MSTY-` prefix routes to the Stripe \
                 Customer Portal, anything else to the Lemon Squeezy Customer \
                 Portal — and deactivate the device in the Msty Activation \
                 Management Portal before moving a licence to a new machine \
                 (licences bought on or before 21 Dec 2025 activate through \
                 Lemon Squeezy). The tool changed nothing.",
        destination: "the Stripe Customer Portal, the Lemon Squeezy Customer \
                     Portal, or the Msty Activation Management Portal — chosen \
                     by the key's prefix and purchase date",
        evidence: "msty/status-codes.md:25-26; msty/messages.md:47",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "The Remote Tools connector is unavailable on the current plan",
        action: "Upgrade the plan to gain Remote Tools, or use local models \
                 directly; a lower tier cannot open the connector and no local \
                 change re-enables it. The tool changed nothing.",
        destination: "the licence portal that owns the key (see the routing \
                     row), or local models through Settings > Model Providers",
        evidence: "msty/status-codes.md:30; msty/messages.md:51",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "An Enterprise feature is requested on the 3.x release line",
        action: "Stay on the 2.x line (latest supported Enterprise release \
                 2.9.11): Enterprise features are supported in Msty Studio 2.x \
                 only, and automatic 2.x to 3.x updates are disabled for \
                 Enterprise installs so the supported line is preserved — do \
                 not force the 3.x upgrade. The tool changed nothing.",
        destination: "the Enterprise install's own 2.x release line",
        evidence: "msty/status-codes.md:27; msty/messages.md:48-49",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "An org policy removed or restricted external online models",
        action: "Treat model unavailability as a policy state, not an error: an \
                 Enterprise admin can enable or disable external online models \
                 per team, allow a specific list, or allow none, and per-team \
                 policy overrides individual configuration. Ask the admin; no \
                 local change re-enables a removed model. The tool changed \
                 nothing.",
        destination: "the Enterprise admin's org policy (the 2.x Enterprise \
                     surfaces for teams, users, storage, sharing and audit)",
        evidence: "msty/behaviours.md:61",
    },
    // --------------------------------------- credential and browser surfaces
    HardBlock {
        surface: MstySurface::Client,
        condition: "The Sidecar connection token is missing, stale or rejected",
        action: "Create or restore the `.token` file in the Sidecar app-data \
                 directory (`echo -n $(openssl rand -hex 40) > \
                 <dir>/.token`), then restart Sidecar; the same token covers \
                 both local connections and tunneled remote ones. The tool \
                 changed nothing: it checks the file's presence and never \
                 writes it.",
        destination: "the Sidecar app-data directory — macOS \
                     ~/Library/Application Support/MstySidecar, Windows \
                     %APPDATA%\\MstySidecar (no Linux path is published), then \
                     a Sidecar restart",
        evidence: "msty/messages.md:60; msty/behaviours.md:99",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "The browser cannot reach Sidecar or Studio Desktop",
        action: "Disable the Brave shield for Msty Studio (an enabled shield \
                 blocks Studio connecting to Sidecar); Safari cannot reach \
                 Studio Desktop or Sidecar directly, so use the tunnel URL or \
                 Tailscale. The tool changed nothing.",
        destination: "the browser's shield settings, or the Settings > Remote \
                     Tools tunnel URL",
        evidence: "msty/messages.md:61",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "The Remote Tools connection URL no longer connects",
        action: "The copied URL carries the connection token and is itself a \
                 credential: re-copy it from Settings > Remote Tools, keep it \
                 out of screenshots and shared chats, and use Disable to stop \
                 accepting connections while a token is rotated. The tool \
                 changed nothing.",
        destination: "Settings > Remote Tools (desktop)",
        evidence: "msty/behaviours.md:51; msty/messages.md:58",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "Sidecar is not connected",
        action: "Relaunch Sidecar (`open -a MstySidecar`) and keep it running — \
                 it proxies between the Studio web app and the local or remote \
                 machine and those features stop without it; tunneling is an \
                 experimental feature. The tool changed nothing.",
        destination: "the Sidecar companion app",
        evidence: "msty/behaviours.md:53; msty/status-codes.md:51",
    },
    // ------------------------------------------- documented runtime blocks
    HardBlock {
        surface: MstySurface::Client,
        condition: "The Local AI or MLX service is stopped, or a local runtime \
                    or adapter is missing",
        action: "Start, stop, restart or update the service from Settings \
                 (health, endpoint and version are shown there), keep the \
                 models it loaded resident through per-model keep-alive, and \
                 follow Msty's own setup guidance for a missing runtime or \
                 adapter before starting the session. The tool changed \
                 nothing.",
        destination: "Settings > Local AI Service / MLX Service (desktop only — \
                     local-engine controls appear on desktop, so a missing \
                     control is a platform fact)",
        evidence: "msty/behaviours.md:49-50; msty/status-codes.md:38; \
                   msty/messages.md:73",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "An external model server is unreachable",
        action: "Start the server and point the connection at an address \
                 reachable from the machine running Msty (`localhost` means \
                 that machine): Ollama commonly http://localhost:11434, LM \
                 Studio commonly http://localhost:1234/v1. If model discovery \
                 is unavailable, add the custom model with the exact model ID \
                 the server recognizes. The tool changed nothing.",
        destination: "the server itself, then Settings > Model Providers > Add \
                     Provider (the external-server type: Ollama Remote, LM \
                     Studio, or OpenAI-compatible)",
        evidence: "msty/status-codes.md:39-40; msty/messages.md:26-28",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "Azure deployment names cannot be listed",
        action: "Type the deployment name as a custom model — Msty cannot fetch \
                 Azure deployment names, so Fetch Models will not list them. \
                 The tool changed nothing.",
        destination: "Settings > Model Providers > Add Provider > Add Custom \
                     Model (the deployment name as the model ID)",
        evidence: "msty/status-codes.md:41; msty/messages.md:24",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "An MCP tool does not connect",
        action: "Recheck the URL or command, the required values and the \
                 authentication; use the tool's console to inspect errors; for \
                 command-based servers verify the executable is installed and \
                 reachable on the desktop. Then add the server to a toolset \
                 selected in the conversation, on a model that supports tool \
                 calling — a successful connection does not guarantee the \
                 model calls it. The tool changed nothing: there is no \
                 registration file to repair.",
        destination: "Toolbox > Tools > Add New Tool (HTTP with server URL and \
                     auth, or STDIO / JSON with the server's command \
                     configuration), Test tool, Save; then the conversation's \
                     toolset",
        evidence: "msty/status-codes.md:37; msty/behaviours.md:87-89; \
                   msty/messages.md:37-39",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "Agent-mode session history is unavailable for the selected \
                    agent",
        action: "Resume by choosing the same agent on the Agent Mode start \
                 screen and opening View session > Recent Sessions; history is \
                 the agent's own, Msty only shows a notice when it is \
                 unavailable, and a session can be opened in a new \
                 conversation. The tool changed nothing.",
        destination: "the Agent Mode start screen > View session > Recent \
                     Sessions (the agent's own session store)",
        evidence: "msty/status-codes.md:42; msty/behaviours.md:78; \
                   msty/messages.md:71",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "The agent fixes its model at session start (Gemini CLI)",
        action: "Start a new session to use another model; that agent applies \
                 model selection at session start and the current session \
                 cannot switch. The tool changed nothing.",
        destination: "the Agent Mode start screen",
        evidence: "msty/messages.md:31",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "A per-model parameter change did not persist",
        action: "A conversation-level parameter change applies only to that \
                 conversation; choose Apply and Save as Model Default to store \
                 it for the model, or save a preset (the parameter menu \
                 supports JSON import and export, and a preset is the only \
                 portable parameter artifact — it carries no credentials). The \
                 tool changed nothing.",
        destination: "the conversation's parameter menu > Apply and Save as \
                     Model Default; the preset menu's JSON import/export",
        evidence: "msty/behaviours.md:24-25",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "A malformed environment set was replaced wholesale",
        action: "Export the current set first: restoring replaces existing \
                 environments with no validation message, merge or rollback, \
                 and the one base environment cannot be deleted. Values are \
                 hidden by default, so a screenshot is a credential leak. The \
                 tool changed nothing.",
        destination: "Settings > Environments > Export Environments (export \
                     before any restore; Make Active switches the active set)",
        evidence: "msty/behaviours.md:26-27; msty/messages.md:59",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "Web-app data was lost with the browser profile",
        action: "The web app saves data locally in the browser (an OPFS \
                 database), so clearing cache or browser data deletes it: back \
                 up with Export Data regularly, and if workspaces go missing \
                 run Lost & Found — Scan App Data or Scan Folder. The tool \
                 changed nothing.",
        destination: "Settings > Data Backups > Export Data; Settings > Lost & \
                     Found (Scan App Data / Scan Folder)",
        evidence: "msty/status-codes.md:44; msty/messages.md:67,70; \
                   msty/behaviours.md:29",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "A restore or Clear Data would destroy the current state",
        action: "Export first: restoring replaces all existing data and Clear \
                 Data cannot be undone. The tool never triggers a restore, \
                 never deletes this store and never prunes it — the \
                 destructive act is not the repair. No configuration change \
                 was made.",
        destination: "Settings > Data Backups (Export Data first, then the \
                     drag-and-drop restore)",
        evidence: "msty/status-codes.md:44; msty/messages.md:68",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "Log evidence is about to be destroyed",
        action: "Clearing the log display is temporary; clearing the log file \
                 permanently deletes its entries — clear the display for \
                 readability and keep the file while a failure is unexplained. \
                 Prompts and responses can be included in logs through \
                 `runtimeConfig.logging`, which is a data-handling decision \
                 before it is a debugging one. The tool changed nothing.",
        destination: "Settings > the log display versus the log file",
        evidence: "msty/messages.md:69; msty/behaviours.md:42",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "The client-side quota ceiling was hit",
        action: "`runtimeConfig.quotaManagement` (`tokensPerMinute`, \
                 `requestsPerDay`) enforces Msty's own ceiling per model \
                 before the provider is called. It is a client-imposed window, \
                 not a provider status: raise or clear the per-model setting, \
                 or wait for the window to roll — and never bench a provider \
                 account for it. The tool changed nothing; the setting edit is \
                 the operator's.",
        destination: "the model's Advanced Parameter / Provider Options JSON \
                     (`runtimeConfig.quotaManagement`)",
        evidence: "msty/behaviours.md:59-60",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "The default request timeout fired, or retries are exhausted",
        action: "`runtimeConfig.timeout` defaults to 60000 ms and \
                 `runtimeConfig.maxRetries` to 3 with no documented backoff \
                 policy, so a slow provider call fails after 60 seconds. Raise \
                 the timeout for the model, or move the model to a faster \
                 endpoint; streaming is on by default \
                 (`runtimeConfig.stream: true`) and per-model chunking and \
                 latency are tunable. The tool changed nothing.",
        destination: "the model's Advanced Parameter / Provider Options JSON \
                     (`runtimeConfig.timeout`, `runtimeConfig.maxRetries`)",
        evidence: "msty/behaviours.md:35-38",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "The Vibe CLI Proxy version or account does not match",
        action: "Available providers and models depend on the proxy version \
                 and the connected account: update the proxy and re-authorize \
                 the account (browser sign-in or device code), accepting the \
                 onboarding notice first. The proxy runs locally while \
                 requests go to their providers, so a provider rejection is \
                 the provider's answer, not the proxy's. The tool changed \
                 nothing.",
        destination: "the Vibe CLI Proxy service (start/stop, authentication, \
                     logs, port and network settings)",
        evidence: "msty/behaviours.md:52; msty/messages.md:29-30",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "The desktop app-data store is corrupt, locked or orphaned",
        action: "The desktop app's internal data directory has no published \
                 path and the web app holds the same state in the browser's \
                 OPFS database, so the tool can open neither: it reports and \
                 never repairs, rebuilds or deletes. Run the client's own \
                 recovery — Lost & Found, Scan App Data or Scan Folder — or \
                 restore the newest Export Data zip, which replaces \
                 everything, so make a fresh export first. No configuration \
                 change was made.",
        destination: "Settings > Lost & Found (Scan App Data / Scan Folder); \
                     Settings > Data Backups (Export Data)",
        evidence: "msty/behaviours.md:29; msty/status-codes.md:44; \
                   msty/README.md:10-13",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "A configured provider is invisible or absent from a \
                    workspace",
        action: "Turn Show in Model Selector back on for the connection, and \
                 copy or sync it to the workspace in use — providers belong to \
                 workspaces, so a connection present in one can be absent in \
                 another, and a hidden one is a routing dead end by choice, \
                 not an error. The tool changed nothing.",
        destination: "Settings > Model Providers > the connection's Show in \
                     Model Selector switch, and the workspace's provider list",
        evidence: "msty/behaviours.md:70-71",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "A workflow's environment variables are not active",
        action: "Make Active the environment that holds them. An active \
                 environment is a runtime switch rather than a config file, \
                 there is no OS-level env contract for Msty itself, and the \
                 platform documents no injection path for an out-of-process \
                 tool. The tool changed nothing.",
        destination: "Settings > Environments > Make Active",
        evidence: "msty/behaviours.md:26,100",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "A connected MCP tool is not called by the model",
        action: "No fix is due: a successful connection does not guarantee \
                 every request will use a tool, because the model chooses from \
                 the tools made available to it. Keep the server in a toolset \
                 selected in the conversation, on a model that supports tool \
                 calling, and design prompts that need the tool. The tool \
                 changed nothing.",
        destination: "the conversation's toolset selection and prompt (a model \
                     without tool support cannot use tools at all)",
        evidence: "msty/status-codes.md:43; msty/behaviours.md:88",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "A cached answer outlived the provider-side change",
        action: "Not a failure: `runtimeConfig.caching` (`tl` in seconds, \
                 default 3600) can serve a cached response after the \
                 provider's behaviour changed. Lower the TTL or disable \
                 caching while diagnosing. The tool changed nothing; the \
                 setting edit is the operator's.",
        destination: "the model's Provider Options JSON \
                     (`runtimeConfig.caching`)",
        evidence: "msty/behaviours.md:41",
    },
    // ------------------------------- undocumented, but plainly following
    HardBlock {
        surface: MstySurface::Client,
        condition: "Two Msty processes share one app-data store",
        action: "Not documented: Msty publishes no lock behaviour for its \
                 app-held store, and the local-service ports are configurable \
                 with no published defaults. If a second Studio or Sidecar \
                 instance is running against the same data directory, quit it \
                 before repairing anything; the tool never deletes a lock it \
                 did not create and never rebuilds a store it cannot read. No \
                 configuration change was made.",
        destination: "the second Studio/Sidecar process (quit it); the desktop \
                     app-data directory, whose path is unpublished",
        evidence: "undocumented — no lock behaviour is published for the \
                   app-held store (msty/behaviours.md:112-123)",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "The browser's OPFS storage for the web app is exhausted",
        action: "Not documented: the web app keeps its database in the \
                 browser's OPFS storage, so a full profile makes its writes \
                 fail and puts the data at risk. Free browser storage for the \
                 site, or export the data and continue in the desktop app. The \
                 tool changed nothing.",
        destination: "the browser's site-storage settings; then Settings > \
                     Data Backups > Export Data",
        evidence: "undocumented — OPFS is the documented web store \
                   (msty/behaviours.md:29; msty/messages.md:67)",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "A private or incognito window discarded the web state",
        action: "Not documented: a private window's OPFS does not survive the \
                 session, so Msty web data opened there is gone at close. Use \
                 a normal browser profile and keep Export Data backups. The \
                 tool changed nothing.",
        destination: "a normal browser profile; Settings > Data Backups > \
                     Export Data",
        evidence: "undocumented — browser-local storage is documented \
                   (msty/messages.md:67), the private-window case is not",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "An export zip is truncated or malformed",
        action: "Not documented: a restore replaces everything, so restoring \
                 from a partial zip would replace good data with a broken \
                 set. Verify the zip before restoring and keep the previous \
                 export until the new one is proven. The tool changed nothing \
                 and never restores.",
        destination: "Settings > Data Backups (keep the previous export; \
                     restore only a verified zip)",
        evidence: "undocumented — restore-replaces-everything is documented \
                   (msty/messages.md:68), zip integrity is not",
    },
    HardBlock {
        surface: MstySurface::Client,
        condition: "A preset or advanced-JSON import is malformed",
        action: "The preset menu and the advanced-parameter JSON are the only \
                 file-shaped import surfaces Msty publishes, and an \
                 unsupported option is either ignored or rejected upstream — \
                 so a typo can vanish instead of failing loudly. Validate the \
                 JSON before importing and keep to options the model \
                 supports. The tool changed nothing.",
        destination: "the parameter menu's JSON import/export; the model's \
                     Advanced Parameter / Provider Options JSON",
        evidence: "msty/behaviours.md:25,28; msty/status-codes.md:36",
    },
    // ------------------------------------- provider relays: status vocabulary
    HardBlock {
        surface: MstySurface::ProviderRelay,
        condition: "An advanced or provider option the model does not support",
        action: "The provider rejects the request, or silently ignores the \
                 option — Msty's own statement is that an unsupported option \
                 can cause the provider to reject it. Remove the option from \
                 the model's advanced JSON after checking the provider's own \
                 supported settings. The tool changed nothing; the edit is the \
                 operator's.",
        destination: "the provider's own documented limits; the model's \
                     Advanced Parameter / Provider Options JSON",
        evidence: "msty/status-codes.md:36; msty/behaviours.md:28,102",
    },
    HardBlock {
        surface: MstySurface::ProviderRelay,
        condition: "Payload limit: more images than allowed, or an image too \
                    large",
        action: "The provider answers with its own status and text, relayed \
                 by Msty unchanged. Shrink the payload — fewer images, smaller \
                 files — and resend; a wait does not clear a payload \
                 rejection, and it is not an account condition. The tool \
                 changed nothing.",
        destination: "the provider's own payload limits; the conversation's \
                     attachments",
        evidence: "relayed-verbatim contract: msty/messages.md:15-16; the \
                   limits are the provider's (rust/docs/providers/<FAMILY>/)",
    },
    HardBlock {
        surface: MstySurface::ProviderRelay,
        condition: "Prompt or context overflow past the model's window",
        action: "The provider rejects a request past the model's context \
                 window. Shorten the prompt, or raise the model's \
                 `contextConfig` only up to what the model actually supports \
                 — an oversized window is itself an unsupported option. The \
                 tool changed nothing.",
        destination: "the provider's model card; the model's `contextConfig` \
                     in Advanced Parameter / Provider Options JSON",
        evidence: "relayed-verbatim contract: msty/messages.md:15-16",
    },
    HardBlock {
        surface: MstySurface::ProviderRelay,
        condition: "A malformed attachment encoding (for example invalid \
                    base64)",
        action: "The provider rejects the malformed payload; re-encode the \
                 attachment at the caller and resend. The tool changed \
                 nothing.",
        destination: "the caller's attachment encoder; the provider's \
                     encoding rules",
        evidence: "relayed-verbatim contract: msty/messages.md:15-16",
    },
    HardBlock {
        surface: MstySurface::ProviderRelay,
        condition: "A model is not enabled on the account, or is not available \
                    on the plan",
        action: "The provider refuses a model the account cannot serve. This \
                 is the provider's plan surface: enable the model or change \
                 plan there. The tool never benches an account for it and \
                 never reports it as a client crash. No configuration change \
                 was made.",
        destination: "the provider's own console (model access and plan)",
        evidence: "relayed-verbatim contract: msty/messages.md:15-16; see \
                   rust/docs/providers/<FAMILY>/status-codes.md",
    },
    HardBlock {
        surface: MstySurface::ProviderRelay,
        condition: "A content moderation refusal",
        action: "The provider refuses on safety grounds; revise the content \
                 and resend. It is neither an account condition nor a client \
                 fault, and no retry cadence clears it. The tool changed \
                 nothing.",
        destination: "the provider's usage policy; the conversation's content",
        evidence: "relayed-verbatim contract: msty/messages.md:15-16",
    },
    HardBlock {
        surface: MstySurface::ProviderRelay,
        condition: "A provider-side rate limit, spend or quota block",
        action: "Msty publishes no mapping of a 429 or 402 to a UI message — \
                 the provider's own status carries it. A spend-limit 429 (no \
                 honoured retry-after) does not clear with a wait: raise the \
                 limit at the provider. A throttle with a honoured \
                 retry-after does clear, and is the provider's to report. The \
                 tool never benches an account and never interrupts the \
                 calling session. No configuration change was made.",
        destination: "the provider's own billing and limits surface; see \
                     rust/docs/providers/<FAMILY>/status-codes.md",
        evidence: "msty/behaviours.md:60; msty/status-codes.md:60-63",
    },
    HardBlock {
        surface: MstySurface::ProviderRelay,
        condition: "An invalid or revoked provider key",
        action: "The provider answers 401 or 403 and Msty relays it. Re-enter \
                 the key through the provider connection — Msty supplies none \
                 of its own, and rotation is a UI edit of the existing \
                 connection that preserves its model selection. The tool \
                 changed nothing.",
        destination: "Settings > Model Providers > the connection (Manage a \
                     connection: update credentials, change the selected \
                     models, or refresh the provider list)",
        evidence: "msty/behaviours.md:67-68; msty/messages.md:22",
    },
    HardBlock {
        surface: MstySurface::ProviderRelay,
        condition: "A provider-native tool unsupported on the model",
        action: "OpenAI Web Search and Code Interpreter, Anthropic Web Search, \
                 Web Fetch and Code Execution, Gemini URL Context, xAI web \
                 search and Groq Browser Search are selected per model in the \
                 advanced JSON and fail under the provider's own rules. \
                 Remove the tool or switch model. The tool changed nothing.",
        destination: "the model's Provider Options JSON (`toolConfig` and the \
                     provider-native tool settings); the provider's own tool \
                     documentation",
        evidence: "msty/behaviours.md:102",
    },
];

/// The operator-action text a finding on one of this adapter's named artifacts
/// reports.
///
/// The class-level template lives in `mcp::operator_action`; this is the
/// per-client destination the design asks each adapter to supply ("each below
/// names the per-client destination the docs give, to replace the generic
/// tail", `RECOVERY-REMAINING-CLASSES.md` §1). The coordinator wires it behind
/// a client-and-artifact-scoped override — the signature is in the handoff
/// note — so an Msty finding is never answered with the generic sentence when
/// the dialog is documented. An id this adapter does not own answers `None`:
/// the caller keeps the class-level text rather than inventing one.
pub fn msty_operator_action(artifact_id: &str) -> Option<&'static str> {
    match artifact_id {
        "sidecar-token" => Some(
            "Operator action required — Msty: the Sidecar connection token is \
             missing, empty or unreadable. The one documented on-disk \
             credential is the `.token` file in the Sidecar app-data directory \
             (macOS ~/Library/Application Support/MstySidecar, Windows \
             %APPDATA%\\MstySidecar; no Linux path is published). Create or \
             restore it — echo -n $(openssl rand -hex 40) > <dir>/.token — then \
             restart Sidecar; the same token covers local and tunneled \
             connections. No configuration change was made.",
        ),
        "provider-keys" => Some(
            "Operator action required — Msty: a provider credential is missing \
             or rejected, and Msty supplies none of its own — API access and \
             billing are managed by the provider, and an Msty license does not \
             supply a provider API key or include its usage charges. Every \
             connection holds its own key in the app store, with no published \
             file for the tool to read. Re-enter it through Settings > Model \
             Providers > the connection (Manage a connection: update \
             credentials, change the selected models, or refresh the provider \
             list). No configuration change was made.",
        ),
        "mcp-tools" => Some(
            "Operator action required — Msty: an MCP server does not connect, \
             and MCP registrations are stored in the app, not in a file the \
             tool can repair. Recheck the URL or command, the required values \
             and the authentication; use the tool's console to inspect errors; \
             for command-based servers verify the executable is installed and \
             reachable. Open Toolbox > Tools > Add New Tool (HTTP with server \
             URL and auth, or STDIO / JSON with the server's command \
             configuration), Test tool, Save, then add the server to a toolset \
             selected in the conversation, on a model that supports tool \
             calling. No configuration change was made.",
        ),
        "model-providers" => Some(
            "Operator action required — Msty: an external model server is \
             unreachable, or a configured endpoint is one the offline \
             dead-provider registry condemns. The server must remain running \
             and reachable while you use its models, and localhost means the \
             machine running Msty (Ollama commonly http://localhost:11434, LM \
             Studio commonly http://localhost:1234/v1). Start or repoint the \
             server, or edit the connection under Settings > Model Providers > \
             Add Provider (OpenAI-compatible: inference endpoint plus API key, \
             then Fetch Models or Add Custom Model with the exact model ID). \
             A provider status Msty relays is the provider's own vocabulary, \
             not a client crash. No configuration change was made.",
        ),
        "app-data" => Some(
            "Operator action required — Msty: the app-held session store is \
             corrupt, locked or orphaned — the desktop app's internal data \
             directory has no published path and the web app holds the same \
             state in the browser's OPFS database, so the tool can open \
             neither and never repairs, rebuilds or deletes it. The client's \
             own recovery is Settings > Lost & Found (Scan App Data or Scan \
             Folder); a restore from Settings > Data Backups replaces \
             everything, so make a fresh export first. No configuration change \
             was made.",
        ),
        "export-restore" => Some(
            "Operator action required — Msty: this state is one-way — Export \
             Data produces a zip of all data and restoring it replaces all \
             existing data, and Clear Data cannot be undone. Export before \
             restoring (Settings > Data Backups; Settings > Workspaces > \
             Environments > Export Environments, because restoring \
             environments replaces the set) and keep the zip. The tool never \
             deletes this store, never triggers a restore and never prunes \
             it. No configuration change was made.",
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recovery::adapters::shape_is_parseable;
    use crate::recovery::classify::{Probe, classify_with};

    /// The artifact this adapter names, by id.
    fn artifact<'a>(adapter: &'a Adapter, id: &str) -> &'a Artifact {
        adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == id)
            .expect(id)
    }

    /// Every documented surface is named, and the client is not an
    /// unresearched stub: the corpus documents Msty's behaviour (301 doc
    /// lines), so this record carries facts rather than a guess.
    #[test]
    fn the_adapter_names_the_documented_surfaces() {
        let adapter = msty("/tmp/msty-test-home");
        assert_eq!(adapter.slug, "msty");
        assert_eq!(adapter.display, "Msty");
        assert!(
            !adapter.unresearched,
            "its behaviour is documented, so it is not an unresearched stub"
        );
        let ids: Vec<&str> = adapter.artifacts.iter().map(|a| a.id).collect();
        for expected in [
            "sidecar-token",
            "provider-keys",
            "mcp-tools",
            "model-providers",
            "app-data",
            "export-restore",
        ] {
            assert!(
                ids.contains(&expected),
                "{expected} is a documented surface"
            );
        }
    }

    /// The verb ceiling is report-only: no artifact is text-shaped, so there is
    /// no restore, reset, prune or rewrite to run. The revert that breaks this
    /// test: an agent declares a `Json` shape for the app-held store so a verb
    /// has "something to repair", and the tool starts writing a file Msty
    /// never published.
    #[test]
    fn the_verb_ceiling_is_report_only() {
        let adapter = msty("/tmp/msty-test-home");
        assert!(
            adapter.self_heals.is_empty(),
            "Msty documents no recovery of its own over a reachable artifact, \
             so the automatic verb has no licence here"
        );
        for artifact in &adapter.artifacts {
            assert!(
                !shape_is_parseable(artifact.shape),
                "{} is not a shape the tool may parse and round-trip",
                artifact.id
            );
            assert!(
                !artifact.resets_to_empty,
                "{} documents no reset-to-empty recovery",
                artifact.id
            );
        }
    }

    /// The Sidecar token resolves exactly where the docs publish a directory:
    /// macOS `~/Library/Application Support/MstySidecar`, Windows
    /// `%APPDATA%\MstySidecar`, and **nothing on Linux** — an unpublished
    /// platform names nothing rather than a guessed tree (rule 33). The revert
    /// that breaks this test: a Linux variant is guessed into `~/.config` so
    /// the detector has a path to read.
    #[test]
    fn the_sidecar_token_resolves_only_where_the_docs_publish_a_path() {
        let separator = std::path::MAIN_SEPARATOR;
        let home = "/tmp/msty-test-home";
        let macos = msty_sidecar_token_path(home, true);
        let other = msty_sidecar_token_path(home, false);
        let here = msty_sidecar_token_path_here(home);
        let windows_variant =
            format!("AppData{separator}Roaming{separator}MstySidecar{separator}.token");
        let macos_variant =
            format!("Library{separator}Application Support{separator}MstySidecar{separator}.token");
        if cfg!(windows) {
            // On a Windows host the cfg branch inside wins for every input:
            // %APPDATA% is the published Windows variant.
            assert!(macos.ends_with(&windows_variant), "{macos}");
            assert!(other.ends_with(&windows_variant), "{other}");
        } else {
            assert!(
                macos.ends_with(&macos_variant),
                "the macOS variant: {macos}"
            );
            assert!(
                other.is_empty(),
                "no Linux path is published, so none is guessed: {other}"
            );
            assert!(here.ends_with(&macos_variant) || here.is_empty(), "{here}");
        }
        assert!(
            msty_sidecar_token_path("", true).is_empty(),
            "an empty home is no target, not a relative path in the working \
             directory"
        );
    }

    /// The classes declared are exactly the ones the docs license — and the
    /// ones left off stay off. The revert that breaks this test: an agent adds
    /// `ProviderQuotaExhausted` because Msty has a `quotaManagement` setting,
    /// and the tool starts telling the operator to change a provider account
    /// for the client's own window.
    #[test]
    fn the_documented_classes_are_the_only_ones_claimed() {
        let adapter = msty("/tmp/msty-test-home");
        let claimed = adapter.degrades_silently.clone();
        for expected in [
            FailureClass::CredentialInvalid,
            FailureClass::PluginMcpBroken,
            FailureClass::ProviderEndpointDead,
            FailureClass::SessionDbCorrupt,
            FailureClass::StateLoss,
        ] {
            assert!(claimed.contains(&expected), "{expected} is documented");
        }
        assert_eq!(claimed.len(), 5, "no undocumented class rides along");
        assert!(
            adapter.fatal.is_empty(),
            "nothing Msty documents stops the client outright"
        );
        assert!(
            !claimed.contains(&FailureClass::ProviderQuotaExhausted),
            "quotaManagement is a client-side window and provider 402/429s are \
             relayed provider text: neither is this client's account bench"
        );
    }

    /// Every class the module doc names as deliberately unclaimed is absent
    /// from the artifact data too: no backups, schema, lock, relocation, env
    /// rows, trust classes or retention window is declared, because the docs
    /// publish none of them for Msty. The revert that breaks this test: an
    /// agent adds a `Backups` record so the restore verb has something to
    /// restore from.
    #[test]
    fn no_unlicensed_class_is_claimed() {
        let adapter = msty("/tmp/msty-test-home");
        for artifact in &adapter.artifacts {
            assert!(artifact.backups.is_none(), "{}: no backup set", artifact.id);
            assert!(
                artifact.schema.is_none(),
                "{}: no schema facts",
                artifact.id
            );
            assert!(artifact.lock_name.is_none(), "{}: no lock", artifact.id);
            assert!(
                artifact.relocation_vars.is_empty(),
                "{}: no relocation variable",
                artifact.id
            );
            assert!(artifact.env_rows.is_empty(), "{}: no env rows", artifact.id);
            assert!(
                artifact.trust_classes.is_empty(),
                "{}: approvals are the agent's, not Msty's trust store",
                artifact.id
            );
            assert!(
                artifact.trust_fingerprint_key.is_none(),
                "{}: no transport fingerprint",
                artifact.id
            );
            assert!(
                artifact.mcp_entry_key.is_none(),
                "{}: MCP registrations are app-held, so there is no map key",
                artifact.id
            );
            assert!(
                artifact.retention_days.is_none(),
                "{}: no retention window is published",
                artifact.id
            );
        }
    }

    /// The tool's own detector, over the adapter's own artifact: an empty
    /// `.token` is cline's documented "logged out" shape (CREDENTIAL-INVALID),
    /// a present token is healthy, and a relayed 401/403 is the recorded arm's
    /// evidence — the client's store checked against the provider's own
    /// answer. The artifact is built through the parameter form so the test
    /// holds on every host, including the Linux build box where the adapter's
    /// own sidecar path is (documentedly) empty. The revert that breaks this
    /// test: the artifact drops `credential_keys`, or a repair is added that
    /// writes a token into the file.
    #[test]
    fn the_sidecar_token_is_the_one_credential_the_tool_can_check() {
        let dir = tempfile::tempdir().expect("temp dir");
        let home = dir.path().to_string_lossy().into_owned();
        let token = Artifact {
            id: "sidecar-token",
            path: msty_sidecar_token_path(&home, true),
            shape: Shape::SecretStore,
            gate_installed: true,
            credential_keys: &[".token"],
            ..Artifact::bare()
        };
        assert!(
            !token.path.is_empty(),
            "the documented macOS variant resolves on every host"
        );
        let parent = std::path::Path::new(&token.path).parent().expect("parent");
        std::fs::create_dir_all(parent).expect("dir");
        std::fs::write(&token.path, b"").expect("write empty token");
        assert_eq!(
            classify_with(&token, &home, &Probe::bare()),
            Some(FailureClass::CredentialInvalid),
            "an empty store is indistinguishable from being logged out"
        );
        std::fs::write(&token.path, b"a-non-empty-token").expect("write token");
        assert_eq!(
            classify_with(&token, &home, &Probe::bare()),
            None,
            "a present token is not a finding, and the tool never writes one"
        );
        let denied = Probe {
            recorded: Some(crate::recovery::classify::Recorded::status(401)),
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(&token, &home, &denied),
            Some(FailureClass::CredentialInvalid),
            "a relayed 401 is recorded evidence for the client's own store"
        );
    }

    /// The GUI-held surfaces have no detector that can read them, so with no
    /// recorded evidence they classify to `None` — which is precisely why
    /// their report is the dialog row rather than a parse. The revert that
    /// breaks this test: an agent gives one of them a `Json` shape so a
    /// detector fires, and the tool reports a corruption it invented.
    #[test]
    fn the_gui_held_surfaces_have_no_detector_to_fire() {
        let adapter = msty("/tmp/msty-test-home");
        for id in [
            "provider-keys",
            "mcp-tools",
            "model-providers",
            "app-data",
            "export-restore",
        ] {
            let artifact = artifact(&adapter, id);
            assert_eq!(artifact.shape, Shape::GuiHeld, "{id} is app-held");
            assert_eq!(
                classify_with(artifact, "/tmp/msty-test-home", &Probe::bare()),
                None,
                "{id} reports through its dialog, not through a parser"
            );
        }
    }

    /// The two vocabularies, encoded as a test over the shared classifier's
    /// recorded arm: a recorded 404 is PROVIDER-ENDPOINT-DEAD and a recorded
    /// 401/403 never is, because folding auth into the endpoint branch is what
    /// would tell the operator to repoint a config when the key is the defect.
    /// The revert that breaks this test: relaxing the endpoint detector's
    /// status test to any 4xx.
    #[test]
    fn a_recorded_404_is_the_endpoint_class_and_a_401_never_is() {
        let adapter = msty("/tmp/msty-test-home");
        let providers = artifact(&adapter, "model-providers");
        let not_found = Probe {
            recorded: Some(crate::recovery::classify::Recorded::status(404)),
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(providers, "/tmp/msty-test-home", &not_found),
            Some(FailureClass::ProviderEndpointDead),
            "a 404 with no auth marker is the endpoint the provider no longer \
             serves — report it, never rewrite a correct config for it"
        );
        let denied = Probe {
            recorded: Some(crate::recovery::classify::Recorded::status(403)),
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(providers, "/tmp/msty-test-home", &denied),
            Some(FailureClass::CredentialInvalid),
            "a 403 is recorded account evidence, never endpoint evidence; it \
             does not require this artifact to be a credential store"
        );
    }

    /// The app-held store and the one-way state are reported and never
    /// written: no path is published for either, so nothing can be opened,
    /// repaired or pruned, and the irreversible flag rides on the restore so
    /// the report says the destructive act is not the repair. The revert that
    /// breaks this test: an agent drops `irreversible`, and the STATE-LOSS
    /// report reads as a prune candidate.
    #[test]
    fn the_app_store_and_the_one_way_state_are_never_written() {
        let adapter = msty("/tmp/msty-test-home");
        let app_data = artifact(&adapter, "app-data");
        assert!(app_data.path.is_empty(), "no desktop path is published");
        assert!(
            app_data.db_error_code.is_none(),
            "Msty's taxonomy names no data-inconsistency code"
        );
        let restore = artifact(&adapter, "export-restore");
        assert!(
            restore.irreversible,
            "restoring replaces all existing data: the tool never triggers it"
        );
        let action = msty_operator_action("app-data").expect("app-data action");
        assert!(action.contains("Lost & Found"), "{action}");
        assert!(
            action.contains("No configuration change was made."),
            "{action}"
        );
    }

    /// Rule 51 over the whole table: every row names its destination and ends
    /// with the no-change fact, so no documented condition is reported with
    /// none. The revert that breaks this test: a row is added with an empty
    /// destination, or a bare failure with no route out.
    #[test]
    fn every_hard_block_names_its_destination_and_says_the_tool_changed_nothing() {
        assert!(
            MSTY_HARD_BLOCKS.len() >= 30,
            "the enumeration is exhaustive, not a sample: {} rows",
            MSTY_HARD_BLOCKS.len()
        );
        for row in MSTY_HARD_BLOCKS {
            assert!(!row.condition.is_empty(), "a condition is named");
            assert!(!row.action.is_empty(), "an action is named: {row:?}");
            assert!(
                !row.destination.is_empty(),
                "{} has no destination",
                row.condition
            );
            assert!(
                row.says_the_tool_changed_nothing(),
                "{} never reads as a bare failure",
                row.condition
            );
            assert!(
                row.evidence.starts_with("msty/")
                    || row.evidence.starts_with("relayed-verbatim")
                    || row.evidence.starts_with("undocumented"),
                "{} cites its evidence: {}",
                row.condition,
                row.evidence
            );
        }
    }

    /// The two vocabularies, encoded as a test so a future edit cannot mix
    /// them: a relayed provider status keeps the provider vocabulary — its
    /// remedy names the provider — and never becomes a client crash, and the
    /// client rows stay client rows. The revert that breaks this test: a
    /// relay row's destination is rewritten to name a client config file, and
    /// the operator is sent to repair Msty for the provider's answer.
    #[test]
    fn a_relayed_provider_status_keeps_the_provider_vocabulary() {
        let relays: Vec<&HardBlock> = MSTY_HARD_BLOCKS
            .iter()
            .filter(|row| row.surface == MstySurface::ProviderRelay)
            .collect();
        let clients: Vec<&HardBlock> = MSTY_HARD_BLOCKS
            .iter()
            .filter(|row| row.surface == MstySurface::Client)
            .collect();
        assert!(
            !relays.is_empty() && !clients.is_empty(),
            "the table covers both vocabularies, and neither masquerades as \
             the other"
        );
        for row in relays {
            assert!(
                row.destination.to_ascii_lowercase().contains("provider"),
                "a relayed status names the provider's remedy: {}",
                row.destination
            );
        }
    }

    /// A row that is not documented says so in its own text, and a documented
    /// row never does: an honest "not published" is a finding, a borrowed
    /// citation is a fabrication. The revert that breaks this test: an
    /// undocumented row is given a doc citation it does not have.
    #[test]
    fn every_undocumented_row_says_it_is_undocumented() {
        for row in MSTY_HARD_BLOCKS {
            if row.evidence.starts_with("undocumented") {
                assert!(
                    row.action.contains("Not documented"),
                    "{} is inferred, and says so",
                    row.condition
                );
            } else {
                assert!(
                    !row.action.contains("Not documented"),
                    "{} is documented and must not hide behind the caveat",
                    row.condition
                );
            }
        }
    }

    /// Every artifact's finding reaches a report that names the client's own
    /// destination — the dialog, screen, file or portal the docs publish. The
    /// revert that breaks this test: a new artifact is added without its
    /// operator-action row, and its findings fall back to the generic
    /// sentence.
    #[test]
    fn every_artifact_has_an_operator_action_that_names_its_dialog() {
        for (id, fragment) in [
            ("sidecar-token", "MstySidecar"),
            ("provider-keys", "Model Providers"),
            ("mcp-tools", "Toolbox > Tools"),
            ("model-providers", "Model Providers"),
            ("app-data", "Lost & Found"),
            ("export-restore", "Export Data"),
        ] {
            let action = msty_operator_action(id).unwrap_or_else(|| panic!("{id}"));
            assert!(
                action.contains(fragment),
                "{id} must name its dialog: {action}"
            );
            assert!(
                action.ends_with("No configuration change was made."),
                "{id} closes with the no-change fact: {action}"
            );
        }
        assert!(
            msty_operator_action("config").is_none(),
            "an artifact this adapter does not own keeps the class-level text"
        );
    }
}
