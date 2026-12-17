//! sourcegraph_cody.rs — Sourcegraph Cody: a `cody.*` namespace in two host
//! editors' settings, a gateway-side quota, and an auth surface with no file.
//!
//! ## What Cody is, for this registry
//!
//! Cody is an Apache-2.0 client (`github.com/sourcegraph/cody-public-snapshot`,
//! archived 2025-08-01, source available) that ships as an **extension for two
//! host editors**. The VS Code extension carries its configuration as a namespace
//! of VS Code settings — `cody.serverEndpoint`, `cody.codebase`,
//! `cody.customHeaders`, `cody.mcpServers`, `cody.net.proxy.*`,
//! `cody.autocomplete.*` and the rest, contributed by `vscode/package.json`
//! (`sourcegraph-cody/behaviours.md:12` "Settings surface") — alongside a
//! workspace `.vscode/cody.json` (`:13`). The JetBrains plugin owns the same
//! JSON-RPC agent protocol in Kotlin
//! (`jetbrains/src/main/kotlin/com/sourcegraph/cody/agent/protocol/ErrorCode.kt`,
//! `sourcegraph-cody/status-codes.md:20,26`), which makes it a second host with a
//! second config shape and a second corruption surface. The corpus records the
//! VS Code settings path per platform and records **no on-disk path for the
//! JetBrains host at all** — so this adapter resolves per platform *and* per
//! editor, and the JetBrains surface is declared as an IDE-held artifact with no
//! path rather than guessed into one (rule 54).
//!
//! ## The two vocabularies, kept apart
//!
//! **Software vocabulary — runtime blocks, crashes, errors** is this file's whole
//! content, and Cody's own `status-codes.md` is a software table, not a provider
//! one: every row in it is a status *Cody itself* defines — its JSON-RPC
//! error-code enum (`-32700` … `-32600`, plus `-32000 RateLimitError`), the HTTP
//! statuses its error classes recognise (401/403 via `isAuthError`, any non-2xx
//! via `NetworkError`), and the error classes its own `errors.ts` builds
//! (`AvailabilityError`, `InvalidAccessTokenError`, `EnterpriseUserDotComError`,
//! `NeedsAuthChallengeError`, `AuthConfigError`, `ExternalAuthProviderError`,
//! `isContextWindowLimitError`, `isNetworkLikeError`, `isAbortError`). None of
//! those is a provider status and none is ever phrased as one.
//!
//! **Provider vocabulary — status codes** is exactly one thing here: the Cody
//! gateway's plan answer. The corpus does not carry a
//! `rust/docs/providers/SOURCEGRAPH/` family, so the provider-side classes Cody
//! can exhibit (`PROVIDER-QUOTA-EXHAUSTED`) are argued from Cody's own wire
//! contract: a 429 carrying `retry-after` (seconds or an HTTP date),
//! `x-ratelimit-limit`, and a body whose own words are *"You've used all of your
//! {feature} for {the month|today}."* with `upgradeIsAvailable` deciding whether
//! an upgrade path is offered at all
//! (`sourcegraph-cody/messages.md:15`, `behaviours.md:23`). That is a quota with
//! a reset time, not a throttle — the client derives the reset string and never
//! retries, because `behaviours.md:24` records "No retry/backoff loop was found
//! in the paths read".
//!
//! The two are never mixed in either direction: a Cody auth failure is never
//! reported as though the operator needed to buy a subscription, and the
//! gateway's plan answer is never reported as a client crash.

//! ## The exhaustive condition set
//!
//! Thirty-six conditions, every one either documented by the client's own corpus
//! entry or plainly implied by a setting that entry documents. The registry class
//! column is `—` where no class carries it (see the gap list below); the action
//! and destination columns are summarised here and written in full in
//! [`condition_action`], because rule 51 is a property of the finding rather than
//! of a table.
//!
//! | # | condition (this file's name) | registry class | the operator's action and destination | citation |
//! |---|---|---|---|---|
//! | 1 | `settings-not-parseable` | CONFIG-CORRUPT | fix the file by hand in the host editor's Settings (JSON) at `<settings.json>` — never written by the tool | `SOFTWARE-REPAIR-SURFACE.md:109` "No documented recovery path" |
//! | 2 | `settings-truncated` | PARTIAL-WRITE | restore the tail by hand, or from the editor's Settings Sync; the truncated bytes are preserved | `behaviours.md:13` (workspace config is the other surface) |
//! | 3 | `settings-not-an-object` | CONFIG-CORRUPT | replace the top level with a JSONC object in Settings (JSON) | `SOFTWARE-REPAIR-SURFACE.md:410` (IDE-settings clients are read, not written) |
//! | 4 | `setting-shape-wrong` | — | correct the key in Settings (JSON); the extension ignores a value of the wrong shape | `behaviours.md:12,15,21` (documented object defaults) |
//! | 5 | `setting-enum-unknown` | — | correct the key in Settings (JSON); an unknown enum value is silently ignored | `behaviours.md:12,16,18,19` (the enum settings) |
//! | 6 | `endpoint-malformed` | — | set `cody.serverEndpoint` to the instance's base URL in Settings (JSON), and check the hidden override | `behaviours.md:14` (`configuration.ts:91,202`) |
//! | 7 | `endpoint-shadowed-by-override` | — | edit or clear the hidden `override.serverEndpoint` in Settings (JSON) — it wins over the visible key | `behaviours.md:14` |
//! | 8 | `proxy-endpoint-malformed` | — | set `cody.net.proxy.endpoint` to the proxy's URL in Settings (JSON) | `behaviours.md:19` |
//! | 9 | `cert-validation-disabled` | — | turn `cody.net.proxy.skipCertValidation` off unless you control the proxy — the tool never flips a TLS check | `behaviours.md:19` "disables cert checks" |
//! | 10 | `suggestions-off` | — | set `cody.suggestions.mode` to `autocomplete` or `auto-edit` in Settings (JSON) | `behaviours.md:16` |
//! | 11 | `all-languages-disabled` | — | add `"*": true` (the documented default) to `cody.autocomplete.languages` in Settings (JSON) | `behaviours.md:17` |
//! | 12 | `autocomplete-trigger-delay` | — | lower `cody.autocomplete.triggerDelay` in Settings (JSON) (documented default 0 ms) | `behaviours.md:16` |
//! | 13 | `local-autocomplete-configured` | — | start Ollama, correct `cody.autocomplete.experimental.ollamaOptions.url`, or set the provider back to `default` | `behaviours.md:18` |
//! | 14 | `custom-header-empty` | — | fill or remove the header in `cody.customHeaders` in Settings (JSON); the value is never printed | `behaviours.md:15` |
//! | 15 | `codebase-empty` | — | set `cody.codebase` in Settings (JSON), or fix the workspace's git remote | `behaviours.md:12`, `messages.md:28` |
//! | 16 | `mcp-entry-not-an-object` | PLUGIN-MCP-BROKEN | fix the entry in Settings (JSON); the per-entry schema is unverified and no repair is documented | `behaviours.md:21`, `PLUGIN-MCP-SURFACE.md` §26 item 8 |
//! | 17 | `mcp-command-missing` | PLUGIN-MCP-BROKEN | point the `command` at an existing binary, or remove the entry by hand, in Settings (JSON) | `behaviours.md:21` |
//! | 18 | `mcp-url-malformed` | PLUGIN-MCP-BROKEN | fix the URL in Settings (JSON) | `behaviours.md:21` |
//! | 19 | `quota-exhausted` | PROVIDER-QUOTA-EXHAUSTED | wait for the reset the client derives from `retry-after`, or upgrade through the `Learn More` CTA on `Unable to Send Message` — never retry | `messages.md:15-17`, `behaviours.md:23-24` |
//! | 20 | `premium-model-fallback` | PROVIDER-QUOTA-EXHAUSTED | as above, and expect the next turn on Gemini Flash | `messages.md:18` |
//! | 21 | `billing-exhausted` | PROVIDER-QUOTA-EXHAUSTED | top up or change the plan on the Sourcegraph account | `status-codes.md` (no 402 documented; the shared arm's) |
//! | 22 | `access-token-invalid` | CREDENTIAL-INVALID | sign in again through Cody's sign-in — dotcom Sourcegraph or the organization's instance | `messages.md:23` |
//! | 23 | `enterprise-user-dotcom` | CREDENTIAL-INVALID | sign in through the organization's enterprise instance, not dotcom | `messages.md:24` |
//! | 24 | `auth-challenge-required` | CREDENTIAL-INVALID | complete the proxy's authentication challenge (the device it names), then `Try again` — a re-sign-in does not clear it | `messages.md:25` (CODY-4695) |
//! | 25 | `auth-config-error` | CREDENTIAL-INVALID | fix the auth config the message names, or the `cody.auth.externalProviders` entry | `messages.md:26`, `behaviours.md:20` |
//! | 26 | `external-auth-provider-error` | CREDENTIAL-INVALID | fix or remove that provider registration in Settings (JSON) | `messages.md:26` |
//! | 27 | `auth-missing` | CREDENTIAL-INVALID | force the sign-in flow | `messages.md:27` |
//! | 28 | `auth-denied` | CREDENTIAL-INVALID | sign in again — dotcom or the organization's instance | `status-codes.md:29` (`isAuthError`) |
//! | 29 | `endpoint-unreachable` | PROVIDER-ENDPOINT-DEAD | check `cody.serverEndpoint` (and the hidden override) in Settings (JSON), then the network path; retrying is safe here | `messages.md:22`, `behaviours.md:28` |
//! | 30 | `network-unreachable` | PROVIDER-ENDPOINT-DEAD | fix `cody.net.proxy.endpoint`/`cacert` or the DNS path | `status-codes.md:35` |
//! | 31 | `context-window-overflow` | — | compact the context: the chat error item's `Try again` (retry without code context), or a new chat | `status-codes.md:32`, `messages.md:20` |
//! | 32 | `codebase-name-unparseable` | — | `git remote set-url` in the repository, or set `cody.codebase` | `messages.md:28`, `status-codes.md:36` |
//! | 33 | `api-version-undetermined` | — | use `Try again`; if it persists, check `cody.serverEndpoint` | `messages.md:20` |
//! | 34 | `request-aborted` | — | nothing: never retry an abort | `status-codes.md:33-34` |
//! | 35 | `protocol-frame-error` | — | nothing client-side; `-32603` is server-side | `status-codes.md:20-24` |
//! | 36 | `request-failed` | — | read the status: 401/403 → sign-in, 404 → endpoint, 429 → plan quota | `status-codes.md:31` |
//!
//! ## The hard blocks, named
//!
//! A hard block is a condition the tool cannot repair on its own: the operator
//! must change something outside the tool. For Cody, **every** condition is one,
//! because the only artifact the tool can even name is the host editor's settings
//! file, which the tool does not own (rule 40) and which Cody's own researchers
//! recorded as having "No documented recovery path". The ones with the sharpest
//! edges, with the exact action and destination each:
//!
//! * **The plan quota** (`quota-exhausted`, `premium-model-fallback`,
//!   `billing-exhausted`). Action: wait until the reset the client itself derives
//!   from `retry-after` (all-digits means seconds, anything else is an HTTP date)
//!   — `Usage will reset {formatRelative(retryAfterDate, now)}` when it is under
//!   seven days, or `Usage will reset in {formatDistanceStrict(...)} ({'P'} at
//!   {'p'})`; or upgrade. Destination: the `Learn More` button on the `Unable to
//!   Send Message` error item — the CTA the client instruments as
//!   `cody.abuseUsageLimitCTA:shown` — and from there the Sourcegraph account's
//!   Cody plan (dotcom, or the organization's instance). **For `Agentic Chat`
//!   there is no `Learn More` at all** (`messages.md:17`), so the destination is
//!   the Sourcegraph account itself. Never retry: the corpus records no retry or
//!   backoff loop in this client, and the only `retry` affordance it does record
//!   is for an API-version error, not a limit.
//! * **The credentials** (`access-token-invalid`, `auth-denied`, `auth-missing`).
//!   Action: sign in again. Destination: Cody's own sign-in — Sourcegraph dotcom,
//!   or the organization's enterprise instance, whichever the account belongs to.
//!   The tool never writes, copies or migrates a credential, so this is the
//!   operator's alone.
//! * **The enterprise-employee dotcom login** (`enterprise-user-dotcom`). Action:
//!   sign in through the organization's enterprise instance instead. Destination:
//!   the org instance, explicitly not sourcegraph.com, with the Sourcegraph admin
//!   as the escalation if access is missing.
//! * **The proxy's authentication challenge** (`auth-challenge-required`). Action:
//!   complete the proxy's own challenge where it is prompted — the device the
//!   message names — then use the chat error item's `Try again`. Destination: the
//!   proxy's authentication prompt. A re-sign-in does not clear this one, which
//!   is why it is not folded into the credential arm.
//! * **The host editor's settings file** (`settings-*`, `setting-*`,
//!   `endpoint-*`, `mcp-*`). Action: edit the key by hand. Destination: the
//!   editor's Settings (JSON) dialog, at the resolved path for that platform and
//!   that host editor — `~/.config/Code/User/settings.json` on Linux,
//!   `~/Library/Application Support/Code/User/settings.json` on macOS,
//!   `%APPDATA%\Code\User\settings.json` on Windows, and the JetBrains IDE's own
//!   settings dialog for the JetBrains host. The tool does not write it: the file
//!   is the host editor's, and a wrong write "would take the editor's whole
//!   configuration, not just Cody's section, down with it"
//!   (`writers/sourcegraph_cody.rs:20-21`).
//! * **The workspace's git remote** (`codebase-name-unparseable`,
//!   `codebase-empty`). Action: `git remote set-url`, or set `cody.codebase` by
//!   hand. Destination: the repository's remote, or the settings file above.
//! * **The context window** (`context-window-overflow`). Action: compact — the
//!   client's own `Try again` reruns with `{repositories: false, files: false}`,
//!   or start a new chat. Destination: the chat panel's error item. Not a rate
//!   limit, and waiting does not clear it.
//! * **The local Ollama** (`local-autocomplete-configured`). Action: start the
//!   Ollama, correct `cody.autocomplete.experimental.ollamaOptions.url`, or set
//!   `cody.autocomplete.advanced.provider` back to `default`. Destination: the
//!   local machine's Ollama, or the settings file above.
//!
//! ## What is deliberately not declared, and why
//!
//! Each of these is a class this client could be mis-read as exhibiting. Each is
//! left undeclared because the corpus records no artifact, no path or no
//! behaviour for it, and a declaration the docs do not support is a guess — and
//! a guess plus a write is data loss:
//!
//! * **JetBrains configuration** — the protocol is documented
//!   (`ErrorCode.kt`, `RateLimitErrorDeserializer`), the config surface is not.
//!   The artifact is declared with `Shape::IdeProperty` and no path.
//! * **Credentials on disk** — `AgentSecretStorage.ts` is named; no path is
//!   recorded, and the Copilot credential files (`hosts.json`, `apps.json`,
//!   `auth.db`) are cited second-hand through codecompanion.nvim's adapter
//!   rather than from Cody's own source. `CREDENTIAL-INVALID` is declared and
//!   arms on recorded evidence only.
//! * **Session/state handling** — "not traced in the files read", and the Cody
//!   Agent's own sources and Rust binary were never inspected. `STATE-LOSS` and
//!   `SESSION-DB-CORRUPT` are declared as silent degraders with **no artifact and
//!   no detector**: the class is named, not claimed.
//! * **Locking, backups, rotation, trust, env and relocation** — none is
//!   documented for this client on either host.
//! * **Partial writes** — Cody documents no snapshot-before-write behaviour for
//!   its settings, so the class is declared (the shared debris detector can still
//!   fire on a `.tmp`/`.new` sibling) and never repaired.
//!
//! ## Contradictions and oddities in the corpus
//!
//! Recorded here rather than resolved silently, because a silent choice between
//! two documented spellings is how a tool ends up confidently wrong:
//!
//! 1. `behaviours.md` spells `cody.net.mode`'s enum **two different ways**: its
//!    settings-surface row says `auto`/`byok`/`vscode` and its network-mode row
//!    says `auto`/`bypass`/`vscode`. Both are accepted in
//!    [`conditions_in_settings`] and neither is chosen.
//! 2. `behaviours.md` documents `cody.experimental.foldingRanges` as the enum
//!    `lsp`/`indentation-based` **with the default `all`**, which is neither of
//!    the two values. `all` is accepted; the oddity stands.
//! 3. The client's own README and `rust/configs/software.40.md` record the Linux
//!    config path as prose ("VS Code settings.json keys `cody.*`"), not as a
//!    filesystem path, while the darwin and Windows columns give real paths. The
//!    Linux path this adapter resolves comes from `bridgemcp.rs`'s
//!    `McpClientSpec` row, which is the only place in the tree that names it.
//! 4. `RECOVERY-REGISTRY-DESIGN.md:176` groups Cody with the clients that "have
//!    no local config file to repair … shape: gui-held/secret-store/ide-property",
//!    while the inventory and `bridgemcp.rs` both record an on-disk settings file
//!    per platform. This adapter follows the inventory and resolves the file,
//!    which is also why the JetBrains host — the one the design's grouping
//!    actually fits — is the artifact with no path.
//! 5. The same crate holds two contradictory records about that path:
//!    `writers/sourcegraph_cody.rs:19` says "the inventory ships no path for it,
//!    and the descriptor's own refusal (no path on any platform) stands", while
//!    `bridgemcp.rs`'s `McpClientSpec` for the same slug carries
//!    `path_linux`/`path_darwin`/`path_windows`. The recovery direction needs the
//!    path to *read*; the write direction refuses to write into it. Both are
//!    defensible, and the contradiction is the coordinator's to reconcile.
//! 6. `SOFTWARE-REPAIR-SURFACE.md:109` lists Cody's classes as "CONFIG-CORRUPT
//!    (tolerated by the settings model), CREDENTIAL-INVALID" and then says "No
//!    documented config-corruption path — recorded as unestablished rather than
//!    guessed": the row names a class and disclaims its evidence in the same line.
//! 7. The credential citation is second-hand. `behaviours.md:29` says the Cody
//!    Agent's `AgentSecretStorage.ts` stores agent secrets, and that "the Copilot
//!    adapter path in codecompanion reads the same GitHub Copilot credential
//!    files" — a *different client's* module reading Copilot's files, not Cody's
//!    own source naming its own path.
//! 8. `status-codes.md` records "Where `RateLimitError` is constructed … was not
//!    located in the files read", so the fetch path that throws it is inferred
//!    from its consumers. The class's *shape* is well documented; its
//!    construction site is not.
//! 9. `behaviours.md:24` records "No retry/backoff loop was found in the paths
//!    read" — an absence of evidence, and the one place this module takes the
//!    conservative direction: "never retry a limit" is safe if true and merely
//!    timid if false, whereas the opposite error benches an account the operator
//!    paid for.
//! 10. Cody's `status-codes.md:26` records that the JetBrains client deserializes
//!     `{error:{limit, upgradeIsAvailable}}` out of the error data — so the two
//!     hosts agree on the quota payload while the corpus documents only the VS
//!     Code host's configuration. The per-editor split this adapter encodes is the
//!     corpus's own asymmetry, not an assumption of this file's.

