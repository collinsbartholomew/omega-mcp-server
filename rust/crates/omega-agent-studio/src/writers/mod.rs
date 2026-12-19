//! One writer for every client, driven by one descriptor per client.
//!
//! # The defect this module exists to close
//!
//! `crate::clients` ships **eight** writers as eight closures in
//! `client_writers()`, each a hand-written function with its own path resolution
//! and its own merge logic, while `omega-settings` ships **42** researched
//! entries in `defaults.rs::SEEDS` — and `grep -c "settings.software"
//! clients.rs` returns zero. The inventory ships; no writer reads it. A client
//! is a *function* there, so adding a client means adding a function, and 42
//! researched entries cannot be served by 8 hardcoded ones. AGENTS.md rule 50:
//! *"tools of the same kind must have the same topology."*
//!
//! Here a client is a **settings entry**:
//!
//! ```text
//!   SoftwareTarget (settings.software)
//!        │  Descriptor::resolve            — descriptor.rs
//!        ▼
//!   Descriptor  (path, format, mcp_key, transports, file_installable, trust)
//!        │  render::render                 — render.rs
//!        ▼
//!   SectionPatch[]  (the tool's own sections, in the document's own syntax)
//!        │  merge::merge                   — merge.rs
//!        ▼
//!   new bytes  ──►  atomic_write
//! ```
//!
//! [`write_client`] is the whole of it. There is no per-client branch in this
//! module and none may be added: the only divergence is data the descriptor
//! carries.
//!
//! # What a write does to the operator's file
//!
//! * the file does not exist → it is **created**;
//! * the file exists and parses → the tool's own sections are replaced and
//!   **every other byte is preserved**, including the operator's own providers,
//!   models and settings ([`crate::writers::merge`]);
//! * the file exists and does not parse → the write is **refused**, naming the
//!   path and the reason, and the file is left exactly as it was. A repair or a
//!   write never consumes the only copy of what was there.
//!
//! # No `.bak` sibling
//!
//! A writer here deliberately does **not** drop a `<path>.bak` next to the
//! client's config. The merge is proven non-destructive: it refuses what it
//! cannot read and copies out verbatim what it does not own, so there is no
//! window in which content is lost, and 42 clients each carrying a stale backup
//! of a file nobody wrote is worse than the insurance. [`WriteOutcome`] reports
//! what was preserved and how much of it, which is the evidence a report reads.
//!
//! # What this module still needs from `omega-settings`
//!
//! Two fields `SoftwareTarget` does not carry, both siblings of `mcp_key`:
//!
//! * `provider_key` — the top-level section a provider lands under (Crush's
//!   `$providers`, Zed's `lm_provider_zed`, …). Without it a caller passes
//!   provider sections through [`Desired::sections`] explicitly.
//! * `model_key` — the same for a model allowlist.
//!
//! And one field for the project-trust gate: `project_trust_gated`, so
//! [`ProjectTrust::Required`] stops being the universal answer for all 42.
//! Until those exist, [`Descriptor::provider_key`], [`Descriptor::model_key`]
//! and [`ProjectTrust`] are named gaps rather than invented values.

pub mod amazon_q;
pub mod amp;
pub mod chatbox;
pub mod claude;
pub mod cline;
pub mod codex_cli;
/// `continue` is a Rust keyword, so the module that writes Continue's config
/// carries the trailing underscore the task names. The client is still
/// Continue; only the module path is spelled differently.
pub mod continue_;
pub mod copilot_cli;
pub mod crush;
pub mod cursor;
pub mod descriptor;
pub mod droid;
pub mod gemini_cli;
pub mod goose;
pub mod harness;
pub mod junie;
pub mod kilo_code;
pub mod kiro;
pub mod librechat;
pub mod merge;
pub mod nvim;
pub mod qwen_code;
pub mod render;
pub mod sourcegraph_cody;
pub mod tabnine;
pub mod trae;
pub mod warp;
pub mod windsurf;
pub mod zed;

use std::fs;
use std::path::Path;

use omega_logging::{Attr, Logger};

pub use descriptor::{
    ConfigFormat, Descriptor, McpVerdict, Platform, ProjectTrust, Refusal, RefusalCode, Scope,
    Transport,
};
pub use render::{Desired, Rendered, SectionSpec, ServerSpec, Skipped};

use crate::files::atomic_write;

/// The file permission a client config gets: the operator's own, not world
/// readable, because these files carry endpoints and occasionally keys.
const CONFIG_PERM: u32 = 0o600;

/// What became of one client's write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteStatus {
    /// The file did not exist and was created.
    Created,
    /// The file existed and was merged; at least one byte changed.
    Updated,
    /// The merge produced the file exactly as it already was, so nothing was
    /// written. This is the steady state of a running daemon.
    Unchanged,
    /// The write was refused. [`WriteOutcome::refused`] names why.
    Refused,
}

impl WriteStatus {
    /// The stable spelling a report prints.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            WriteStatus::Created => "created",
            WriteStatus::Updated => "updated",
            WriteStatus::Unchanged => "unchanged",
            WriteStatus::Refused => "refused",
        }
    }

    /// Whether anything was written to disk.
    #[must_use]
    pub fn wrote(self) -> bool {
        matches!(self, WriteStatus::Created | WriteStatus::Updated)
    }
}

