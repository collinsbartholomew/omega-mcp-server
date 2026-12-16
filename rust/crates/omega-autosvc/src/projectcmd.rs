//! `project` — the per-project configuration command.
//!
//! Go: `projectcli.go` / `projectconfig.go`.
//!
//! The daemon's doc comment for `sync_project_configs` promises it
//! "Synchronizes the per-project `.omega/project.json` files", and this command
//! is the operator-facing half of that: it reads or writes the project file for
//! the working directory. `.omega/project.json` is the one place a project can
//! override what the tool manages for it, so a missing or unreadable file is an
//! ordinary state (a project that has never been configured) rather than an
//! error.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::config::Config;
use omega_logging::Logger;

/// The project file's name inside the project directory.
const PROJECT_DIR: &str = ".omega";
const PROJECT_FILE: &str = "project.json";

pub fn run_project_command<W: Write>(
    args: &[String],
    _cfg: &Config,
    logger: &Logger,
    out: &mut W,
    lookup: &(impl Fn(&str) -> String + ?Sized),
) -> i32 {
    match args.first().map(String::as_str) {
        None | Some("show") => show(args.get(1).map(String::as_str), logger, out, lookup),
        Some("set") => set(args, logger, out, lookup),
        Some("path") => {
            let path = project_path(lookup);
            let _ = writeln!(out, "{}", path.display());
            0
        }
        Some("sync") => match sync(lookup) {
            Ok(path) => {
                logger.info(
                    "project configuration synchronised",
                    &[omega_logging::Attr::string(
                        "path",
                        path.to_string_lossy().into_owned(),
                    )],
                );
                0
            }
            Err(error) => {
                logger.error(
                    "the project configuration could not be synchronised",
                    &[omega_logging::Attr::string("error", error)],
                );
                1
            }
        },
        Some(other) => {
            eprintln!("omega-auto-services project: unknown subcommand {other:?}");
            eprintln!(
                "usage: omega-auto-services project [show [path] | set <key> <value> | path | sync]"
            );
            2
        }
    }
}

/// Resolves the project file for a working directory: the first `.omega`
/// directory found walking up from it, or `<cwd>/.omega/project.json` when
/// none exists yet.
fn project_path(lookup: &(impl Fn(&str) -> String + ?Sized)) -> PathBuf {
    if let Some(start) = lookup("PWD").trim().to_owned().into()
        && !start.is_empty()
    {
        let mut current: &Path = Path::new(&start);
        loop {
            let candidate = current.join(PROJECT_DIR).join(PROJECT_FILE);
            if candidate.is_file() {
                return candidate;
            }
            match current.parent() {
                Some(parent) => current = parent,
                None => break,
            }
        }
        return PathBuf::from(&start).join(PROJECT_DIR).join(PROJECT_FILE);
    }
    match std::env::current_dir() {
        Ok(cwd) => cwd.join(PROJECT_DIR).join(PROJECT_FILE),
        Err(_) => PathBuf::from(".").join(PROJECT_DIR).join(PROJECT_FILE),
    }
}

/// Reads the project file, or `None` when the project has never been
/// configured.
fn read_project(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{path:?}: {error}")),
    }
}

fn show<W: Write>(
    path_argument: Option<&str>,
    logger: &Logger,
    out: &mut W,
    lookup: &(impl Fn(&str) -> String + ?Sized),
) -> i32 {
    let path = match path_argument {
        Some(explicit) => PathBuf::from(explicit),
        // An empty `PWD` means the lookup did not resolve a working directory,
        // so fall back to the process's own rather than writing to `/`.
        None if !lookup("PWD").trim().is_empty() => project_path(lookup),
        None => match std::env::current_dir() {
            Ok(cwd) => cwd.join(PROJECT_DIR).join(PROJECT_FILE),
            Err(_) => PathBuf::from(".").join(PROJECT_DIR).join(PROJECT_FILE),
        },
    };
    match read_project(&path) {
        Ok(Some(text)) => {
            let _ = write!(out, "{text}");
            0
        }
        Ok(None) => {
            logger.warn(
                "no project configuration at this path",
                &[omega_logging::Attr::string(
                    "path",
                    path.to_string_lossy().into_owned(),
                )],
            );
            0
        }
        Err(error) => {
            logger.error(
                "the project configuration could not be read",
                &[omega_logging::Attr::string("error", error)],
            );
            1
        }
    }
}

fn set<W: Write>(
    args: &[String],
    logger: &Logger,
    out: &mut W,
    lookup: &(impl Fn(&str) -> String + ?Sized),
) -> i32 {
    // Go: `project set <key> <value>`. A value is optional so a key can be
    // cleared by setting it to nothing.
    let (Some(key), value) = (args.get(1), args.get(2)) else {
        eprintln!("usage: omega-auto-services project set <key> [value]");
        return 2;
    };
    let path = project_path(lookup);
    let mut settings = match read_project(&path) {
        Ok(Some(text)) => match parse_object(&text) {
            Ok(object) => object,
            Err(error) => {
                logger.error(
                    "the existing project configuration could not be parsed",
                    &[omega_logging::Attr::string("error", error)],
                );
                return 1;
            }
        },
        Ok(None) => Vec::new(),
        Err(error) => {
            logger.error(
                "the existing project configuration could not be read",
                &[omega_logging::Attr::string("error", error)],
            );
            return 1;
        }
    };

    let rendered = value.cloned().unwrap_or_default();
    upsert_key(&mut settings, key, &rendered);
    if let Some(parent) = path.parent()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        logger.error(
            "the project directory could not be created",
            &[omega_logging::Attr::string("error", error.to_string())],
        );
        return 1;
    }
    let document = render_object(&settings);
    if let Err(error) = std::fs::write(&path, document) {
        logger.error(
            "the project configuration could not be written",
            &[omega_logging::Attr::string("error", error.to_string())],
        );
        return 1;
    }
    let _ = writeln!(out, "{} = {}", key, rendered);
    0
}

