//! Claude Code — the writer for the client whose MCP registrations live in the
//! **state** file, not the settings file, and which reads that file as strict
//! JSON.
//!
//! # The three facts that make this client unique
//!
//! Every one of them is a row of `WRITABLE-SURFACE.md` §A or
//! `rust/docs/software/claude-code/behaviours.md`, cited where it is used.
//!
//! 1. **The user-scope MCP file is `~/.claude.json`, not
//!    `~/.claude/settings.json`.** The inventory entry names
//!    `~/.claude/settings.json`, and that is correct — it is the *settings*
//!    file (permissions, hooks, `env`, the model chain). The MCP registration
//!    has three other homes: the project `.mcp.json`, the user-scope
//!    `~/.claude.json`, and org-scope `managed-mcp.json`, which is an operator
//!    action (`WRITABLE-SURFACE.md` §A, rows "MCP (project)", "MCP (user/local)"
//!    and "managed policy"). The tool defaults to the user-global file, so this
//!    module points the descriptor at `~/.claude.json` and leaves
//!    [`Descriptor::raw_path`] holding the entry's own spelling so a report can
//!    show both.
//!
//! 2. **Strict JSON. A `//` comment or a trailing comma is a syntax error**
//!    (`behaviours.md:62`; `WRITABLE-SURFACE.md` §C2). Two consequences, and
//!    this module enforces both rather than relying on the entry's `format`
//!    string: the descriptor's format is pinned to [`ConfigFormat::Json`], and a
//!    file that does not parse as strict JSON is refused *here*, before any byte
//!    moves, with the quarantine destination the client itself uses named in the
//!    reason. Nothing this writer emits contains a comment — the JSON renderer
//!    has no comment channel at all.
//!
//! 3. **The file is lock-serialised and the client rewrites it.** A command
//!    adding or removing a `user` or `local` MCP server holds a lock on
//!    `~/.claude.json` (`CLAUDE_CODE_CONFIG_LOCK_WAIT_MS`; "with it unset, the
//!    command waits about 10 to 20 seconds" before `MCP server was not saved or
//!    removed`) — `behaviours.md:138`. An unparseable file is copied to
//!    `~/.claude/backups/.claude.json.corrupted.<timestamp>` and those copies
//!    accumulate with no pruning (`behaviours.md:71`).
//!
//! # What this module deliberately does *not* do
//!
//! * It does **not** quarantine. The client copies the broken file aside and
//!   leaves the original in place; a writer that moved it would consume the only
//!   copy of the evidence (`WRITABLE-SURFACE.md` §discipline 4 — goose and Void
//!   are the counter-examples named there). [`quarantine_dir`] and
//!   [`quarantine_pattern`] exist so a refusal can *name* where the client will
//!   put it, which is the useful half of the information.
//! * It does not write `managed-mcp.json` or `managed-settings.json`: org scope
//!   is an operator action.
//! * It does not write a provider or a model. Claude Code is Anthropic-only with
//!   no provider key in settings; the documented channel is
//!   `ANTHROPIC_BASE_URL`/`ANTHROPIC_AUTH_TOKEN` plus `apiKeyHelper`
//!   (`WRITABLE-SURFACE.md` §B1). A caller that wants that goes through
//!   [`crate::writers::Desired::sections`], not through this module.

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{ConfigFormat, Descriptor, Platform, RefusalCode};
use crate::writers::{WriteOutcome, WriteStatus, refusal, slice_desired, write_with_backup};

/// The inventory slug this module writes.
pub const SLUG: &str = "claude-code";

/// The user-scope MCP file, as `WRITABLE-SURFACE.md` §A names it.
///
/// `~/.claude.json` sits *beside* `~/.claude/`, not inside it: the settings file
/// is `~/.claude/settings.json` and the state file is its sibling.
pub const USER_SCOPE_MCP_FILE: &str = "~/.claude.json";

/// The directory Claude Code itself copies an unparseable state file into
/// (`behaviours.md:71`).
pub const QUARANTINE_DIR: &str = "~/.claude/backups";

/// The file-name stem of a quarantined copy: the state file's name plus
/// `.corrupted.<timestamp>`.
pub const QUARANTINE_STEM: &str = ".claude.json.corrupted";