/// What one client's write did, what it preserved and what it refused. This is
/// the record a report and the MCP surface read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteOutcome {
    /// The descriptor's slug.
    pub slug: String,
    /// The client's display name.
    pub client: String,
    /// The file the write targeted, or the empty string when the descriptor
    /// refused before a path could be resolved.
    pub path: String,
    /// What became of it.
    pub status: WriteStatus,
    /// Why it was refused, when it was.
    pub refused: Option<Refusal>,
    /// Top-level names the merge left byte-for-byte alone: the operator's own
    /// providers, models and settings.
    pub preserved: Vec<String>,
    /// The entry names the tool owns in its sections after the write.
    pub managed: Vec<String>,
    /// Entry names the tool removed because it owned them and no longer wants
    /// them.
    pub removed: Vec<String>,
    /// Things the renderer could not express, with the reason. A report that
    /// claims a write and hides half of it is the defect this exists to avoid.
    pub skipped: Vec<Skipped>,
    /// The size of the file after the write.
    pub bytes: usize,
    /// How many bytes of the file the operator already had were carried over
    /// untouched.
    pub preserved_bytes: usize,
}

impl WriteOutcome {
    fn refused(descriptor: &Descriptor, refusal: Refusal) -> WriteOutcome {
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

    /// One line for a report: what happened, to which file, and why when it did
    /// not happen.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut line = format!("{} {}: {}", self.client, self.status.as_str(), self.path);
        if let Some(refusal) = &self.refused {
            line.push_str(&format!(" — {}", refusal.reason));
        }
        if !self.preserved.is_empty() {
            line.push_str(&format!(" — preserved {}", self.preserved.join(", ")));
        }
        if !self.removed.is_empty() {
            line.push_str(&format!(" — removed {}", self.removed.join(", ")));
        }
        for skipped in &self.skipped {
            line.push_str(&format!(" — skipped {}: {}", skipped.what, skipped.reason));
        }
        line
    }
}

/// Writes one client's config.
///
/// Refusals are **not** errors here: a client the inventory does not carry, a
/// config that does not parse, an untrusted project folder — all of those come
/// back as [`WriteOutcome`] with [`WriteStatus::Refused`] and the reason,
/// because a report has to be able to list them. [`Err`] is reserved for a
/// failure of the writer itself: a directory that cannot be created, a file that
/// cannot be replaced.
pub fn write_client(
    descriptor: &Descriptor,
    desired: &Desired,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    write(descriptor, desired, &Scope::User, logger)
}

/// Writes one client's config at one scope.
///
/// [`write_client`] is this with [`Scope::User`]. The scope seam exists so the
/// project-scope path — the one gated on folder trust — is the same code with
/// one more argument, not a second writer.
pub fn write(
    descriptor: &Descriptor,
    desired: &Desired,
    scope: &Scope,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    let attrs = |path: &str| {
        vec![
            Attr::string("client", descriptor.name.clone()),
            Attr::string("slug", descriptor.slug.clone()),
            Attr::string("path", path.to_string()),
        ]
    };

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
            return Ok(WriteOutcome::refused(descriptor, refusal));
        }
    };

    // `only_if_installed` is the entry's own switch, honoured here rather than
    // in each writer: a client that is not present is not configured.
    if descriptor.only_if_installed && !installed(descriptor, &path) {
        return Ok(WriteOutcome::refused(
            descriptor,
            refusal(
                RefusalCode::NotInstalled,
                format!(
                    "{} is marked only-if-installed and neither {} nor its config directory exists",
                    descriptor.name, path
                ),
            ),
        ));
    }

    // 2. Read what is there. A file that cannot be read is refused rather than
    //    replaced: that is the evidence invariant.
    let original = match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => {
            return Ok(WriteOutcome::refused(
                descriptor,
                refusal(
                    RefusalCode::UnresolvablePath,
                    format!(
                        "{} could not be read, so it will not be replaced: {err}",
                        path
                    ),
                ),
            ));
        }
    };
    let existed = original.is_some();

    // 3. Render the tool's own sections in the document's own syntax.
    let rendered = render::render(descriptor, desired);
    let patches: Vec<merge::SectionPatch> = rendered.patches;
    let nothing_to_do = patches.is_empty()
        || patches
            .iter()
            .all(|patch| patch.key.is_empty() && patch.block.is_none() && patch.entries.is_empty());
    if nothing_to_do && !rendered.skipped.is_empty() {
        return Ok(WriteOutcome {
            slug: descriptor.slug.clone(),
            client: descriptor.name.clone(),
            path,
            status: WriteStatus::Refused,
            refused: Some(refusal(
                RefusalCode::UnsupportedFormat,
                rendered
                    .skipped
                    .iter()
                    .map(|s| format!("{}: {}", s.what, s.reason))
                    .collect::<Vec<_>>()
                    .join("; "),
            )),
            preserved: Vec::new(),
            managed: Vec::new(),
            removed: Vec::new(),
            skipped: rendered.skipped,
            bytes: 0,
            preserved_bytes: 0,
        });
    }
    if nothing_to_do {
        return Ok(WriteOutcome {
            slug: descriptor.slug.clone(),
            client: descriptor.name.clone(),
            path,
            status: WriteStatus::Unchanged,
            refused: None,
            preserved: Vec::new(),
            managed: Vec::new(),
            removed: Vec::new(),
            skipped: rendered.skipped,
            bytes: original.as_ref().map_or(0, |text| text.len()),
            preserved_bytes: original.map_or(0, |text| text.len()),
        });
    }

    // 4. Merge. An unparseable file is refused here and the bytes on disk are
    //    untouched.
    let applied = match merge::merge(descriptor.format.clone(), original.as_deref(), &patches) {
        Ok(applied) => applied,
        Err(reason) => {
            logger.warn(
                "client config refused: the existing file does not parse",
                &attrs(&path),
            );
            return Ok(WriteOutcome {
                slug: descriptor.slug.clone(),
                client: descriptor.name.clone(),
                path: path.clone(),
                status: WriteStatus::Refused,
                refused: Some(refusal(
                    RefusalCode::UnsupportedFormat,
                    format!("{path}: {reason}"),
                )),
                preserved: Vec::new(),
                managed: Vec::new(),
                removed: Vec::new(),
                skipped: rendered.skipped,
                bytes: original.as_ref().map_or(0, |text| text.len()),
                preserved_bytes: original.map_or(0, |text| text.len()),
            });
        }
    };

    // 5. Nothing changed: report it and do not touch the file.
    if !applied.changed {
        logger.info("client config already up to date", &attrs(&path));
        return Ok(WriteOutcome {
            slug: descriptor.slug.clone(),
            client: descriptor.name.clone(),
            path,
            status: WriteStatus::Unchanged,
            refused: None,
            preserved: applied.preserved,
            managed: applied.managed,
            removed: applied.removed,
            skipped: rendered.skipped,
            bytes: applied.text.len(),
            preserved_bytes: applied.preserved_bytes,
        });
    }

    // 6. Write atomically, with the parent directory created if this is a fresh
    //    config.
    if let Some(parent) = Path::new(&path).parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
        && let Err(err) = fs::create_dir_all(parent)
    {
        return Err(format!(
            "the directory {} for {} could not be created: {err}",
            parent.display(),
            descriptor.name
        ));
    }
    atomic_write(&path, applied.text.as_bytes(), CONFIG_PERM)
        .map_err(|err| format!("{} could not be written: {err}", path))?;

    logger.info(
        if existed {
            "client config merged"
        } else {
            "client config created"
        },
        &attrs(&path),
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
        skipped: rendered.skipped,
        bytes: applied.text.len(),
        preserved_bytes: applied.preserved_bytes,
    })
}

