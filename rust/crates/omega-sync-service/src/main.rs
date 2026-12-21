//! CLI entry point. The legacy script names (`omega-sync.sh`,
//! `omega-handover.sh`, `omega-master.sh`, `omega-master-connect.sh`,
//! `omega-plist.sh`, `zellij-workspace`) are symlinks to this binary, so the
//! subcommand is chosen from `argv[0]` as well as the first argument.

use std::process::ExitCode;

use omega_sync_service::{VERSION, detect_role};

fn main() -> ExitCode {
    let argv0 = std::env::args().next().unwrap_or_default();
    let invoked = std::path::Path::new(&argv0)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let args: Vec<String> = std::env::args().skip(1).collect();

    let role = detect_role();
    let _ = role;

    let cmd = args.first().map(|s| s.as_str()).unwrap_or("daemon");
    match (invoked.as_str(), cmd) {
        (_, "version") | (_, "--version") | (_, "-v") => {
            println!("omega-sync-service {VERSION}");
            ExitCode::SUCCESS
        }
        (_, "help") | (_, "--help") | (_, "-h") => {
            println!("omega-sync-service <command> [args]\n\ncommands: daemon, status, version, help");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("omega-sync-service: command `{cmd}` is not wired up yet");
            ExitCode::from(2)
        }
    }
}