use crate::recovery::adapters::{Adapter, Artifact, Shape, home_path};
use crate::recovery::classify::{Probe, Recorded};
use crate::recovery::registry::FailureClass;

/// Which host editor carries the Cody extension.
///
/// The two hosts are not one surface. The VS Code extension's configuration is
/// a namespace of the host editor's `settings.json` plus a workspace
/// `.vscode/cody.json`; the JetBrains plugin's configuration lives in the host
/// IDE's own settings store, for which this corpus records no path. An adapter
/// that resolved one shape for both would write the wrong file on one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostEditor {
    /// The VS Code (and VS Code-lineage) extension: `cody.*` keys in the host
    /// editor's `settings.json`.
    VsCode,
    /// The JetBrains plugin: the host IDE's own settings store, with no
    /// documented on-disk path in this corpus.
    JetBrains,
}

/// Cody's VS Code settings file, per platform and per host editor.
///
/// Linux `~/.config/Code/User/settings.json`, macOS
/// `~/Library/Application Support/Code/User/settings.json`, Windows
/// `%APPDATA%\Code\User\settings.json` — the three paths the corpus records
/// (`rust/configs/software.40.md` row 26 names the darwin and Windows paths;
/// `bridgemcp.rs`'s `McpClientSpec` for `sourcegraph-cody` names
/// `~/.config/Code/User/settings.json` for Linux, which is the only place in the
/// tree that resolves the platform the client's own README leaves as prose).
///
/// The JetBrains host resolves to nothing, and that is the finding rather than a
/// gap in the code: `rust/docs/software/sourcegraph-cody/README.md` records only
/// "VS Code settings.json keys `cody.*` (+ workspace .vscode/cody.json)", and
/// `SOFTWARE-REPAIR-SURFACE.md:410` groups Cody with the clients whose artifacts
/// are "IDE settings and secret stores, which the tool can *read* for diagnosis
/// but must not write". A guessed JetBrains path is exactly what rule 54 forbids,
/// so the empty string is returned and the caller reports the surface.
///
/// The `macos` flag is a parameter, not a `cfg` branch, for the reason
/// `chatbox_config_path` documents: the tool passes the platform's
/// already-resolved home, and one test drives every variant on whichever host
/// compiles it.
pub fn settings_path(home: &str, editor: HostEditor, macos: bool) -> String {
    if home.is_empty() {
        // An unconfigured home must not resolve to a relative path in the
        // working directory: a target with no home is not a target.
        return String::new();
    }
    match editor {
        HostEditor::JetBrains => String::new(),
        HostEditor::VsCode => {
            let relative = if cfg!(windows) {
                // The caller's home is `%APPDATA%` on Windows, the way
                // `chatbox_config_path` resolves its Electron userData.
                "Code/User/settings.json"
            } else if macos {
                "Library/Application Support/Code/User/settings.json"
            } else {
                ".config/Code/User/settings.json"
            };
            home_path(home, relative)
        }
    }
}

/// The same settings file under a host directory the corpus has not recorded.
///
/// Cody is a VS Code extension, so it also loads in any editor of that lineage,
/// and each lineage keeps its settings under its own directory name. The corpus
/// records only `Code`, so this function takes the host directory as an argument
/// rather than a list of guessed ones: when a source records a fork's directory,
/// the caller resolves it here and nowhere else, and the branch that would
/// invent `Cursor`/`VSCodium`/`Code - Insiders` is not written.
pub fn settings_path_in(home: &str, host_directory: &str, macos: bool) -> String {
    if home.is_empty() || host_directory.trim().is_empty() {
        return String::new();
    }
    let relative = if cfg!(windows) {
        format!("{host_directory}/User/settings.json")
    } else if macos {
        format!("Library/Application Support/{host_directory}/User/settings.json")
    } else {
        format!(".config/{host_directory}/User/settings.json")
    };
    home_path(home, &relative)
}

/// The path on the host this binary was built for, which is what a real repair
/// runs against. A test drives the parameter form so every variant is provable
/// on whichever host compiles it.
pub fn settings_path_here(home: &str) -> String {
    settings_path(home, HostEditor::VsCode, cfg!(target_os = "macos"))
}

/// Sourcegraph Cody — a client with two hosts, one editable-by-hand surface, and
/// no documented recovery for anything.
///
/// ## Why nothing self-heals here
///
/// Cody documents no restore, quarantine or backup walk for any of its settings.
/// `SOFTWARE-REPAIR-SURFACE.md:109` records the row's own conclusion — *"No
/// documented recovery path; treat as unestablished"* — and `behaviours.md`
/// contributes nothing that contradicts it: no `clearInvalidConfig`, no
/// timestamped quarantine, no rotation rule. The only self-describing recovery
/// in the whole corpus entry is the chat UI's `Try again` action
/// (`behaviours.md:24`, `messages.md:20`), which is an operator action on one
/// error, not a licence for the tool. So `self_heals` is empty, and the one
/// class that does carry a verb (`CONFIG-CORRUPT`) is kept out of this client's
/// reachable path by the shape below rather than by a hope.
///
/// ## Why the VS Code artifact is `Jsonc` and never `Json`
///
/// The host editor's settings file is JSONC: `bridgemcp.rs`'s own note for this
/// client says "VS Code settings are JSONC — comments are stripped on read and
/// are not preserved through the write". Declaring `Shape::Json` would put the
/// shared `CONFIG-CORRUPT` verb within reach of a file Cody does not own — and a
/// write into the host editor's settings "would take the editor's whole
/// configuration, not just Cody's section, down with it"
/// (`writers/sourcegraph_cody.rs:20-21`). `Shape::Jsonc` is the declarative form
/// of the same refusal `writers/sourcegraph_cody.rs` already makes in the write
/// direction, and it costs nothing: `runner::is_whole` treats every non-`Json`
/// shape as "nothing to repair by parsing", and `detect_config_corrupt` only
/// arms on `Shape::Json`, so an automatic restore can never reach this file.
///
/// ## Why the JetBrains artifact declares a surface and no path
///
/// The JetBrains host's protocol is documented (the Kotlin `ErrorCode.kt` enum
/// and `RateLimitErrorDeserializer` in `status-codes.md:20,26`) while its config
/// surface is not: no on-disk path appears anywhere in the corpus for it. The
/// artifact is therefore declared with `Shape::IdeProperty` — "an IDE property
/// the host owns … can only be reported, because writing it means guessing the
/// host's serialisation" (`adapters.rs:48-50`) — and an empty path, which
/// `runner::repair` skips rather than resolving to a relative path in the working
/// directory (`runner.rs:93-96`). The surface still reaches the operator: the
/// hard-block documentation below names the JetBrains Settings dialog as the
/// destination, which is what rule 51 requires when there is no file to name.
pub fn sourcegraph_cody(home: &str) -> Adapter {
    Adapter {
        slug: "sourcegraph-cody",
        display: "Sourcegraph Cody",
        artifacts: vec![
            Artifact {
                id: "vscode-settings",
                path: settings_path_here(home),
                shape: Shape::Jsonc,
                // Only touch the artifact when the host editor is installed:
                // `client_installed` accepts the file or its directory, so a
                // machine with no VS Code profile has nothing to report.
                gate_installed: true,
                // `cody.mcpServers` is an object, default `{}`
                // (`behaviours.md:12,21`), and the registration detector's
                // predicate is schema-agnostic — it reads a `command`/`url`/
                // `uri`/`serverUrl` key and checks resolvability, skipping any
                // entry that is not an object. Naming the key is therefore safe
                // even though the per-entry schema is unverified
                // (`WRITABLE-SURFACE.md` §A, §D item 6); a detector that assumed
                // the shape would not be.
                mcp_entry_key: Some("cody.mcpServers"),
                ..Artifact::bare()
            },
            Artifact {
                id: "jetbrains-settings",
                // No documented path: the corpus records none for this host.
                path: String::new(),
                shape: Shape::IdeProperty,
                // Nothing to gate on when there is no path to gate.
                gate_installed: false,
                ..Artifact::bare()
            },
        ],
        // Cody documents no behaviour that repairs anything on its own, and a
        // client with no self-heal has no automatic licence to inherit.
        self_heals: vec![],
        degrades_silently: vec![
            FailureClass::ConfigCorrupt,
            FailureClass::PartialWrite,
            FailureClass::CredentialInvalid,
            FailureClass::PluginMcpBroken,
            FailureClass::ProviderQuotaExhausted,
            FailureClass::StateLoss,
            FailureClass::SessionDbCorrupt,
        ],
        // Nothing Cody documents takes the host editor down with it: the
        // extension fails per-feature inside the chat panel's error item, and
        // the corpus records no exit path, no CLI and no startup gate.
        fatal: vec![],
        unresearched: false,
    }
}

