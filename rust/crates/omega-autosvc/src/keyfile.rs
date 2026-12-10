//! Legacy per-account key files, ported from `internal/autosvc/keyfile.go`
//! (plus `firstExportedVarName`, which lives in `providerjson.go` but belongs
//! to the same concern).
//!
//! A key file is a shell fragment: `export NVIDIA_NIM_API_KEY=nvapi-...`,
//! optionally quoted, optionally with a trailing comment. The parser is
//! deliberately naive — it reads the file, it never executes anything — and
//! the rules that matter are quote stripping, the ` #`/`\t#` comment cut for
//! *unquoted* values, and last-assignment-wins.

use std::fs;
use std::path::Path;

use crate::config::Provider;
use crate::files::read_limited;

/// Reads the value of `var_name` from a legacy key file.
///
/// Go: `func readKeyFile(path, varName string) (string, error)`.
///
/// # Errors
///
/// The read error, or the Go message
/// `"<varName> not found in <path>"` when the file carries no usable
/// assignment for that variable.
pub fn read_key_file(path: &str, var_name: &str) -> Result<String, String> {
    let data = read_limited(path, 1 << 20)?;
    let text = String::from_utf8_lossy(&data);
    let mut value = String::new();
    let mut found = false;
    for raw_line in text.split('\n') {
        let mut line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("export") {
            if let Some(first) = rest.chars().next() {
                if first == ' ' || first == '\t' {
                    line = rest.trim();
                }
            }
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != var_name {
            continue;
        }
        let mut val = val.trim().to_string();
        let mut quoted = false;
        if val.len() >= 2 {
            let bytes = val.as_bytes();
            let first = bytes[0];
            let last = bytes[val.len() - 1];
            if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
                val = val[1..val.len() - 1].to_string();
                quoted = true;
            }
        }
        if !quoted {
            if let Some(cut) = val.find(" #") {
                val = val[..cut].trim().to_string();
            }
            if let Some(cut) = val.find("\t#") {
                val = val[..cut].trim().to_string();
            }
        }
        value = val;
        found = true;
    }
    if !found || value.is_empty() {
        return Err(format!("{} not found in {}", var_name, path));
    }
    Ok(value)
}

/// Returns the name of the first variable a key file exports.
///
/// Go: `func firstExportedVarName(path string) (string, error)`.
///
/// # Errors
///
/// The read error, or the Go message
/// `"no exported variable found in <path>"`.
pub fn first_exported_var_name(path: &str) -> Result<String, String> {
    let data = read_limited(path, 1 << 20)?;
    let text = String::from_utf8_lossy(&data);
    for raw_line in text.split('\n') {
        let mut line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("export") {
            line = rest.trim();
        }
        let Some((name, _)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim();
        if !name.is_empty() {
            return Ok(name.to_string());
        }
    }
    Err(format!("no exported variable found in {}", path))
}

/// Warns about a key file whose mode lets group or others read it.
///
/// Go: `func checkKeyPermissions(path string, logger *slog.Logger)`. The
/// permission bits are consulted only on unix: on Windows `os.FileMode` is
/// synthesized from the read-only attribute and a warning there would be
/// noise.
#[cfg(unix)]
pub fn check_key_permissions(path: &str, logger: &omega_logging::Logger) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(info) = fs::metadata(Path::new(path)) else {
        return;
    };
    let mode = info.permissions().mode();
    if mode & 0o077 != 0 {
        logger.warn(
            "key file is readable by group or others",
            &[
                omega_logging::Attr::string("path", path),
                omega_logging::Attr::string("mode", format!("{:04o}", mode & 0o7777)),
            ],
        );
    }
}

/// The Windows no-op: mode bits do not exist there, so nothing is checked.
///
/// Go: the early `return` at the top of `checkKeyPermissions`.
#[cfg(not(unix))]
pub fn check_key_permissions(_path: &str, _logger: &omega_logging::Logger) {}

