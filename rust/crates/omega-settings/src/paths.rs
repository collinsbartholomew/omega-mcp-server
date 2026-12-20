//! Resolves where each supported client keeps its configuration, per
//! operating system.
//!
//! Ported from `omega/internal/settings/paths.go` (`userHome`, `appData`,
//! `localAppData`, `firstNonEmpty`, `CrushRcPath`, `CodexPath`,
//! `ClaudePath`, `ZedSettingsPath`, `GooseProvidersDir`, `HermesPaths`,
//! `AntigravityPaths`, `AntigravityMCPPath`, `AntigravitySettingsPath`,
//! `DeepAICodePath`) plus the two platform split files
//! `omega/internal/settings/zedpath_unix.go`,
//! `omega/internal/settings/zedpath_windows.go`,
//! `omega/internal/settings/goosepath_unix.go` and
//! `omega/internal/settings/goosepath_windows.go`
//! (`DefaultZedSettingsPath`, `DefaultGooseProvidersDir`).
//!
//! A config the tool cannot find is a config the tool cannot write, so
//! these are not cosmetic: on Windows the clients live under `%APPDATA%`
//! and `%USERPROFILE%`, not under a dotfile in `$HOME`. Every function
//! honours the client's own environment override first (a launched shell
//! may have `CRUSH_GLOBAL_CONFIG` or `CODEX_HOME` set), then falls back to
//! the platform default, then to the Unix default so a machine the tool has
//! never seen still resolves.

use std::env;
use std::path::{Component, Path, PathBuf};

use crate::home::resolve_home;

/// The operator's home directory, resolved the same way the OS does. It
/// returns empty when no source knows the home (see
/// `home::resolve_home` for why the passwd fallback matters).
///
/// Ported from `omega/internal/settings/paths.go` (`userHome`).
pub fn user_home() -> String {
    resolve_home(&|key: &str| env::var(key).unwrap_or_default()).unwrap_or_default()
}

/// The roaming application-data directory on Windows
/// (`%APPDATA%`, normally `C:\Users\<user>\AppData\Roaming`); it is empty
/// elsewhere.
///
/// Ported from `omega/internal/settings/paths.go` (`appData`).
pub fn app_data() -> String {
    if !cfg!(windows) {
        return String::new();
    }
    if let Ok(dir) = env::var("APPDATA")
        && !dir.is_empty()
    {
        return dir;
    }
    let home = user_home();
    if !home.is_empty() {
        return join(&[&home, "AppData", "Roaming"]);
    }
    String::new()
}

/// The local application-data directory on Windows; empty elsewhere.
///
/// Ported from `omega/internal/settings/paths.go` (`localAppData`).
pub fn local_app_data() -> String {
    if !cfg!(windows) {
        return String::new();
    }
    if let Ok(dir) = env::var("LOCALAPPDATA")
        && !dir.is_empty()
    {
        return dir;
    }
    let home = user_home();
    if !home.is_empty() {
        return join(&[&home, "AppData", "Local"]);
    }
    String::new()
}

/// Returns the first value that is set, or an empty string.
///
/// Ported from `omega/internal/settings/paths.go` (`firstNonEmpty`).
pub fn first_non_empty(values: &[&str]) -> String {
    for value in values {
        if !value.is_empty() {
            return (*value).to_string();
        }
    }
    String::new()
}

/// Joins path elements with the platform separator, skipping empty ones and
/// cleaning the result, which is what `filepath.Join` does.
pub(crate) fn join(parts: &[&str]) -> String {
    let mut path = PathBuf::new();
    for part in parts {
        if part.is_empty() {
            continue;
        }
        path.push(part);
    }
    clean(&path)
}

/// Applies `filepath.Clean`: collapses `.` and `..` where possible and
/// removes redundant separators.
fn clean(path: &std::path::Path) -> String {
    let mut out = String::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => out.push_str(&prefix.as_os_str().to_string_lossy()),
            Component::RootDir => {
                if !out.ends_with(std::path::MAIN_SEPARATOR) {
                    out.push(std::path::MAIN_SEPARATOR);
                }
            }
            Component::CurDir => {}
            Component::ParentDir => {
                // Go's Clean keeps `..` when it cannot be folded away.
                if !out.is_empty() && !out.ends_with("..") {
                    let trimmed = out.trim_end_matches(std::path::MAIN_SEPARATOR);
                    if let Some(index) = trimmed.rfind(std::path::MAIN_SEPARATOR) {
                        out.truncate(index + 1);
                        continue;
                    }
                }
                if !out.is_empty() && !out.ends_with(std::path::MAIN_SEPARATOR) {
                    out.push(std::path::MAIN_SEPARATOR);
                }
                out.push_str("..");
            }
            Component::Normal(part) => {
                let text = part.to_string_lossy();
                if !out.is_empty() && !out.ends_with(std::path::MAIN_SEPARATOR) {
                    out.push(std::path::MAIN_SEPARATOR);
                }
                out.push_str(&text);
            }
        }
    }
    out
}

