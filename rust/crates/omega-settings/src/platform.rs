//! Platform-split path helpers for Zed and goose.
//!
//! Ported from `omega/internal/settings/zedpath_unix.go` and
//! `omega/internal/settings/zedpath_windows.go`
//! (`DefaultZedSettingsPath`), and from
//! `omega/internal/settings/goosepath_unix.go` and
//! `omega/internal/settings/goosepath_windows.go`
//! (`DefaultGooseProvidersDir`). The Go files carry `//go:build` tags; the
//! Rust split is `#[cfg(unix)]` / `#[cfg(windows)]` inside one module, as
//! the port plan prescribes for platform splits.

use crate::paths::join;

/// Zed's per-user settings file.
///
/// Ported from `omega/internal/settings/zedpath_unix.go` (the `!windows`
/// variant): Zed uses `~/.config/zed` on both Linux and macOS and honours
/// `XDG_CONFIG_HOME`.
#[cfg(unix)]
pub fn default_zed_settings_path(home: &str, getenv: &dyn Fn(&str) -> String) -> String {
    if let Some(xdg) = non_empty(getenv("XDG_CONFIG_HOME")) {
        return join(&[&xdg, "zed", "settings.json"]);
    }
    join(&[home, ".config", "zed", "settings.json"])
}

/// Zed's per-user settings file on Windows (`%APPDATA%\Zed\settings.json`),
/// falling back to the XDG-style location when APPDATA is not set (for
/// example under a bare Task Scheduler context).
///
/// Ported from `omega/internal/settings/zedpath_windows.go`.
#[cfg(windows)]
pub fn default_zed_settings_path(home: &str, getenv: &dyn Fn(&str) -> String) -> String {
    if let Some(app_data) = non_empty(getenv("APPDATA")) {
        return join(&[&app_data, "Zed", "settings.json"]);
    }
    join(&[home, ".config", "zed", "settings.json"])
}

/// goose's declarative custom-provider directory.
///
/// Ported from `omega/internal/settings/goosepath_unix.go`: goose reads it
/// from its own config dir (`~/.config/goose` on Linux and macOS), not from
/// `XDG_CONFIG_HOME`, so the two must not be mixed up.
#[cfg(unix)]
pub fn default_goose_providers_dir(home: &str, getenv: &dyn Fn(&str) -> String) -> String {
    // goose reads its providers from the home config dir on Unix, not from an
    // environment variable; the parameter keeps one signature across platforms
    // (and the daemon's injectable env lookup) and is deliberately unused here.
    let _ = getenv;
    join(&[home, ".config", "goose", "custom_providers"])
}

/// goose's declarative custom-provider directory on Windows:
/// `%APPDATA%\Block\goose\config\custom_providers`. APPDATA missing (a bare
/// service context) falls back to `<home>\AppData\Roaming` so the daemon
/// does not write a silently wrong location.
///
/// Ported from `omega/internal/settings/goosepath_windows.go`.
#[cfg(windows)]
pub fn default_goose_providers_dir(home: &str, getenv: &dyn Fn(&str) -> String) -> String {
    let mut base = getenv("APPDATA");
    if base.is_empty() {
        base = join(&[home, "AppData", "Roaming"]);
    }
    join(&[&base, "Block", "goose", "config", "custom_providers"])
}

/// Reads an environment variable, treating an empty value as unset.
///
/// Returns the trimmed value when it is set, or `None`.
fn non_empty(value: String) -> Option<String> {
    let trimmed = value.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn default_zed_settings_path_honours_xdg_then_home() {
        let home = "/home/omega";
        let no_xdg = |_: &str| String::new();
        assert_eq!(
            default_zed_settings_path(home, &no_xdg),
            "/home/omega/.config/zed/settings.json"
        );
        let with_xdg = |_: &str| "/xdg".to_string();
        assert_eq!(
            default_zed_settings_path(home, &with_xdg),
            "/xdg/zed/settings.json"
        );
    }

    #[test]
    fn default_goose_providers_dir_ignores_xdg() {
        let home = "/home/omega";
        let no_env = |_: &str| String::new();
        assert_eq!(
            default_goose_providers_dir(home, &no_env),
            "/home/omega/.config/goose/custom_providers"
        );
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn default_zed_settings_path_uses_appdata() {
        let home = "C:\\Users\\test";
        let getenv = |key: &str| {
            if key == "APPDATA" {
                return "C:\\Users\\test\\AppData\\Roaming".to_string();
            }
            String::new()
        };
        assert_eq!(
            default_zed_settings_path(home, &getenv),
            "C:\\Users\\test\\AppData\\Roaming\\Zed\\settings.json"
        );
    }

    #[test]
    fn default_zed_settings_path_falls_back_to_xdg_style() {
        let home = "C:\\Users\\test";
        let getenv = |_: &str| String::new();
        assert_eq!(
            default_zed_settings_path(home, &getenv),
            "C:\\Users\\test\\.config\\zed\\settings.json"
        );
    }

    #[test]
    fn default_goose_providers_dir_uses_block() {
        let home = "C:\\Users\\test";
        let getenv = |key: &str| {
            if key == "APPDATA" {
                return "C:\\Users\\test\\AppData\\Roaming".to_string();
            }
            String::new()
        };
        let got = default_goose_providers_dir(home, &getenv);
        assert!(
            got == "C:\\Users\\test\\AppData\\Roaming\\Block\\goose\\config\\custom_providers",
            "{got}"
        );
    }
}