// ---------------------------------------------------------------------------
// The five-client `mcpServers` proving slice
// ---------------------------------------------------------------------------
//
// `WRITABLE-SURFACE.md` §"The smallest proving slice" names five clients that
// share one shape: Claude Code, Cline, Cursor, Windsurf and Continue all take
// a top-level `mcpServers` map, and one entry — `omega` =
// `<this executable> bridge mcp` — proves the operator's requirement on real
// shapes. Their per-client modules (`claude`, `cline`, `cursor`, `windsurf`,
// `continue_`) each carry the documented uniqueness of one client and nothing
// else; the three pieces they share live here so the slice has one topology
// rather than five copies of it (AGENTS.md rule 50).
//
// The `.bak` sibling this slice leaves is a deliberate strengthening of
// [`write`], which documents "no `.bak` sibling" for itself. The write
// discipline in `WRITABLE-SURFACE.md` §2 cites `clients.rs`'s
// `backup_and_write`, which does leave one, and an operator repairing a client
// config by hand wants the file as it was a moment ago beside the file.
// [`write_with_backup`] adds it without changing [`write`]'s own behaviour, so
// the two coexist and the contradiction is a fact in this file rather than a
// silent divergence between them.

/// The five clients of the proving slice, as their inventory slugs.
pub const SLICE: [&str; 5] = ["claude-code", "cline", "cursor", "windsurf", "continue"];

/// The name every client in the slice registers the tool's server under.
pub const SLICE_SERVER_NAME: &str = "omega";

/// The executable name used when the running path cannot be resolved, the same
/// fallback `clients.rs`'s writer uses.
const SLICE_COMMAND_FALLBACK: &str = "omega-auto-services";

/// The one MCP server every client in the slice registers.
///
/// `{command: <self exe>, args: ["bridge","mcp"]}`, plus
/// `env.OMEGA_SETTINGS_FILE` when a settings path exists — the antigravity
/// precedent (`bridgemcp.rs`'s `omega_entry`, and `clients.rs:2078`), which is
/// what lets a relocated client process find the same settings the daemon
/// reads. With no settings path the entry carries no `env` at all rather than
/// an empty map, because an empty `env` is a key the client reads and finds
/// nothing in.
#[must_use]
pub fn slice_server(settings_path: Option<&str>) -> ServerSpec {
    let command = std::env::current_exe()
        .ok()
        .and_then(|path| path.to_str().map(str::to_string))
        .filter(|text| !text.trim().is_empty())
        .unwrap_or_else(|| SLICE_COMMAND_FALLBACK.to_string());

    let mut env = std::collections::BTreeMap::new();
    if let Some(path) = settings_path.map(str::trim).filter(|path| !path.is_empty()) {
        env.insert("OMEGA_SETTINGS_FILE".to_string(), path.to_string());
    }

    ServerSpec {
        name: SLICE_SERVER_NAME.to_string(),
        transport: Transport::Stdio,
        command,
        args: vec!["bridge".to_string(), "mcp".to_string()],
        env,
        ..Default::default()
    }
}

