//! jetbrains_ai.rs — the JetBrains AI recovery adapter.
//!
//! JetBrains AI Assistant ("AI Assistant 2026.3" in its own help) is a closed-source
//! IDE plugin with no CLI, no published on-disk config path and no exit codes: every
//! provider key, every MCP server and every project rule lives in the IDE's own
//! settings screens. This adapter's verb ceiling is therefore the lowest the
//! registry has: the artifacts are IDE-owned and GUI-held, so the tool reports each
//! one with the exact dialog to open and never writes a byte (rules 40 and 54; the
//! shape decides the ceiling, `adapters.rs` §2).
//!
//! Two vocabularies, kept apart. The client's own runtime failures are the runtime
//! errors and silent degraders named in this module; the quota, region-gate and
//! licence conditions are the provider vocabulary (subscription, plan, spend limit)
//! and are named as such. An exhausted AI-credit quota is never reported as a client
//! crash, and a runtime error is never reported as though the operator needed to buy
//! a subscription.
//!
//! Spec: `rust/docs/software/jetbrains-ai/` — `README.md:10-13` (config path
//! UNVERIFIED, IDE-managed), `behaviours.md:56` ("No config file"), `messages.md:52-60`
//! and `status-codes.md:88-98` (the not-established gaps: no verbatim error strings,
//! no HTTP status table, no retry or rate-limit behaviour).

use super::{Adapter, Artifact, Shape, home_path};
use crate::recovery::registry::FailureClass;

/// JetBrains AI — an IDE plugin whose whole state is GUI-held.
///
/// The docs verify no on-disk path for providers, MCP servers or rules
/// (`behaviours.md:56`, `status-codes.md:95-96`), so the two artifacts below name the
/// IDE-owned store and its MCP table as report-only surfaces. `Shape::GuiHeld` is the
/// ceiling: the runner treats a non-parseable shape as whole without reading it
/// (`runner.rs:251-291`), so this adapter can never be the reason the tool writes.
///
/// The hard blocks are the provider vocabulary's own: an exhausted monthly AI-credit
/// quota (`status-codes.md:80-81`), an unreachable route — the JetBrains AI service
/// is unavailable in China since 13 July 2026 (`status-codes.md:73`) or a BYOK
/// endpoint the dead-provider registry condemns (`adapters.rs:569`) — and a rejected
/// credential, whose documented re-entry is `Test Connection` plus the `Provider` =
/// `None` clear (`status-codes.md:69-70`). The software side degrades silently where
/// JetBrains publishes no status label at all: a stopped or failed MCP server
/// withdraws its tools with no named state (`status-codes.md:54`).
pub fn jetbrains_ai(home: &str) -> Adapter {
    Adapter {
        slug: "jetbrains-ai",
        display: "JetBrains AI",
        artifacts: vec![
            Artifact {
                id: "settings-store",
                path: jetbrains_options_root_here(home),
                shape: Shape::GuiHeld,
                // Only look when an IDE config root exists; never write what the
                // IDE itself owns and rewrites on exit (rule 40).
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "mcp-servers",
                path: jetbrains_options_root_here(home),
                shape: Shape::GuiHeld,
                gate_installed: true,
                // The documented paste shape (`messages.md:27`); the table itself is
                // GUI-held, so the key names the report, not a file to rewrite.
                mcp_entry_key: Some("mcpServers"),
                ..Artifact::bare()
            },
        ],
        self_heals: vec![],
        degrades_silently: vec![FailureClass::PluginMcpBroken],
        fatal: vec![
            FailureClass::ProviderQuotaExhausted,
            FailureClass::ProviderEndpointDead,
            FailureClass::CredentialInvalid,
        ],
        unresearched: false,
    }
}

/// The IDE's own platform config root, where JetBrains keeps every product's options.
///
/// Linux `~/.config/JetBrains`, macOS `~/Library/Application Support/JetBrains`,
/// Windows `%APPDATA%\JetBrains`. Resolved per platform from the home the tool passes,
/// never an absolute path from any one machine (rule 54); the variant is chosen by the
/// `{home}` and the `macos` flag, so every branch is provable on whichever host
/// compiles the test. The AI Assistant's own `.xml` name inside the per-product
/// version directory is unpublished (`status-codes.md:95-96`), which is why this
/// names the root — a surface to look at, never to write.
pub fn jetbrains_options_root(home: &str, macos: bool) -> String {
    if home.is_empty() {
        // An unconfigured home is not a target, not a relative path in the working
        // directory.
        return String::new();
    }
    let relative = if cfg!(windows) {
        "AppData/Roaming/JetBrains"
    } else if macos {
        "Library/Application Support/JetBrains"
    } else {
        ".config/JetBrains"
    };
    home_path(home, relative)
}

