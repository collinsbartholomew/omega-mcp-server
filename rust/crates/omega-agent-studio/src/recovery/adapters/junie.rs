//! junie.rs — Junie: BYOK model profiles, MCP registrations, the sandbox policy
//! and project trust, under one Junie Home.
//!
//! Two products share the name, and only one of them is readable. **Junie CLI**
//! publishes a complete reference (flags, environment variables, config files,
//! MCP, custom models, sandbox, guidelines) at junie.jetbrains.com/docs, and its
//! launcher is open source at github.com/JetBrains/junie (read at commit
//! `cf897aed0b3d376e6905851a3cdefe4e6106eda6`, footer dated 09 December 2026).
//! **The JetBrains IDE plugin, Air and the web/mobile surfaces** are
//! account-gated and closed; only their documented behaviours are recorded. So
//! this adapter covers the CLI, and every fact below is cited to
//! `rust/docs/software/junie/{behaviours,status-codes,messages}.md`.
//!
//! Nothing here is verified against a live install: `junie/messages.md:81-82`
//! and `junie/status-codes.md:105-106` both record that no live run was
//! performed from the research host and the installer was never executed. This
//! record inherits that: it is documentation-derived, and a path the docs name
//! without locating is marked as such rather than guessed into a whole tree.
//!
//! ## The two vocabularies, kept apart
//!
//! Junie is unusually two-sided, so the boundary matters more here than
//! elsewhere. **Provider vocabulary — status codes** — belongs to the families in
//! `rust/docs/providers/<FAMILY>/status-codes.md`: the JetBrains subscription's
//! own quota, and every BYOK provider's 401/402/429. Junie publishes *no* status
//! table for either path (`junie/status-codes.md:101-103`: "No HTTP status codes are
//! published … BYOK traffic is direct CLI→provider"), so no provider class is
//! declared against this client, and none is ever phrased as a crash. **Software
//! vocabulary — runtime blocks, crashes, errors** — is everything the CLI itself
//! does: a profile that will not load, a lock-free MCP server that will not
//! start, a sandbox that refuses to start the runtime, a trust marker that
//! vanished. Those are this file's whole content. A BYOK provider's rate limit
//! is never reported as a Junie crash, and a Junie crash is never reported as
//! though the operator needed to buy a subscription.

use crate::recovery::adapters::{Adapter, Artifact, Shape};
use crate::recovery::registry::FailureClass;

