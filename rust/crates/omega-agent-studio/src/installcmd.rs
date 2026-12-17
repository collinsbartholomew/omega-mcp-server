//! The `install`/`uninstall` commands, ported from `internal/autosvc/updatecmd.go`
//! (`installUsage`, `runInstallerCommand`).
//!
//! Installing a system service needs root/Administrator; the check is explicit
//! so the failure explains itself. The plan itself — the unit file, the
//! periodic sync timer, the operator identity the scheduler needs — belongs to
//! `omega_installer`, which is the Rust port of `internal/installer`.

/// The usage text of the install group, Go's line for line.
///
/// Go: `func installUsage()`.
pub fn install_usage() {
    let lines = [
        "usage: omega-auto-services install|uninstall [--dry-run] [--user] [--no-timer] [--bin PATH]",
        "  --dry-run   print the plan without writing files or running commands",
        "  --user      install a per-user service (Linux user unit / macOS LaunchAgent)",
        "  --no-timer  do not install the periodic model-sync schedule",
        "  --bin PATH  binary to install (default: this executable)",
    ];
    use std::io::Write;
    let mut stderr = std::io::stderr().lock();
    for line in lines {
        let _ = writeln!(stderr, "{}", line);
    }
}

/// Whether this process may write a system service.
///
/// Go: `installer.IsPrivileged()`. Root is the unix answer; everywhere else
/// the installer decides from the platform's own privilege query.
#[cfg(unix)]
pub fn is_privileged() -> bool {
    // SAFETY: `geteuid` is libc's, which `std` already links on unix, and it
    // cannot fail.
    // libc's geteuid: 0 is root.
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    // SAFETY: `geteuid` is libc's, which `std` already links on unix, and it
    // cannot fail.
    unsafe { geteuid() == 0 }
}

/// On Windows the privilege check is the installer's (an elevated re-exec), so
/// the CLI does not second-guess it.
#[cfg(not(unix))]
pub fn is_privileged() -> bool {
    true
}

/// Implements `install` and `uninstall`. Returns the process exit code.
///
/// Go: `func runInstallerCommand(command string, args []string, logger
/// *slog.Logger) int`.
pub fn run_installer_command(
    command: &str,
    args: &[String],
    logger: &omega_logging::Logger,
) -> i32 {
    use omega_logging::Attr;
    let mut options = omega_installer::Options {
        with_timer: true,
        version: omega_version::string(),
        ..omega_installer::Options::default()
    };
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--dry-run" => options.dry_run = true,
            "--user" => options.user = true,
            "--no-timer" => options.with_timer = false,
            "--bin" => {
                if index + 1 >= args.len() {
                    eprintln!("--bin requires a path");
                    return 2;
                }
                options.binary_path = args[index + 1].clone();
                index += 1;
            }
            _ => {
                install_usage();
                return 2;
            }
        }
        index += 1;
    }

    // Go: `installer.EnsureElevated(os.Args[1:])`. On unix that is a no-op; on
    // Windows a setup that needs Administrator re-executes itself elevated and
    // this process waits for the elevated child's verdict.
    match omega_installer::ensure_elevated(args) {
        Ok((true, _)) => {
            logger.info("waiting for the elevated setup to finish", &[]);
            return 0;
        }
        Ok((false, _)) => {}
        Err(error) => {
            logger.error(
                "could not request administrator rights",
                &[Attr::string("error", error)],
            );
            return 1;
        }
    }

    let timer = options.with_timer;
    let user_scope = options.user;
    let binary = options.binary_path.clone();
    let dry_run = options.dry_run;
    let plan = if command == "uninstall" {
        omega_installer::uninstall(options)
    } else {
        omega_installer::install(options)
    };
    let plan = match plan {
        Ok(plan) => plan,
        Err(error) => {
            logger.error(
                "could not build the install plan",
                &[Attr::string("error", error)],
            );
            return 1;
        }
    };
    // Go: a plan that writes privileged locations is refused unless the caller
    // is root (or asked for a per-user service, or only wanted the plan).
    if plan.needs_root && !is_privileged() && !dry_run {
        eprintln!(
            "this install writes a system service and must run as root/Administrator (try sudo, or --user for a per-user service)"
        );
        return 1;
    }
    if dry_run {
        print!("{}", plan.summary());
    }
    if let Err(error) = plan.apply(dry_run) {
        logger.error(
            &format!("{command} failed"),
            &[Attr::string("error", error)],
        );
        return 1;
    }
    if !dry_run {
        logger.info(
            &format!("{command} complete"),
            &[
                Attr::string("binary", binary),
                Attr::string("user", user_scope.to_string()),
                Attr::string("timer", timer.to_string()),
            ],
        );
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_parser_rejects_an_unknown_flag() {
        // The parser returns 2 (Go's usage exit code) for an unknown flag, and
        // 2 for `--bin` without a path.
        let logger = omega_logging::Logger::default_logger();
        assert_eq!(
            run_installer_command("install", &["--wat".to_string()], &logger),
            2
        );
        assert_eq!(
            run_installer_command("install", &["--bin".to_string()], &logger),
            2
        );
    }

    /// A dry run prints the plan and touches nothing: the installer's own
    /// dry-run is the guarantee, and the CLI must reach it.
    #[test]
    fn a_dry_run_reaches_the_installer_plan() {
        let logger = omega_logging::Logger::default_logger();
        let code = run_installer_command("install", &["--dry-run".to_string()], &logger);
        // The plan's Apply is a no-op in dry-run mode, so the command succeeds
        // even when the caller has no privileges.
        assert_eq!(code, 0, "a dry run must never fail for want of privileges");
    }
}
