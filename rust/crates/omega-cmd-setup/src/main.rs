//! Rust port of the `setup` binary (Go: `omega/cmd/setup/main.go`).
//!
//! This is the Windows installer: double-click it and the installation begins.
//! It requests administrator rights (the UAC prompt a normal setup shows), installs
//! the binaries into Program Files, registers the service and the sync task,
//! and records the install in Add/Remove Programs. `setup uninstall` reverses
//! all of it.

use std::env;
use std::process;

use omega_installer::{Options, ensure_elevated, install, uninstall};
use omega_setup::{install_dir, plan, write_binaries};

fn main() {
    let args: Vec<String> = env::args().collect();

    // On Windows: An unelevated run re-executes itself elevated, so the operator
    // sees one prompt and this process waits.
    // (On Unix, ensure_elevated is a no-op)
    if let Ok((elevated, wait_for_parent)) = ensure_elevated(&args[1..]) {
        if elevated {
            println!("waiting for the elevated setup to finish...");
            // On Windows, wait for the parent to complete
            let _ = wait_for_parent;
            return;
        }
    }

    // Dispatch based on arguments
    if args.len() > 1 {
        let cmd = &args[1];
        if cmd == "uninstall" {
            uninstall_cmd();
            return;
        }
        if cmd == "--dry-run" {
            dry_run_cmd();
            return;
        }
    }

    install_cmd();
}

fn install_cmd() {
    println!("Omega setup");

    let dir = install_dir("");
    println!("  install directory: {}", dir);

    for step in plan(&dir) {
        println!("  - {}", step.description);
    }

    // Write binaries (pass None for nil logger guard)
    if let Err(e) = write_binaries(&dir, None) {
        eprintln!("install failed: {}", e);
        process::exit(1);
    }

    println!();

    let options = Options {
        binary_path: format!("{}\\omega-autoservivces.exe", dir.replace('/', "\\")),
        install_dir: dir.clone(),
        ..Default::default()
    };

    let plan = match install(options) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("could not plan the service install: {}", e);
            process::exit(1);
        }
    };

    if let Err(e) = plan.apply(false) {
        eprintln!("service registration failed: {}", e);
        process::exit(1);
    }

    println!();
    println!("Omega is installed. The service starts with Windows; uninstall from");
    println!("Add/Remove Programs, or run `omega-setup.exe uninstall`.");
}

fn uninstall_cmd() {
    println!("Omega uninstall");

    let options = Options {
        ..Default::default()
    };

    let plan = match uninstall(options) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("could not plan the service uninstall: {}", e);
            process::exit(1);
        }
    };

    if let Err(e) = plan.apply(false) {
        eprintln!("service uninstall failed: {}", e);
        process::exit(1);
    }

    println!("Omega is uninstalled.");
}

fn dry_run_cmd() {
    // Create a plan for dry run
    let dir = install_dir("");
    println!("Omega setup (dry run)");
    println!("  install directory: {}", dir);

    for step in plan(&dir) {
        println!("  - {}", step.description);
    }

    println!();
    println!("This was a dry run. No changes were made.");
}
