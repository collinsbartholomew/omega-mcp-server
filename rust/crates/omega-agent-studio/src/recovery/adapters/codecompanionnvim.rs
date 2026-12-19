//! codecompanionnvim.rs — CodeCompanion.nvim: a Neovim plugin with no config
//! file of its own, whose only on-disk surface is the GitHub Copilot credential
//! plane it reads on the operator's behalf.
//!
//! ## The question that decides this file
//!
//! `codecompanionnvim/behaviours.md:12` is unambiguous: `M.setup(args)`
//! deep-copies the argument table and does `vim.tbl_deep_extend("force",
//! defaults, args)` — "Effective config = defaults overridden by user table;
//! **no file-based config layer**". The configuration is a Lua module in the
//! operator's Neovim config.
//!
//! **There is no `Shape` variant for a Lua module**, and a variant would not be
//! the missing piece. Every detector in `classify.rs` reads JSON, JSONC, TOML, a
//! SQLite header or a `NAME=value` env file; none reads Lua. Declaring a shape
//! the registry cannot act on is the declaration `codeium.rs` refuses: it would
//! assert a capability the detectors do not have. **This adapter declares no
//! config artifact.** The Lua surface is named here as a refusal instead, with
//! the two things an operator would need and cannot get from this tool: the
//! `constants` field, which is a hard error that makes `setup()` return
//! immediately (`codecompanionnvim/messages.md:32`), and the legacy keys the
//! client migrates itself.
//!
//! ## What this client does put on disk
//!
//! The Copilot adapter authenticates by reading the Copilot CLI/extension's own
//! credential files. Three of them are named, and all three are shapes the
//! registry can act on (`codecompanionnvim/behaviours.md:26`,
//! `messages.md:27-29`):
//!
//! | File | Shape | What the client does when it is wrong |
//! | --- | --- | --- |
//! | `github-copilot/hosts.json` | JSON | `Copilot Adapter: Could not read token from %s: %s` — "could not be read or decoded" |
//! | `github-copilot/apps.json` | JSON | the same message, the same fallback chain |
//! | `github-copilot/auth.db` | SQLite | read with `sqlite3`, `SELECT token_ciphertext FROM oauth_tokens WHERE auth_authority == 'github.com' LIMIT 1` |
//!
//! The SQL is the client's own, and it was read rather than taken on trust: the
//! query above is verbatim from `olimorris/codecompanion.nvim`
//! `lua/codecompanion/adapters/http/copilot/token.lua:107` as fetched
//! 2026-12-17. So `github.com` is an authority the client itself matches on, not
//! a key name this tool inferred — which is why no `credential_keys` entry is
//! declared for either JSON file. `detect_credential_invalid` reads that list
//! only behind a `SecretStore`/`KeychainEntry` shape gate (`classify.rs:552`),
//! so on a `Json` artifact it would be a field no detector reads.

use crate::recovery::adapters::{Adapter, Artifact, Shape, home_path};
use crate::recovery::registry::FailureClass;

/// The sub-directory the client joins its credential root with.
pub const COPILOT_DIR: &str = "github-copilot";

/// The credential root the client searches first: `$CODECOMPANION_TOKEN_PATH`.
pub const TOKEN_PATH_VAR: &str = "CODECOMPANION_TOKEN_PATH";

/// The second candidate, and the one Neovim's own `stdpath` reads.
pub const XDG_CONFIG_HOME_VAR: &str = "XDG_CONFIG_HOME";

/// The default credential roots, one per platform column of the lookup below.
///
/// They are the roots a relocation variable would *shadow*, named so a report
/// can tell the operator what moved rather than only that something did.
const DEFAULT_ROOTS: &[&str] = &[
    ".config",
    ".config/github-copilot",
    "AppData/Local",
    "AppData/Local/github-copilot",
];

