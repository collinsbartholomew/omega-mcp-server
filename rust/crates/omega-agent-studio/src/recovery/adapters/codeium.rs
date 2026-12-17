//! codeium — the client whose whole configuration surface belongs to somebody
//! else: the IDE.
//!
//! Codeium (Exafunction, Inc.) is a closed-source *service* whose clients are
//! open-source editor plugins. The corpus records two of them, both official
//! Exafunction repositories and both archived by the vendor: the JetBrains
//! plugin (`github.com/Exafunction/CodeiumJetBrains`, Kotlin, archived
//! 2026-01-26) and the Emacs package (`github.com/Exafunction/codeium.el`,
//! archived 2025-06-27). The VS Code plugin is closed-source and
//! marketplace-only, and whether it reads any file-based config is explicitly
//! **not established** (`codeium/behaviours.md`, "Not established"). The corpus
//! also records that **no CLI exists**: "Any CLI: Codeium's plugins expose none
//! in these repositories (the language server is a separate binary whose flags
//! are not published here)" (`codeium/behaviours.md`, "Not established"). The
//! only *process* half of this client is therefore the **local language
//! server**, a separate binary the plugin downloads — that is the surface this
//! module's second branch of named conditions covers, and it is where the two
//! halves fail differently.
//!
//! Nothing this client persists is a file the tool can name with a verified
//! path. The corpus records the config path as **UNVERIFIED on all three
//! platforms** (`codeium/README.md`; `rust/configs/software.40.md:40`: "UNVERIFIED
//! (docs.codeium.com page identical to windsurf docs; no config-file doc)"), and
//! what the plugin actually persists is:
//!
//! - IDE properties in the host's own `PropertiesComponent`
//!   ([`API_KEY_PROPERTY`], [`LANGUAGE_CONFIG_PROPERTY`], and the two enterprise
//!   endpoint properties [`API_SERVER_URL_PROPERTY`]/[`PORTAL_URL_PROPERTY`]),
//! - the plugin's own `@State` storage file, [`SETTINGS_STORAGE_NAME`]
//!   (`AppSettingsState.kt`), which "is the only file the plugin owns",
//! - and, on Emacs, Elisp variables in the user's own init and auth-sources.
//!
//! **So every artifact this adapter names is [`Shape::IdeProperty`]**, and that
//! is the whole design: design §2 says an `ide-property` artifact "can only be
//! *reported*, because writing it means guessing the host's serialisation", and
//! `runner::is_whole` answers `true` for that shape, so no restore verb can
//! ever be licensed over it. Rule 40 (never rewrite what the tool does not own)
//! and rule 52 (never write what you cannot parse) both land on the same place
//! here. The value this adapter delivers is therefore rule 51: every documented
//! condition is *named*, with the exact action and the exact destination, and
//! the naming is [`NAMED_BLOCKS`].
//!
//! ## The two vocabularies, drawn for this client
//!
//! | vocabulary | here | reported as |
//! | --- | --- | --- |
//! | **Provider** (status codes, account) | the credential is grant-less, revoked or seat-less; the free/teams tier's account-side limit | an account destination: the sign-in page the plugin opens, or the Codeium account / enterprise portal admin. Never a crash, never a reinstall, never a "buy a subscription" for a condition a sign-in clears. |
//! | **Software** (runtime) | a malformed IDE property, a dead language-server process, a failed download, a silent endpoint fallback, an indexing limit | a client destination: the editor, the plugin's own toggle, the settings field. Never phrased as though the operator needed to change a plan. |
//!
//! [`NAMED_BLOCKS`] carries the split in data ([`NamedBlock::vocabulary`]) and
//! this module's tests enforce it: a `Software` block's action may never name a
//! subscription, plan, quota, billing or seat remedy, and a `Provider` block's
//! action may never name a restart, reinstall, corruption or parse failure. The
//! split is not decoration — the two failure families that look identical to a
//! reader (an empty `codeium.api_key` and a free-tier limit) have opposite
//! remedies and opposite destinations.
//!
//! Contract: `rust/verify/research/RECOVERY-REGISTRY-DESIGN.md` §2 (the adapter
//! record), `RECOVERY-REMAINING-CLASSES.md` (the 13 classes), AGENTS.md rules
//! 40, 51, 52 and 54.

use crate::recovery::adapters::{Adapter, Artifact, Shape};
use crate::recovery::registry::FailureClass;

/// The IDE property holding the API key (`PERSISTED_API_KEY_NAME`).
///
/// `logout()` removes it with `unsetValue`, and `isLoggedIn()` re-reads it at
/// startup and marks the plugin logged-in with no prompt — so the session
/// survives restarts purely through this key
/// (`codeium/behaviours.md`, "API key storage"; `CodeiumAuthService.kt`).
pub const API_KEY_PROPERTY: &str = "codeium.api_key";

/// The per-language enable map, a JSON string of language id → boolean.
///
/// The absent-value fallback is `{"*": true}`, and toggling removes the entry
/// again when it equalises the default (`codeium/behaviours.md`, "Per-language
/// enable map"; `CodeiumStatusService.kt`).
pub const LANGUAGE_CONFIG_PROPERTY: &str = "codeium.language_configuration";

/// The absent-value fallback of the per-language map: every language enabled.
///
/// This constant is why blanking a malformed [`LANGUAGE_CONFIG_PROPERTY`] is the
/// forbidden direction — it is a silent policy change that enables everything
/// (`SOFTWARE-REPAIR-SURFACE.md` §RISK, "Clear a malformed IDE property to make
/// a client start").
pub const LANGUAGE_CONFIG_DEFAULT: &str = "{\"*\": true}";

/// The enterprise plugin id whose presence switches every endpoint.
///
/// `hasEnterprisePlugin()` tests for it; when absent the defaults are
/// [`DEFAULT_API_SERVER_URL`] and [`DEFAULT_WEBSITE_URL`]
/// (`codeium/behaviours.md`, "Enterprise vs SaaS selection";
/// `CodeiumStatusService.kt:32-91`).
pub const ENTERPRISE_PLUGIN_ID: &str = "com.codeium.enterprise";

/// The enterprise API server URL property, unset → the SaaS default is used.
pub const API_SERVER_URL_PROPERTY: &str = "com.codeium.apiServerUrl";

/// The enterprise portal URL property, unset → the SaaS default is used.
pub const PORTAL_URL_PROPERTY: &str = "com.codeium.portalUrl";

/// The plugin's own `@State` storage filename — "the only file the plugin owns".
///
/// `@State(name = "com.codeium.intellij.settings.AppSettingsState",
/// storages = [Storage("CodeiumSettings.xml")])` carries `chatInlayEnabled`
/// (default true), `indexingEnabled` (default false) and `indexingMaxFileCount`
/// (default 5000) (`codeium/behaviours.md`, "IDE settings file";
/// `AppSettingsState.kt`).
pub const SETTINGS_STORAGE_NAME: &str = "CodeiumSettings.xml";

/// The SaaS API server the client falls back to.
pub const DEFAULT_API_SERVER_URL: &str = "https://server.codeium.com";

