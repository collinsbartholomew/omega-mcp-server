//! Continue — the writer for the client whose MCP JSON channel is a **directory
//! of files**, and whose single-object file shape is unreachable in the loader
//! as vendored.
//!
//! # The channel is a directory, not the entry's own file
//!
//! The inventory entry for Continue is `~/.continue/config.yaml` with format
//! `yaml` and `mcp_key: mcpServers`. That combination cannot be written by the
//! shared renderer, and this module does not try:
//!
//! * Continue's `config.yaml` holds `mcpServers` as a YAML **sequence** whose
//!   elements carry their own `name` field
//!   (`PLUGIN-MCP-SURFACE.md` §108: stdio `{name, command, type:"stdio", args[],
//!   env, cwd}`; sse/http `{name, url, type:"sse"|"streamable-http", apiKey,
//!   requestOptions, connectionTimeout}`).
//! * The renderer's `mcpServers` row is `Container::Object` — a name-keyed **map**
//!   (`render.rs`'s `SHAPES`). Rendering a map into a file whose schema is a
//!   sequence produces a file the client refuses element by element.
//!
//! So the descriptor is retargeted onto the **JSON** channel, which is the one
//! `WRITABLE-SURFACE.md` §A names for this client:
//! `~/.continue/mcpServers/<name>.json`, "one file per server, or
//! `{mcpServers:{…}}`", cited there to `loadJsonMcpConfigs.ts:25-120`.
//!
//! # The shape that actually registers, from the vendored source
//!
//! `core/context/mcp/json/loadJsonMcpConfigs.ts` (reference `5522c6f`, vendored
//! at `repos-src/continue`) tries three schemas in order, and the first two are
//! the only ones that can succeed:
//!
//! 1. `claudeCodeLikeConfigFileSchema` — `packages/config-yaml/src/schemas/mcp/json.ts:40-47`
//!    declares `{ mcpServers?: record, projects?: record }`. **Both fields are
//!    optional**, and a zod object strips unknown keys rather than rejecting
//!    them, so *any* JSON object parses successfully under this schema.
//! 2. `claudeDesktopLikeConfigFileSchema` — `{ mcpServers: record }`, only
//!    reached when (1) fails, which for an object is never.
//! 3. `mcpServersJsonSchema` — the **bare single-server object**, with the name
//!    taken from the file's basename (`loadJsonMcpConfigs.ts:145`:
//!    `getUriPathBasename(uri).replace(".json", "")`).
//!
//! The consequence, read off the loader rather than guessed:
//!
//! * A file **with** a top-level `mcpServers` map registers its servers. The
//!   `Object.values(claudeCodeFileParsed.data.projects)` on the next line then
//!   throws on `undefined`, is caught by the enclosing `try`, and records one
//!   non-fatal error — but the `validJsonConfigs.push(...)` above it already
//!   ran, so the servers survive.
//! * A file **without** one — the bare `{command, args}` object — parses under
//!   (1), contributes nothing, throws on the same line, and registers **zero
//!   servers**. Arm 3 is unreachable for it.
//!
//! So this module writes the `{mcpServers:{…}}` form and **refuses** a request
//! for the bare form, naming that evidence. `WRITABLE-SURFACE.md` §A's rule for
//! the clients whose surface is not established is the one being applied here:
//! *"Writing into a shape you have not read is how a tool breaks a client."* A
//! bare file would be a write that reports success and registers nothing.
//!
//! "One file per server" is therefore satisfied by the **file name**: the tool
//! writes `<dir>/omega.json`, and the server's name comes from the map key
//! inside it, which is `omega`. `loadJsonMcpConfigs.ts` walks every `*.json` in
//! the directory and de-duplicates by name first-wins
//! (`deduplicateArray(validJsonConfigs, (a, b) => a.name === b.name)`), so one
//! file per server name is what keeps two writes of the same name from
//! competing.
//!
//! # The format is JSONC, not strict JSON
//!
//! `loadJsonMcpConfigs.ts:97` parses with `JSONC.parse` — `comment-json`, not
//! `JSON.parse`. Comments in an operator's file are tolerated here and must
//! survive a merge, so the descriptor's format is pinned to
//! [`ConfigFormat::Jsonc`]. That is the opposite of Claude Code, Cursor and
//! Windsurf in the same slice, and it is why the pin is per client rather than
//! global.

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{ConfigFormat, Descriptor, Platform, RefusalCode, Scope};
use crate::writers::{WriteOutcome, WriteStatus, refusal, slice_desired, write_with_backup};

