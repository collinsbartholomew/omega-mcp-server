//! avante.nvim and codecompanion.nvim — the user's Neovim Lua config, where
//! the tool appends a managed comment block and never rewrites.
//!
//! # The contract
//!
//! The contract's table names both plugins in one row: "the user's Neovim Lua
//! config — **append a managed block, never rewrite** — same pattern as the
//! crushrc writer; Lua is not JSON." One module serves both because the
//! mechanism is one: a comment-delimited managed region, line surgery only,
//! every other line copied out verbatim.
//!
//! The inventory ships both entries with **no path** (configuration is a
//! `require("avante").setup{…}` / `require("codecompanion").setup{…}` call in
//! the user's Lua config, not a dedicated file) and both with their MCP
//! surface **unrecorded** (`PLUGIN-MCP-SURFACE.md` §31/§32: ACP is documented,
//! MCP is not; `WRITABLE-SURFACE.md` Section D item 11). So:
//!
//! * the uniform `write` **refuses** — the inventory carries no Lua config
//!   path, and `~/.config/nvim/init.lua` would be a guess (write discipline:
//!   a client the inventory does not carry refuses rather than writing to a
//!   guessed path);
//! * [`write_avante`] / [`write_codecompanion`] take the operator's config
//!   file explicitly and append a managed block that carries the **exact
//!   omega spec to paste** into their `setup{}` call. The block is inert —
//!   every line is a Lua comment — because neither plugin's MCP surface is
//!   established, and a block that pretended to register would be a guess
//!   dressed as a write. This is the GUI-cluster discipline (WRITABLE-SURFACE
//!   Section A: "producing the exact entry to paste") applied to an
//!   unrecorded file surface.
//!
//! # Hazards honoured
//!
//! * **Append a managed block, never rewrite**: the block is replaced between
//!   its markers or appended at the end; every other line is untouched, and
//!   the file is never parsed — Lua is not JSON and no parser is imitated.
//! * **Idempotence**: the same desired state renders the same block, so a
//!   second install replaces the block with itself and reports already-
//!   present.
//! * `<path>.bak` beside every write, through the same harness every other
//!   client uses.

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{ConfigFormat, Descriptor, Platform, Refusal, RefusalCode, Scope};
use crate::writers::harness::{self, Results};
use crate::writers::render::{Desired, ServerSpec};

/// The inventory slug for avante.nvim.
pub const SLUG_AVANTE: &str = "avantenvim";

/// The inventory slug for codecompanion.nvim.
pub const SLUG_CODECOMPANION: &str = "codecompanionnvim";

/// The markers of the managed block, per client. Lua comments, so the block
/// is inert in any Lua state.
fn markers(client: &str) -> (String, String) {
    (
        format!("-- OMEGA:BEGIN {client}"),
        format!("-- OMEGA:END {client}"),
    )
}

/// One server's spec as the commented Lua table the operator pastes.
fn lua_spec_lines(server: &ServerSpec) -> Vec<String> {
    let mut lines = vec![format!("--   {} = {{", lua_ident(&server.name))];
    lines.push(format!("--     command = {},", lua_string(&server.command)));
    if !server.args.is_empty() {
        let args: Vec<String> = server.args.iter().map(|a| lua_string(a)).collect();
        lines.push(format!("--     args = {{ {} }},", args.join(", ")));
    }
    if !server.env.is_empty() {
        lines.push("--     env = {".to_string());
        for (key, value) in &server.env {
            lines.push(format!(
                "--       {} = {},",
                lua_ident(key),
                lua_string(value)
            ));
        }
        lines.push("--     },".to_string());
    }
    lines.push("--   },".to_string());
    lines
}

/// A Lua identifier, or a quoted string when the name is not one.
fn lua_ident(name: &str) -> String {
    if !name.is_empty()
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        name.to_string()
    } else {
        lua_string(name)
    }
}

