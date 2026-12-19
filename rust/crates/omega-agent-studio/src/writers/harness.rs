//! The per-client harness: the write every module in this directory shares, so
//! a client stays a data row plus at most one guard.
//!
//! # Why this exists next to [`crate::writers::write_client`]
//!
//! The generic pipeline in [`crate::writers`] is deliberate about *not*
//! dropping a `<path>.bak` beside the client's config (see its module docs).
//! The contract for the clients this directory serves requires the opposite:
//! a `<path>.bak` beside every write, exactly the insurance
//! [`crate::clients::backup_and_write`] already implements for the eight
//! legacy writers. The harness therefore re-runs the same pipeline —
//! [`Descriptor::can_write`] → read → [`crate::writers::render::render`] →
//! [`crate::writers::merge::merge`] → write — with `backup_and_write` in place
//! of the bare atomic write, and adds the two seams the per-client modules
//! need:
//!
//! * [`write_patches`] — a module that renders its own entries (Kilo's
//!   command array, Goose's `extensions` sequence, Amp's nested
//!   `amp.mcpServers`, a strict-schema YAML arm) hands its own
//!   [`SectionPatch`] list straight to the shared merge;
//! * [`refused`] — a public refusal constructor, so a status-only module
//!   (a surface the research never established) reports through the same
//!   [`WriteOutcome`] a writer returns.
//!
//! The duplication with `crate::writers::write` is deliberate and bounded:
//! same steps, same order, one extra step. If the generic pipeline ever grows
//! a backup seam, this file collapses into a call to it.
//!
//! # What a write does
//!
//! Identical to the generic pipeline, because the merge is the same merge:
//! absent file → **created**; parsing file → **merged**, every byte the tool
//! does not own preserved; unparseable file → **refused**, bytes untouched.
//! A second install of the same desired state produces
//! [`WriteStatus::Unchanged`] — the already-present state — and touches
//! nothing, not even the backup.
//!
//! # The `.bak` rule
//!
//! [`crate::clients::backup_and_write`] writes `<path>.bak` holding exactly
//! the bytes that were on disk, immediately before the overwrite, and skips
//! the backup when there is nothing there yet (a fresh create) or when the
//! content is already in place (the already-present state). That is the
//! contract's "a `<path>.bak` beside every write", and the legacy writers'
//! behaviour to a tee.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use omega_logging::{Attr, Logger};
use omega_settings::settings::SoftwareTarget;

use crate::clients::backup_and_write;
use crate::writers::descriptor::{Descriptor, Platform, Refusal, RefusalCode, Scope};
use crate::writers::merge::{self, SectionPatch};
use crate::writers::render::{Desired, ServerSpec, Skipped, Transport, render};
use crate::writers::{WriteOutcome, WriteStatus};

/// One result per file a client module wrote. Most clients name one file;
/// Warp names two (the app tree and the CLI tree are independent).
pub type Results = Vec<WriteOutcome>;

/// The uniform entry point every per-client module exposes, so a caller can
/// iterate the inventory without a branch per client. `home` and `platform`
/// are parameters rather than environment reads so a test is hermetic; the
/// modules that honour a client's own relocation variable (Codex's
/// `CODEX_HOME`, Copilot CLI's `COPILOT_HOME`, LibreChat's `CONFIG_PATH`)
/// expose a `write_relocated` seam next to it and read the variable only in
/// their uniform `write`.
pub type ClientWrite =
    fn(&SoftwareTarget, &str, Platform, &Scope, &Desired, &Logger) -> Result<Results, String>;