/// The inventory slug this module writes.
pub const SLUG: &str = "continue";

/// The directory name Continue's JSON MCP channel lives in, under `~/.continue`
/// and under a workspace's `.continue`.
pub const DIR_NAME: &str = "mcpServers";

/// The file the tool writes when the caller does not name one.
///
/// `loadJsonMcpConfigs.ts` walks every `*.json` in the directory, so the name is
/// the operator's choice; `mcp.json` is the vendor's own convention for a
/// multi-server file and reads as "the MCP file" beside its siblings.
pub const DEFAULT_FILE_NAME: &str = "mcp.json";

/// The two file shapes Continue's JSON channel is documented to take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// `<dir>/<name>.json` holding `{mcpServers: {<name>: {…}}}` — the form that
    /// registers. One file per server, named after the server.
    McpServersFile,
    /// `<dir>/<name>.json` holding the bare server object, with the name read
    /// from the file's basename. **Unreachable in the vendored loader** — see the
    /// module docs — so [`install_bare`] refuses it with the citation.
    BareSingleServerFile,
}

impl Channel {
    /// Every shape, in the order `WRITABLE-SURFACE.md` §A lists them.
    pub const ALL: [Channel; 2] = [Channel::McpServersFile, Channel::BareSingleServerFile];

    /// The shape's own spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Channel::McpServersFile => "mcpServers-file",
            Channel::BareSingleServerFile => "bare-single-server-file",
        }
    }

    /// Whether this shape registers a server in the vendored loader.
    #[must_use]
    pub fn registers(self) -> bool {
        matches!(self, Channel::McpServersFile)
    }
}

/// Where Continue's MCP JSON files live.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// The directory: `~/.continue/mcpServers` (or `<root>/.continue/mcpServers`).
    pub dir: String,
    /// The file the tool writes inside it.
    pub path: String,
}

/// The global target: `<home>/.continue/mcpServers/<file_name>`.
#[must_use]
pub fn target_for(home: &str, file_name: &str) -> Target {
    let home = home.trim_end_matches(['/', '\\']);
    let dir = format!("{home}/.continue/{DIR_NAME}");
    let file_name = if file_name.trim().is_empty() {
        DEFAULT_FILE_NAME
    } else {
        file_name.trim()
    };
    Target {
        dir: dir.clone(),
        path: format!("{dir}/{file_name}"),
    }
}

/// This client's descriptor, resolved from its inventory entry and retargeted
/// onto the JSON channel.
#[must_use]
pub fn descriptor_for(inventory: &[SoftwareTarget], home: &str, platform: Platform) -> Descriptor {
    descriptor_named(inventory, home, platform, DEFAULT_FILE_NAME)
}

/// This client's descriptor for a caller-chosen per-server file name.
#[must_use]
pub fn descriptor_named(
    inventory: &[SoftwareTarget],
    home: &str,
    platform: Platform,
    file_name: &str,
) -> Descriptor {
    let mut descriptor = Descriptor::lookup(inventory, SLUG, home, platform);
    if !descriptor.writable() {
        // A refusal carries no path, and a channel must not supply one.
        return descriptor;
    }
    let target = target_for(home, file_name);
    descriptor.path = target.path;
    // `config.yaml`'s format cannot express this channel, and the JSON files are
    // parsed with `comment-json`, so comments survive and must be preserved.
    descriptor.format = ConfigFormat::Jsonc;
    descriptor
}