/// A Lua string literal.
fn lua_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// The uniform entry point: refuses, because the inventory carries no Lua
/// config path and a guessed one is a write into a file nobody established.
pub fn write(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    scope: &Scope,
    desired: &Desired,
    logger: &Logger,
) -> Result<Results, String> {
    let d = Descriptor::resolve(entry, home, platform);
    Ok(vec![harness::refused(
        &d,
        Refusal {
            code: RefusalCode::NoPathOnPlatform,
            reason: format!(
                "{}: the inventory carries no Lua config path — configuration is a \
                 require(\"{}\").setup{{…}} call in the user's Neovim config, and the MCP \
                 surface is unrecorded (PLUGIN-MCP-SURFACE.md §31/§32). Refusing to guess \
                 ~/.config/nvim/init.lua; pass the operator's config file to \
                 write_avante/write_codecompanion",
                d.name,
                if d.slug == SLUG_CODECOMPANION {
                    "codecompanion"
                } else {
                    "avante"
                }
            ),
        },
    )])
}

/// The managed block for one Neovim client, at the operator's config file.
fn write_for(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    client_name: &str,
    setup_call: &str,
    lua_config: &str,
    desired: &Desired,
    logger: &Logger,
) -> Result<Results, String> {
    let mut d = Descriptor::resolve(entry, home, platform);
    // The comment-delimited block mechanism is `ConfigFormat::ShellRc`'s —
    // line surgery between markers, every other line verbatim. Lua is not
    // shell, and the format says so nowhere; the mechanism is what is shared,
    // and `with_format` exists for exactly this override.
    d = d.with_format(ConfigFormat::ShellRc);
    d.path = lua_config.to_string();
    d.raw_path = lua_config.to_string();
    // The inventory carries no path for this client, which is what the
    // descriptor refuses on: the caller has now supplied the operator's own
    // file, so that refusal no longer describes the write and must not veto
    // it.
    d.refusal = None;

    let (begin, end) = markers(client_name);
    let mut body: Vec<String> = vec![
        format!("-- managed by omega-auto-services; edits inside are overwritten"),
        format!("-- The omega MCP bridge registration for {client_name}."),
    ];
    body.push(format!(
        "-- This client's MCP surface is not recorded in the research \
         (PLUGIN-MCP-SURFACE.md: ACP is documented, MCP is not), so this block carries the \
         exact spec to paste into your {setup_call} call rather than a registration the \
         client reads. Every line in this block is a Lua comment."
    ));
    body.push(String::new());
    for server in &desired.servers {
        body.extend(lua_spec_lines(server));
    }
    let names: Vec<String> = desired
        .servers
        .iter()
        .map(|s| s.name.clone())
        .chain(desired.owned_mcp_names.iter().cloned())
        .collect();

    let text = {
        let mut t = String::new();
        t.push_str(&begin);
        t.push('\n');
        for line in &body {
            t.push_str(line);
            t.push('\n');
        }
        t.push_str(&end);
        t.push('\n');
        t
    };
    let patch = crate::writers::merge::SectionPatch {
        key: String::new(),
        owned: Vec::new(),
        entries: names
            .iter()
            .map(|name| crate::writers::merge::Named {
                name: name.clone(),
                text: String::new(),
            })
            .collect(),
        fresh: String::new(),
        block: Some(crate::writers::merge::DelimitedBlock { begin, end, text }),
    };
    Ok(vec![harness::write_patches(
        &d,
        &[patch],
        &[],
        &Scope::User,
        logger,
    )?])
}

/// Appends (or replaces in place) the managed block in the operator's avante.nvim
/// Lua config. The path is the caller's: the inventory carries none.
pub fn write_avante(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    lua_config: &str,
    desired: &Desired,
    logger: &Logger,
) -> Result<Results, String> {
    write_for(
        entry,
        home,
        platform,
        "avante.nvim",
        "require(\"avante\").setup{}",
        lua_config,
        desired,
        logger,
    )
}