/// Where the client looks for its credential root, in its own documented order.
///
/// ## The order, and where it is authoritative
///
/// This is the lookup order the whole corpus was guessing at, and it is not a
/// guess. Verified 2026-12-17 against the client's own source,
/// `olimorris/codecompanion.nvim` `lua/codecompanion/adapters/http/copilot/token.lua`
/// lines 28-46 (`find_config_path`), which is the file
/// `codecompanionnvim/behaviours.md:26` cites:
///
/// 1. `$CODECOMPANION_TOKEN_PATH`, returned **as-is and unchecked** — the only
///    candidate with no directory test.
/// 2. `$XDG_CONFIG_HOME`, but only `if vim.fn.isdirectory(path) > 0`.
/// 3. On win32, `~/AppData/Local`, same `isdirectory` test.
/// 4. Otherwise `~/.config`, same `isdirectory` test.
/// 5. **Otherwise `nil`.** There is no unconditional fallback: when no
///    candidate is a directory the function returns nothing and the caller
///    reports `Copilot Adapter: No token found`.
///
/// Two consequences the corpus does not state, both of which matter to a tool
/// resolving this path. Every candidate after the first is gated on *being a
/// directory*, so a set-but-non-directory `$XDG_CONFIG_HOME` falls through to
/// `~/.config` rather than winning; and step 5 means "the default" is not a
/// guaranteed answer, so an empty result here is a real outcome and not a
/// failure to resolve. The value returned is a **root**, not a file: the caller
/// still joins `github-copilot/{hosts.json,apps.json,auth.db}` onto it.
///
/// Rule 54: every input is supplied by the caller and no path is machine-specific.
pub fn copilot_credential_root(home: &str, token_path: &str, xdg_config_home: &str) -> String {
    if home.is_empty() {
        return String::new();
    }
    let candidate = |value: &str| -> Option<String> {
        if value.is_empty() {
            return None;
        }
        let trimmed = value.trim_end_matches(['/', '\\']);
        if trimmed.is_empty() {
            return None;
        }
        Some(trimmed.to_string())
    };
    // 1. The explicit override wins with no directory test, exactly as the
    // source returns it.
    if let Some(root) = candidate(token_path) {
        return root;
    }
    // 2-4. Each is tried only when it is a directory; a value that is set but
    // absent falls through to the next candidate rather than winning. The
    // fallback is a named local so its borrow outlives the loop.
    let fallback = default_root(home);
    for value in [xdg_config_home, fallback.as_str()] {
        let Some(root) = candidate(value) else {
            continue;
        };
        if std::path::Path::new(&root).is_dir() {
            return root;
        }
    }
    // 5. No candidate is a directory. The client resolves nothing here and says
    // so; an empty root is the honest answer, never a made-up default.
    String::new()
}

/// The platform's own candidate directory, before the `isdirectory` test.
fn default_root(home: &str) -> String {
    if cfg!(windows) {
        home_path(home, "AppData/Local")
    } else {
        home_path(home, ".config")
    }
}

/// The credential root on the host this binary was built for.
///
/// Read from the environment rather than compiled in. An empty result is a
/// legitimate outcome, not an error: the client itself resolves nothing when no
/// candidate directory exists, and reports `Copilot Adapter: No token found`.
pub fn copilot_credential_root_here(home: &str) -> String {
    let lookup = crate::env::default_lookup();
    copilot_credential_root(home, &lookup(TOKEN_PATH_VAR), &lookup(XDG_CONFIG_HOME_VAR))
}

/// One credential file under the client's root.
///
/// The client joins `github-copilot/<file>` onto whichever root it resolved, so
/// an empty root yields an empty path and the artifact is simply not a target.
pub fn credential_file(root: &str, file: &str) -> String {
    if root.is_empty() {
        return String::new();
    }
    home_path(&home_path(root, COPILOT_DIR), file)
}

/// The `hosts.json` the client decodes, and the `auth.db` it queries.
pub const HOSTS_FILE: &str = "hosts.json";
pub const APPS_FILE: &str = "apps.json";
pub const AUTH_DB_FILE: &str = "auth.db";