/// Installs the `omega` entry into Continue's global JSON channel.
///
/// # Errors
///
/// `Err` only for a failure of the writer itself. Every refusal comes back as an
/// `Ok` [`WriteOutcome`] with [`WriteStatus::Refused`] and the reason.
pub fn install(
    inventory: &[SoftwareTarget],
    home: &str,
    platform: Platform,
    settings_path: Option<&str>,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    install_named(
        inventory,
        home,
        platform,
        DEFAULT_FILE_NAME,
        settings_path,
        logger,
    )
}

/// Installs the `omega` entry into a named per-server file.
///
/// # Errors
///
/// As [`install`].
pub fn install_named(
    inventory: &[SoftwareTarget],
    home: &str,
    platform: Platform,
    file_name: &str,
    settings_path: Option<&str>,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    install_descriptor(
        &descriptor_named(inventory, home, platform, file_name),
        settings_path,
        logger,
    )
}

/// Installs the `omega` entry for an already-resolved Continue descriptor.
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

/// Installs the `omega` entry into a **workspace's** JSON channel, gated on
/// folder trust like every other project-scoped write.
///
/// # Errors
///
/// As [`install`].
pub fn install_project(
    descriptor: &Descriptor,
    root: &str,
    trusted: bool,
    file_name: &str,
    settings_path: Option<&str>,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    let mut project = descriptor.clone();
    let file_name = if file_name.trim().is_empty() {
        DEFAULT_FILE_NAME
    } else {
        file_name.trim()
    };
    // The entry's own `project_path` is the *directory* `.continue/mcpServers`;
    // the file inside it is what gets written, so the trust gate is applied to a
    // real file rather than to a directory.
    project.project_path = format!(".continue/{DIR_NAME}/{file_name}");
    crate::writers::write(
        &project,
        &slice_desired(settings_path),
        &Scope::Project {
            root: root.to_string(),
            trusted,
        },
        logger,
    )
}