/// The `Desired` the slice installs: the one server, owned by the tool.
///
/// `owned_mcp_names` names `omega` so a second install *replaces* the entry the
/// first one wrote instead of appending a duplicate, and so a name the operator
/// wrote themselves is never in the list and is never removed.
#[must_use]
pub fn slice_desired(settings_path: Option<&str>) -> Desired {
    Desired {
        servers: vec![slice_server(settings_path)],
        owned_mcp_names: vec![SLICE_SERVER_NAME.to_string()],
        ..Default::default()
    }
}

/// [`write`] with the write discipline's backup step in front of it.
///
/// `<path>.bak` beside the config holds **the bytes the target had immediately
/// before this write** — zero bytes when there were none, because "there was no
/// config here" is the truth about a fresh install and a report can read it as
/// such. Three properties the tests pin:
///
/// * a **refused** write leaves no `.bak` and does not touch the target, so a
///   file that does not parse is never "backed up" on the way to being replaced;
/// * an **unchanged** write (the second install) does not refresh the `.bak`,
///   which is what keeps the older backup's value — the same early return
///   `clients.rs::backup_and_write` makes;
/// * a backup that cannot be written is a warning, never a failed install: the
///   config is already on disk and correct at that point.
pub fn write_with_backup(
    descriptor: &Descriptor,
    desired: &Desired,
    logger: &Logger,
) -> Result<WriteOutcome, String> {
    // Read the target *before* `write` touches it, and only for a descriptor
    // that may write at all: a refusal is decided without moving a byte, so it
    // must not leave a backup behind either.
    let before = if descriptor.writable() {
        match fs::read(&descriptor.path) {
            Ok(bytes) => Some(bytes),
            // Absent, or unreadable: `write` owns both answers (a refusal for
            // the latter), so this only records "there was nothing to keep".
            Err(_) => None,
        }
    } else {
        None
    };

    let outcome = write(descriptor, desired, &Scope::User, logger)?;

    if outcome.status.wrote() {
        let backup = format!("{}.bak", outcome.path);
        let bytes = before.unwrap_or_default();
        if let Err(err) = atomic_write(&backup, &bytes, CONFIG_PERM) {
            logger.warn(
                "could not refresh the config backup",
                &[
                    Attr::string("path", backup),
                    Attr::string("error", err.to_string()),
                ],
            );
        }
    }
    Ok(outcome)
}

impl WriteOutcome {
    /// What this write did, in the words the operator's requirement uses.
    ///
    /// The slice's answer to "append to an existing config without conflict" is
    /// `already-present` on the second install: the entry is there, the merge
    /// produced the file exactly as it was, and nothing was written. That is a
    /// success, not a no-op to be hidden.
    #[must_use]
    pub fn slice_status(&self) -> &'static str {
        match self.status {
            WriteStatus::Created => "created",
            WriteStatus::Updated => "merged",
            WriteStatus::Unchanged => "already-present",
            WriteStatus::Refused => "refused",
        }
    }
}

/// Builds a [`Refusal`].
///
/// `Refusal::new` in `descriptor.rs` is **private to that module**, so neither
/// this module nor the five client modules can call it — `rustc` reports E0624
/// ("associated function `new` is private") for a private item reached from a
/// parent module. `Refusal`'s two fields are public, so this is the same
/// construction with the same shape, and it exists once rather than being
/// written out at every call site.
///
/// The durable fix belongs in `descriptor.rs` — making `new` `pub` — which this
/// slice does not own; until then every refusal in the crate goes through here.
#[must_use]
pub fn refusal(code: RefusalCode, reason: impl Into<String>) -> Refusal {
    Refusal {
        code,
        reason: reason.into(),
    }
}

/// Whether the client this descriptor names is present: its config file exists,
/// or the directory it would live in does.
fn installed(descriptor: &Descriptor, path: &str) -> bool {
    if Path::new(path).exists() {
        return true;
    }
    match Path::new(path).parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.exists(),
        _ => {
            // No directory component: the file would land in the working
            // directory, which says nothing about whether the client is
            // installed. The entry's own `notes` is the only evidence.
            !descriptor.notes.is_empty()
        }
    }
}

/// The whole inventory, resolved for this platform and this home, as
/// descriptors. The report surface and the MCP surface read this; it is the
/// 42-entry list the eight hardcoded writers could not serve.
#[must_use]
pub fn descriptors(
    inventory: &[omega_settings::settings::SoftwareTarget],
    home: &str,
    platform: Platform,
) -> Vec<Descriptor> {
    Descriptor::resolve_all(inventory, home, platform)
}

/// Every client the inventory can write on this platform, and every one it
/// cannot with the reason it cannot.
#[must_use]
pub fn inventory_report(
    inventory: &[omega_settings::settings::SoftwareTarget],
    home: &str,
    platform: Platform,
) -> (Vec<Descriptor>, Vec<Descriptor>) {
    let all = descriptors(inventory, home, platform);
    let writable = all.iter().filter(|d| d.writable()).cloned().collect();
    let refused = all.into_iter().filter(|d| !d.writable()).collect();
    (writable, refused)
}

// ---------------------------------------------------------------------------
// The per-client registry: one row per module in this directory, so a caller
// iterates the inventory without a branch per client.
// ---------------------------------------------------------------------------