/// Appends (or replaces in place) the managed block in the operator's
/// codecompanion.nvim Lua config. The path is the caller's: the inventory
/// carries none.
pub fn write_codecompanion(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    lua_config: &str,
    desired: &Desired,
    logger: &Logger,
) -> Result<Results, String> {
    write_for(
        entry,
        home,
        platform,
        "codecompanion.nvim",
        "require(\"codecompanion\").setup{}",
        lua_config,
        desired,
        logger,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::harness::testutil::{self, quiet};
    use std::fs;

    #[test]
    fn the_uniform_write_refuses_rather_than_guessing_a_lua_path() {
        let dir = tempfile::tempdir().unwrap();
        for slug in [SLUG_AVANTE, SLUG_CODECOMPANION] {
            let entry = testutil::entry(slug, "lua", "", "", "");
            let outcomes = write(
                &entry,
                dir.path().to_str().unwrap(),
                Platform::Linux,
                &Scope::User,
                &testutil::desired("/usr/bin/omega"),
                &quiet(),
            )
            .unwrap();
            assert_eq!(
                outcomes[0].status,
                crate::writers::WriteStatus::Refused,
                "{slug}"
            );
            let refusal = outcomes[0].refused.as_ref().expect("a refusal names why");
            assert!(
                refusal.reason.contains("no Lua config path"),
                "{slug}: {}",
                refusal.reason
            );
            assert!(!dir.path().join(".config").exists());
        }
    }

    #[test]
    fn the_block_is_appended_never_a_rewrite_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let lua = home.join("init.lua");
        let original =
            "require(\"avante\").setup({\n  providers = {}\n})\n-- the operator's own line\n";
        fs::write(&lua, original).unwrap();
        let entry = testutil::entry(SLUG_AVANTE, "lua", "", "", "");

        let first = write_avante(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            lua.to_str().unwrap(),
            &testutil::desired("/usr/bin/omega-auto-services"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(
            first[0].status,
            crate::writers::WriteStatus::Updated,
            "{}",
            first[0].summary()
        );
        let written = fs::read_to_string(&lua).unwrap();
        // Every original line survives, byte-for-byte, above the block.
        assert!(written.starts_with(original), "{written}");
        assert!(written.contains("-- OMEGA:BEGIN avante.nvim"), "{written}");
        assert!(written.contains("-- OMEGA:END avante.nvim"), "{written}");
        // The exact spec to paste, with the omega bridge registration.
        assert!(
            written.contains("--     command = \"/usr/bin/omega-auto-services\","),
            "{written}"
        );
        assert!(
            written.contains("--     args = { \"bridge\", \"mcp\" },"),
            "{written}"
        );
        // The block is inert: no non-comment line inside the markers.
        let block: Vec<&str> = written
            .split("-- OMEGA:BEGIN avante.nvim")
            .nth(1)
            .expect("block present")
            .split("-- OMEGA:END avante.nvim")
            .next()
            .expect("markers pair")
            .lines()
            .collect();
        assert!(
            block
                .iter()
                .all(|l| l.trim().is_empty() || l.trim_start().starts_with("--")),
            "a non-comment line inside the managed block: {block:?}"
        );
        // The backup holds exactly what was on disk.
        assert_eq!(
            fs::read_to_string(format!("{}.bak", lua.display())).unwrap(),
            original
        );

        // Already-present: the same desired state replaces the block with
        // itself and changes nothing.
        let second = write_avante(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            lua.to_str().unwrap(),
            &testutil::desired("/usr/bin/omega-auto-services"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(
            second[0].status,
            crate::writers::WriteStatus::Unchanged,
            "{}",
            second[0].summary()
        );
        assert_eq!(fs::read_to_string(&lua).unwrap(), written);
    }

    #[test]
    fn a_fresh_config_gets_the_block_and_codecompanion_gets_its_own_markers() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let lua = home.join("init.lua");
        fs::write(&lua, "").unwrap();
        let entry_a = testutil::entry(SLUG_AVANTE, "lua", "", "", "");
        let entry_c = testutil::entry(SLUG_CODECOMPANION, "lua", "", "", "");

        let outcomes = write_avante(
            &entry_a,
            home.to_str().unwrap(),
            Platform::Linux,
            lua.to_str().unwrap(),
            &testutil::desired("/usr/bin/omega"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(outcomes[0].status, crate::writers::WriteStatus::Updated);

        let outcomes = write_codecompanion(
            &entry_c,
            home.to_str().unwrap(),
            Platform::Linux,
            lua.to_str().unwrap(),
            &testutil::desired("/usr/bin/omega"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(outcomes[0].status, crate::writers::WriteStatus::Updated);
        let written = fs::read_to_string(&lua).unwrap();
        // Both clients' blocks coexist; neither rewrites the other's region.
        assert!(written.contains("-- OMEGA:BEGIN avante.nvim"), "{written}");
        assert!(
            written.contains("-- OMEGA:BEGIN codecompanion.nvim"),
            "{written}"
        );
        assert!(
            written.contains("require(\"codecompanion\").setup{}"),
            "{written}"
        );
    }
}