/// A refusal as a [`WriteOutcome`]. [`WriteOutcome::refused`] is private to
/// `crate::writers`; a status-only module (sourcegraph-cody, chatbox,
/// qwen-code — surfaces the research never established) needs the same shape,
/// and so does every module whose descriptor refuses before a write.
#[must_use]
pub fn refused(descriptor: &Descriptor, refusal: Refusal) -> WriteOutcome {
    WriteOutcome {
        slug: descriptor.slug.clone(),
        client: descriptor.name.clone(),
        path: descriptor.path.clone(),
        status: WriteStatus::Refused,
        refused: Some(refusal),
        preserved: Vec::new(),
        managed: Vec::new(),
        removed: Vec::new(),
        skipped: Vec::new(),
        bytes: 0,
        preserved_bytes: 0,
    }
}

/// The canonical omega registration: `<command> bridge mcp`, the settings
/// file named in the environment — the one instance every client joins, the
/// same entry [`crate::clients`]' antigravity writer builds and the one
/// `PLUGIN-MCP-SURFACE.md`'s recommended path names (`omega` =
/// `<self exe> bridge mcp`).
#[must_use]
pub fn omega_server(command: &str, settings_file: Option<&str>) -> ServerSpec {
    let mut env = BTreeMap::new();
    if let Some(path) = settings_file {
        env.insert("OMEGA_SETTINGS_FILE".to_string(), path.to_string());
    }
    ServerSpec {
        name: "omega".to_string(),
        transport: Transport::Stdio,
        command: command.to_string(),
        args: vec!["bridge".to_string(), "mcp".to_string()],
        env,
        ..Default::default()
    }
}

/// Writes one client's config through the generic renderer: the descriptor's
/// `mcp_key` selects the registration shape and [`Desired::sections`] rides
/// along as top-level sections.
///
/// # Errors
///
/// Only when the writer itself fails (a directory that cannot be created, a
/// file that cannot be replaced). A refusal is an [`Ok`] outcome.
pub fn write(
    descriptor: &Descriptor,
    desired: &Desired,
    scope: &Scope,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    let rendered = render(descriptor, desired);
    write_patches(
        descriptor,
        &rendered.patches,
        &rendered.skipped,
        scope,
        logger,
    )
}