/// One condition the registry's generic detectors cannot see for Cody.
///
/// The fourteen `FailureClass` variants carry a *verb* and a *detector*; they do
/// not carry a client's key names, and Cody's whole failure surface is key
/// names — a `cody.*` setting whose documented value silently turns a feature
/// off, a gateway answer whose body text is the only quota marker in the corpus,
/// an auth sub-class the client distinguishes deliberately. Each variant below
/// is one such condition, transcribed from
/// `rust/docs/software/sourcegraph-cody/{behaviours,status-codes,messages}.md`,
/// with the registry class it routes to. Where it routes to `None`, the registry
/// has no class that carries it, and that is a **named gap** rather than an
/// omission: the condition is detected, reported and actioned by this module
/// (`conditions_in_settings`, `conditions_in_recorded`, `CodyFinding::line`), and
/// the class it needs is named in the module's gap list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodyCondition {
    /// The settings file does not parse after JSONC comments and trailing
    /// commas are stripped, so every `cody.*` key in it is inert. Cody documents
    /// no recovery path (`SOFTWARE-REPAIR-SURFACE.md:109`), and the settings
    /// model simply tolerates what it cannot read — which is why this is a
    /// silent degrader and not a crash.
    SettingsNotParseable,
    /// The settings file stops in the middle of an object: a truncated write,
    /// which is `PARTIAL-WRITE` rather than `CONFIG-CORRUPT` (the design's §1
    /// ordering). Cody documents no snapshot-before-write behaviour for its
    /// settings, so the tail is evidence and nothing else.
    SettingsTruncated,
    /// The settings file parses but its top level is not an object, so no
    /// `cody.*` key resolves at all.
    SettingsNotAnObject,
    /// A documented setting holds a value of the wrong shape — a setting the
    /// schema declares as an object that is a string or an array. Cody's own
    /// defaults are objects (`cody.customHeaders` default `{}`,
    /// `cody.mcpServers` default `{}`), so a non-object is not a default the
    /// client fell back to.
    SettingShapeWrong,
    /// A documented enum setting holds a value outside its documented set —
    /// `cody.suggestions.mode` (`autocomplete`/`auto-edit`/`off`),
    /// `cody.chat.defaultLocation` (`sticky`/`sidebar`/`editor`),
    /// `cody.autocomplete.advanced.provider` (`default`/`experimental-ollama`),
    /// `cody.experimental.foldingRanges` (`lsp`/`indentation-based`),
    /// `cody.net.mode`. An unknown value is silently ignored, which is the
    /// silent degrader this condition reports.
    SettingEnumUnknown,
    /// `cody.serverEndpoint` is set to a string that is not a URL, so every
    /// request the client makes goes nowhere. `behaviours.md:14` records that
    /// the effective endpoint is read from `CONFIG_KEY.serverEndpoint`, so a
    /// malformed value here is the whole address of the client's gateway.
    EndpointMalformed,
    /// The hidden `override.serverEndpoint` setting is set, and
    /// `vscode/src/configuration.ts` reads it in preference to the visible key
    /// (`behaviours.md:14`, citing `configuration.ts` lines 91 and 202). The
    /// operator edits `cody.serverEndpoint`, sees nothing change, and has no way
    /// to know why: this is the trap the corpus documents and no other adapter's
    /// key set can express.
    EndpointShadowedByOverride,
    /// `cody.net.proxy.endpoint` is set to a string that is not a URL
    /// (`behaviours.md:19`), so Cody's requests either bypass the proxy or fail
    /// against a nonsense authority.
    ProxyEndpointMalformed,
    /// `cody.net.proxy.skipCertValidation` is true. The corpus states plainly
    /// that the setting "disables cert checks" (`behaviours.md:19`) — not an
    /// error, a documented insecure default the operator chose, and the one
    /// condition here that is a finding even when everything works.
    CertValidationDisabled,
    /// `cody.suggestions.mode` is `off`, so Cody proposes nothing at all
    /// (`behaviours.md:16`). No error surfaces anywhere: the feature is simply
    /// absent.
    SuggestionsOff,
    /// `cody.autocomplete.languages` is empty, or matches no language (default
    /// `{'*': true}`, `behaviours.md:17`), so every completion is gated off
    /// while the rest of Cody works.
    AllLanguagesDisabled,
    /// `cody.autocomplete.triggerDelay` is non-zero against its documented
    /// default of 0 ms (`behaviours.md:16`): a latency the operator tuned and
    /// then forgot, with no error and no log line.
    AutocompleteTriggerDelay,
    /// `cody.autocomplete.advanced.provider` is `experimental-ollama`, so
    /// completions come from `cody.autocomplete.experimental.ollamaOptions.url`
    /// (documented default `http://localhost:11434`, `behaviours.md:18`). When
    /// that Ollama is not running the failure is `ENOTFOUND`/`ECONNREFUSED` —
    /// Cody's own `isNetworkLikeError` family — and nothing else in the client
    /// breaks, which is what makes it invisible.
    LocalAutocompleteConfigured,
    /// A header in `cody.customHeaders` has an empty value (`behaviours.md:15`),
    /// so Cody sends the header with no value — the shape a stale
    /// per-deployment token takes, and it presents to the operator as a 401.
    CustomHeaderEmpty,
    /// `cody.codebase` is set but empty (`behaviours.md:12`), so Cody has no
    /// repository name for the workspace. The sibling failure is the client's
    /// own `Cody could not extract repo name from clone URL` (`messages.md:28`).
    CodebaseEmpty,
    /// An entry under `cody.mcpServers` is not an object
    /// (`behaviours.md:21`). The registration detector skips non-object entries
    /// by design, so this is the arm that reports the file-level case; the
    /// per-entry schema is unverified, so the tool reports and never writes.
    McpEntryNotAnObject,
    /// An MCP server under `cody.mcpServers` names a stdio `command` that is a
    /// path and does not exist. This is the path-bearing half of the shared
    /// `PLUGIN-MCP-BROKEN` predicate; the bare-name half needs a PATH walk the
    /// shared detector performs and this module deliberately does not duplicate.
    McpCommandMissing,
    /// An MCP server under `cody.mcpServers` names a URL that does not parse.
    McpUrlMalformed,
    /// A recorded 429, or Cody's own `-32000 RateLimitError`, whose body is the
    /// client's quota message. The corpus's only quota marker for this client is
    /// prose — *"You've used all of your {feature} for {the month|today}."* —
    /// so the shared detector, which keys on `x-should-retry: false`,
    /// `insufficient_quota`, `budget_exceeded` or a 402, never sees it.
    QuotaExhausted,
    /// The same limit, in the `FallbackToFlash` shape: the client reports the
    /// limit *and* silently switches the model to Gemini Flash
    /// (`messages.md:18`). The limit is still the limit; the model switch is
    /// the silent half, and it is why this class belongs in `degrades_silently`.
    PremiumModelFallback,
    /// A recorded 402 — billing exhaustion. Cody documents no 402 of its own
    /// (`status-codes.md` names 401/403/429 and non-2xx only), so this is the
    /// shared arm's alone and is reported as such rather than paraphrased.
    BillingExhausted,
    /// `Invalid Access Token: The access token is invalid or has expired`
    /// (`messages.md:23`) — the credential was rejected. Distinct from an
    /// unreachable endpoint, which the client deliberately keeps separate
    /// (`behaviours.md:28`).
    AccessTokenInvalid,
    /// `Enterprise User Authentication Error` (`messages.md:24`): a dotcom login
    /// that belongs to an enterprise employee, whose documented destination is
    /// the organization's own instance and not dotcom.
    EnterpriseUserDotCom,
    /// `Tap Your YubiKey to Authenticate` (`messages.md:25`, CODY-4695): the
    /// proxy's authentication expired and must be renewed. A re-sign-in does
    /// not clear this one, which is why it is its own condition.
    AuthChallengeRequired,
    /// `Auth Config Error: {message}` (`messages.md:26`): the auth configuration
    /// itself is wrong.
    AuthConfigError,
    /// `External Auth Provider Error: {message}` (`messages.md:26`): an
    /// `cody.auth.externalProviders` registration failed.
    ExternalAuthProviderError,
    /// `Not authenticated` (`messages.md:27`, thrown by
    /// `currentAuthStatusAuthed`): a call that required auth happened without it.
    AuthMissing,
    /// A recorded 401/403 that matches none of Cody's own auth messages.
    AuthDenied,
    /// `Network Error: Sourcegraph is unreachable` — `AvailabilityError`, with
    /// `showTryAgain = true`, which the client "distinguishes deliberately" from
    /// a credential error (`behaviours.md:28`, `messages.md:22`).
    EndpointUnreachable,
    /// Cody's `isNetworkLikeError` family: a message containing `ENOTFOUND`,
    /// `ECONNREFUSED`, `ECONNRESET`, `EHOSTUNREACH`, `ETIMEDOUT` or
    /// `SELF_SIGNED_CERT_IN_CHAIN` (`status-codes.md:35`) — a DNS, TLS or proxy
    /// problem, whose settings surface is `cody.net.proxy.*`.
    NetworkUnreachable,
    /// `isContextWindowLimitError` — any error whose message contains
    /// `token limit` (`status-codes.md:32`). The corpus is explicit that this is
    /// "distinct from a rate limit", and the client's own remedy is the
    /// context-free `Try again`, not a wait.
    ContextWindowOverflow,
    /// `Cody could not extract repo name from clone URL {cloneURL}`
    /// (`messages.md:28`, `status-codes.md:36`): the workspace's git remote is
    /// not parseable, so the codebase has no name.
    CodebaseNameUnparseable,
    /// `unable to determine Cody API version` (`messages.md:20`): the client
    /// could not negotiate its API version against the endpoint, and its own
    /// remedy is the `Try again` action that reruns without code context.
    ApiVersionUndetermined,
    /// An abort: `isAbortError` accepts `name === 'AbortError'`,
    /// `type === 'aborted'`, `message === 'aborted'`, `The operation was
    /// aborted`, `This operation was aborted`, `The user aborted a request`;
    /// `isAbortErrorOrSocketHangUp` adds `socket hang up` and `error ===
    /// 'aborted'` (`status-codes.md:33-34`). Info, and "Never retry an abort".
    RequestAborted,
    /// A JSON-RPC frame error in Cody's own protocol: `-32700` ParseError,
    /// `-32600` InvalidRequest, `-32601` MethodNotFound, `-32602`
    /// InvalidParams, `-32603` InternalError (`status-codes.md:20-24`). The
    /// client's own instruction for a malformed frame is "drop the request".
    ProtocolFrameError,
    /// Any other non-2xx: `NetworkError`, `Request to {url} failed with {status}
    /// {statusText}: {content}` (`status-codes.md:31`). Reported with the status
    /// rather than classified, because the status is the classifier.
    RequestFailed,
}

impl CodyCondition {
    /// The condition's stable name, which is what a report and a filter use.
    ///
    /// Named in Cody's own words rather than the registry's, because the
    /// registry's fourteen names are class names and half of these conditions
    /// have no class: `FailureClass::name()` is the shared vocabulary, this is
    /// the client's, and a report carries both rather than collapsing one into
    /// the other.
    pub fn name(self) -> &'static str {
        match self {
            CodyCondition::SettingsNotParseable => "settings-not-parseable",
            CodyCondition::SettingsTruncated => "settings-truncated",
            CodyCondition::SettingsNotAnObject => "settings-not-an-object",
            CodyCondition::SettingShapeWrong => "setting-shape-wrong",
            CodyCondition::SettingEnumUnknown => "setting-enum-unknown",
            CodyCondition::EndpointMalformed => "endpoint-malformed",
            CodyCondition::EndpointShadowedByOverride => "endpoint-shadowed-by-override",
            CodyCondition::ProxyEndpointMalformed => "proxy-endpoint-malformed",
            CodyCondition::CertValidationDisabled => "cert-validation-disabled",
            CodyCondition::SuggestionsOff => "suggestions-off",
            CodyCondition::AllLanguagesDisabled => "all-languages-disabled",
            CodyCondition::AutocompleteTriggerDelay => "autocomplete-trigger-delay",
            CodyCondition::LocalAutocompleteConfigured => "local-autocomplete-configured",
            CodyCondition::CustomHeaderEmpty => "custom-header-empty",
            CodyCondition::CodebaseEmpty => "codebase-empty",
            CodyCondition::McpEntryNotAnObject => "mcp-entry-not-an-object",
            CodyCondition::McpCommandMissing => "mcp-command-missing",
            CodyCondition::McpUrlMalformed => "mcp-url-malformed",
            CodyCondition::QuotaExhausted => "quota-exhausted",
            CodyCondition::PremiumModelFallback => "premium-model-fallback",
            CodyCondition::BillingExhausted => "billing-exhausted",
            CodyCondition::AccessTokenInvalid => "access-token-invalid",
            CodyCondition::EnterpriseUserDotCom => "enterprise-user-dotcom",
            CodyCondition::AuthChallengeRequired => "auth-challenge-required",
            CodyCondition::AuthConfigError => "auth-config-error",
            CodyCondition::ExternalAuthProviderError => "external-auth-provider-error",
            CodyCondition::AuthMissing => "auth-missing",
            CodyCondition::AuthDenied => "auth-denied",
            CodyCondition::EndpointUnreachable => "endpoint-unreachable",
            CodyCondition::NetworkUnreachable => "network-unreachable",
            CodyCondition::ContextWindowOverflow => "context-window-overflow",
            CodyCondition::CodebaseNameUnparseable => "codebase-name-unparseable",
            CodyCondition::ApiVersionUndetermined => "api-version-undetermined",
            CodyCondition::RequestAborted => "request-aborted",
            CodyCondition::ProtocolFrameError => "protocol-frame-error",
            CodyCondition::RequestFailed => "request-failed",
        }
    }
}

/// The registry class a condition routes to, when one carries it.
///
/// Six of Cody's conditions route into the fourteen; the rest route to `None`,
/// which is the honest answer rather than a shrug. The registry's classes each
/// carry a *verb* and a *detector*, and none of them describes "a documented
/// setting holds a value that silently turns the client's own feature off" or
/// "the client's own error class names a context overflow". Mapping those onto
/// `CONFIG-CORRUPT` would be a lie the design forbids outright ("a *semantic*
/// failure is never `CONFIG-CORRUPT`", `RECOVERY-REGISTRY-DESIGN.md` §1), and
/// mapping them onto nothing means the operator still receives a finding with an
/// action — which is what [`CodyFinding::line`] renders.
///
/// The mapping is deliberately conservative in one direction: an endpoint
/// problem in a *value* (`endpoint-malformed`) is not a dead endpoint
/// (`PROVIDER-ENDPOINT-DEAD`), because the class's predicate is the offline dead
/// registry and a malformed value is not in it. The *recorded* forms
/// (`endpoint-unreachable`, `network-unreachable`) do map to it, matching the
/// design's own rule that "a DNS failure or 404 from a base URL is this class".
pub fn registry_class(condition: CodyCondition) -> Option<FailureClass> {
    match condition {
        CodyCondition::SettingsNotParseable | CodyCondition::SettingsNotAnObject => {
            Some(FailureClass::ConfigCorrupt)
        }
        CodyCondition::SettingsTruncated => Some(FailureClass::PartialWrite),
        CodyCondition::QuotaExhausted
        | CodyCondition::PremiumModelFallback
        | CodyCondition::BillingExhausted => Some(FailureClass::ProviderQuotaExhausted),
        CodyCondition::AccessTokenInvalid
        | CodyCondition::EnterpriseUserDotCom
        | CodyCondition::AuthChallengeRequired
        | CodyCondition::AuthConfigError
        | CodyCondition::ExternalAuthProviderError
        | CodyCondition::AuthMissing
        | CodyCondition::AuthDenied => Some(FailureClass::CredentialInvalid),
        CodyCondition::McpEntryNotAnObject
        | CodyCondition::McpCommandMissing
        | CodyCondition::McpUrlMalformed => Some(FailureClass::PluginMcpBroken),
        CodyCondition::EndpointUnreachable | CodyCondition::NetworkUnreachable => {
            Some(FailureClass::ProviderEndpointDead)
        }
        CodyCondition::SettingShapeWrong
        | CodyCondition::SettingEnumUnknown
        | CodyCondition::EndpointMalformed
        | CodyCondition::EndpointShadowedByOverride
        | CodyCondition::ProxyEndpointMalformed
        | CodyCondition::CertValidationDisabled
        | CodyCondition::SuggestionsOff
        | CodyCondition::AllLanguagesDisabled
        | CodyCondition::AutocompleteTriggerDelay
        | CodyCondition::LocalAutocompleteConfigured
        | CodyCondition::CustomHeaderEmpty
        | CodyCondition::CodebaseEmpty
        | CodyCondition::ContextWindowOverflow
        | CodyCondition::CodebaseNameUnparseable
        | CodyCondition::ApiVersionUndetermined
        | CodyCondition::RequestAborted
        | CodyCondition::ProtocolFrameError
        | CodyCondition::RequestFailed => None,
    }
}

/// Where an operator goes for this client.
///
/// The resolved file when the tool has it, and the host editor's own dialog when
/// the corpus records no path for that host (the JetBrains case). Rule 51's
/// requirement is that a finding names a route out, and "the IDE's settings
/// dialog" is a route out even where no file can be named.
fn destination(settings_path: &str) -> String {
    if settings_path.trim().is_empty() {
        "the host editor's Settings (JSON) dialog".to_string()
    } else {
        format!("{settings_path}, through the editor's Settings (JSON) dialog")
    }
}

/// One finding, with the operator's action attached.
///
/// The action is carried beside the detail rather than looked up later by a
/// consumer, because rule 51 is a property of the *finding*: a status that is
/// documented but not reachable from that surface is an unfinished requirement,
/// and a finding whose action is missing is exactly that. Every constructor
/// path in this module fills it.
#[derive(Clone, Debug)]
pub struct CodyFinding {
    pub condition: CodyCondition,
    /// What the client's own documentation says this is, naming the key and the
    /// effective value the operator should see rather than the tool's guess.
    pub detail: String,
    /// The exact action and the exact destination.
    pub action: String,
}

impl CodyFinding {
    /// A finding over one condition, built at the site that read the value.
    fn new(condition: CodyCondition, detail: String, settings_path: &str) -> Self {
        CodyFinding {
            condition,
            detail,
            action: condition_action(condition, settings_path),
        }
    }

