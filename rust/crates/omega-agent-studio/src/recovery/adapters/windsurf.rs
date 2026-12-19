//! windsurf.rs — the Windsurf recovery adapter.
//!
//! Windsurf is a VS Code fork whose documentation host now serves the successor
//! (Devin), so the file layout below is cited from the pages that still name
//! Windsurf's own paths: `rust/docs/software/windsurf/behaviours.md:25,41-42`
//! (channel-dependent `~/.codeium/<channel>/`), `:35` (a malformed or absent
//! config is *not documented as an error state*) and `:58` (checkpoints are
//! local, separate from git, and "Reverts are currently irreversible").
//!
//! Windsurf sits on both sides of the operator's two-vocabulary line, which is
//! why this file is careful about which is which. It is **account-gated** —
//! "no documented Windsurf file that holds a model provider's base URL and key
//! — the account is the provider" (`behaviours.md:90-98`) — so its plan-gated
//! conditions (the daily/weekly quota that replaced credits in March 2026,
//! `:67-68`; a model that is not free for the plan, `:69`;
//! `CLI access is disabled for this user`, `status-codes.md:57`; the Analytics
//! API's `Invalid service key`/`Insufficient permissions`, `:40-41`) are
//! **provider hard blocks**: the operator changes something outside the tool.
//! They are named in [`HARD_BLOCKS`] and never reported as a client crash. What
//! looks like a limit and is not is deliberately kept out of that table:
//! capacity throttling and the Analytics API's `429` clear themselves
//! (`:27,51`), so benching either would bench an account for a wait and would
//! let a plan gate masquerade as a rate limit.
//!
//! The **software** vocabulary is this client's own runtime: a corrupt
//! `mcp_config.json`, a corrupt `state.vscdb` — the fork's own SQLite store —
//! registration entries whose stdio command or `serverUrl` will not resolve,
//! and a worktree silently deleted with its conversation. Rule 52 governs the
//! `state.vscdb` arm: a session database is irreversible state, so it stays
//! **user-toggled** — snapshot, report, never rebuild from rows. The tool's own
//! writer refuses to choose a channel when several exist
//! (`writers/windsurf.rs`); the read side here does the same, because a repair
//! that follows the wrong channel writes a file nobody reads.

use crate::recovery::adapters::{Adapter, Artifact, Shape, home_path};
use crate::recovery::registry::FailureClass;

/// Windsurf's channel-dependent home under `~/.codeium/`.
///
/// The docs are explicit that the release channel changes every home path and
/// that a writer "must not hardcode `~/.codeium/windsurf/`"
/// (`behaviours.md:25,42`), so the segment is a parameter and never a literal.
/// An empty home resolves to nothing rather than to a relative path in the
/// working directory (rule 54), which is [`home_path`]'s own contract.
pub fn windsurf_home(home: &str, channel: &str) -> String {
    home_path(home, &format!(".codeium/{channel}"))
}

/// Windsurf: the channel-scoped MCP file, the fork's SQLite state store, and
/// the worktree store the client garbage-collects on its own.
///
/// The three artifacts are gated on their own path, so a channel directory that
/// is not on disk is skipped rather than invented; `state.vscdb`'s location is
/// **derived** from the fork's layout under the config root the corpus records,
/// not documented, and a wrong derivation therefore yields "not found" rather
/// than a false all-clear — which is why the derivation is named in the report
/// and not silently trusted.
pub fn windsurf(home: &str) -> Adapter {
    let windsurf_dir = windsurf_home(home, "windsurf");
    Adapter {
        slug: "windsurf",
        display: "Windsurf",
        artifacts: vec![
            Artifact {
                id: "mcp",
                path: home_path(&windsurf_dir, "mcp_config.json"),
                shape: Shape::Json,
                gate_installed: true,
                // The documented registration map, and the remote arm's key is
                // `serverUrl`, not `url` (behaviours.md:41-42;
                // verify/research/PLUGIN-MCP-SURFACE.md §9).
                mcp_entry_key: Some("mcpServers"),
                ..Artifact::bare()
            },
            Artifact {
                // The fork's own SQLite state store. A wrong header, a failed
                // integrity check or a held lock is how a fork of this family fails
                // to start, and rule 52 keeps it user-toggled: the tool snapshots
                // and reports, and never rebuilds a store from rows.
                id: "state-db",
                path: home_path(&windsurf_dir, "User/globalStorage/state.vscdb"),
                shape: Shape::Sqlite,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // `~/.windsurf/worktrees/<repo_name>` — the one Windsurf path in the
                // corpus that is *not* under `~/.codeium/`, which is itself a
                // contradiction the docs never resolve. Each workspace keeps up to
                // 20, cleaned up oldest-accessed-first, and "if you manually delete
                // a Cascade conversation, Devin Desktop will automatically delete
                // the associated worktree" (behaviours.md:55) — so the client
                // destroys its own evidence and no retention window is documented,
                // which is why this arm has no age predicate and reports instead.
                id: "worktrees",
                path: home_path(home, ".windsurf/worktrees"),
                shape: Shape::Json,
                gate_installed: false,
                irreversible: true,
                ..Artifact::bare()
            },
        ],
        self_heals: vec![],
        degrades_silently: vec![
            FailureClass::StateLoss,
            FailureClass::SchemaDrift,
            FailureClass::TrustApprovalLoss,
        ],
        fatal: vec![FailureClass::SessionDbCorrupt],
        unresearched: false,
    }
}