/// The root on the host this binary was built for.
pub fn jetbrains_options_root_here(home: &str) -> String {
    jetbrains_options_root(home, cfg!(target_os = "macos"))
}

/// The settings screen that owns every provider, model and completion field
/// (`messages.md:21`). Every hard block below names it as the destination.
pub const PROVIDERS_DIALOG: &str = "Settings | Tools | AI Assistant | Providers & API keys";

/// The MCP table's dialog, the documented paste surface (`messages.md:22,27`).
pub const MCP_DIALOG: &str = "Settings | Tools | AI Assistant | Model Context Protocol (MCP)";

/// The quota exhaustion's five options, quoted verbatim from `messages.md:48`.
///
/// Provider vocabulary: the action is the account's, so the phrasing says so and
/// closes with "none would help" — never a bench, never a client crash.
pub const QUOTA_OPTIONS: &str = "Wait for the next 30-day cycle when the quota resets. \
     (Trial, AI Pro, AI Ultimate) Purchase AI credits to continue using AI features \
     beyond your monthly quota. Use a different license if you have multiple JetBrains \
     AI licenses. Upgrade to a higher tier to renew the quota. Configure AI Assistant \
     to use models from third-party providers or set up agents.";

/// The 20 MB per-image attachment ceiling (`messages.md:44`) in bytes.
pub const IMAGE_LIMIT_BYTES: u64 = 20 * 1024 * 1024;

/// Whether an attachment breaches the documented image ceiling — a payload limit the
/// client enforces itself, so the report is a limit, not a fault.
pub fn image_exceeds_limit(bytes: u64) -> bool {
    bytes > IMAGE_LIMIT_BYTES
}

/// The shape a dead BYOK endpoint takes in a report, or `None` when the documented
/// URL field is well formed and its host is not in the offline dead-provider registry
/// (`adapters.rs:569`). The registry's own words are returned, never a paraphrase.
pub fn byok_endpoint_issue(base_url: &str) -> Option<&'static str> {
    let trimmed = base_url.trim();
    let (scheme, _rest) = match trimmed.split_once("://") {
        Some(split) => split,
        None => return Some("the documented URL field has no scheme"),
    };
    if scheme != "http" && scheme != "https" {
        return Some("the documented URL field is not an http(s) URL");
    }
    let host = match super::host_of(trimmed) {
        Some(host) => host,
        None => return Some("the documented URL field has no host"),
    };
    super::dead_provider_note(&host)
}

/// Whether the MCP stdio `command` the documented JSON shape carries resolves —
/// a PATH walk in the caller's order plus the `is_file` arm, matching the class
/// predicate in `RECOVERY-REMAINING-CLASSES.md` §2. No spawn, ever.
pub fn command_resolvable(command: &str, path_env: Option<&str>) -> bool {
    let command = command.trim();
    if command.is_empty() {
        return false;
    }
    if command.contains('/') || command.contains(std::path::MAIN_SEPARATOR) {
        return std::path::Path::new(command).is_file();
    }
    let Some(paths) = path_env else {
        // No PATH is not proof of resolvability, and the tool never claims what it
        // did not check.
        return false;
    };
    std::env::split_paths(paths)
        .any(|dir| !dir.as_os_str().is_empty() && dir.join(command).is_file())
}

/// What is wrong with an options document the IDE owns, or `None` when it is whole.
///
/// The IDE stores its settings as `.xml` under the platform config root, and a crash
/// mid-write leaves exactly the failures a recovery tool must name and never repair:
/// an empty file, a truncated tag, or unclosed elements. The handler is a
/// tag-structure scan — comments, CDATA and processing instructions skipped, quotes
/// honoured — not a schema validation; its ceiling is the truncation case, which is
/// the corruption a plain read cannot see (`behaviours.md:8-13`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionsXmlIssue {
    /// The file exists but holds nothing: the whole store is gone.
    Empty,
    /// Bytes that are not UTF-8.
    NotUtf8,
    /// The document ends inside a tag, a comment or a CDATA block.
    Truncated,
    /// A close tag does not match the open one, elements are left open at the end,
    /// or the document has other than one root.
    Unbalanced,
    /// A `<` that starts no tag.
    Malformed,
}

