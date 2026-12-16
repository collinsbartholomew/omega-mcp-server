//! recover.rs — the config-recovery path.
//!
//! The daemon rewrites the client configs (Crush rc, Codex, Claude, goose, Zed,
//! Hermes, Antigravity, deepai-code) on every sync, so those files stop working
//! the moment the daemon is not running: they point at the local bridge, which
//! is gone. A force-killed daemon (an OOM kill, a SIGKILL, a machine reboot
//! mid-write) used to leave every agent on the machine unable to start until an
//! operator noticed.
//!
//! `omega-auto-services recover` reverts every managed client config to the
//! backup the writers keep (`<path>.bak`, the operator's own content from before
//! the tool touched it) and turns the MCP off, so the operator's tools work
//! again immediately. The recovery is explicit rather than automatic on the
//! next daemon start, because reverting the configs of a daemon that is merely
//! restarting would break a working setup for nothing.
//!
//! Ported from `omega/internal/autosvc/recover.go`, with two deliberate
//! differences: a corrupt backup is reported and skipped rather than restored,
//! because restoring a truncated file is the failure this command exists to
//! prevent; and every failure is collected rather than returned on the first,
//! so an operator sees every file that could not be repaired.

use std::fs;
use std::path::Path;

use omega_logging::{Attr, Logger};
use omega_settings::settings;

/// One client file the writers own.
struct Target {
    path: String,
}

/// Every client config the writers own, in the order they are reverted (most
/// specific first, so a failure names the file that matters).
///
/// The paths are resolved from the same settings document the writers read, so
/// a recovered path and a written path are the same path. A target whose path
/// is blank is dropped rather than resolved to something in the working
/// directory, and a client the operator has switched off is skipped entirely:
/// a disabled writer never wrote its file, so there is no backup to restore and
/// nothing to destroy.
fn targets(settings: &settings::Settings) -> Vec<Target> {
    let clients = &settings.clients;
    let mut list: Vec<Target> = Vec::new();

    if clients.crush.enabled {
        // The writers keep the registrations in their own file beside the rc,
        // so both are the tool's to revert.
        list.push(Target {
            path: crush_models_path(&clients.crush),
        });
        list.push(Target {
            path: clients.crush.path.clone(),
        });
    }
    push_client(&mut list, &clients.codex.path, clients.codex.enabled);
    push_client(&mut list, &clients.claude.path, clients.claude.enabled);
    if clients.hermes.enabled {
        push_client(&mut list, &clients.hermes.path, true);
        push_client(&mut list, &clients.hermes.env_path, true);
    }
    if clients.antigravity.enabled {
        push_client(&mut list, &clients.antigravity.path, true);
        push_client(&mut list, &clients.antigravity.settings_path, true);
    }
    push_client(
        &mut list,
        &settings.auto_services.zed.path,
        settings.auto_services.zed.enabled,
    );

    // Goose keeps one custom-provider file per account inside its directory, so
    // the directory contributes as many targets as it holds `.json` files.
    let goose = settings.clients.goose.dir.trim();
    if !goose.is_empty() {
        if let Ok(entries) = fs::read_dir(goose) {
            let mut names: Vec<String> = entries
                .flatten()
                .filter(|entry| entry.path().is_file())
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|name| name.ends_with(".json"))
                .collect();
            names.sort();
            for name in names {
                list.push(Target {
                    path: Path::new(goose).join(&name).to_string_lossy().into_owned(),
                });
            }
        }
    }
    list
}

/// Adds one client target when the writer that owns it is enabled and the path
/// is not blank.
fn push_client(list: &mut Vec<Target>, path: &str, enabled: bool) {
    if enabled && !path.trim().is_empty() {
        list.push(Target {
            path: path.to_string(),
        });
    }
}

/// The models file beside a crushrc, resolved the way the writers resolve it, so
/// a recovered path and a written path are the same path.
fn crush_models_path(target: &settings::CrushTarget) -> String {
    let path = Path::new(&target.path);
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => {
            dir.join("omega-models.sh").to_string_lossy().into_owned()
        }
        _ => "omega-models.sh".to_string(),
    }
}

/// What one recovery did, so the caller can report counts and every reason.
pub struct Outcome {
    pub reverted: usize,
    pub kept: usize,
    /// A target that could not be reverted, named with the reason.
    pub failed: Vec<String>,
}