/// Which side of the operator's standing line a condition is written in.
///
/// The two never mix. A [`Vocabulary::Provider`] block means the account cannot
/// serve the model until the operator changes something outside the tool; a
/// [`Vocabulary::Software`] block means the client's own runtime is broken. The
/// verb differs with the vocabulary: a provider block is never benched and
/// never reported as a crash, and a software block is never reported as though
/// the operator needed to buy something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vocabulary {
    /// Status codes: subscription, plan, spend limit, revoked key.
    Provider,
    /// Runtime blocks, crashes, errors.
    Software,
}

/// One condition Windsurf documents that the tool cannot clear on its own,
/// with the exact action and the exact destination (rule 51: the surface names
/// the route out, not a failure with none).
///
/// `class` is `None` where the fourteen declared classes do not name the
/// condition — which is a gap in the registry, not a licence to file it under
/// the nearest neighbour. Filing `CLI access is disabled` as
/// `CREDENTIAL-INVALID`, for instance, would report a good key as a bad one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HardBlock {
    pub vocabulary: Vocabulary,
    pub class: Option<FailureClass>,
    /// The condition, in the docs' own words where they have any.
    pub condition: &'static str,
    /// The exact action the operator takes.
    pub action: &'static str,
    /// The exact destination they take it at.
    pub destination: &'static str,
}