/// Writes one client's config from patches a module rendered itself.
///
/// # Errors
///
/// Only when the writer itself fails. A refusal — an unparseable file, an
/// untrusted project, a renderer that could not express the desired state —
/// is an [`Ok`] outcome with the reason.
pub fn write_patches(
    descriptor: &Descriptor,
    patches: &[SectionPatch],
    skipped: &[Skipped],
    scope: &Scope,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    // 1. May this descriptor write this scope at all? A refusal here means no
    //    file was read and none will be written.
    let path = match descriptor.can_write(scope) {
        Ok(path) => path,
        Err(refusal) => {
            logger.warn(
                "client config write refused",
                &[
                    Attr::string("client", descriptor.name.clone()),
                    Attr::string("slug", descriptor.slug.clone()),
                    Attr::string("code", refusal.code.as_str()),
                    Attr::string("reason", refusal.reason.clone()),
                ],
            );
            return Ok(refused(descriptor, refusal));
        }
    };

    // `only_if_installed` is the entry's own switch, honoured here rather than
    // in each module: a client that is not present is not configured.
    if descriptor.only_if_installed && !installed(descriptor, &path) {
        return Ok(refused(
            descriptor,
            Refusal {
                code: RefusalCode::NotInstalled,
                reason: format!(
                    "{} is marked only-if-installed and neither {} nor its config directory exists",
                    descriptor.name, path
                ),
            },
        ));
    }

    // 2. Read what is there. A file that cannot be read is refused rather than
    //    replaced: that is the evidence invariant. (Goose's own write path
    //    treats a corrupt user file as an empty mapping and silently
    //    overwrites it — `WRITABLE-SURFACE.md` Section A names that as the
    //    counter-example this tool must not imitate: snapshot and stop.)
    let original = match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => {
            return Ok(refused(
                descriptor,
                Refusal {
                    code: RefusalCode::UnresolvablePath,
                    reason: format!("{path} could not be read, so it will not be replaced: {err}"),
                },
            ));
        }
    };
    let existed = original.is_some();

    // 3. Nothing to do: every patch empty. A renderer that skipped
    //    everything names why; an empty desire is the no-op.
    let nothing_to_do = patches.is_empty()
        || patches
            .iter()
            .all(|patch| patch.key.is_empty() && patch.block.is_none() && patch.entries.is_empty());
    if nothing_to_do && !skipped.is_empty() {
        return Ok(WriteOutcome {
            slug: descriptor.slug.clone(),
            client: descriptor.name.clone(),
            path,
            status: WriteStatus::Refused,
            refused: Some(Refusal {
                code: RefusalCode::UnsupportedFormat,
                reason: skipped
                    .iter()
                    .map(|s| format!("{}: {}", s.what, s.reason))
                    .collect::<Vec<_>>()
                    .join("; "),
            }),
            preserved: Vec::new(),
            managed: Vec::new(),
            removed: Vec::new(),
            skipped: skipped.to_vec(),
            bytes: 0,
            preserved_bytes: 0,
        });
    }
    if nothing_to_do {
        return Ok(unchanged(descriptor, &path, &original, skipped));
    }

    // 4. Merge. An unparseable file is refused here and the bytes on disk are
    //    untouched.
    let applied = match merge::merge(descriptor.format.clone(), original.as_deref(), patches) {
        Ok(applied) => applied,
        Err(reason) => {
            logger.warn(
                "client config refused: the existing file does not parse",
                &[Attr::string("path", path.clone())],
            );
            return Ok(WriteOutcome {
                slug: descriptor.slug.clone(),
                client: descriptor.name.clone(),
                path: path.clone(),
                status: WriteStatus::Refused,
                refused: Some(Refusal {
                    code: RefusalCode::UnsupportedFormat,
                    reason: format!("{path}: {reason}"),
                }),
                preserved: Vec::new(),
                managed: Vec::new(),
                removed: Vec::new(),
                skipped: skipped.to_vec(),
                bytes: original.as_ref().map_or(0, |text| text.len()),
                preserved_bytes: original.map_or(0, |text| text.len()),
            });
        }
    };

    // 5. Nothing changed: report it and do not touch the file — not even the
    //    backup. This is the already-present state of a second install.
    if !applied.changed {
        logger.info(
            "client config already up to date",
            &[Attr::string("path", path.clone())],
        );
        return Ok(WriteOutcome {
            slug: descriptor.slug.clone(),
            client: descriptor.name.clone(),
            path,
            status: WriteStatus::Unchanged,
            refused: None,
            preserved: applied.preserved,
            managed: applied.managed,
            removed: applied.removed,
            skipped: skipped.to_vec(),
            bytes: applied.text.len(),
            preserved_bytes: applied.preserved_bytes,
        });
    }

    // 6. Back up what is on disk, then write atomically. `backup_and_write`
    //    creates the parent directory and leaves `<path>.bak` beside the file.
    // `backup_and_write` writes the file 0600: the operator's own, not world
    // readable, because these files carry endpoints and occasionally keys.
    backup_and_write(&path, applied.text.as_bytes(), logger)
        .map_err(|err| format!("{} could not be written: {err}", path))?;

    logger.info(
        if existed {
            "client config merged"
        } else {
            "client config created"
        },
        &[Attr::string("path", path.clone())],
    );

    Ok(WriteOutcome {
        slug: descriptor.slug.clone(),
        client: descriptor.name.clone(),
        path,
        status: if existed {
            WriteStatus::Updated
        } else {
            WriteStatus::Created
        },
        refused: None,
        preserved: applied.preserved,
        managed: applied.managed,
        removed: applied.removed,
        skipped: skipped.to_vec(),
        bytes: applied.text.len(),
        preserved_bytes: applied.preserved_bytes,
    })
}