/// CodeCompanion.nvim — three credential files, no config file.
pub fn codecompanionnvim(home: &str) -> Adapter {
    let root = copilot_credential_root_here(home);
    Adapter {
        slug: "codecompanionnvim",
        display: "CodeCompanion.nvim",
        artifacts: vec![
            Artifact {
                // The JSON the Copilot adapter decodes first. A decode failure
                // is the client's own documented message
                // (`messages.md:28`), and `Shape::Json` is the one shape whose
                // corruption the registry can actually detect.
                id: "copilot-hosts",
                path: credential_file(&root, HOSTS_FILE),
                shape: Shape::Json,
                gate_installed: true,
                // PATH-RELOCATED rides on the first artifact and covers all
                // three: the client joins every credential file onto the one
                // root, so a variable that moves the root moves them together.
                // Declaring it three times would report the same move three
                // times. `$CODECOMPANION_TOKEN_PATH` overrides the root
                // outright; `$XDG_CONFIG_HOME` is the second candidate.
                relocation_vars: &[TOKEN_PATH_VAR, XDG_CONFIG_HOME_VAR],
                default_roots: DEFAULT_ROOTS,
                ..Artifact::bare()
            },
            Artifact {
                // The second JSON in the same lookup chain, read when `hosts.json`
                // carries nothing usable. Same shape and same detector, and it
                // is a separate file, so it is declared separately rather than
                // folded into the first: a corrupt one says nothing about the other.
                id: "copilot-apps",
                path: credential_file(&root, APPS_FILE),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // The last resort of the lookup chain: a SQLite database read
                // through the `sqlite3` executable, which the client itself
                // requires (`messages.md:29`). A wrong header is
                // SESSION-DB-CORRUPT — reported with the file named, never
                // rebuilt and never rewritten: this is not the tool's own store
                // and the only admitted data-plane repair is crush.db's.
                id: "copilot-auth-db",
                path: credential_file(&root, AUTH_DB_FILE),
                shape: Shape::Sqlite,
                gate_installed: true,
                ..Artifact::bare()
            },
        ],
        // The client migrates its own deprecated config keys and nils the old
        // one (`behaviours.md:13`, `messages.md:33-35`), so SCHEMA-DRIFT is a
        // self-heal — and it is the client's, on a Lua table this tool cannot
        // read. The licence is inherited and never exercised: the tool names the
        // renames and never re-runs a migration.
        self_heals: vec![FailureClass::SchemaDrift],
        degrades_silently: vec![
            FailureClass::ConfigCorrupt,
            FailureClass::SessionDbCorrupt,
            // `is_auth_failure(status)` clears the adapter's cached `cmd:` values
            // on a 401 or 403 (`status-codes.md:20`). The recorded arm of the
            // credential detector runs before any shape gate, so this class arms
            // on evidence the client actually produced rather than on a file the
            // tool cannot open.
            FailureClass::CredentialInvalid,
            // `$CODECOMPANION_TOKEN_PATH` and `$XDG_CONFIG_HOME` both move the
            // credential root, and with it all three artifacts above.
            FailureClass::PathRelocated,
        ],
        fatal: vec![],
        unresearched: false,
    }
}

/// Classes this client could be mis-read as exhibiting, each with the reason it
/// is not borrowed merely to fill the registry.
///
/// Each reason is a documented fact, not a gap in the research: the class as the
/// registry defines it has no evidence and no detector here. Pinned in a test so
/// a later edit cannot add one back without naming why.
pub const CLASSES_NOT_EXHIBITED: &[(FailureClass, &str)] = &[
    (
        FailureClass::PartialWrite,
        "the client writes none of these three files — it reads the Copilot CLI's and the extension's — and documents no staging sibling; a half-written credential file belongs to whichever tool wrote it, not here",
    ),
    (
        FailureClass::StateLoss,
        "behaviours.md records session/state persistence as explicitly not traced, and detect_state_loss needs a retention window in days plus a named setting; neither exists for this client",
    ),
    (
        FailureClass::StaleBackup,
        "no backup, quarantine or rotation set is documented over any of the three files, and the client never writes them at all; a prune would delete credentials the Copilot CLI still needs",
    ),
    (
        FailureClass::LockHeld,
        "no lock file is documented. The token fetch is serialised by a Lua flag plus vim.wait (5000 ms, 50 ms interval) inside one Neovim process, which is in-process state no file detector can see",
    ),
    (
        FailureClass::TrustApprovalLoss,
        "no trust store and no transport fingerprint. The adapter catalogue is a name-to-endpoint table, and an endpoint change is a config edit rather than a fingerprint binding",
    ),
    (
        FailureClass::EnvConfigInvalid,
        "detect_env_config_invalid reads a Shape::Env file of NAME=value lines. This client resolves env from cmd:, file:, os.getenv, a dotted schema path or a literal — the failures are documented ([Adapters] Command execution failed, Could not find file) but none of them is a file this detector reads",
    ),
    (
        FailureClass::PluginMcpBroken,
        "PLUGIN-MCP-SURFACE.md §32 records the verdict as UNKNOWN, not absent: the documented surface is the HTTP and ACP adapter catalogues, both of which are not MCP, and no registration was found in the cited sources",
    ),
    (
        FailureClass::ProviderQuotaExhausted,
        "the client has no 429 branch and reads no Retry-After (status-codes.md:35-37), so no quota evidence originates here. A spend-cap 429 is reported against the provider that emitted it, never against this client",
    ),
];