/// This client's descriptor, resolved from its inventory entry.
///
/// A slug the inventory does not carry yields [`Descriptor::unknown`], which
/// refuses with an empty path: no researched path means no write, not a guess
/// (`WRITABLE-SURFACE.md` §"What the writers take from this", item 1).
#[must_use]
pub fn descriptor_for(inventory: &[SoftwareTarget], home: &str, platform: Platform) -> Descriptor {
    let mut descriptor = Descriptor::lookup(inventory, SLUG, home, platform);
    retarget_to_state_file(&mut descriptor, home);
    descriptor
}

/// Points a writable descriptor at the state file and pins strict JSON.
///
/// Both halves are guarded on [`Descriptor::writable`]: a descriptor that has
/// already refused must not be handed a path, because an empty `path` *is* the
/// refusal's evidence and filling it in would turn "no researched path" into a
/// write.
fn retarget_to_state_file(descriptor: &mut Descriptor, home: &str) {
    if !descriptor.writable() {
        return;
    }
    if let Some(expanded) = crate::writers::descriptor::expand_path(USER_SCOPE_MCP_FILE, home)
        && !expanded.trim().is_empty()
        && expanded != descriptor.path
    {
        descriptor.path = expanded;
    }
    // Pinned rather than read from the entry: the entry says `json` today, and
    // "the inventory happens to say the right thing" is not a guarantee a
    // syntax error may depend on. `Json` is also what makes the merge refuse
    // comments instead of preserving them.
    descriptor.format = ConfigFormat::Json;
}

/// Installs the `omega` entry for Claude Code.
///
/// # Errors
///
/// `Err` only for a failure of the writer itself — a directory that cannot be
/// created, a file that cannot be replaced. Every *refusal* (a client the
/// inventory does not carry, a state file that is not strict JSON, an untrusted
/// project folder) comes back as an `Ok` [`WriteOutcome`] with
/// [`WriteStatus::Refused`] and the reason, because a report has to be able to
/// list it.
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

/// Installs the `omega` entry for an already-resolved Claude Code descriptor.
///
/// # Errors
///
/// As [`install`].
pub fn install_descriptor(
    descriptor: &Descriptor,
    settings_path: Option<&str>,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    if let Some(refusal) = strict_json_refusal(descriptor, logger) {
        return Ok(refusal);
    }
    write_with_backup(descriptor, &slice_desired(settings_path), logger)
}

/// The strict-JSON gate, and the refusal it produces.
///
/// [`crate::writers::merge`] already refuses a file that does not parse, so this
/// is not the only thing standing between a broken file and a write. It stands in
/// front for two reasons: the refusal it produces names the quarantine
/// destination the client itself uses, which is the half of the information an
/// operator acts on; and it makes the strict rule a property of *this* module
/// rather than of whatever `format` string the entry happens to carry.
///
/// `None` means the file is absent, empty, or parses as strict JSON.
fn strict_json_refusal(descriptor: &Descriptor, logger: &Logger) -> Option<WriteOutcome> {
    let path = descriptor.path.trim();
    if path.is_empty() {
        return None;
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(_) => return None,
    };
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        // Not UTF-8 is `write`'s problem to refuse; this gate only judges JSON.
        Err(_) => return None,
    };
    if text.trim().is_empty() || serde_json::from_str::<serde_json::Value>(text).is_ok() {
        return None;
    }

    logger.warn(
        "claude state file refused: it is not strict JSON",
        &[
            omega_logging::Attr::string("client", descriptor.name.clone()),
            omega_logging::Attr::string("path", path.to_string()),
        ],
    );
    Some(WriteOutcome {
        slug: descriptor.slug.clone(),
        client: descriptor.name.clone(),
        path: path.to_string(),
        status: WriteStatus::Refused,
        refused: Some(refusal(
            RefusalCode::UnsupportedFormat,
            format!(
                "{path} is not strict JSON: Claude Code reads it with no comment and no \
                 trailing-comma tolerance, so a `//` or a trailing comma is a syntax error. \
                 The file was left exactly as it was — nothing was moved, repaired or \
                 deleted. Claude Code itself copies an unparseable state file to \
                 {QUARANTINE_DIR}/{QUARANTINE_STEM}.<timestamp>, and those copies are \
                 never pruned."
            ),
        )),
        preserved: Vec::new(),
        managed: Vec::new(),
        removed: Vec::new(),
        skipped: Vec::new(),
        bytes: bytes.len(),
        preserved_bytes: bytes.len(),
    })
}