/// Junie — the account-gated client that is also the corpus's most completely
/// documented BYOK channel, which is what makes it repairable-in-place rather
/// than report-only for four classes.
///
/// ## Why Junie Home is the whole address space
///
/// Every user-scope surface the docs name lives under Junie Home, default
/// `~/.junie` on all three platforms (`junie/behaviours.md:124`, and the channel
/// matrix at `:27-35` names no per-OS variant). `JUNIE_HOME` overrides it, which
/// is the `PATH-RELOCATED` artifact below: the variable is reported with its
/// effective root and never followed to write, because "pointing a client at a
/// different directory is a state migration, not a repair". `JUNIE_DATA`
/// (default `~/.local/share/junie`, same row) is the managed launcher's own
/// version-and-archive store; it carries no config, so no recovery artifact is
/// named under it. The project scope (`<project-root>/.junie/…`) is repo-relative
/// and gated by project trust (`:61-65`), so it is named in comments and never
/// resolved from the home this adapter is given.
///
/// ## Why nothing self-heals here
///
/// Junie documents no restore, quarantine or backup walk. The installer's
/// `clearInvalidConfig`-style recovery does not exist in this corpus; the only
/// "never crash" statements are for *unknown keys in otherwise-parseable* files
/// — "valid defaults remain active and concise startup warnings are surfaced"
/// (`junie/behaviours.md:74`, `junie/status-codes.md:87-88`) — which is a
/// degradation, not a repair. Malformed `config.json` / `mcp.json` / model
/// profiles are explicitly "Not documented" (`junie/behaviours.md:75`). So
/// `CONFIG-CORRUPT` sits in `degrades_silently` with no backup set declared: the
/// tool's verb would find nothing licensed to restore from, and the honest verb
/// is a report with the operator's own re-entry path.
///
/// ## The hard blocks, each with its exact action and destination
///
/// A condition Junie documents that it will not clear on its own. Rule 51: the
/// route out is named, never a failure with none.
///
/// 1. **A model profile fails validation on load.** `efforts` "must be non-empty
///    and contain no blank names"; `defaultEffort` "must match an entry in that
///    role's resolved `efforts` list, or the profile fails validation on load";
///    `id` and `apiType` are required; "The profile is unusable, not partially
///    applied" (`junie/behaviours.md:28,72`, `junie/status-codes.md:75-76`).
///    *Action:* edit the named field. *Destination:* the profile file itself —
///    `$JUNIE_HOME/models/<profile-id>.json` (user) or
///    `<project-root>/.junie/models/<profile-id>.json` (project), discovered via
///    `--model-location`, `--model-default-locations` or the `model-locations`
///    keys in `config.json`, and selected as `--model custom:<profile-id>`.
///
/// 2. **A `${VAR}` reference in a profile is unresolved.** "If a referenced
///    environment variable is not set, the profile fails to load and Junie
///    reports an error identifying the missing variable"; references must match
///    `${NAME}` and "No partial secrets" are applied
///    (`junie/behaviours.md:73`, `junie/messages.md:57`,
///    `junie/status-codes.md:74`). *Action:* set the variable (its env twin in
///    CI) or replace the reference with a literal. *Destination:* the profile's
///    field, in the file from block 1.
///
/// 3. **The sandbox refuses to start.** "If `srt` is missing or the platform is
///    unsupported, enabling the sandbox fails with an actionable error instead of
///    running unprotected", and "After failed activation or restoration,
///    terminal execution remains blocked until verification succeeds or you
///    explicitly opt out with `/sandbox off` or the Off configuration option"
///    (`junie/status-codes.md:82-85`). *Actions, in the order the docs give
///    them:* install `srt` or point `JUNIE_SRT_PATH` at it; on Ubuntu run the
///    Linux package's bundled `junie-sandbox-setup.sh --check` and then the
///    printed `sudo /bin/bash -p -- <absolute path> junie-sandbox-setup.sh`
///    (`junie/messages.md:65`); if tracing is degraded, install `strace`
///    (`junie/status-codes.md:89` — missing `strace` is a warning and "sandbox
///    protection remains active"); or opt out with `/sandbox off`. *Destination
///    for a policy edit:* `~/.junie/sandbox.json` is **the only file read** — a
///    project-local `.junie/sandbox.json` "is ignored with a warning"
///    (`junie/behaviours.md:35`) — and a manual edit only takes effect after
///    `/sandbox` is toggled off and on, because "the active session never rereads
///    unapproved content" (`junie/behaviours.md:115`). That last clause is why
///    the policy artifact is report-only: a repair written under a live session
///    would verify on disk and change nothing the client reads.
///
/// 4. **MCP OAuth cannot bind its port.** "If the specified `callbackPort` is
///    already in use, OAuth authorization fails immediately with the port and
///    bind error instead of falling back to `62345`–`62364`", and "combining
///    `useHostedCallback = true` with a port outside `62345`–`62364` fails OAuth
///    before launching the browser" (`junie/status-codes.md:79-80`).
///    *Actions:* free the pinned port, or remove `oauth.callbackPort` and let
///    the client take the first free port in `62345`–`62364`; for
///    `useHostedCallback`, set `oauth.clientId` or use the default range.
///    *Destination:* the server entry's `oauth` block in `~/.junie/mcp/mcp.json`
///    (user) or `<project-root>/.junie/mcp/mcp.json`.
///
/// 5. **A profile's `auth` command fails.** It "fails the request without
///    logging token text on non-zero exit codes, timeouts, empty output, or
///    invalid HTTP header values" (`junie/status-codes.md:86`,
///    `junie/messages.md:59`), with `timeoutMs` default 5000 ms and a
///    `refreshIntervalMs` default of 300000 ms (`junie/behaviours.md:143-144`);
///    on a `401`/`403` the token is refreshed **once** and the request retried
///    **once**, and a failed scheduled refresh keeps the previous token
///    (`:141`). *Action:* fix the command or raise `timeoutMs`. *Destination:*
///    the `auth{command, args, header, scheme}` block of the profile at
///    `$JUNIE_HOME/models/<profile-id>.json` — `~/.junie/config.json` shared
///    `auth` blocks are **not** supported, project profiles load only in a
///    trusted project, and the whole channel needs a CLI newer than `26.12.1`
///    build `4289` (`junie/behaviours.md:30`). When two sources set the same
///    header, "One warning naming the ignored source is logged without secret
///    values" (`junie/messages.md:60`): remove the duplicate — precedence is
///    `auth` > `extraHeaders` > `apiKey`.
///
/// 6. **The project is untrusted.** An untrusted project loads no MCP servers,
///    hooks, extensions, models, plans, demos, custom agents or commands, skills,
///    root or project guidelines, project memory, or automatic
///    migration/onboarding sources, and runs in an isolated temporary Junie
///    directory whose session additions are removed when the process closes
///    (`junie/behaviours.md:62`); headless runs print a `stderr` notice when
///    `.junie` files are skipped (`:63`, `junie/status-codes.md:90`).
///    *Actions:* "Trust this project" in the interactive UI, or `--trust-project`
///    / `JUNIE_TRUST_PROJECT=true` — which "applies only to the current process,
///    never writes markers, and still refuses to trust the user home directory",
///    and where "Ambient `CI=true` is intentionally not auto-trusted because fork
///    pull request workflows also set `CI=true` on untrusted checkouts"
///    (`junie/behaviours.md:64`). If the marker cannot be written and verified,
///    "the trust selection applies to the current run only, and Junie says so
///    once" (`junie/status-codes.md:91`, `junie/messages.md:55`): fix the OS
///    keyring — macOS Keychain / Windows Credential Manager / Linux Secret
///    Service. *Destination for the store:* markers live under
///    `<Junie Home>/trust`, one per exact-project or parent scope, and "cannot
///    grant trust unless its integrity code matches" the keychain key;
///    "Deleting a marker revokes trust on the next process"
///    (`junie/behaviours.md:65`).
///
/// 7. **`/restart` on a non-managed run.** "Restart requires the managed
///    launcher. Direct binary or JAR runs stay open and show an error instead."
///    (`junie/status-codes.md:92`, `junie/messages.md:56`.) *Action:* relaunch
///    through the managed launcher.
///
/// 8. **`--effort` is unsupported, blank, or model-less.** "Fails with an error
///    listing the model's supported efforts if the value is unsupported or blank.
///    Requires `--model`, `JUNIE_MODEL`, `--agent`, or `JUNIE_AGENT`."
///    (`junie/status-codes.md:81`, `junie/messages.md:58`.) *Action:* pass a
///    listed effort with a model selected.
///
/// 9. **`--channel` on the root command.** "passing `--channel` without `update`
///    prints a warning and has no effect" (`junie/status-codes.md:93`,
///    `junie/messages.md:52`). *Action:* `junie update --channel=<name>` (or a
///    one-shot launch flag).
///
/// 10. **The installer or shim refuses.** These are the open source
///     `install.sh`'s own exit-1 blocks (`junie/status-codes.md:38-53`,
///     `junie/messages.md:20-46`), each with its named fix: missing `unzip`
///     (the script prints the per-distro command — `apt-get`, `dnf`, `yum`,
///     `apk`, `pacman`); missing macOS `ditto` ("ships with macOS at
///     /usr/bin/ditto; ensure /usr/bin is on your PATH"); "No release found for
///     platform" / "Unsupported OS"/"Unsupported architecture" (use a supported
///     OS/arch); `Error: Version $version not found in $VERSIONS_DIR` or "Error:
///     No version found. Please reinstall Junie." — reinstall with `curl -fsSL
///     https://junie.jetbrains.com/install.sh | bash`; "Binary not found or not
///     executable" (reinstall that build); `--switch-version=<v>` with an unknown
///     build (`--list-versions`); `Error: Unknown channel '$channel'` (pick a
///     known one); `Error: 'curl' is required to switch channels`; exit `130` is
///     the interrupted update swap — "Retry the update".
///
/// ## Documented conditions that clear themselves
///
/// Named so the tool does not bench or alarm them: unknown keymap and
/// customizations keys never crash — "valid defaults remain active and concise
/// startup warnings are surfaced" and wrong-typed customizations keys "are
/// ignored with a warning in the logs" (`junie/behaviours.md:74`,
/// `junie/status-codes.md:87-88`); an out-of-range MCP `timeout` is "ignored, a
/// warning is logged, and the 60-second default is used" — and the value is in
/// milliseconds, not seconds, so a literal `"timeout": 60` is "rejected instead
/// of being treated as one minute" (`junie/status-codes.md:77`); an invalid
/// `oauth.callbackPort` value is ignored with a warning and the
/// `62345`–`62364` default range is used (`:78`); an MCP server in `Starting`
/// needs only a wait (`:63`); a failed update extraction prints `extract: FAIL`
/// and "the CLI keeps the old version and retries rather than failing the
/// launch" (`:54`); and `--trust-project`'s current-process-only scope
/// re-prompts on the next launch by design.
///
/// ## Documented failures with no registry class today
///
/// Everything else the docs record that can go wrong, enumerated for the
/// coordinator: model-request timeouts, retries and backoff are unpublished
/// (`junie/behaviours.md:140-141`); no headless exit-code contract exists
/// (`:151-153`); the session store's location is undocumented (`:125` — only
/// `events.jsonl` per session with a `transcript.md` beside it is named), so a
/// corrupted session file and a truncated `teleport-session` zip (`:126`) are
/// report-only names until the root is sourced; `settings.json` is documented as
/// a separate precedence channel with no path anywhere in the corpus (`:50`);
/// the keymap drop-in `keybindings.json` is likewise named without a path
/// (`:134`); `secure_credentials.json` is named as the plaintext fallback
/// without its directory (`junie/behaviours.md:65`); and the two
/// documented-but-invisible destinations — a project-local
/// `.junie/sandbox.json` "ignored with a warning" and `hooks`/`brave` from the
/// project config file ignored "For safety" (`junie/behaviours.md:33,35`) — are
/// exactly the rule-51 findings whose surface is the operator-action text
/// requested from the coordinator.
pub fn junie(home: &str) -> Adapter {
    let root = junie_home(home);
    Adapter {
        slug: "junie",
        display: "Junie",
        artifacts: vec![
            Artifact {
                id: "config",
                path: path_under(&root, &["config.json"]),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // `byok`, `proxies`, `hooks`, `auto-update` and `model-locations`
                // (`junie/behaviours.md:29`); the merge order puts the user file
                // last, below an explicitly named `--config-location` and the
                // trusted project file (`:49-52`).
                id: "customizations",
                path: path_under(&root, &["customizations.json"]),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "mcp",
                path: path_under(&root, &["mcp", "mcp.json"]),
                shape: Shape::Json,
                gate_installed: true,
                // The `mcpServers` map, with `command`/`args`/`env` (stdio) or
                // `url`/`headers`/`timeout`/`oauth` (HTTP) per entry; a
                // project-scope server with the same name is shadowed by Junie's
                // own (`junie/behaviours.md:95-96`). The detector reads the
                // on-disk half of PLUGIN-MCP-BROKEN — an unresolvable command,
                // an unparseable URL — which is the documented cause of the
                // client-reported `Failed` status ("invalid configuration …
                // missing dependencies, or server's runtime crash",
                // `junie/status-codes.md:66`). The client-reported statuses
                // (`Failed` → Reconnect, `Authorization required` → Authorize,
                // `Approval required` → Approve, `junie/status-codes.md:64-68`)
                // are `/mcp`-UI facts the tool cannot read from disk; they are
                // named in the module doc and the report, not faked here.
                // `srt` also denies writes to `.mcp.json` while the sandbox is on
                // (`junie/behaviours.md:110`), so a hand fix through the agent
                // itself would be refused — one more reason the tool's own write
                // path exists at all.
                mcp_entry_key: Some("mcpServers"),
                ..Artifact::bare()
            },
            Artifact {
                id: "allowlist",
                path: path_under(&root, &["allowlist.json"]),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "sandbox",
                path: path_under(&root, &["sandbox.json"]),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "profiles",
                path: path_under(&root, &["models"]),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "trust",
                path: path_under(&root, &["trust"]),
                shape: Shape::Json,
                gate_installed: true,
                trust_classes: &["project trust marker"],
                ..Artifact::bare()
            },
            Artifact {
                id: "credentials",
                path: path_under(&root, &["secure_credentials.json"]),
                shape: Shape::SecretStore,
                gate_installed: true,
                credential_keys: &[],
                ..Artifact::bare()
            },
            Artifact {
                id: "relocation",
                path: path_under(&root, &["config.json"]),
                shape: Shape::Json,
                gate_installed: false,
                relocation_vars: &["JUNIE_HOME"],
                default_roots: &[".junie"],
                ..Artifact::bare()
            },
        ],
        // No class may act without the operator's toggle: Junie documents no
        // recovery of its own, so there is no licence to inherit. (The verb's
        // snapshot-first/re-validate-last invariant is the runner's, not the
        // client's, and applies to whatever the coordinator lands later.)
        self_heals: vec![],
        degrades_silently: vec![
            FailureClass::ConfigCorrupt,
            FailureClass::PartialWrite,
            FailureClass::PluginMcpBroken,
            FailureClass::TrustApprovalLoss,
            FailureClass::CredentialInvalid,
            FailureClass::PathRelocated,
            FailureClass::ProviderEndpointDead,
            // A malformed `JUNIE_PROXY_CONFIG` — the inline JSON at precedence
            // step 2 of the merge (`junie/behaviours.md:49`) — has no dotfile to
            // read: the channel is the process environment. It reaches a report
            // through the env-row surface the coordinator is asked for below.
            FailureClass::EnvConfigInvalid,
        ],
        // Nothing in the docs stops the client outright: a sandbox failure
        // "leaves sandbox mode off" rather than killing Junie
        // (`junie/status-codes.md:82`), a bad profile takes one model with it,
        // and the installer's refusals are before launch. No fatal class is a
        // documentation fact here, not an optimism.
        fatal: vec![],
        unresearched: false,
    }
}