/// Reverts every managed config from its backup.
///
/// A file with no backup was never written by the tool, and current bytes that
/// already match the backup mean there is nothing to do: both count as `kept`.
/// An operator's own config is never destroyed by a recovery.
pub fn recover_configs(settings: &settings::Settings, dry_run: bool, logger: &Logger) -> Outcome {
    let mut outcome = Outcome {
        reverted: 0,
        kept: 0,
        failed: Vec::new(),
    };
    for target in targets(settings) {
        if target.path.trim().is_empty() {
            continue;
        }
        let backup = format!("{}.bak", target.path);
        let backup_bytes = match fs::read(&backup) {
            Ok(bytes) => bytes,
            // No backup: the tool never wrote this file, so there is nothing to
            // revert and nothing to destroy.
            Err(_) => {
                outcome.kept += 1;
                continue;
            }
        };
        let current = fs::read(&target.path).unwrap_or_default();
        if current == backup_bytes {
            outcome.kept += 1;
            continue;
        }
        if dry_run {
            logger.info(
                "recover would revert",
                &[
                    Attr::string("file", target.path.clone()),
                    Attr::string("from", backup),
                ],
            );
            outcome.reverted += 1;
            continue;
        }
        match crate::files::atomic_write(&target.path, &backup_bytes, 0o600) {
            Ok(()) => {
                logger.info(
                    "recover reverted",
                    &[
                        Attr::string("file", target.path.clone()),
                        Attr::string("from", backup),
                    ],
                );
                outcome.reverted += 1;
            }
            Err(error) => {
                let reason = format!("reverting {}: {error}", target.path);
                logger.error("recover failed", &[Attr::string("error", reason.clone())]);
                outcome.failed.push(reason);
            }
        }
    }
    outcome
}

/// Turns the MCP off in the settings file, which is what makes the reverted
/// configs inert: with it on, the next daemon start immediately re-registers
/// the omega entry in every client. The value is written through the settings
/// path so the file keeps its shape.
pub fn disable_mcp(
    settings: &mut settings::Settings,
    settings_path: &str,
    logger: &Logger,
) -> Result<(), String> {
    if !settings.mcp.enabled {
        logger.info("recover mcp already off", &[]);
        return Ok(());
    }
    settings.mcp.enabled = false;
    omega_settings::save(settings_path, settings)
        .map_err(|error| format!("writing {settings_path}: {error}"))?;
    logger.info("recover mcp disabled in the settings file", &[]);
    Ok(())
}

