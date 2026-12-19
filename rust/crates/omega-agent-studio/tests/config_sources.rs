//! The config-source test: for every client in the inventory, which file holds
//! its config, which code reads it, which code writes it, and whether the
//! reader and the writer agree. Where they disagree, the disagreement IS the
//! defect — that is how the cline path bug was found (the tool writes
//! `~/.cline/cline_mcp_settings.json` while the client resolves
//! `CLINE_MCP_SETTINGS_PATH` → `CLINE_DATA_DIR/settings/…` →
//! `<CLINE_DIR|~/.cline>/data/settings/…`).
//!
//! The operator's instruction this test answers: *"the config test that i said
//! should be done by getting all the config related sourcefiles are not even
//! started yet"* — and the research it is derived from:
//! `rust/verify/research/CONFIG-CONSUMERS.md` ("getting all the source file
//! that influence and utilize the configs of each supported software and use
//! them for test integration").
//!
//! The registry is `rust/configs/config-consumers.json`: one row per client,
//! the reader side in data rather than prose. The writer side is the live
//! inventory (`omega_settings` software entries), read here at run time, so
//! the two can only drift apart by failing a test below — a path fix has to
//! move the inventory row and the registry row together, and a disagreement
//! that is not named as a defect cannot hide.
//!
//! The checkout rows carry the reader files as recorded from the vendored
//! sources (`.oss-src/`, `repos-src/` — both gitignored, both absent from the
//! build box). When a checkout is present on the disk the test runs on, the
//! recorded files are re-verified against it and the reader marker must
//! appear in them; when it is absent, the record is still asserted complete —
//! never silently skipped, which is the fixture suite's own rule.

use omega_settings::json::{self, Json};
use omega_settings::settings::SoftwareTarget;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The registry, embedded so the test is hermetic on the build box.
const REGISTRY: &str = include_str!("../../../configs/config-consumers.json");

/// One row of the registry.
struct Row {
    slug: String,
    config_file: String,
    writer_code: String,
    reader_kind: String,
    reader_checkout: String,
    reader_files: Vec<String>,
    reader_marker: String,
    reader_resolved: String,
    agreement: String,
    defect: String,
    notes: String,
}

impl Row {
    fn field_str(row: &Json, name: &str) -> String {
        row.get(name)
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_string()
    }
}

/// Parses the registry and asserts its shape: every row carries every field,
/// a duplicate slug is a failure here rather than a confusing assertion
/// downstream.
fn registry() -> Vec<Row> {
    let document = json::parse(REGISTRY.as_bytes()).expect("the registry must parse");
    let clients = document
        .get("clients")
        .and_then(|value| match value {
            Json::Array(items) => Some(items),
            _ => None,
        })
        .expect("the registry must carry a clients array");
    let mut rows: Vec<Row> = Vec::with_capacity(clients.len());
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for entry in clients {
        let slug = Row::field_str(entry, "slug");
        assert!(
            !slug.is_empty(),
            "a registry row with no slug names no client"
        );
        assert!(
            seen.insert(slug.clone()),
            "duplicate registry row for {slug}: a client has one config file, one reader and one writer"
        );
        let reader_files = entry
            .get("reader_files")
            .and_then(|value| match value {
                Json::Array(items) => Some(items),
                _ => None,
            })
            .map(|items| {
                items
                    .iter()
                    .map(|item| item.as_str().unwrap_or_default().to_string())
                    .collect()
            })
            .unwrap_or_default();
        rows.push(Row {
            slug,
            config_file: Row::field_str(entry, "config_file"),
            writer_code: Row::field_str(entry, "writer_code"),
            reader_kind: Row::field_str(entry, "reader_kind"),
            reader_checkout: Row::field_str(entry, "reader_checkout"),
            reader_files,
            reader_marker: Row::field_str(entry, "reader_marker"),
            reader_resolved: Row::field_str(entry, "reader_resolved"),
            agreement: Row::field_str(entry, "agreement"),
            defect: Row::field_str(entry, "defect"),
            notes: Row::field_str(entry, "notes"),
        });
    }
    rows
}

/// The live writer side: the software inventory every writer reads.
fn inventory() -> Vec<SoftwareTarget> {
    omega_settings::defaults::defaults("/home/test").software
}

fn inventory_row<'a>(rows: &'a [SoftwareTarget], slug: &str) -> &'a SoftwareTarget {
    rows.iter()
        .find(|entry| entry.slug == slug)
        .unwrap_or_else(|| panic!("{slug} is in the registry but not in the inventory"))
}

/// The repo root as this test sees it: the crate manifest sits three levels
/// down (`rust/crates/omega-agent-studio`), and the vendored checkouts live
/// at the repo root (`.oss-src/`, `repos-src/`).
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("the manifest sits under rust/crates/")
        .to_path_buf()
}