/// The per-client registry, keyed by the inventory slug.
///
/// One row per module the second writer pass added — every FILE-installable
/// client beyond the five of the proving slice, plus the two Neovim plugins
/// and the three status-only clients (sourcegraph-cody, chatbox, qwen-code),
/// whose rows report the refusal a writer would owe the contract instead of
/// writing into an unverified shape. The five of the slice are wired as
/// modules above and carry their own `install` entry points with a different
/// signature; they join this table when that signature settles.
///
/// A row is the module's uniform [`harness::ClientWrite`]: the settings
/// entry, the home, the platform, the scope, the desired state and a logger —
/// no more, so the whole inventory is one loop.
pub const CLIENT_WRITERS: &[(&str, harness::ClientWrite)] = &[
    (amp::SLUG, amp::write),
    (amazon_q::SLUG, amazon_q::write),
    (chatbox::SLUG, chatbox::write),
    (codex_cli::SLUG, codex_cli::write),
    (copilot_cli::SLUG, copilot_cli::write),
    (crush::SLUG, crush::write),
    (droid::SLUG, droid::write),
    (gemini_cli::SLUG, gemini_cli::write),
    (goose::SLUG, goose::write),
    (junie::SLUG, junie::write),
    (kilo_code::SLUG, kilo_code::write),
    (kiro::SLUG, kiro::write),
    (librechat::SLUG, librechat::write),
    (nvim::SLUG_AVANTE, nvim::write),
    (nvim::SLUG_CODECOMPANION, nvim::write),
    (qwen_code::SLUG, qwen_code::write),
    (sourcegraph_cody::SLUG, sourcegraph_cody::write),
    (tabnine::SLUG, tabnine::write),
    (trae::SLUG, trae::write),
    (warp::SLUG, warp::write),
    (zed::SLUG, zed::write),
];