    /// The registry class this finding routes to, when one carries it.
    pub fn class(&self) -> Option<FailureClass> {
        registry_class(self.condition)
    }

    /// The line a report prints: the client, the condition, the detail, the
    /// action. A caller that renders this line has rendered everything the
    /// corpus establishes about the finding.
    pub fn line(&self) -> String {
        format!(
            "Sourcegraph Cody {}: {} {}",
            self.condition.name(),
            self.detail,
            self.action
        )
    }
}

/// The exact action and the exact destination for one condition.
///
/// This is the per-client arm of `mcp::operator_action`, written here rather
/// than there because the shared function is generic by design (it has three
/// arms and a fallback that names no destination) and because rule 51 is a
/// per-client requirement: only Cody's own documentation says that a rate limit
/// is cleared by an upgrade behind a `Learn More` button that is *deliberately
/// absent* for `Agentic Chat` (`messages.md:17`), and no shared arm can know
/// that.
///
/// `settings_path` is the resolved artifact path, used only as text. It is
/// passed in so no absolute path from any one machine is written here (rule 54):
/// the caller resolves it per platform and per editor.
pub fn condition_action(condition: CodyCondition, settings_path: &str) -> String {
    let there = destination(settings_path);
    match condition {
        CodyCondition::SettingsNotParseable => format!(
            "Operator action required — Sourcegraph Cody: the host editor's settings file does not parse, so every `cody.*` key in it is inert. Fix the file by hand in {there}. The tool did not write it: the file is the host editor's, not Cody's, and a wrong write takes the editor's whole configuration down with it. No configuration change was made."
        ),
        CodyCondition::SettingsTruncated => format!(
            "Operator action required — Sourcegraph Cody: the host editor's settings file stops part-way through an object, so every key after the truncation is inert. Restore the tail by hand in {there}, or restore the file from the editor's own Settings Sync / a backup you keep. The tool did not write it and did not delete the truncated bytes: they are the evidence of the failure that made them. No configuration change was made."
        ),
        CodyCondition::SettingsNotAnObject => format!(
            "Operator action required — Sourcegraph Cody: the top level of the host editor's settings file is not an object, so no `cody.*` key resolves. Replace it with a JSONC object in {there}. The tool did not write it. No configuration change was made."
        ),
        CodyCondition::SettingShapeWrong => format!(
            "Operator action required — Sourcegraph Cody: a `cody.*` setting holds a value of the wrong shape for what the extension's schema declares, so the extension ignores it. Fix the key in {there}. The tool did not write it. No configuration change was made."
        ),
        CodyCondition::SettingEnumUnknown => format!(
            "Operator action required — Sourcegraph Cody: a `cody.*` enum setting holds a value outside its documented set, so the extension ignores it and the feature stays on its default. Fix the key in {there}. The tool did not write it. No configuration change was made."
        ),
        CodyCondition::EndpointMalformed => format!(
            "Operator action required — Sourcegraph Cody: `cody.serverEndpoint` is not a URL, so every request goes nowhere. Set it to the Sourcegraph instance's base URL in {there}, and check the hidden `override.serverEndpoint` in the same file — it wins over the visible key. No configuration change was made."
        ),
        CodyCondition::EndpointShadowedByOverride => format!(
            "Operator action required — Sourcegraph Cody: a hidden `override.serverEndpoint` is set and `vscode/src/configuration.ts` reads it in preference to `cody.serverEndpoint`, so editing the visible key changes nothing. Edit the hidden key, or clear it, in {there}. No configuration change was made."
        ),
        CodyCondition::ProxyEndpointMalformed => format!(
            "Operator action required — Sourcegraph Cody: `cody.net.proxy.endpoint` is not a URL. Set it to the proxy's URL in {there}. No configuration change was made."
        ),
        CodyCondition::CertValidationDisabled => format!(
            "Operator action required — Sourcegraph Cody: `cody.net.proxy.skipCertValidation` is true, and the extension's own schema documents that it disables certificate checks. Leave it off unless you control the proxy; the tool did not change it, because flipping a TLS check off or on is the operator's security decision and never a repair."
        ),
        CodyCondition::SuggestionsOff => format!(
            "Operator action required — Sourcegraph Cody: `cody.suggestions.mode` is `off`, so Cody proposes nothing at all. Set it to `autocomplete` or `auto-edit` in {there}. No error is logged anywhere, which is why this is reported. No configuration change was made."
        ),
        CodyCondition::AllLanguagesDisabled => format!(
            "Operator action required — Sourcegraph Cody: `cody.autocomplete.languages` matches no language, so every completion is gated off while the rest of Cody works. Add `\"*\": true` — the documented default — in {there}. No configuration change was made."
        ),
        CodyCondition::AutocompleteTriggerDelay => format!(
            "Operator action required — Sourcegraph Cody: `cody.autocomplete.triggerDelay` is not the documented default of 0 ms, so every suggestion is delayed by the amount you set. Lower it in {there}. No configuration change was made."
        ),
        CodyCondition::LocalAutocompleteConfigured => format!(
            "Operator action required — Sourcegraph Cody: `cody.autocomplete.advanced.provider` is `experimental-ollama`, so completions come from the local Ollama named in `cody.autocomplete.experimental.ollamaOptions.url` rather than the gateway. If that Ollama is not running, every completion fails with ENOTFOUND/ECONNREFUSED and nothing else breaks. Start Ollama, correct the URL, or set the provider back to `default` in {there}. No configuration change was made."
        ),
        CodyCondition::CustomHeaderEmpty => format!(
            "Operator action required — Sourcegraph Cody: a header in `cody.customHeaders` has an empty value, so Cody sends the header with no value and the gateway answers 401. Fill it in or remove it in {there}. The tool did not print the value: per-deployment headers can carry a token. No configuration change was made."
        ),
        CodyCondition::CodebaseEmpty => format!(
            "Operator action required — Sourcegraph Cody: `cody.codebase` is set but empty, so Cody has no repository name for the workspace. Set it to the repository's name in {there}, or fix the workspace's git remote so Cody can read it. No configuration change was made."
        ),
        CodyCondition::McpEntryNotAnObject => format!(
            "Operator action required — Sourcegraph Cody: an entry under `cody.mcpServers` is not an object, so that server is not registered and Cody reports nothing about it. Fix the entry in {there}. The tool did not write it: the per-entry schema is unverified in the research, and Cody documents no repair for a malformed `cody.mcpServers`. No configuration change was made."
        ),
        CodyCondition::McpCommandMissing => format!(
            "Operator action required — Sourcegraph Cody: an MCP server under `cody.mcpServers` names a stdio command that is not a file at that path. Point it at an existing binary, or remove the entry by hand, in {there}. The tool did not write it and never removes an entry. No configuration change was made."
        ),
        CodyCondition::McpUrlMalformed => format!(
            "Operator action required — Sourcegraph Cody: an MCP server under `cody.mcpServers` names a URL that does not parse, so the server cannot be reached. Fix the URL in {there}. The tool did not write it. No configuration change was made."
        ),
        CodyCondition::QuotaExhausted => format!(
            "Operator action required — Sourcegraph Cody: the plan's quota is exhausted. The client's own words: `You've used all of your {{feature}} for {{the month|today}}.` — `the month` when `upgradeIsAvailable`, else `today`. Documented remedies: wait until the reset the client derives from the `retry-after` header (all-digits means seconds, anything else is an HTTP date), which the chat error item shows as `Usage will reset {{formatRelative(retryAfterDate, now)}}`; or upgrade through the `Learn More` button on the `Unable to Send Message` error item — for `Agentic Chat` there is deliberately no Learn More, so the upgrade is on the Sourcegraph account itself. Never retry: the corpus records no retry or backoff loop in this client. No configuration change was made and none would help."
        ),
        CodyCondition::PremiumModelFallback => format!(
            "Operator action required — Sourcegraph Cody: the limit on premium models was reached and the client switched the model to Gemini Flash on its own — `Usage limit of premium models reached, switching the model to Gemini Flash.` plus ` You can continue using Gemini Flash, or other standard models.` The quota is the operator's to clear (upgrade, or wait for the reset the client derives from `retry-after`); the model switch is the part that happened without being asked, and it is reported here so the next turn is not a surprise. No configuration change was made and none would help."
        ),
        CodyCondition::BillingExhausted => format!(
            "Operator action required — Sourcegraph Cody: the gateway answered 402, which is billing exhaustion rather than a limit a wait clears. Top up or change the plan on the Sourcegraph account, or switch to an account that is paid up. Never retry and never switch accounts silently. No configuration change was made and none would help."
        ),
        CodyCondition::AccessTokenInvalid => format!(
            "Operator action required — Sourcegraph Cody: `Invalid Access Token: The access token is invalid or has expired`. Sign in again through Cody's sign-in — Sourcegraph dotcom, or your organization's enterprise instance, whichever the account belongs to. The tool never writes, copies or migrates a credential, so this one is yours. No configuration change was made."
        ),
        CodyCondition::EnterpriseUserDotCom => format!(
            "Operator action required — Sourcegraph Cody: `Enterprise User Authentication Error` — based on your email address the client thinks you may be an employee of that enterprise, and its documented remedy is to sign in through your organization's enterprise instance instead of dotcom, contacting your Sourcegraph admin if you need access. The destination is the organization's instance, not sourcegraph.com. The tool never writes a credential. No configuration change was made."
        ),
        CodyCondition::AuthChallengeRequired => format!(
            "Operator action required — Sourcegraph Cody: `Tap Your YubiKey to Authenticate` — your device's authentication expired and must be renewed to access Sourcegraph on your organization's network (CODY-4695). Complete the proxy's own authentication challenge where it is prompted — the device it asks for — and then use the chat error item's `Try again`. A re-sign-in does not clear this one. The tool never writes a credential. No configuration change was made."
        ),
        CodyCondition::AuthConfigError => format!(
            "Operator action required — Sourcegraph Cody: `Auth Config Error` — the auth configuration itself is wrong. Fix the auth config the message names, or the entry under `cody.auth.externalProviders` in {there}. No configuration change was made."
        ),
        CodyCondition::ExternalAuthProviderError => format!(
            "Operator action required — Sourcegraph Cody: `External Auth Provider Error` — a provider registered under `cody.auth.externalProviders` failed. Fix or remove that registration in {there}. No configuration change was made."
        ),
        CodyCondition::AuthMissing => format!(
            "Operator action required — Sourcegraph Cody: `Not authenticated` — a call that required authentication was made without it. Sign in through Cody's own sign-in — Sourcegraph dotcom, or your organization's enterprise instance. The tool never writes a credential. No configuration change was made."
        ),
        CodyCondition::AuthDenied => format!(
            "Operator action required — Sourcegraph Cody: the gateway answered 401 or 403. Sign in again through Cody's sign-in — Sourcegraph dotcom, or your organization's enterprise instance. A 404 on the same request would be the endpoint, not the credential, and the two are never given the same remedy. No configuration change was made."
        ),
        CodyCondition::EndpointUnreachable => format!(
            "Operator action required — Sourcegraph Cody: `Network Error: Sourcegraph is unreachable`, which the client deliberately keeps separate from a credential error. Check `cody.serverEndpoint` — and the hidden `override.serverEndpoint`, which wins — in {there}, then the network path from this machine to it. Retrying is safe here and nowhere else: the client's own `showTryAgain` is true for this class. No configuration change was made and none would help."
        ),
        CodyCondition::NetworkUnreachable => format!(
            "Operator action required — Sourcegraph Cody: the request failed with a network error — one of ENOTFOUND, ECONNREFUSED, ECONNRESET, EHOSTUNREACH, ETIMEDOUT or SELF_SIGNED_CERT_IN_CHAIN. That is DNS, TLS or the proxy, and the client's own surface for all three is `cody.net.proxy.endpoint`, `cody.net.proxy.cacert` and `cody.net.proxy.skipCertValidation` in {there}. Fix the proxy or the DNS path. No configuration change was made and none would help."
        ),
        CodyCondition::ContextWindowOverflow => format!(
            "Operator action required — Sourcegraph Cody: the client's own `isContextWindowLimitError` fired — a message containing `token limit`. This is a context overflow and not a rate limit, and waiting does not clear it. Compact the context: the client's own remedy is the chat error item's `Try again` (`Retry request without code context`, which reruns with `{{repositories: false, files: false}}`), or start a new chat and re-establish the files you need. No configuration change was made."
        ),
        CodyCondition::CodebaseNameUnparseable => format!(
            "Operator action required — Sourcegraph Cody: `Cody could not extract repo name from clone URL`. Fix the workspace's git remote — `git remote set-url <name> <url>` in the repository — so the client can name the codebase, or set `cody.codebase` by hand in {there}. No configuration change was made."
        ),
        CodyCondition::ApiVersionUndetermined => format!(
            "Operator action required — Sourcegraph Cody: `unable to determine Cody API version` — the client could not negotiate its API version against the endpoint, which is why its chat error item offers `Try again` (`Retry request without code context`) and reruns with `{{repositories: false, files: false}}`. If it still fails, check `cody.serverEndpoint` in {there}: an endpoint that is not a Cody gateway answers nothing the client can negotiate against. No configuration change was made."
        ),
        CodyCondition::RequestAborted => format!(
            "Sourcegraph Cody: the request was aborted — the operator's own cancel, or a transport-level `socket hang up`. Never retry an abort: it is the one case in the client's own taxonomy where retrying is wrong. Nothing was changed and nothing needs to be."
        ),
        CodyCondition::ProtocolFrameError => format!(
            "Sourcegraph Cody: a JSON-RPC frame error in the client's own protocol. `-32700` ParseError means a malformed frame and the client's documented instruction is to drop the request; `-32600`/`-32602` are the request payload's fault; `-32601` is a method name; `-32603` InternalError is server-side and nothing on this machine repairs it. `-32604` RequestCanceled exists only in the VS Code enum and is an ordinary cancel. Nothing was changed."
        ),
        CodyCondition::RequestFailed => format!(
            "Operator action required — Sourcegraph Cody: the gateway answered a non-2xx status. The client's own words: `Request to {{url}} failed with {{status}} {{statusText}}: {{content}}`. Read the status for the destination: 401/403 is the sign-in path (dotcom or the organization's instance), 404 is `cody.serverEndpoint` in {there}, 429 is the plan quota. No configuration change was made."
        ),
    }
}

// ------------------------------------------------- the read-side helpers

/// A settings document as Cody can read it.
///
/// The host editor's settings file is JSONC, and the tolerant parse this module
/// performs is the one `classify::json_document` does not: it strips comments
/// and trailing commas first, because `serde_json::from_slice` rejects both and
/// a settings file with a comment in it would otherwise read as corruption.
///
/// An empty or comment-only document answers `None` rather than an empty object:
/// an empty `settings.json` is the editor's own "nothing configured yet" state,
/// and reporting a finding against it would be noise.
pub fn cody_document(text: &str) -> Option<serde_json::Value> {
    let stripped = drop_trailing_commas(&strip_jsonc(text));
    if stripped.trim().is_empty() {
        return None;
    }
    serde_json::from_str(&stripped).ok()
}