/// Rule: every client the inventory carries has exactly one registry row, and
/// no registry row names a client the inventory does not carry. A silent skip
/// is a client nobody answers for.
#[test]
fn every_inventory_client_has_exactly_one_consumer_row() {
    let rows = registry();
    let targets = inventory();

    let inventory_slugs: BTreeSet<String> =
        targets.iter().map(|entry| entry.slug.clone()).collect();
    let registry_slugs: BTreeSet<String> = rows.iter().map(|row| row.slug.clone()).collect();

    if let Some(slug) = inventory_slugs.difference(&registry_slugs).next() {
        panic!(
            "{slug} is in the inventory but has no config-consumers row: \
             which file holds its config, which code reads it, nobody has answered"
        );
    }
    if let Some(slug) = registry_slugs.difference(&inventory_slugs).next() {
        panic!(
            "{slug} has a config-consumers row but is not in the inventory: \
             the registry and the inventory must describe the same client set"
        );
    }
    assert!(
        rows.len() >= 42,
        "the registry covers {} clients; the inventory is the researched set (42 at the time of writing) and a shrinking registry hides clients",
        rows.len()
    );
}

/// Rule: the registry's `agreement` must be consistent with what the writer
/// side actually does, and every disagreement must name the defect it is.
#[test]
fn every_agreement_is_consistent_with_the_inventory() {
    let rows = registry();
    let targets = inventory();

    for row in &rows {
        let entry = inventory_row(&targets, &row.slug);
        let path = entry.config_path_linux.trim();
        match row.agreement.as_str() {
            "agrees" => {
                assert!(
                    !path.is_empty(),
                    "{}: 'agrees' but the inventory carries no config path to agree with",
                    row.slug
                );
                assert!(
                    !row.notes.is_empty(),
                    "{}: 'agrees' with no citation — the agreement must name the evidence",
                    row.slug
                );
            }
            "disagrees" => {
                assert!(
                    !path.is_empty(),
                    "{}: 'disagrees' but the inventory carries no config path the reader could disagree with",
                    row.slug
                );
                assert!(
                    !row.defect.is_empty(),
                    "{}: reader and writer disagree and the row names no defect — a disagreement is the defect and must say what and where",
                    row.slug
                );
                assert!(
                    row.defect.contains("CONFIG-CONSUMERS.md")
                        || row.defect.contains(".ts")
                        || row.defect.contains(".go")
                        || row.defect.contains(".rs"),
                    "{}: the defect cites no source (CONFIG-CONSUMERS.md or a reader file): {defect}",
                    row.slug,
                    defect = row.defect
                );
            }
            "no-writer" => {
                let gui_or_absence =
                    matches!(entry.mcp_verdict.as_str(), "NONE" | "MARKETPLACE-GUI");
                assert!(
                    path.is_empty() || gui_or_absence,
                    "{}: 'no-writer' but the inventory carries the path {path} with verdict {}; the tool writes this client and the row must say where the reader is",
                    row.slug,
                    entry.mcp_verdict
                );
            }
            "unverified" => {
                assert!(
                    path.is_empty() || entry.mcp_verdict == "UNKNOWN",
                    "{}: 'unverified' but the inventory carries the established path {path} with verdict {}",
                    row.slug,
                    entry.mcp_verdict
                );
            }
            other => panic!(
                "{}: agreement {:?} is not one of agrees | disagrees | no-writer | unverified",
                row.slug, other
            ),
        }
        // The per-client answers the task asks for must exist for every row:
        // the file, the writer, where the reader resolves, and the evidence.
        assert!(
            !row.config_file.is_empty(),
            "{}: names no config file",
            row.slug
        );
        assert!(!row.writer_code.is_empty(), "{}: names no writer", row.slug);
        assert!(
            !row.reader_resolved.is_empty(),
            "{}: says where nothing resolves",
            row.slug
        );
        assert!(!row.notes.is_empty(), "{}: carries no citation", row.slug);
    }
}

/// Rule: the registry's `config_file` is the file the inventory's path names.
/// The reader-side row and the writer-side row must describe the same file,
/// or the agreement the row claims is about two different things.
#[test]
fn the_registry_names_the_file_the_inventory_writes() {
    let rows = registry();
    let targets = inventory();

    for row in &rows {
        if row.agreement != "agrees" && row.agreement != "disagrees" {
            continue;
        }
        let entry = inventory_row(&targets, &row.slug);
        let path = entry.config_path_linux.trim();
        assert!(!path.is_empty(), "{}: no config path to compare", row.slug);
        let written = path.rsplit('/').next().unwrap_or(path);
        assert_eq!(
            written, row.config_file,
            "{}: the inventory writes {path} (file {written:?}) but the registry's reader row names {:?} — the two rows describe different files",
            row.slug, row.config_file
        );
    }
}