/// Every Windsurf condition that is a hard block, in the two vocabularies.
///
/// What is deliberately **absent** from this table: capacity throttling
/// ("We're subject to rate limits and unfortunately sometimes hit capacity for
/// the premium models we work with", `status-codes.md:27`) and the Enterprise
/// Analytics API's `429 Too Many Requests` (`:51`). Both clear themselves — the
/// vendor's own framing is capacity, and the API's documented remedies are wait,
/// back off, batch, or ask support — so putting them here would bench an
/// account for a condition a five-second wait clears, and would let a plan gate
/// masquerade as a rate limit.
pub const HARD_BLOCKS: &[HardBlock] = &[
    // ---------------------------------------------------------------- provider
    HardBlock {
        vocabulary: Vocabulary::Provider,
        class: Some(FailureClass::ProviderQuotaExhausted),
        condition: "The plan's included usage allowance is spent: the daily and \
                    weekly quota that replaced the credit system in March 2026 \
                    (behaviours.md:67-68).",
        action: "Turn on extra usage — \"Quota limits never limit your extra \
                usage, just the built-in allowance from your plan\" \
                (status-codes.md:29) — or wait for the reset, or change plan.",
        destination: "the usage meter in Devin Desktop, or the plan page \
                      (docs.windsurf.com/windsurf/accounts/quota).",
    },
    HardBlock {
        vocabulary: Vocabulary::Provider,
        class: Some(FailureClass::ProviderQuotaExhausted),
        condition: "The chosen model is not free for this plan — \"Which models \
                    are free, and for how long, depends on your plan and \
                    current promotions\" (behaviours.md:69).",
        action: "Pick a model the plan includes, or change plan.",
        destination: "the model selection menu below the Cascade conversation \
                      input box (behaviours.md:88), and the plan page.",
    },
    HardBlock {
        vocabulary: Vocabulary::Provider,
        class: None,
        condition: "BYOK is advertised in the docs index but the page that \
                    states how a key is added no longer serves that content \
                    (behaviours.md:87), so no documented Windsurf file holds a \
                    provider base URL and key.",
        action: "Add the key on the account's models page; there is no \
                documented file to write and none was invented.",
        destination: "the Windsurf AI Models page \
                      (docs.windsurf.com/windsurf/models — now serving the \
                      successor's model list; a named gap, not a route out).",
    },
    HardBlock {
        vocabulary: Vocabulary::Provider,
        class: None,
        condition: "\"CLI access is disabled for this user - ask your admin for \
                    access\" (status-codes.md:57): a per-user setting that \
                    takes precedence over the team default.",
        action: "Ask the admin to enable CLI access for this user.",
        destination: "the SCIM attribute `cliActive`, or the Team Members \
                      dashboard (windsurf.com/team/members) and the Devin CLI \
                      Team Settings page (windsurf.com/team/cli-settings).",
    },
    HardBlock {
        vocabulary: Vocabulary::Provider,
        class: Some(FailureClass::CredentialInvalid),
        condition: "\"Invalid service key\" — \"The provided service key is not \
                    valid or has been revoked.\" (status-codes.md:40).",
        action: "Verify the key, check whether it was revoked, and generate a \
                new one. The tool never writes, copies or blanks a credential.",
        destination: "team settings, where the Analytics API's service keys \
                      live.",
    },
    HardBlock {
        vocabulary: Vocabulary::Provider,
        class: Some(FailureClass::CredentialInvalid),
        condition: "\"Insufficient permissions\" — \"The service key doesn't \
                    have the required permissions for the endpoint you're \
                    calling.\" (status-codes.md:41).",
        action: "Update the key's permissions in team settings. The key is \
                valid; the scope is the wall.",
        destination: "team settings (the service-key permissions page).",
    },
    // ---------------------------------------------------------------- software
    HardBlock {
        vocabulary: Vocabulary::Software,
        class: Some(FailureClass::ConfigCorrupt),
        condition: "`~/.codeium/<channel>/mcp_config.json` does not parse, and \
                    Windsurf documents no parse-failure behaviour for it — \
                    \"not documented as an error state\" (behaviours.md:35).",
        action: "Quit Windsurf, move the file aside yourself and replace it with \
                `{\"mcpServers\":{}}`, then re-add each server. The tool did \
                not restore a backup: no backup set is documented for this \
                file, and a guess plus a write is data loss.",
        destination: "the file itself, in the channel directory the install \
                      uses (`windsurf`, `windsurf-next` or \
                      `windsurf-insiders`).",
    },
    HardBlock {
        vocabulary: Vocabulary::Software,
        class: None,
        condition: "More than one channel directory exists under `~/.codeium/`, \
                    and only one of them is read by the running client \
                    (behaviours.md:25,42).",
        action: "Name the channel so one destination is chosen; never let a \
                write fall on a file nobody reads.",
        destination: "the `OMEGA_WINDSURF_CHANNEL` disambiguator (stable | next \
                      | insiders) — the tool's own variable, the same one \
                      `writers/windsurf.rs` refuses on.",
    },
    HardBlock {
        vocabulary: Vocabulary::Software,
        class: None,
        condition: "An org policy value is set — the Windows registry root \
                    `Software\\Policies\\Windsurf\\Devin` (legacy root \
                    `Software\\Policies\\Windsurf\\Windsurf`) or the \
                    macOS/Linux policy files — and \"when a policy value is \
                    set, it overrides the … setting configured at any level \
                    (default, user, and workspace)\" (behaviours.md:34).",
        action: "Change it at the org layer. A local edit is overridden on the \
                next launch, so the tool never writes a policy key.",
        destination: "the registry root `Software\\Policies\\Windsurf\\Devin`; \
                      system workflows under `/etc/devin/workflows/` (legacy \
                      `/etc/windsurf/workflows/`) are read-only for end users \
                      (behaviours.md:32).",
    },
    HardBlock {
        vocabulary: Vocabulary::Software,
        class: Some(FailureClass::SessionDbCorrupt),
        condition: "`state.vscdb` — the fork's own SQLite state store — has a \
                    wrong header, fails an integrity check, or is held. This is \
                    the classic way a fork of this family fails to start.",
        action: "Quit the editor, move the file aside by hand and let the client \
                create a fresh one on the next launch; keep the copy until you \
                are sure it was not needed. The tool never rebuilds a store \
                from rows, because a session database is irreversible state.",
        destination: "`~/.codeium/<channel>/User/globalStorage/state.vscdb` — a \
                      path derived from the fork's layout under the config root \
                      the corpus records, not one the corpus documents.",
    },
    HardBlock {
        vocabulary: Vocabulary::Software,
        class: Some(FailureClass::StateLoss),
        condition: "\"Reverts are currently irreversible, so be careful!\" \
                    (messages.md:58) and checkpoints are stored locally, \
                    separate from git (behaviours.md:58).",
        action: "Treat a revert as one-way and keep the only reversible copy in \
                git. The tool never triggers a revert and never prunes a \
                checkpoint store.",
        destination: "the local checkpoint store (its path is not documented) \
                      and the repository's own git history.",
    },
    HardBlock {
        vocabulary: Vocabulary::Software,
        class: Some(FailureClass::StateLoss),
        condition: "\"if you manually delete a Cascade conversation, Devin \
                    Desktop will automatically delete the associated \
                    worktree\" (behaviours.md:55) — the client destroys its own \
                    evidence, and worktrees are collected oldest-accessed-first \
                    at 20 per workspace.",
        action: "Delete a conversation only when you accept losing its \
                worktree; the tool never deletes either, and never prunes a \
                store it did not create.",
        destination: "`~/.windsurf/worktrees/<repo_name>` — the one Windsurf \
                      path in the corpus that is not under `~/.codeium/`.",
    },
    // Three further documented limitations stop work but clear on an operator
    // edit rather than an account change, so they are named here rather than
    // carried as rows: a conversation cannot be moved between worktrees once a
    // session has started (behaviours.md:54); two Cascades editing one file
    // race, with no lock documented (:53); and a new worktree is not runnable
    // until a `post_setup_worktree` hook restores its env and dependencies
    // (:56). Each is a *user* toggle, which is why none is a hard block.
];

