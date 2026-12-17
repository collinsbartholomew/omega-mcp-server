//! The managed-credential export and the `env refresh` command, ported from
//! `internal/autosvc/bridgeroute.go` (`runEnvRefreshCommand`,
//! `refreshManagedCredentials`, `exportCredentials`, `exportCredentialsUnix`),
//! `clients.go` (`backupAndWrite`, `replaceDelimitedBlock`,
//! `removeDelimitedBlock`, `joinManagedBlock`), `register.go`
//! (`readRegisteredKeys`) and `state.go` (`shellQuote`).
//!
//! The daemon runs as a service, so it does not inherit an interactive
//! shell's environment. `env refresh` writes every credential the daemon
//! manages — the bridge token plus the registered per-account keys — into the
//! shell rc files inside one marked block, so a new shell picks them up
//! without the operator exporting them by hand. The block is the same one the
//! daemon start writes, so a refresh and a start produce identical content.

use std::collections::BTreeMap;

use omega_logging::{Attr, Logger};

use crate::config::Config;

/// The variable a bridge-pointed client authenticates with.
///
/// Go: `const bridgeCredentialVar = "OMEGA_BRIDGE_AUTH_TOKEN"`.
pub const BRIDGE_CREDENTIAL_VAR: &str = "OMEGA_BRIDGE_AUTH_TOKEN";

/// The marker that opens the managed export block.
///
/// Go: `shellExportBegin`.
pub const SHELL_EXPORT_BEGIN: &str = "# >>> omega bridge credential (do not edit this block) >>>";

/// The marker that closes the managed export block.
///
/// Go: `shellExportEnd`.
pub const SHELL_EXPORT_END: &str = "# <<< omega bridge credential <<<";

/// The shell rc files the export writes.
///
/// Go: `[]string{".zshrc", ".bashrc", ".profile"}`.
pub const SHELL_RC_FILES: [&str; 3] = [".zshrc", ".bashrc", ".profile"];

/// Resolves the home directory the way Go's `os.UserHomeDir` does, with the
/// `HOME` fallback the export path uses.
pub fn home_dir(lookup: &dyn Fn(&str) -> String) -> String {
    let home = lookup("HOME");
    if !home.trim().is_empty() {
        return home;
    }
    lookup("USERPROFILE")
}

/// Quotes a value for a POSIX shell export, the way Go's `shellQuote` does:
/// wrap in single quotes, and rewrite an embedded quote as `'\''`.
///
/// Go: `func shellQuote(value string) string`.
pub fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', r"'\''"))
}

/// Drops this tool's own delimited block and returns the rest of the text with
/// its trailing newlines trimmed.
///
/// Go: `func removeDelimitedBlock(content, begin, end string) string`.
pub fn remove_delimited_block(content: &str, begin: &str, end: &str) -> String {
    let mut content = content.to_string();
    if let Some(start) = content.find(begin)
        && let Some(stop) = content[start..].find(end)
    {
        content = content[..start].to_string() + &content[start + stop + end.len()..];
    }
    content.trim_end_matches('\n').to_string()
}

/// Appends a managed block to the text that precedes it.
///
/// Go: `func joinManagedBlock(prefix, block string, trailingBlank bool) string`.
/// `trailing_blank` adds one separating blank line to the prefix when it does
/// not already end with one, which is what keeps the writer idempotent: the
/// second run sees the same separator it just wrote and re-emits identical
/// bytes.
pub fn join_managed_block(prefix: &str, block: &str, trailing_blank: bool) -> String {
    let mut prefix = prefix.to_string();
    if prefix.trim().is_empty() {
        return block.to_string();
    }
    if trailing_blank && !prefix.ends_with("\n\n") {
        prefix.push('\n');
    }
    format!("{}\n{}", prefix, block)
}

/// Replaces the managed block of `content` with `block`.
///
/// Go: `func replaceDelimitedBlock(content, begin, end, block string) string`.
pub fn replace_delimited_block(content: &str, begin: &str, end: &str, block: &str) -> String {
    let prefix = remove_delimited_block(content, begin, end);
    join_managed_block(&prefix, block, true)
}

