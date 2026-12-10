//! Rust port of the `packager` binary (Go: `omega/cmd/packager/main.go`).
//!
//! Builds the OS packages from the binaries a release already produced.
//! Each argument names one binary as installed-name=path@arch; a name ending
//! in .service or .timer is a unit file shared by every architecture.
//! The output directory receives a .deb and an .rpm per architecture,
//! a Homebrew formula and a checksum manifest.

use std::collections::HashMap;
use std::env;

/// Known architectures this tool builds packages for.
const KNOWN_ARCHES: [&str; 2] = ["amd64", "arm64"];

/// Split "path@arch" into path and architecture.
/// If the suffix is not a known arch, defaults to "amd64".
fn split_arch(value: &str) -> (String, String) {
    if let Some(at) = value.rfind('@') {
        let arch = &value[at + 1..];
        if KNOWN_ARCHES.contains(&arch) {
            return (value[..at].to_string(), arch.to_string());
        }
    }
    (value.to_string(), "amd64".to_string())
}

fn main() {
    let args: Vec<String> = env::args().collect();

    let mut out_dir = "dist/packages";
    let mut maintainer = "Omega <noreply@example.com>".to_string();
    let mut version = String::new();

    let mut rest_args = Vec::new();

    // Parse flags: --out, --maintainer, --version
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                i += 1;
                if i < args.len() {
                    out_dir = &args[i];
                }
            }
            "--maintainer" => {
                i += 1;
                if i < args.len() {
                    maintainer = args[i].clone();
                }
            }
            "--version" => {
                i += 1;
                if i < args.len() {
                    version = args[i].clone();
                }
            }
            arg if arg.starts_with("--") => {
                eprintln!("unknown flag: {}", arg);
                std::process::exit(2);
            }
            _ => {
                rest_args.push(args[i].clone());
            }
        }
        i += 1;
    }

    // Architecture name mappings (deb_arch, rpm_arch)
    let arch_names: HashMap<&str, (&str, &str)> = [
        ("amd64", ("amd64", "x86_64")),
        ("arm64", ("arm64", "aarch64")),
    ]
    .iter()
    .cloned()
    .collect();

    let mut binaries: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut units: HashMap<String, String> = HashMap::new();

    for arg in &rest_args {
        let name = match arg.find('=') {
            Some(idx) => &arg[..idx],
            None => {
                eprintln!("expected name=path@arch, got {:?}", arg);
                std::process::exit(2);
            }
        };
        let rest = &arg[name.len() + 1..];
        let (path, arch) = split_arch(rest);

        if name.ends_with(".service") || name.ends_with(".timer") {
            units.insert(name.to_string(), path);
            continue;
        }

        let arch_entry = binaries.entry(arch).or_insert_with(HashMap::new);
        arch_entry.insert(name.to_string(), path);
    }

    if binaries.is_empty() {
        eprintln!(
            "usage: packager --out DIR [--maintainer WHO] name=path@arch [name=path@arch ...]"
        );
        std::process::exit(2);
    }

    let mut targets: Vec<omega_packaging::Target> = Vec::new();

    for arch in &["amd64", "arm64"] {
        if let Some(arch_binaries) = binaries.get(*arch) {
            if arch_binaries.is_empty() {
                continue;
            }
            if let Some(&(deb_arch, rpm_arch)) = arch_names.get(arch) {
                targets.push(omega_packaging::Target {
                    deb_arch: deb_arch.to_string(),
                    rpm_arch: rpm_arch.to_string(),
                    binaries: arch_binaries.clone(),
                });
            }
        }
    }

    if targets.is_empty() {
        eprintln!("no binaries to package");
        std::process::exit(2);
    }

    let options = omega_packaging::Options {
        version,
        output: out_dir.to_string(),
        targets,
        units,
        maintainer,
    };

    if let Err(e) = omega_packaging::build(options) {
        eprintln!("build failed: {}", e);
        std::process::exit(1);
    }

    if let Err(e) = omega_packaging::write_checksums(out_dir) {
        eprintln!("checksums failed: {}", e);
        std::process::exit(1);
    }

    println!("packages written to {}", out_dir);
}
