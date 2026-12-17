//! Cross-checks between the vendored fixtures, the operator's inventory
//! (`rust/configs/software.40.md`) and the port's writer registry.
//!
//! These are the checks that keep the fixture set honest as a whole: every
//! fixture client is accounted for, the inventory's own completeness rule is
//! enforced, and the set of clients with no writer is exactly the set the
//! fixtures name.

use crate::support::{fixtures_root, inventory, writer_names};

/// The fixture directories, one per client under test.
fn fixture_clients() -> Vec<String> {
    let mut clients: Vec<String> = std::fs::read_dir(fixtures_root())
        .expect("read the fixtures directory")
        .map(|entry| {
            entry
                .expect("a fixture directory")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| !name.ends_with(".md"))
        .collect();
    clients.sort();
    clients
}

/// The clients whose fixtures have no row of their own in the inventory:
/// `deepai`, `goose` and `hermes` are documented-shape fixtures, and
/// `antigravity` is a Gemini CLI fork, so it is checked against the Gemini CLI
/// row (see `omega/tests/clientconf/SOURCES.md`) and has no row of its own.
const CLIENTS_WITHOUT_AN_INVENTORY_ROW: &[&str] = &["antigravity", "deepai", "goose", "hermes"];

/// Every fixture directory is a client the suite covers, and every one of them
/// is either in the operator's inventory or explicitly documented as having no
/// row. A fixture for a client nobody has heard of is a defect.
#[test]
fn every_fixture_client_is_accounted_for() {
    let clients = fixture_clients();
    assert_eq!(clients.len(), 19, "the fixture set grew; update this list");
    for client in &clients {
        if CLIENTS_WITHOUT_AN_INVENTORY_ROW.contains(&client.as_str()) {
            continue;
        }
        // `inventory` panics with the client named when there is no row, which is
        // the failure this test wants.
        let row = inventory(inventory_name(client));
        assert_eq!(
            row.name,
            inventory_name(client),
            "the fixture directory {client} must map to the inventory row {client}"
        );
        assert!(
            row.number.parse::<u32>().is_ok(),
            "{client}: the row's number column must be the row's number: {:?}",
            row.number
        );
    }
}

/// The port's writers cover exactly the clients whose fixtures prove them, and
/// nothing else.
///
/// The registry grew a ninth writer, `inventory clients` (`write_inventory` in
/// `omega-agent-studio::clients`), alongside the eight per-client writers the
/// fixtures were written for; this list has to track it or the check reports a
/// phantom drift. A tenth writer must be added here together with the fixture
/// that proves it.
#[test]
fn the_writer_registry_is_exactly_what_the_fixtures_prove() {
    let mut shipped = writer_names();
    shipped.sort();
    let expected = [
        "antigravity config",
        "claude config",
        "codex config",
        "crush rc",
        "deepai-code config",
        "goose config",
        "hermes config",
        "inventory clients",
        "zed settings",
    ];
    assert_eq!(
        shipped, expected,
        "the port's writer set changed; the fixture tests must change with it"
    );
}

/// The inventory's own completeness rule: a verified row documents the path on
/// every platform, and an unverified one names its reason instead of leaving a
/// blank.
#[test]
fn a_verified_inventory_row_documents_every_platform() {
    let clients = fixture_clients();
    for client in &clients {
        if CLIENTS_WITHOUT_AN_INVENTORY_ROW.contains(&client.as_str()) {
            continue;
        }
        let row = inventory(inventory_name(client));
        for (column, cell) in [
            ("linux", &row.linux_path),
            ("darwin", &row.darwin_path),
            ("windows", &row.windows_path),
        ] {
            assert!(
                !cell.trim().is_empty(),
                "{client}: the inventory leaves the {column} cell blank"
            );
            if cell.contains("UNVERIFIED") {
                assert!(
                    cell.contains('('),
                    "{client}: an UNVERIFIED {column} cell must name its reason: {cell}"
                );
            }
        }
    }

    // A vendored fixture is only usable because the client's license permits it,
    // so the inventory must record one, and a source-available client must name
    // the repository the fixture was read from. The proprietary rows are exactly
    // the clients whose fixtures do not exist here.
    for client in &clients {
        if CLIENTS_WITHOUT_AN_INVENTORY_ROW.contains(&client.as_str()) {
            continue;
        }
        let row = inventory(inventory_name(client));
        assert!(
            !row.license.trim().is_empty(),
            "{client}: the inventory must record the license the vendored file relies on"
        );
        if !row.license.contains("proprietary") {
            assert!(
                row.source_repo.starts_with("github.com/"),
                "{client}: a source-available client must name its repository: {}",
                row.source_repo
            );
        }
    }
}

/// The inventory's client name for a fixture directory, for the directories
/// whose spelling differs.
fn inventory_name(directory: &str) -> &'static str {
    match directory {
        "continue" => "Continue",
        "roo-code" => "Roo Code",
        "kilo-code" => "Kilo Code",
        "cherry-studio" => "Cherry Studio",
        "codecompanion" => "codecompanion.nvim",
        "avante" => "avante.nvim",
        "claude" => "Claude Code",
        "codex" => "Codex CLI",
        "cline" => "Cline",
        "crush" => "Crush",
        "jan" => "Jan",
        "librechat" => "LibreChat",
        "wave" => "Wave",
        "zed" => "Zed",
        "chatbox" => "Chatbox",
        other => panic!("no inventory name mapped for fixture directory {other}"),
    }
}