/// The SaaS website whose `/profile` page is the sign-in surface.
pub const DEFAULT_WEBSITE_URL: &str = "https://www.codeium.com";

/// The token → API-key exchange, whose response's `api_key` is persisted.
///
/// The plugin "maps no HTTP statuses to user-visible states (failures surface as
/// the generic 'Failed to authenticate to Codeium')"
/// (`codeium/status-codes.md`, "Not established"), which is why this client
/// cannot tell a revoked key from a transient failure and the tool must not
/// guess on its behalf.
pub const REGISTER_ENDPOINT: &str = "https://api.codeium.com/register_user/";

/// The enterprise seat-management RPC the same flow POSTs to.
pub const ENTERPRISE_REGISTER_METHOD: &str =
    "exa.seat_management_pb.SeatManagementService/RegisterUser";

/// The Emacs variable naming the enterprise API URL.
pub const EMACS_API_URL: &str = "codeium-api-url";

/// The Emacs variable naming the enterprise portal URL.
pub const EMACS_PORTAL_URL: &str = "codeium-portal-url";

/// The Emacs credential variable, the file-based half of the Emacs channel.
pub const EMACS_API_KEY: &str = "codeium/metadata/api_key";

/// The JetBrains IDE configuration root, per platform.
///
/// The corpus verifies **no** config path for this client on any platform
/// (`codeium/README.md`), so this is the platform's own JetBrains root and not
/// a path read from the client's documentation. The per-product segment
/// (`<Product><Version>/`) belongs to whichever IDE the plugin runs in and is
/// discovered by [`codeium_settings_candidates`], never assumed: a report names
/// a path that was found, or it names the property and says the store is the
/// IDE's own.
///
/// Rule 54: the value is resolved from the home the caller already resolved, so
/// there is no `cfg(windows)` branch in a caller and no path from any one
/// machine. An unconfigured home resolves to nothing rather than to a relative
/// path in the working directory.
pub fn jetbrains_config_root(home: &str, macos: bool) -> String {
    if home.is_empty() {
        // An unconfigured home must not resolve to a relative path in the
        // working directory: a target with no home is not a target.
        return String::new();
    }
    let separator = std::path::MAIN_SEPARATOR;
    if cfg!(windows) {
        format!("{home}{separator}AppData{separator}Roaming{separator}JetBrains")
    } else if macos {
        format!("{home}{separator}Library{separator}Application Support{separator}JetBrains")
    } else {
        format!("{home}{separator}.config{separator}JetBrains")
    }
}

/// The root on the host this binary was built for, which is what a real sweep
/// runs against. A test drives the parameter form so every variant is provable
/// on whichever host compiles it.
pub fn jetbrains_config_root_here(home: &str) -> String {
    jetbrains_config_root(home, cfg!(target_os = "macos"))
}

/// Every [`SETTINGS_STORAGE_NAME`] found under the JetBrains root, discovered.
///
/// The product directory is the IDE's own, so the only honest path is one that
/// was found on disk. The walk is one directory deep — the product directories
/// are the root's direct children and each holds its `options/` — because a
/// deeper sweep of a user's home is a cost the design does not ask for
/// (AGENTS.md rule 37: resources are capped). An absent root answers an empty
/// set: a client that is not installed is skipped, not failed.
pub fn codeium_settings_candidates(root: &str) -> Vec<String> {
    let mut found = Vec::new();
    if root.trim().is_empty() {
        return found;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return found;
    };
    for entry in entries.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        let candidate = entry.path().join("options").join(SETTINGS_STORAGE_NAME);
        if candidate.is_file() {
            found.push(candidate.to_string_lossy().into_owned());
        }
    }
    found.sort();
    found
}

/// Codeium: the plugin's storage is IDE-owned, so the adapter reports and names
/// the route out for every documented condition.
///
/// The buckets are read from the corpus's own verdicts rather than invented
/// here: `CONFIG-CORRUPT` is *fatal* for this client (a malformed
/// [`LANGUAGE_CONFIG_PROPERTY`] "is **not caught in `init`** — the plugin would
/// throw during construction", `RECOVERY-REGISTRY-DESIGN.md` §1's fatal column,
/// `SOFTWARE-REPAIR-SURFACE.md:87`), and `CREDENTIAL-INVALID` *degrades
/// silently* ("Disconnected from Codeium Server" → empty list, editor not
/// blocked; a single login prompt guarded by an `AtomicBoolean` that expires on
/// action). Nothing goes in `self_heals`: the client documents **no** recovery
/// that preserves evidence — no backup, no quarantine, no retry, no reset — and
/// the one recovery it implies (blank the malformed property) is the destructive
/// direction the corpus names as forbidden.
///
/// `ProviderQuotaExhausted` is declared as a *documented silence*, exactly
/// amazon-q's precedent: the plugin sources "contain no rate-limit handling or
/// headers parsing" and the free tier's limits "were account-side and are not
/// published", so the tool is the only alarm this client has. The class is
/// decided from recorded evidence only, the tool never places a call to test a
/// quota, and the destination is the account — never a client-side repair, and
/// never phrased as a crash.
pub fn codeium(home: &str) -> Adapter {
    // One store, named three ways: the property that must parse, the property
    // that must hold a credential, and the one file the plugin owns. All three
    // are `ide-property` shaped, so all three are report-only.
    let store = jetbrains_config_root_here(home);
    Adapter {
        slug: "codeium",
        display: "Codeium",
        artifacts: vec![
            Artifact {
                id: "language-config",
                path: store.clone(),
                shape: Shape::IdeProperty,
                // The property is the per-language enable map whose parse fails
                // uncaught during construction, which is this client's fatal
                // class. The verb ceiling is report: the store is the IDE's.
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "credentials",
                path: store.clone(),
                shape: Shape::IdeProperty,
                gate_installed: true,
                // Declarative today: `detect_credential_invalid` gates on
                // `SecretStore | KeychainEntry` (`classify.rs:506`), so an
                // ide-property credential is a reported shared-code gap. The key
                // is carried here so a report names the property rather than a
                // guess, and so the arm lands as data when it does.
                credential_keys: &[API_KEY_PROPERTY],
                ..Artifact::bare()
            },
            Artifact {
                id: "settings",
                path: store,
                shape: Shape::IdeProperty,
                // The plugin's own `@State` XML store, the only file it owns.
                gate_installed: true,
                ..Artifact::bare()
            },
        ],
        // No client-documented recovery preserves evidence here, so nothing is
        // licensed for the automatic subset.
        self_heals: vec![],
        degrades_silently: vec![
            FailureClass::CredentialInvalid,
            FailureClass::ProviderQuotaExhausted,
        ],
        fatal: vec![FailureClass::ConfigCorrupt],
        unresearched: false,
    }
}