/// The sentence a report shows for one of this client's hard blocks.
///
/// The closing differs with the vocabulary, and that difference is the point:
/// a provider block's remedy is outside the tool entirely, so *none would
/// help*; a software block's remedy is an edit the operator makes by hand, so
/// the tool says only that it made none.
pub fn hard_block_action(block: &HardBlock) -> String {
    let (side, closing) = match block.vocabulary {
        Vocabulary::Provider => (
            "the account, not the client",
            "No configuration change was made and none would help.",
        ),
        Vocabulary::Software => (
            "the client's own runtime, not the account",
            "No configuration change was made.",
        ),
    };
    format!(
        "Operator action required — Windsurf: {condition} Exact action: {action} \
         Destination: {destination} This is a hard block in {side}: no wait clears \
         it, and nothing the tool can do clears it. {closing}",
        condition = block.condition,
        action = block.action,
        destination = block.destination,
        side = side,
        closing = closing,
    )
}

/// The per-client operator action for a class Windsurf exhibits, or `None` for
/// a class it cannot exhibit.
///
/// The four `None`s are deliberate and are the classes this client has no
/// artifact for: **no backup set is documented** (`STALE-BACKUP`), **no lock is
/// documented** (`LOCK-HELD` — the docs describe the *absence* of one, the
/// parallel-Cascade race), **no env surface is documented** for the editor
/// (`ENV-CONFIG-INVALID`), and **no relocation variable is documented**
/// (`PATH-RELOCATED` — the channel is a directory decision, not a variable).
/// Returning `None` rather than a generic sentence is what keeps a client from
/// appearing to have a destination it does not have.
pub fn operator_action(class: FailureClass) -> Option<String> {
    let text = match class {
        FailureClass::ConfigCorrupt => {
            "`~/.codeium/<channel>/mcp_config.json` does not parse, and \
             Windsurf documents no parse-failure behaviour for it \
             (behaviours.md:35). Exact action: quit Windsurf, move the file \
             aside yourself, replace it with `{\"mcpServers\":{}}` and re-add \
             each server. No backup was restored, because none is documented. \
             No configuration change was made."
        }
        FailureClass::PartialWrite => {
            "`~/.codeium/<channel>/mcp_config.json` is truncated, or a staging \
             file sits beside it. Windsurf documents no write-staging for this \
             file, so the tool did not sweep the sibling: it cannot tell a temp \
             the client is still writing from debris. Exact action: quit \
             Windsurf, then remove the leftover `.tmp`/`.new` sibling by hand. \
             No configuration change was made."
        }
        FailureClass::SchemaDrift => {
            "A legacy or stale setting can only be read in the file that holds \
             it, and the corpus never names that file's directory — \
             `devin.autoContinue` and `git.showDevinWorktrees` are documented \
             as living in a `settings.json` (messages.md:51-52) whose location \
             is not recorded. Exact action: set `devin.autoContinue` to a \
             positive number, because a zero or negative value turns \
             auto-continue on and Cascade continues indefinitely \
             (messages.md:51). No configuration change was made."
        }
        FailureClass::StateLoss => {
            "\"Reverts are currently irreversible, so be careful!\" \
             (messages.md:58); checkpoints are local and separate from git; \
             worktrees are collected oldest-accessed-first at 20 per workspace \
             and are deleted with their conversation (behaviours.md:55,58). \
             Exact action: treat a revert as one-way and keep the only \
             reversible copy in git. Destination: the local checkpoint store \
             (path undocumented) and git. No configuration change was made."
        }
        FailureClass::SessionDbCorrupt => {
            "`state.vscdb`, the fork's own SQLite state store, has a wrong \
             header, fails an integrity check, or is held — the classic way a \
             fork of this family fails to start. Exact action: quit the editor, \
             move the file aside by hand and let the client create a fresh one \
             on the next launch. The tool never rebuilds a store from rows. No \
             configuration change was made."
        }
        FailureClass::CredentialInvalid => {
            "`Invalid service key` — \"The provided service key is not valid or \
             has been revoked.\" (status-codes.md:40). Exact action: verify the \
             key, check whether it was revoked, and generate a new one. \
             Destination: team settings. The tool never writes, copies or \
             blanks a credential. No configuration change was made and none \
             would help."
        }
        FailureClass::PluginMcpBroken => {
            "An entry in `~/.codeium/<channel>/mcp_config.json` points at \
             something absent — a stdio command that is not resolvable on PATH \
             and not a file, or a remote endpoint whose `serverUrl` will not \
             parse. Exact action: repoint or remove that entry by hand, or \
             install the binary it names. The tool disables without deleting. \
             No configuration change was made."
        }
        FailureClass::TrustApprovalLoss => {
            "\"By default the agent prompts for approval before calling any MCP \
             tool… admins can default-allow trusted integrations.\" \
             (behaviours.md:45). Exact action: approve the tool at the prompt, \
             or have the org default-allow the integration. The tool never \
             re-grants. No configuration change was made."
        }
        FailureClass::ProviderEndpointDead => {
            "A provider endpoint is dead, but Windsurf has no documented file \
             that holds a base URL — the account is the provider \
             (behaviours.md:90-98) — so there is nothing local to repoint. \
             Exact action: repoint or remove the provider wherever it is \
             configured, which for this client is the account. No \
             configuration change was made and none would help."
        }
        FailureClass::ProviderQuotaExhausted => {
            "The plan's included usage allowance is exhausted. Windsurf \
             replaced credits with a daily and weekly quota in March 2026 and \
             resets \"on a daily and weekly basis, based on the calendar \
             date\" (behaviours.md:67-68). Exact action: turn on extra usage — \
             \"Quota limits never limit your extra usage\" (behaviours.md:70) — \
             or wait for the reset, or change plan. Destination: the usage \
             meter in Devin Desktop, or the plan page. This is the account, \
             not the client: no wait shorter than the reset clears it and no \
             rotation helps. No configuration change was made and none would \
             help."
        }
        _ => return None,
    };
    Some(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recovery::classify::{Probe, classify_with};

    /// A home that belongs to no machine (AGENTS.md rule 26: no operator
    /// username, no absolute path from one host).
    const SYNTHETIC_HOME: &str = "/omega-test-home/target";

    /// Either separator reads the same, so the assertions hold on every host.
    fn slashes(path: &str) -> String {
        path.replace('\\', "/")
    }

    /// A real directory to write into, and its path.
    fn scratch() -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().expect("a scratch home");
        let path = dir.path().to_string_lossy().into_owned();
        (dir, path)
    }

    /// One artifact by its id.
    fn artifact<'a>(adapter: &'a Adapter, id: &str) -> &'a Artifact {
        adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == id)
            .expect(id)
    }

    /// The three documented paths, resolved from the one home the tool passes.
    #[test]
    fn the_channel_paths_resolve_per_platform() {
        let adapter = windsurf(SYNTHETIC_HOME);
        assert_eq!(
            slashes(&artifact(&adapter, "mcp").path),
            "/omega-test-home/target/.codeium/windsurf/mcp_config.json",
            "the documented stable channel"
        );
        assert_eq!(
            slashes(&artifact(&adapter, "state-db").path),
            "/omega-test-home/target/.codeium/windsurf/User/globalStorage/state.vscdb"
        );
        assert_eq!(
            slashes(&artifact(&adapter, "worktrees").path),
            "/omega-test-home/target/.windsurf/worktrees",
            "the one Windsurf path the corpus does not put under ~/.codeium/"
        );
    }

    /// A home with no value resolves to nothing rather than to a relative path
    /// in the working directory (rule 54).
    #[test]
    fn an_empty_home_resolves_to_no_target() {
        let adapter = windsurf("");
        for artifact in &adapter.artifacts {
            assert!(artifact.path.is_empty(), "{}", artifact.id);
        }
        assert!(windsurf_home("", "windsurf").is_empty());
    }

    /// The channel on disk is a target; a channel that is not installed is
    /// skipped rather than invented.
    #[test]
    fn a_channel_that_is_not_on_disk_is_not_assumed() {
        let (_dir, home) = scratch();
        let adapter = windsurf(&home);
        let mcp = artifact(&adapter, "mcp");
        std::fs::create_dir_all(std::path::Path::new(&mcp.path).parent().expect("parent"))
            .expect("the channel directory");
        std::fs::write(&mcp.path, b"{\"mcpServers\":{}}").expect("the config");
        assert!(
            crate::clients::client_installed(&mcp.path, mcp.gate_installed),
            "the channel that exists is a target"
        );
        let next = home_path(&windsurf_home(&home, "windsurf-next"), "mcp_config.json");
        assert!(
            !crate::clients::client_installed(&next, true),
            "a channel that is not installed is never assumed"
        );
    }

    /// A config that does not parse is reported, and no restore is licensed:
    /// Windsurf documents no backup set for the file.
    #[test]
    fn a_config_that_does_not_parse_is_reported_and_never_restored() {
        let (_dir, home) = scratch();
        let adapter = windsurf(&home);
        let mcp = artifact(&adapter, "mcp");
        std::fs::create_dir_all(std::path::Path::new(&mcp.path).parent().expect("parent"))
            .expect("the channel directory");
        std::fs::write(&mcp.path, b"not json at all").expect("the broken config");
        assert_eq!(
            classify_with(mcp, &home, &Probe::bare()),
            Some(FailureClass::ConfigCorrupt)
        );
        assert!(
            mcp.backups.is_none(),
            "no backup set is documented, so the restore has nothing to read \
             and the prune nothing to condemn"
        );
    }

    /// A truncated file is the debris class, not the parse class: the two must
    /// never share a verb.
    #[test]
    fn a_truncated_config_is_partial_write_not_config_corrupt() {
        let (_dir, home) = scratch();
        let adapter = windsurf(&home);
        let mcp = artifact(&adapter, "mcp");
        std::fs::create_dir_all(std::path::Path::new(&mcp.path).parent().expect("parent"))
            .expect("the channel directory");
        std::fs::write(&mcp.path, b"{\"mcpServers\":").expect("the truncated config");
        assert_eq!(
            classify_with(mcp, &home, &Probe::bare()),
            Some(FailureClass::PartialWrite)
        );
    }

    /// A registration whose command is absent is detected, and one that
    /// resolves is not — which is what keeps the tool from condemning the
    /// `omega` entry it wrote itself.
    #[test]
    fn a_registration_that_points_at_nothing_is_plugin_mcp_broken() {
        let (_dir, home) = scratch();
        let adapter = windsurf(&home);
        let mcp = artifact(&adapter, "mcp");
        std::fs::create_dir_all(std::path::Path::new(&mcp.path).parent().expect("parent"))
            .expect("the channel directory");
        std::fs::write(
            &mcp.path,
            br#"{"mcpServers":{"omega":{"command":"omega-binary-that-is-on-no-path"}}}"#,
        )
        .expect("the config");
        assert_eq!(
            classify_with(mcp, &home, &Probe::bare()),
            Some(FailureClass::PluginMcpBroken)
        );

        let bin = std::path::Path::new(&home).join("bin");
        std::fs::create_dir_all(&bin).expect("a bin directory");
        std::fs::write(bin.join("omega-stub"), b"#!/bin/sh\n").expect("a resolvable stub");
        std::fs::write(
            &mcp.path,
            br#"{"mcpServers":{"omega":{"command":"omega-stub"}}}"#,
        )
        .expect("the config");
        let mut probe = Probe::bare();
        probe.path_env = bin.to_string_lossy().into_owned();
        assert_eq!(
            classify_with(mcp, &home, &probe),
            None,
            "a resolvable command is not broken"
        );
    }

    /// Windsurf's remote arm names its endpoint `serverUrl`, not `url`, and an
    /// entry that will not parse is detected while one that parses is not.
    #[test]
    fn a_remote_entry_with_an_unparseable_url_is_plugin_mcp_broken() {
        let (_dir, home) = scratch();
        let adapter = windsurf(&home);
        let mcp = artifact(&adapter, "mcp");
        std::fs::create_dir_all(std::path::Path::new(&mcp.path).parent().expect("parent"))
            .expect("the channel directory");
        std::fs::write(
            &mcp.path,
            br#"{"mcpServers":{"r":{"serverUrl":"not-a-url"}}}"#,
        )
        .expect("the config");
        assert_eq!(
            classify_with(mcp, &home, &Probe::bare()),
            Some(FailureClass::PluginMcpBroken)
        );
        std::fs::write(
            &mcp.path,
            br#"{"mcpServers":{"r":{"serverUrl":"https://mcp.example.test/sse"}}}"#,
        )
        .expect("the config");
        assert_eq!(classify_with(mcp, &home, &Probe::bare()), None);
    }

    /// The fork's own SQLite store: a wrong header is the corrupt case, and the
    /// adapter's answer is a report, never a rebuild (rule 52).
    #[test]
    fn a_state_database_with_a_wrong_header_is_session_db_corrupt() {
        let (_dir, home) = scratch();
        let adapter = windsurf(&home);
        let state = artifact(&adapter, "state-db");
        std::fs::create_dir_all(std::path::Path::new(&state.path).parent().expect("parent"))
            .expect("the user data directory");
        std::fs::write(&state.path, b"this is not a sqlite database at all")
            .expect("the corrupt store");
        assert_eq!(
            classify_with(state, &home, &Probe::bare()),
            Some(FailureClass::SessionDbCorrupt)
        );
        std::fs::write(&state.path, b"SQLite format 3\0").expect("the store");
        assert_eq!(classify_with(state, &home, &Probe::bare()), None);
        assert!(
            !adapter.self_heals.contains(&FailureClass::SessionDbCorrupt),
            "a session database is irreversible state and stays user-toggled"
        );
    }

    /// Rule 51: every hard block names the action and the destination. A
    /// failure with no route out is a defect, so the sentence carries both and
    /// closes with the no-change fact.
    #[test]
    fn every_hard_block_names_the_action_and_the_destination() {
        assert!(!HARD_BLOCKS.is_empty(), "the table is the surface");
        for block in HARD_BLOCKS {
            assert!(
                !block.condition.is_empty()
                    && !block.action.is_empty()
                    && !block.destination.is_empty(),
                "{block:?}"
            );
            let sentence = hard_block_action(block);
            assert!(
                sentence.contains(block.action) && sentence.contains(block.destination),
                "{sentence}"
            );
            let closing = match block.vocabulary {
                Vocabulary::Provider => "No configuration change was made and none would help.",
                Vocabulary::Software => "No configuration change was made.",
            };
            assert!(sentence.ends_with(closing), "{sentence}");
        }
    }

    /// The two vocabularies, kept apart by construction. A plan gate never
    /// names a client file, and a client failure never asks the operator to buy
    /// something. Neither side may name a rate limit: the vendor's capacity
    /// throttling and the Analytics API's 429 clear themselves, so putting them
    /// here would bench an account for a wait.
    #[test]
    fn a_plan_gate_is_never_a_rate_limit_and_a_rate_limit_is_never_a_plan_gate() {
        for block in HARD_BLOCKS {
            let joined = format!("{} {} {}", block.condition, block.action, block.destination)
                .to_ascii_lowercase();
            assert!(
                !joined.contains("rate limit") && !joined.contains("capacity"),
                "a hard block that clears itself is not a hard block: {joined}"
            );
            match block.vocabulary {
                Vocabulary::Provider => assert!(
                    !joined.contains("mcp_config.json")
                        && !joined.contains("state.vscdb")
                        && !joined.contains(".json"),
                    "a plan gate names the account, never a client file: {joined}"
                ),
                Vocabulary::Software => assert!(
                    !joined.contains("subscription")
                        && !joined.contains("top up")
                        && !joined.contains("spend limit")
                        && !joined.contains("change plan"),
                    "a client failure never asks the operator to buy something: {joined}"
                ),
            }
        }
        assert!(
            HARD_BLOCKS
                .iter()
                .any(|block| block.class == Some(FailureClass::ProviderQuotaExhausted)),
            "the plan gate is named as a hard block, not as a limit"
        );
    }

    /// The four classes with no destination are exactly the four this client
    /// has no artifact for. `None` rather than a generic sentence is what keeps
    /// a client from appearing to have a destination it does not have.
    #[test]
    fn the_four_classes_with_no_destination_have_no_artifact() {
        for class in [
            FailureClass::StaleBackup,
            FailureClass::LockHeld,
            FailureClass::EnvConfigInvalid,
            FailureClass::PathRelocated,
        ] {
            assert!(
                operator_action(class).is_none(),
                "{class} has no documented surface for this client"
            );
        }
        for class in [
            FailureClass::ConfigCorrupt,
            FailureClass::PartialWrite,
            FailureClass::SchemaDrift,
            FailureClass::StateLoss,
            FailureClass::SessionDbCorrupt,
            FailureClass::CredentialInvalid,
            FailureClass::PluginMcpBroken,
            FailureClass::TrustApprovalLoss,
            FailureClass::ProviderEndpointDead,
            FailureClass::ProviderQuotaExhausted,
        ] {
            let sentence = operator_action(class).expect("a named destination");
            assert!(
                sentence.ends_with("No configuration change was made.")
                    || sentence.ends_with("No configuration change was made and none would help."),
                "{sentence}"
            );
        }
    }

    /// The adapter declares only the evidence the docs give it: no backup set
    /// to prune, no lock to hold, no env rows, no relocation variable, no
    /// schema marker. A guess plus a write is data loss.
    #[test]
    fn the_adapter_declares_only_the_evidence_the_docs_give_it() {
        let adapter = windsurf(SYNTHETIC_HOME);
        assert!(!adapter.unresearched, "its behaviour is documented");
        assert!(adapter.self_heals.is_empty(), "nothing self-heals here");
        for artifact in &adapter.artifacts {
            assert!(artifact.backups.is_none());
            assert!(artifact.env_rows.is_empty());
            assert!(artifact.relocation_vars.is_empty());
            assert!(artifact.lock_name.is_none());
            assert!(artifact.schema.is_none());
            assert!(artifact.credential_keys.is_empty());
            assert!(artifact.retention_days.is_none());
            assert!(!artifact.resets_to_empty);
        }
        assert!(
            adapter
                .artifacts
                .iter()
                .all(|artifact| artifact.id != "worktrees" || artifact.irreversible),
            "the worktree store is named as irreversible and never pruned"
        );
        assert_eq!(
            adapter.degrades_silently,
            vec![
                FailureClass::StateLoss,
                FailureClass::SchemaDrift,
                FailureClass::TrustApprovalLoss,
            ]
        );
    }
}
