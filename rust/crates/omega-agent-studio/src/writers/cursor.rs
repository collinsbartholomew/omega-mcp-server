//! Cursor — the writer for the client that has **no SSE arm**, resolves its own
//! paths by interpolation, and keeps a project-scoped file behind folder trust.
//!
//! # The three facts that make this client unique
//!
//! 1. **No SSE.** The inventory carries `transports: ["stdio",
//!    "streamable_http"]` for Cursor — the `NO_SSE` row, not `ALL_THREE`. The
//!    descriptor gates a registration against that list before it is rendered
//!    (`render.rs`'s `render_mcp`), so an `sse` server for Cursor comes back in
//!    [`crate::writers::Rendered::skipped`] with the reason rather than being
//!    written into a shape the client does not read. That gate is data, not a
//!    branch in this module, and the test here pins that it bites.
//!
//! 2. **The client resolves its own paths, and it has tokens for doing so:**
//!    `${env:NAME}`, `${userHome}` and `${workspaceFolder}`
//!    (`WRITABLE-SURFACE.md` §A, the Cursor row; the inventory's own `notes`).
//!    A writer that absolutises a path into an entry writes one that stops
//!    following the operator's home or the workspace it is opened in, so the
//!    tokens are exposed here as [`env_ref`], [`user_home`] and
//!    [`workspace_folder`] and a caller is meant to reach for them. This module
//!    writes none of them for the `omega` entry, whose only environment value is
//!    a settings *path* the daemon already knows absolutely.
//!
//! 3. **The project file `.cursor/mcp.json` sits behind folder trust**, and the
//!    user-global file is the default
//!    (`WRITABLE-SURFACE.md` §discipline 7: "Default to the user-global file.
//!    Project files need folder trust everywhere: … cursor …"). The trust gate is
//!    [`crate::writers::Scope::Project`] with
//!    [`crate::writers::ProjectTrust::Required`]; the test here pins that an
//!    untrusted folder is refused.
//!
//! # Two things this module deliberately does not write
//!
//! * **A provider or a model.** Cursor's BYOK is GUI-held
//!   (`WRITABLE-SURFACE.md` §B1: "BYOK is GUI Settings > Models; chat models
//!   only"), and the Terminal UI's `[mcp_servers]` in `config.toml` is a
//!   separate channel with its own `grok mcp add`. The file written here is
//!   `~/.cursor/mcp.json` and nothing else.
//! * **An inline secret.** Cursor's own channel for one is `${env:NAME}` — see
//!   [`env_ref`] — and `WRITABLE-SURFACE.md` §discipline 6 is "secrets by
//!   env-var reference or header, never inline". The static-OAuth block
//!   `{CLIENT_ID, CLIENT_SECRET, scopes[]}` is the client's, and its secret goes
//!   in by reference, never by value; [`static_oauth`] is the shape, with the
//!   secret an environment *name*.
//!
//! # What is unknown, and is not guessed
//!
//! `WRITABLE-SURFACE.md` §D item 10 records that **Cursor's parse-failure
//! behaviour for a malformed MCP entry is undocumented** — the file-level
//! behaviour is not, and a file that does not parse is refused by
//! [`crate::writers::merge`] like every other. A *well-formed file holding one
//! bad entry* is the unverified case; this module does not attempt to repair or
//! prune one, because "a guess plus a write is data loss".

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;
use serde_json::{Value, json};

use crate::writers::descriptor::{ConfigFormat, Descriptor, Platform, Scope};
use crate::writers::{WriteOutcome, slice_desired, write_with_backup};

/// The inventory slug this module writes.
pub const SLUG: &str = "cursor";

/// The interpolation token that reads an environment variable.
pub const ENV_TOKEN_PREFIX: &str = "${env:";

/// The interpolation token for the operator's home directory.
pub const USER_HOME_TOKEN: &str = "${userHome}";

/// The interpolation token for the opened workspace's folder.
pub const WORKSPACE_FOLDER_TOKEN: &str = "${workspaceFolder}";