/// The browser sign-in URL the plugin opens, in the client's own shape.
///
/// `$websiteUrl/profile?response_type=token&redirect_uri=http://127.0.0.1:$port/auth&state=$uuid&scope=openid%20profile%20email&redirect_parameters_type=query`
/// (`codeium/messages.md`, "Auth-flow URL shapes"; `CodeiumAuthService.kt`,
/// `login`). An OAuth implicit-token flow: the localhost redirect collects the
/// token and the plugin exchanges it at [`REGISTER_ENDPOINT`] for the `api_key`
/// it persists under [`API_KEY_PROPERTY`].
pub fn browser_login_url(website: &str, port: u16, state: &str) -> String {
    format!(
        "{website}/profile?response_type=token&redirect_uri=http://127.0.0.1:{port}/auth\
         &state={state}&scope=openid%20profile%20email&redirect_parameters_type=query"
    )
}

/// The manual-token URL, for a host where the localhost redirect cannot work.
///
/// `$websiteUrl/profile?response_type=token&redirect_uri=jetbrains-show-auth-token&state=a&scope=openid%20profile%20email&redirect_parameters_type=query`
/// (`codeium/messages.md`; `CodeiumAuthService.kt`, `provideAuthToken`). The
/// token is pasted into `ProvideAuthTokenDialog` instead of being collected on a
/// loopback port, so a remote or headless host has the same route out.
pub fn manual_token_url(website: &str) -> String {
    format!(
        "{website}/profile?response_type=token&redirect_uri=jetbrains-show-auth-token\
         &state=a&scope=openid%20profile%20email&redirect_parameters_type=query"
    )
}

/// Which vocabulary a named condition belongs to.
///
/// The operator's standing distinction (`ADAPTER-BUILD-TRACKER.md`, "The two
/// vocabularies"): a **provider** condition is the upstream's answer — a
/// credential that cannot serve, a plan, a spend limit, a revoked key — and the
/// remedy is something the operator changes on the account. A **software**
/// condition is the client's own runtime — a property that will not parse, a
/// process that is not running, a value silently coerced — and the remedy is
/// something the operator changes in the editor.
///
/// The two look identical to a reader (an empty key and an exhausted tier both
/// mean "no completions"), which is why the split is data here and why
/// [`Provider`] blocks may never name a restart, reinstall or corruption while
/// [`Software`] blocks may never name a subscription, plan, quota, billing or
/// seat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vocabulary {
    /// The account's to change: the credential, the plan, the seat.
    Provider,
    /// The client's own runtime: its properties, its processes, its settings.
    Software,
}

/// One condition this client documents that the registry has no class for.
///
/// Every one of these is a **named** failure: the registry's fourteen classes
/// decide by reading an artifact, and for Codeium the artifact is an IDE-owned
/// store the tool cannot read, so the named arm is what rule 51 requires — the
/// surface names the route out instead of reporting a failure with none.
#[derive(Clone, Copy, Debug)]
pub struct NamedBlock {
    /// The client's own status text, verbatim where the corpus quotes it. This
    /// is the key [`named_block`] looks up, so a report matches on the words the
    /// operator actually saw rather than on the tool's paraphrase.
    pub condition: &'static str,
    /// Which vocabulary the remedy belongs to.
    pub vocabulary: Vocabulary,
    /// Whether the client cannot serve again until the operator acts. A `false`
    /// here is a state that clears itself (a reconnect, an informational
    /// message, the client's own default), and saying so is what stops the tool
    /// from crying wolf or from waiting silently.
    pub hard: bool,
    /// The exact action, in the operator's hands.
    pub action: &'static str,
    /// The exact destination: the page, the dialog, the field or the file.
    pub destination: &'static str,
    /// Where the row was read from, so a reviewer can re-derive it.
    pub evidence: &'static str,
}