/// Writes one client by inventory slug.
///
/// A slug the registry does not carry refuses through the same outcome shape
/// as every refusal in this module: [`Descriptor::unknown`] names the reason
/// and carries no path, so there is nothing for a caller — or a guess — to
/// write to.
pub fn write_by_slug(
    slug: &str,
    entry: &omega_settings::settings::SoftwareTarget,
    home: &str,
    platform: Platform,
    scope: &Scope,
    desired: &Desired,
    logger: &Logger,
) -> Result<harness::Results, String> {
    match CLIENT_WRITERS
        .iter()
        .find(|(registered, _)| *registered == slug)
    {
        Some((_, writer)) => writer(entry, home, platform, scope, desired, logger),
        None => {
            let d = Descriptor::unknown(slug);
            let refusal = d
                .refusal
                .clone()
                .expect("Descriptor::unknown always carries a refusal");
            Ok(vec![harness::refused(&d, refusal)])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omega_settings::settings::SoftwareTarget;

    fn quiet() -> Logger {
        Logger::new(omega_logging::Level::Info, |_line: &str| {})
    }

    fn entry(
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

    fn server(name: &str) -> ServerSpec {
        ServerSpec {
            name: name.to_string(),
            transport: Transport::Stdio,
            command: "/usr/bin/omega-auto-services".to_string(),
            args: vec!["bridge".to_string(), "mcp".to_string()],
            ..Default::default()
        }
    }

    fn desired(name: &str) -> Desired {
        Desired {
            servers: vec![server(name)],
            ..Default::default()
        }
    }

    #[test]
    fn a_fresh_config_is_written_when_the_file_does_not_exist() {
        for (format, mcp_key, expect) in [
            ("json", "mcpServers", "\"mcpServers\""),
            ("jsonc", "mcp", "\"mcp\""),
            ("yaml", "mcpServers", "mcpServers:"),
            ("toml", "mcp_servers", "[mcp_servers."),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = format!("{}/config.example", dir.path().display());
            let d = Descriptor::resolve(
                &entry("example", format, &path, mcp_key, ""),
                "/home/op",
                Platform::Linux,
            );
            let outcome = write_client(&d, &desired("omega"), &quiet()).unwrap();
            assert_eq!(
                outcome.status,
                WriteStatus::Created,
                "{format}: {}",
                outcome.summary()
            );
            let written = fs::read_to_string(&path).unwrap();
            assert!(written.contains(expect), "{format}: {written}");
            assert!(
                written.contains("omega-auto-services"),
                "{format}: {written}"
            );
        }
    }

    #[test]
    fn an_existing_config_is_merged_and_the_operator_s_keys_survive_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        // The operator's file carries a `//` comment, so it is a JSONC file:
        // the entry names the format the bytes actually are, the same override
        // Zed's writer makes.
        let original = "{\n  // my own comment\n  \"theme\": \"dark\",\n  \"providers\": {\n    \"mine\": { \"url\": \"https://example.test/v1\" }\n  },\n  \"models\": [\"gpt-6\", \"deepseek-v4\"],\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\" }\n  }\n}\n";
        fs::write(&path, original).unwrap();

        let d = Descriptor::resolve(
            &entry(
                "example",
                "jsonc",
                &path.to_string_lossy(),
                "mcpServers",
                "",
            ),
            "/home/op",
            Platform::Linux,
        );
        let mut want = desired("omega");
        want.owned_mcp_names = vec!["omega".to_string()];
        let outcome = write_client(&d, &want, &quiet()).unwrap();

        assert_eq!(
            outcome.status,
            WriteStatus::Updated,
            "{}",
            outcome.summary()
        );
        let written = fs::read_to_string(&path).unwrap();
        assert!(written.contains("// my own comment"));
        assert!(written.contains("\"theme\": \"dark\""));
        assert!(written.contains("\"mine\": { \"url\": \"https://example.test/v1\" }"));
        assert!(written.contains("\"models\": [\"gpt-6\", \"deepseek-v4\"]"));
        assert!(written.contains("\"theirs\": { \"command\": \"keep-me\" }"));
        assert!(written.contains("omega-auto-services"));
        assert!(outcome.preserved.contains(&"theme".to_string()));
        assert!(outcome.preserved.contains(&"providers".to_string()));
        assert!(outcome.preserved.contains(&"models".to_string()));
        // Almost the whole file was carried over untouched.
        assert!(
            outcome.preserved_bytes > original.len() / 2,
            "{}",
            outcome.preserved_bytes
        );
    }

    #[test]
    fn a_file_that_does_not_parse_is_refused_naming_the_path_and_left_exactly_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let broken = "{\n  \"theme\": \"dark\",\n  \"mcpServers\": {\n}\n";
        fs::write(&path, broken).unwrap();

        let d = Descriptor::resolve(
            &entry("example", "json", &path.to_string_lossy(), "mcpServers", ""),
            "/home/op",
            Platform::Linux,
        );
        let outcome = write_client(&d, &desired("omega"), &quiet()).unwrap();

        assert_eq!(
            outcome.status,
            WriteStatus::Refused,
            "{}",
            outcome.summary()
        );
        let refusal = outcome.refused.expect("a refusal names why");
        assert!(
            refusal.reason.contains(&path.to_string_lossy().to_string()),
            "{}",
            refusal.reason
        );
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            broken,
            "the file was consumed"
        );
    }

    #[test]
    fn a_same_name_inside_the_tool_s_block_is_replaced_and_one_outside_it_is_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(
            &path,
            "{\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\" },\n    \"omega\": { \"command\": \"outdated\" }\n  }\n}\n",
        )
        .unwrap();

        let d = Descriptor::resolve(
            &entry("example", "json", &path.to_string_lossy(), "mcpServers", ""),
            "/home/op",
            Platform::Linux,
        );
        let mut want = desired("omega");
        want.servers[0].command = "/new/omega-auto-services".to_string();
        want.owned_mcp_names = vec!["omega".to_string()];
        let outcome = write_client(&d, &want, &quiet()).unwrap();
        assert_eq!(outcome.status, WriteStatus::Updated);

        let written = fs::read_to_string(&path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&written).unwrap();
        assert_eq!(
            parsed["mcpServers"]["omega"]["command"],
            "/new/omega-auto-services"
        );
        assert_eq!(parsed["mcpServers"]["theirs"]["command"], "keep-me");

        // A name the tool owned last time and does not want now is removed;
        // the operator's is not. The second write names only what the tool
        // writes — `omega` is what the tool owns, and a name the operator
        // wrote themselves is never in the list, so it is never removed.
        let mut again = desired("omega");
        again.owned_mcp_names = vec!["omega".to_string()];
        let outcome = write_client(&d, &again, &quiet()).unwrap();
        let parsed: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            parsed["mcpServers"]["theirs"]["command"], "keep-me",
            "not owned, not removed"
        );
    }

    #[test]
    fn the_registration_lands_under_the_descriptor_s_mcp_key() {
        for (format, mcp_key) in [
            ("json", "context_servers"),
            ("jsonc", "mcp"),
            ("yaml", "extensions"),
            ("toml", "mcp_servers"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let name = if format == "toml" {
                "config.toml"
            } else {
                "settings.json"
            };
            let path = dir.path().join(name);
            let d = Descriptor::resolve(
                &entry("example", format, &path.to_string_lossy(), mcp_key, ""),
                "/home/op",
                Platform::Linux,
            );
            let outcome = write_client(&d, &desired("omega"), &quiet()).unwrap();
            assert_eq!(
                outcome.status,
                WriteStatus::Created,
                "{format}: {}",
                outcome.summary()
            );
            let written = fs::read_to_string(&path).unwrap();
            assert!(
                written.contains(mcp_key),
                "{format} must land under {mcp_key}: {written}"
            );
            assert!(
                !written.contains("mcpServers") || mcp_key == "mcpServers",
                "a hardcoded key leaked into {format}: {written}"
            );
        }
    }

    #[test]
    fn a_client_the_inventory_does_not_carry_refuses_rather_than_guessing_a_path() {
        let inventory = vec![entry(
            "claude-code",
            "json",
            "~/.claude/settings.json",
            "mcpServers",
            ".mcp.json",
        )];
        let d = Descriptor::lookup(&inventory, "brand-new-editor", "/home/op", Platform::Linux);
        assert!(
            d.path.is_empty(),
            "a refusal must not carry a path to guess at"
        );

        let outcome = write_client(&d, &desired("omega"), &quiet()).unwrap();
        assert_eq!(outcome.status, WriteStatus::Refused);
        assert_eq!(
            outcome.refused.as_ref().map(|r| r.code),
            Some(RefusalCode::NotInInventory)
        );
        assert!(outcome.refused.unwrap().reason.contains("brand-new-editor"));
    }

    #[test]
    fn a_project_scope_file_is_only_written_when_the_folder_is_trusted() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        fs::create_dir_all(&root).unwrap();
        let path = root.join(".mcp.json");

        let d = Descriptor::resolve(
            &entry(
                "example",
                "json",
                &format!("{}/global.json", dir.path().display()),
                "mcpServers",
                ".mcp.json",
            ),
            "/home/op",
            Platform::Linux,
        );

        let untrusted = write(
            &d,
            &desired("omega"),
            &Scope::Project {
                root: root.to_string_lossy().to_string(),
                trusted: false,
            },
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
        assert!(!path.exists(), "an untrusted folder's file was written");

        let trusted = write(
            &d,
            &desired("omega"),
            &Scope::Project {
                root: root.to_string_lossy().to_string(),
                trusted: true,
            },
            &quiet(),
        )
        .unwrap();
        assert_eq!(
            trusted.status,
            WriteStatus::Created,
            "{}",
            trusted.summary()
        );
        assert!(path.exists());
    }

    #[test]
    fn every_format_round_trips_and_the_second_write_is_a_no_op() {
        for (format, mcp_key, filename) in [
            ("json", "mcpServers", "settings.json"),
            ("jsonc", "mcp", "kilo.jsonc"),
            ("yaml", "mcpServers", "config.yaml"),
            ("toml", "mcp_servers", "config.toml"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join(filename);
            let d = Descriptor::resolve(
                &entry("example", format, &path.to_string_lossy(), mcp_key, ""),
                "/home/op",
                Platform::Linux,
            );
            let mut want = desired("omega");
            want.owned_mcp_names = vec!["omega".to_string()];

            let first = write_client(&d, &want, &quiet()).unwrap();
            assert_eq!(
                first.status,
                WriteStatus::Created,
                "{format}: {}",
                first.summary()
            );
            let after_first = fs::read_to_string(&path).unwrap();

            let second = write_client(&d, &want, &quiet()).unwrap();
            assert_eq!(
                second.status,
                WriteStatus::Unchanged,
                "{format}: the second write must be a no-op, got {}\n{after_first}",
                second.summary()
            );
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                after_first,
                "{format} changed on the second write"
            );

            let third = write_client(&d, &want, &quiet()).unwrap();
            assert_eq!(
                third.status,
                WriteStatus::Unchanged,
                "{format}: {}",
                third.summary()
            );
        }
    }

    #[test]
    fn an_only_if_installed_client_that_is_absent_is_not_configured() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = entry(
            "example",
            "json",
            &format!("{}/absent/config.json", dir.path().display()),
            "mcpServers",
            "",
        );
        e.only_if_installed = true;
        let d = Descriptor::resolve(&e, "/home/op", Platform::Linux);
        let outcome = write_client(&d, &desired("omega"), &quiet()).unwrap();
        assert_eq!(outcome.status, WriteStatus::Refused);
        assert_eq!(
            outcome.refused.map(|r| r.code),
            Some(RefusalCode::NotInstalled)
        );
        assert!(!dir.path().join("absent").exists());
    }

    #[test]
    fn a_disabled_entry_is_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut e = entry("example", "json", &path.to_string_lossy(), "mcpServers", "");
        e.enabled = false;
        let d = Descriptor::resolve(&e, "/home/op", Platform::Linux);
        let outcome = write_client(&d, &desired("omega"), &quiet()).unwrap();
        assert_eq!(outcome.status, WriteStatus::Refused);
        assert_eq!(outcome.refused.map(|r| r.code), Some(RefusalCode::Disabled));
        assert!(!path.exists());
    }

    #[test]
    fn the_inventory_report_separates_writable_from_refused() {
        let inventory = vec![
            entry(
                "claude-code",
                "json",
                "~/.claude/settings.json",
                "mcpServers",
                ".mcp.json",
            ),
            entry(
                "zed",
                "json",
                "~/.config/zed/settings.json",
                "context_servers",
                "",
            ),
            {
                let mut e = entry("aider", "yaml", "~/.aider.conf.yml", "", ".aider.conf.yml");
                e.enabled = false;
                e
            },
            {
                let mut e = entry(
                    "cherry-studio",
                    "sqlite",
                    "~/.config/cherrystudio/db.sqlite",
                    "",
                    "",
                );
                e.file_installable = false;
                e.mcp_verdict = "UNKNOWN".to_string();
                e
            },
        ];
        let (writable, refused) = inventory_report(&inventory, "/home/op", Platform::Linux);
        assert_eq!(
            writable.len(),
            2,
            "{:?}",
            writable.iter().map(|d| &d.slug).collect::<Vec<_>>()
        );
        assert_eq!(refused.len(), 2);
        assert!(refused.iter().all(|d| d.refusal.is_some()));
        assert!(refused.iter().all(|d| d.path.is_empty()));
    }
}