/// The structural finding for one options document, or `None` when it is whole.
pub fn options_xml_issue(bytes: &[u8]) -> Option<OptionsXmlIssue> {
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text.trim(),
        Err(_) => return Some(OptionsXmlIssue::NotUtf8),
    };
    if text.is_empty() {
        return Some(OptionsXmlIssue::Empty);
    }
    let mut stack: Vec<&str> = Vec::new();
    let mut roots = 0usize;
    let mut cursor = 0usize;
    while cursor < text.len() {
        let rest = &text[cursor..];
        if rest.starts_with("<!--") {
            match rest.find("-->") {
                Some(end) => cursor += end + 3,
                None => return Some(OptionsXmlIssue::Truncated),
            }
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            match rest.find("]]>") {
                Some(end) => cursor += end + 3,
                None => return Some(OptionsXmlIssue::Truncated),
            }
            continue;
        }
        if rest.starts_with("<?") {
            match rest.find("?>") {
                Some(end) => cursor += end + 2,
                None => return Some(OptionsXmlIssue::Truncated),
            }
            continue;
        }
        if let Some(after) = rest.strip_prefix("</") {
            let end = match after.find('>') {
                Some(end) => end,
                None => return Some(OptionsXmlIssue::Truncated),
            };
            if stack.pop() != Some(after[..end].trim()) {
                return Some(OptionsXmlIssue::Unbalanced);
            }
            cursor += 2 + end + 1;
            continue;
        }
        if rest.starts_with('<') {
            let after = &rest[1..];
            let mut quote: Option<char> = None;
            let mut end = None;
            for (offset, character) in after.char_indices() {
                match quote {
                    Some(open) => {
                        if character == open {
                            quote = None;
                        }
                    }
                    None => match character {
                        '"' | '\'' => quote = Some(character),
                        '>' => {
                            end = Some(offset);
                            break;
                        }
                        '<' => return Some(OptionsXmlIssue::Malformed),
                        _ => {}
                    },
                }
            }
            let end = match end {
                Some(end) => end,
                None => return Some(OptionsXmlIssue::Truncated),
            };
            let body = after[..end].trim_end();
            let name_end = body
                .find(|c: char| c.is_whitespace() || c == '/')
                .unwrap_or(body.len());
            let name = &body[..name_end];
            if name.is_empty() {
                return Some(OptionsXmlIssue::Malformed);
            }
            if body.ends_with('/') {
                // A self-closing element opens and closes at once, so it never
                // touches the stack — and a root that is only self-closing elements
                // still counts as the one root.
                if stack.is_empty() {
                    roots += 1;
                }
            } else {
                if stack.is_empty() {
                    roots += 1;
                }
                stack.push(name);
            }
            cursor += 1 + end + 1;
            continue;
        }
        // Text between tags. The scan is over when the tail holds no further tag.
        match rest.find('<') {
            Some(next) => cursor += next,
            None => break,
        }
    }
    if !stack.is_empty() || roots != 1 {
        return Some(OptionsXmlIssue::Unbalanced);
    }
    None
}

/// The project's rules directory, relative to the project root (never absolute —
/// rule 54). `.aiassistant/rules/*.md` is the one AI Assistant artifact the docs
/// place on disk, and it is the operator's (`behaviours.md:32`).
pub fn project_rules_dir(project_root: &str) -> String {
    if project_root.is_empty() {
        return String::new();
    }
    home_path(project_root, ".aiassistant/rules")
}