/// Reads an environment variable, treating an empty value as unset.
fn env_or_empty(key: &str) -> String {
    env::var(key).unwrap_or_default()
}

/// The crushrc the daemon writes. Crush searches the current directory,
/// then the global config; the global one is the stable target.
///
/// Ported from `omega/internal/settings/paths.go` (`CrushRcPath`).
pub fn crush_rc_path(home: &str) -> String {
    // `CRUSH_GLOBAL_CONFIG` is a DIRECTORY, not a file.
    //
    // The override used to be returned verbatim as the crushrc path, on the
    // reasoning that "the override points at a config file the operator chose". It
    // does not. Crush's own `GlobalConfig()` does `filepath.Join(crushGlobal,
    // "crush.json")`, and `shellConfigSibling` places the `crushrc` BESIDE that json
    // — so the override is the directory holding both, and the crushrc is
    // `<override>/crushrc`.
    //
    // Returning the directory itself was wrong in two ways, and the second one
    // takes crush down:
    //
    // - when the path is an existing directory, the writer's atomic rename fails
    //   every sync, so the providers are never delivered
    // - when it does not exist, the writer CREATES A REGULAR FILE AT THE OPERATOR'S
    //   CHOSEN DIRECTORY PATH. Crush then resolves `<file>/crush/crush.json`, gets
    //   `ENOTDIR` — which is not `IsNotExist`, so it is not treated as "no config" —
    //   and exits 1 at startup. The operator sets one variable, crush stops
    //   starting, and the tool that broke it reports success.
    //
    // XDG is honoured for the same reason. Crush reads
    // `$XDG_CONFIG_HOME/crush/crushrc` when the variable is set, so a hardcoded
    // `~/.config/crush/crushrc` writes a file crush never loads while every sync
    // logs that it did. This module already honours XDG for the tool's own settings,
    // which makes the asymmetry accidental rather than deliberate.
    if let Ok(override_dir) = env::var("CRUSH_GLOBAL_CONFIG")
        && !override_dir.trim().is_empty()
    {
        return join(&[override_dir.trim(), "crushrc"]);
    }
    let base = if cfg!(windows) {
        first_non_empty(&[&env_or_empty("USERPROFILE"), home])
    } else {
        home.to_string()
    };
    if base.is_empty() {
        return String::new();
    }
    let config_home = env::var("XDG_CONFIG_HOME")
        .map(|v| v.trim().to_string())
        .unwrap_or_default();
    let config_home = if config_home.is_empty() {
        join(&[&base, ".config"])
    } else {
        config_home
    };
    join(&[&config_home, "crush", "crushrc"])
}

/// Codex's `config.toml`.
///
/// Ported from `omega/internal/settings/paths.go` (`CodexPath`).
pub fn codex_path(home: &str) -> String {
    if let Ok(home_dir) = env::var("CODEX_HOME")
        && !home_dir.is_empty()
    {
        return join(&[&home_dir, "config.toml"]);
    }
    let base = first_non_empty(&[home, &user_home()]);
    join(&[&base, ".codex", "config.toml"])
}

/// Claude Code's `settings.json`.
///
/// Ported from `omega/internal/settings/paths.go` (`ClaudePath`).
pub fn claude_path(home: &str) -> String {
    if let Ok(dir) = env::var("CLAUDE_CONFIG_DIR")
        && !dir.is_empty()
    {
        return join(&[&dir, "settings.json"]);
    }
    let base = first_non_empty(&[home, &user_home()]);
    join(&[&base, ".claude", "settings.json"])
}