/// Every condition this client documents that the registry cannot decide by
/// reading an artifact — plus the conditions its own sources establish as
/// *absent* rather than unknown.
///
/// The register is exhaustive by construction: it walks the JetBrains plugin's
/// state machine (`codeium/status-codes.md`), the Emacs package's message
/// catalogue (`codeium/messages.md`), the behaviour rows (`codeium/behaviours.md`),
/// and the plugin's own settings store. Where a condition *clears itself* the
/// entry says so, because reporting a self-clearing state as a hard block is
/// how a tool trains its operator to ignore it.
pub const NAMED_BLOCKS: &[NamedBlock] = &[
    // ------------------------------------------------- the account's to change
    NamedBlock {
        condition: "Please log in to Codeium to use the plugin.",
        vocabulary: Vocabulary::Provider,
        hard: true,
        action: "Click **Log in** in the *Codeium* notification or in the status-bar \
                 widget and complete the page the plugin opens; the browser flow collects \
                 the token on the loopback redirect and the plugin exchanges it for the API \
                 key it then stores itself.",
        destination: "https://www.codeium.com/profile?response_type=token&redirect_uri=\
                     http://127.0.0.1:<port>/auth&scope=openid%20profile%20email&\
                     redirect_parameters_type=query — the enterprise portal when \
                     com.codeium.portalUrl is set",
        evidence: "codeium/status-codes.md CODEIUM_STATE_WARNING; CodeiumAuthService.kt \
                   (maybeShowLoginPrompt)",
    },
    NamedBlock {
        condition: "Not logged into Codeium",
        vocabulary: Vocabulary::Provider,
        hard: true,
        action: "Log in first: the plugin throws when it builds a request with no key, so \
                 the request never leaves the editor. Blanking or inventing the stored key \
                 is the silent policy change the tool refuses to make.",
        destination: "the **Log in** action in the *Codeium* notification or the \
                     status-bar widget",
        evidence: "codeium/messages.md ERROR state + Exception(\"API key is empty\"); \
                   LanguageServerService.kt (getMetadata)",
    },
    NamedBlock {
        condition: "Failed to authenticate to Codeium",
        vocabulary: Vocabulary::Provider,
        hard: true,
        action: "Retry the login and check the network path to the auth host. The plugin \
                 maps no HTTP status at all, so a revoked key, a refused request and a \
                 transient failure arrive as this one sentence; the tool reports it \
                 verbatim and never benches the account for a condition a retry clears.",
        destination: "https://api.codeium.com/register_user/ (SaaS), or the enterprise \
                     seat-management RPC under the configured apiServerUrl",
        evidence: "codeium/status-codes.md \"Not established\" (no HTTP statuses mapped); \
                   CodeiumAuthService.kt catch blocks",
    },
    NamedBlock {
        condition: "account-side limit, no client-visible status (free/teams tier)",
        vocabulary: Vocabulary::Provider,
        hard: true,
        action: "Wait for the account's own reset, or change the tier with whoever holds \
                 the account. The plugin publishes no rate-limit or quota surface, so the \
                 tool cannot see the limit, must not bench the account for it, and must \
                 never call the service to test it.",
        destination: "the Codeium account at https://www.codeium.com, or the enterprise \
                     portal admin who grants seats (com.codeium.portalUrl)",
        evidence: "codeium/behaviours.md \"No documented rate-limit surface\"; \
                   codeium/status-codes.md \"Not established\" (quota values)",
    },
    NamedBlock {
        condition: "enterprise seat unavailable (RegisterUser refused)",
        vocabulary: Vocabulary::Provider,
        hard: true,
        action: "Ask the administrator of the self-hosted deployment to grant a seat: \
                 registration is a seat-management call that only that administrator can \
                 satisfy, and no number of retries will make it succeed.",
        destination: "the enterprise portal's seat management, at the \
                     exa.seat_management_pb.SeatManagementService/RegisterUser RPC",
        evidence: "codeium/messages.md \"register request\" (enterprise branch)",
    },
    // ------------------------------------------- the editor's own to change
    NamedBlock {
        condition: "Redirect URI is empty. Cannot log in.",
        vocabulary: Vocabulary::Software,
        hard: true,
        action: "Restart the IDE so the auth port is bound and the redirect URI is set; \
                 if the same warning returns, the loopback port cannot be bound and the \
                 manual token flow is the route out.",
        destination: "ProvideAuthTokenDialog, reached from the profile page with \
                     redirect_uri=jetbrains-show-auth-token",
        evidence: "codeium/messages.md log warning; CodeiumAuthService.kt (login)",
    },
    NamedBlock {
        condition: "com.codeium.apiServerUrl is not set for the enterprise plugin",
        vocabulary: Vocabulary::Software,
        hard: true,
        action: "Set the two enterprise endpoint properties so the plugin stops falling \
                 back to the SaaS default. Until they are set a self-hosted install \
                 silently talks to https://server.codeium.com, which is the failure the \
                 log line is actually reporting.",
        destination: "the self-hosted deployment's own portal URL, from its \
                     administrator; on Emacs the same two values are codeium-api-url \
                     (<PORTAL URL>/_route/api_server) and codeium-portal-url",
        evidence: "codeium/behaviours.md \"Enterprise endpoint override\"; \
                   CodeiumStatusService.kt:64-90",
    },
    NamedBlock {
        condition: "com.codeium.portalUrl is not set for the enterprise plugin",
        vocabulary: Vocabulary::Software,
        hard: true,
        action: "Set the portal property: until it is set the plugin opens the SaaS \
                 website for sign-in instead of the self-hosted portal, so a \
                 self-hosted user is sent to the wrong account.",
        destination: "the self-hosted deployment's portal URL; on Emacs, \
                     codeium-portal-url",
        evidence: "codeium/status-codes.md \"Enterprise config missing\"; \
                   CodeiumStatusService.kt (getWebsiteUrl)",
    },
    NamedBlock {
        condition: "Disconnected from Codeium Server",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Reconnect and wait: the plugin re-establishes the language-server \
                 connection on its own and completions resume, which is why it returns an \
                 empty list rather than blocking the editor.",
        destination: "the Codeium language-server restart, only if the ERROR state does \
                     not clear on its own",
        evidence: "codeium/status-codes.md CODEIUM_STATE_ERROR (connection); \
                   LanguageServerService.kt",
    },
    NamedBlock {
        condition: "gRPC abort surfaced through showAbortErrorNotification",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Read the notification: it carries the gRPC status and the request id \
                 the support desk asks for, and the call returns an empty completion \
                 list. The next completion may well succeed.",
        destination: "the IDE notification, plus the request id and session id the \
                     plugin attaches to every request (LanguageServerService.kt, \
                     getMetadata)",
        evidence: "codeium/status-codes.md gRPC abort row; codeium/behaviours.md \
                   \"Streaming\"",
    },
    NamedBlock {
        condition: "malformed codeium.language_configuration (uncaught in init)",
        vocabulary: Vocabulary::Software,
        hard: true,
        action: "Toggle Codeium for the affected language back to its default so the \
                 plugin removes the stored entry — its own rule is that a value equal to \
                 the default is removed — and then restart the IDE, because the throw \
                 happens during construction. Blanking the property is the forbidden \
                 direction: the absent-value fallback is {\"*\": true}, which enables \
                 every language, and there is no backup.",
        destination: "the Codeium per-language toggle in the IDE's status-bar widget; \
                     the property itself is codeium.language_configuration in the IDE's \
                     own property store",
        evidence: "codeium/behaviours.md \"Malformed language config\" and \
                   \"Per-language enable map\"; SOFTWARE-REPAIR-SURFACE.md §RISK",
    },
    // ------------------------------------- the language server, the process half
    //
    // The corpus records no CLI for this client ("Any CLI: Codeium's plugins
    // expose none in these repositories"), so the process half is the **local
    // language server** — a separate binary the plugin ships or downloads
    // (`codeium/behaviours.md`, "Local language server"). It fails in its own
    // ways, none of which any of the fourteen classes can decide from an
    // artifact, so each is named here.
    NamedBlock {
        condition: "codeium-state is not alive! %s",
        vocabulary: Vocabulary::Software,
        hard: true,
        action: "Restart the mode, and if the state stays dead reinstall the language \
                 server: that subprocess is what produces completions, so waiting does \
                 nothing while it is gone.",
        destination: "the plugin's own install command (codeium-install), then the mode \
                     restart",
        evidence: "codeium/status-codes.md Emacs rows; codeium.el:585",
    },
    NamedBlock {
        condition: "codeium cannot fetch local language server: %s %s",
        vocabulary: Vocabulary::Software,
        hard: true,
        action: "Retry the install and check the network path to the language-server \
                 download host the message names; a partial archive is re-downloaded, \
                 never resumed.",
        destination: "the language-server install path (codeium-install) and the network \
                     path to the download host",
        evidence: "codeium/status-codes.md; codeium.el:636",
    },
    NamedBlock {
        condition: "zlib is unable to decompress",
        vocabulary: Vocabulary::Software,
        hard: true,
        action: "Delete the downloaded archive and re-run the install: a decompression \
                 failure means the archive is wrong, not that the install is half-applied, \
                 so retrying the same bytes fails the same way.",
        destination: "the language-server install path, after removing the partial \
                     download",
        evidence: "codeium/messages.md user-error; codeium.el:646",
    },
    NamedBlock {
        condition: "unable to automatically determine your system, or your system is not \
                    supported yet. Please file an issue on github.",
        vocabulary: Vocabulary::Software,
        hard: true,
        action: "Nothing on the host to fix: the platform is not one the plugin detects, \
                 so the failure leaves the host entirely — file it with the vendor rather \
                 than looking for a setting.",
        destination: "the GitHub issue tracker for the Codeium plugin sources (the \
                     message's own instruction)",
        evidence: "codeium/status-codes.md; codeium.el:118",
    },
    NamedBlock {
        condition: "field %s is set to path %s which is not valid",
        vocabulary: Vocabulary::Software,
        hard: true,
        action: "Correct the configured path so it names a file that exists; the plugin \
                 validates the field and refuses the invalid path rather than guessing a \
                 location for it.",
        destination: "the language-server binary path setting for the plugin",
        evidence: "codeium/status-codes.md; codeium.el:427,431",
    },
    NamedBlock {
        condition: "codeium is already running! are you sure to codeium-install? ",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Answer the prompt; declining it aborts the install and nothing is \
                 changed on disk.",
        destination: "the prompt itself, in the editor",
        evidence: "codeium/messages.md prompt; codeium.el:605",
    },
    NamedBlock {
        condition: "%s already exists; overwrite? ",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Answer the prompt; declining it aborts and the existing file is left \
                 exactly as it was.",
        destination: "the prompt itself, in the editor",
        evidence: "codeium/messages.md prompt; codeium.el:613",
    },
    NamedBlock {
        condition: "%s sent to kill-ring",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Complete the browser sign-in with the URL that was copied to the \
                 clipboard; the copy is a convenience, not a failure.",
        destination: "the sign-in page the clipboard holds",
        evidence: "codeium/messages.md message; codeium.el:574",
    },
    NamedBlock {
        condition: "successfully installed codeium local language server",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Nothing to do: the language server installed.",
        destination: "— (an informational status, named so the surface is complete)",
        evidence: "codeium/status-codes.md; codeium.el:649",
    },
    NamedBlock {
        condition: "invalid name",
        vocabulary: Vocabulary::Software,
        hard: true,
        action: "An internal name check failed and nothing on the host changed; file it \
                 with the vendor rather than working around it.",
        destination: "the GitHub issue tracker for the plugin sources",
        evidence: "codeium/messages.md error; codeium.el:63",
    },
    // ------------------------------------------- the settings store and its limits
    NamedBlock {
        condition: "CodeiumSettings.xml unreadable or truncated",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Leave the file alone and let the IDE rewrite it: the store belongs to the \
                 IDE, its settings revert to the documented defaults (chatInlayEnabled \
                 true, indexingEnabled false, indexingMaxFileCount 5000), and the tool \
                 neither reads nor writes it. The corrupt-file case itself is not \
                 documented, so this is reported, never repaired.",
        destination: "the Codeium settings page in the IDE, which owns the store",
        evidence: "inferred from codeium/behaviours.md \"IDE settings file\" (the @State \
                   store and its defaults); no parse-failure behaviour is documented",
    },
    NamedBlock {
        condition: "indexingMaxFileCount is zero or below",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Set a positive count: zero or below is documented as *unlimited*, and the \
                 client warns that raising the limit may lead to performance issues. This \
                 is a breadth decision, not corruption.",
        destination: "the Codeium settings page, the field labelled \"Indexing Max \
                     Workspace Size (File Count)\", stored in CodeiumSettings.xml",
        evidence: "codeium/behaviours.md \"Indexing scope rule\"; AppSettingsConfigurable.kt",
    },
    NamedBlock {
        condition: "workspace larger than the indexing limit",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Raise the limit or accept partial indexing: indexing stops at the count \
                 (the count ignores .gitignore and binary files), so context is missing \
                 and completions read as the model forgetting the workspace. Nothing is \
                 corrupt and nothing is lost.",
        destination: "the Codeium settings page, \"Indexing Max Workspace Size (File \
                     Count)\"",
        evidence: "inferred from codeium/behaviours.md \"Indexing scope rule\"",
    },
    // ------------------------------------------------------- the Emacs channel
    NamedBlock {
        condition: "Emacs credential channel (codeium/metadata/api_key or auth-sources)",
        vocabulary: Vocabulary::Software,
        hard: true,
        action: "Correct the credential where it is declared: the Elisp variable \
                 codeium/metadata/api_key, or an auth-sources entry of the form \
                 `machine codeium.com login apikey secret <key>`. The file that carries it \
                 is the user's own init or auth-sources, whose path this corpus does not \
                 fix, so the tool names the variables and never writes the file.",
        destination: "the user's Emacs init / auth-sources file, beside codeium-api-url \
                     and codeium-portal-url",
        evidence: "codeium/behaviours.md \"Emacs credential sources\"; codeium.el README",
    },
    NamedBlock {
        condition: "login prompt never appears",
        vocabulary: Vocabulary::Software,
        hard: true,
        action: "The login prompt waits on the language server — the auth service polls \
                 for it once a second before it shows anything — so a plugin that never \
                 prompts is a plugin whose server never came up. Check the install path \
                 and the network before assuming the account is wrong.",
        destination: "the language-server install path, then the **Log in** action in the \
                     status-bar widget",
        evidence: "inferred from codeium/behaviours.md \"Login state machine\" (documented \
                   polling and a single guarded notification)",
    },
    NamedBlock {
        condition: "VS Code channel, unestablished",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Nothing to detect: whether the closed-source marketplace plugin reads \
                 any file-based config is not established from these sources, so the tool \
                 reports the channel as unestablished rather than inventing a path for it.",
        destination: "the VS Code marketplace page and the plugin's own settings screen",
        evidence: "codeium/behaviours.md \"Not established\" (the VS Code plugin)",
    },
    // ------------------------------------------------------- not failures at all
    //
    // Named so the surface does not cry wolf: each of these looks like a
    // failure to a reader and is the client's own documented default.
    NamedBlock {
        condition: "per-language disabled",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Nothing to report: a disabled language gets no completions by the \
                 operator's own configuration, and the plugin reports the enable/disable \
                 events to the server as a routing state.",
        destination: "the Codeium per-language toggle, if the silence was not intended",
        evidence: "codeium/behaviours.md \"Per-language enable map\"; \
                   codeium/status-codes.md \"Per-language disabled\"",
    },
    NamedBlock {
        condition: "absent codeium.language_configuration",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Nothing to report: an absent value is the client's own default \
                 ({\"*\": true}), not corruption — the failure is the *malformed* value, \
                 never the missing one.",
        destination: "— (the client's own default)",
        evidence: "codeium/behaviours.md \"Malformed language config\" (the absent-value \
                   fallback)",
    },
    NamedBlock {
        condition: "indexingEnabled left at its default false",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Nothing to report: indexing is off by default, so an un-indexed workspace \
                 is the client's own behaviour rather than a failure.",
        destination: "the Codeium settings page, if indexing is wanted",
        evidence: "codeium/behaviours.md \"IDE settings file\"",
    },
    NamedBlock {
        condition: "key rehydrated at startup, no prompt shown",
        vocabulary: Vocabulary::Provider,
        hard: false,
        action: "Nothing to report: a machine that logged in once re-reads the key at \
                 startup and marks itself logged-in with no prompt, so the absence of a \
                 prompt is not evidence either way — the stored key is.",
        destination: "the IDE's own property store (codeium.api_key), if a credential \
                     finding is what prompted the question",
        evidence: "codeium/behaviours.md \"Key rehydration\"; CodeiumAuthService.kt \
                   (isLoggedIn)",
    },
    NamedBlock {
        condition: "request identity metadata",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Nothing to report; quote it: the plugin attaches a request id, a session \
                 id, the extension and IDE name and version, the locale and the API key \
                 to every request, so those are the identifiers a support ticket needs.",
        destination: "the request id and session id in the plugin's own logs",
        evidence: "codeium/behaviours.md \"Request identity\"; LanguageServerService.kt \
                   (getMetadata)",
    },
    // ------------------------------- not documented, but plainly possible
    //
    // The operator's instruction is that these lists are a floor rather than a
    // ceiling: a client that fails in ways its own documentation never names
    // still has to be detected and reported. Both rows below are inference,
    // marked as such, and neither is repaired.
    NamedBlock {
        condition: "language-server process left running after an unclean shutdown",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Kill the leftover language-server process by hand and let the plugin \
                 spawn a fresh one; a stale holder is the documented cause of the \
                 \"not alive\" state and of the empty completion list that follows it, \
                 and no file in the corpus records a lock the tool could inspect for it.",
        destination: "the process list of the host (the language server is a separate \
                     binary the plugin downloads), then the plugin's restart",
        evidence: "inferred from codeium/behaviours.md \"Local language server\" and \
                   \"Server disconnect\"; no stale-process behaviour is documented",
    },
    NamedBlock {
        condition: "empty completion list with no visible status",
        vocabulary: Vocabulary::Software,
        hard: false,
        action: "Distinguish the silences before acting: a per-language disable, indexing \
                 off, an un-indexed workspace over the limit, and a dropped server \
                 connection all produce the same empty list. The tool reports which of \
                 those it can see and names the rest rather than guessing.",
        destination: "the Codeium per-language toggle, the \"Indexing Max Workspace Size \
                     (File Count)\" setting, and the plugin's own status widget",
        evidence: "inferred from codeium/behaviours.md (per-language map, indexing scope \
                   rule, server disconnect); the corpus records no other status for a \
                   silent completion",
    },
];

