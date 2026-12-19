//! kiro.rs — Kiro (AWS): the account-gated IDE/CLI whose only published
//! failure vocabulary is exit codes and `/mcp` state rows.
//!
//! Kiro is closed source and account-gated: model inference is a fixed catalog
//! served from AWS with **no provider configuration anywhere in the product** —
//! no base URL, no provider key, no custom model (`kiro/behaviours.md:22-24`,
//! `:40-45`). Two consequences shape this record.
//!
//! 1. **The provider half of the two-vocabulary rule arrives here without a
//!    status code.** Kiro publishes no HTTP status table for any endpoint it
//!    serves (`kiro/status-codes.md:109-112`, `kiro/behaviours.md:135`), so the
//!    account-side blocks — credits, plan, the org approved list, API-key
//!    generation — are *named* conditions with an exact action and destination,
//!    never inferred from a status the corpus does not publish. A client
//!    failure is never phrased as though the operator needed to buy a
//!    subscription, and a Kiro-side limit is never phrased as a client crash.
//! 2. **The software half is unusually well documented** — an exit-code table,
//!    hook exit codes, `/mcp` state rows and a settings repair procedure — and
//!    every one of them is transcribed below, either as an artifact's class
//!    evidence or as a row in [`CONDITIONS`].
//!
//! Nothing below is observed: all four docs record that no live run was
//! performed from the research host (`kiro/status-codes.md:115-116`,
//! `kiro/messages.md:73-74`, `kiro/behaviours.md:140-141`), so every fact here
//! is transcription, cited to `rust/docs/software/kiro/{README,behaviours,
//! messages,status-codes}.md` (verified 2026-12-13/14 against a kiro.dev footer
//! dated 20 November 2026).
//!
//! ## What the tool may repair
//!
//! Nothing, automatically. Kiro documents no automatic fallback for a corrupt
//! `cli.json` ("behaviour on corruption is not otherwise specified";
//! `kiro/behaviours.md:68`, `:138-139`), no client-owned backup set, no
//! stale-lock recovery, and the one migration the client performs itself — the
//! V2→V3 agent upgrade — is licensed by the notice's own precondition: the
//! notice appears at a V3 launch *while `chat.enableAutoAgentUpgrade` is
//! false* (`kiro/messages.md:65`), so the launches that upgrade agents are the
//! ones where it is on. Every class this record names is therefore
//! detect-and-report, with the operator's exact action and destination per
//! condition (rule 51).
//!
//! ## The account-side hard blocks, named (rule 51)
//!
//! Kiro is AWS-backed, so more of its hard blocks are account-side than for a
//! BYOK client. None is cleared by editing a file, and each names its route:
//!
//! 1. **Credits or plan limit** — usage is billed in credits against a
//!    multiplier with plan tiers Free/Pro/Pro+/Pro Max/Power
//!    (`kiro/behaviours.md:123`). *Action:* top up add-on credits or change
//!    plan. *Destination:* the billing page (`kiro.dev/docs/billing`,
//!    `/docs/billing/add-on-credits`). The tool never places a call to test a
//!    quota, because Kiro publishes no status that would make one meaningful.
//! 2. **A model the org has not enabled** — admins hold a *Manage approved
//!    list*, and certain models (Claude Fable 5.x, Amazon Ergo on EU profiles)
//!    require org enablement (`kiro/behaviours.md:125`, `:98-99`). *Action:* an
//!    admin adds the model. *Destination:* the Kiro console admin's approved
//!    list. A model can be unavailable by policy rather than by plan.
//! 3. **API-key generation turned off** — "By default, the ability to generate
//!    API keys is turned off" (`kiro/behaviours.md:128`), gated by
//!    `apikey_create` in the Enterprise Management (KGL) policy
//!    (`:127`). *Action:* an admin toggles **Enable users to generate API
//!    keys**, or adds an `apikey_create` rule. *Destination:* the Kiro console
//!    (admin) / the KGL policy published from the AWS console. That key
//!    authenticates *to Kiro*, not to a provider (`kiro/behaviours.md:42-43`).
//! 4. **The org has not granted the server** — `Not granted by your
//!    organization`, and "Kiro does not re-check on its own"
//!    (`kiro/status-codes.md:80`, `kiro/messages.md:37`). *Action:* ask the
//!    admin, then press **Check access again**. *Destination:* the org admin
//!    (the console's MCP governance) and that IDE row.
//! 5. **The authorization server rejected the client secret** — `Stored client
//!    secret refused` (`kiro/status-codes.md:77`). *Action:* replace it, or
//!    verify the client ID/secret pair with the server owner. *Destination:*
//!    the server owner / the authorization server's client registration.
//! 6. **Enterprise sign-in with no IdP** — `No identity provider is available
//!    for enterprise sign-in.` (`kiro/status-codes.md:81`). *Action:* set up
//!    the org IdP, or move the server's `oauth.mode` off `enterprise`.
//!    *Destination:* `kiro-cli mcp idp setup` / the declaring file.
//! 7. **OAuth issuer mismatch** — discovery aborts on a character-for-character
//!    mismatch and "Do not add client-side normalization or bypasses"
//!    (`kiro/status-codes.md:101`). *Action:* fix the metadata at its source.
//!    *Destination:* the authorization server's metadata.
//! 8. **A model with no fallback that is unavailable** — "ends the turn with
//!    an error", and an API-key session cannot read or save fallback settings
//!    at all (`kiro/messages.md:62,64`). *Action:* set `/model fallback` in an
//!    interactive session. *Destination:* `/model fallback` — automation has
//!    none, by design.
//! 9. **A registry-managed server** — `--oauth-mode`, `--oauth-client-id` and
//!    `--oauth-issuer` are refused for it (`kiro/behaviours.md:126`).
//!    *Action:* let the org registry manage that server. *Destination:* the
//!    org's MCP registry (IAM Identity Center teams).
//! 10. **The sandbox floor and the firewall** — "An active global policy is
//!     the floor; a project can turn it on or tighten it, but cannot weaken
//!     it" (`kiro/behaviours.md:56`), and the network allowlist is documented,
//!     not inferable (`:117`). *Action:* change the global policy or the
//!     host's proxy/allowlist. *Destination:* the global
//!     `~/.kiro/settings/sandbox.json` and `/docs/privacy-and-security/
//!     firewalls`.
//!
//! ## Documented conditions that clear themselves
//!
//! Named so the tool does not bench or alarm them: `connecting` is a wait
//! (`kiro/status-codes.md:72`); `disabled: true` is the operator's own toggle
//! and never a finding (`:83`); a PreToolUse hook's exit 2 is the veto working
//! as designed, its stderr going to the LLM (`:62`); a *blocking* permission
//! decision is still exit 0 — only invalid rules or failed examples produce
//! exit 1 (`:53`, `kiro/behaviours.md:72`); a hot-reload edit "takes effect at
//! the next idle boundary", so an edit that seems ignored is only pending
//! (`kiro/behaviours.md:62`); and a stalled stream is warned at 60 s and
//! cancelled at 300 s — a client-side timeout, not a provider error
//! (`:79-80`).
//!
//! ## Documented failures with no registry class today
//!
//! Enumerated for the coordinator, because rule 51 is not satisfied by
//! silence: hook failures outside 0/2 are a warning with no hook class
//! (`kiro/status-codes.md:63`); the exit-4 *mode* case names no class (an
//! operator input error, not drift — only the V2-format agent is drift);
//! a settings value that is "rejected and not saved" has no settings-file arm
//! of `ENV-CONFIG-INVALID` (`kiro/behaviours.md:69` — the detector is
//! env-only); `KIRO_DEFAULT_SETTINGS`' silent ignore has no `EnvKind` that
//! transcribes it (`:53`); a model that is EOL, Experimental or not on the
//! approved list has no catalog-side class; and the session store is named
//! only as "sessions and agent state" under the Kiro home (`:52`) with
//! neither a path nor a format, so `SESSION-DB-CORRUPT` is a named gap —
//! a guess plus a write would be data loss.

use crate::recovery::adapters::{Adapter, Artifact, Shape, home_path};
use crate::recovery::registry::FailureClass;

/// `~/.kiro/settings/cli.json`, the global CLI settings file.
///
/// The same relative path on Linux, macOS and Windows (`kiro/README.md`, the
/// config-path row: `~/.kiro/settings/` and `%USERPROFILE%\.kiro\settings\`
/// are the same tree once the caller supplies the platform's resolved home),
/// so there is no `cfg(windows)` branch here — rule 54 keeps the path logic in
/// one place. An empty home resolves to nothing: a target with no home is not
/// a target, never a relative path in the working directory.
///
/// The leading `/` is load-bearing today. [`home_path`] currently joins by
/// concatenation (its own `an_empty_home_resolves_to_no_path` test asserts the
/// separator it does not yet insert), so a relative without it would resolve
/// to `<home>.kiro/settings/cli.json`. When the coordinator's central fix
/// lands, drop the slash and this call matches the other twenty-two adapters
/// one-for-one; the landing is a one-token edit, noted here so it is not a
/// archaeology exercise later.
pub fn settings_path(home: &str) -> String {
    home_path(home, "/.kiro/settings/cli.json")
}

