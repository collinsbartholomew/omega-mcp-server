//! Cline — the writer for the client whose MCP file is created by hard link,
//! discriminated by a `type` literal, and rewritten wholesale every 500 ms.
//!
//! # The four facts that make this client unique
//!
//! 1. **The `type` literal is spelled `streamableHttp`, not `http`**, and the
//!    union's *order* decides what an entry with no `type` means. From
//!    `apps/vscode/src/services/mcp/schemas.ts`: the flat arms are tried in the
//!    order stdio → sse → streamableHttp, and the source says it outright —
//!    *"The fact that this is listed first before streamableHttp means that when
//!    type is not specified, it will default to sse. Since there may be users
//!    with older MCP servers configured without a type specified, rearranging
//!    this to make streamableHttp first will be a breaking change."*
//!
//!    So a remote entry written without a `type` is read as an **SSE** server.
//!    The shared `mcpServers` renderer emits no `type` at all
//!    (`render.rs`'s `SHAPES` row for `mcpServers` has `requires_type: false`),
//!    which is correct for 20 of the 21 clients in that cluster and wrong here.
//!    This module therefore always emits an explicit `type`, spelled by
//!    [`wire_type`]. That is the one field the shared shape omits and Cline
//!    cannot do without.
//!
//! 2. **`timeout` is in SECONDS, default 60, min 1, max 3600**
//!    (`sdk/packages/shared/src/mcp.ts:10-12`). The source names the failure the
//!    bound exists for: *"Values above MAX are almost always a
//!    milliseconds/seconds mix-up (e.g. `timeout: 60000` meaning 60s), so they
//!    clamp instead of silently becoming hours."* [`clamp_timeout`] applies the
//!    same bound rather than writing a number the client would silently clamp.
//!    Note the asymmetry the source records: *reads* are tolerant
//!    (`ReadTimeoutSchema` preprocesses so "a malformed optional timeout must not
//!    reject every MCP server"), *writes* use the strict schema — so a writer
//!    that emits a bad timeout writes a file the client refuses to read back.
//!
//! 3. **The client creates the file with `fs.link`, tolerating `EEXIST`**
//!    (`apps/vscode/src/core/storage/disk.ts:144-147`: *"EEXIST means another
//!    process won the create race"*). A writer must therefore treat "the file
//!    appeared between the read and the write" as normal, not as a conflict.
//!    [`crate::writers::write_with_backup`] reads and writes in that order and
//!    its atomic rename is what wins such a race.
//!
//! 4. **StateManager persists on a 500 ms debounce and rewrites the whole
//!    store** (`WRITABLE-SURFACE.md` §C1: "a whole-store rewrite, up to 500 ms
//!    lost on a hard kill"). A tool write here can be clobbered by the client's
//!    next persist. That is not this module's defect to fix — it is the
//!    documented hazard — but it is the reason the `<path>.bak` sibling matters
//!    more for Cline than for any other client in the slice: the backup is the
//!    only copy of the operator's file that survives a clobber.
//!
//! The path is overridable with `CLINE_MCP_SETTINGS_PATH`
//! (`apps/vscode/src/hosts/vscode/mcp-settings-legacy-migration.ts:255`), which
//! is why [`descriptor_with`] takes an environment lookup instead of reading the
//! process's own.

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;
use serde_json::Value;

use crate::writers::descriptor::{ConfigFormat, Descriptor, Platform, Transport};
use crate::writers::{Desired, WriteOutcome, slice_desired, write_with_backup};

/// The inventory slug this module writes.
pub const SLUG: &str = "cline";

/// The environment variable the client reads its settings path from.
pub const PATH_ENV_VAR: &str = "CLINE_MCP_SETTINGS_PATH";

/// The per-server timeout's default, in seconds
/// (`DEFAULT_MCP_TIMEOUT_SECONDS`).
pub const TIMEOUT_DEFAULT_SECONDS: u64 = 60;

/// The per-server timeout's lower bound, in seconds
/// (`MIN_MCP_TIMEOUT_SECONDS`).
pub const TIMEOUT_MIN_SECONDS: u64 = 1;

/// The per-server timeout's upper bound, in seconds
/// (`MAX_MCP_TIMEOUT_SECONDS`).
pub const TIMEOUT_MAX_SECONDS: u64 = 3600;