/// An environment reference in Cursor's own interpolation syntax.
///
/// `${env:NAME}` is how a secret reaches a Cursor registration without being
/// written inline. Passing an empty name yields the empty string rather than a
/// dangling `${env:}`, which the client would resolve to nothing.
#[must_use]
pub fn env_ref(name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        return String::new();
    }
    format!("{ENV_TOKEN_PREFIX}{name}}}")
}

/// `${userHome}`, verbatim.
#[must_use]
pub fn user_home() -> String {
    USER_HOME_TOKEN.to_string()
}

/// `${workspaceFolder}`, verbatim.
#[must_use]
pub fn workspace_folder() -> String {
    WORKSPACE_FOLDER_TOKEN.to_string()
}

/// The static-OAuth block Cursor's schema names, with the secret by reference.
///
/// `{CLIENT_ID, CLIENT_SECRET, scopes[]}` — the three keys the contract names —
/// and `CLIENT_SECRET` carries an environment **name** wrapped in
/// [`env_ref`], never a literal, because a writer that inlines a client secret
/// into a config file the operator syncs is the defect `WRITABLE-SURFACE.md`
/// §discipline 6 exists to prevent. An empty `secret_env` yields a block with no
/// `CLIENT_SECRET` key rather than an empty one.
#[must_use]
pub fn static_oauth(client_id: &str, secret_env: &str, scopes: &[String]) -> Value {
    let mut block = serde_json::Map::new();
    if !client_id.trim().is_empty() {
        block.insert("CLIENT_ID".to_string(), json!(client_id.trim()));
    }
    if !secret_env.trim().is_empty() {
        block.insert("CLIENT_SECRET".to_string(), json!(env_ref(secret_env)));
    }
    if !scopes.is_empty() {
        block.insert("scopes".to_string(), json!(scopes));
    }
    Value::Object(block)
}

/// This client's descriptor, resolved from its inventory entry.
///
/// A slug the inventory does not carry yields [`Descriptor::unknown`], which
/// refuses with an empty path.
#[must_use]
pub fn descriptor_for(inventory: &[SoftwareTarget], home: &str, platform: Platform) -> Descriptor {
    let mut descriptor = Descriptor::lookup(inventory, SLUG, home, platform);
    if descriptor.writable() {
        // Pinned rather than read from the entry: `WRITABLE-SURFACE.md` §C2 lists
        // Cursor among the strict-JSON clients, and "the inventory happens to say
        // `json`" is not a guarantee a comment may depend on.
        descriptor.format = ConfigFormat::Json;
    }
    descriptor
}

/// Installs the `omega` entry for Cursor, at the user-global file.
///
/// # Errors
///
/// `Err` only for a failure of the writer itself. Every refusal comes back as an
/// `Ok` [`WriteOutcome`] with [`crate::writers::WriteStatus::Refused`] and the
/// reason.
pub fn install(
    inventory: &[SoftwareTarget],
    home: &str,
    platform: Platform,
    settings_path: Option<&str>,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    install_descriptor(
        &descriptor_for(inventory, home, platform),
        settings_path,
        logger,
    )
}

/// Installs the `omega` entry for an already-resolved Cursor descriptor.
///
/// # Errors
///
/// As [`install`].
pub fn install_descriptor(
    descriptor: &Descriptor,
    settings_path: Option<&str>,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    write_with_backup(descriptor, &slice_desired(settings_path), logger)
}