/// A request for the bare single-server-object shape, which the vendored loader
/// cannot register.
///
/// The refusal carries the citation rather than a bare failure, because the
/// alternative is a write that reports success and registers nothing.
///
/// # Errors
///
/// `Err` only for a failure of the writer itself.
pub fn install_bare(
    inventory: &[SoftwareTarget],
    home: &str,
    platform: Platform,
    _settings_path: Option<&str>,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    let descriptor = descriptor_for(inventory, home, platform);
    let path = if descriptor.path.is_empty() {
        target_for(home, DEFAULT_FILE_NAME).path
    } else {
        descriptor.path.clone()
    };
    logger.warn(
        "continue bare single-server file refused: the loader cannot register it",
        &[
            omega_logging::Attr::string("path", path.clone()),
            omega_logging::Attr::string("shape", Channel::BareSingleServerFile.as_str()),
        ],
    );
    Ok(WriteOutcome {
        slug: descriptor.slug.clone(),
        client: descriptor.name.clone(),
        path,
        status: WriteStatus::Refused,
        refused: Some(refusal(
            RefusalCode::NotFileInstallable,
            "the bare single-server object is not written: Continue's loader tries \
             claudeCodeLikeConfigFileSchema first, and that schema declares both \
             mcpServers and projects OPTIONAL (packages/config-yaml/src/schemas/mcp/json.ts:40-47), \
             so any JSON object parses under it. The next line then evaluates \
             Object.values(data.projects) on undefined, throws, and is caught \
             (core/context/mcp/json/loadJsonMcpConfigs.ts:97-161) — a file with no \
             top-level mcpServers map registers ZERO servers. The single-object arm \
             at loadJsonMcpConfigs.ts:145 is unreachable for it. Write the \
             {mcpServers:{…}} form instead; that one registers."
                .to_string(),
        )),
        preserved: Vec::new(),
        managed: Vec::new(),
        removed: Vec::new(),
        skipped: Vec::new(),
        bytes: 0,
        preserved_bytes: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use omega_logging::Level;

    fn quiet() -> Logger {
        Logger::new(Level::Info, |_line: &str| {})
    }

    fn entry() -> SoftwareTarget {
        SoftwareTarget {
            slug: SLUG.to_string(),
            name: "Continue".to_string(),
            enabled: true,
            config_path_linux: "~/.continue/config.yaml".to_string(),
            config_path_darwin: "~/.continue/config.yaml".to_string(),
            config_path_windows: "%USERPROFILE%\\.continue\\config.yaml".to_string(),
            format: "yaml".to_string(),
            mcp_key: "mcpServers".to_string(),
            mcp_verdict: "FILE".to_string(),
            file_installable: true,
            transports: vec![
                "stdio".to_string(),
                "sse".to_string(),
                "streamable_http".to_string(),
            ],
            project_path: ".continue/mcpServers".to_string(),
            only_if_installed: false,
            rotation: "bridge".to_string(),
            notes: String::new(),
        }
    }

    #[test]
    fn the_descriptor_is_retargeted_onto_the_json_channel_not_the_yaml_config() {
        let from_entry = Descriptor::resolve(&entry(), "/home/op", Platform::Linux);
        assert_eq!(from_entry.path, "/home/op/.continue/config.yaml");
        assert_eq!(from_entry.format, ConfigFormat::Yaml);

        let d = descriptor_for(&[entry()], "/home/op", Platform::Linux);
        assert_eq!(d.path, "/home/op/.continue/mcpServers/mcp.json");
        assert_eq!(
            d.format,
            ConfigFormat::Jsonc,
            "the loader parses with comment-json, so comments must survive"
        );
        assert!(d.writable());
    }

    #[test]
    fn a_fresh_config_is_created_under_the_mcp_servers_key() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let target = target_for(&home, DEFAULT_FILE_NAME);

        let outcome = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Created,
            "{}",
            outcome.summary()
        );
        assert_eq!(outcome.slice_status(), "created");
        assert!(
            std::path::Path::new(&target.dir).is_dir(),
            "the directory was made"
        );

        let written = std::fs::read_to_string(&target.path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&written).unwrap();
        // The one shape the vendored loader registers.
        assert!(parsed.get("mcpServers").is_some(), "{written}");
        assert_eq!(parsed["mcpServers"]["omega"]["args"][0], "bridge");
        assert_eq!(parsed["mcpServers"]["omega"]["args"][1], "mcp");
    }

    #[test]
    fn one_file_per_server_is_named_after_the_server() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let target = target_for(&home, "omega.json");

        let outcome = install_named(
            &[entry()],
            &home,
            Platform::Linux,
            "omega.json",
            None,
            &quiet(),
        )
        .unwrap();
        assert_eq!(outcome.slice_status(), "created");
        assert_eq!(
            target.path,
            format!("{home}/.continue/mcpServers/omega.json")
        );

        let written = std::fs::read_to_string(&target.path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&written).unwrap();
        // The name comes from the map key, which is what the loader reads.
        assert!(parsed["mcpServers"].get("omega").is_some(), "{written}");
        assert_eq!(
            parsed["mcpServers"]
                .as_object()
                .map_or(0, serde_json::Map::len),
            1
        );
    }

    #[test]
    fn the_bare_single_server_shape_is_refused_with_its_citation() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();

        let outcome = install_bare(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Refused,
            "{}",
            outcome.summary()
        );
        let refusal = outcome.refused.expect("a refusal names why");
        assert_eq!(refusal.code, RefusalCode::NotFileInstallable);
        assert!(
            refusal.reason.contains("claudeCodeLikeConfigFileSchema"),
            "{}",
            refusal.reason
        );
        assert!(
            refusal.reason.contains("loadJsonMcpConfigs.ts"),
            "{}",
            refusal.reason
        );
        // And nothing was written: a write that registers nothing is the defect.
        assert!(!std::path::Path::new(&format!("{home}/.continue")).exists());
        assert!(!Channel::BareSingleServerFile.registers());
        assert!(Channel::McpServersFile.registers());
    }

    #[test]
    fn the_operator_s_own_keys_survive_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.continue/mcpServers/{DEFAULT_FILE_NAME}");
        let original = "{\n  // the operator's own note\n  \"models\": [\n    { \"title\": \"mine\", \"provider\": \"openai\" }\n  ],\n  \"tabAutocompleteModel\": { \"title\": \"ac\" },\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\" }\n  }\n}\n";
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
        // The comment survives, because the loader parses with comment-json.
        assert!(written.contains("// the operator's own note"), "{written}");
        let parsed: serde_json::Value =
            serde_json::from_str(written.replace("// the operator's own note", "").as_str())
                .unwrap();
        assert_eq!(parsed["models"][0]["title"], "mine");
        assert_eq!(parsed["tabAutocompleteModel"]["title"], "ac");
        assert_eq!(parsed["mcpServers"]["theirs"]["command"], "keep-me");
        assert_eq!(parsed["mcpServers"]["omega"]["args"][0], "bridge");
        assert!(outcome.preserved.contains(&"models".to_string()));
        assert!(
            outcome
                .preserved
                .contains(&"tabAutocompleteModel".to_string())
        );
    }

    #[test]
    fn a_file_that_does_not_parse_is_refused_naming_the_path_and_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.continue/mcpServers/{DEFAULT_FILE_NAME}");
        let broken = "{\n  \"mcpServers\": {\n}\n";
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
        let path = format!("{home}/.continue/mcpServers/{DEFAULT_FILE_NAME}");

        let first = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(first.slice_status(), "created");
        let after_first = std::fs::read_to_string(&path).unwrap();

        let second = install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(second.slice_status(), "already-present");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after_first);
        assert_eq!(after_first.matches("\"omega\"").count(), 1);
    }

    #[test]
    fn the_workspace_channel_is_gated_on_folder_trust() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let d = descriptor_for(&[entry()], &home, Platform::Linux);

        let untrusted = install_project(
            &d,
            &root.to_string_lossy(),
            false,
            DEFAULT_FILE_NAME,
            None,
            &quiet(),
        )
        .unwrap();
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
        assert!(!root.join(".continue/mcpServers/mcp.json").exists());

        let trusted = install_project(
            &d,
            &root.to_string_lossy(),
            true,
            DEFAULT_FILE_NAME,
            None,
            &quiet(),
        )
        .unwrap();
        assert_eq!(
            trusted.status,
            WriteStatus::Created,
            "{}",
            trusted.summary()
        );
        assert!(root.join(".continue/mcpServers/mcp.json").exists());
        assert!(!std::path::Path::new(&format!("{home}/.continue")).exists());
    }

    #[test]
    fn a_client_the_inventory_does_not_carry_refuses_rather_than_guessing() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let d = Descriptor::lookup(&[], SLUG, &home, Platform::Linux);
        assert!(d.path.is_empty());
        let outcome = install_descriptor(&d, None, &quiet()).unwrap();
        assert_eq!(outcome.slice_status(), "refused");
        assert_eq!(
            outcome.refused.map(|r| r.code),
            Some(RefusalCode::NotInInventory)
        );
        assert!(!std::path::Path::new(&format!("{home}/.continue")).exists());
    }

    #[test]
    fn a_write_leaves_a_backup_beside_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.continue/mcpServers/{DEFAULT_FILE_NAME}");
        let original = "{\n  \"models\": []\n}\n";
        std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, original).unwrap();

        install(&[entry()], &home, Platform::Linux, None, &quiet()).unwrap();
        assert_eq!(
            std::fs::read_to_string(format!("{path}.bak")).unwrap(),
            original
        );
    }

    #[test]
    fn the_target_helper_defaults_the_file_name_and_honours_a_trailing_slash() {
        assert_eq!(
            target_for("/home/op/", "").path,
            "/home/op/.continue/mcpServers/mcp.json"
        );
        assert_eq!(
            target_for("/home/op", "  omega.json  ").path,
            "/home/op/.continue/mcpServers/omega.json"
        );
        assert_eq!(Channel::ALL.len(), 2);
    }
}