/// Writes a client-managed file, backing the previous content up first.
///
/// Go: `func backupAndWrite(path string, content []byte, logger *slog.Logger)
/// error`. The backup goes through the atomic writer, so it is always 0600 (a
/// pre-existing 0644 `.bak` kept its loose mode otherwise). A file whose
/// content is already current is left untouched, which is what makes every
/// writer idempotent.
///
/// # Errors
///
/// The error of reading the current file, or of writing the backup or the new
/// content.
pub fn backup_and_write(path: &str, content: &[u8], logger: &Logger) -> Result<(), String> {
    match std::fs::read(path) {
        Ok(current) => {
            if current == content {
                logger.info(
                    "client config already up to date",
                    &[Attr::string("path", path.to_string())],
                );
                return Ok(());
            }
            // The backup goes through the atomic writer, so it is always 0600.
            if let Err(error) = crate::files::atomic_write(&format!("{path}.bak"), &current, 0o600)
            {
                logger.warn(
                    "could not refresh the config backup",
                    &[
                        Attr::string("path", format!("{path}.bak")),
                        Attr::string("error", error.to_string()),
                    ],
                );
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        // A config the writer cannot read is never silently overwritten
        // without a backup: surface it instead of losing the rollback point.
        Err(error) => return Err(format!("read {path}: {error}")),
    }
    let dir = crate::paths::dir(path);
    if !dir.is_empty() && dir != "." {
        std::fs::create_dir_all(&dir).map_err(|error| format!("create {}: {}", dir, error))?;
    }
    crate::files::atomic_write(path, content, 0o600)
        .map_err(|error| format!("write {path}: {error}"))?;
    logger.info(
        "client config written",
        &[Attr::string("path", path.to_string())],
    );
    Ok(())
}

/// Reads the registered per-account keys from the keys file.
///
/// Go: `func readRegisteredKeys(path string) (map[string]string, error)`. The
/// file is `KEY=VALUE` and `export KEY=VALUE`, one credential per line; a
/// value may be quoted and may carry a trailing comment.
///
/// # Errors
///
/// The error of reading a file that exists but cannot be read, or that
/// exceeds the 1 MiB cap.
pub fn read_registered_keys(path: &str) -> Result<BTreeMap<String, String>, String> {
    if path.trim().is_empty() {
        return Ok(BTreeMap::new());
    }
    let data = match crate::files::read_limited(path, 1 << 20) {
        Ok(data) => data,
        Err(error) if error.contains("No such file") || error.contains("not found") => {
            return Ok(BTreeMap::new());
        }
        Err(error) => return Err(error),
    };
    let text = String::from_utf8_lossy(&data);
    let mut keys = BTreeMap::new();
    for raw_line in text.split('\n') {
        let line = raw_line.trim_end_matches('\r').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim();
        if !crate::env::is_env_name(name) || value.is_empty() {
            continue;
        }
        // Go: the comment is stripped first so a quoted value behind one still
        // loses its quotes, and only a fully quoted value is unquoted after.
        let mut value = value.to_string();
        if !key_file_quoted(&value) {
            let cut = value.find(" #").or_else(|| value.find("\t#"));
            if let Some(at) = cut {
                value = value[..at].trim().to_string();
            }
        }
        if key_file_quoted(&value) {
            value = value[1..value.len() - 1].to_string();
        }
        if !value.is_empty() {
            keys.insert(name.to_string(), value);
        }
    }
    Ok(keys)
}

/// Reports whether a value is wrapped in matching quotes.
///
/// Go: `func keyFileQuoted(value string) bool`.
pub fn key_file_quoted(value: &str) -> bool {
    if value.len() < 2 {
        return false;
    }
    let bytes = value.as_bytes();
    (bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"')
        || (bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\'')
}

/// Writes the credential variables where a launch inherits them.
///
/// Go: `func exportCredentials(cfg Config, keys map[string]string, logger
/// *slog.Logger) error`, which is `exportCredentialsUnix` on every platform
/// this port targets (the per-user Windows environment is the platform seam
/// `writeUserEnvVar`, a no-op off Windows because the rc block is the launch
/// surface there).
///
/// A file that does not exist is skipped rather than created: the operator
/// chose their rc files.
///
/// # Errors
///
/// A missing home directory, or the error of writing a file.
#[allow(unused_variables)] // cfg is the platform seam (writeUserEnvVar on Windows)
pub fn export_credentials(
    cfg: &Config,
    keys: &BTreeMap<String, String>,
    logger: &Logger,
    lookup: &dyn Fn(&str) -> String,
) -> Result<(), String> {
    let home = home_dir(lookup);
    if home.is_empty() {
        return Err("no home directory to export credentials into".to_string());
    }
    let names: Vec<&String> = keys.keys().collect();
    let mut block = String::new();
    block.push_str(SHELL_EXPORT_BEGIN);
    block.push('\n');
    for name in &names {
        block.push_str(&format!(
            "export {}={}\n",
            name,
            shell_quote(keys.get(*name).map(String::as_str).unwrap_or(""))
        ));
    }
    block.push_str(SHELL_EXPORT_END);
    block.push('\n');
    for name in SHELL_RC_FILES {
        let path = crate::paths::join(&[&home, name]);
        let Ok(data) = std::fs::read(&path) else {
            continue; // the operator chose their rc files; do not create one
        };
        let content = String::from_utf8_lossy(&data).into_owned();
        let updated =
            replace_delimited_block(&content, SHELL_EXPORT_BEGIN, SHELL_EXPORT_END, &block);
        if updated == content {
            continue;
        }
        backup_and_write(&path, updated.as_bytes(), logger)?;
        logger.info("credentials exported", &[Attr::string("path", path)]);
    }
    Ok(())
}

/// Writes every managed credential where a launch inherits it.
///
/// Go: `func refreshManagedCredentials(cfg Config, logger *slog.Logger) error`.
/// The set is the bridge token plus the registered per-account keys; a daemon
/// with neither logs that there is nothing to export and succeeds.
///
/// # Errors
///
/// The error of loading the settings file or of writing an rc file.
pub fn refresh_managed_credentials(
    cfg: &Config,
    logger: &Logger,
    lookup: &dyn Fn(&str) -> String,
) -> Result<(), String> {
    let settings = omega_settings::load(&cfg.settings_path, lookup)
        .map_err(|error| format!("load settings: {error}"))?;
    let mut keys: BTreeMap<String, String> = BTreeMap::new();
    let token = cfg.bridge_token.trim();
    if !token.is_empty() {
        keys.insert(BRIDGE_CREDENTIAL_VAR.to_string(), token.to_string());
    }
    let path = settings.providers.keys_file.trim();
    if !path.is_empty() {
        let registered = read_registered_keys(path)?;
        for (name, value) in registered {
            keys.insert(name, value);
        }
    }
    if keys.is_empty() {
        logger.info("no managed credentials to export", &[]);
        return Ok(());
    }
    export_credentials(cfg, &keys, logger, lookup)?;
    logger.info(
        "credentials exported",
        &[Attr::string("count", keys.len().to_string())],
    );
    Ok(())
}

/// Implements `auto-services env refresh`.
///
/// Go: `func runEnvRefreshCommand(logger *slog.Logger) int`.
pub fn run_env_refresh_command(
    cfg: &Config,
    logger: &Logger,
    lookup: &dyn Fn(&str) -> String,
) -> i32 {
    match refresh_managed_credentials(cfg, logger, lookup) {
        Ok(()) => 0,
        Err(error) => {
            logger.error("env refresh failed", &[Attr::string("error", error)]);
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup_for(home: &str) -> impl Fn(&str) -> String + '_ {
        move |key: &str| {
            if key == "HOME" {
                home.to_string()
            } else {
                String::new()
            }
        }
    }

    #[test]
    fn shell_quote_escapes_an_embedded_quote() {
        assert_eq!(shell_quote("plain"), "'plain'");
        assert_eq!(shell_quote("it's"), r"'it'\''s'");
    }

    #[test]
    fn remove_delimited_block_drops_only_the_managed_block() {
        let content = format!(
            "line one\n{SHELL_EXPORT_BEGIN}\nexport OMEGA_BRIDGE_AUTH_TOKEN='x'\n{SHELL_EXPORT_END}\nline two\n"
        );
        let cleaned = remove_delimited_block(&content, SHELL_EXPORT_BEGIN, SHELL_EXPORT_END);
        // Go trims only the trailing newlines, so the blank line the block
        // left behind stays.
        assert_eq!(cleaned, "line one\n\nline two");
    }

    #[test]
    fn replace_delimited_block_is_idempotent() {
        let block = format!(
            "{SHELL_EXPORT_BEGIN}\nexport OMEGA_BRIDGE_AUTH_TOKEN='x'\n{SHELL_EXPORT_END}\n"
        );
        let once = replace_delimited_block(
            "keep this line",
            SHELL_EXPORT_BEGIN,
            SHELL_EXPORT_END,
            &block,
        );
        let twice = replace_delimited_block(&once, SHELL_EXPORT_BEGIN, SHELL_EXPORT_END, &block);
        assert_eq!(once, twice, "the writer is not idempotent");
        assert!(
            once.contains("keep this line"),
            "the operator's content was lost"
        );
    }

    #[test]
    fn read_registered_keys_accepts_every_spelling() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keys.env");
        std::fs::write(
            &path,
            "# a comment\nNVIDIA_AGENT_1=nvapi-one\nexport NVIDIA_AGENT_2=\"nvapi-two\"\nexport NVIDIA_AGENT_3='nvapi-three' # note\nbroken line\n",
        )
        .unwrap();
        let keys = read_registered_keys(&path.to_string_lossy()).unwrap();
        assert_eq!(
            keys.get("NVIDIA_AGENT_1").map(String::as_str),
            Some("nvapi-one")
        );
        assert_eq!(
            keys.get("NVIDIA_AGENT_2").map(String::as_str),
            Some("nvapi-two")
        );
        assert_eq!(
            keys.get("NVIDIA_AGENT_3").map(String::as_str),
            Some("nvapi-three")
        );
        assert_eq!(keys.len(), 3);
        // A missing file is an empty set, not an error.
        assert!(
            read_registered_keys(&dir.path().join("absent.env").to_string_lossy())
                .unwrap()
                .is_empty()
        );
    }

    /// The full refresh path: the credentials land in the rc file inside the
    /// marked block, and a second refresh writes identical bytes.
    #[test]
    fn export_credentials_writes_the_managed_block_once() {
        let home = tempfile::tempdir().unwrap();
        let zshrc = home.path().join(".zshrc");
        std::fs::write(&zshrc, b"export EDITOR=vim\n").unwrap();
        let mut keys = BTreeMap::new();
        keys.insert(BRIDGE_CREDENTIAL_VAR.to_string(), "tok-en".to_string());
        keys.insert("NVIDIA_AGENT_1".to_string(), "nvapi-one".to_string());

        let logger = omega_logging::Logger::new(omega_logging::Level::Info, |_line: &str| {});
        let cfg = Config::default();
        let home_text = home.path().to_string_lossy().into_owned();
        let lookup = lookup_for(&home_text);
        export_credentials(&cfg, &keys, &logger, &lookup).unwrap();
        let written = std::fs::read_to_string(&zshrc).unwrap();
        assert!(
            written.contains("export EDITOR=vim"),
            "the operator's content was lost"
        );
        assert!(written.contains(SHELL_EXPORT_BEGIN));
        assert!(written.contains("export NVIDIA_AGENT_1='nvapi-one'"));

        // Idempotent: the second run leaves the file byte-identical.
        export_credentials(&cfg, &keys, &logger, &lookup).unwrap();
        assert_eq!(std::fs::read_to_string(&zshrc).unwrap(), written);
    }
}