/// Zed's `settings.json`.
///
/// Ported from `omega/internal/settings/paths.go` (`ZedSettingsPath`). The
/// lookup argument answers `XDG_CONFIG_HOME`, the same variable Zed's own
/// `config_dir()` honours (`rust/docs/software/zed/behaviours.md`:
/// `$XDG_CONFIG_HOME/zed/settings.json`); `platform::default_zed_settings_path`
/// honours it too, and this resolver used to discard the argument and write
/// the `~/.config` path an operator with the variable set never reads.
///
/// macOS resolves like Linux, not like the Zed README's Identity table:
/// Zed's own `config_dir()` (`crates/paths/src/paths.rs`, recorded in
/// `rust/docs/software/zed/behaviours.md`) is `~/.config/zed` on every
/// non-Windows platform, and `~/Library/Application Support/Zed` is the
/// data tree — a port that writes the README's macOS path "lands in a
/// directory Zed never reads". The crate's other two Zed resolvers
/// (`platform::default_zed_settings_path` and `recovery::adapters::zed`)
/// already answer this way; this resolver used to be the third answer.
pub fn zed_settings_path(home: &str, lookup: &dyn Fn(&str) -> String) -> String {
    let dir = app_data();
    if !dir.is_empty() {
        return join(&[&dir, "Zed", "settings.json"]);
    }
    let xdg = lookup("XDG_CONFIG_HOME").trim().to_string();
    if !xdg.is_empty() {
        return join(&[&xdg, "zed", "settings.json"]);
    }
    let base = first_non_empty(&[home, &user_home()]);
    join(&[&base, ".config", "zed", "settings.json"])
}

/// goose's declarative `custom_providers` directory.
///
/// Ported from `omega/internal/settings/paths.go` (`GooseProvidersDir`), with
/// the port's own correction: the Go resolver honoured `GOOSE_CONFIG_ROOT`, a
/// variable goose does not have. The documented relocation is
/// `GOOSE_PATH_ROOT` (`docs/software/goose/behaviours.md`, root-override row:
/// "when set, the whole config/data/state/plugins tree moves under it"),
/// which `recovery::adapters::goose` already declares. A relative root is
/// ignored, the way goose's own `validated_path_root` ignores it — following
/// one would write a tree goose never reads. `XDG_CONFIG_HOME` is
/// deliberately NOT consulted: goose joins `.config/goose` directly off the
/// home dir ("XDG is not used", same document).
pub fn goose_providers_dir(home: &str) -> String {
    if let Ok(root) = env::var("GOOSE_PATH_ROOT") {
        let root = root.trim();
        if !root.is_empty() && Path::new(root).is_absolute() {
            return join(&[root, "custom_providers"]);
        }
    }
    let dir = app_data();
    if !dir.is_empty() {
        return join(&[&dir, "Block", "goose", "config", "custom_providers"]);
    }
    let base = first_non_empty(&[home, &user_home()]);
    join(&[&base, ".config", "goose", "custom_providers"])
}

/// hermes's config and its companion `.env`.
///
/// Ported from `omega/internal/settings/paths.go` (`HermesPaths`).
pub fn hermes_paths(home: &str) -> (String, String) {
    let base = join(&[&first_non_empty(&[home, &user_home()]), ".hermes"]);
    (join(&[&base, "config.yaml"]), join(&[&base, ".env"]))
}

/// The Antigravity (Gemini CLI) MCP config and its CLI settings: the MCP
/// config under `~/.gemini/config`, the CLI settings next to it.
///
/// Ported from `omega/internal/settings/paths.go` (`AntigravityPaths`).
pub fn antigravity_paths(home: &str) -> (String, String) {
    let base = join(&[&first_non_empty(&[home, &user_home()]), ".gemini"]);
    (
        join(&[&base, "config", "mcp_config.json"]),
        join(&[&base, "antigravity-cli", "settings.json"]),
    )
}

/// The Antigravity MCP config (`mcp_config.json`).
///
/// Ported from `omega/internal/settings/paths.go` (`AntigravityMCPPath`).
pub fn antigravity_mcp_path(home: &str) -> String {
    let (mcp_config, _) = antigravity_paths(home);
    mcp_config
}

/// The Antigravity CLI `settings.json`.
///
/// Ported from `omega/internal/settings/paths.go` (`AntigravitySettingsPath`).
pub fn antigravity_settings_path(home: &str) -> String {
    let (_, settings_path) = antigravity_paths(home);
    settings_path
}

/// The deepai-code agent directory (pi).
///
/// Ported from `omega/internal/settings/paths.go` (`DeepAICodePath`).
pub fn deepai_code_path(home: &str) -> String {
    let base = first_non_empty(&[home, &user_home()]);
    join(&[&base, ".pi", "agent"])
}