/// The operator's route out, with the exact action and destination named.
///
/// Rule 51: a class the tool cannot fix says so *and* says where to go. The
/// credential remedies belong to the Copilot CLI and the GitHub account, and
/// are never phrased as though the operator needed to buy anything.
pub fn operator_action(class: FailureClass) -> &'static str {
    match class {
        FailureClass::SchemaDrift => {
            "The client migrates its own deprecated keys and nils the old one on the next setup: strategies → interactions, buffer_sync_all → sync_all, buffer_sync_diff → sync_diff, chat.editor_context → interactions.shared.editor_context, context_management.trigger → context_management.compaction.trigger, allowed_in_yolo_mode → protect, judge_in_yolo_mode → judge. Destination: the adapters table in your require(\"codecompanion\").setup{} call, renamed by hand so the warning stops. A `constants` field is not drift and is not migrated — remove it, because setup() returns immediately while it is present. No configuration change was made."
        }
        FailureClass::ConfigCorrupt => {
            "The client could not decode this file: \"Copilot Adapter: Could not read token from <path>: <err>\". It belongs to the GitHub Copilot CLI or extension that wrote it, not to this tool, so nothing here was rewritten. Destination: re-run the Copilot CLI's own authentication so it rewrites the file, or delete the one corrupt file and re-authenticate. No configuration change was made."
        }
        FailureClass::SessionDbCorrupt => {
            "auth.db is the Copilot CLI's and extension's database, read here only through sqlite3. Nothing was opened for write, rebuilt or deleted. Destination: the Copilot CLI's own sign-out and sign-in, which rewrites the store; use sqlite3 yourself only if you intend to inspect token_ciphertext. No database state was changed."
        }
        FailureClass::CredentialInvalid => {
            "Authenticate the GitHub Copilot CLI or the Copilot extension first — this adapter only reads what they wrote. If the key came from a cmd: env value, note that a 401 or 403 clears that cache, so the next request re-runs the command; if it came from GITHUB_TOKEN it is honoured only when CODESPACES is also set. Destination: the Copilot CLI's login flow, or github.com's settings if the token was revoked. No credential was written."
        }
        FailureClass::PathRelocated => {
            "CODECOMPANION_TOKEN_PATH or XDG_CONFIG_HOME moves the credential root, and the client joins github-copilot/{hosts.json,apps.json,auth.db} onto it. Re-run the sweep with that variable set so the artifacts resolve where they really are. Note the client tests each candidate with isdirectory, so a set-but-missing directory falls through to the platform default rather than winning. No configuration change was made."
        }
        _ => {
            "Read the reported CodeCompanion.nvim message — its HTTP failures are formatted as \"<status> error: \" with the raw body in stderr — and use the adapter's own setup handler or the provider's status documentation. No configuration change was made."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No config artifact is declared, because there is no config file and no
    /// shape the registry could parse. This is the refusal, and the test is what
    /// keeps it a decision rather than an omission.
    #[test]
    fn the_record_declares_the_credential_plane_and_no_config_file() {
        let adapter = codecompanionnvim("/nonexistent-home");
        assert_eq!(adapter.slug, "codecompanionnvim");
        assert_eq!(adapter.display, "CodeCompanion.nvim");
        assert!(!adapter.unresearched);
        assert_eq!(adapter.artifacts.len(), 3);

        let shapes: Vec<Shape> = adapter.artifacts.iter().map(|a| a.shape).collect();
        assert_eq!(shapes, vec![Shape::Json, Shape::Json, Shape::Sqlite]);
        let ids: Vec<&str> = adapter
            .artifacts
            .iter()
            .map(|artifact| artifact.id)
            .collect();
        assert_eq!(
            ids.as_slice(),
            &["copilot-hosts", "copilot-apps", "copilot-auth-db"]
        );
        for artifact in &adapter.artifacts {
            assert!(artifact.gate_installed);
            assert!(artifact.backups.is_none());
            assert!(artifact.schema.is_none());
            assert!(artifact.retention_days.is_none());
            assert!(artifact.lock_name.is_none());
            assert!(!artifact.irreversible);
            assert!(artifact.env_rows.is_empty());
        }
        // The relocation rides on the first artifact only: one root, one move.
        assert_eq!(
            adapter.artifacts[0].relocation_vars,
            &[TOKEN_PATH_VAR, XDG_CONFIG_HOME_VAR]
        );
        assert_eq!(adapter.artifacts[0].default_roots, DEFAULT_ROOTS);
        assert!(adapter.artifacts[1].relocation_vars.is_empty());
        assert!(adapter.artifacts[2].relocation_vars.is_empty());
    }

    /// The lookup order, pinned against `token.lua:28-46`.
    ///
    /// The first candidate is returned unchecked; the rest only when they are
    /// directories; and when none is, the answer is **nothing** — there is no
    /// unconditional fallback, which is the detail every other adapter was
    /// guessing at.
    #[test]
    fn the_credential_root_follows_the_documented_order() {
        let directory = tempfile::tempdir().unwrap();
        let home = directory.path().to_str().unwrap();
        let config = directory.path().join("xdg");
        std::fs::create_dir_all(&config).unwrap();
        let config = config.to_str().unwrap().to_string();

        // 1. The explicit override wins, and wins without existing as a
        // directory: the source returns it with no isdirectory test.
        assert_eq!(
            copilot_credential_root(home, "/somewhere/else", &config),
            "/somewhere/else"
        );

        // 2. `$XDG_CONFIG_HOME` wins when it is a directory.
        assert_eq!(copilot_credential_root(home, "", &config), config);

        // 3. A set-but-not-a-directory falls through rather than winning. The
        // platform default is created first so the fall-through is observable:
        // with no default directory either, step 5 answers nothing and this
        // assertion would be testing the wrong branch.
        let missing = directory.path().join("nope");
        std::fs::create_dir_all(default_root(home)).unwrap();
        assert_eq!(
            copilot_credential_root(home, "", missing.to_str().unwrap()),
            default_root(home),
            "a non-directory candidate must fall through to the platform default"
        );

        // 4-5. With nothing set, the platform default answers when it exists;
        // a home with no `.config` answers nothing at all.
        assert_eq!(copilot_credential_root(home, "", ""), default_root(home));
        let bare = directory.path().join("bare");
        std::fs::create_dir_all(&bare).unwrap();
        assert!(
            copilot_credential_root(bare.to_str().unwrap(), "", "").is_empty(),
            "no candidate directory means the client resolves nothing, and so does this"
        );
    }

    /// Rule 54 and rule 26: no machine-specific path, and an unconfigured home
    /// is no target rather than a relative path in the working directory.
    #[test]
    fn an_empty_home_is_no_target() {
        assert!(copilot_credential_root("", "", "").is_empty());
        assert!(copilot_credential_root("", "/somewhere", "/elsewhere").is_empty());
        assert!(credential_file("", HOSTS_FILE).is_empty());
        assert!(credential_file("/root/", HOSTS_FILE).contains("github-copilot"));
    }

    /// The client joins `github-copilot/<file>` onto the root it resolved.
    #[test]
    fn every_credential_file_sits_under_the_same_directory() {
        let separator = std::path::MAIN_SEPARATOR;
        let expected = format!("/root{separator}github-copilot{separator}");
        for file in [HOSTS_FILE, APPS_FILE, AUTH_DB_FILE] {
            let path = credential_file("/root", file);
            assert!(path.starts_with(&expected), "{path}");
            assert!(path.ends_with(file));
        }
    }

    /// Each refusal is pinned: the class is declared nowhere on the record, and
    /// the reason names the evidence gap rather than waving at it.
    #[test]
    fn classes_without_evidence_are_not_claimed() {
        let adapter = codecompanionnvim("/nonexistent-home");
        for (class, reason) in CLASSES_NOT_EXHIBITED {
            assert!(
                reason.len() > 40,
                "{class}: name the evidence gap, do not wave at it"
            );
            assert!(!adapter.self_heals.contains(class), "{class}");
            assert!(!adapter.fatal.contains(class), "{class}");
            assert!(!adapter.degrades_silently.contains(class), "{class}");
        }
        assert!(
            !CLASSES_NOT_EXHIBITED
                .iter()
                .any(|(class, _)| *class == FailureClass::ConfigCorrupt),
            "CONFIG-CORRUPT is a real finding here: the client names the message"
        );
    }

    /// Every declared class carries a route out with a destination named, which
    /// is rule 51: not a failure, but the way past it. Each route also states
    /// whether the tool wrote anything, in the vocabulary of the thing it would
    /// have written — a credential route says "no credential was written" and a
    /// database route says "no database state was changed", and neither should
    /// be forced into the config route's wording.
    #[test]
    fn every_declared_class_has_a_route_out() {
        let adapter = codecompanionnvim("/nonexistent-home");
        let declared = adapter
            .self_heals
            .iter()
            .chain(adapter.degrades_silently.iter())
            .chain(adapter.fatal.iter());
        for class in declared {
            let action = operator_action(*class).to_ascii_lowercase();
            assert!(
                action.len() > 60,
                "{class}: name the action and the destination"
            );
            assert!(
                [
                    "no configuration change was made",
                    "no credential was written",
                    "no database state was changed",
                ]
                .iter()
                .any(|phrase| action.contains(phrase)),
                "{class}: say plainly whether the tool wrote anything"
            );
        }
    }

    /// The credential files belong to the Copilot CLI, not to this tool, and
    /// nothing here rewrites one. This drives the runner end to end over a
    /// truncated `hosts.json` — the client's own "Could not read token" case —
    /// and proves the bytes survive it untouched.
    #[test]
    fn a_corrupt_credential_file_is_reported_and_left_alone() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().to_str().unwrap();
        let mut adapter = codecompanionnvim(root);
        let mut artifact = adapter.artifacts[0].clone();
        artifact.path = credential_file(root, HOSTS_FILE);
        adapter.artifacts[0].path = artifact.path.clone();

        let parent = std::path::Path::new(&artifact.path).parent().unwrap();
        std::fs::create_dir_all(parent).unwrap();
        let truncated = "{\"github.com\": {\"oauth_token\": \"gho_abc";
        std::fs::write(&artifact.path, truncated).unwrap();

        let logger = omega_logging::Logger::new(omega_logging::Level::Info, |_line: &str| {});
        let outcome = crate::recovery::runner::repair(
            &adapter,
            &artifact,
            false,
            crate::files::PASS_LOCK_WAIT,
            &logger,
        );

        assert_eq!(outcome.repaired, 0, "no credential file is ever restored");
        assert!(outcome.failed.is_empty(), "and nothing fails");
        assert_eq!(outcome.findings.len(), 1, "the corruption is reported once");
        assert!(
            !outcome.findings[0].automatic,
            "and never acted on by itself"
        );
        assert_eq!(
            std::fs::read_to_string(&artifact.path).unwrap(),
            truncated,
            "the truncated bytes are the operator's evidence and they are preserved"
        );
    }
}