/// The unchanged (already-present) outcome: the file is reported as it stands,
/// nothing was written.
fn unchanged(
    descriptor: &Descriptor,
    path: &str,
    original: &Option<String>,
    skipped: &[Skipped],
) -> WriteOutcome {
    WriteOutcome {
        slug: descriptor.slug.clone(),
        client: descriptor.name.clone(),
        path: path.to_string(),
        status: WriteStatus::Unchanged,
        refused: None,
        preserved: Vec::new(),
        managed: Vec::new(),
        removed: Vec::new(),
        skipped: skipped.to_vec(),
        bytes: original.as_ref().map_or(0, |text| text.len()),
        preserved_bytes: original.as_ref().map_or(0, |text| text.len()),
    }
}

/// Whether the client this descriptor names is present: its config file
/// exists, or the directory it would live in does. The same rule
/// `crate::writers` applies, kept here so the harness is self-contained.
fn installed(descriptor: &Descriptor, path: &str) -> bool {
    if Path::new(path).exists() {
        return true;
    }
    match Path::new(path).parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.exists(),
        _ => !descriptor.notes.is_empty(),
    }
}

/// The refusal for a desired state the module could not express at all:
/// every server was skipped by name. A no-op here would read as "nothing to
/// do" when the truth is "nothing the caller asked for could be written" —
/// the report must not claim a steady state it never reached.
#[must_use]
pub fn all_skipped(descriptor: &Descriptor, skipped: &[Skipped]) -> WriteOutcome {
    let mut outcome = refused(
        descriptor,
        Refusal {
            code: RefusalCode::UnsupportedFormat,
            reason: skipped
                .iter()
                .map(|s| format!("{}: {}", s.what, s.reason))
                .collect::<Vec<_>>()
                .join("; "),
        },
    );
    outcome.skipped = skipped.to_vec();
    outcome
}

/// Swaps the trailing file name of `path` for `name`, keeping every separator
/// the entry itself spells (a Windows entry stays Windows-shaped). Used by the
/// modules that target a sibling file the inventory's path column does not
/// name: Crush's `crush.json`, Droid's `mcp.json`, Tabnine's `agent/` tree.
#[must_use]
pub fn with_file_name(path: &str, name: &str) -> String {
    match path.rfind(['/', '\\']) {
        Some(i) => format!("{}{}{}", &path[..i], &path[i..i + 1], name),
        None => name.to_string(),
    }
}

/// The directory part of `path`, with the entry's own separator style. Empty
/// when the path names a file in the working directory.
#[must_use]
pub fn parent_dir(path: &str) -> String {
    match path.rfind(['/', '\\']) {
        Some(i) => path[..i].to_string(),
        None => String::new(),
    }
}

/// Joins `name` onto `dir`, keeping the separator style the path spells.
#[must_use]
pub fn join_child(dir: &str, name: &str) -> String {
    let trimmed = dir.trim_end_matches(['/', '\\']);
    let sep = if dir.contains('\\') && !dir.contains('/') {
        '\\'
    } else {
        '/'
    };
    if trimmed.is_empty() {
        name.to_string()
    } else {
        format!("{trimmed}{sep}{name}")
    }
}

/// The sections-only view of a desired state: the same sections, no MCP
/// servers. A module with a custom MCP renderer (Kilo, Goose, LibreChat)
/// renders its own registrations and pulls the caller's provider/model
/// sections through the generic renderer with the key blanked, so one
/// renderer serves both halves.
#[must_use]
pub fn sections_only(descriptor: &Descriptor, desired: &Desired) -> (Descriptor, Desired) {
    let mut blanked = descriptor.clone();
    blanked.mcp_key = String::new();
    (
        blanked,
        Desired {
            servers: Vec::new(),
            sections: desired.sections.clone(),
            owned_mcp_names: Vec::new(),
        },
    )
}

#[cfg(test)]
pub mod testutil {
    use super::*;
    use crate::writers::descriptor::Platform;

    /// A logger that prints nothing.
    pub fn quiet() -> Logger {
        Logger::new(omega_logging::Level::Info, |_line: &str| {})
    }

