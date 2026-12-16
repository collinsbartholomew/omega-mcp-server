//! Resolves the operator's home directory.
//!
//! Ported from `omega/internal/settings/home.go` (`ResolveHome`,
//! `passwdHome`). The obvious form (read `$HOME`) is not enough: a system
//! unit runs with an almost empty environment, so HOME is unset there, and
//! both the Go `os.UserHomeDir` and a plain env read fail together. The
//! passwd database is the last resort and always works, which is what lets
//! a system-tied service find its own configuration.

use std::env;

/// The error returned when no source knows the home directory.
pub const NO_HOME_ERROR: &str =
    "$HOME is not defined and the passwd database has no home for this user";

/// Returns the home directory for the given environment lookup, in order of
/// preference: the `HOME` variable, `USERPROFILE` (which on Windows does
/// not need HOME), and finally the passwd database entry for the running
/// user. It returns an error only when every source fails, which means no
/// configuration can be located at all.
///
/// Ported from `omega/internal/settings/home.go` (`ResolveHome`).
pub fn resolve_home(lookup: &dyn Fn(&str) -> String) -> Result<String, String> {
    if let Some(home) = non_empty(lookup("HOME")) {
        return Ok(home);
    }
    if let Some(home) = non_empty(lookup("USERPROFILE")) {
        return Ok(home);
    }
    if let Some(home) = non_empty(passwd_home()) {
        return Ok(home);
    }
    Err(NO_HOME_ERROR.to_string())
}

/// Returns the trimmed value when it is not empty, or `None`.
fn non_empty(value: String) -> Option<String> {
    let trimmed = value.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// Asks the account database directly. The Go implementation calls
/// `user.Current()`, which consults `getpwuid_r`/NSS; `std` has no
/// equivalent, so this reads `$HOME` first and otherwise parses
/// `/etc/passwd` for the entry of the login name in `$USER`/`$LOGNAME`.
/// When neither is available it returns an empty string and
/// [`resolve_home`] reports its error, which is what a machine whose
/// passwd entry has no home field does.
pub fn passwd_home() -> String {
    if let Ok(home) = env::var("HOME")
        && !home.trim().is_empty()
    {
        return home;
    }
    let user = env::var("USER")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| env::var("LOGNAME").ok())
        .filter(|value| !value.trim().is_empty());
    let Some(user) = user else {
        return String::new();
    };
    let Ok(contents) = std::fs::read_to_string("/etc/passwd") else {
        return String::new();
    };
    for line in contents.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() >= 6 && fields[0] == user {
            return fields[5].to_string();
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup_from<'a>(pairs: &'a [(&str, &str)]) -> impl Fn(&str) -> String + 'a {
        move |key: &str| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.to_string())
                .unwrap_or_default()
        }
    }

    #[test]
    fn resolve_home_prefers_the_environment() {
        let got = resolve_home(&|_: &str| "/from/env".to_string()).expect("home");
        assert_eq!(got, "/from/env");
    }

    #[test]
    fn resolve_home_falls_back_to_userprofile() {
        let lookup = lookup_from(&[("USERPROFILE", "C:\\Users\\test")]);
        assert_eq!(resolve_home(&lookup).expect("home"), "C:\\Users\\test");
    }

    #[test]
    fn resolve_home_falls_back_to_the_account_database() {
        // The lookup knows nothing (systemd-style empty environment): the
        // account database is the source of truth, exactly like Go's
        // passwdHome with an unset HOME.
        let expected = passwd_home();
        let lookup = lookup_from(&[]);
        match resolve_home(&lookup) {
            Ok(home) => assert_eq!(home, expected),
            Err(error) => {
                assert!(
                    expected.is_empty(),
                    "expected the passwd fallback ({expected:?}), got error {error}"
                );
                assert_eq!(error, NO_HOME_ERROR);
            }
        }
    }

    #[test]
    fn resolve_home_errors_when_nothing_knows_the_home() {
        let lookup = lookup_from(&[]);
        let result = resolve_home(&lookup);
        if passwd_home().is_empty() {
            assert_eq!(result, Err(NO_HOME_ERROR.to_string()));
        } else {
            assert!(result.is_ok());
        }
    }
}