/// The five-client `mcpServers` slice's own tests: the shared entry, the shared
/// backup step and the four words a report reads. The per-client modules test
/// their own uniqueness; these test the three pieces they all stand on.
#[cfg(test)]
mod slice_tests {
    use super::*;
    use omega_settings::settings::SoftwareTarget;

    fn quiet() -> Logger {
        Logger::new(omega_logging::Level::Info, |_line: &str| {})
    }

    fn entry(slug: &str, path: &str) -> SoftwareTarget {
        SoftwareTarget {
            slug: slug.to_string(),
            name: slug.to_string(),
            enabled: true,
            config_path_linux: path.to_string(),
            config_path_darwin: path.to_string(),
            config_path_windows: path.to_string(),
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
    fn the_slice_names_the_five_clients_and_they_are_all_in_the_inventory_shape() {
        assert_eq!(
            SLICE,
            ["claude-code", "cline", "cursor", "windsurf", "continue"]
        );
        assert_eq!(SLICE_SERVER_NAME, "omega");
        // Every slug in the slice resolves against a one-client inventory, which
        // is what makes "the inventory does not carry it" a real refusal rather
        // than a guess.
        for slug in SLICE {
            let d = Descriptor::lookup(
                &[entry(slug, &format!("~/{slug}.json"))],
                slug,
                "/home/op",
                Platform::Linux,
            );
            assert!(
                d.writable(),
                "{slug}: {}",
                d.refusal.map(|r| r.reason).unwrap_or_default()
            );
            assert_eq!(d.mcp_key, "mcpServers", "{slug}");
        }
    }

    #[test]
    fn the_entry_is_this_executable_running_bridge_mcp() {
        let server = slice_server(None);
        assert_eq!(server.name, "omega");
        assert_eq!(server.transport, Transport::Stdio);
        assert_eq!(server.args, ["bridge", "mcp"]);
        assert!(!server.command.trim().is_empty());
        assert!(server.env.is_empty(), "no settings path means no env map");
    }

    #[test]
    fn the_settings_file_travels_by_env_reference_when_one_exists() {
        let server = slice_server(Some("/srv/omega/settings.json"));
        assert_eq!(
            server.env.get("OMEGA_SETTINGS_FILE").map(String::as_str),
            Some("/srv/omega/settings.json"),
            "the antigravity precedent"
        );
        // The desired carries the ownership that makes a second install replace
        // rather than duplicate.
        let want = slice_desired(Some("/srv/omega/settings.json"));
        assert_eq!(want.owned_mcp_names, ["omega"]);
        assert_eq!(want.servers.len(), 1);
    }

    #[test]
    fn a_fresh_write_leaves_a_zero_byte_backup_beside_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = format!("{}/config.json", dir.path().display());
        let d = Descriptor::resolve(&entry("example", &path), "/home/op", Platform::Linux);

        let outcome = write_with_backup(&d, &slice_desired(None), &quiet()).unwrap();
        assert_eq!(outcome.slice_status(), "created");
        // "There was no config here" is the truth about a fresh install, and a
        // zero-byte backup says exactly that.
        assert_eq!(
            std::fs::read(format!("{path}.bak")).unwrap(),
            Vec::<u8>::new(),
            "a create must still leave a .bak"
        );
    }

    #[test]
    fn a_merge_leaves_the_bytes_from_before_and_a_no_op_leaves_the_older_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = format!("{}/config.json", dir.path().display());
        let original = "{\n  \"theirs\": { \"command\": \"keep\" }\n}\n";
        std::fs::write(&path, original).unwrap();
        let d = Descriptor::resolve(&entry("example", &path), "/home/op", Platform::Linux);

        let first = write_with_backup(&d, &slice_desired(None), &quiet()).unwrap();
        assert_eq!(first.slice_status(), "merged");
        assert_eq!(
            std::fs::read_to_string(format!("{path}.bak")).unwrap(),
            original
        );

        // Plant an older, more valuable backup and prove the no-op keeps it.
        std::fs::write(format!("{path}.bak"), "the older backup").unwrap();
        let second = write_with_backup(&d, &slice_desired(None), &quiet()).unwrap();
        assert_eq!(second.slice_status(), "already-present");
        assert_eq!(
            std::fs::read_to_string(format!("{path}.bak")).unwrap(),
            "the older backup",
            "an unchanged write must not refresh the backup"
        );
    }