    /// A settings entry with everything the research could not establish left
    /// empty, so a module's own overrides are what the test sees.
    pub fn entry(
        slug: &str,
        format: &str,
        path: &str,
        mcp_key: &str,
        project_path: &str,
    ) -> SoftwareTarget {
        SoftwareTarget {
            slug: slug.to_string(),
            name: slug.to_string(),
            enabled: true,
            config_path_linux: path.to_string(),
            config_path_darwin: path.to_string(),
            config_path_windows: path.to_string(),
            format: format.to_string(),
            mcp_key: mcp_key.to_string(),
            mcp_verdict: "FILE".to_string(),
            file_installable: true,
            transports: vec![
                "stdio".to_string(),
                "sse".to_string(),
                "streamable_http".to_string(),
            ],
            project_path: project_path.to_string(),
            only_if_installed: false,
            rotation: "bridge".to_string(),
            notes: String::new(),
        }
    }

    /// The omega registration the contract names: `omega` =
    /// `<self exe> bridge mcp`.
    pub fn desired(command: &str) -> Desired {
        Desired {
            servers: vec![omega_server(command, None)],
            owned_mcp_names: vec!["omega".to_string()],
            ..Default::default()
        }
    }

    /// One client's contract case: the file it lives in, the operator's own
    /// version of that file, an unparseable version, and the assertions the
    /// final bytes must satisfy.
    pub struct Case<'a> {
        /// The inventory slug.
        pub slug: &'a str,
        /// The wire format the entry names.
        pub format: &'a str,
        /// The MCP key the entry carries. The module may override it (Droid's
        /// `mcp`); the engine must not hand the renderer an empty key, or the
        /// registration has nowhere to land and every scenario is a no-op.
        pub mcp_key: &'a str,
        /// The file name the entry's path ends in (the module may relocate it;
        /// every assertion reads the outcome's own path).
        pub filename: &'a str,
        /// The operator's own file for the merge scenario.
        pub operator: &'a str,
        /// Unparseable content for the refuse scenario.
        pub broken: &'a str,
        /// Assertions on the bytes after the merge scenario.
        pub check: fn(&str),
    }

    /// Runs the contract's four scenarios against one client module:
    ///
    /// 1. **fresh** — the file does not exist: it is created, the omega entry
    ///    lands in the client's own key shape, and a fresh create leaves no
    ///    `.bak` (there was nothing to back up);
    /// 2. **already-present** — the same write again: [`WriteStatus::Unchanged`],
    ///    the bytes identical, nothing touched;
    /// 3. **merge** — the operator's own file: the write merges, the
    ///    operator's keys survive (the `check` closure says byte-for-byte
    ///    which), and `<path>.bak` holds exactly the bytes that were on disk;
    /// 4. **refuse-unparseable** — a file that does not parse: the write is
    ///    refused and the file is left exactly as it was.
    pub fn contract<W>(case: Case, write: W)
    where
        W: Fn(
                &SoftwareTarget,
                &str,
                Platform,
                &Scope,
                &Desired,
                &Logger,
            ) -> Result<Results, String>
            + Copy,
    {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let cfg = home.join("cfg");
        fs::create_dir_all(&cfg).unwrap();
        let seeded = cfg.join(case.filename);
        let entry = entry(
            case.slug,
            case.format,
            &seeded.to_string_lossy(),
            case.mcp_key,
            "",
        );
        let home_s = home.to_string_lossy().to_string();
        let scope = Scope::User;
        let want = desired("/usr/bin/omega-auto-services");

        // 1. Fresh.
        let first = write(&entry, &home_s, Platform::Linux, &scope, &want, &quiet()).unwrap();
        assert_eq!(first.len(), 1, "{}: one file per client", case.slug);
        let outcome = &first[0];
        assert_eq!(
            outcome.status,
            WriteStatus::Created,
            "{}: {}",
            case.slug,
            outcome.summary()
        );
        let path = Path::new(&outcome.path).to_path_buf();
        let created = fs::read_to_string(&path).unwrap();
        (case.check)(&created);
        let backup = format!("{}.bak", path.display());
        assert!(
            !Path::new(&backup).exists(),
            "{}: a fresh create has nothing to back up",
            case.slug
        );

        // 2. Already-present.
        let second = write(&entry, &home_s, Platform::Linux, &scope, &want, &quiet()).unwrap();
        assert_eq!(
            second[0].status,
            WriteStatus::Unchanged,
            "{}: {}",
            case.slug,
            second[0].summary()
        );
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            created,
            "{}: the already-present state changed the file",
            case.slug
        );

        // 3. Merge over the operator's own file.
        fs::write(&path, case.operator).unwrap();
        let third = write(&entry, &home_s, Platform::Linux, &scope, &want, &quiet()).unwrap();
        assert_eq!(
            third[0].status,
            WriteStatus::Updated,
            "{}: {}",
            case.slug,
            third[0].summary()
        );
        let merged = fs::read_to_string(&path).unwrap();
        (case.check)(&merged);
        let backed = fs::read_to_string(&backup).unwrap_or_default();
        assert_eq!(
            backed, case.operator,
            "{}: the backup must hold exactly what was on disk before the write",
            case.slug
        );

        // 4. Refuse an unparseable file.
        fs::write(&path, case.broken).unwrap();
        let fourth = write(&entry, &home_s, Platform::Linux, &scope, &want, &quiet()).unwrap();
        assert_eq!(
            fourth[0].status,
            WriteStatus::Refused,
            "{}: {}",
            case.slug,
            fourth[0].summary()
        );
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            case.broken,
            "{}: the unparseable file was consumed",
            case.slug
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::descriptor::ConfigFormat;

    fn descriptor(mcp_key: &str) -> Descriptor {
        Descriptor {
            slug: "example".to_string(),
            name: "Example".to_string(),
            enabled: true,
            path: String::new(),
            raw_path: String::new(),
            format: ConfigFormat::Json,
            mcp_key: mcp_key.to_string(),
            mcp_verdict: crate::writers::descriptor::McpVerdict::File,
            file_installable: true,
            transports: vec![Transport::Stdio, Transport::Sse, Transport::StreamableHttp],
            project_path: String::new(),
            only_if_installed: false,
            rotation: "bridge".to_string(),
            notes: String::new(),
            project_trust: crate::writers::descriptor::ProjectTrust::Required,
            provider_key: None,
            model_key: None,
            refusal: None,
        }
    }

    #[test]
    fn the_omega_entry_is_the_bridge_registration_every_client_joins() {
        let server = omega_server("/usr/bin/omega-auto-services", Some("/tmp/s.json"));
        assert_eq!(server.name, "omega");
        assert_eq!(server.transport, Transport::Stdio);
        assert_eq!(server.command, "/usr/bin/omega-auto-services");
        assert_eq!(server.args, vec!["bridge".to_string(), "mcp".to_string()]);
        assert_eq!(
            server.env.get("OMEGA_SETTINGS_FILE").map(String::as_str),
            Some("/tmp/s.json")
        );
    }

    #[test]
    fn a_refusal_outcome_carries_the_descriptor_and_the_reason() {
        let mut d = descriptor("mcpServers");
        d.path = "/tmp/example.json".to_string();
        let outcome = refused(
            &d,
            Refusal {
                code: RefusalCode::NotFileInstallable,
                reason: "the element schema is unverified".to_string(),
            },
        );
        assert_eq!(outcome.status, WriteStatus::Refused);
        assert_eq!(outcome.path, "/tmp/example.json");
        assert_eq!(
            outcome.refused.as_ref().map(|r| r.code),
            Some(RefusalCode::NotFileInstallable)
        );
        assert!(outcome.summary().contains("unverified"));
    }

    #[test]
    fn sections_only_blankes_the_key_so_one_renderer_serves_both_halves() {
        let d = descriptor("extensions");
        let want = Desired {
            servers: vec![omega_server("/usr/bin/omega", None)],
            sections: vec![crate::writers::render::SectionSpec {
                key: "active_provider".to_string(),
                value: serde_json::json!("openai"),
            }],
            owned_mcp_names: vec!["omega".to_string()],
        };
        let (blanked, sections) = sections_only(&d, &want);
        assert!(sections.servers.is_empty());
        assert!(sections.owned_mcp_names.is_empty());
        assert_eq!(sections.sections.len(), 1);
        assert!(blanked.mcp_key.is_empty());
        // The blanked descriptor renders no MCP section, only the section.
        let rendered = render(&blanked, &sections);
        assert_eq!(rendered.patches.len(), 1);
        assert_eq!(rendered.patches[0].key, "active_provider");
    }

    #[test]
    fn the_registry_carries_every_module_and_refuses_what_it_does_not() {
        // The 21 rows: every client module this pass added, including the two
        // Neovim plugins and the three status-only clients.
        let registry = super::super::CLIENT_WRITERS;
        assert_eq!(
            registry.len(),
            21,
            "{:?}",
            registry.iter().map(|(s, _)| *s).collect::<Vec<_>>()
        );
        for slug in [
            "zed",
            "amp",
            "crush",
            "kilo-code",
            "codex-cli",
            "goose",
            "gemini-cli",
            "kiro",
            "copilot-cli",
            "amazon-q",
            "junie",
            "droid",
            "tabnine",
            "warp",
            "trae",
            "librechat",
            "avantenvim",
            "codecompanionnvim",
            "sourcegraph-cody",
            "chatbox",
            "qwen-code",
        ] {
            assert!(
                registry.iter().any(|(registered, _)| *registered == slug),
                "the registry does not carry {slug}"
            );
        }

        // A slug the registry does not carry refuses through the same outcome
        // shape: no module, no path, no guess.
        let dir = tempfile::tempdir().unwrap();
        let entry = testutil::entry("brand-new-editor", "json", "", "mcpServers", "");
        let outcomes = super::super::write_by_slug(
            "brand-new-editor",
            &entry,
            dir.path().to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &testutil::desired("/usr/bin/omega"),
            &testutil::quiet(),
        )
        .unwrap();
        assert_eq!(outcomes.len(), 1);
        assert_eq!(outcomes[0].status, WriteStatus::Refused);
        assert_eq!(
            outcomes[0].refused.as_ref().map(|r| r.code),
            Some(RefusalCode::NotInInventory)
        );
        assert!(
            outcomes[0].path.is_empty(),
            "a refusal must not carry a path to guess at"
        );
    }

    #[test]
    fn the_three_unverified_clients_report_status_rather_than_writing() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        // chatbox and qwen-code ship enabled, path-bearing entries — the
        // status is the module's, not the descriptor's refusal.
        for (slug, filename) in [("chatbox", "config.json"), ("qwen-code", "settings.json")] {
            let entry = testutil::entry(
                slug,
                "json",
                &home.join(filename).to_string_lossy(),
                "mcpServers",
                "",
            );
            let outcomes = super::super::write_by_slug(
                slug,
                &entry,
                home.to_str().unwrap(),
                Platform::Linux,
                &Scope::User,
                &testutil::desired("/usr/bin/omega"),
                &testutil::quiet(),
            )
            .unwrap();
            assert_eq!(outcomes[0].status, WriteStatus::Refused, "{slug}");
            let refusal = outcomes[0].refused.as_ref().expect("a refusal names why");
            assert!(
                refusal.reason.contains("status, not a writer"),
                "{slug}: {}",
                refusal.reason
            );
            assert!(
                !home.join(filename).exists(),
                "{slug}: the status module wrote a file"
            );
        }
    }
}