/// Where Claude Code copies an unparseable state file: `<home>/.claude/backups`.
#[must_use]
pub fn quarantine_dir(home: &str) -> String {
    crate::writers::descriptor::expand_path(QUARANTINE_DIR, home)
        .unwrap_or_else(|| QUARANTINE_DIR.to_string())
}

/// The file-name pattern of a quarantined copy, for a report to name.
#[must_use]
pub fn quarantine_pattern(home: &str) -> String {
    format!(
        "{}/{QUARANTINE_STEM}.<timestamp>",
        quarantine_dir(home).trim_end_matches(['/', '\\'])
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use omega_logging::Level;

    /// A logger that discards, so a test's output is the assertion.
    fn quiet() -> Logger {
        Logger::new(Level::Info, |_line: &str| {})
    }

    /// One entry, spelled the way the inventory spells Claude Code: the
    /// *settings* file, because that is what the inventory carries and the
    /// retarget is this module's job.
    fn entry() -> SoftwareTarget {
        SoftwareTarget {
            slug: SLUG.to_string(),
            name: "Claude Code".to_string(),
            enabled: true,
            config_path_linux: "~/.claude/settings.json".to_string(),
            config_path_darwin: "~/.claude/settings.json".to_string(),
            config_path_windows: "%USERPROFILE%\\.claude\\settings.json".to_string(),
            format: "json".to_string(),
            mcp_key: "mcpServers".to_string(),
            mcp_verdict: "FILE".to_string(),
            file_installable: true,
            transports: vec![
                "stdio".to_string(),
                "sse".to_string(),
                "streamable_http".to_string(),
            ],
            project_path: ".mcp.json".to_string(),
            only_if_installed: false,
            rotation: "bridge".to_string(),
            notes: String::new(),
        }
    }

    #[test]
    fn the_mcp_registration_is_retargeted_onto_the_state_file_not_the_settings_file() {
        let from_entry = Descriptor::resolve(&entry(), "/home/op", Platform::Linux);
        assert_eq!(from_entry.path, "/home/op/.claude/settings.json");

        let d = descriptor_for(&[entry()], "/home/op", Platform::Linux);
        assert_eq!(d.path, "/home/op/.claude.json");
        assert_eq!(
            d.raw_path, "~/.claude/settings.json",
            "the entry's own spelling is kept for the report"
        );
        assert_eq!(d.format, ConfigFormat::Json, "strict JSON is pinned");
        assert!(d.writable());
    }

    #[test]
    fn a_fresh_state_file_is_strict_json_and_carries_no_comment() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.claude.json");

        let outcome = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Created,
            "{}",
            outcome.summary()
        );
        assert_eq!(outcome.slice_status(), "created");

        let written = std::fs::read_to_string(&path).unwrap();
        // The whole point: no `//`, no trailing comma, and it parses.
        assert!(
            !written.contains("//"),
            "a comment in strict JSON: {written}"
        );
        let parsed: serde_json::Value =
            serde_json::from_str(&written).expect("must parse as strict JSON");
        assert_eq!(parsed["mcpServers"]["omega"]["args"][0], "bridge");
        assert_eq!(parsed["mcpServers"]["omega"]["args"][1], "mcp");
        assert!(
            parsed["mcpServers"]["omega"]["command"]
                .as_str()
                .is_some_and(|c| !c.is_empty())
        );
    }

    #[test]
    fn a_state_file_carrying_a_comment_is_refused_and_left_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.claude.json");
        let broken = "{\n  // my own note\n  \"mcpServers\": {}\n}\n";
        std::fs::write(&path, broken).unwrap();

        let outcome = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Refused,
            "{}",
            outcome.summary()
        );
        assert_eq!(outcome.slice_status(), "refused");
        let refusal = outcome.refused.expect("a refusal names why");
        assert!(refusal.reason.contains(&path), "{}", refusal.reason);
        assert!(
            refusal
                .reason
                .contains("~/.claude/backups/.claude.json.corrupted.<timestamp>"),
            "the refusal names where the client quarantines: {}",
            refusal.reason
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            broken,
            "the file was consumed"
        );
        assert!(
            !std::path::Path::new(&format!("{path}.bak")).exists(),
            "a refused write leaves no backup"
        );
    }

    #[test]
    fn a_trailing_comma_is_a_syntax_error_here_too() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.claude.json");
        let broken = "{\n  \"mcpServers\": {\"theirs\": {\"command\": \"keep\"},},\n}\n";
        std::fs::write(&path, broken).unwrap();

        let outcome = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Refused,
            "{}",
            outcome.summary()
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
    }

    #[test]
    fn the_operator_s_own_keys_survive_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.claude.json");
        let original = "{\n  \"numStartups\": 42,\n  \"projects\": {\n    \"/srv/app\": { \"allowedTools\": [\"Bash\"] }\n  },\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\" }\n  }\n}\n";
        std::fs::write(&path, original).unwrap();

        let outcome = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Updated,
            "{}",
            outcome.summary()
        );
        assert_eq!(outcome.slice_status(), "merged");

        let written = std::fs::read_to_string(&path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&written).unwrap();
        assert_eq!(parsed["numStartups"], 42);
        assert_eq!(parsed["projects"]["/srv/app"]["allowedTools"][0], "Bash");
        assert_eq!(parsed["mcpServers"]["theirs"]["command"], "keep-me");
        assert_eq!(parsed["mcpServers"]["omega"]["args"][0], "bridge");
        assert!(
            outcome.preserved.contains(&"numStartups".to_string()),
            "{:?}",
            outcome.preserved
        );
        assert!(outcome.preserved.contains(&"projects".to_string()));
    }

    #[test]
    fn a_second_install_reports_already_present() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.claude.json");

        let first = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(first.slice_status(), "created");
        let after_first = std::fs::read_to_string(&path).unwrap();

        let second = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            second.slice_status(),
            "already-present",
            "{}",
            second.summary()
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after_first);
        assert_eq!(
            after_first.matches("\"omega\"").count(),
            1,
            "the entry was duplicated: {after_first}"
        );
    }

    #[test]
    fn a_client_the_inventory_does_not_carry_refuses_rather_than_guessing() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();

        let d = Descriptor::lookup(&[entry()], "brand-new-editor", &home, Platform::Linux);
        assert!(
            d.path.is_empty(),
            "a refusal must not carry a path to guess at"
        );
        let outcome = install_descriptor(&d, None, &quiet()).unwrap();
        assert_eq!(outcome.slice_status(), "refused");
        assert_eq!(
            outcome.refused.as_ref().map(|r| r.code),
            Some(RefusalCode::NotInInventory)
        );
        assert!(outcome.refused.unwrap().reason.contains("brand-new-editor"));
        assert!(!std::path::Path::new(&format!("{home}/.claude.json")).exists());
        assert!(!std::path::Path::new(&format!("{home}/.claude")).exists());
    }

    #[test]
    fn a_write_leaves_a_backup_holding_the_bytes_from_before() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.claude.json");
        let original = "{\n  \"numStartups\": 7\n}\n";
        std::fs::write(&path, original).unwrap();

        install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            std::fs::read_to_string(format!("{path}.bak")).unwrap(),
            original
        );
    }

    #[test]
    fn the_settings_file_env_is_only_emitted_when_a_settings_path_exists() {
        let with = crate::writers::slice_server(Some("/srv/omega/settings.json"));
        assert_eq!(
            with.env.get("OMEGA_SETTINGS_FILE").map(String::as_str),
            Some("/srv/omega/settings.json")
        );
        assert!(crate::writers::slice_server(None).env.is_empty());
        assert!(crate::writers::slice_server(Some("   ")).env.is_empty());
    }

    #[test]
    fn the_quarantine_location_is_named_not_written() {
        assert_eq!(quarantine_dir("/home/op"), "/home/op/.claude/backups");
        assert_eq!(
            quarantine_pattern("/home/op"),
            "/home/op/.claude/backups/.claude.json.corrupted.<timestamp>"
        );

        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.claude.json");
        let broken = "{ nope\n";
        std::fs::write(&path, broken).unwrap();
        install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();

        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
        assert!(
            !std::path::Path::new(&format!("{home}/.claude/backups")).exists(),
            "the writer must not quarantine: that consumes the only copy"
        );
    }
}