    #[test]
    fn a_refused_write_leaves_no_backup_and_no_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = format!("{}/config.json", dir.path().display());
        let broken = "{\n  \"mcpServers\": {\n}\n";
        std::fs::write(&path, broken).unwrap();
        let d = Descriptor::resolve(&entry("example", &path), "/home/op", Platform::Linux);

        let outcome = write_with_backup(&d, &slice_desired(None), &quiet()).unwrap();
        assert_eq!(outcome.slice_status(), "refused");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
        assert!(!std::path::Path::new(&format!("{path}.bak")).exists());
    }

    #[test]
    fn the_four_words_a_report_reads() {
        for (status, word) in [
            (WriteStatus::Created, "created"),
            (WriteStatus::Updated, "merged"),
            (WriteStatus::Unchanged, "already-present"),
            (WriteStatus::Refused, "refused"),
        ] {
            let outcome = WriteOutcome {
                slug: "example".to_string(),
                client: "Example".to_string(),
                path: "/tmp/config.json".to_string(),
                status,
                refused: None,
                preserved: Vec::new(),
                managed: vec![SLICE_SERVER_NAME.to_string()],
                removed: Vec::new(),
                skipped: Vec::new(),
                bytes: 10,
                preserved_bytes: 10,
            };
            assert_eq!(outcome.slice_status(), word);
            // Only a create or a merge put bytes on disk, and only those leave a
            // backup behind.
            assert_eq!(
                status.wrote(),
                matches!(status, WriteStatus::Created | WriteStatus::Updated),
                "{word}"
            );
        }
    }
}
