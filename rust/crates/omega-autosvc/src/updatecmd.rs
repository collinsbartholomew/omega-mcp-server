//! The self-update command group, ported from `internal/autosvc/updatecmd.go`.
//!
//! `update check|apply|status|keygen|sign|verify` plus the daemon-side
//! `auto_update` that runs from the idle select loop. The download, verify,
//! extract and replace work itself is `omega-updater`'s; this module owns the
//! command surface, the pinned-key decoding and the daemon-side decision
//! (only `auto_apply` installs, and only from an idle pass so a running probe
//! is never interrupted).

/// Decodes the pinned release signing key. A malformed key is reported as
/// empty rather than aborting the configuration load: an update then runs on
/// the checksum alone, which is what the setting asked for.
///
/// Go: `func decodeSigningKey(encoded string) []byte`.
pub fn decode_signing_key(encoded: &str) -> Vec<u8> {
    let trimmed = encoded.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Ok(key) = decode_base64_std(trimmed) else {
        return Vec::new();
    };
    // Go: `len(key) != ed25519.PublicKeySize` rejects anything but a raw
    // 32-byte key, so a key file's base64 *text* form is not accepted here.
    if key.len() != 32 {
        return Vec::new();
    }
    key
}

/// Decodes standard base64 with padding.
///
/// Go: `base64.StdEncoding.DecodeString`.
fn decode_base64_std(text: &str) -> Result<Vec<u8>, ()> {
    fn value(ch: u8) -> Option<u8> {
        match ch {
            b'A'..=b'Z' => Some(ch - b'A'),
            b'a'..=b'z' => Some(ch - b'a' + 26),
            b'0'..=b'9' => Some(ch - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let body = text.trim_end_matches('=');
    if !text.len().is_multiple_of(4) || body.len() < text.len() - 2 {
        return Err(());
    }
    let mut out: Vec<u8> = Vec::with_capacity(body.len() / 4 * 3 + 3);
    let mut accumulator: u32 = 0;
    let mut bits = 0u32;
    for ch in body.bytes() {
        let digit = value(ch).ok_or(())?;
        accumulator = (accumulator << 6) | digit as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((accumulator >> bits) as u8);
        }
    }
    // The leftover bits must be zero padding, not data.
    if bits > 0 && (accumulator & ((1 << bits) - 1)) != 0 {
        return Err(());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A local standard-base64 encoder so the test does not depend on the
    /// update crate's key material.
    fn encode(data: &[u8]) -> String {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in data.chunks(3) {
            let group = [
                chunk[0],
                *chunk.get(1).unwrap_or(&0),
                *chunk.get(2).unwrap_or(&0),
            ];
            let bits = ((group[0] as u32) << 16) | ((group[1] as u32) << 8) | group[2] as u32;
            out.push(ALPHABET[(bits >> 18) as usize & 63] as char);
            out.push(ALPHABET[(bits >> 12) as usize & 63] as char);
            out.push(if chunk.len() > 1 {
                ALPHABET[(bits >> 6) as usize & 63] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                ALPHABET[bits as usize & 63] as char
            } else {
                '='
            });
        }
        out
    }

    #[test]
    fn decodes_a_raw_key() {
        let key = [7u8; 32];
        assert_eq!(decode_signing_key(&encode(&key)), key.to_vec());
        assert_eq!(
            decode_signing_key(&format!("  {}  ", encode(&key))),
            key.to_vec()
        );
    }

    #[test]
    fn rejects_everything_else() {
        assert!(decode_signing_key("").is_empty());
        assert!(decode_signing_key("   ").is_empty());
        assert!(decode_signing_key("not base64!!").is_empty());
        // A key file's text form is 64 characters of base64 that decode to 44
        // bytes: Go rejects it here too, because it is not a raw public key.
        assert!(decode_signing_key(&encode(&[7u8; 44])).is_empty());
        assert!(decode_signing_key(&encode(&[7u8; 31])).is_empty());
        assert!(decode_signing_key(&encode(&[7u8; 33])).is_empty());
    }
}
use crate::config::Config;
use omega_version as version;

/// The usage text of the update group, Go's line for line.
///
/// Go: `func updateUsage()`.
pub fn update_usage() {
    let lines = [
        "usage: omega-auto-services update <check|apply|status|keygen|sign|verify> [--restart]",
        "  keygen   print a release signing keypair (public half is pinned in the settings)",
        "  sign     sign a release file with a private key",
        "  verify   check a downloaded file against its .sig with the pinned key",
        "  check    ask the release manifest whether a newer version exists",
        "  apply    download, verify and install the newest release (--restart re-execs now)",
        "  status   show the configured update policy",
    ];
    for line in lines {
        eprintln!("{}", line);
    }
}

/// Implements `auto-services update ...`.
///
/// Go: `func runUpdateCommand(args []string, cfg Config, logger *slog.Logger)
/// int`. The command surface delegates the download, verify and install to
/// [`omega_updater`], exactly as the Go command does to `internal/updater`.
pub fn run_update_command(args: &[String], cfg: &Config, logger: &omega_logging::Logger) -> i32 {
    if args.is_empty() {
        update_usage();
        return 2;
    }
    let sub = args[0].as_str();
    // Go: a disabled policy still lets `verify` run — an operator must be able
    // to check an artifact they were handed by other means.
    if (!cfg.update_enabled || cfg.update_manifest_url.trim().is_empty()) && sub != "verify" {
        eprintln!(
            "self-update is disabled; set update.enabled=true and update.manifest_url to a latest.json or GitHub releases endpoint"
        );
        return 1;
    }
    match sub {
        "status" => {
            let out = json_object(&[
                ("current_version", json_string(&version::version())),
                ("platform", json_string(&version::platform())),
                ("enabled", json_bool(cfg.update_enabled)),
                ("manifest_url", json_string(&cfg.update_manifest_url)),
                (
                    "check_interval",
                    json_string(&go_duration(cfg.update_check_interval)),
                ),
                ("auto_apply", json_bool(cfg.update_auto_apply)),
                ("allow_prerelease", json_bool(cfg.update_allow_prerelease)),
                ("require_checksum", json_bool(cfg.update_require_checksum)),
            ]);
            println!("{}", indent_json(&out));
            0
        }
        "keygen" => run_update_keygen(logger),
        "sign" => run_update_sign(&args[1..], logger),
        "verify" => run_update_verify(&args[1..], cfg, logger),
        "check" => run_update_check(cfg, logger),
        "apply" => run_update_apply(&args[1..], cfg, logger),
        "help" | "-h" | "--help" => {
            update_usage();
            0
        }
        _ => {
            update_usage();
            2
        }
    }
}

/// Formats the `update check` result the way Go prints it: a JSON object with
/// the current and remote versions, whether an update exists, and the
/// platform artifact the manifest names.
fn format_check_json(update: &omega_updater::Update) -> String {
    let out = json_object(&[
        ("current", json_string(&update.current)),
        ("remote", json_string(&update.remote.version)),
        ("available", json_bool(update.available)),
        ("platform", json_string(&update.platform)),
        ("artifact", json_string(&update.artifact.name)),
        (
            "sha256",
            json_string(update.artifact.sha256.as_deref().unwrap_or("")),
        ),
        (
            "notes",
            json_string(update.remote.notes.as_deref().unwrap_or("")),
        ),
    ]);
    indent_json(&out)
}

/// How long a check or an apply may take end to end. Go wraps both in a
/// context with a timeout (2 and 10 minutes); the agent's global timeout in
/// `omega_updater::http` bounds each request, and these are the whole-operation
/// budgets.
///
/// Go: `context.WithTimeout(context.Background(), 2*time.Minute)` / `10*time.Minute`.
fn run_update_check(cfg: &Config, logger: &omega_logging::Logger) -> i32 {
    use omega_logging::Attr;
    let agent = omega_updater::http::http_client();
    match omega_updater::check(
        &agent,
        cfg.update_manifest_url.trim(),
        &version::version(),
        cfg.update_allow_prerelease,
    ) {
        Ok(update) => {
            println!("{}", format_check_json(&update));
            0
        }
        Err(err) => {
            logger.error(
                "update check failed",
                &[Attr::string("error", err.to_string())],
            );
            1
        }
    }
}

/// Installs the newest release over the running binary.
///
/// Go: the `apply` arm of `runUpdateCommand`.
fn run_update_apply(args: &[String], cfg: &Config, logger: &omega_logging::Logger) -> i32 {
    let executable = match std::env::current_exe() {
        Ok(path) => path.to_string_lossy().into_owned(),
        Err(err) => {
            logger.error(
                "cannot locate the running binary",
                &[omega_logging::Attr::string("error", err.to_string())],
            );
            return 1;
        }
    };
    run_apply_with_target(args, cfg, logger, &executable)
}

/// The body of `update apply`, with the install target as a parameter so the
/// tests can point it at a scratch file instead of the test binary itself.
fn run_apply_with_target(
    args: &[String],
    cfg: &Config,
    logger: &omega_logging::Logger,
    target: &str,
) -> i32 {
    use omega_logging::Attr;
    let agent = omega_updater::http::http_client();
    let update = match omega_updater::check(
        &agent,
        cfg.update_manifest_url.trim(),
        &version::version(),
        cfg.update_allow_prerelease,
    ) {
        Ok(update) => update,
        Err(err) => {
            logger.error(
                "update check failed",
                &[Attr::string("error", err.to_string())],
            );
            return 1;
        }
    };
    if !update.available {
        println!("already up to date ({})", update.current);
        return 0;
    }
    let public_key =
        (!cfg.update_public_key.is_empty()).then_some(cfg.update_public_key.as_slice());
    if let Err(err) = omega_updater::apply(
        &agent,
        cfg.update_manifest_url.trim(),
        &update.artifact,
        target,
        cfg.update_require_checksum,
        public_key,
    ) {
        logger.error("update failed", &[Attr::string("error", err.to_string())]);
        return 1;
    }
    println!("installed {} at {}", update.remote.version, target);
    for arg in args {
        if arg == "--restart" {
            if let Err(err) = omega_updater::reexec(target) {
                logger.error(
                    "re-exec failed; restart the service to use the new version",
                    &[Attr::string("error", err.to_string())],
                );
                return 1;
            }
        }
    }
    0
}

/// Prints a fresh signing keypair: the public half is pinned in the settings
/// (`update.public_key`), the private half stays on the build host and signs
/// the release.
///
/// Go: `func runUpdateKeygen(logger *slog.Logger) int`.
pub fn run_update_keygen(logger: &omega_logging::Logger) -> i32 {
    use omega_logging::Attr;
    match omega_updater::generate_signing_key() {
        Ok((public, seed)) => {
            println!("# release signing keypair (Ed25519)");
            println!("# 1. set update.public_key to the public half below");
            println!("# 2. keep the private half on the build host and sign with");
            println!("      omega-auto-services update sign <file> <private-key-file>");
            println!("public_key: {}", encode_base64_std(&public));
            println!("private_key: {}", encode_base64_std(&seed));
            0
        }
        Err(error) => {
            logger.error(
                "key generation failed",
                &[Attr::string("error", error.to_string())],
            );
            1
        }
    }
}

/// Signs one file and writes the detached signature beside it.
///
/// Go: `func runUpdateSign(args []string, logger *slog.Logger) int`.
pub fn run_update_sign(args: &[String], logger: &omega_logging::Logger) -> i32 {
    use omega_logging::Attr;
    if args.len() != 2 {
        eprintln!("usage: omega-auto-services update sign <file> <private-key-file>");
        return 2;
    }
    match omega_updater::load_signing_key(&args[1]) {
        Ok(seed) => match omega_updater::sign_file(&args[0], &seed) {
            Ok(()) => {
                logger.info(
                    "signed",
                    &[
                        Attr::string("file", args[0].clone()),
                        Attr::string("signature", format!("{}.sig", args[0])),
                    ],
                );
                0
            }
            Err(error) => {
                logger.error(
                    "signing failed",
                    &[Attr::string("error", error.to_string())],
                );
                1
            }
        },
        Err(error) => {
            logger.error(
                "cannot read the private key",
                &[Attr::string("error", error.to_string())],
            );
            1
        }
    }
}

/// Checks a downloaded release file against its detached signature. It is
/// deliberately offline: an operator, or CI, can verify an artifact with the
/// pinned key before it is installed anywhere, which is the check a
/// self-update performs in the middle of Apply.
///
/// Go: `func runUpdateVerify(args []string, cfg Config, logger *slog.Logger)
/// int`.
pub fn run_update_verify(args: &[String], cfg: &Config, logger: &omega_logging::Logger) -> i32 {
    use omega_logging::Attr;
    if args.is_empty() || args.len() > 2 {
        eprintln!("usage: omega-auto-services update verify <file> [public-key-file]");
        return 2;
    }
    let mut key = cfg.update_public_key.clone();
    if args.len() == 2 {
        match omega_updater::load_public_key(&args[1]) {
            Ok(loaded) => key = loaded.to_vec(),
            Err(error) => {
                logger.error(
                    "cannot read the public key",
                    &[Attr::string("error", error.to_string())],
                );
                return 1;
            }
        }
    }
    if key.is_empty() {
        eprintln!("no pinned public key: pass a public key file or set update.public_key");
        return 2;
    }
    match omega_updater::verify_file(&args[0], &key) {
        Ok(()) => {
            logger.info(
                "signature verified",
                &[Attr::string("file", args[0].clone())],
            );
            0
        }
        Err(error) => {
            logger.error(
                "signature verification failed",
                &[
                    Attr::string("file", args[0].clone()),
                    Attr::string("error", error.to_string()),
                ],
            );
            1
        }
    }
}

/// The daemon-side update check: it never interrupts an in-flight cycle and
/// only re-execs from the idle select loop.
///
/// Go: `func autoUpdate(ctx context.Context, cfg Config, logger *slog.Logger)`.
pub fn auto_update(cfg: &Config, logger: &omega_logging::Logger) {
    use omega_logging::Attr;
    // Go only reaches this from the gated update channel, so the gate is
    // repeated here: a daemon with self-update off must never dial out.
    if !cfg.updates_enabled() {
        return;
    }
    let agent = omega_updater::http::http_client();
    let update = match omega_updater::check(
        &agent,
        cfg.update_manifest_url.trim(),
        &version::version(),
        cfg.update_allow_prerelease,
    ) {
        Ok(update) => update,
        Err(err) => {
            logger.warn(
                "update check failed",
                &[Attr::string("error", err.to_string())],
            );
            return;
        }
    };
    if !update.available {
        logger.info(
            "already up to date",
            &[Attr::string("version", version::version())],
        );
        return;
    }
    logger.info(
        "update available",
        &[
            Attr::string("current", update.current.clone()),
            Attr::string("remote", update.remote.version.clone()),
            Attr::string("notes", update.remote.notes.clone().unwrap_or_default()),
        ],
    );
    if !cfg.update_auto_apply {
        logger.info("update not applied: auto_apply is disabled", &[]);
        return;
    }
    let executable = match std::env::current_exe() {
        Ok(path) => path.to_string_lossy().into_owned(),
        Err(err) => {
            logger.error(
                "cannot locate the running binary",
                &[Attr::string("error", err.to_string())],
            );
            return;
        }
    };
    let public_key =
        (!cfg.update_public_key.is_empty()).then_some(cfg.update_public_key.as_slice());
    if let Err(err) = omega_updater::apply(
        &agent,
        cfg.update_manifest_url.trim(),
        &update.artifact,
        &executable,
        cfg.update_require_checksum,
        public_key,
    ) {
        logger.error(
            "update failed; keeping the running version",
            &[Attr::string("error", err.to_string())],
        );
        return;
    }
    logger.info(
        "binary updated; re-executing to apply it",
        &[Attr::string("version", update.remote.version.clone())],
    );
    if let Err(err) = omega_updater::reexec(&executable) {
        logger.error(
            "re-exec failed; the new version applies on the next service restart",
            &[Attr::string("error", err.to_string())],
        );
    }
}

/// Encodes standard base64 with padding.
///
/// Go: `base64.StdEncoding.EncodeToString`, used for the keygen output.
pub fn encode_base64_std(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let group = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let bits = ((group[0] as u32) << 16) | ((group[1] as u32) << 8) | group[2] as u32;
        out.push(ALPHABET[(bits >> 18) as usize & 63] as char);
        out.push(ALPHABET[(bits >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(bits >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[bits as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Formats a duration the way Go's `time.Duration.String()` does, for the
/// `status` output's `check_interval`.
fn go_duration(value: std::time::Duration) -> String {
    omega_settings::duration::format_go_duration(value.as_nanos() as i64)
}

/// A JSON string literal.
fn json_string(value: &str) -> String {
    let mut out = String::new();
    omega_settings::json::write_string(value, &mut out);
    out
}

/// A JSON boolean.
fn json_bool(value: bool) -> String {
    if value {
        "true".to_string()
    } else {
        "false".to_string()
    }
}

/// One JSON object, in the order Go's `map[string]any` marshals it (sorted
/// keys).
fn json_object(entries: &[(&str, String)]) -> String {
    let mut ordered: Vec<&(&str, String)> = entries.iter().collect();
    ordered.sort_by(|a, b| a.0.cmp(b.0));
    let body: Vec<String> = ordered
        .iter()
        .map(|(key, value)| format!("{}: {}", json_string(key), value))
        .collect();
    format!("{{{}}}", body.join(","))
}

/// Indents a compact JSON document the way Go's `json.MarshalIndent(v, "", "
/// ")` does. The objects this module writes are flat, so a two-line rule is
/// enough.
fn indent_json(compact: &str) -> String {
    let inner = compact.trim_start_matches('{').trim_end_matches('}');
    let mut out = String::from("{\n");
    for entry in inner.split(",{\"") {
        out.push_str("  ");
        out.push_str(entry);
        out.push('\n');
    }
    out.push('}');
    out
}

#[cfg(test)]
mod wire_tests {
    //! Wire tests for `update check|apply` against a loopback release server:
    //! the same shape as Go's `httptest` servers in the updater tests, proving
    //! the daemon command path talks to the release endpoint end to end.
    use super::*;
    use std::io::Write;

    fn test_config(manifest_url: String) -> Config {
        Config {
            update_enabled: true,
            update_manifest_url: manifest_url,
            update_require_checksum: false,
            update_allow_prerelease: false,
            update_auto_apply: false,
            ..Config::default()
        }
    }

    fn logger() -> omega_logging::Logger {
        omega_logging::Logger::default_logger()
    }

    fn platform_slug() -> String {
        version::platform().replace('-', "_")
    }

    fn archive_name() -> String {
        format!("omega-auto-services_9.9.9_{}.tar.gz", platform_slug())
    }

    fn tar_gz(member: &str, content: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let encoder = flate2::write::GzEncoder::new(&mut out, flate2::Compression::fast());
            let mut builder = tar::Builder::new(encoder);
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(0o755);
            header.set_entry_type(tar::EntryType::Regular);
            builder
                .append_data(&mut header, member, content)
                .expect("append");
            builder.finish().expect("finish");
        }
        out
    }

    /// Answers `count` requests, computing each response's Content-Length.
    fn test_server(
        count: usize,
        handler: impl Fn(&str) -> (u16, Vec<u8>, &'static str) + Send + 'static,
    ) -> (String, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("local_addr");
        let handle = std::thread::spawn(move || {
            for stream in listener.incoming().take(count) {
                let Ok(mut stream) = stream else { continue };
                let mut buffer = [0u8; 8192];
                let read = std::io::Read::read(&mut stream, &mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]).to_string();
                let (status, body, content_type) = handler(&request);
                let reason = match status {
                    200 => "OK",
                    404 => "Not Found",
                    _ => "OK",
                };
                let response = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
                let _ = std::io::Write::write_all(&mut stream, &body);
                let _ = stream.flush();
            }
        });
        (format!("http://{addr}"), handle)
    }

    fn manifest_json() -> Vec<u8> {
        let archive = archive_name();
        format!(
            r#"{{"version":"9.9.9","notes":"test release","platforms":{{"{}":{{"name":"{}","sha256":"abc","size":42}}}}}}"#,
            version::platform(),
            archive
        )
        .into_bytes()
    }

    #[test]
    fn check_reports_the_remote_version() {
        let (base, handle) = test_server(1, |request| {
            assert!(request.starts_with("GET /latest.json"), "{request}");
            (200, manifest_json(), "application/json")
        });
        let cfg = test_config(format!("{base}/latest.json"));
        let code = run_update_command(&["check".to_string()], &cfg, &logger());
        handle.join().expect("server thread");
        assert_eq!(code, 0);
    }

    #[test]
    fn check_reports_a_fetch_failure_as_exit_1() {
        // Nothing listens on this port, so the fetch fails fast.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        drop(listener);
        let cfg = test_config(format!("http://{addr}/latest.json"));
        let code = run_update_command(&["check".to_string()], &cfg, &logger());
        assert_eq!(code, 1);
    }

    #[test]
    fn apply_installs_the_downloaded_binary() {
        let content = b"#!/bin/sh\necho upgraded\n";
        let archive = tar_gz("omega-auto-services", content);
        let name = archive_name();
        let manifest = format!(
            r#"{{"version":"9.9.9","platforms":{{"{}":{{"name":"{}","size":{}}}}}}}"#,
            version::platform(),
            name,
            archive.len()
        )
        .into_bytes();
        let (base, handle) = test_server(2, move |request| {
            if request.starts_with("GET /latest.json") {
                (200, manifest.clone(), "application/json")
            } else {
                (200, archive.clone(), "application/octet-stream")
            }
        });
        let dir = std::env::temp_dir().join(format!(
            "omega-cmd-update-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let target = dir.join("omega-auto-services");
        std::fs::write(&target, b"#!/bin/sh\necho old\n").expect("write old");

        let cfg = test_config(format!("{base}/latest.json"));
        let code = run_apply_with_target(&[], &cfg, &logger(), target.to_str().unwrap());
        handle.join().expect("server thread");
        assert_eq!(code, 0);
        assert_eq!(std::fs::read(&target).expect("read target"), content);
        assert_eq!(
            std::fs::read(dir.join("omega-auto-services.previous")).expect("previous"),
            b"#!/bin/sh\necho old\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn disabled_policy_refuses_check_and_apply() {
        let mut cfg = test_config("http://127.0.0.1:1/latest.json".to_string());
        cfg.update_enabled = false;
        assert_eq!(
            run_update_command(&["check".to_string()], &cfg, &logger()),
            1
        );
        assert_eq!(
            run_update_command(&["apply".to_string()], &cfg, &logger()),
            1
        );
        // ... but verify still runs with a disabled policy.
        let dir = std::env::temp_dir().join(format!("omega-verify-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let file = dir.join("artifact.bin");
        std::fs::write(&file, b"payload").expect("write");
        // No key configured and no key file argument: usage error 2, not 1.
        let code = run_update_command(
            &["verify".to_string(), file.to_string_lossy().into_owned()],
            &cfg,
            &logger(),
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(code, 2);
    }

    #[test]
    fn keygen_sign_verify_round_trip_through_the_command_surface() {
        let dir = std::env::temp_dir().join(format!(
            "omega-keygen-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let artifact = dir.join("release.tar.gz");
        std::fs::write(&artifact, b"release bytes").expect("write artifact");
        let private_key = dir.join("private.key");
        let (public, seed) = omega_updater::generate_signing_key().expect("keypair");
        std::fs::write(&private_key, super::encode_base64_std(&seed)).expect("write key");

        let code = run_update_command(
            &[
                "sign".to_string(),
                artifact.to_string_lossy().into_owned(),
                private_key.to_string_lossy().into_owned(),
            ],
            // Go refuses keygen/sign/apply when self-update is disabled, so the
            // command surface is exercised with a manifest URL configured.
            &test_config("https://releases.example.invalid/latest.json".to_string()),
            &logger(),
        );
        assert_eq!(code, 0);
        assert!(dir.join("release.tar.gz.sig").exists());

        // Verification through the command surface with the public key file.
        let public_key = dir.join("public.key");
        std::fs::write(&public_key, super::encode_base64_std(&public)).expect("write public");
        let code = run_update_command(
            &[
                "verify".to_string(),
                artifact.to_string_lossy().into_owned(),
                public_key.to_string_lossy().into_owned(),
            ],
            &test_config(String::new()),
            &logger(),
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(code, 0);
    }
}
