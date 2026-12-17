//! Standalone driver for the `update` command group of `omega-auto-services`
//! (Go: `omega/cmd/auto-services`, `update check|apply|status|keygen|sign|verify`).
//!
//! Go keeps the self-update commands as a subcommand of the daemon binary.
//! This binary exposes the same surface on its own so an operator (or CI) can
//! check for, verify and install releases without starting the daemon. The
//! implementation is the same code the daemon uses: [`omega_agent_studio::updatecmd`].
//!
//! Configuration comes from the same settings file the daemon reads
//! (`update.enabled`, `update.manifest_url`, `update.public_key`, …). `verify`
//! is the one command that needs no settings: it checks an artifact against a
//! public key you pass explicitly.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let logger = omega_logging::Logger::default_logger();

    let config = match omega_agent_studio::Config::load() {
        Ok(config) => config,
        // `verify` is deliberately usable on a host with no settings at all:
        // it proves a signature against a key the operator hands it. Other
        // commands report "self-update is disabled" under a default config,
        // which is the honest answer when no settings file exists.
        Err(err) => {
            eprintln!("warning: settings not loaded ({err}); using defaults");
            omega_agent_studio::Config::default()
        }
    };

    ExitCode::from(omega_agent_studio::updatecmd::run_update_command(&args, &config, &logger) as u8)
}