/// The named block for a condition, matched on the client's own words.
///
/// The key is the verbatim status text so a report answers the words the
/// operator actually saw. An unknown condition answers `None` rather than a
/// guess: a client whose documentation does not name the state is reported as
/// unestablished, not paraphrased into someone else's condition.
pub fn named_block(condition: &str) -> Option<NamedBlock> {
    let wanted = condition.trim();
    NAMED_BLOCKS
        .iter()
        .find(|block| block.condition == wanted)
        .copied()
}

/// The operator-action sentence a report renders for a named condition.
///
/// The phrasing follows the design §4 template — name the condition, name the
/// destination, close with "No configuration change was made" — because a bare
/// failure is a defect (AGENTS.md rule 43 and rule 51). A block that is not
/// hard says the state clears on its own, which is what stops a reconnect from
/// being reported as though the operator had to fix it.
pub fn operator_action_for(condition: &str) -> Option<String> {
    let block = named_block(condition)?;
    let rendered = if block.hard {
        format!(
            "Operator action required — Codeium: {}. Destination: {}. \
             No configuration change was made.",
            block.action, block.destination
        )
    } else {
        format!(
            "Codeium: {}. The state clears on its own; the tool reported it rather than \
             waiting silently. If it does not clear: {}. No configuration change was made.",
            block.action, block.destination
        )
    };
    Some(rendered)
}