/// Resolves the credential of one provider: its inline key when it has one,
/// otherwise the value of its key file.
///
/// Go: `func loadProviderKey(provider Provider, logger *slog.Logger) (string,
/// error)`. Key files name their variable after the account
/// (`NVIDIA_NIM_API_KEY`, `NVIDIA_NIM_API_KEY_2`, ... and
/// `TOKEN_HARBOR_API_KEY[_N]` for Token Harbor); the historical default keeps
/// providers without an explicit `KeyVar` working.
///
/// # Errors
///
/// The error text Go produces: `"no API key configured for provider <id> (no
/// env key, no key file)"`, or `"provider <id>: <read error>"`.
pub fn load_provider_key(provider: &Provider, logger: &omega_logging::Logger) -> Result<String, String> {
    if !provider.key.is_empty() {
        return Ok(provider.key.clone());
    }
    if provider.key_file.is_empty() {
        return Err(format!(
            "no API key configured for provider {} (no env key, no key file)",
            provider.id
        ));
    }
    let var_name = if provider.key_var.is_empty() {
        "NVIDIA_NIM_API_KEY".to_string()
    } else {
        provider.key_var.clone()
    };
    check_key_permissions(&provider.key_file, logger);
    read_key_file(&provider.key_file, &var_name)
        .map_err(|error| format!("provider {}: {}", provider.id, error))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, content: &str) -> String {
        let path = dir.join(name);
        fs::write(&path, content).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn reads_every_go_spelling() {
        let dir = tempfile::tempdir().unwrap();
        let cases = [
            ("plain", "NVIDIA_NIM_API_KEY=nvapi-one\n", Ok("nvapi-one")),
            (
                "export double quotes",
                "export NVIDIA_NIM_API_KEY=\"nvapi-two\"\n",
                Ok("nvapi-two"),
            ),
            (
                "export single quotes",
                "export NVIDIA_NIM_API_KEY='nvapi-three'\n",
                Ok("nvapi-three"),
            ),
            (
                "crlf and spaces",
                "  NVIDIA_NIM_API_KEY = nvapi-four  \r\n",
                Ok("nvapi-four"),
            ),
            (
                "comments and other vars",
                "# comment\nOTHER=x\nNVIDIA_NIM_API_KEY=nvapi-five\n",
                Ok("nvapi-five"),
            ),
            (
                "last wins",
                "NVIDIA_NIM_API_KEY=nvapi-first\nNVIDIA_NIM_API_KEY=nvapi-last\n",
                Ok("nvapi-last"),
            ),
            (
                "inline comment",
                "NVIDIA_NIM_API_KEY=nvapi-six # rotate soon\n",
                Ok("nvapi-six"),
            ),
            (
                "tab inline comment",
                "NVIDIA_NIM_API_KEY=nvapi-seven\t# rotate soon\n",
                Ok("nvapi-seven"),
            ),
            (
                "quoted spaces",
                "NVIDIA_NIM_API_KEY='nvapi with spaces'\n",
                Ok("nvapi with spaces"),
            ),
            (
                "no trailing newline",
                "NVIDIA_NIM_API_KEY=nvapi-eight",
                Ok("nvapi-eight"),
            ),
            (
                "double export spacing",
                "export   NVIDIA_NIM_API_KEY=nvapi-nine\n",
                Ok("nvapi-nine"),
            ),
            ("empty value", "NVIDIA_NIM_API_KEY=\n", Err("empty")),
            ("missing", "OTHER=value\n", Err("missing")),
            (
                "wrong var",
                "NVIDIA_NIM_API_KEY_2=nvapi-other\n",
                Err("wrong"),
            ),
            (
                "not exported correctly",
                "exportNVIDIA_NIM_API_KEY=nvapi-ten\n",
                Err("glued"),
            ),
            (
                "only empty quotes",
                "NVIDIA_NIM_API_KEY=''\n",
                Err("quotes"),
            ),
        ];
        for (name, content, want) in cases {
            let path = write(dir.path(), "nim.env", content);
            let got = read_key_file(&path, "NVIDIA_NIM_API_KEY");
            match want {
                Ok(value) => assert_eq!(got.as_deref(), Ok(value), "{name}"),
                Err(_) => assert!(got.is_err(), "{name}: expected an error, got {got:?}"),
            }
        }
    }

    #[test]
    fn first_exported_var_name_ignores_comments() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(
            dir.path(),
            "k.env",
            "# a comment\n\nexport TOKEN_HARBOR_API_KEY=thk_one\n",
        );
        assert_eq!(
            first_exported_var_name(&path).unwrap(),
            "TOKEN_HARBOR_API_KEY"
        );
        let path = write(dir.path(), "none.env", "# only a comment\nplain text\n");
        assert!(first_exported_var_name(&path).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn warns_about_a_group_readable_key_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "nim.env", "NVIDIA_NIM_API_KEY=nvapi-secret\n");
        let sink = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let logger = omega_logging::Logger::new(omega_logging::Level::Warn, {
            let sink = sink.clone();
            move |line: &str| sink.lock().unwrap().push_str(line)
        });
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        check_key_permissions(&path, &logger);
        let logs = sink.lock().unwrap();
        assert!(logs.contains("readable by group or others"), "{logs}");
        assert!(!logs.contains("nvapi-secret"), "secret leaked: {logs}");
    }

    #[cfg(unix)]
    #[test]
    fn stays_quiet_for_a_private_key_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "nim.env", "NVIDIA_NIM_API_KEY=nvapi-secret\n");
        let sink = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let logger = omega_logging::Logger::new(omega_logging::Level::Warn, {
            let sink = sink.clone();
            move |line: &str| sink.lock().unwrap().push_str(line)
        });
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        check_key_permissions(&path, &logger);
        assert!(sink.lock().unwrap().is_empty());
    }
}