/// `~/.kiro/settings/mcp.json`, the global MCP registration file.
///
/// The primary extension surface (`kiro/behaviours.md:30`): local servers with
/// `command`/`args[]`/`env{}`/`disabled`/`autoApprove[]`/`disabledTools[]`/
/// `timeout`, remote servers with `url`/`headers{}`/`oauth{}`. The workspace
/// copy `.kiro/settings/mcp.json` and an agent's own `mcpServers` are
/// higher-precedence layers (`:31,33`) that a home-relative path cannot name;
/// they are reported, never resolved from this home.
pub fn mcp_path(home: &str) -> String {
    home_path(home, "/.kiro/settings/mcp.json")
}

/// `~/.kiro/settings/sandbox.json`, the local command sandbox policy.
///
/// A global policy is the floor a project can tighten but never weaken
/// (`kiro/behaviours.md:56`), and the sandbox can wrap stdio MCP servers
/// (`:37`). The project copy `.kiro/settings/sandbox.json` is likewise a
/// repo-relative layer this home cannot name.
pub fn sandbox_path(home: &str) -> String {
    home_path(home, "/.kiro/settings/sandbox.json")
}

/// `~/.kiro/secrets.json`, the MCP client-secret store.
///
/// "readable only by you and is not encrypted" (`kiro/behaviours.md:110`) —
/// a credential store with known properties, so the tool checks it for
/// presence and never writes it. An *absent* file is the healthy
/// no-client-secrets case; a *present but empty* one is the on-disk residue
/// of the documented `Needs the OAuth client secret` state
/// (`kiro/status-codes.md:75`).
pub fn secrets_path(home: &str) -> String {
    home_path(home, "/.kiro/secrets.json")
}

/// Kiro — the account-gated client with no provider surface, whose recovery
/// posture is therefore detect-and-report with the route out named per
/// condition.
///
/// The artifact set is every *fixed-path* surface the docs name. Three
/// user-scope layers are deliberately not artifacts, because an artifact names
/// a resolvable path and these are user-named or repo-relative:
///
/// * `~/.kiro/agents/*.json` and `.kiro/agents/*.json` — custom agents, whose
///   file names the operator chooses. The V2-format case is the documented
///   `SCHEMA-DRIFT` condition and the client's own `kiro-cli agent upgrade
///   <directory>` is the route out (`kiro/status-codes.md:91`), so the class
///   is reported from its signal rather than from a path the tool would have
///   to glob.
/// * `~/.kiro/hooks/` and `.kiro/hooks/` — hook definitions that run shell
///   commands; a non-0/non-2 exit is a warning (`kiro/status-codes.md:63`).
/// * steering, specs, skills, powers and workflows — all merged or scoped by
///   documented precedence (`kiro/behaviours.md:58-60`) with no failure
///   behaviour attached to any of them.
///
/// No artifact declares a backup set: kiro documents no rotation, and the
/// `kiro-cli settings list --format json > backup.json` procedure
/// (`kiro/behaviours.md:68`) is an operator-run step, not a client-owned set,
/// so there is nothing to prune and nothing to restore from — the tool's own
/// snapshot is the only copy (rule 52).
pub fn kiro(home: &str) -> Adapter {
    Adapter {
        slug: "kiro",
        display: "Kiro",
        artifacts: vec![
            Artifact {
                id: "settings",
                path: settings_path(home),
                shape: Shape::Json,
                gate_installed: true,
                // No SchemaFacts: kiro publishes no version-marker key, no
                // legacy key shape and no migration-marker file, so the
                // detector would have nothing to compare. The V2→V3 agent
                // upgrade — the one migration kiro performs — is client-detected
                // and named in CONDITIONS instead of faked as data here.
                ..Artifact::bare()
            },
            Artifact {
                id: "mcp",
                path: mcp_path(home),
                shape: Shape::Json,
                gate_installed: true,
                // The `mcpServers` map, with `command`/`args[]`/`env{}` (stdio,
                // `${VAR}` expansion subject to IDE approval) or
                // `url`/`headers{}`/`oauth{}` (remote) per entry
                // (`kiro/behaviours.md:30`). The detector reads the on-disk
                // half of PLUGIN-MCP-BROKEN — an unresolvable command, an
                // unparseable URL. The client-reported halves (`failed` with a
                // reason, `needs authentication`, the OAuth/IdP row states)
                // are `/mcp` facts the tool cannot read from disk; they are
                // named in CONDITIONS and in the operator-action arms.
                mcp_entry_key: Some("mcpServers"),
                ..Artifact::bare()
            },
            Artifact {
                id: "credentials",
                path: secrets_path(home),
                shape: Shape::SecretStore,
                gate_installed: true,
                // Present but empty is the documented "secret not stored yet"
                // state; absent is the healthy no-client-secrets case. kiro
                // documents no key names inside the store, so the empty-slice
                // is a fact rather than an omission — the detector's key arm
                // has nothing to look for, and the recorded-auth arm (exit 1
                // covers "auth error", `kiro/status-codes.md:43`) still fires.
                ..Artifact::bare()
            },
            Artifact {
                id: "sandbox",
                path: sandbox_path(home),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // `KIRO_HOME` "overrides the global Kiro directory for
                // configuration, sign-ins, sessions and agent state" in V3
                // (`kiro/behaviours.md:52`), so every artifact above moves with
                // it. The variable is declared once and never edited: the
                // class's verb is a report, and a repair never writes under a
                // relocated root. The same row documents the silent-ignore
                // case — a relative path, the filesystem root, the home
                // directory or an ancestor is ignored and `~/.kiro` is used —
                // so a set-but-ignored value is reported, not followed.
                id: "relocation",
                path: settings_path(home),
                shape: Shape::Json,
                gate_installed: false,
                relocation_vars: &["KIRO_HOME"],
                default_roots: &[".kiro"],
                ..Artifact::bare()
            },
        ],
        // The V2→V3 agent upgrade is the one thing kiro does to itself: it runs
        // at launch while `chat.enableAutoAgentUpgrade` is on, and the notice
        // that names the setting is what an operator sees when it is off
        // (`kiro/messages.md:65`). Everything else waits for the operator.
        self_heals: vec![FailureClass::SchemaDrift],
        degrades_silently: vec![
            // "By default, MCP server failures are logged as warnings but don't
            // affect the exit code" (`kiro/status-codes.md:44`) — the client
            // hides a failed registration unless `--require-mcp-startup`
            // turns it into exit 3. The tool is the only alarm an agent gets.
            FailureClass::PluginMcpBroken,
            // The secret states surface as a `/mcp` row and a startup notice
            // (`kiro/status-codes.md:75`), and exit 1 folds an auth error into
            // the general-failure bucket (`:43`).
            FailureClass::CredentialInvalid,
            // A relocated tree is invisible to a default-path sweep, and an
            // invalid `KIRO_HOME` is ignored with the client silently using
            // `~/.kiro` (`kiro/behaviours.md:52`).
            FailureClass::PathRelocated,
            // Three documented silent coercions, all with one warning or none:
            // `KIRO_DEFAULT_SETTINGS` ignored (`:53`), invalid setting values
            // "rejected and are not saved" (`:69`), and invalid permission
            // rules "skipped at runtime" (`:72`). No `EnvRow` is declared
            // because no `EnvKind` transcribes these coercions — see the
            // module doc and the condition table.
            FailureClass::EnvConfigInvalid,
            // Account-side, in the provider's vocabulary: credits, plan, the
            // org approved list, API-key generation (`kiro/behaviours.md:123,
            // 125,128`). Kiro publishes no status for any of them, so the tool
            // never benches an account for a limit it cannot see.
            FailureClass::ProviderQuotaExhausted,
            // The approval states — `needs authentication`, `Not granted by
            // your organization`, the IDE's env-approval gate, the rename
            // re-prompt (`kiro/status-codes.md:73,80`, `kiro/behaviours.md:109`,
            // `kiro/messages.md:55`) — are client-reported facts with no
            // fingerprint or key-presence shape, so no artifact carries trust
            // fields: declaring `trust_classes` would fire on every healthy
            // install that uses no org sign-in, because the detector reads
            // them as keys that must be *present* in the trust document.
            FailureClass::TrustApprovalLoss,
        ],
        // A corrupt `cli.json` has no documented fallback and no client-owned
        // backup: "behaviour on corruption is not otherwise specified"
        // (`kiro/behaviours.md:68`), and the documented repair's first step —
        // `kiro-cli settings list --format json > backup.json` — reads through
        // the same broken file. Nothing repairs itself and the automatic
        // restore has no source, so the class is report-only with the manual
        // route named. Marked fatal because a settings file the tool cannot
        // parse is also the file every documented recovery step reads; the doc
        // claim is the absence of a fallback, not a documented crash.
        fatal: vec![FailureClass::ConfigCorrupt],
        unresearched: false,
    }
}