/// Cline's spelling of a transport, which is not the shared cluster's.
///
/// `stdio` and `sse` agree with the wire spelling; streamable HTTP does not —
/// Cline's literal is `streamableHttp` where the shared cluster says `http`.
#[must_use]
pub fn wire_type(transport: Transport) -> &'static str {
    match transport {
        Transport::Stdio => "stdio",
        Transport::Sse => "sse",
        Transport::StreamableHttp => "streamableHttp",
    }
}

/// Clamps a timeout into the seconds range Cline accepts.
///
/// `None` stays `None`: the entry then carries no `timeout` key and the client's
/// own 60 s default applies, which is the same answer a clamped 60 would give
/// without writing a number the operator did not ask for.
#[must_use]
pub fn clamp_timeout(seconds: Option<u64>) -> Option<u64> {
    seconds.map(|value| value.clamp(TIMEOUT_MIN_SECONDS, TIMEOUT_MAX_SECONDS))
}

/// The environment lookup [`descriptor_for`] uses: the running process's own.
#[must_use]
pub fn process_env(key: &str) -> String {
    std::env::var(key).unwrap_or_default()
}

/// This client's descriptor, reading the process environment for
/// [`PATH_ENV_VAR`].
#[must_use]
pub fn descriptor_for(inventory: &[SoftwareTarget], home: &str, platform: Platform) -> Descriptor {
    descriptor_with(inventory, home, platform, &process_env)
}

/// This client's descriptor, with the environment supplied.
///
/// The seam exists so a test is hermetic: `CLINE_MCP_SETTINGS_PATH` is read from
/// a closure here rather than from `std::env`, so no test can be affected by
/// whatever the machine running it happens to export.
#[must_use]
pub fn descriptor_with(
    inventory: &[SoftwareTarget],
    home: &str,
    platform: Platform,
    lookup: &dyn Fn(&str) -> String,
) -> Descriptor {
    let mut descriptor = Descriptor::lookup(inventory, SLUG, home, platform);
    if !descriptor.writable() {
        // A refusal carries no path, and an override must not supply one.
        return descriptor;
    }
    // Cline's file is a VS Code settings file, and VS Code settings are JSON
    // with `//` comments: the merge reads it as JSONC so a comment the
    // operator wrote survives instead of refusing the whole file. The same
    // override Zed's writer makes, for the same documented reason.
    descriptor.format = ConfigFormat::Jsonc;
    // The lookup hands back an owned String; borrowing the trimmed view of a
    // temporary would outlive it. Bind the value first.
    let override_raw = lookup(PATH_ENV_VAR);
    let override_path = override_raw.trim();
    if override_path.is_empty() {
        return descriptor;
    }
    match crate::writers::descriptor::expand_path(override_path, home) {
        Some(expanded) if !expanded.trim().is_empty() => descriptor.path = expanded,
        // An override that expands to nothing leaves the entry's own path in
        // place rather than pointing at a file that does not exist.
        _ => {}
    }
    descriptor
}

/// The `Desired` this client gets, with Cline's own `type` and a clamped
/// timeout.
#[must_use]
pub fn desired(settings_path: Option<&str>, timeout_seconds: Option<u64>) -> Desired {
    let mut desired = slice_desired(settings_path);
    apply_cline_fields(&mut desired, timeout_seconds);
    desired
}

/// Puts Cline's two per-client fields onto every server in a `Desired`.
///
/// Separate from [`desired`] so a caller that has already chosen a transport —
/// or a test that wants to assert on a remote entry — goes through the same code
/// rather than a copy of it.
pub fn apply_cline_fields(desired: &mut Desired, timeout_seconds: Option<u64>) {
    for server in &mut desired.servers {
        server.extra.push((
            "type".to_string(),
            Value::String(wire_type(server.transport).to_string()),
        ));
        server.timeout_seconds = clamp_timeout(timeout_seconds);
    }
}

/// Installs the `omega` entry for Cline.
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
    timeout_seconds: Option<u64>,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    install_descriptor(
        &descriptor_for(inventory, home, platform),
        settings_path,
        timeout_seconds,
        logger,
    )
}