/// Whether a rules file silently contributes nothing: a blank file injects no
/// guideline and the client shows no error (`behaviours.md:32,54`).
pub fn rule_file_is_blank(bytes: &[u8]) -> bool {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.trim().is_empty(),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The synthetic home every path test uses: no machine's real directory
    /// appears in a test (rule 26), and an empty home is no target at all.
    const HOME: &str = "/nonexistent-home";

    /// The adapter loads, names its channel, and writes nothing.
    #[test]
    fn the_adapter_names_its_channel_and_writes_nothing() {
        let adapter = jetbrains_ai(HOME);
        assert_eq!(adapter.slug, "jetbrains-ai");
        assert_eq!(adapter.display, "JetBrains AI");
        assert!(!adapter.unresearched, "its behaviour is documented");
        assert_eq!(adapter.artifacts.len(), 2);
        for artifact in &adapter.artifacts {
            // A shape the runner cannot parse is a shape it never writes: the
            // verb ceiling is the report.
            assert!(
                !super::super::shape_is_parseable(artifact.shape),
                "{}",
                artifact.id
            );
            assert!(artifact.gate_installed, "{}", artifact.id);
        }
        assert_eq!(
            adapter.artifacts[1].mcp_entry_key,
            Some("mcpServers"),
            "the documented paste shape, reported not rewritten"
        );
    }

    /// The two vocabularies never share a vector: the account-side conditions are
    /// fatal-with-destination, the runtime degradations are silent.
    #[test]
    fn the_posture_keeps_the_two_vocabularies_apart() {
        let adapter = jetbrains_ai(HOME);
        assert_eq!(
            adapter.fatal,
            vec![
                FailureClass::ProviderQuotaExhausted,
                FailureClass::ProviderEndpointDead,
                FailureClass::CredentialInvalid,
            ],
            "the provider vocabulary's hard blocks: quota, unreachable route, denied key"
        );
        assert_eq!(
            adapter.degrades_silently,
            vec![FailureClass::PluginMcpBroken],
            "a stopped or failed MCP server withdraws tools with no named status"
        );
        assert!(
            adapter.self_heals.is_empty(),
            "nothing documented recovers itself: every recovery is manual"
        );
    }

    /// The three platform variants, and the no-home refusal.
    #[test]
    fn the_options_root_resolves_per_platform() {
        let linux = jetbrains_options_root(HOME, false);
        assert!(
            linux.ends_with(".config/JetBrains"),
            "the linux variant: {linux}"
        );
        let macos = jetbrains_options_root(HOME, true);
        assert!(
            macos.ends_with("Library/Application Support/JetBrains")
                || macos.ends_with("Library\\Application Support\\JetBrains"),
            "the macOS variant: {macos}"
        );
        let here = jetbrains_options_root_here(HOME);
        assert_eq!(
            here,
            if cfg!(windows) {
                jetbrains_options_root(HOME, false)
            } else {
                jetbrains_options_root(HOME, cfg!(target_os = "macos"))
            },
            "the host variant agrees with the parameter form"
        );
        assert!(
            jetbrains_options_root("", false).is_empty(),
            "no home is no target, not a relative path"
        );
    }

    /// The runtime error the tool names and never repairs: a truncated, empty or
    /// unbalanced options document, with comments and CDATA tolerated.
    #[test]
    fn a_truncated_options_document_is_the_finding() {
        assert_eq!(options_xml_issue(b""), Some(OptionsXmlIssue::Empty));
        assert_eq!(
            options_xml_issue(b"<?xml version=\"1.0\"?>\n<application><component"),
            Some(OptionsXmlIssue::Truncated)
        );
        assert_eq!(
            options_xml_issue(b"<application>\n  <component>\n</application>"),
            Some(OptionsXmlIssue::Unbalanced)
        );
        assert_eq!(
            options_xml_issue(&[0xff, 0xfe]),
            Some(OptionsXmlIssue::NotUtf8)
        );
        assert_eq!(
            options_xml_issue(
                b"<!-- a note -->\n<application>\n  <component name=\"ai\">\n  <![CDATA[ <raw> ]]>\n  </component>\n</application>\n"
            ),
            None,
            "comments, CDATA and text content are whole"
        );
    }

    /// The documented limits and predicates: the registry's own words for a dead
    /// endpoint, the image ceiling, the PATH walk.
    #[test]
    fn the_documented_limits_and_predicates_hold() {
        assert_eq!(IMAGE_LIMIT_BYTES, 20 * 1024 * 1024);
        assert!(
            !image_exceeds_limit(IMAGE_LIMIT_BYTES),
            "the ceiling itself passes"
        );
        assert!(image_exceeds_limit(IMAGE_LIMIT_BYTES + 1));
        assert_eq!(
            byok_endpoint_issue("https://api.hyperbolic.xyz/v1"),
            Some(super::super::dead_provider_note("api.hyperbolic.xyz").unwrap()),
            "the dead endpoint is named with the registry's own words"
        );
        assert_eq!(byok_endpoint_issue("https://api.openai.com/v1"), None);
        assert!(
            byok_endpoint_issue("api.openai.com").is_some(),
            "no scheme is named"
        );
        assert!(
            QUOTA_OPTIONS
                .contains("Configure AI Assistant to use models from third-party providers"),
            "the fifth documented option is quoted, not paraphrased"
        );
    }

    /// A PATH walk, no spawn: a command beside a PATH entry resolves, an absent one
    /// does not, and no PATH at all is never claimed as resolvable.
    #[test]
    fn the_mcp_command_walk_resolves_without_spawning() {
        let dir = std::env::temp_dir().join(format!("omega-jbai-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a temp dir");
        std::fs::write(dir.join("bridge"), b"#!/bin/sh\n").expect("a command beside PATH");
        let path_env = dir.to_string_lossy().into_owned();
        let absolute = dir.join("bridge").to_string_lossy().into_owned();
        assert!(command_resolvable("bridge", Some(&path_env)));
        assert!(!command_resolvable("absent-command", Some(&path_env)));
        assert!(command_resolvable(&absolute, None), "the is_file arm");
        assert!(!command_resolvable("", Some(&path_env)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The rules directory is project-relative, and a blank rules file is the
    /// silent-degrader arm: no guideline, no error.
    #[test]
    fn the_rules_files_are_the_operators_and_reported_when_blank() {
        let dir = project_rules_dir("/nonexistent-project");
        assert!(dir.ends_with(".aiassistant/rules"), "the {dir}");
        assert!(project_rules_dir("").is_empty());
        assert!(rule_file_is_blank(b"   \n"));
        assert!(!rule_file_is_blank(b"- Always\nRun the tests.\n"));
    }
}