/// JSONC comments removed, strings left exactly as they are.
///
/// Hand-rolled because the port is std-plus-serde only, and because the shapes
/// that must survive are the ones a naive stripper breaks: `//` inside a string
/// (every URL in the file), `/*` inside a string, an escaped quote inside a
/// string, and a comment that itself contains a brace or a quote. A `/*` with no
/// terminator swallows the rest of the file, which is what the editor's own
/// reader does — an unterminated comment is a syntax error there, and inventing
/// a terminator here would produce a document the operator never wrote.
pub fn strip_jsonc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    let mut in_string = false;
    let mut escaped = false;
    while let Some(character) = characters.next() {
        if in_string {
            out.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        match character {
            '"' => {
                in_string = true;
                out.push(character);
            }
            '/' => match characters.peek() {
                Some('/') => {
                    for next in characters.by_ref() {
                        if next == '\n' {
                            out.push('\n');
                            break;
                        }
                    }
                }
                Some('*') => {
                    characters.next();
                    while let Some(next) = characters.next() {
                        if next == '*' && characters.peek() == Some(&'/') {
                            characters.next();
                            break;
                        }
                    }
                    out.push(' ');
                }
                _ => out.push(character),
            },
            other => out.push(other),
        }
    }
    out
}

/// Trailing commas removed, outside strings only.
///
/// A comma is dropped when the next non-whitespace character closes a container
/// or the document ends. Comments are already gone by the time this runs, so a
/// comma that was followed by a comment then a brace is still recognised.
fn drop_trailing_commas(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut in_string = false;
    let mut escaped = false;
    let mut index = 0usize;
    while index < characters.len() {
        let character = characters[index];
        if in_string {
            out.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if character == '"' {
            in_string = true;
            out.push(character);
            index += 1;
            continue;
        }
        if character == ',' {
            let mut ahead = index + 1;
            while ahead < characters.len() && characters[ahead].is_whitespace() {
                ahead += 1;
            }
            if ahead >= characters.len() || characters[ahead] == '}' || characters[ahead] == ']' {
                index += 1;
                continue;
            }
        }
        out.push(character);
        index += 1;
    }
    out
}

/// Whether the braces close, which is the truncated-file case a parse alone on a
/// hand-rolled reader can miss. Mirrors `runner::balanced_object` without
/// reaching into a private function, and is only consulted when the parse has
/// already failed, so its cost is paid once per broken file.
fn braces_close(text: &str) -> bool {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut saw_any = false;
    for character in text.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' if in_string => escaped = true,
            '"' => in_string = !in_string,
            '{' if !in_string => {
                depth += 1;
                saw_any = true;
            }
            '}' if !in_string => {
                depth = depth.saturating_sub(1);
                if depth == 0 && saw_any {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// A URL for a report: scheme, host and path, with nothing that could be a
/// credential.
///
/// `cody.serverEndpoint` and `cody.net.proxy.endpoint` are not secrets, but a
/// URL can carry one in userinfo or a query string, and the report is written to
/// a status file an operator may paste. So userinfo, query and fragment are
/// dropped, and the redacted form is what a finding prints.
pub fn redact_url(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return "(not set)".to_string();
    }
    let without_fragment = trimmed.split('#').next().unwrap_or(trimmed);
    let without_query = without_fragment.split('?').next().unwrap_or(without_fragment);
    let authority = match without_query.split_once("://") {
        Some((scheme, rest)) => {
            let host = rest.rsplit('@').next().unwrap_or(rest);
            if host.is_empty() {
                return "(unparseable)".to_string();
            }
            format!("{scheme}://{host}")
        }
        None => without_query.rsplit('@').next().unwrap_or(without_query).to_string(),
    };
    if authority.is_empty() {
        "(unparseable)".to_string()
    } else {
        authority
    }
}

/// Every Cody condition the host editor's settings file carries.
///
/// A pure function of the file's text and the artifact path, which is used only
/// as text: nothing here reads or writes the disk, so a caller can run it over a
/// snapshot in quarantine as readily as over the live file. The path is an
/// argument so that no absolute path from any one machine appears in this module
/// (rule 54) — the caller resolves it per platform and per editor.
///
/// The predicates are the ones the registry's generic detectors cannot express
/// for this client. A `Json`-shaped artifact's parse failure is
/// `CONFIG-CORRUPT`'s job and is reported here too, because Cody's artifact is
/// `Jsonc` and `detect_config_corrupt` only arms on `Shape::Json`; everything
/// after that is a *value* the extension silently ignores or silently acts on.
pub fn conditions_in_settings(text: &str, settings_path: &str) -> Vec<CodyFinding> {
    if text.trim().is_empty() {
        // An empty settings file is the editor's own "nothing configured yet".
        return Vec::new();
    }
    let stripped = drop_trailing_commas(&strip_jsonc(text));
    if stripped.trim().is_empty() {
        // Comments only: still nothing configured.
        return Vec::new();
    }
    let document = match serde_json::from_str::<serde_json::Value>(&stripped) {
        Ok(document) => document,
        Err(_) => {
            // The parse failed after comments and trailing commas were stripped,
            // so the failure is the file's. Whether it is a truncation or simply
            // not a document is what separates PARTIAL-WRITE from CONFIG-CORRUPT,
            // and the design's ordering puts the truncated case first: a file
            // that opens an object and never closes it is a truncated write, and
            // a file that was never a JSON document at all is corruption.
            let opens_an_object = stripped.trim_start().starts_with('{');
            let condition = if opens_an_object && !braces_close(&stripped) {
                CodyCondition::SettingsTruncated
            } else {
                CodyCondition::SettingsNotParseable
            };
            return vec![CodyFinding::new(
                condition,
                format!(
                    "the host editor's settings file ({settings_path}) is not a JSONC document the extension can read, so every `cody.*` key in it is inert"
                ),
                settings_path,
            )];
        }
    };
    let Some(settings) = document.as_object() else {
        return vec![CodyFinding::new(
            CodyCondition::SettingsNotAnObject,
            format!("the top level of {settings_path} is not an object, so no `cody.*` key resolves"),
            settings_path,
        )];
    };

    let mut found: Vec<CodyFinding> = Vec::new();

    // ---- the endpoint surface, and the hidden key that outranks it.
    if let Some(endpoint) = string_setting(settings, "cody.serverEndpoint")
        && !Probe::url_parses(endpoint)
    {
        found.push(CodyFinding::new(
            CodyCondition::EndpointMalformed,
            format!(
                "`cody.serverEndpoint` is {} — not a URL",
                redact_url(endpoint)
            ),
            settings_path,
        ));
    }
    if let Some(hidden) = string_setting(settings, "override.serverEndpoint") {
        found.push(CodyFinding::new(
            CodyCondition::EndpointShadowedByOverride,
            format!(
                "a hidden `override.serverEndpoint` is set to {}, and `vscode/src/configuration.ts` reads it in preference to `cody.serverEndpoint`",
                redact_url(hidden)
            ),
            settings_path,
        ));
    }

    // ---- the proxy and TLS surface.
    if let Some(endpoint) = string_setting(settings, "cody.net.proxy.endpoint")
        && !Probe::url_parses(endpoint)
    {
        found.push(CodyFinding::new(
            CodyCondition::ProxyEndpointMalformed,
            format!(
                "`cody.net.proxy.endpoint` is {} — not a URL",
                redact_url(endpoint)
            ),
            settings_path,
        ));
    }
    if settings.get("cody.net.proxy.skipCertValidation").and_then(|value| value.as_bool())
        == Some(true)
    {
        found.push(CodyFinding::new(
            CodyCondition::CertValidationDisabled,
            "`cody.net.proxy.skipCertValidation` is true, and the extension's schema documents that it disables certificate checks".to_string(),
            settings_path,
        ));
    }
    // The corpus spells this enum two different ways — `behaviours.md`'s
    // settings-surface row says `auto`/`byok`/`vscode`, its network-mode row
    // says `auto`/`bypass`/`vscode` — so both spellings are accepted here and
    // neither is silently chosen. The contradiction is reported in the module's
    // documentation and in the final report.
    check_enum(
        settings,
        "cody.net.mode",
        &["auto", "byok", "bypass", "vscode"],
        &mut found,
        settings_path,
    );
    check_enum(
        settings,
        "cody.chat.defaultLocation",
        &["sticky", "sidebar", "editor"],
        &mut found,
        settings_path,
    );
    check_enum(
        settings,
        "cody.autocomplete.advanced.provider",
        &["default", "experimental-ollama"],
        &mut found,
        settings_path,
    );
    // The documented default for `foldingRanges` is `all`, which is neither of
    // the two values the same row lists as the enum — a corpus oddity, so `all`
    // is accepted here and the oddity is named in the module documentation.
    check_enum(
        settings,
        "cody.experimental.foldingRanges",
        &["lsp", "indentation-based", "all"],
        &mut found,
        settings_path,
    );

    // ---- the silent feature-off settings.
    if let Some(mode) = string_setting(settings, "cody.suggestions.mode") {
        if mode == "off" {
            found.push(CodyFinding::new(
                CodyCondition::SuggestionsOff,
                "`cody.suggestions.mode` is `off`, so Cody proposes nothing at all".to_string(),
                settings_path,
            ));
        } else if !matches!(mode, "autocomplete" | "auto-edit") {
            found.push(CodyFinding::new(
                CodyCondition::SettingEnumUnknown,
                format!("`cody.suggestions.mode` is `{mode}`, outside the documented values `autocomplete`, `auto-edit`, `off`"),
                settings_path,
            ));
        }
    }
    if let Some(languages) = settings.get("cody.autocomplete.languages") {
        match languages {
            serde_json::Value::Object(map) => {
                let any_enabled = map.values().any(|value| value.as_bool() == Some(true));
                let star_disabled =
                    map.get("*").and_then(|value| value.as_bool()) == Some(false);
                if map.is_empty() || (star_disabled && !any_enabled) {
                    found.push(CodyFinding::new(
                        CodyCondition::AllLanguagesDisabled,
                        format!(
                            "`cody.autocomplete.languages` is {} and matches no language, so every completion is gated off against the documented default `{{\"*\": true}}`",
                            describe_languages(map)
                        ),
                        settings_path,
                    ));
                }
            }
            _ => found.push(CodyFinding::new(
                CodyCondition::SettingShapeWrong,
                "`cody.autocomplete.languages` is not the documented map of language id to boolean, so no language is gated in".to_string(),
                settings_path,
            )),
        }
    }
    if let Some(delay) = settings
        .get("cody.autocomplete.triggerDelay")
        .and_then(|value| value.as_f64())
        && delay > 0.0
    {
        found.push(CodyFinding::new(
            CodyCondition::AutocompleteTriggerDelay,
            format!(
                "`cody.autocomplete.triggerDelay` is {delay} ms against the documented default of 0"
            ),
            settings_path,
        ));
    }
    if string_setting(settings, "cody.autocomplete.advanced.provider") == Some("experimental-ollama") {
        let local = settings
            .get("cody.autocomplete.experimental.ollamaOptions")
            .and_then(|options| options.get("url"))
            .and_then(|value| value.as_str())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(redact_url)
            .unwrap_or_else(|| "the documented default http://localhost:11434".to_string());
        found.push(CodyFinding::new(
            CodyCondition::LocalAutocompleteConfigured,
            format!(
                "`cody.autocomplete.advanced.provider` is `experimental-ollama`, so completions come from {local} rather than the gateway"
            ),
            settings_path,
        ));
    }

    // ---- the per-deployment header surface.
    if let Some(headers) = settings.get("cody.customHeaders") {
        match headers {
            serde_json::Value::Object(map) => {
                for (name, value) in map {
                    let empty = value.is_null()
                        || value.as_str().is_none_or(|text| text.trim().is_empty());
                    if empty {
                        found.push(CodyFinding::new(
                            CodyCondition::CustomHeaderEmpty,
                            format!(
                                "the header `{name}` in `cody.customHeaders` has an empty value, so Cody sends the header with no value"
                            ),
                            settings_path,
                        ));
                    }
                }
            }
            _ => found.push(CodyFinding::new(
                CodyCondition::SettingShapeWrong,
                "`cody.customHeaders` is not the documented object of header name to value (default `{}`), so no per-deployment header is applied".to_string(),
                settings_path,
            )),
        }
    }

    // ---- the codebase name.
    if let Some(codebase) = settings.get("cody.codebase")
        && (codebase.is_null()
            || codebase.as_str().is_some_and(|text| text.trim().is_empty()))
    {
        found.push(CodyFinding::new(
            CodyCondition::CodebaseEmpty,
            "`cody.codebase` is set but empty, so Cody has no repository name for the workspace".to_string(),
            settings_path,
        ));
    }

    // ---- the MCP surface: report, never write. The per-entry schema is
    // unverified, so the predicates here read only the keys the shared detector
    // reads and assume nothing else about the shape.
    if let Some(servers) = settings.get("cody.mcpServers") {
        match servers {
            serde_json::Value::Object(map) => {
                for (name, entry) in map {
                    let Some(entry) = entry.as_object() else {
                        found.push(CodyFinding::new(
                            CodyCondition::McpEntryNotAnObject,
                            format!(
                                "the MCP server `{name}` under `cody.mcpServers` is not an object, so it is not registered"
                            ),
                            settings_path,
                        ));
                        continue;
                    };
                    // A path-bearing command can be checked for existence without
                    // a PATH walk; a bare command name is the shared detector's
                    // job and is not duplicated here.
                    if let Some(command) = entry.get("command").and_then(|value| value.as_str()) {
                        let as_path = std::path::Path::new(command.trim());
                        if as_path.components().count() > 1 && !as_path.is_file() {
                            found.push(CodyFinding::new(
                                CodyCondition::McpCommandMissing,
                                format!(
                                    "the MCP server `{name}` under `cody.mcpServers` names the stdio command `{command}`, which is not a file"
                                ),
                                settings_path,
                            ));
                        }
                    }
                    for key in ["url", "uri", "serverUrl"] {
                        if let Some(url) = entry.get(key).and_then(|value| value.as_str())
                            && !Probe::url_parses(url)
                        {
                            found.push(CodyFinding::new(
                                CodyCondition::McpUrlMalformed,
                                format!(
                                    "the MCP server `{name}` under `cody.mcpServers` names the URL `{url}`, which does not parse"
                                ),
                                settings_path,
                            ));
                        }
                    }
                }
            }
            _ => found.push(CodyFinding::new(
                CodyCondition::SettingShapeWrong,
                "`cody.mcpServers` is not the documented object of server name to registration (default `{}`), so no server is registered".to_string(),
                settings_path,
            )),
        }
    }

    found
}

/// A setting's trimmed non-empty string value, or `None`.
///
/// An empty string is treated as absent for the predicates that follow, because
/// the editor's own settings reader treats it that way and an empty
/// `cody.serverEndpoint` is a different finding from a malformed one.
fn string_setting<'a>(
    settings: &'a serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Option<&'a str> {
    settings
        .get(key)
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// The unknown-enum-value arm, shared by every enum setting Cody documents.
fn check_enum(
    settings: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    allowed: &[&str],
    found: &mut Vec<CodyFinding>,
    settings_path: &str,
) {
    if let Some(value) = string_setting(settings, key)
        && !allowed.contains(&value)
    {
        found.push(CodyFinding::new(
            CodyCondition::SettingEnumUnknown,
            format!(
                "`{key}` is `{value}`, outside the documented values {}",
                allowed
                    .iter()
                    .map(|value| format!("`{value}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            settings_path,
        ));
    }
}

/// A language map as the operator sees it, in one line.
///
/// The values in this map are booleans, so rendering them is not a leak; the
/// cap at four entries keeps a report a report and not a dump.
fn describe_languages(map: &serde_json::Map<String, serde_json::Value>) -> String {
    if map.is_empty() {
        return "an empty map".to_string();
    }
    let mut parts: Vec<String> = map
        .iter()
        .take(4)
        .map(|(name, value)| {
            let shown = value
                .as_bool()
                .map(|flag| flag.to_string())
                .unwrap_or_else(|| value.to_string());
            format!("{name}: {shown}")
        })
        .collect();
    if map.len() > 4 {
        parts.push(format!("… and {} more", map.len() - 4));
    }
    format!("{{ {} }}", parts.join(", "))
}

/// Cody's own network-failure markers, from `isNetworkLikeError`
/// (`status-codes.md:35`). Lowercased once here so a caller passes the body as
/// it is.
const NETWORK_MARKERS: &[&str] = &[
    "enotfound",
    "econnrefused",
    "econnreset",
    "ehostunreach",
    "etimedout",
    "self_signed_cert_in_chain",
];

/// Cody's own abort markers, from `isAbortError` and
/// `isAbortErrorOrSocketHangUp` (`status-codes.md:33-34`).
const ABORT_MARKERS: &[&str] = &[
    "aborted",
    "the operation was aborted",
    "this operation was aborted",
    "the user aborted a request",
    "socket hang up",
];

/// Every Cody condition a recorded provider response carries.
///
/// Recorded evidence only: this function never places a call, which is the
/// design's rule for both the quota class ("the tool must never place a call to
/// test a quota") and the credential class ("recorded evidence, never a live
/// probe"). The input is the sweep's own `Recorded` shape, so a caller that
/// already has one passes it straight through.
///
/// The arms are Cody's own error classes, in the order the client's own
/// taxonomy distinguishes them. That order is load-bearing: an
/// `AvailabilityError` is *not* a credential error, the client says so
/// deliberately (`behaviours.md:28`), and a context-window limit is not a rate
/// limit (`status-codes.md:32`). Each arm below is one of those distinctions.
pub fn conditions_in_recorded(recorded: &Recorded, settings_path: &str) -> Vec<CodyFinding> {
    let status = recorded.status;
    let code = recorded.code.trim().to_ascii_lowercase();
    let body = recorded.body.to_ascii_lowercase();
    let mut found: Vec<CodyFinding> = Vec::new();

    // ---- The plan answer. A Cody 429 is a quota with a reset time, not a
    // throttle: the client derives a display string from `retry-after` and
    // never retries, and the body's own words name the feature and the period.
    let is_rate_limit = status == 429 || code.contains("ratelimit") || code == "-32000";
    if is_rate_limit {
        let condition = if body.contains("usage limit of premium models reached") {
            CodyCondition::PremiumModelFallback
        } else if status == 402 {
            CodyCondition::BillingExhausted
        } else {
            CodyCondition::QuotaExhausted
        };
        let retry_after = recorded
            .headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("retry-after") && !value.trim().is_empty());
        let detail = if condition == CodyCondition::PremiumModelFallback {
            let marker = "switching the model to ";
            let model = body.find(marker).map(|start| {
                recorded.body[start + marker.len()..]
                    .trim()
                    .trim_end_matches('.')
            });
            match model {
                Some(model) if !model.is_empty() => format!(
                    "the gateway answered {status} for a Cody feature, which the client's own `RateLimitError` treats as the plan's limit, and Cody silently switched the model to {model}; the wire shape is `retry-after` ({}), `x-ratelimit-limit`, and `upgradeIsAvailable`, which decides whether an upgrade path is offered at all",
                    if retry_after { "present" } else { "absent" }
                ),
                _ => format!(
                    "the gateway answered {status} for a Cody feature, which the client's own `RateLimitError` treats as the plan's limit; the wire shape is `retry-after` ({}), `x-ratelimit-limit`, and `upgradeIsAvailable`, which decides whether an upgrade path is offered at all",
                    if retry_after { "present" } else { "absent" }
                ),
            }
        } else {
            format!(
                "the gateway answered {status} for a Cody feature, which the client's own `RateLimitError` treats as the plan's limit; the wire shape is `retry-after` ({}), `x-ratelimit-limit`, and `upgradeIsAvailable`, which decides whether an upgrade path is offered at all",
                if retry_after { "present" } else { "absent" }
            )
        };
        found.push(CodyFinding::new(condition, detail, settings_path));
    } else if matches!(status, 401 | 403) {
        // ---- The auth family, exactly one arm each: the client's own classes
        // are distinguishable, and collapsing them would send the operator to
        // the wrong destination.
        let condition = if body.contains("tap your yubikey to authenticate") {
            CodyCondition::AuthChallengeRequired
        } else if body.contains("invalid access token") {
            CodyCondition::AccessTokenInvalid
        } else if body.contains("enterprise user authentication error") {
            CodyCondition::EnterpriseUserDotCom
        } else if body.contains("external auth provider error") {
            CodyCondition::ExternalAuthProviderError
        } else if body.contains("auth config error") {
            CodyCondition::AuthConfigError
        } else if body.contains("not authenticated") {
            CodyCondition::AuthMissing
        } else {
            CodyCondition::AuthDenied
        };
        let words = if body.is_empty() {
            "a recorded 401 or 403 with no body".to_string()
        } else {
            format!("the gateway's own words: `{}`", recorded.body.trim())
        };
        found.push(CodyFinding::new(
            condition,
            format!("the credential was rejected — {words}"),
            settings_path,
        ));
    }

    // ---- The reachability family, kept apart from the credential family above
    // exactly as the client keeps it apart.
    if status == 404 || body.contains("sourcegraph is unreachable") {
        found.push(CodyFinding::new(
            CodyCondition::EndpointUnreachable,
            format!(
                "Cody reports the endpoint as unreachable with status {status}, which its own `AvailabilityError` class keeps separate from a credential error"
            ),
            settings_path,
        ));
    } else if NETWORK_MARKERS.iter().any(|marker| body.contains(marker)) {
        let marker = NETWORK_MARKERS
            .iter()
            .find(|marker| body.contains(**marker))
            .copied()
            .unwrap_or("network");
        found.push(CodyFinding::new(
            CodyCondition::NetworkUnreachable,
            format!("the request failed at the transport layer with `{marker}` — DNS, TLS or the proxy"),
            settings_path,
        ));
    }

    // ---- The client's own non-status error classes.
    if body.contains("token limit") {
        found.push(CodyFinding::new(
            CodyCondition::ContextWindowOverflow,
            "Cody's own `isContextWindowLimitError` fired — a message containing `token limit`, which the client's taxonomy keeps distinct from a rate limit".to_string(),
            settings_path,
        ));
    }
    if body.contains("could not extract repo name from clone url") {
        found.push(CodyFinding::new(
            CodyCondition::CodebaseNameUnparseable,
            "`Cody could not extract repo name from clone URL` — the workspace's git remote is not a URL the client can name a codebase from".to_string(),
            settings_path,
        ));
    }
    if body.contains("unable to determine cody api version") {
        found.push(CodyFinding::new(
            CodyCondition::ApiVersionUndetermined,
            "`unable to determine Cody API version` — the client could not negotiate its API version against the endpoint".to_string(),
            settings_path,
        ));
    }

    // ---- Cody's own JSON-RPC protocol codes. `-32000` is the rate-limit code
    // and is handled above; `-32604` exists only in the VS Code enum and is an
    // ordinary cancel.
    if let Ok(number) = code.parse::<i32>() {
        if number == -32604 {
            found.push(CodyFinding::new(
                CodyCondition::RequestAborted,
                "Cody's own JSON-RPC `-32604` RequestCanceled was returned, which only the VS Code enum defines".to_string(),
                settings_path,
            ));
        } else if (-32700..=-32600).contains(&number) {
            found.push(CodyFinding::new(
                CodyCondition::ProtocolFrameError,
                format!("Cody's own JSON-RPC error code {number} was returned for the request"),
                settings_path,
            ));
        }
    }

    // ---- An abort is information, and the one case where retrying is wrong.
    if ABORT_MARKERS.iter().any(|marker| body.contains(marker)) {
        found.push(CodyFinding::new(
            CodyCondition::RequestAborted,
            "the request was aborted — the operator's own cancel, or a transport-level `socket hang up`".to_string(),
            settings_path,
        ));
    }

    // ---- Anything else that is a failure at all: report the status rather than
    // guess a class, because the status is the classifier.
    if found.is_empty() && status >= 400 {
        found.push(CodyFinding::new(
            CodyCondition::RequestFailed,
            format!(
                "the gateway answered {status} and Cody's own `NetworkError` names it `Request to {{url}} failed with {{status}} {{statusText}}: {{content}}`"
            ),
            settings_path,
        ));
    }

    found
}

/// The per-client arm of `mcp::operator_action`, for the fourteen classes.
///
/// The shared function is generic by design: three arms and a fallback that
/// names no destination. This is the version that names one, and it is written
/// here rather than there because only this client's documentation knows that
/// its `Agentic Chat` limit carries no `Learn More`
/// (`sourcegraph-cody/messages.md:17`), that an `EnterpriseUserDotComError` is
/// cleared at the organization's instance and not dotcom (`:24`), and that a
/// proxy challenge is cleared by touching the device rather than signing in
/// again (`:25`). A shared arm cannot know any of that, and a generic arm is
/// exactly the "report a failure with no route out" that rule 51 forbids.
///
/// The wiring is reported to the coordinator rather than made: `mcp::operator_action`
/// is shared code and fifteen agents cannot each add their own dispatch to it.
pub fn operator_action(class: FailureClass) -> String {
    match class {
        FailureClass::ConfigCorrupt => condition_action(CodyCondition::SettingsNotParseable, ""),
        FailureClass::PartialWrite => condition_action(CodyCondition::SettingsTruncated, ""),
        FailureClass::SchemaDrift => "Operator action required — Sourcegraph Cody: the extension contributes no version marker and documents no migration for its settings, so a `cody.*` key the installed version no longer contributes is silently inert and nothing rewrites it. Remove or correct the key by hand in the host editor's Settings (JSON). No configuration change was made.".to_string(),
        FailureClass::StateLoss => "Operator action required — Sourcegraph Cody: the corpus records no session or history store for this client — \"Session/state handling, concurrency limits, and pagination — not traced in the files read\" — so there is no artifact to age, no retention window to quote, and no store the tool may touch. If you lost chat history, Cody has no documented export or restore for it. No configuration change was made.".to_string(),
        FailureClass::SessionDbCorrupt => "Operator action required — Sourcegraph Cody: no session database is documented for this client either — the Cody Agent's own stores were not inspected (\"the `agent/` TypeScript sources and the Rust binary were not inspected\"), and no SQLite path is recorded on any platform. The tool names no file and rebuilds nothing. No configuration change was made.".to_string(),
        FailureClass::CredentialInvalid => condition_action(CodyCondition::AccessTokenInvalid, ""),
        FailureClass::StaleBackup => "Sourcegraph Cody: the client documents no backup set, quarantine directory or rotation rule for any of its settings, so there is nothing to prune and no single-generation file that could masquerade as current. The tool never reads a file the client did not write as a restore source. No configuration change was made.".to_string(),
        FailureClass::PluginMcpBroken => condition_action(CodyCondition::McpEntryNotAnObject, ""),
        FailureClass::LockHeld => "Sourcegraph Cody: no lock file, advisory lock or config-write lock is documented for this client on either host. The report-only arm applies by construction: nothing to take, nothing to delete, nothing to wait on. No configuration change was made.".to_string(),
        FailureClass::TrustApprovalLoss => "Sourcegraph Cody: no trust or approval artifact is documented for this client — the MCP registrations carry no approval state and no enablement file appears in the corpus. The tool never re-grants and never copies a trust marker, and here there is nothing to re-grant. No configuration change was made.".to_string(),
        FailureClass::ProviderEndpointDead => condition_action(CodyCondition::EndpointUnreachable, ""),
        FailureClass::EnvConfigInvalid => "Operator action required — Sourcegraph Cody: no environment variable or `.env` file is documented for this client — every setting is a `cody.*` key in the host editor's settings. Fix the key in the host editor's Settings (JSON) instead. No configuration change was made.".to_string(),
        FailureClass::ProviderQuotaExhausted => condition_action(CodyCondition::QuotaExhausted, ""),
        FailureClass::PathRelocated => "Operator action required — Sourcegraph Cody: no relocation variable is documented for this client — `cody.*` settings live in the host editor's own settings file, whose location the host owns. If a VS Code-lineage editor keeps its settings elsewhere, that is the host's relocation and not Cody's. No configuration change was made and none would help.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A home that is not any real machine's, because a test that hardcodes the
    /// operator's own username is a test that cannot be read by anyone else.
    const HOME: &str = "/home/codytest";

    /// The two host editors resolve to two different shapes, so the adapter does
    /// not assume one. This is the test that would fail if someone collapsed the
    /// JetBrains host into the VS Code path.
    #[test]
    fn the_two_host_editors_resolve_to_two_shapes() {
        let vscode = settings_path(HOME, HostEditor::VsCode, false);
        let jetbrains = settings_path(HOME, HostEditor::JetBrains, false);
        let separator = std::path::MAIN_SEPARATOR;
        let expected = format!(".config{separator}Code{separator}User{separator}settings.json");
        assert!(
            vscode.ends_with(&expected),
            "the linux VS Code variant: {vscode}"
        );
        assert!(
            jetbrains.is_empty(),
            "the JetBrains host records no path, and an empty one is skipped rather than guessed: {jetbrains}"
        );
        assert_ne!(
            settings_path(HOME, HostEditor::VsCode, true),
            vscode,
            "the macOS variant is a different file"
        );
    }

    /// Every platform variant the corpus records, from one home.
    #[test]
    fn the_settings_file_resolves_per_platform() {
        let separator = std::path::MAIN_SEPARATOR;
        let linux = settings_path(HOME, HostEditor::VsCode, false);
        assert!(
            linux.ends_with(&format!(
                ".config{separator}Code{separator}User{separator}settings.json"
            )),
            "linux: {linux}"
        );
        let macos = settings_path(HOME, HostEditor::VsCode, true);
        assert!(
            macos.contains(&format!(
                "Library{separator}Application Support{separator}Code{separator}User{separator}settings.json"
            )),
            "macOS: {macos}"
        );
        let empty = settings_path("", HostEditor::VsCode, false);
        assert!(
            empty.is_empty(),
            "no home is no target, not a relative path"
        );
        let no_editor = settings_path_in("", "Cursor", false);
        assert!(no_editor.is_empty(), "no home resolves to nothing");
    }

    /// A fork host resolves through the one parameterised helper rather than
    /// through a list of guessed directory names.
    #[test]
    fn a_fork_host_resolves_through_the_parameter_and_not_a_guess() {
        let separator = std::path::MAIN_SEPARATOR;
        let fork = settings_path_in(HOME, "Cursor", false);
        assert!(
            fork.ends_with(&format!(
                ".config{separator}Cursor{separator}User{separator}settings.json"
            )),
            "the caller supplies the host directory the corpus has recorded: {fork}"
        );
        let no_directory = settings_path_in(HOME, "  ", false);
        assert!(
            no_directory.is_empty(),
            "an unnamed host resolves to nothing rather than to a wrong file"
        );
    }

    /// The adapter is the registry's data: its slug, its shape, its keys.
    #[test]
    fn the_adapter_names_its_client_and_its_shape() {
        let adapter = sourcegraph_cody(HOME);
        assert_eq!(adapter.slug, "sourcegraph-cody");
        assert_eq!(adapter.display, "Sourcegraph Cody");
        assert!(!adapter.unresearched, "its behaviour is documented");
        assert_eq!(adapter.artifacts.len(), 2, "one artifact per host editor");

        let vscode = &adapter.artifacts[0];
        assert_eq!(vscode.id, "vscode-settings");
        assert_eq!(vscode.shape, Shape::Jsonc, "the host editor's settings are JSONC");
        assert!(vscode.gate_installed, "only touched when the editor is installed");
        assert_eq!(
            vscode.mcp_entry_key,
            Some("cody.mcpServers"),
            "the registration key the detector reads"
        );
        // No fact is declared that the docs do not establish: this is the pin
        // against a later edit adding a path, a retention window or a lock that
        // the corpus never recorded for Cody.
        assert!(vscode.backups.is_none(), "Cody documents no backup set");
        assert!(vscode.schema.is_none(), "Cody documents no version marker");
        assert!(vscode.retention_days.is_none(), "no retention window is documented");
        assert!(vscode.db_error_code.is_none(), "no data-inconsistency code exists");
        assert!(vscode.credential_keys.is_empty(), "the credential store is not a file");
        assert!(vscode.trust_classes.is_empty(), "no approval class is documented");
        assert!(vscode.relocation_vars.is_empty(), "no relocation variable exists");
        assert!(vscode.env_rows.is_empty(), "no env surface is documented");
        assert!(vscode.lock_name.is_none(), "no lock is documented");

        let jetbrains = &adapter.artifacts[1];
        assert_eq!(jetbrains.id, "jetbrains-settings");
        assert_eq!(
            jetbrains.shape,
            Shape::IdeProperty,
            "the host IDE owns the serialisation, so the tool only reports"
        );
        assert!(
            jetbrains.path.is_empty(),
            "no documented path for this host, and rule 54 forbids inventing one"
        );
        assert!(
            !jetbrains.gate_installed,
            "nothing to gate on when there is no path"
        );
    }

    /// Nothing Cody documents repairs anything on its own, so nothing here
    /// carries an automatic licence — and the one class that does carry a verb is
    /// kept out of this client's reach by the shape, which the next test proves.
    #[test]
    fn nothing_self_heals_and_nothing_is_fatal() {
        let adapter = sourcegraph_cody(HOME);
        assert!(
            adapter.self_heals.is_empty(),
            "no documented recovery exists for this client"
        );
        assert!(
            adapter.fatal.is_empty(),
            "nothing Cody documents takes the host editor down with it"
        );
        assert!(
            adapter.degrades_silently.contains(&FailureClass::ConfigCorrupt)
                && adapter.degrades_silently.contains(&FailureClass::ProviderQuotaExhausted),
            "the two silent degraders: an inert settings key, and a plan limit \
             the extension reports only inside its chat panel"
        );
    }

    /// The `Jsonc` shape is not decoration: it is what keeps the shared
    /// `CONFIG-CORRUPT` verb — which *writes* — away from a file the host editor
    /// owns. Rule 40 is the reason, and this test is its proof.
    #[test]
    fn the_host_editors_settings_are_never_written_by_a_repair() {
        let directory = tempfile::tempdir().unwrap();
        let home = directory.path().to_str().unwrap();
        let adapter = sourcegraph_cody(home);
        let artifact = adapter
            .first_artifact()
            .expect("the VS Code settings artifact")
            .clone();
        let parent = std::path::Path::new(&artifact.path)
            .parent()
            .expect("a settings file has a directory")
            .to_path_buf();
        std::fs::create_dir_all(&parent).unwrap();
        // JSONC with a comment and a trailing comma: the shape the editor's own
        // reader accepts, and a file a strict JSON parser would call corrupt.
        let jsonc = "{\n  // where Cody talks to\n  \"cody.serverEndpoint\": \"https://sourcegraph.com\",\n}\n";
        std::fs::write(&artifact.path, jsonc).unwrap();

        let logger = omega_logging::Logger::new(omega_logging::Level::Info, |_line: &str| {});
        let outcome = crate::recovery::runner::repair(
            &adapter,
            &artifact,
            true,
            crate::files::PASS_LOCK_WAIT,
            &logger,
        );
        assert_eq!(
            outcome.skipped, 1,
            "a JSONC artifact is nothing the recovery registry parses or repairs"
        );
        assert!(
            outcome.findings.is_empty(),
            "and it produces no finding, because the shape says nothing is wrong"
        );
        assert_eq!(
            std::fs::read_to_string(&artifact.path).unwrap(),
            jsonc,
            "the bytes are exactly as they were: rule 40, never rewrite what the tool does not own"
        );
    }

    /// The file the shared registry would happily restore is the file Cody does
    /// not own. This is the negative case the whole shape choice exists for: a
    /// broken JSONC settings file is *reported* by this module's own predicate
    /// and left exactly as it is.
    #[test]
    fn a_broken_settings_file_is_reported_and_left_alone() {
        let directory = tempfile::tempdir().unwrap();
        let home = directory.path().to_str().unwrap();
        let adapter = sourcegraph_cody(home);
        let artifact = adapter
            .first_artifact()
            .expect("the VS Code settings artifact")
            .clone();
        let parent = std::path::Path::new(&artifact.path)
            .parent()
            .expect("a settings file has a directory")
            .to_path_buf();
        std::fs::create_dir_all(&parent).unwrap();
        let broken = "{\n  \"cody.serverEndpoint\": \"https://sourcegraph.com\",\n  \"cody.mcpServers\": {";
        std::fs::write(&artifact.path, broken).unwrap();

        let logger = omega_logging::Logger::new(omega_logging::Level::Info, |_line: &str| {});
        let outcome = crate::recovery::runner::repair(
            &adapter,
            &artifact,
            true,
            crate::files::PASS_LOCK_WAIT,
            &logger,
        );
        assert_eq!(outcome.skipped, 1, "still nothing for the runner to restore");
        assert_eq!(
            std::fs::read_to_string(&artifact.path).unwrap(),
            broken,
            "the truncated bytes are the evidence, and they are preserved"
        );

        // This module's own predicate is what reports it, with a route out.
        let found = conditions_in_settings(broken, &artifact.path);
        assert_eq!(
            found.len(),
            1,
            "one finding for one broken file: {:?}",
            found.iter().map(|f| f.condition.name()).collect::<Vec<_>>()
        );
        assert_eq!(found[0].condition, CodyCondition::SettingsTruncated);
        assert_eq!(
            found[0].class(),
            Some(FailureClass::PartialWrite),
            "a truncated tail is PARTIAL-WRITE, not CONFIG-CORRUPT"
        );
        assert!(
            found[0].action.contains("Settings (JSON)"),
            "the action names the destination: {}",
            found[0].action
        );
    }

    /// A synthetic settings path, so no test asserts against a real machine's
    /// home directory (rule 26) and no absolute path enters the module.
    const SETTINGS: &str = "/home/codytest/.config/Code/User/settings.json";

    /// Every condition this client documents, in one list, so the rule-51 sweep
    /// and the gap pin both run over the exhaustive set rather than over
    /// whichever conditions a test happens to remember.
    const ALL_CONDITIONS: &[CodyCondition] = &[
        CodyCondition::SettingsNotParseable,
        CodyCondition::SettingsTruncated,
        CodyCondition::SettingsNotAnObject,
        CodyCondition::SettingShapeWrong,
        CodyCondition::SettingEnumUnknown,
        CodyCondition::EndpointMalformed,
        CodyCondition::EndpointShadowedByOverride,
        CodyCondition::ProxyEndpointMalformed,
        CodyCondition::CertValidationDisabled,
        CodyCondition::SuggestionsOff,
        CodyCondition::AllLanguagesDisabled,
        CodyCondition::AutocompleteTriggerDelay,
        CodyCondition::LocalAutocompleteConfigured,
        CodyCondition::CustomHeaderEmpty,
        CodyCondition::CodebaseEmpty,
        CodyCondition::McpEntryNotAnObject,
        CodyCondition::McpCommandMissing,
        CodyCondition::McpUrlMalformed,
        CodyCondition::QuotaExhausted,
        CodyCondition::PremiumModelFallback,
        CodyCondition::BillingExhausted,
        CodyCondition::AccessTokenInvalid,
        CodyCondition::EnterpriseUserDotCom,
        CodyCondition::AuthChallengeRequired,
        CodyCondition::AuthConfigError,
        CodyCondition::ExternalAuthProviderError,
        CodyCondition::AuthMissing,
        CodyCondition::AuthDenied,
        CodyCondition::EndpointUnreachable,
        CodyCondition::NetworkUnreachable,
        CodyCondition::ContextWindowOverflow,
        CodyCondition::CodebaseNameUnparseable,
        CodyCondition::ApiVersionUndetermined,
        CodyCondition::RequestAborted,
        CodyCondition::ProtocolFrameError,
        CodyCondition::RequestFailed,
    ];

    /// The registry's fourteen classes, so the per-client operator action is
    /// swept over all of them and not only the ones with an easy arm.
    const ALL_CLASSES: &[FailureClass] = &[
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
    ];

    fn findings(text: &str) -> Vec<CodyFinding> {
        conditions_in_settings(text, SETTINGS)
    }

    fn only(text: &str) -> CodyFinding {
        let found = findings(text);
        assert_eq!(
            found.len(),
            1,
            "one finding for one condition, got {:?}",
            found
                .iter()
                .map(|finding| finding.condition.name())
                .collect::<Vec<_>>()
        );
        found.into_iter().next().expect("the one finding")
    }

    /// The host editor's settings are JSONC, so a comment and a trailing comma
    /// are not corruption — and the corpus's own note says comments "are stripped
    /// on read and are not preserved through the write".
    #[test]
    fn a_comment_and_a_trailing_comma_are_not_corruption() {
        let text = "{\n  // a comment with a brace } and a quote \"\n  \"cody.serverEndpoint\": \"https://sourcegraph.com\",\n  /* a block { comment */\n  \"cody.suggestions.mode\": \"autocomplete\",\n}\n";
        let found = findings(text);
        assert!(
            found.is_empty(),
            "nothing to report against a file the editor reads happily: {:?}",
            found
                .iter()
                .map(|finding| finding.condition.name())
                .collect::<Vec<_>>()
        );
    }

    /// A malformed endpoint names the key and the value the operator set — but
    /// never the query string, because a URL can carry a credential.
    #[test]
    fn a_malformed_endpoint_names_the_key_and_redacts_the_value() {
        let found = only("{\"cody.serverEndpoint\": \"example.com/base?access_token=secret\"}");
        assert_eq!(found.condition, CodyCondition::EndpointMalformed);
        assert!(found.detail.contains("cody.serverEndpoint"), "{}", found.detail);
        assert!(
            !found.detail.contains("secret"),
            "the query string is dropped: {}",
            found.detail
        );
        assert!(found.action.contains("Settings (JSON)"), "{}", found.action);
    }

    /// The hidden override is the trap the corpus documents: an operator edits
    /// the visible key and nothing changes, because the other key wins.
    #[test]
    fn the_hidden_override_wins_and_is_reported_for_it() {
        let found = only("{\"override.serverEndpoint\": \"https://enterprise.example\"}");
        assert_eq!(found.condition, CodyCondition::EndpointShadowedByOverride);
        assert!(found.detail.contains("override.serverEndpoint"), "{}", found.detail);
        assert!(found.action.contains("override.serverEndpoint"), "{}", found.action);
    }

    /// A disabled certificate check is a finding even when nothing fails: it is
    /// the one condition here that is about a setting that works.
    #[test]
    fn a_disabled_certificate_check_is_reported_even_when_nothing_fails() {
        let found = only("{\"cody.net.proxy.skipCertValidation\": true}");
        assert_eq!(found.condition, CodyCondition::CertValidationDisabled);
        assert!(found.action.contains("operator's security decision"), "{}", found.action);
    }

    /// The `off` switch no error reports anywhere.
    #[test]
    fn suggestions_off_is_a_finding_with_no_error_to_match() {
        let found = only("{\"cody.suggestions.mode\": \"off\"}");
        assert_eq!(found.condition, CodyCondition::SuggestionsOff);
        assert!(found.detail.contains("proposes nothing"), "{}", found.detail);
    }

    /// A language map that matches nothing gates every completion off while the
    /// rest of the client works.
    #[test]
    fn a_language_map_that_matches_nothing_gates_everything_off() {
        let star = only("{\"cody.autocomplete.languages\": {\"*\": false}}");
        assert_eq!(star.condition, CodyCondition::AllLanguagesDisabled);
        let empty = only("{\"cody.autocomplete.languages\": {}}");
        assert_eq!(empty.condition, CodyCondition::AllLanguagesDisabled);
        // A map that does enable something is not this finding, however narrow.
        assert!(findings("{\"cody.autocomplete.languages\": {\"python\": true}}").is_empty());
    }

    /// The documented non-zero trigger delay is reported with its value.
    #[test]
    fn a_non_default_trigger_delay_names_the_milliseconds() {
        let found = only("{\"cody.autocomplete.triggerDelay\": 250}");
        assert_eq!(found.condition, CodyCondition::AutocompleteTriggerDelay);
        assert!(found.detail.contains("250"), "{}", found.detail);
    }

    /// A local Ollama autocomplete is named with its endpoint, redacted.
    #[test]
    fn a_local_autocomplete_is_named_with_its_endpoint() {
        let found = only(
            "{\"cody.autocomplete.advanced.provider\": \"experimental-ollama\", \"cody.autocomplete.experimental.ollamaOptions\": {\"url\": \"http://localhost:11434\", \"model\": \"deepseek-coder:6.7b-base-q4_K_M\"}}",
        );
        assert_eq!(found.condition, CodyCondition::LocalAutocompleteConfigured);
        assert!(found.detail.contains("localhost:11434"), "{}", found.detail);
    }

    /// An empty header value is a stale token in disguise, and the report never
    /// prints the value that would give it away.
    #[test]
    fn an_empty_custom_header_is_reported_without_printing_its_value() {
        let found = only("{\"cody.customHeaders\": {\"Authorization\": \"\", \"X-Build\": \"7\"}}");
        assert_eq!(found.condition, CodyCondition::CustomHeaderEmpty);
        assert!(found.detail.contains("Authorization"), "{}", found.detail);
        assert!(!found.detail.contains("X-Build"), "a healthy header is not a finding");
    }

    /// An MCP entry that is not an object is reported rather than skipped in
    /// silence, and a well-formed map is not reported at all.
    #[test]
    fn an_mcp_entry_that_is_not_an_object_is_reported() {
        let found = only("{\"cody.mcpServers\": {\"omega\": \"nope\"}}");
        assert_eq!(found.condition, CodyCondition::McpEntryNotAnObject);
        assert!(findings("{\"cody.mcpServers\": {\"omega\": {\"url\": \"https://mcp.example/sse\"}}}").is_empty());
    }

    /// A stdio command that is a path and does not exist is a finding; one that
    /// does exist is not, and a bare command name is left to the shared PATH
    /// walk rather than guessed at here.
    #[test]
    fn an_mcp_command_that_is_not_a_file_is_reported() {
        let directory = tempfile::tempdir().unwrap();
        let present = directory.path().join("server");
        std::fs::write(&present, "#!/bin/sh\n").unwrap();
        let present_text = format!(
            "{{\"cody.mcpServers\": {{\"omega\": {{\"command\": \"{}\"}}}}}}",
            present.to_string_lossy()
        );
        assert!(
            findings(&present_text).is_empty(),
            "a command that exists is not a finding"
        );
        let missing = only(
            "{\"cody.mcpServers\": {\"omega\": {\"command\": \"/definitely/not/here/server\"}}}",
        );
        assert_eq!(missing.condition, CodyCondition::McpCommandMissing);
        assert!(
            findings("{\"cody.mcpServers\": {\"omega\": {\"command\": \"npx\"}}}").is_empty(),
            "a bare command name is the shared detector's PATH walk, not a guess"
        );
    }

    /// The corpus spells `cody.net.mode`'s enum two different ways, so both are
    /// accepted and neither is silently chosen; a value outside both is reported.
    #[test]
    fn the_two_spellings_of_the_network_mode_enum_are_both_accepted() {
        for spelling in ["auto", "byok", "bypass", "vscode"] {
            let text = format!("{{\"cody.net.mode\": \"{spelling}\"}}");
            assert!(
                findings(&text).is_empty(),
                "`{spelling}` is one of the two spellings the corpus records"
            );
        }
        let found = only("{\"cody.net.mode\": \"telepathy\"}");
        assert_eq!(found.condition, CodyCondition::SettingEnumUnknown);
        assert!(found.detail.contains("telepathy"), "{}", found.detail);
    }

    /// The folding-ranges row lists an enum whose documented default is not in
    /// it, so `all` is accepted and the oddity is named rather than resolved.
    #[test]
    fn a_folding_range_value_outside_the_documented_set_is_reported() {
        assert!(
            findings("{\"cody.experimental.foldingRanges\": \"all\"}").is_empty(),
            "the documented default, even though it is neither listed value"
        );
        assert!(
            findings("{\"cody.experimental.foldingRanges\": \"lsp\"}").is_empty(),
            "a documented value"
        );
        let found = only("{\"cody.experimental.foldingRanges\": \"voodoo\"}");
        assert_eq!(found.condition, CodyCondition::SettingEnumUnknown);
    }

    /// A file that is not a document at all is reported, with a route out.
    #[test]
    fn an_unparseable_settings_file_is_reported_with_a_route_out() {
        let found = only("this is not a settings file at all");
        assert_eq!(found.condition, CodyCondition::SettingsNotParseable);
        assert_eq!(found.class(), Some(FailureClass::ConfigCorrupt));
        assert!(found.action.contains("Settings (JSON)"), "{}", found.action);
        assert!(found.action.contains("did not write"), "{}", found.action);
    }

    /// A document whose top level is not an object resolves no key at all.
    #[test]
    fn a_non_object_settings_file_resolves_no_key() {
        let found = only("[\"cody.serverEndpoint\"]");
        assert_eq!(found.condition, CodyCondition::SettingsNotAnObject);
        assert_eq!(found.class(), Some(FailureClass::ConfigCorrupt));
    }

    /// An empty or comment-only settings file is the editor's own "nothing
    /// configured yet", and reporting against it would be noise.
    #[test]
    fn an_empty_or_comment_only_file_yields_nothing() {
        assert!(findings("").is_empty(), "an empty file");
        assert!(findings("   \n  ").is_empty(), "whitespace only");
        assert!(
            findings("// the operator has not configured Cody yet\n").is_empty(),
            "comments only"
        );
        assert!(
            cody_document("/* {} */").is_none(),
            "a comment-only document is no document"
        );
    }

    /// A recorded provider response, in the sweep's own shape.
    fn recorded(status: u16, code: &str, body: &str) -> Recorded {
        Recorded {
            status,
            code: code.to_string(),
            headers: Vec::new(),
            body: body.to_string(),
        }
    }

    fn only_recorded(recorded: &Recorded) -> CodyFinding {
        let found = conditions_in_recorded(recorded, SETTINGS);
        assert_eq!(
            found.len(),
            1,
            "one finding for one recorded response, got {:?}",
            found
                .iter()
                .map(|finding| finding.condition.name())
                .collect::<Vec<_>>()
        );
        found.into_iter().next().expect("the one finding")
    }

    /// A URL with userinfo and a query token survives the stripper, and the
    /// report form has neither.
    #[test]
    fn the_stripper_survives_strings_that_look_like_syntax() {
        let text = "{\n  \"endpoint\": \"https://example.com/a//b\",\n  \"note\": \"/* not a comment */\",\n  \"quoted\": \"he said \\\"hi\\\"\",\n}";
        let document = cody_document(text).expect("a document");
        assert_eq!(document["endpoint"], "https://example.com/a//b");
        assert_eq!(document["note"], "/* not a comment */");
        assert_eq!(document["quoted"], "he said \"hi\"");
    }

    /// A URL is printed without its userinfo, its query or its fragment.
    #[test]
    fn a_url_is_redacted_before_it_reaches_a_report() {
        assert_eq!(
            redact_url("https://user:token@example.com/base?access_token=abc#frag"),
            "https://example.com/base"
        );
        assert_eq!(redact_url("  "), "(not set)");
        assert_eq!(redact_url("https://"), "(unparseable)");
    }

    /// The corpus's only quota marker for this client is prose, which is why the
    /// shared detector cannot see it and this one can.
    #[test]
    fn a_rate_limit_is_the_plan_quota_and_names_the_upgrade_path() {
        let found = only_recorded(&recorded(
            429,
            "",
            "You've used all of your chat messages and commands for the month.",
        ));
        assert_eq!(found.condition, CodyCondition::QuotaExhausted);
        assert_eq!(found.class(), Some(FailureClass::ProviderQuotaExhausted));
        assert!(
            found.action.contains("Learn More") && found.action.contains("Never retry"),
            "the action names both the wait and the upgrade, and forbids the retry: {}",
            found.action
        );
        // The wire shape is part of the finding: the reset time the client derives
        // is the operator's only non-paying remedy.
        let with_retry_after = Recorded {
            status: 429,
            code: String::new(),
            headers: vec![("retry-after".to_string(), "3600".to_string())],
            body: String::new(),
        };
        let found = only_recorded(&with_retry_after);
        assert!(
            found.detail.contains("`retry-after` (present)"),
            "the presence of the header is named: {}",
            found.detail
        );
        assert!(only_recorded(&recorded(429, "-32000", "")).condition == CodyCondition::QuotaExhausted);
    }

    /// The premium-model variant reports the limit *and* the silent model switch,
    /// which is why this class belongs in `degrades_silently`.
    #[test]
    fn a_premium_model_limit_reports_the_silent_switch() {
        let found = only_recorded(&recorded(
            429,
            "",
            "Usage limit of premium models reached, switching the model to Gemini Flash.",
        ));
        assert_eq!(found.condition, CodyCondition::PremiumModelFallback);
        assert!(found.detail.contains("Gemini Flash"), "{}", found.detail);
        assert_eq!(found.class(), Some(FailureClass::ProviderQuotaExhausted));
    }

    /// The auth family, arm by arm: each of Cody's own classes gets its own
    /// destination, and a 401 that names none of them is still reported.
    #[test]
    fn each_auth_sub_class_gets_its_own_destination() {
        let cases = [
            (
                "Invalid Access Token: The access token is invalid or has expired",
                CodyCondition::AccessTokenInvalid,
            ),
            (
                "Enterprise User Authentication Error: Based on your email address we think you may be an employee of Acme.",
                CodyCondition::EnterpriseUserDotCom,
            ),
            (
                "Tap Your YubiKey to Authenticate: Your device's authentication expired and must be renewed to access Sourcegraph on your organization's network.",
                CodyCondition::AuthChallengeRequired,
            ),
            (
                "Auth Config Error: the auth endpoint is unreachable",
                CodyCondition::AuthConfigError,
            ),
            (
                "External Auth Provider Error: the provider rejected the callback",
                CodyCondition::ExternalAuthProviderError,
            ),
            ("Not authenticated", CodyCondition::AuthMissing),
        ];
        for (body, condition) in cases {
            let found = only_recorded(&recorded(401, "", body));
            assert_eq!(found.condition, condition, "for body: {body}");
            assert_eq!(found.class(), Some(FailureClass::CredentialInvalid));
            assert!(
                found.action.contains("sign in")
                    || found.action.contains("Sign in")
                    || found.action.contains("Settings (JSON)")
                    || found.action.contains("proxy"),
                "{condition:?} names a destination: {}",
                found.action
            );
        }
        let generic = only_recorded(&recorded(403, "", ""));
        assert_eq!(generic.condition, CodyCondition::AuthDenied);
        // The challenge is explicitly not cleared by a re-sign-in.
        let challenge = only_recorded(&recorded(
            401,
            "",
            "Tap Your YubiKey to Authenticate: Your device's authentication expired.",
        ));
        assert!(
            challenge.action.contains("does not clear this one"),
            "{}",
            challenge.action
        );
    }

    /// The client deliberately separates an unreachable endpoint from a
    /// credential error, and so does this module.
    #[test]
    fn an_unreachable_endpoint_is_never_reported_as_a_credential_problem() {
        let found = only_recorded(&recorded(404, "", ""));
        assert_eq!(found.condition, CodyCondition::EndpointUnreachable);
        assert_eq!(found.class(), Some(FailureClass::ProviderEndpointDead));
        let availability = only_recorded(&recorded(
            0,
            "AvailabilityError",
            "Network Error: Sourcegraph is unreachable",
        ));
        assert_eq!(availability.condition, CodyCondition::EndpointUnreachable);
        assert!(
            availability.action.contains("Retrying is safe here"),
            "{}",
            availability.action
        );
    }

    /// The transport-layer family, and the two the client keeps apart from a
    /// rate limit.
    #[test]
    fn a_transport_failure_names_the_proxy_settings() {
        let found = only_recorded(&recorded(0, "", "getaddrinfo ENOTFOUND sourcegraph.example"));
        assert_eq!(found.condition, CodyCondition::NetworkUnreachable);
        assert_eq!(found.class(), Some(FailureClass::ProviderEndpointDead));
        assert!(found.action.contains("cody.net.proxy.endpoint"), "{}", found.action);

        let overflow = only_recorded(&recorded(400, "", "token limit exceeded"));
        assert_eq!(overflow.condition, CodyCondition::ContextWindowOverflow);
        assert!(
            overflow.class().is_none(),
            "a context overflow is not a rate limit and not any class today"
        );
        assert!(overflow.action.contains("Try again"), "{}", overflow.action);
    }

    /// The rest of Cody's own error classes, each with its destination.
    #[test]
    fn the_remaining_error_classes_each_name_what_the_operator_does() {
        let remote = only_recorded(&recorded(
            500,
            "",
            "Cody could not extract repo name from clone URL git@github.com:acme/repo.git",
        ));
        assert_eq!(remote.condition, CodyCondition::CodebaseNameUnparseable);
        assert!(remote.action.contains("git remote"), "{}", remote.action);

        let api = only_recorded(&recorded(500, "", "unable to determine Cody API version"));
        assert_eq!(api.condition, CodyCondition::ApiVersionUndetermined);
        assert!(api.action.contains("Try again"), "{}", api.action);

        let protocol = only_recorded(&recorded(0, "-32700", ""));
        assert_eq!(protocol.condition, CodyCondition::ProtocolFrameError);
        assert!(protocol.action.contains("drop the request"), "{}", protocol.action);

        let canceled = only_recorded(&recorded(0, "-32604", ""));
        assert_eq!(canceled.condition, CodyCondition::RequestAborted);
        assert!(canceled.action.contains("Never retry"), "{}", canceled.action);

        let aborted = only_recorded(&recorded(0, "", "The user aborted a request"));
        assert_eq!(aborted.condition, CodyCondition::RequestAborted);

        let failed = only_recorded(&recorded(503, "", ""));
        assert_eq!(failed.condition, CodyCondition::RequestFailed);
        assert!(failed.action.contains("429 is the plan quota"), "{}", failed.action);

        assert!(
            conditions_in_recorded(&recorded(200, "", ""), SETTINGS).is_empty(),
            "a 2xx is not a finding"
        );
    }

    /// Rule 51: every condition, and every class, names a route out. A report
    /// that describes a failure without naming where the operator goes is the
    /// unfinished requirement this registry exists to close.
    #[test]
    fn every_condition_names_a_route_out() {
        for condition in ALL_CONDITIONS {
            let action = condition_action(*condition, SETTINGS);
            assert!(
                !action.trim().is_empty(),
                "{condition:?} carries no action at all"
            );
            let destinations = [
                "Settings (JSON)",
                "sign in",
                "Sign in",
                "Sourcegraph",
                "git remote",
                "proxy",
                "Ollama",
                "upgrade",
                "Try again",
                "chat error item",
                "drop the request",
                "upgrade the plan",
            ];
            assert!(
                destinations.iter().any(|marker| action.contains(marker)),
                "{condition:?} names no destination: {action}"
            );
            assert!(
                action.contains("No configuration change was made")
                    || action.contains("Nothing was changed")
                    || action.contains("never a repair"),
                "{condition:?} does not say what the tool did not do: {action}"
            );
        }
        for class in ALL_CLASSES {
            let action = operator_action(*class);
            assert!(
                !action.trim().is_empty(),
                "{class:?} carries no per-client action"
            );
            assert!(
                action.contains("Settings (JSON)")
                    || action.contains("sign in")
                    || action.contains("Sign in")
                    || action.contains("Learn More")
                    || action.contains("no session")
                    || action.contains("no lock")
                    || action.contains("no trust")
                    || action.contains("no backup")
                    || action.contains("no environment variable")
                    || action.contains("no relocation variable"),
                "{class:?} names no destination: {action}"
            );
        }
    }

    /// Every condition names itself, and the set of conditions with no registry
    /// class is exactly the documented gap rather than whatever happened to be
    /// left out.
    #[test]
    fn every_condition_names_itself_and_the_gap_is_pinned() {
        let mut names: Vec<&str> = ALL_CONDITIONS
            .iter()
            .map(|condition| condition.name())
            .collect();
        names.sort_unstable();
        let unique = names.len();
        names.dedup();
        assert_eq!(names.len(), unique, "no two conditions share a name");
        assert_eq!(ALL_CONDITIONS.len(), 36, "the exhaustive set this client documents");

        let unrouted: Vec<&str> = ALL_CONDITIONS
            .iter()
            .filter(|condition| registry_class(**condition).is_none())
            .map(|condition| condition.name())
            .collect();
        assert_eq!(
            unrouted,
            vec![
                "setting-shape-wrong",
                "setting-enum-unknown",
                "endpoint-malformed",
                "endpoint-shadowed-by-override",
                "proxy-endpoint-malformed",
                "cert-validation-disabled",
                "suggestions-off",
                "all-languages-disabled",
                "autocomplete-trigger-delay",
                "local-autocomplete-configured",
                "custom-header-empty",
                "codebase-empty",
                "context-window-overflow",
                "codebase-name-unparseable",
                "api-version-undetermined",
                "request-aborted",
                "protocol-frame-error",
                "request-failed",
            ],
            "the classes the registry does not yet carry, named so the gap is visible"
        );
    }

    /// The finding line carries the whole finding: the client, the condition,
    /// the detail, the action.
    #[test]
    fn a_finding_line_carries_the_whole_finding() {
        let found = only("{\"cody.suggestions.mode\": \"off\"}");
        let line = found.line();
        assert!(line.starts_with("Sourcegraph Cody suggestions-off:"), "{line}");
        assert!(line.contains("Settings (JSON)"), "{line}");
    }
}