/// A path under an already-resolved root, on the host's own separator.
///
/// The join is the crate's own `filepath` port, [`crate::paths::join`], used at
/// 38 call sites across the daemon: the elements are joined with the platform
/// separator and lexically cleaned. This adapter's own contribution is one
/// guard `join` cannot express — an empty root resolves to nothing, because
/// `join` *ignores* an empty element and would otherwise anchor a relative
/// path in the working directory (a target with no home is not a target).
///
/// It exists at all because the recovery module's sibling helper
/// [`crate::recovery::adapters::home_path`] concatenates instead of joining —
/// `home_path(home, ".junie")` yields `<home>.junie`, which is what the build
/// box caught — and nine artifacts resolving to a directory Junie does not use
/// is a silent report-nothing on a real machine. When that helper is fixed
/// centrally (its own `an_empty_home_resolves_to_no_path` test already asserts
/// the join), this collapses back to it.
fn path_under(root: &str, relative: &[&str]) -> String {
    if root.is_empty() {
        return String::new();
    }
    let mut parts: Vec<&str> = Vec::with_capacity(relative.len() + 1);
    parts.push(root);
    parts.extend_from_slice(relative);
    crate::paths::join(&parts)
}

/// Junie Home, the root every artifact above resolves under.
///
/// The default is `~/.junie` on Linux, macOS and Windows alike
/// (`junie/behaviours.md:124`); the caller hands in the platform's
/// already-resolved home, so there is no `cfg(windows)` branch here and the path
/// logic stays one place (rule 54 — an absolute path from any one machine is
/// never written down). An empty home resolves to nothing: a target with no home
/// is not a target, never a relative path in the working directory.
///
/// The `JUNIE_HOME` override is deliberately *not* honoured here. It is the
/// `PATH-RELOCATED` case: the detector reports the effective root from the
/// environment, discovery may re-scope its reads to it, and no repair ever
/// writes there.
pub fn junie_home(home: &str) -> String {
    path_under(home, &[".junie"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recovery::classify::{Probe, classify_with};

    /// The artifact this adapter names, by id.
    fn artifact<'a>(adapter: &'a Adapter, id: &str) -> &'a Artifact {
        adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == id)
            .expect(id)
    }

    /// A JSON string literal for a path, escaped by hand: the port is std-only,
    /// and a temp path that carries backslashes would otherwise land in the
    /// document unescaped.
    fn json_escape(text: &str) -> String {
        let mut out = String::new();
        for character in text.chars() {
            match character {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                other => out.push(other),
            }
        }
        out
    }

    /// Every documented channel is named, and the client is not an
    /// unresearched stub: the CLI's behaviour is published, so this record can
    /// carry facts rather than a guess.
    #[test]
    fn the_adapter_names_the_documented_channels() {
        let adapter = junie("/nonexistent-home");
        assert_eq!(adapter.slug, "junie");
        assert_eq!(adapter.display, "Junie");
        assert!(
            !adapter.unresearched,
            "the docs publish the config surface, so this is not a stub"
        );
        let ids: Vec<&str> = adapter.artifacts.iter().map(|a| a.id).collect();
        for expected in [
            "config",
            "customizations",
            "mcp",
            "allowlist",
            "sandbox",
            "profiles",
            "trust",
            "credentials",
            "relocation",
        ] {
            assert!(
                ids.contains(&expected),
                "{expected} is a documented surface"
            );
        }
    }

    /// Every artifact resolves under the one Junie Home, on the host's own
    /// separator — never an absolute path from any one machine (rule 54). The
    /// home is a synthetic root that exists on no machine: this is pure string
    /// composition, so the test is hermetic on any host (rule 26).
    #[test]
    fn every_artifact_resolves_under_the_junie_home() {
        let separator = std::path::MAIN_SEPARATOR;
        let adapter = junie("/nonexistent-home");
        assert_eq!(
            junie_home("/nonexistent-home"),
            format!("/nonexistent-home{separator}.junie")
        );
        for artifact in &adapter.artifacts {
            assert!(
                artifact
                    .path
                    .starts_with(&format!("/nonexistent-home{separator}.junie")),
                "{} escaped the Junie Home",
                artifact.path
            );
        }
    }

    /// An unconfigured home must not resolve to a relative path in the working
    /// directory: a target with no home is not a target.
    #[test]
    fn an_empty_home_is_no_target_not_a_relative_path() {
        let adapter = junie("");
        assert!(
            adapter.artifacts.iter().all(|a| a.path.is_empty()),
            "no home resolves to nothing, not to ./junie"
        );
    }

    /// A malformed `customizations.json` is `CONFIG-CORRUPT`, and the adapter
    /// declares no `self_heals` licence for it — Junie documents no restore, so
    /// the tool reports and never writes. The revert that breaks this test: an
    /// agent adds `ConfigCorrupt` to `self_heals`, and the next sweep rewrites a
    /// file the client was going to keep.
    #[test]
    fn a_malformed_customizations_file_is_reported_and_never_repaired() {
        let dir = tempfile::tempdir().expect("temp dir");
        let home = dir.path().to_string_lossy().into_owned();
        let adapter = junie(&home);
        let customizations = artifact(&adapter, "customizations");
        std::fs::create_dir_all(
            std::path::Path::new(&customizations.path)
                .parent()
                .expect("parent"),
        )
        .expect("dir");
        std::fs::write(&customizations.path, b"not json at all").expect("write");
        assert_eq!(
            classify_with(customizations, &home, &Probe::bare()),
            Some(FailureClass::ConfigCorrupt),
            "it does not parse, so it is corrupt"
        );
        assert!(
            !adapter.self_heals.contains(&FailureClass::ConfigCorrupt),
            "junie documents no recovery of its own, so the automatic verb has \
             no licence here"
        );
    }

    /// An MCP entry whose command is not on PATH is the broken registration;
    /// one that resolves is not, and a whole file with no servers is not either.
    /// The revert that breaks this test: dropping the `command_resolves` probe
    /// or the `mcp_entry_key` it reads.
    #[test]
    fn an_unresolvable_mcp_command_is_the_broken_registration() {
        let dir = tempfile::tempdir().expect("temp dir");
        let home = dir.path().to_string_lossy().into_owned();
        let adapter = junie(&home);
        let mcp = artifact(&adapter, "mcp");
        std::fs::create_dir_all(std::path::Path::new(&mcp.path).parent().expect("parent"))
            .expect("dir");
        std::fs::write(
            &mcp.path,
            br#"{"mcpServers":{"junie-local":{"command":"junie-mcp-server-that-does-not-exist"}}}"#,
        )
        .expect("write");
        let no_path = Probe {
            path_env: String::new(),
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(mcp, &home, &no_path),
            Some(FailureClass::PluginMcpBroken),
            "a command that resolves nowhere is the documented `Failed` cause"
        );
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).expect("bin dir");
        let server = bin.join("junie-mcp-server");
        std::fs::write(&server, b"#!/bin/sh\n").expect("write server");
        let command = server.to_string_lossy().into_owned();
        std::fs::write(
            &mcp.path,
            format!(
                r#"{{"mcpServers":{{"junie-local":{{"command":"{}"}}}}}}"#,
                json_escape(&command)
            ),
        )
        .expect("rewrite");
        assert_eq!(
            classify_with(mcp, &home, &Probe::bare()),
            None,
            "the same registration with a resolvable command is healthy"
        );
    }

    /// `JUNIE_HOME` set is `PATH-RELOCATED`, reported and never followed to
    /// write; unset is the healthy case. The revert that breaks this test:
    /// dropping `relocation_vars`, so a relocated client's artifacts silently
    /// resolve to the wrong tree.
    #[test]
    fn a_relocated_junie_home_is_reported_and_never_followed() {
        let dir = tempfile::tempdir().expect("temp dir");
        let home = dir.path().to_string_lossy().into_owned();
        let adapter = junie(&home);
        let relocated = artifact(&adapter, "relocation");
        let moved = Probe {
            env: vec![("JUNIE_HOME".to_string(), "/mnt/junie-state".to_string())],
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(relocated, &home, &moved),
            Some(FailureClass::PathRelocated),
        );
        assert_eq!(
            classify_with(relocated, &home, &Probe::bare()),
            None,
            "an unset variable is the healthy case, not a finding"
        );
        assert!(
            !adapter.self_heals.contains(&FailureClass::PathRelocated),
            "a state migration is never a repair"
        );
    }

    /// The two vocabularies, encoded as a test so a future edit cannot mix
    /// them. Junie publishes no quota or billing status
    /// (`junie/status-codes.md:101-103`), so `PROVIDER-QUOTA-EXHAUSTED` is absent:
    /// an account limit is the provider registry's class and is never this
    /// client's crash. A dead `baseUrl` in a profile *is* Junie's own config
    /// surface, so `PROVIDER-ENDPOINT-DEAD` stays — decided offline from the
    /// dead-provider registry, never from a live probe.
    #[test]
    fn the_provider_vocabulary_is_never_a_client_crash() {
        let adapter = junie("/nonexistent-home");
        assert!(
            adapter.fatal.is_empty(),
            "nothing junie documents stops the client outright"
        );
        assert!(
            !adapter
                .degrades_silently
                .contains(&FailureClass::ProviderQuotaExhausted),
            "junie publishes no quota status: the account's quota belongs to the \
             provider families, and reporting it here would tell the operator to \
             buy a subscription for the client's bug"
        );
        assert!(
            adapter
                .degrades_silently
                .contains(&FailureClass::ProviderEndpointDead),
            "a profile's baseUrl is junie's own config surface, so a dead \
             endpoint is a reported config fact, not a crash"
        );
    }

    /// No artifact declares a client backup set: Junie documents no quarantine
    /// or backup walk, so no prune or restore may run over its tree. The revert
    /// that breaks this test: an agent adds a `Backups` record so the restore
    /// verb has "something to restore from" — and the tool starts reading files
    /// Junie never wrote.
    #[test]
    fn no_artifact_declares_a_client_backup_set() {
        let adapter = junie("/nonexistent-home");
        assert!(
            adapter.artifacts.iter().all(|a| a.backups.is_none()),
            "an unowned backup set has no rule, and no rule is not a licence"
        );
    }

    /// The custom model profiles are named as a directory, because the client
    /// writes one file per profile id (`$JUNIE_HOME/models/*.json` and the
    /// project's `.junie/models/*.json`, `junie/behaviours.md:28`). Per-member
    /// detection needs the `members` field requested from the coordinator;
    /// until it lands, a directory read fails and every detector skips, which is
    /// the honest current state.
    #[test]
    fn the_model_profiles_are_named_as_a_directory() {
        let adapter = junie("/nonexistent-home");
        let profiles = artifact(&adapter, "profiles");
        assert!(profiles.path.ends_with("models"), "{}", profiles.path);
        assert_eq!(
            profiles.shape,
            Shape::Json,
            "one JSON profile per file, named by its id"
        );
    }

    /// The trust store is named, with the approval class the docs name: a
    /// project-trust marker under `<Junie Home>/trust`, one per exact-project or
    /// parent scope (`junie/behaviours.md:65`). It reaches a report through the
    /// marker-store detector requested from the coordinator; today no detector
    /// reads it, and the class stays named rather than pretended.
    #[test]
    fn the_trust_store_is_named_for_the_marker_detector() {
        let adapter = junie("/nonexistent-home");
        let trust = artifact(&adapter, "trust");
        assert!(trust.path.ends_with("trust"), "{}", trust.path);
        assert!(
            !trust.trust_classes.is_empty(),
            "the approval class the docs name is carried, not guessed"
        );
    }
}