/// The blocks the operator must act on, in the register's own order.
///
/// This is the surface's answer to "what is left for me to do", and the reason
/// rule 51 is satisfied for a client the tool cannot write a single byte of.
pub fn hard_blocks() -> Vec<NamedBlock> {
    NAMED_BLOCKS
        .iter()
        .filter(|block| block.hard)
        .copied()
        .collect()
}

/// The classes this client does **not** exhibit, each with the reason.
///
/// A declared absence is not an omission: every row here was checked against
/// the corpus before it was written down, and the tool must never flag a client
/// for a class it cannot have. Two of these rows are also contradictions in the
/// corpus, recorded as such rather than quietly resolved.
pub const CLASSES_NOT_EXHIBITED: &[(&'static str, &'static str)] = &[
    (
        "PLUGIN-MCP-BROKEN",
        "established absence: the OSS plugin sources contain no MCP registration \
         surface at all (PLUGIN-MCP-SURFACE.md §28; clients.rs records \"no MCP surface \
         exists — the OSS plugin sources (the full JetBrains tree and codeium.el) contain \
         no MCP registration\"). SOFTWARE-REPAIR-SURFACE.md's class table lists this \
         client in the PLUGIN-MCP-BROKEN fatal column, which contradicts that absence.",
    ),
    (
        "STALE-BACKUP",
        "the plugin keeps no backup or quarantine set of its own and documents no \
         retention rule, so there is nothing to prune and nothing the tool may prune on \
         its own schedule — the language-config property has no backup \
         (SOFTWARE-REPAIR-SURFACE.md §RISK).",
    ),
    (
        "PARTIAL-WRITE",
        "the plugin documents no temp-then-rename write path and no staging file; the \
         only file it owns is the IDE's own @State store, whose writes are the IDE's.",
    ),
    (
        "SCHEMA-DRIFT",
        "no version marker, no migration marker and no legacy key shape is documented for \
         this client.",
    ),
    (
        "STATE-LOSS",
        "no session, history or thread store and no retention window is documented — \
         completions are stateless. SOFTWARE-REPAIR-SURFACE.md:87 lists STATE-LOSS for \
         this client without a store to point at; RECOVERY-REGISTRY-DESIGN.md §1 does \
         not. Recorded here as a contradiction, not followed.",
    ),
    (
        "SESSION-DB-CORRUPT",
        "no local database exists: the state is IDE-owned properties and the IDE's own \
         @State XML store, neither of which the tool reads.",
    ),
    (
        "LOCK-HELD",
        "no lock naming is documented for the plugin; the single login notification is \
         guarded in-process by an AtomicBoolean, not by a lock the tool could inspect.",
    ),
    (
        "TRUST-APPROVAL-LOSS",
        "no approval or trust artifact exists — there is no MCP surface to approve, and \
         the credential is a plain IDE property with no fingerprint binding.",
    ),
    (
        "PROVIDER-ENDPOINT-DEAD",
        "no readable custom-endpoint file surface: the only configurable endpoints are \
         the enterprise IDE properties, which the tool cannot read. Their documented \
         failure mode is a silent fallback to the SaaS default, not a dead host, so the \
         class's dead-registry predicate does not apply.",
    ),
    (
        "ENV-CONFIG-INVALID",
        "no env-only configuration channel is documented: the Emacs channel is Elisp \
         variables in the user's own init and auth-sources, whose path the corpus does \
         not fix, so there is no assignment file to read.",
    ),
    (
        "PATH-RELOCATED",
        "no env var or setting relocates the plugin's state tree; the only relocatable \
         values are the two enterprise endpoint URLs, which point the client at a \
         different deployment rather than moving its state.",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recovery::adapters::shape_is_parseable;

    /// The platform variants of the IDE root, from the one home the tool
    /// resolves. Rule 54: the value comes from the caller's home and the host's
    /// separator, never from a literal on any one machine.
    #[test]
    fn the_ide_root_resolves_per_platform() {
        let linux = jetbrains_config_root("/tmp/agent-home", false);
        assert!(
            linux.ends_with(".config/JetBrains") || linux.ends_with(".config\\JetBrains"),
            "the linux variant: {linux}"
        );
        let macos = jetbrains_config_root("/tmp/agent-home", true);
        assert!(
            macos.contains("Library/Application Support/JetBrains")
                || macos.contains("Library\\Application Support\\JetBrains"),
            "the macOS variant: {macos}"
        );
        let empty = jetbrains_config_root("", false);
        assert!(
            empty.is_empty(),
            "no home is no target, not a relative path"
        );
        assert!(
            !linux.starts_with("/home/"),
            "rule 26: no developer machine"
        );
    }

    /// The store the adapter names is *discovered*, because the product
    /// directory is the IDE's own: a found path is reported, an absent one is
    /// skipped, and neither is guessed.
    #[test]
    fn the_settings_storage_is_discovered_not_assumed() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path().to_string_lossy().into_owned();
        let options = dir.path().join("IntelliJIdea2026.1").join("options");
        std::fs::create_dir_all(&options).expect("options dir");
        std::fs::write(options.join(SETTINGS_STORAGE_NAME), b"<application/>").expect("state file");
        // A sibling product directory with no options dir is not a candidate.
        std::fs::create_dir_all(dir.path().join("PyCharm2026.1")).expect("product dir");
        // Nor is a file sitting directly in the root.
        std::fs::write(dir.path().join(SETTINGS_STORAGE_NAME), b"<application/>")
            .expect("stray file");

        let found = codeium_settings_candidates(&root);
        assert_eq!(found.len(), 1, "only the real store: {found:?}");
        assert!(found[0].ends_with(SETTINGS_STORAGE_NAME), "{found:?}");
        assert_eq!(codeium_settings_candidates(""), Vec::<String>::new());
    }

    /// An absent root is a client that is not installed: skipped, not failed.
    #[test]
    fn an_absent_root_yields_no_candidates() {
        let dir = tempfile::tempdir().expect("temp dir");
        let missing = dir.path().join("nope");
        assert!(
            codeium_settings_candidates(&missing.to_string_lossy()).is_empty(),
            "nothing installed is nothing found"
        );
    }

    /// The adapter loads, is documented rather than unresearched, and carries
    /// the buckets the corpus's own verdicts imply.
    #[test]
    fn the_adapter_loads_with_its_declared_buckets() {
        let adapter = codeium("/tmp/agent-home");
        assert_eq!(adapter.slug, "codeium");
        assert_eq!(adapter.display, "Codeium");
        assert!(!adapter.unresearched, "257 documented lines is not a stub");
        assert!(!adapter.artifacts.is_empty(), "it names the store it holds");
        assert_eq!(
            adapter.fatal,
            vec![FailureClass::ConfigCorrupt],
            "the malformed language config throws during construction \
             (RECOVERY-REGISTRY-DESIGN.md §1, fatal column)"
        );
        assert!(
            adapter.self_heals.is_empty(),
            "the client documents no recovery that preserves evidence, so nothing is \
             licensed for the automatic subset"
        );
        assert!(
            adapter
                .degrades_silently
                .contains(&FailureClass::CredentialInvalid),
            "an empty credential degrades to no completions rather than blocking the \
             editor"
        );
        assert!(
            adapter
                .degrades_silently
                .contains(&FailureClass::ProviderQuotaExhausted),
            "the account-side limit is a documented silence: the tool is the only alarm"
        );
    }

    /// The verb ceiling: every artifact is `ide-property`, so `is_whole` answers
    /// true for it and no restore, prune or reset can ever be licensed. This is
    /// the safety property the whole design rests on for this client — the
    /// store belongs to the IDE (rule 40) and the tool has never proven it can
    /// parse it (rule 52).
    #[test]
    fn every_artifact_is_report_only_by_shape() {
        let adapter = codeium("/tmp/agent-home");
        for artifact in &adapter.artifacts {
            assert_eq!(
                artifact.shape,
                Shape::IdeProperty,
                "{} is the IDE's own store",
                artifact.id
            );
            assert!(
                !shape_is_parseable(artifact.shape),
                "{}: not text-shaped means no restore verb exists at all",
                artifact.id
            );
            assert!(
                artifact.backups.is_none(),
                "{}: no client-owned backup set, so nothing may be pruned",
                artifact.id
            );
            assert!(
                artifact.schema.is_none() && artifact.lock_name.is_none(),
                "{}: no schema marker and no lock naming is documented",
                artifact.id
            );
            assert!(
                artifact.env_rows.is_empty()
                    && artifact.relocation_vars.is_empty()
                    && artifact.trust_classes.is_empty()
                    && artifact.mcp_entry_key.is_none(),
                "{}: no class's evidence may be manufactured for a store the tool cannot \
                 read",
                artifact.id
            );
        }
    }

    /// The credential property is named so a report can name it, even though
    /// the detector's shape gate means the arm is a reported gap rather than a
    /// detection today.
    #[test]
    fn the_credentials_artifact_names_the_property_it_cannot_write() {
        let adapter = codeium("/tmp/agent-home");
        let credentials = adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == "credentials")
            .expect("the credential artifact");
        assert_eq!(credentials.credential_keys, &[API_KEY_PROPERTY]);
        assert_eq!(credentials.credential_keys, ["codeium.api_key"]);
    }

    /// Rule 54 and rule 26 together: no artifact path is written from a
    /// developer machine, and an unconfigured home yields no path at all.
    #[test]
    fn no_artifact_path_comes_from_a_developer_machine() {
        for home in ["/tmp/agent-home", ""] {
            let adapter = codeium(home);
            for artifact in &adapter.artifacts {
                assert!(
                    !artifact.path.starts_with("/home/"),
                    "rule 26: {} must not carry a machine path ({})",
                    artifact.id,
                    artifact.path
                );
                if home.is_empty() {
                    assert!(
                        artifact.path.is_empty(),
                        "no home is no target: {} resolved to {}",
                        artifact.id,
                        artifact.path
                    );
                }
            }
        }
    }

    /// The rule this whole module exists to obey: a software failure is never
    /// phrased as an account problem, and an account problem is never phrased as
    /// a client repair. The register's own words are the test, so a later edit
    /// that drifts across the line fails here.
    #[test]
    fn the_two_vocabularies_never_mix() {
        // What an account remedy sounds like.
        let account_words = [
            "subscribe",
            "subscription",
            "quota",
            "billing",
            "upgrade",
            "spend",
            "top up",
            "seat",
            "tier",
            "plan",
        ];
        // What a client-side repair sounds like.
        let client_words = [
            "restart",
            "reinstall",
            "re-download",
            "corrupt",
            "crash",
            "truncat",
            "parse",
            "language server",
            "toggle",
            "settings page",
        ];
        for block in NAMED_BLOCKS {
            let text = format!("{} {}", block.action, block.destination).to_ascii_lowercase();
            match block.vocabulary {
                Vocabulary::Software => {
                    for word in account_words {
                        assert!(
                            !text.contains(word),
                            "{} is a SOFTWARE condition but names the account word {word:?}: \
                             {}",
                            block.condition,
                            block.action
                        );
                    }
                }
                Vocabulary::Provider => {
                    for word in client_words {
                        assert!(
                            !text.contains(word),
                            "{} is a PROVIDER condition but names the client repair \
                             {word:?}: {}",
                            block.condition,
                            block.action
                        );
                    }
                }
            }
        }
    }

    /// Rule 51: every named block names an action, a destination and the doc
    /// line it came from. A block with an empty destination is a failure with no
    /// route out, which is the defect this register exists to prevent.
    #[test]
    fn every_named_block_names_the_route_out() {
        assert!(!NAMED_BLOCKS.is_empty(), "the register is the surface");
        for block in NAMED_BLOCKS {
            assert!(
                !block.action.trim().is_empty() && !block.destination.trim().is_empty(),
                "{} must name both an action and a destination",
                block.condition
            );
            assert!(
                !block.evidence.trim().is_empty(),
                "{} must cite where it was read from",
                block.condition
            );
        }
    }

    /// A hard block reaches the surface with its destination in the sentence;
    /// a block that clears itself says so instead of sending the operator to fix
    /// something that would have fixed itself.
    #[test]
    fn hard_blocks_render_with_their_destinations() {
        let hard = hard_blocks();
        assert!(hard.len() >= 8, "the client has many hard blocks: {hard:?}");
        for block in &hard {
            let rendered = operator_action_for(block.condition)
                .unwrap_or_else(|| panic!("{} must reach the surface", block.condition));
            assert!(rendered.contains("Operator action required"), "{rendered}");
            assert!(rendered.contains(block.destination), "{rendered}");
            assert!(
                rendered.ends_with("No configuration change was made."),
                "{rendered}"
            );
        }
    }

    /// The reconnect is the shape that must NOT be reported as a hard block: it
    /// clears on its own, and saying so is what keeps the tool credible.
    #[test]
    fn a_self_clearing_state_is_not_a_hard_block() {
        let block = named_block("Disconnected from Codeium Server").expect("the disconnect");
        assert!(!block.hard, "a reconnect clears itself");
        let rendered = operator_action_for("Disconnected from Codeium Server").expect("rendered");
        assert!(
            rendered.contains("clears on its own"),
            "the sentence must say the state clears: {rendered}"
        );
        assert!(
            !rendered.contains("Operator action required"),
            "it must not be phrased as an action the operator must take: {rendered}"
        );
    }

    /// The malformed language config is the client's fatal condition, and the
    /// report must name the documented route out *and* the forbidden direction,
    /// because the tempting repair is the one the corpus names as data loss.
    #[test]
    fn the_malformed_language_config_names_both_directions() {
        let block = named_block("malformed codeium.language_configuration (uncaught in init)")
            .expect("the fatal condition");
        assert!(block.hard, "the plugin will not start");
        assert_eq!(block.vocabulary, Vocabulary::Software);
        assert!(
            block.action.contains("Toggle"),
            "the documented route out is the plugin's own toggle: {}",
            block.action
        );
        assert!(
            block.action.contains(LANGUAGE_CONFIG_DEFAULT),
            "the forbidden direction is named with its fallback: {}",
            block.action
        );
        assert!(
            block.action.contains("no backup"),
            "and the reason it is forbidden: {}",
            block.action
        );
    }

    /// The two sign-in routes are the client's own URL shapes, so a report can
    /// hand the operator the exact page rather than a description of it.
    #[test]
    fn the_login_destinations_are_the_clients_own_urls() {
        let browser = browser_login_url(DEFAULT_WEBSITE_URL, 54321, "0f0e0d");
        assert!(browser.starts_with("https://www.codeium.com/profile?response_type=token"));
        assert!(browser.contains("redirect_uri=http://127.0.0.1:54321/auth"));
        assert!(browser.contains("&state=0f0e0d"));
        assert!(browser.contains("scope=openid%20profile%20email"));
        assert!(browser.ends_with("redirect_parameters_type=query"));

        let manual = manual_token_url(DEFAULT_WEBSITE_URL);
        assert!(manual.contains("redirect_uri=jetbrains-show-auth-token"));
        assert!(manual.ends_with("redirect_parameters_type=query"));
    }

    /// An unknown condition is never guessed at: the tool reports the client's
    /// own words and says the state is unestablished.
    #[test]
    fn an_unknown_condition_is_never_guessed() {
        assert!(named_block("some status this corpus never documented").is_none());
        assert!(operator_action_for("some status this corpus never documented").is_none());
        let looked_up = named_block("  Not logged into Codeium  ");
        assert_eq!(
            looked_up.map(|block| block.condition),
            Some("Not logged into Codeium"),
            "the lookup trims, because a report matches the words an operator saw"
        );
    }

    /// The declared absences carry their reasons, so a reviewer can re-derive
    /// why this client cannot exhibit a class rather than trusting the adapter.
    #[test]
    fn the_declared_absences_carry_their_reasons() {
        let declared: Vec<&str> = CLASSES_NOT_EXHIBITED
            .iter()
            .map(|(class, _)| *class)
            .collect();
        for class in [
            "PLUGIN-MCP-BROKEN",
            "STALE-BACKUP",
            "SCHEMA-DRIFT",
            "STATE-LOSS",
            "SESSION-DB-CORRUPT",
            "LOCK-HELD",
            "TRUST-APPROVAL-LOSS",
            "PROVIDER-ENDPOINT-DEAD",
            "ENV-CONFIG-INVALID",
            "PATH-RELOCATED",
        ] {
            assert!(declared.contains(&class), "{class} must be declared absent");
        }
        for (class, reason) in CLASSES_NOT_EXHIBITED {
            assert!(
                reason.trim().len() > 20,
                "{class}: a declared absence needs its reason, not a label"
            );
        }
        // No class may be declared both exhibited and absent.
        let adapter = codeium("/tmp/agent-home");
        let exhibited: Vec<&str> = adapter
            .self_heals
            .iter()
            .chain(adapter.fatal.iter())
            .chain(adapter.degrades_silently.iter())
            .map(|class| class.name())
            .collect();
        for class in declared {
            assert!(
                !exhibited.contains(&class),
                "{class} cannot be both exhibited and absent"
            );
        }
    }

    /// Both halves of the client are named, because they fail differently: the
    /// extension's own states, and the language-server process every completion
    /// depends on. A row dropped from either half fails here.
    #[test]
    fn both_halves_of_the_client_are_named() {
        let extension = [
            "Please log in to Codeium to use the plugin.",
            "Not logged into Codeium",
            "Failed to authenticate to Codeium",
            "Disconnected from Codeium Server",
            "Redirect URI is empty. Cannot log in.",
            "malformed codeium.language_configuration (uncaught in init)",
        ];
        let process = [
            "codeium-state is not alive! %s",
            "codeium cannot fetch local language server: %s %s",
            "zlib is unable to decompress",
            "unable to automatically determine your system, or your system is not \
             supported yet. Please file an issue on github.",
        ];
        for condition in extension {
            assert!(
                named_block(condition).is_some(),
                "the extension state {condition} must be named"
            );
        }
        for condition in process {
            let block = named_block(condition)
                .unwrap_or_else(|| panic!("the language-server state {condition} must be named"));
            assert!(
                block.hard && !block.action.is_empty(),
                "the process half carries hard blocks with routes out: {condition}"
            );
        }
    }
}