/// Installs the `omega` entry for an already-resolved Cline descriptor.
///
/// # Errors
///
/// As [`install`].
pub fn install_descriptor(
    descriptor: &Descriptor,
    settings_path: Option<&str>,
    timeout_seconds: Option<u64>,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    write_with_backup(descriptor, &desired(settings_path, timeout_seconds), logger)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::WriteStatus;
    use omega_logging::Level;

    fn quiet() -> Logger {
        Logger::new(Level::Info, |_line: &str| {})
    }

    /// No environment variable is set, which is the normal case.
    fn no_env(_key: &str) -> String {
        String::new()
    }

    fn entry() -> SoftwareTarget {
        SoftwareTarget {
            slug: SLUG.to_string(),
            name: "Cline".to_string(),
            enabled: true,
            config_path_linux: "~/.cline/cline_mcp_settings.json".to_string(),
            config_path_darwin: "~/.cline/cline_mcp_settings.json".to_string(),
            config_path_windows: "%USERPROFILE%\\.cline\\cline_mcp_settings.json".to_string(),
            format: "json".to_string(),
            mcp_key: "mcpServers".to_string(),
            mcp_verdict: "FILE".to_string(),
            file_installable: true,
            transports: vec![
                "stdio".to_string(),
                "sse".to_string(),
                "streamable_http".to_string(),
            ],
            project_path: String::new(),
            only_if_installed: false,
            rotation: "bridge".to_string(),
            notes: String::new(),
        }
    }

    #[test]
    fn a_fresh_config_is_created_under_the_inventory_path() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.cline/cline_mcp_settings.json");

        let outcome = install(&[entry()], &home, Platform::Linux, None, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Created,
            "{}",
            outcome.summary()
        );
        assert_eq!(outcome.slice_status(), "created");

        let written = std::fs::read_to_string(&path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&written).unwrap();
        assert_eq!(parsed["mcpServers"]["omega"]["args"][0], "bridge");
        // The field the shared shape omits and Cline cannot do without.
        assert_eq!(
            parsed["mcpServers"]["omega"]["type"], "stdio",
            "an entry with no type is read as sse by Cline's union order: {written}"
        );
    }

    #[test]
    fn the_type_literal_is_clines_own_and_not_the_wire_spelling() {
        assert_eq!(wire_type(Transport::StreamableHttp), "streamableHttp");
        assert_ne!(
            wire_type(Transport::StreamableHttp),
            Transport::StreamableHttp.wire(),
            "the shared cluster says http; cline says streamableHttp"
        );
        assert_eq!(wire_type(Transport::Stdio), "stdio");
        assert_eq!(wire_type(Transport::Sse), "sse");
    }

    #[test]
    fn a_remote_entry_is_typed_streamable_http_so_it_is_not_read_as_sse() {
        let d = descriptor_with(&[entry()], "/home/op", Platform::Linux, &no_env);
        let mut want = slice_desired(None);
        want.servers[0].transport = Transport::StreamableHttp;
        want.servers[0].url = Some("http://127.0.0.1:8091/mcp".to_string());
        apply_cline_fields(&mut want, None);

        // Rendered through the renderer the writer uses, so the assertion is on
        // the bytes a write would produce.
        let rendered = crate::writers::render::render(&d, &want);
        assert!(rendered.skipped.is_empty(), "{:?}", rendered.skipped);
        let text = rendered
            .patches
            .iter()
            .map(|patch| patch.fresh.clone())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            text.contains("\"streamableHttp\""),
            "the type must be cline's literal: {text}"
        );
        assert!(
            !text.contains("\"http\""),
            "the shared wire spelling leaked into cline: {text}"
        );
    }

    #[test]
    fn the_timeout_is_clamped_into_the_seconds_range() {
        assert_eq!(clamp_timeout(None), None);
        assert_eq!(clamp_timeout(Some(0)), Some(TIMEOUT_MIN_SECONDS));
        assert_eq!(clamp_timeout(Some(60_000)), Some(TIMEOUT_MAX_SECONDS));
        assert_eq!(clamp_timeout(Some(120)), Some(120));
        // And the entry carries the clamped number, not the caller's.
        let want = desired(None, Some(60_000));
        assert_eq!(want.servers[0].timeout_seconds, Some(TIMEOUT_MAX_SECONDS));
        let none = desired(None, None);
        assert_eq!(
            none.servers[0].timeout_seconds, None,
            "no timeout means the client's own 60 s default"
        );
    }

    #[test]
    fn the_operator_s_own_keys_survive_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.cline/cline_mcp_settings.json");
        let original = "{\n  \"globalSettings\": { \"autoApproval\": false },\n  \"taskHistory\": [],\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\", \"type\": \"stdio\" }\n  }\n}\n";
        std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, original).unwrap();

        let outcome = install(&[entry()], &home, Platform::Linux, None, None, &quiet()).unwrap();
        assert_eq!(
            outcome.status,
            WriteStatus::Updated,
            "{}",
            outcome.summary()
        );

        let written = std::fs::read_to_string(&path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&written).unwrap();
        assert_eq!(parsed["globalSettings"]["autoApproval"], false);
        assert_eq!(parsed["taskHistory"], serde_json::json!([]));
        assert_eq!(parsed["mcpServers"]["theirs"]["command"], "keep-me");
        assert!(outcome.preserved.contains(&"globalSettings".to_string()));
        assert!(outcome.preserved.contains(&"taskHistory".to_string()));
    }

    #[test]
    fn a_file_that_does_not_parse_is_refused_naming_the_path_and_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.cline/cline_mcp_settings.json");
        let broken = "{\n  \"mcpServers\": {\n}\n";
        std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, broken).unwrap();

        let outcome = install(&[entry()], &home, Platform::Linux, None, None, &quiet()).unwrap();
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
        let path = format!("{home}/.cline/cline_mcp_settings.json");

        let first = install(&[entry()], &home, Platform::Linux, None, None, &quiet()).unwrap();
        assert_eq!(first.slice_status(), "created");
        let after_first = std::fs::read_to_string(&path).unwrap();

        let second = install(&[entry()], &home, Platform::Linux, None, None, &quiet()).unwrap();
        assert_eq!(second.slice_status(), "already-present");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after_first);
        assert_eq!(after_first.matches("\"omega\"").count(), 1);
    }

    #[test]
    fn the_path_override_is_read_from_the_supplied_environment() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let override_path = format!("{home}/somewhere/else.json");
        let lookup = |key: &str| {
            if key == PATH_ENV_VAR {
                override_path.clone()
            } else {
                String::new()
            }
        };

        let d = descriptor_with(&[entry()], &home, Platform::Linux, &lookup);
        assert_eq!(d.path, override_path);

        let outcome = install_descriptor(&d, None, None, &quiet()).unwrap();
        assert_eq!(outcome.slice_status(), "created");
        assert!(std::path::Path::new(&override_path).exists());
        assert!(
            !std::path::Path::new(&format!("{home}/.cline/cline_mcp_settings.json")).exists(),
            "the override must not also write the default path"
        );
    }

    #[test]
    fn a_refusing_descriptor_is_not_given_a_path_by_the_override() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let override_path = format!("{home}/sneaky.json");
        let lookup = |key: &str| {
            if key == PATH_ENV_VAR {
                override_path.clone()
            } else {
                String::new()
            }
        };
        // The inventory does not carry the slug, so the descriptor refuses.
        let d = descriptor_with(&[], &home, Platform::Linux, &lookup);
        assert!(d.path.is_empty());
        assert_eq!(
            d.refusal.as_ref().map(|r| r.code),
            Some(crate::writers::RefusalCode::NotInInventory)
        );
        let outcome = install_descriptor(&d, None, None, &quiet()).unwrap();
        assert_eq!(outcome.slice_status(), "refused");
        assert!(!std::path::Path::new(&override_path).exists());
    }

    #[test]
    fn a_write_leaves_a_backup_beside_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_string_lossy().to_string();
        let path = format!("{home}/.cline/cline_mcp_settings.json");
        let original = "{\n  \"taskHistory\": [1, 2, 3]\n}\n";
        std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, original).unwrap();

        install(&[entry()], &home, Platform::Linux, None, None, &quiet()).unwrap();
        assert_eq!(
            std::fs::read_to_string(format!("{path}.bak")).unwrap(),
            original,
            "StateManager's 500 ms debounce can clobber the write; the backup is the \
             only copy that survives"
        );
    }
}