/// One documented failure condition, with the route out of it.
///
/// The signal is the client's own words — a CLI exit code, a `/mcp` state row,
/// or a message the docs quote — so a caller matches on what it actually saw
/// rather than on a paraphrase. `class` is `None` when the corpus has no class
/// for the condition yet: the condition is named, not dropped, and not folded
/// into the nearest class that would misdescribe it.
///
/// `hard_block` means **no edit of any file the operator controls clears this
/// condition** — it needs an account, an org, a browser, a GUI or an
/// authorization-server action. A condition an operator can clear by fixing a
/// config file (a bad `redirectUri`, an unresolvable command, a corrupt
/// settings file) is not a hard block, however firmly it is report-only: the
/// route out exists and is named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Condition {
    /// The signal a report or a probe matches on.
    pub signal: &'static str,
    /// The class it maps to, or `None` when the corpus has none yet.
    pub class: Option<FailureClass>,
    /// Whether nothing the operator can edit locally clears it.
    pub hard_block: bool,
    /// The exact action the operator takes.
    pub action: &'static str,
    /// The exact place that action happens.
    pub destination: &'static str,
    /// The doc that names the condition, so the row cites its source.
    pub evidence: &'static str,
}

/// Every failure condition kiro documents, in the order its own reference
/// pages present them: process exit codes, hook exit codes, `/mcp` state rows,
/// MCP configuration errors, the settings procedure, model/run behaviour,
/// environment and precedence hazards, and the account-side blocks.
///
/// Healthy and transient states are included deliberately (`exit 0`,
/// `connected`, `disabled`, `hook 2`, `connecting`): a tool that cannot tell a
/// working veto from a broken hook "repairs" correct behaviour, and rule 51's
/// surface is only trustworthy if it also says *this is not a failure*.
pub const CONDITIONS: &[Condition] = &[
    // ---------------------------------------------- kiro-cli exit codes
    Condition {
        signal: "exit 0",
        class: None,
        hard_block: false,
        action: "No action — the command completed. A *blocking* permission \
                 decision is still exit 0; only invalid rules or failed \
                 examples produce exit 1.",
        destination: "none",
        evidence: "kiro/status-codes.md:42,53",
    },
    Condition {
        signal: "exit 1 (auth error)",
        class: Some(FailureClass::CredentialInvalid),
        hard_block: true,
        action: "Sign in again: a fresh `kiro-cli` sign-in, and for an MCP org \
                 server `kiro-cli mcp idp setup --issuer … --client-id …`. A \
                 recorded 401/403 is this class and never \
                 PROVIDER-ENDPOINT-DEAD.",
        destination: "the auth portal (`KIRO_AUTH_PORTAL_URL` overrides it) — \
                      the browser sign-in `kiro-cli` opens",
        evidence: "kiro/status-codes.md:43; kiro/status-codes.md:73",
    },
    Condition {
        signal: "exit 1 (invalid args)",
        class: None,
        hard_block: false,
        action: "Correct the argument. For a named agent, exit 4 names it \
                 exactly and prints the reason when it has one; the general \
                 invalid-arg bucket does not.",
        destination: "the command line (or the launch flags and \
                      `chat.defaultAgent` the command read)",
        evidence: "kiro/status-codes.md:43,45",
    },
    Condition {
        signal: "exit 1 (operation failed)",
        class: None,
        hard_block: false,
        action: "Kiro's general-failure bucket is not subdivided: report it \
                 unclassified rather than guessing a class, and let the \
                 command's own stderr name the cause.",
        destination: "the command's stderr",
        evidence: "kiro/status-codes.md:43",
    },
    Condition {
        signal: "exit 1 (in-process command)",
        class: None,
        hard_block: false,
        action: "Call the named tool — a session's shell refuses a command that \
                 only runs as a tool and names the tool to call instead. This \
                 is the client being correct, not a failure.",
        destination: "the named `details.tool` / `details.scriptPath`",
        evidence: "kiro/status-codes.md:51; kiro/messages.md:23",
    },
    Condition {
        signal: "exit 1 (mcp auth)",
        class: Some(FailureClass::PluginMcpBroken),
        hard_block: false,
        action: "Sign in the failing servers, then gate the pipeline on the \
                 preflight: `kiro-cli mcp auth` exits 0 only when every server \
                 authenticated, 1 when any failed.",
        destination: "`/mcp auth` in a session; `kiro-cli mcp idp setup` for an \
                      org server",
        evidence: "kiro/messages.md:25; kiro/status-codes.md:52",
    },
    Condition {
        signal: "exit 3",
        class: Some(FailureClass::PluginMcpBroken),
        hard_block: false,
        action: "Repair the named server, or drop `--require-mcp-startup`. The \
                 documented causes are a server failure, an undetermined \
                 startup state, or no reported status within 30 seconds — a \
                 slow server is a `timeout` problem, not corruption. By default \
                 the same failure is only a logged warning.",
        destination: "the declaring file (agent > workspace > global \
                      `mcp.json`) and the server's own `timeout`",
        evidence: "kiro/status-codes.md:44,83; kiro/messages.md:24",
    },
    Condition {
        signal: "exit 4 (V2-format agent)",
        class: Some(FailureClass::SchemaDrift),
        hard_block: false,
        action: "Run `kiro-cli agent upgrade <directory>`, then retry. The \
                 stop message names the command, and `kiro-cli agent upgrade` \
                 is the whole migration — the tool never re-runs it.",
        destination: "the agent's directory (`.kiro/agents/` or \
                      `~/.kiro/agents/`)",
        evidence: "kiro/status-codes.md:91; kiro/messages.md:22",
    },
    Condition {
        signal: "exit 4 (agent or mode unavailable)",
        class: None,
        hard_block: false,
        action: "Fix `--agent`, `--mode` or `chat.defaultAgent`. The stop \
                 message names the mode and adds the reason when it has one, \
                 and it applies regardless of `--trust-all-tools`.",
        destination: "the launch flags and `~/.kiro/settings/cli.json` \
                      (`chat.defaultAgent`)",
        evidence: "kiro/status-codes.md:45,89; kiro/messages.md:20",
    },
    Condition {
        signal: "exit 4 (spec mode in a cloud session)",
        class: None,
        hard_block: false,
        action: "Run spec mode locally — spec modes run only in local sessions, \
                 and the verbatim stop message says so.",
        destination: "the run's `--cloud` flag",
        evidence: "kiro/messages.md:21; kiro/status-codes.md:90",
    },
    Condition {
        signal: "harness notice (agents still need upgrading)",
        class: Some(FailureClass::SchemaDrift),
        hard_block: false,
        action: "Run `kiro-cli agent upgrade <directory>`, or re-enable the \
                 auto-upgrade the notice names — `chat.enableAutoAgentUpgrade` \
                 is a global-only key, so a repo cannot turn it back on.",
        destination: "`kiro-cli settings chat.enableAutoAgentUpgrade true` \
                      (global scope) / the V3 launch notice",
        evidence: "kiro/messages.md:65; kiro/behaviours.md:38",
    },
    Condition {
        signal: "rule checker exit 1",
        class: Some(FailureClass::SchemaDrift),
        hard_block: false,
        action: "Run the CLI's permission-rule checker: exit 1 means invalid \
                 rules or failed examples, and for local files an invalid rule \
                 is *skipped at runtime* — a rule that silently disappears is \
                 a policy change nobody sees.",
        destination: "the permission-rules file in whichever scope declares it \
                      (a `deny` wins regardless of scope)",
        evidence: "kiro/behaviours.md:72; kiro/status-codes.md:53",
    },
    // ------------------------------------------------- hook exit codes
    Condition {
        signal: "hook 0",
        class: None,
        hard_block: false,
        action: "No action — the hook succeeded.",
        destination: "none",
        evidence: "kiro/status-codes.md:60",
    },
    Condition {
        signal: "hook 2",
        class: None,
        hard_block: false,
        action: "No action — this is the veto working. A PreToolUse hook \
                 blocks the tool by exiting 2 and its stderr is returned to \
                 the LLM, so read the stderr as the rejection reason and never \
                 disable a hook that vetoed.",
        destination: "the hook's stderr",
        evidence: "kiro/status-codes.md:62; kiro/messages.md:26",
    },
    Condition {
        signal: "hook other",
        class: None,
        hard_block: false,
        action: "A non-0, non-2 hook exit is a failure surfaced as a warning \
                 only: read the hook's stderr and fix the command it runs. The \
                 corpus has no hook class, so the condition is named here \
                 rather than folded into a class that does not fit.",
        destination: "the hook definition in `~/.kiro/hooks/` or \
                      `.kiro/hooks/` that runs the command",
        evidence: "kiro/status-codes.md:63; kiro/messages.md:27",
    },
    // --------------------------------------- /mcp and MCP-panel states
    Condition {
        signal: "connected",
        class: None,
        hard_block: false,
        action: "No action — `Connected · via <provider>` with its tool count, \
                 e.g. `3 tools · via idp.example.com`.",
        destination: "none",
        evidence: "kiro/status-codes.md:71; kiro/messages.md:34",
    },
    Condition {
        signal: "connecting",
        class: None,
        hard_block: false,
        action: "Wait — the connection is in progress. This is the transient \
                 state, not a failure.",
        destination: "none",
        evidence: "kiro/status-codes.md:72",
    },
    Condition {
        signal: "needs authentication",
        class: Some(FailureClass::TrustApprovalLoss),
        hard_block: true,
        action: "Complete the browser sign-in (`/mcp auth`; `kiro-cli mcp \
                 auth` as a CI preflight). A server in `enterprise` mode needs \
                 the org IdP first — the tool never completes a sign-in for \
                 the operator.",
        destination: "the browser sign-in `/mcp auth` opens; `kiro-cli mcp \
                      idp setup` for an org server",
        evidence: "kiro/status-codes.md:73,81; kiro/messages.md:38",
    },
    Condition {
        signal: "failed",
        class: Some(FailureClass::PluginMcpBroken),
        hard_block: false,
        action: "Check the server's command, PATH and env — `/mcp` shows the \
                 reason. A stdio command that resolves and a remote URL that \
                 parses are repairs; anything else is the server's to fix.",
        destination: "`/mcp`'s reason row, then the declaring file (agent > \
                      workspace > global)",
        evidence: "kiro/status-codes.md:74",
    },
    Condition {
        signal: "Needs the OAuth client secret",
        class: Some(FailureClass::CredentialInvalid),
        hard_block: true,
        action: "Enter the client secret at the row (press Enter). The tool \
                 never handles a client secret: rule 52 keeps credentials \
                 user-toggled, and the store itself is not encrypted.",
        destination: "the `/mcp` row for that server (Kiro CLI V3)",
        evidence: "kiro/status-codes.md:75; kiro/messages.md:35",
    },
    Condition {
        signal: "client secret stored",
        class: None,
        hard_block: false,
        action: "No action — the secret is stored and the server connects once \
                 sign-in finishes.",
        destination: "none",
        evidence: "kiro/status-codes.md:76; kiro/messages.md:35",
    },
    Condition {
        signal: "Stored client secret refused",
        class: Some(FailureClass::CredentialInvalid),
        hard_block: true,
        action: "Replace the secret, or verify the client ID/secret pair with \
                 the server owner — the authorization server rejected it, and \
                 neither half of the pair is in any file the operator controls \
                 locally.",
        destination: "the server owner / the authorization server's client \
                      registration",
        evidence: "kiro/status-codes.md:77; kiro/messages.md:35",
    },
    Condition {
        signal: "No organization sign-in set up",
        class: Some(FailureClass::TrustApprovalLoss),
        hard_block: false,
        action: "Add the `identityProvider{issuer, clientId, name, \
                 authorizationEndpoint, tokenEndpoint}` block to the **user** \
                 `~/.kiro/settings/mcp.json` — a workspace copy is ignored — or \
                 run `kiro-cli mcp idp setup --issuer … --client-id … \
                 [--name]`, whose success line names the path it set.",
        destination: "`~/.kiro/settings/mcp.json` (user scope only); the IDE \
                      row's Open MCP Config button",
        evidence: "kiro/status-codes.md:78,82; kiro/messages.md:36,39",
    },
    Condition {
        signal: "Invalid setting",
        class: Some(FailureClass::SchemaDrift),
        hard_block: false,
        action: "Fix the invalid `identityProvider` block — the row's hover \
                 gives the reason, and selecting the row opens the file. The \
                 block is the only thing wrong; the rest of the file still \
                 parses.",
        destination: "`~/.kiro/settings/mcp.json` (user scope only)",
        evidence: "kiro/status-codes.md:79; kiro/messages.md:36",
    },
    Condition {
        signal: "Not granted by your organization",
        class: Some(FailureClass::TrustApprovalLoss),
        hard_block: true,
        action: "Ask the org admin to grant the server, then press **Check \
                 access again** — Kiro does not re-check on its own, so no \
                 wait and no local edit clears this.",
        destination: "the org admin (the console's MCP governance); the IDE \
                      row's Check access again",
        evidence: "kiro/status-codes.md:80; kiro/messages.md:37",
    },
    Condition {
        signal: "No identity provider is available for enterprise sign-in.",
        class: Some(FailureClass::TrustApprovalLoss),
        hard_block: true,
        action: "Set up the org IdP, or move that server's `oauth.mode` off \
                 `enterprise` (browser | enterprise | auto; V3 adds \
                 client-credentials). The IdP is org infrastructure, so this \
                 is not a local edit.",
        destination: "`kiro-cli mcp idp setup` / the server's `oauth.mode` in \
                      the declaring file",
        evidence: "kiro/status-codes.md:81; kiro/messages.md:38; \
                   kiro/behaviours.md:34",
    },
    Condition {
        signal: "signed in",
        class: None,
        hard_block: false,
        action: "No action — the organization sign-in row reads `signed in` and \
                 each server shows `via <provider>`.",
        destination: "none",
        evidence: "kiro/status-codes.md:82; kiro/messages.md:34",
    },
    Condition {
        signal: "disabled",
        class: None,
        hard_block: false,
        action: "No action — `disabled: true` is the operator's own toggle: \
                 config kept, server not launched. The tool never flips it, and \
                 a disabled entry is not a finding.",
        destination: "none — the flag in the declaring file",
        evidence: "kiro/status-codes.md:83; kiro/messages.md:40; \
                   kiro/behaviours.md:30",
    },
    // --------------------------------------- MCP configuration errors
    Condition {
        signal: "mcp.json syntax error",
        class: Some(FailureClass::ConfigCorrupt),
        hard_block: false,
        action: "Go to the named line and column: the message names the \
                 position but does not echo the file, so open it. Per-server \
                 isolation means one bad entry does not take the file down — \
                 and a truncated tail is PARTIAL-WRITE, not this class.",
        destination: "the declaring file (agent > workspace > global \
                      `mcp.json`)",
        evidence: "kiro/status-codes.md:99; kiro/messages.md:43; \
                   kiro/behaviours.md:71",
    },
    Condition {
        signal: "unservable redirectUri",
        class: Some(FailureClass::PluginMcpBroken),
        hard_block: false,
        action: "Fix the value: port present and 1-65535, host `127.0.0.1` or \
                 `localhost`, scheme `http`, and no query string or fragment. \
                 Kiro reports it per server rather than ignoring it, so the \
                 other servers keep working.",
        destination: "the server's entry in the declaring file",
        evidence: "kiro/status-codes.md:100; kiro/messages.md:44",
    },
    Condition {
        signal: "OAuth issuer mismatch",
        class: Some(FailureClass::PluginMcpBroken),
        hard_block: true,
        action: "Fix the metadata at the source: the advertised \
                 authorization-server URL must equal the metadata `issuer` \
                 character-for-character — scheme, host, port, path and \
                 trailing slash. The docs forbid client-side normalization or \
                 bypasses, so this is not a local edit.",
        destination: "the authorization server's metadata, at its source",
        evidence: "kiro/status-codes.md:101; kiro/messages.md:45",
    },
    Condition {
        signal: "tool validation exclusion",
        class: Some(FailureClass::PluginMcpBroken),
        hard_block: false,
        action: "Fix the server's tool spec: a name over 64 characters \
                 (including the server prefix), characters outside \
                 `^[a-zA-Z][a-zA-Z0-9_]*$`, or an empty description excludes \
                 the tool. The server keeps working, so the tool set shrinks \
                 silently — the message is the only alarm.",
        destination: "the MCP server's own tool definitions (its maintainer)",
        evidence: "kiro/status-codes.md:102; kiro/messages.md:41",
    },
    Condition {
        signal: "large-description warning",
        class: None,
        hard_block: false,
        action: "A description over 10,000 characters still works — it is a \
                 performance warning, not a failure. Ask the maintainer to \
                 shorten it.",
        destination: "the MCP server's tool descriptions (its maintainer)",
        evidence: "kiro/status-codes.md:103; kiro/messages.md:42",
    },
    // ------------------------------------- the CLI settings procedure
    Condition {
        signal: "corrupted cli.json",
        class: Some(FailureClass::ConfigCorrupt),
        hard_block: false,
        action: "Repair by hand — and the tool's own snapshot is the copy: back \
                 up with `kiro-cli settings list --format json > backup.json`, \
                 `kiro-cli settings open`, then verify the JSON syntax or \
                 restore from that backup. No automatic fallback and no \
                 client-owned backup file exist, so the automatic restore has \
                 no source and nothing is written.",
        destination: "`~/.kiro/settings/cli.json` (opened with `kiro-cli \
                      settings open`)",
        evidence: "kiro/behaviours.md:68; kiro/behaviours.md:138-139",
    },
    Condition {
        signal: "invalid setting value not saved",
        class: Some(FailureClass::EnvConfigInvalid),
        hard_block: false,
        action: "Use the documented forms: booleans lowercase `true`/`false` — \
                 `False`, `off`, `no` and `0` are rejected and are not saved — \
                 and arrays as JSON in single quotes. A silently-unsaved edit \
                 is a value the operator believes is in force and is not.",
        destination: "`kiro-cli settings <key> <value>` / \
                      `~/.kiro/settings/cli.json`",
        evidence: "kiro/behaviours.md:69; kiro/messages.md:54",
    },
    Condition {
        signal: "KIRO_DEFAULT_SETTINGS ignored",
        class: Some(FailureClass::EnvConfigInvalid),
        hard_block: false,
        action: "Make it an absolute path to a root-owned file that is not \
                 group- or other-writable, ≤1 MiB, a JSON object. A relative \
                 path or a failed check produces one warning and the whole \
                 default layer is ignored — the lowest settings layer silently \
                 is not there, and `kiro-cli settings` cannot write into it.",
        destination: "the path `KIRO_DEFAULT_SETTINGS` names (set before \
                      launch)",
        evidence: "kiro/behaviours.md:53",
    },
    Condition {
        signal: "settings scope correction",
        class: None,
        hard_block: false,
        action: "Run the printed command: Kiro reports the scope a key lives \
                 in and prints the corrected deletion command.",
        destination: "the corrected command Kiro printed",
        evidence: "kiro/messages.md:53; kiro/behaviours.md:106",
    },
    Condition {
        signal: "rename asks to sign in again",
        class: Some(FailureClass::TrustApprovalLoss),
        hard_block: true,
        action: "Sign in again after renaming a server — OAuth sign-in is bound \
                 to the server's name plus where it is declared, so a rename \
                 invalidates it by design rather than by fault.",
        destination: "`/mcp auth` (or `kiro-cli mcp idp setup` for an org \
                      server)",
        evidence: "kiro/messages.md:55",
    },
    // ------------------------------------------------ model / run states
    Condition {
        signal: "EOL model",
        class: None,
        hard_block: true,
        action: "Pick an `Active` model: the catalog's lifecycle values are \
                 `Active`, `Experimental` and `EOL` (Claude Sonnet 4.0 is the \
                 documented instance), and an EOL model is not routable. The \
                 catalog is AWS-side, so no local edit restores it.",
        destination: "`/model` in a session; the catalog page \
                      (kiro.dev/docs/models)",
        evidence: "kiro/status-codes.md:92; kiro/behaviours.md:96,98",
    },
    Condition {
        signal: "model unavailable, no fallback",
        class: None,
        hard_block: true,
        action: "Set a fallback with `/model fallback`: a user-set fallback \
                 covers unavailability for that turn only, a refusal fallback \
                 sticks, and with none set the turn ends with an error. An \
                 API-key session cannot read or save fallback settings, so \
                 automation has none — the model choice is the whole defence.",
        destination: "`/model fallback` in an interactive session",
        evidence: "kiro/messages.md:61-64; kiro/behaviours.md:85",
    },
    Condition {
        signal: "Experimental model disappeared",
        class: None,
        hard_block: false,
        action: "Prefer an `Active` model: an Experimental model can \
                 disappear, and the fallback rules above decide whether the \
                 turn survives it.",
        destination: "`/model` in a session",
        evidence: "kiro/behaviours.md:98",
    },
    Condition {
        signal: "fallback used",
        class: None,
        hard_block: false,
        action: "No action — the transcript names the model that answered. An \
                 unavailability fallback applies to that turn only; after a \
                 refusal the conversation stays on the fallback model.",
        destination: "the session transcript",
        evidence: "kiro/messages.md:61,63; kiro/behaviours.md:85",
    },
    Condition {
        signal: "model request rejected (no published status)",
        class: None,
        hard_block: false,
        action: "Kiro publishes no status table for a model request, so a \
                 payload rejection — over the model's context window \
                 (128K-1M), an unsupported parameter, or any limit the docs do \
                 not name — is reported unclassified. Name the model's catalog \
                 entry (window, credit multiplier, lifecycle) and the firewall \
                 allowlist page. Never bench an account for a limit the corpus \
                 cannot see, and never report it as a client crash.",
        destination: "kiro.dev/docs/models for the model's limits; \
                      /docs/privacy-and-security/firewalls for the network",
        evidence: "kiro/status-codes.md:109-112; kiro/behaviours.md:96,117",
    },
    Condition {
        signal: "context window approached",
        class: None,
        hard_block: false,
        action: "Let compaction do its job or tune it: \
                 `compaction.autoCompactionThreshold`, \
                 `compaction.excludeMessages`, \
                 `compaction.excludeContextWindowPercent` and \
                 `chat.disableAutoCompaction`. Cost doubles past a token \
                 threshold on the two-tier models, so the setting is also a \
                 cost control.",
        destination: "`~/.kiro/settings/cli.json`",
        evidence: "kiro/behaviours.md:86,96",
    },
    Condition {
        signal: "stream stalled",
        class: None,
        hard_block: false,
        action: "A silent stream is warned at `api.streamIdleSoftTimeout` \
                 (60 s) and cancelled at `api.streamIdleHardTimeout` (300 s), \
                 while the whole response may run to `api.timeout` (3600 s). A \
                 cancelled stream is a client-side timeout, not a provider \
                 error: retry within the client's own semantics and never \
                 bench the account.",
        destination: "`~/.kiro/settings/cli.json` (`api.*`)",
        evidence: "kiro/behaviours.md:79-80",
    },
    Condition {
        signal: "subagent idle timeout",
        class: None,
        hard_block: false,
        action: "`api.subagentTimeout` (3600 s) is the subagent's own idle \
                 clock — a subagent can sit idle to that limit without \
                 stalling the parent turn.",
        destination: "`~/.kiro/settings/cli.json`",
        evidence: "kiro/behaviours.md:81",
    },
    Condition {
        signal: "MCP connect timeout",
        class: Some(FailureClass::PluginMcpBroken),
        hard_block: false,
        action: "Raise the server's `timeout` in milliseconds (`timeoutMs` is \
                 accepted from CLI 3.4.0, and `timeout` wins when both are \
                 set). A server that fails to start within the timeout is \
                 slow, not corrupt — the documented verification recipe sets \
                 `\"timeoutMs\": 1` and reads `failed to start within the \
                 timeout` from `/mcp`.",
        destination: "the server's entry in the declaring file",
        evidence: "kiro/behaviours.md:82",
    },
    // ------------------------- environment, precedence and scope hazards
    Condition {
        signal: "project .env not loaded",
        class: None,
        hard_block: false,
        action: "Export the required variables before starting Kiro CLI, then \
                 reference them as `${VAR}` in the MCP server configuration — \
                 project `.env` files are not loaded automatically, so a \
                 secret that lives in the repo's `.env` never reaches the \
                 server.",
        destination: "the process environment of the shell that launches \
                      `kiro-cli`",
        evidence: "kiro/behaviours.md:108",
    },
    Condition {
        signal: "env var not expanded (IDE approval)",
        class: Some(FailureClass::TrustApprovalLoss),
        hard_block: true,
        action: "Approve the variable: Kiro only expands explicitly-approved \
                 variables, and the IDE's security warning popup lists them. \
                 The CLI does not gate this, so the same configuration works \
                 headless and fails in the IDE — the tool cannot approve on the \
                 operator's behalf.",
        destination: "the IDE's Mcp Approved Env Vars setting (the security \
                      popup)",
        evidence: "kiro/behaviours.md:109; kiro/behaviours.md:30",
    },
    Condition {
        signal: "higher-scope entry shadows the global file",
        class: None,
        hard_block: false,
        action: "Check the higher layer before judging the global file broken: \
                 agent config > workspace `.kiro/settings/mcp.json` > global, \
                 same-name entries override **completely** (they do not merge), \
                 and a lower-scope `disabled: true` suppresses a higher one. A \
                 repair that fixes only the global file can miss the \
                 configuration actually in force.",
        destination: "the agent's `mcpServers` / the workspace \
                      `.kiro/settings/mcp.json`",
        evidence: "kiro/behaviours.md:31,33",
    },
    Condition {
        signal: "hot reload timing",
        class: None,
        hard_block: false,
        action: "An edit is not lost — it takes effect at the next idle \
                 boundary, only changed servers restart, reordering keys or \
                 env vars is not a change, and session-injected servers are \
                 preserved. Wait a turn before concluding an edit did not \
                 apply.",
        destination: "the session's next idle boundary",
        evidence: "kiro/behaviours.md:62",
    },
    Condition {
        signal: "sandbox floor",
        class: None,
        hard_block: true,
        action: "An active global sandbox policy is the floor: a project can \
                 enable or tighten it, never weaken it, and it can wrap stdio \
                 MCP servers. Where the floor blocks what the agent needs, \
                 change the global policy or the server's allowances — no \
                 repo-local edit clears it.",
        destination: "`~/.kiro/settings/sandbox.json` (global; the org's policy \
                      layer above it)",
        evidence: "kiro/behaviours.md:56,37",
    },
    Condition {
        signal: "cloud session ignores the local tree",
        class: None,
        hard_block: false,
        action: "Cloud sessions do not read `~/.kiro`: server-side \
                 configuration bypasses local files, Configuration Sync \
                 uploads the personal `.kiro` folder, and 'apply your cloud \
                 configuration to local sessions' does not write cloud content \
                 locally. A local repair cannot fix a cloud session — the \
                 report says so rather than writing a file nobody reads.",
        destination: "the cloud session's configuration (Kiro Web/console; \
                      Configuration Sync)",
        evidence: "kiro/behaviours.md:113",
    },
    Condition {
        signal: "remote development",
        class: None,
        hard_block: false,
        action: "The configuration that applies is the remote host's: over SSH \
                 or a Dev Container the agent runs against the remote \
                 `~/.kiro`, not the local one.",
        destination: "the remote host's `~/.kiro`",
        evidence: "kiro/behaviours.md:114",
    },
    Condition {
        signal: "ACP ignores chat.agentEngine",
        class: None,
        hard_block: false,
        action: "Under `kiro-cli acp` the harness setting does not apply: the \
                 engine comes from the ACP client, so an edit to \
                 `chat.agentEngine` is silently irrelevant there.",
        destination: "the ACP client's configuration",
        evidence: "kiro/behaviours.md:115,38",
    },
    Condition {
        signal: "firewall or proxy block",
        class: None,
        hard_block: true,
        action: "Allow the documented URLs and proxy settings; \
                 TLS-inspection compatibility requires post-quantum key \
                 exchange to be off. The docs are an allowlist, not an API \
                 reference — no status table exists to classify the failure, \
                 so it is named rather than guessed.",
        destination: "/docs/privacy-and-security/firewalls and the host's \
                      proxy configuration",
        evidence: "kiro/behaviours.md:117; kiro/status-codes.md:109-112",
    },
    Condition {
        signal: "KIRO_HOME set (honoured)",
        class: Some(FailureClass::PathRelocated),
        hard_block: false,
        action: "Every artifact now lives under the effective root: discovery \
                 follows it, a repair never writes there, and the variable is \
                 never 'fixed' — pointing a client at a different directory is \
                 a state migration, not a repair.",
        destination: "the tree at `KIRO_HOME`'s absolute value (the default \
                      `~/.kiro` is shadowed)",
        evidence: "kiro/behaviours.md:52",
    },
    Condition {
        signal: "KIRO_HOME set (invalid value)",
        class: Some(FailureClass::PathRelocated),
        hard_block: false,
        action: "Use an absolute path that is not the filesystem root, the home \
                 directory or an ancestor: a relative or forbidden value is \
                 ignored and `~/.kiro` is used, so the profile the operator set \
                 up silently is not the profile in force. The one-time copy of \
                 existing MCP sign-ins into the new tree has no documented \
                 failure behaviour.",
        destination: "the value of `KIRO_HOME` (set before launch)",
        evidence: "kiro/behaviours.md:52",
    },
    // ------------------------------- account-side blocks (provider vocabulary)
    Condition {
        signal: "credits or plan limit reached",
        class: Some(FailureClass::ProviderQuotaExhausted),
        hard_block: true,
        action: "The account's credit balance or plan tier is the blocker: top \
                 up add-on credits or change plan (Free/Pro/Pro+/Pro Max/\
                 Power). Kiro publishes no status for this, so the tool never \
                 places a call to test a quota and never benches an account for \
                 a limit it cannot see.",
        destination: "the billing page (kiro.dev/docs/billing, \
                      /docs/billing/add-on-credits)",
        evidence: "kiro/behaviours.md:123",
    },
    Condition {
        signal: "model not on the org approved list",
        class: None,
        hard_block: true,
        action: "An admin adds the model to the **Manage approved list**: \
                 certain models (Claude Fable 5.x, Amazon Ergo on EU profiles) \
                 require org enablement, and a model can be unavailable by \
                 policy rather than by plan. Region routing (US/EU/Global) \
                 decides which models a profile can serve at all.",
        destination: "the Kiro console admin's Manage approved list",
        evidence: "kiro/behaviours.md:125,98-99",
    },
    Condition {
        signal: "API-key generation turned off",
        class: None,
        hard_block: true,
        action: "An admin toggles **Enable users to generate API keys** in the \
                 Kiro console, or adds an `apikey_create` rule to the policy — \
                 the ability is off by default. The key authenticates *to \
                 Kiro*, not to a provider, so it is not a provider credential \
                 and the tool never treats it as one.",
        destination: "the Kiro console (admin); the KGL policy published from \
                      the AWS console",
        evidence: "kiro/behaviours.md:127-128,42-43",
    },
    Condition {
        signal: "registry-managed server refuses OAuth flags",
        class: None,
        hard_block: true,
        action: "Let the org registry manage that server: `--oauth-mode`, \
                 `--oauth-client-id` and `--oauth-issuer` are refused for \
                 registry-managed servers, and org policies can also change \
                 how Kiro reaches models and MCP tools.",
        destination: "the org's MCP registry (IAM Identity Center teams)",
        evidence: "kiro/behaviours.md:126",
    },
    Condition {
        signal: "deny-overrides permission block",
        class: None,
        hard_block: false,
        action: "Find the denying rule: a `deny` in any scope blocks the \
                 action regardless of `allow` rules elsewhere, and the KGL \
                 policy sits above every local file. The block is the client \
                 being correct — never 'repair' it away.",
        destination: "the permission rule in whichever scope declares it \
                      (`/docs/permissions`); the KGL policy in the AWS console",
        evidence: "kiro/behaviours.md:55,127",
    },
    // ------------------------------------------- named gaps, honestly
    Condition {
        signal: "session store",
        class: None,
        hard_block: false,
        action: "Kiro's sessions and agent state live under the Kiro home \
                 (`KIRO_HOME` overrides it), but the docs publish neither the \
                 store's path nor its format, so the tool reports the class \
                 rather than guessing one: a corrupt session store is \
                 `SESSION-DB-CORRUPT`-shaped and unreportable from the corpus. \
                 Checkpoints (`chat.enableCheckpoint`, experimental) are the \
                 only documented undo.",
        destination: "the Kiro home's session state (path undocumented); the \
                      `/rewind` checkpoint equivalent",
        evidence: "kiro/behaviours.md:52,87",
    },
    Condition {
        signal: "history scope",
        class: None,
        hard_block: false,
        action: "`chat.historyMode` (`session` default, or `global`) and \
                 `chat.sessionDashboard.*` decide what persists and what is \
                 indexed — session history falling out of scope is the client's \
                 policy, and no retention window is published to quote.",
        destination: "`~/.kiro/settings/cli.json` (`chat.historyMode`, \
                      `chat.sessionDashboard.*`)",
        evidence: "kiro/behaviours.md:107",
    },
];