/// Installs the `omega` entry into Cursor's **project** file.
///
/// The project file needs folder trust, so this is [`crate::writers::write`]
/// with an explicit scope rather than a second writer, and an untrusted folder
/// comes back refused.
///
/// # Errors
///
/// As [`install`].
pub fn install_project(
    descriptor: &Descriptor,
    root: &str,
    trusted: bool,
    settings_path: Option<&str>,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    // No backup sibling on the project path: `write_with_backup` is the
    // user-global seam, and a project file sits in the operator's repository
    // where a stray `.bak` is noise in their working tree. The refusal path is
    // the same code either way.
    crate::writers::write(
        descriptor,
        &slice_desired(settings_path),
        &Scope::Project {
            root: root.to_string(),
            trusted,
        },
        logger,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::{RefusalCode, WriteStatus};
    use omega_logging::Level;

    fn quiet() -> Logger {
        Logger::new(Level::Info, |_line: &str| {})
    }

    fn entry() -> SoftwareTarget {
        SoftwareTarget {
            slug: SLUG.to_string(),
            name: "Cursor".to_string(),
            enabled: true,
            config_path_linux: "~/.cursor/mcp.json".to_string(),
            config_path_darwin: "~/.cursor/mcp.json".to_string(),
            config_path_windows: "%USERPROFILE%\\.cursor\\mcp.json".to_string(),
            format: "json".to_string(),
            mcp_key: "mcpServers".to_string(),
            mcp_verdict: "FILE".to_string(),
            file_installable: true,
            // The inventory's NO_SSE row, not ALL_THREE.
            transports: vec!["stdio".to_string(), "streamable_http".to_string()],
            project_path: ".cursor/mcp.json".to_string(),
            only_if_installed: false,
            rotation: "bridge".to_string(),
            notes: String::new(),
        }
    }

    #[test]
    fn a_fresh_config_is_created_and_strict_json() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.cursor/mcp.json");

        let outcome = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Created,
            "{}",
            outcome.summary()
        );
        assert_eq!(outcome.slice_status(), "created");

        let written = std::fs::read_to_string(&path).unwrap();
        assert!(!written.contains("//"), "strict JSON: {written}");
        let parsed: serde_json::Value = serde_json::from_str(&written).unwrap();
        assert_eq!(parsed["mcpServers"]["omega"]["args"][0], "bridge");
        assert_eq!(parsed["mcpServers"]["omega"]["args"][1], "mcp");
    }

    #[test]
    fn sse_is_refused_because_the_inventory_says_cursor_has_no_sse_arm() {
        let d = descriptor_for(&[entry()], "/home/op", Platform::Linux);
        assert!(!d.accepts(crate::writers::Transport::Sse));
        assert!(d.accepts(crate::writers::Transport::StreamableHttp));

        let mut want = slice_desired(None);
        want.servers[0].transport = crate::writers::Transport::Sse;
        want.servers[0].url = Some("http://127.0.0.1:8091/sse".to_string());

        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.cursor/mcp.json");
        let resolved = descriptor_for(&[entry()], &home, Platform::Linux);
        let outcome = write_with_backup(&resolved, &want, &quiet()).unwrap();

        // The renderer reports it and the writer refuses rather than writing a
        // shape the client does not read.
        assert_eq!(
            outcome.status,
            WriteStatus::Refused,
            "{}",
            outcome.summary()
        );
        assert!(!std::path::Path::new(&path).exists(), "nothing was written");
    }

    #[test]
    fn the_operator_s_own_keys_survive_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.cursor/mcp.json");
        let original = "{\n  \"builtinMcpServers\": {},\n  \"toolCallServerName\": \"cursor-internal\",\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\", \"env\": {\"TOKEN\": \"${env:THEIR_TOKEN}\"} }\n  }\n}\n";
        std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, original).unwrap();

        let outcome = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Updated,
            "{}",
            outcome.summary()
        );

        let written = std::fs::read_to_string(&path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&written).unwrap();
        assert_eq!(parsed["builtinMcpServers"], json!({}));
        assert_eq!(parsed["toolCallServerName"], "cursor-internal");
        assert_eq!(
            parsed["mcpServers"]["theirs"]["env"]["TOKEN"],
            "${env:THEIR_TOKEN}"
        );
        assert!(outcome.preserved.contains(&"builtinMcpServers".to_string()));
        assert!(
            outcome
                .preserved
                .contains(&"toolCallServerName".to_string())
        );
    }

    #[test]
    fn a_file_that_does_not_parse_is_refused_naming_the_path_and_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.cursor/mcp.json");
        let broken = "{\"mcpServers\": {\"theirs\": }}\n";
        std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, broken).unwrap();

        let outcome = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Refused,
            "{}",
            outcome.summary()
        );
        let refusal = outcome.refused.expect("a refusal names why");
        assert!(refusal.reason.contains(&path), "{}", refusal.reason);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
        assert!(!std::path::Path::new(&format!("{path}.bak")).exists());
    }

    #[test]
    fn a_second_install_reports_already_present() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.cursor/mcp.json");

        let first = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(first.slice_status(), "created");
        let after_first = std::fs::read_to_string(&path).unwrap();

        let second = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(second.slice_status(), "already-present");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after_first);
        assert_eq!(after_first.matches("\"omega\"").count(), 1);
    }

    #[test]
    fn the_project_file_is_only_written_when_the_folder_is_trusted() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let d = descriptor_for(&[entry()], &home, Platform::Linux);

        let untrusted =
            install_project(&d, &root.to_string_lossy(), false, None, &quiet()).unwrap();
        assert_eq!(
            untrusted.status,
            WriteStatus::Refused,
            "{}",
            untrusted.summary()
        );
        assert_eq!(
            untrusted.refused.map(|r| r.code),
            Some(RefusalCode::UntrustedProject)
        );
        assert!(!root.join(".cursor/mcp.json").exists());

        let trusted = install_project(&d, &root.to_string_lossy(), true, None, &quiet()).unwrap();
        assert_eq!(
            trusted.status,
            WriteStatus::Created,
            "{}",
            trusted.summary()
        );
        assert!(root.join(".cursor/mcp.json").exists());

        // The user-global file was never touched by a project write.
        assert!(!std::path::Path::new(&format!("{home}/.cursor/mcp.json")).exists());
    }

    #[test]
    fn the_interpolation_tokens_are_the_client_s_own() {
        assert_eq!(env_ref("OMEGA_BRIDGE_TOKEN"), "${env:OMEGA_BRIDGE_TOKEN}");
        assert_eq!(env_ref("  "), "", "no dangling token for an empty name");
        assert_eq!(user_home(), "${userHome}");
        assert_eq!(workspace_folder(), "${workspaceFolder}");
    }

    #[test]
    fn a_static_oauth_block_carries_the_secret_by_reference_not_by_value() {
        let block = static_oauth(
            "omega-client",
            "OMEGA_CLIENT_SECRET",
            &["mcp".to_string(), "offline".to_string()],
        );
        assert_eq!(block["CLIENT_ID"], "omega-client");
        assert_eq!(block["CLIENT_SECRET"], "${env:OMEGA_CLIENT_SECRET}");
        assert_eq!(block["scopes"], json!(["mcp", "offline"]));
        // No secret value anywhere in it.
        let text = serde_json::to_string(&block).unwrap();
        assert!(!text.contains("sk-"), "{text}");

        let no_secret = static_oauth("omega-client", "", &[]);
        assert!(no_secret.get("CLIENT_SECRET").is_none());
        assert!(no_secret.get("scopes").is_none());
    }

    #[test]
    fn a_client_the_inventory_does_not_carry_refuses_rather_than_guessing() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let d = Descriptor::lookup(&[entry()], "brand-new-editor", &home, Platform::Linux);
        assert!(d.path.is_empty());
        let outcome = install_descriptor(&d, None, &quiet()).unwrap();
        assert_eq!(outcome.slice_status(), "refused");
        assert_eq!(
            outcome.refused.map(|r| r.code),
            Some(RefusalCode::NotInInventory)
        );
        assert!(!std::path::Path::new(&format!("{home}/.cursor")).exists());
    }

    #[test]
    fn a_write_leaves_a_backup_beside_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.cursor/mcp.json");
        let original = "{\n  \"builtinMcpServers\": {\"a\": 1}\n}\n";
        std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, original).unwrap();

        install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            std::fs::read_to_string(format!("{path}.bak")).unwrap(),
            original
        );
    }
}