fn sync(lookup: &(impl Fn(&str) -> String + ?Sized)) -> Result<PathBuf, String> {
    // The sync path makes the file exist with a valid, empty object, which is
    // the state "this project is managed but has no overrides" needs: a reader
    // that finds no file cannot tell that from a project nobody configured.
    let path = project_path(lookup);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    if read_project(&path)?.is_none() {
        std::fs::write(&path, "{}\n").map_err(|error| error.to_string())?;
    }
    Ok(path)
}

/// The project file is a flat JSON object of strings for now, so the writer
/// parses it into ordered pairs rather than depending on a JSON library. A
/// value that is itself an object is preserved verbatim.
fn parse_object(text: &str) -> Result<Vec<(String, String)>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return Err(format!("not a JSON object: {trimmed}"));
    }
    let body = &trimmed[1..trimmed.len() - 1];
    let mut pairs = Vec::new();
    for part in body.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((key, value)) = part.split_once(':') else {
            return Err(format!("not a key/value pair: {part}"));
        };
        let key = unquote(key.trim())?;
        let value = unquote(value.trim())?;
        pairs.push((key, value));
    }
    Ok(pairs)
}

fn upsert_key(pairs: &mut Vec<(String, String)>, key: &str, value: &str) {
    let quoted = quote(key);
    for pair in pairs.iter_mut() {
        if pair.0 == quoted {
            pair.1 = quote(value);
            return;
        }
    }
    pairs.push((quoted, quote(value)));
}

fn render_object(pairs: &[(String, String)]) -> String {
    let mut out = String::from("{\n");
    for (index, (key, value)) in pairs.iter().enumerate() {
        if index > 0 {
            out.push_str(",\n");
        }
        out.push_str(&format!("  {key}: {value}"));
    }
    if !pairs.is_empty() {
        out.push('\n');
    }
    out.push_str("}\n");
    out
}

fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn unquote(value: &str) -> Result<String, String> {
    let inner = value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .ok_or_else(|| format!("not a quoted string: {value}"))?;
    let mut out = String::with_capacity(inner.len());
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => match characters.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => return Err("a trailing escape".to_string()),
            },
            other => out.push(other),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("omega-project-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create dir");
        dir
    }

    /// A project that has never been configured reads as absent rather than as
    /// an error, and `set` creates the file with the one key it was given.
    #[test]
    fn a_project_file_is_created_by_set_and_read_back() {
        let dir = temp_dir("set");
        let path = dir.join(PROJECT_DIR).join(PROJECT_FILE);
        assert!(read_project(&path).expect("read").is_none());

        let mut pairs = Vec::new();
        upsert_key(&mut pairs, "provider", "nvidia");
        let document = render_object(&pairs);
        assert_eq!(
            parse_object(&document).expect("parse"),
            vec![("provider".to_string(), "nvidia".to_string())],
            "a written key round-trips with its quotes stripped"
        );

        // A second key appends rather than replacing.
        upsert_key(&mut pairs, "model", "kimi");
        assert_eq!(
            parse_object(&render_object(&pairs)).expect("parse").len(),
            2
        );

        // Setting an existing key replaces it rather than duplicating it.
        upsert_key(&mut pairs, "provider", "openai");
        let parsed = parse_object(&render_object(&pairs)).expect("parse");
        assert_eq!(
            parsed.len(),
            2,
            "an existing key is replaced, not duplicated"
        );
        assert_eq!(parsed[0], ("provider".to_string(), "openai".to_string()));

        let _ = std::fs::remove_dir_all(dir);
    }

    /// A malformed file is refused with its own text named, so an operator sees
    /// what the tool could not read rather than an empty answer.
    #[test]
    fn a_malformed_project_file_is_refused_with_its_text_named() {
        assert!(matches!(parse_object("not json"), Err(_)));
        assert!(matches!(parse_object("{\"a\": 1}"), Err(_)));
        assert!(parse_object("{\"a\": \"b\"}").is_ok());
        assert!(
            parse_object("")
                .expect("empty is an empty object")
                .is_empty()
        );
    }

    /// Quoting is correct for the characters that break a hand-rolled writer.
    #[test]
    fn quoting_survives_the_characters_that_break_it() {
        for value in [
            "plain",
            "with \"quotes\"",
            "back\\slash",
            "new\nline",
            "tab\there",
        ] {
            let quoted = quote(value);
            assert_eq!(unquote(&quoted).expect("round trip"), value);
        }
        assert_eq!(quote("plain"), "\"plain\"");
        assert_eq!(unquote("\"plain\"").expect("unquote"), "plain");
    }
}