/// The two dead paths, pinned. A config file written where no reader opens it
/// is the cheapest defect to fix and the most expensive to discover in the
/// field (CONFIG-CONSUMERS.md), so the row that records each one must keep
/// saying `disagrees` with the reader's real resolution in the defect text.
/// Fixing either writer is a row edit here plus the inventory edit — not a
/// silent deletion of the fact.
#[test]
fn the_two_dead_paths_are_pinned_as_defects() {
    let rows = registry();

    let cline = rows
        .iter()
        .find(|row| row.slug == "cline")
        .expect("the cline row");
    assert_eq!(
        cline.agreement, "disagrees",
        "cline: the tool writes ~/.cline/cline_mcp_settings.json and the client reads \
         CLINE_MCP_SETTINGS_PATH | <CLINE_DATA_DIR>/settings/ | <CLINE_DIR|~/.cline>/data/settings/ — \
         the row must keep recording the disagreement until the writer moves"
    );
    assert!(
        cline.defect.contains("data/settings"),
        "cline: the defect must name where the reader actually resolves (data/settings): {defect}",
        defect = cline.defect
    );

    let roo = rows
        .iter()
        .find(|row| row.slug == "roo-code")
        .expect("the roo-code row");
    assert_eq!(
        roo.agreement, "disagrees",
        "roo-code: the tool writes ~/.roo/mcp_settings.json and McpHub reads \
         <VS Code globalStorage>/settings/mcp_settings.json — no reader exists at the written path"
    );
    assert!(
        roo.defect.contains("globalStorage"),
        "roo-code: the defect must name where the reader actually resolves (globalStorage): {defect}",
        defect = roo.defect
    );
}

/// The checkout rows record the reader's source files. When the vendored
/// checkout is on the disk the test runs on, the record is re-verified: every
/// registered file exists and at least one carries the reader marker — the
/// symbol the agreement rests on. When it is not (the build box, where the
/// checkouts are gitignored and never synced), the record must still be
/// complete: checkout, files and marker all present, so the answer to "which
/// code reads it" survives the sync even where it cannot be re-read.
#[test]
fn checkout_rows_record_their_reader_or_verify_it() {
    let rows = registry();
    let root = repo_root();

    for row in &rows {
        if row.reader_kind != "checkout" {
            continue;
        }
        assert!(
            !row.reader_checkout.is_empty(),
            "{}: a checkout row names no checkout",
            row.slug
        );
        assert!(
            !row.reader_files.is_empty(),
            "{}: a checkout row names no reader files",
            row.slug
        );
        assert!(
            !row.reader_marker.is_empty(),
            "{}: a checkout row names no reader marker — the symbol the agreement rests on",
            row.slug
        );

        let checkout = root.join(&row.reader_checkout);
        if !checkout.is_dir() {
            // The build box, where the checkouts are gitignored and never
            // synced: the record is the answer, so the record must carry its
            // own evidence — the research citation the files were read from.
            let cited = row.notes.contains("rust/docs/software/")
                || row.notes.contains("CONFIG-CONSUMERS")
                || row.notes.contains("software.40")
                || row.notes.contains("PLUGIN-MCP-SURFACE");
            assert!(
                cited,
                "{}: the checkout is not on this disk and the row cites no research \
                 document for the files it records: {notes}",
                row.slug,
                notes = row.notes
            );
            continue;
        }
        let mut marker_found = false;
        for file in &row.reader_files {
            let path = checkout.join(file);
            assert!(
                path.is_file(),
                "{}: the registered reader file {file} does not exist under {}: \
                 the checkout moved or the row is stale",
                row.slug,
                row.reader_checkout
            );
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("{}: cannot read {file}: {error}", row.slug));
            if text.contains(&row.reader_marker) {
                marker_found = true;
            }
        }
        assert!(
            marker_found,
            "{}: none of the registered reader files carries the marker {:?} — \
             the reader the agreement rests on is not where the row says it is",
            row.slug, row.reader_marker
        );
    }
}

/// The doc rows are doc-cited, and a doc citation that names nothing is not a
/// citation. Every doc row's notes must point at a research document.
#[test]
fn doc_rows_carry_their_citation() {
    let rows = registry();
    for row in &rows {
        if row.reader_kind != "doc" {
            continue;
        }
        let cited = row.notes.contains("rust/docs/software/")
            || row.notes.contains("CONFIG-CONSUMERS")
            || row.notes.contains("software.40")
            || row.notes.contains("PLUGIN-MCP-SURFACE");
        assert!(
            cited,
            "{}: a doc-cited row whose notes name no research document: {notes}",
            row.slug,
            notes = row.notes
        );
    }
}