/// The condition a documented signal names, or `None` when the signal is not
/// kiro's.
///
/// The signal is matched exactly — an exit-code label, a `/mcp` state row, or a
/// message the docs quote — because a fuzzy match is how a tool starts
/// answering for a condition the client did not report. A `None` answer is the
/// honest one: the surface says *this is not a kiro condition I can name*
/// rather than inventing a route out.
pub fn condition(signal: &str) -> Option<&'static Condition> {
    CONDITIONS
        .iter()
        .find(|condition| condition.signal == signal)
}

/// Every condition the tool cannot clear on its own — rule 51's route-out
/// surface for kiro.
///
/// These are the conditions where nothing the operator can edit locally helps:
/// an account, an org, a browser, a GUI or an authorization server has to act
/// first. Each row already carries the exact action and destination; this is
/// the filter a report uses when it must say *this one is yours*, not *this one
/// is broken*.
pub fn hard_blocks() -> Vec<&'static Condition> {
    CONDITIONS
        .iter()
        .filter(|condition| condition.hard_block)
        .collect()
}

/// The operator-action text for a class this client exhibits, with kiro's own
/// destination named.
///
/// This is the per-client content `mcp.rs`'s generic arms lack: its
/// `operator_action` default says "Documented remedies are named in the
/// client's own documentation", which is a report with no route out. Each arm
/// ends with the design §4 template's closing sentence — the operator must be
/// able to see that nothing was changed, and for the account-side classes that
/// no change *would* help.
pub fn action_for(class: FailureClass) -> String {
    match class {
        FailureClass::ConfigCorrupt => {
            "Operator action required — Kiro: the settings file does not parse. \
             Back up with `kiro-cli settings list --format json > backup.json`, \
             open it with `kiro-cli settings open`, then verify the JSON syntax \
             or restore from that backup (~/.kiro/settings/cli.json). Kiro \
             documents no automatic fallback, so the tool snapshotted the file \
             and wrote nothing. No configuration change was made."
        }
        FailureClass::PartialWrite => {
            "Operator action required — Kiro: a settings file is truncated, or \
             a staging temp sits beside it. Kiro documents no atomic-write \
             debris pattern, so the tool reports the tail and leaves the file \
             exactly as it was. Repair it by hand in \
             ~/.kiro/settings/{cli,mcp,sandbox}.json, or launch kiro-cli so its \
             own settings path rewrites the file. No configuration change was \
             made."
        }
        FailureClass::SchemaDrift => {
            "Operator action required — Kiro: an agent file is the legacy V2 \
             format, a permission rule is invalid, or the identityProvider \
             block is invalid. For an agent, run `kiro-cli agent upgrade \
             <directory>` in the agent's directory (.kiro/agents/ or \
             ~/.kiro/agents/); kiro-cli moves V3 launches to upgrade agents \
             itself while chat.enableAutoAgentUpgrade is on. For a rule, run \
             the CLI's rule checker — an invalid local rule is skipped at \
             runtime, so a rule that silently disappeared is the finding. For \
             the IdP block, fix it in ~/.kiro/settings/mcp.json (user scope \
             only). The tool did not re-run any migration. No configuration \
             change was made."
        }
        FailureClass::StateLoss => {
            "Operator action required — Kiro: session or history state fell out \
             of the client's scope. Kiro publishes no retention window to \
             quote, so the tool cannot name the effective value; check \
             chat.historyMode and chat.sessionDashboard.* in \
             ~/.kiro/settings/cli.json. The tool never prunes a session store \
             and never triggers a rewind. No configuration change was made."
        }
        FailureClass::SessionDbCorrupt => {
            "Operator action required — Kiro: a session store is malformed, \
             inconsistent or locked. Kiro publishes neither the store's path \
             nor its format, so the tool reports the class rather than \
             rebuilding a database it cannot read. Checkpoints \
             (chat.enableCheckpoint, experimental) are the documented undo \
             path. No configuration change was made."
        }
        FailureClass::CredentialInvalid => {
            "Operator action required — Kiro: a credential is missing, empty \
             or refused. The routes out, in the client's own words: sign in \
             again (the auth portal KIRO_AUTH_PORTAL_URL overrides); enter the \
             client secret at the server's /mcp row; replace a refused secret \
             or verify the client ID/secret pair with the server owner; and \
             re-authenticate after renaming a server, because sign-in is bound \
             to the name. The tool never writes a credential. No configuration \
             change was made."
        }
        FailureClass::StaleBackup => {
            "Operator action required — Kiro: backups exist. Kiro documents no \
             client-owned backup set and no rotation rule — the \
             `kiro-cli settings list --format json > backup.json` procedure is \
             an operator step, not the client's own — so the tool never prunes \
             and never reads one as current. Delete by hand if you no longer \
             need the diagnosis. No configuration change was made."
        }
        FailureClass::PluginMcpBroken => {
            "Operator action required — Kiro: an MCP registration points at \
             something absent. Repair the server, then gate a pipeline on \
             `kiro-cli mcp auth` (0 only when every server authenticated). \
             Repoint a stdio command or fix a remote URL in the declaring file \
             (agent > workspace > global ~/.kiro/settings/mcp.json); the exact \
             JSON to paste goes with the verb — `kiro-cli mcp add \
             --name <n> [--scope global|--agent <a>] --command <c> --args <a> \
             --env K=V`, or --url <u> --oauth-mode <mode> --oauth-client-id \
             <id> --oauth-issuer <iss>`. A disabled entry is never removed — \
             disable-without-delete only. No configuration change was made."
        }
        FailureClass::LockHeld => {
            "Operator action required — Kiro: a lock is held by a process that \
             is no longer alive. Kiro documents no lock file, so the tool \
             cannot name one: confirm no second kiro-cli process holds the \
             config and remove the lock by hand only if you are certain. The \
             tool did not touch it. No configuration change was made."
        }
        FailureClass::TrustApprovalLoss => {
            "Operator action required — Kiro: an approval the client requires \
             is missing. The routes out: complete the browser sign-in \
             (/mcp auth); set up the org sign-in with `kiro-cli mcp idp setup \
             --issuer … --client-id …` and its identityProvider block in \
             ~/.kiro/settings/mcp.json (user scope only); ask the org admin to \
             grant the server and press Check access again, because Kiro does \
             not re-check on its own; approve the variable under the IDE's Mcp \
             Approved Env Vars; and re-authenticate after a rename. The tool \
             never re-grants. No configuration change was made."
        }
        FailureClass::ProviderEndpointDead => {
            "Operator action required — Kiro: a provider in the config names an \
             endpoint that is gone. Kiro has no provider surface at all — no \
             base URL, no provider key, no custom model — so this class can \
             only arrive through an MCP gateway's remote URL. Repoint or \
             remove that server in the declaring file (agent > workspace > \
             global). No configuration change was made and none would help \
             until the endpoint itself is replaced."
        }
        FailureClass::EnvConfigInvalid => {
            "Operator action required — Kiro: an environment or settings value \
             is silently ignored or coerced. The documented cases: \
             KIRO_DEFAULT_SETTINGS must be an absolute path to a root-owned \
             JSON object (≤1 MiB) or the whole layer is ignored with one \
             warning; booleans must be lowercase true/false or they are \
             rejected and not saved; invalid permission rules are skipped at \
             runtime; and project .env files are never loaded, so export \
             variables before starting kiro-cli. The tool wrote nothing. No \
             configuration change was made."
        }
        FailureClass::ProviderQuotaExhausted => {
            "Operator action required — Kiro: the account's credits or plan \
             limit is the blocker. Documented remedies: top up add-on credits \
             or change plan (Free/Pro/Pro+/Pro Max/Power), at the billing page \
             (kiro.dev/docs/billing, /docs/billing/add-on-credits). Kiro \
             publishes no status for this, so the tool never tested a quota \
             and never benched an account. No configuration change was made \
             and none would help."
        }
        FailureClass::PathRelocated => {
            "Operator action required — Kiro: KIRO_HOME moved the whole state \
             tree — configuration, sign-ins, sessions and agent state — so \
             every artifact now lives under its absolute value. Kiro ignores a \
             relative path, the filesystem root, the home directory or an \
             ancestor and uses ~/.kiro instead, which is the silent case to \
             check first. Remedy: fix the variable and restart, or migrate the \
             tree by hand. Discovery may follow the relocated root; a repair \
             never writes there. No configuration change was made and none \
             would help: pointing a client at a different directory is a state \
             migration, not a repair."
        }
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The artifact this adapter names, by id.
    fn artifact<'a>(adapter: &'a Adapter, id: &str) -> &'a Artifact {
        adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == id)
            .expect(id)
    }

    /// A home that exists on no machine: the path logic is pure string
    /// composition, so the test is hermetic on any host (rule 26 — no machine
    /// path, no dependency on the author's box).
    const HOME: &str = "/nonexistent-home";

    /// Every documented fixed-path surface is named, and this is not an
    /// unresearched stub: kiro publishes its config paths and its failure
    /// table, so the record carries facts rather than a guess.
    #[test]
    fn the_adapter_names_the_documented_surfaces() {
        let adapter = kiro(HOME);
        assert_eq!(adapter.slug, "kiro");
        assert_eq!(adapter.display, "Kiro");
        assert!(
            !adapter.unresearched,
            "the docs publish the config surface, so this is not a stub"
        );
        let ids: Vec<&str> = adapter.artifacts.iter().map(|a| a.id).collect();
        for expected in ["settings", "mcp", "credentials", "sandbox", "relocation"] {
            assert!(
                ids.contains(&expected),
                "{expected} is a documented surface"
            );
        }
    }

    /// Every artifact resolves under the one Kiro home, on the host's own
    /// separator — never an absolute path from any one machine (rule 54), and
    /// never a relative path in the working directory.
    #[test]
    fn every_path_resolves_under_the_kiro_home() {
        let separator = std::path::MAIN_SEPARATOR;
        let expected = format!("{HOME}{s}.kiro{s}settings{s}cli.json", s = separator);
        assert_eq!(
            settings_path(HOME),
            expected,
            "the global CLI settings file"
        );
        assert_eq!(
            mcp_path(HOME),
            format!("{HOME}{s}.kiro{s}settings{s}mcp.json", s = separator)
        );
        assert_eq!(
            sandbox_path(HOME),
            format!("{HOME}{s}.kiro{s}settings{s}sandbox.json", s = separator)
        );
        assert_eq!(
            secrets_path(HOME),
            format!("{HOME}{s}.kiro{s}secrets.json", s = separator)
        );
        let adapter = kiro(HOME);
        for artifact in &adapter.artifacts {
            assert!(
                Path::new(&artifact.path).starts_with(HOME),
                "{} resolves under the home: {}",
                artifact.id,
                artifact.path
            );
            assert!(
                artifact.path.contains(".kiro"),
                "{} names the Kiro tree: {}",
                artifact.id,
                artifact.path
            );
        }
    }

    /// A home with no value resolves to nothing: a target with no home is not
    /// a target, never a relative path in the working directory.
    #[test]
    fn an_empty_home_names_no_path() {
        let adapter = kiro("");
        for artifact in &adapter.artifacts {
            assert!(
                artifact.path.is_empty(),
                "{} must resolve to nothing, not to a relative path",
                artifact.id
            );
        }
    }

    /// The relocation variable is declared once, names what it shadows, and is
    /// never gated on installation: discovery follows the relocated root, a
    /// repair never writes under it.
    #[test]
    fn the_relocation_variable_is_declared_and_never_gated() {
        let adapter = kiro(HOME);
        let artifact = artifact(&adapter, "relocation");
        assert_eq!(artifact.relocation_vars, ["KIRO_HOME"]);
        assert_eq!(artifact.default_roots, [".kiro"], "what it shadows");
        assert!(
            !artifact.gate_installed,
            "discovery follows the relocated root; a repair never writes under it"
        );
    }

    /// The secret store is presence-only: a shape the tool may check and never
    /// write, with no key names invented for a store kiro does not document.
    #[test]
    fn the_credential_store_is_presence_only() {
        let adapter = kiro(HOME);
        let artifact = artifact(&adapter, "credentials");
        assert_eq!(artifact.shape, Shape::SecretStore);
        assert!(
            !crate::recovery::adapters::shape_is_parseable(artifact.shape),
            "an unparseable shape has no restore verb, so the tool reports it"
        );
        assert!(
            artifact.credential_keys.is_empty(),
            "kiro documents no key names inside secrets.json, so none are guessed"
        );
    }

    /// The posture separates what kiro fixes itself from what it hides: the
    /// agent upgrade is the client's own act, and everything else is a report
    /// the tool is the only alarm for.
    #[test]
    fn the_posture_separates_what_kiro_fixes_from_what_it_hides() {
        let adapter = kiro(HOME);
        assert_eq!(
            adapter.self_heals,
            vec![FailureClass::SchemaDrift],
            "the V2→V3 agent upgrade runs at launch while \
             chat.enableAutoAgentUpgrade is on (kiro/messages.md:65)"
        );
        assert_eq!(
            adapter.fatal,
            vec![FailureClass::ConfigCorrupt],
            "a corrupt cli.json has no documented fallback and no backup set"
        );
        for expected in [
            FailureClass::PluginMcpBroken,
            FailureClass::CredentialInvalid,
            FailureClass::PathRelocated,
            FailureClass::EnvConfigInvalid,
            FailureClass::ProviderQuotaExhausted,
            FailureClass::TrustApprovalLoss,
        ] {
            assert!(
                adapter.degrades_silently.contains(&expected),
                "{expected} hides: the tool is the only alarm"
            );
        }
    }

    /// Rule 51: every condition names a route out. A row with no action, no
    /// destination or no citation is a failure reported with none, which is the
    /// defect this table exists to prevent.
    #[test]
    fn every_condition_names_a_route_out() {
        for condition in CONDITIONS {
            assert!(
                !condition.signal.is_empty(),
                "a condition is matched on its own words"
            );
            assert!(!condition.action.is_empty(), "{}", condition.signal);
            assert!(!condition.destination.is_empty(), "{}", condition.signal);
            assert!(!condition.evidence.is_empty(), "{}", condition.signal);
            if condition.hard_block {
                assert_ne!(
                    condition.destination, "none",
                    "{} is a hard block: it names where the operator must go",
                    condition.signal
                );
            }
        }
    }

    /// A signal names exactly one condition: an ambiguous lookup would let two
    /// different routes out compete for the same words.
    #[test]
    fn every_signal_names_exactly_one_condition() {
        for condition in CONDITIONS {
            assert_eq!(
                CONDITIONS
                    .iter()
                    .filter(|other| other.signal == condition.signal)
                    .count(),
                1,
                "{} is named once",
                condition.signal
            );
        }
    }

    /// Every class a condition maps to is a class this adapter declares, so a
    /// report can never carry a class the client's posture does not name.
    #[test]
    fn every_class_a_condition_names_is_a_class_the_adapter_declares() {
        let adapter = kiro(HOME);
        for condition in CONDITIONS {
            let Some(class) = condition.class else {
                continue;
            };
            assert!(
                adapter.self_heals.contains(&class)
                    || adapter.degrades_silently.contains(&class)
                    || adapter.fatal.contains(&class),
                "{} maps to {class}, which the adapter must declare in a posture \
                 list",
                condition.signal
            );
        }
    }

    /// The lookup matches the client's own words and answers `None` for
    /// anything that is not a kiro condition, rather than inventing one.
    #[test]
    fn a_signal_is_recognised_and_an_unknown_one_is_not() {
        let startup = condition("exit 3").expect("the documented MCP startup failure");
        assert_eq!(startup.class, Some(FailureClass::PluginMcpBroken));
        assert!(
            !startup.hard_block,
            "repairing the server or dropping the flag clears it"
        );
        let disabled = condition("disabled").expect("the operator's own toggle");
        assert!(
            disabled.class.is_none() && !disabled.hard_block,
            "a disabled server is not a finding and never a hard block"
        );
        let granted = condition("Not granted by your organization").expect("the org grant");
        assert_eq!(granted.class, Some(FailureClass::TrustApprovalLoss));
        assert!(
            granted.hard_block,
            "no local edit clears an org grant the admin has not given"
        );
        assert!(
            condition("no-such-signal").is_none(),
            "a signal that is not kiro's gets no invented route out"
        );
    }

    /// The hard-block filter is exactly the conditions no local edit clears —
    /// and for kiro that set is dominated by the account side.
    #[test]
    fn the_hard_blocks_are_the_ones_no_local_edit_clears() {
        let blocks = hard_blocks();
        assert!(
            !blocks.is_empty(),
            "kiro documents conditions the tool cannot clear"
        );
        for block in &blocks {
            assert!(block.hard_block, "{}", block.signal);
        }
        for expected in [
            "credits or plan limit reached",
            "Not granted by your organization",
            "Stored client secret refused",
            "API-key generation turned off",
            "model not on the org approved list",
            "OAuth issuer mismatch",
            "No identity provider is available for enterprise sign-in.",
        ] {
            assert!(
                blocks.iter().any(|block| block.signal == expected),
                "{expected} is an account-side hard block with a named route out"
            );
        }
    }

    /// The per-class action string names kiro's destination and says nothing
    /// was changed — the §4 template's closing sentence is load-bearing, and
    /// the account-side classes add that no change *would* help.
    #[test]
    fn the_action_string_names_the_route_and_the_no_change_fact() {
        for class in [
            FailureClass::ConfigCorrupt,
            FailureClass::PartialWrite,
            FailureClass::SchemaDrift,
            FailureClass::StateLoss,
            FailureClass::SessionDbCorrupt,
            FailureClass::CredentialInvalid,
            FailureClass::StaleBackup,
            FailureClass::PluginMcpBroken,
            FailureClass::LockHeld,
            FailureClass::TrustApprovalLoss,
            FailureClass::ProviderEndpointDead,
            FailureClass::EnvConfigInvalid,
            FailureClass::ProviderQuotaExhausted,
            FailureClass::PathRelocated,
        ] {
            let action = action_for(class);
            assert!(!action.is_empty(), "{class} names a route out");
            assert!(
                action.contains("No configuration change was made"),
                "{class} says so: {action}"
            );
        }
        let quota = action_for(FailureClass::ProviderQuotaExhausted);
        assert!(
            quota.contains("none would help") && quota.contains("billing"),
            "the account-side block names its destination: {quota}"
        );
        let corrupt = action_for(FailureClass::ConfigCorrupt);
        assert!(
            corrupt.contains("kiro-cli settings open"),
            "the corrupt-settings block names the client's own repair command"
        );
        let relocated = action_for(FailureClass::PathRelocated);
        assert!(
            relocated.contains("KIRO_HOME") && relocated.contains("state migration"),
            "the relocation block names the variable and why it is not a repair"
        );
    }
}