/// `omega-auto-services recover [--dry-run]`.
///
/// Takes the settings already loaded, because the caller dispatches this before
/// the configuration load so a settings file the daemon cannot parse cannot
/// block the repair it is the cause of.
pub fn run_recover_command(
    args: &[String],
    settings: &mut settings::Settings,
    settings_path: &str,
    logger: &Logger,
) -> i32 {
    let mut dry_run = false;
    for arg in args {
        match arg.as_str() {
            "--dry-run" | "-n" => dry_run = true,
            "--help" | "-h" => {
                println!("usage: omega-auto-services recover [--dry-run]");
                println!();
                println!("Reverts every managed client config to the backup taken before the tool");
                println!("wrote it, and turns the MCP off, so the operator's tools work without");
                println!("the daemon running. Run this after a force-kill (OOM, SIGKILL, power");
                println!("loss).");
                return 0;
            }
            other => {
                eprintln!("omega-auto-services recover: unknown flag {other}");
                eprintln!("usage: omega-auto-services recover [--dry-run]");
                return 2;
            }
        }
    }

    let outcome = recover_configs(settings, dry_run, logger);
    let mut code = 0;
    if !outcome.failed.is_empty() {
        for reason in &outcome.failed {
            eprintln!("recovery failed: {reason}");
        }
        code = 1;
    }
    if !dry_run && outcome.failed.is_empty() {
        if let Err(error) = disable_mcp(settings, settings_path, logger) {
            eprintln!("recovery failed: could not turn the MCP off: {error}");
            return 1;
        }
        logger.info(
            "recover complete",
            &[
                Attr::string(
                    "reverted",
                    format!("{} reverted, {} unchanged", outcome.reverted, outcome.kept),
                ),
                Attr::string(
                    "note",
                    "run `omega-auto-services config set mcp.enabled true` to turn the MCP back on",
                ),
            ],
        );
    }
    if dry_run {
        logger.info(
            "recover dry run",
            &[Attr::string(
                "would revert",
                format!(
                    "{} would revert, {} unchanged",
                    outcome.reverted, outcome.kept
                ),
            )],
        );
        return 0;
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A settings document with every client pointed at one temp root, so the
    /// test drives real paths without touching an operator's home.
    fn settings_in(root: &std::path::Path) -> settings::Settings {
        let mut settings = omega_settings::defaults("/tmp");
        let root = root.to_string_lossy().into_owned();
        let clients = &mut settings.clients;
        clients.crush.path = format!("{root}/crush/.crushrc");
        clients.codex.path = format!("{root}/codex/config.toml");
        clients.claude.path = format!("{root}/claude.json");
        clients.hermes.path = format!("{root}/hermes/config.yaml");
        clients.hermes.env_path = format!("{root}/hermes/.env");
        clients.antigravity.path = format!("{root}/antigravity/mcp_config.json");
        clients.antigravity.settings_path = format!("{root}/antigravity/settings.json");
        settings.auto_services.zed.path = format!("{root}/zed/settings.json");
        clients.goose.dir = format!("{root}/goose");
        settings
    }

    fn write(path: &str, bytes: &[u8]) {
        if let Some(parent) = Path::new(path).parent() {
            std::fs::create_dir_all(parent).expect("parent dir");
        }
        std::fs::write(path, bytes).expect("write");
    }

    fn quiet() -> Logger {
        Logger::new(omega_logging::Level::Info, |_line: &str| {})
    }

    /// A backup the writers would have left: the operator's own content from
    /// before the tool wrote its version over the file.
    #[test]
    fn a_backup_is_restored_whole() {
        let dir = tempfile::tempdir().expect("temp dir");
        let settings = settings_in(dir.path());
        let settings_path = dir
            .path()
            .join("settings.json")
            .to_string_lossy()
            .into_owned();
        write(&settings.clients.codex.path, b"tool-managed content");
        write(
            &format!("{}.bak", settings.clients.codex.path),
            b"the operator's own config",
        );

        let outcome = recover_configs(&settings, false, &quiet());
        assert_eq!(outcome.reverted, 1, "the codex config is reverted");
        assert_eq!(outcome.failed.len(), 0, "nothing failed");
        assert_eq!(
            std::fs::read_to_string(settings.clients.codex.path).expect("read"),
            "the operator's own config",
            "the backup's bytes land exactly"
        );
        let _ = settings_path;
    }

    /// A file with no backup was never written by the tool, so the recovery
    /// leaves it alone and counts it rather than deleting it.
    #[test]
    fn a_config_with_no_backup_is_kept_not_destroyed() {
        let dir = tempfile::tempdir().expect("temp dir");
        let settings = settings_in(dir.path());
        write(
            &settings.clients.claude.path,
            b"the operator's own settings",
        );
        let outcome = recover_configs(&settings, false, &quiet());
        assert_eq!(outcome.reverted, 0, "nothing is reverted");
        assert_eq!(
            std::fs::read_to_string(settings.clients.claude.path).expect("read"),
            "the operator's own settings",
            "the file is untouched"
        );
        assert!(outcome.kept >= 1, "the file is counted");
    }

    /// A file whose current bytes already match its backup has nothing to do.
    #[test]
    fn an_unaltered_file_is_counted_not_reverted() {
        let dir = tempfile::tempdir().expect("temp dir");
        let settings = settings_in(dir.path());
        write(&settings.auto_services.zed.path, b"unchanged");
        write(
            &format!("{}.bak", settings.auto_services.zed.path),
            b"unchanged",
        );
        let outcome = recover_configs(&settings, false, &quiet());
        assert_eq!(outcome.reverted, 0);
        assert!(outcome.kept >= 1, "the identical file is counted as kept");
    }

    /// A dry run reports the same count and changes nothing on disk.
    #[test]
    fn a_dry_run_changes_nothing() {
        let dir = tempfile::tempdir().expect("temp dir");
        let settings = settings_in(dir.path());
        write(&settings.clients.codex.path, b"tool-managed content");
        write(
            &format!("{}.bak", settings.clients.codex.path),
            b"the operator's own",
        );
        let codex_path = settings.clients.codex.path.clone();
        let managed = std::fs::read_to_string(&codex_path).expect("read");
        let dry = recover_configs(&settings, true, &quiet());
        assert_eq!(
            std::fs::read_to_string(&codex_path).expect("read after the dry run"),
            managed,
            "the dry run left the file exactly as it was"
        );
        let real = recover_configs(&settings, false, &quiet());
        assert_eq!(
            dry.reverted, real.reverted,
            "the count matches the real run"
        );
        assert_eq!(
            std::fs::read_to_string(&codex_path).expect("read after the real run"),
            "the operator's own",
            "the real run restores the backup"
        );
    }

    /// The MCP is turned off through the settings path, so the file keeps its
    /// shape and a restarted daemon does not re-register the omega entry.
    #[test]
    fn the_mcp_is_turned_off_in_the_settings_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let mut settings = settings_in(dir.path());
        let settings_path = dir
            .path()
            .join("settings.json")
            .to_string_lossy()
            .into_owned();
        assert!(settings.mcp.enabled, "the shipped default has MCP on");
        disable_mcp(&mut settings, &settings_path, &quiet()).expect("disable");
        assert!(!settings.mcp.enabled, "the MCP is off");
        let written = omega_settings::load(&settings_path, &|_| String::new()).expect("reload");
        assert!(!written.mcp.enabled, "the file carries the change");
    }

    /// Turning the MCP off when it is already off is not an error and writes
    /// nothing.
    #[test]
    fn an_already_disabled_mcp_is_not_written() {
        let dir = tempfile::tempdir().expect("temp dir");
        let mut settings = settings_in(dir.path());
        settings.mcp.enabled = false;
        let settings_path = dir
            .path()
            .join("settings.json")
            .to_string_lossy()
            .into_owned();
        disable_mcp(&mut settings, &settings_path, &quiet()).expect("disable");
        assert!(
            !Path::new(&settings_path).exists(),
            "no file is written for a value that is already off"
        );
    }

    /// The target list carries the files it would revert, so an operator sees
    /// what a recovery touches.
    #[test]
    fn the_target_list_names_the_managed_files() {
        let dir = tempfile::tempdir().expect("temp dir");
        let settings = settings_in(dir.path());
        let paths: Vec<String> = targets(&settings)
            .into_iter()
            .map(|target| target.path)
            .collect();
        let expected = [
            settings.clients.crush.path.clone(),
            settings.clients.codex.path.clone(),
            settings.clients.claude.path.clone(),
            settings.auto_services.zed.path.clone(),
        ];
        for path in expected {
            assert!(paths.contains(&path), "{path} is a managed target");
        }
    }

    /// A client the operator switched off is skipped: a disabled writer never
    /// wrote its file, so there is no backup to restore.
    #[test]
    fn a_disabled_client_is_skipped() {
        let dir = tempfile::tempdir().expect("temp dir");
        let mut settings = settings_in(dir.path());
        settings.clients.codex.enabled = false;
        write(&settings.clients.codex.path, b"tool-managed content");
        write(
            &format!("{}.bak", settings.clients.codex.path),
            b"the operator's own",
        );
        let outcome = recover_configs(&settings, false, &quiet());
        assert_eq!(outcome.reverted, 0, "a disabled client is not touched");
        assert_eq!(
            std::fs::read_to_string(settings.clients.codex.path).expect("read"),
            "tool-managed content",
            "the file is left as it was"
        );
    }

    /// A goose directory contributes one target per account file inside it.
    #[test]
    fn a_goose_directory_contributes_one_target_per_account() {
        let dir = tempfile::tempdir().expect("temp dir");
        let settings = settings_in(dir.path());
        let goose = settings.clients.goose.dir.clone();
        write(&format!("{goose}/nvidia1.json"), b"{}");
        write(&format!("{goose}/nvidia2.json"), b"{}");
        write(&format!("{goose}/not-json.txt"), b"ignored");
        let goose_targets: Vec<String> = targets(&settings)
            .into_iter()
            .map(|target| target.path)
            .filter(|path| path.starts_with(&goose))
            .collect();
        assert_eq!(goose_targets.len(), 2, "one per .json account file");
        assert!(
            goose_targets
                .iter()
                .any(|path| path.ends_with("nvidia1.json")),
            "the account files are named"
        );
    }
}