/// Returns the settings file location: `OMEGA_SETTINGS_FILE`, else
/// `<config home>/omega/settings.json`.
///
/// Ported from `omega/internal/settings/settings.go` (`Path`). It lives in
/// this module because the Go file that declares it (`settings.go`) is the
/// same file that declares the `Settings` struct; the path resolution it
/// needs is the one `paths.go` owns.
pub fn settings_path(lookup: &dyn Fn(&str) -> String) -> String {
    let custom = lookup("OMEGA_SETTINGS_FILE").trim().to_string();
    if !custom.is_empty() {
        return custom;
    }
    let Ok(home) = resolve_home(lookup) else {
        return String::new();
    };
    let base = lookup("XDG_CONFIG_HOME").trim().to_string();
    let base = if base.is_empty() {
        join(&[&home, ".config"])
    } else {
        base
    };
    join(&[&base, "omega", "settings.json"])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The base selector has TWO inputs, in order: HOME is resolved first, then
    /// XDG_CONFIG_HOME overrides the base it produced. A cold start that sets only
    /// HOME silently keeps the operator's live XDG base — which is how three
    /// verification cycles were lost reasoning that HOME was ignored.
    ///
    /// The precedence is Go's (internal/settings/settings.go:615) and the
    /// installer depends on it: the systemd unit writes
    /// Environment=XDG_CONFIG_HOME=<home>/.config so a bare environment still
    /// finds the config.
    #[test]
    fn xdg_config_home_overrides_the_home_base() {
        // Every arm yields an owned String, so the closures coerce straight to
        // the &dyn Fn(&str) -> String that settings_path takes.
        let with_xdg = |key: &str| -> String {
            match key {
                "HOME" => "/tmp/fakehome".to_string(),
                "XDG_CONFIG_HOME" => "/home/omega/.config".to_string(),
                _ => String::new(),
            }
        };
        assert_eq!(
            settings_path(&with_xdg),
            "/home/omega/.config/omega/settings.json"
        );

        // HOME alone: its own base is used, so an isolated run works once the
        // XDG bases are unset too.
        let home_only = |key: &str| -> String {
            match key {
                "HOME" => "/tmp/fakehome".to_string(),
                _ => String::new(),
            }
        };
        assert_eq!(
            settings_path(&home_only),
            "/tmp/fakehome/.config/omega/settings.json"
        );

        // No HOME at all: the passwd fallback decides, and XDG still wins.
        let no_home = |key: &str| -> String {
            match key {
                "XDG_CONFIG_HOME" => "/home/omega/.config".to_string(),
                _ => String::new(),
            }
        };
        assert_eq!(
            settings_path(&no_home),
            "/home/omega/.config/omega/settings.json"
        );

        // The override still wins over both, which is what an operator's
        // explicit OMEGA_SETTINGS_FILE means.
        let with_override = |key: &str| -> String {
            match key {
                "OMEGA_SETTINGS_FILE" => "/tmp/explicit/settings.json".to_string(),
                "XDG_CONFIG_HOME" => "/home/omega/.config".to_string(),
                "HOME" => "/tmp/fakehome".to_string(),
                _ => String::new(),
            }
        };
        assert_eq!(settings_path(&with_override), "/tmp/explicit/settings.json");
    }

    #[test]
    fn joins_like_filepath() {
        assert_eq!(
            join(&["/home/omega", ".config", "crush", "crushrc"]),
            "/home/omega/.config/crush/crushrc"
        );
        assert_eq!(join(&["/tmp", "custom", "crushrc"]), "/tmp/custom/crushrc");
        assert_eq!(join(&["", "a", "", "b"]), "a/b");
    }

    /// Zed's settings path honours `XDG_CONFIG_HOME` through the lookup
    /// argument — the same variable Zed's own `config_dir()` honours
    /// (`docs/software/zed/behaviours.md`) — and falls back to
    /// `~/.config/zed` on every non-Windows platform, macOS included.
    /// Gated to unix because the Windows arm resolves through `%APPDATA%`
    /// first, the way `platform::default_zed_settings_path` splits.
    #[cfg(unix)]
    #[test]
    fn zed_settings_path_honours_xdg_then_home() {
        let no_xdg = |_: &str| String::new();
        assert_eq!(
            zed_settings_path("/home/omega", &no_xdg),
            "/home/omega/.config/zed/settings.json"
        );

        let with_xdg = |key: &str| -> String {
            if key == "XDG_CONFIG_HOME" {
                return "/xdg/config".to_string();
            }
            String::new()
        };
        assert_eq!(
            zed_settings_path("/home/omega", &with_xdg),
            "/xdg/config/zed/settings.json"
        );

        // An XDG that is set but blank is unset, not a path.
        let blank_xdg = |key: &str| -> String {
            if key == "XDG_CONFIG_HOME" {
                return "   ".to_string();
            }
            String::new()
        };
        assert_eq!(
            zed_settings_path("/home/omega", &blank_xdg),
            "/home/omega/.config/zed/settings.json"
        );
    }
}
