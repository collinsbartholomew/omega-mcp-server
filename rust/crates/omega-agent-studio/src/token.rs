//! The `token` command, ported from `internal/autosvc/token.go`.
//!
//! The token command prints the credential a client config references so that
//! config never embeds it. It exists because Codex dropped its `chat` wire API
//! and only speaks the Responses API, which chat-only families such as NVIDIA
//! NIM do not expose; the Omega bridge translates Responses to each family's
//! native shape.
//!
//! Two credentials exist, and which one a client needs depends on where the
//! client is pointed:
//!
//! * `token --provider nvidia1` prints one account's own key, for clients
//!   pointed directly at the family endpoint.
//! * `token --bridge` (or no flag) prints the bridge's auth token, for clients
//!   pointed at the bridge (Codex with NVIDIA).
//!
//! Only the credential is ever written to stdout; warnings go to stderr and
//! are dropped by the client's capture.

use crate::config::{Config, Provider};

/// The command name.
///
/// Go: `tokenCommandName = "token"`.
pub const TOKEN_COMMAND_NAME: &str = "token";

/// The flag that selects one account.
///
/// Go: `tokenCommandFlag = "--provider"`.
pub const TOKEN_COMMAND_FLAG: &str = "--provider";

/// The flag that selects the bridge credential.
///
/// Go: `tokenCommandBridge = "--bridge"`.
pub const TOKEN_COMMAND_BRIDGE: &str = "--bridge";

/// The absolute-path fallback a client config uses when the binary is not on
/// its `PATH`.
///
/// Go: `tokenCommandSelf = "omega-auto-services"`.
pub const TOKEN_COMMAND_SELF: &str = "omega-auto-services";

/// Resolves an account id exactly as the writers name it, so "nvidia1" or the
/// bare "tokenharbor" both work.
///
/// Go: `func findProvider(providers []Provider, id string) (Provider, bool)`.
pub fn find_provider<'a>(providers: &'a [Provider], id: &str) -> Option<&'a Provider> {
    providers.iter().find(|provider| provider.id == id)
}

/// Implements the `token` command. Returns the process exit code.
///
/// Go: `func runTokenCommand(args []string) int`.
pub fn run_token_command(args: &[String], cfg: &Config) -> i32 {
    let mut provider = String::new();
    let mut bridge = false;
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == TOKEN_COMMAND_FLAG && index + 1 < args.len() {
            provider = args[index + 1].trim().to_string();
            index += 2;
            continue;
        }
        if let Some(value) = arg.strip_prefix(&format!("{TOKEN_COMMAND_FLAG}=")) {
            provider = value.trim().to_string();
        } else if arg == TOKEN_COMMAND_BRIDGE {
            bridge = true;
        }
        index += 1;
    }

    if provider.is_empty() || bridge {
        // Bridge-pointed client: the bridge authenticates it with this one
        // credential and selects the upstream account itself.
        if cfg.bridge_token.is_empty() {
            eprintln!(
                "bridge auth token is not configured; set bridge.auth_token in the settings file or OMEGA_BRIDGE_AUTH_TOKEN"
            );
            return 1;
        }
        println!("{}", cfg.bridge_token);
        return 0;
    }

    // Direct-pointed client: print exactly that account's own key.
    let Some(account) = find_provider(&cfg.providers, &provider) else {
        eprintln!("unknown provider: {provider}");
        return 1;
    };
    // The client captures stdout, so warnings are simply dropped here.
    match crate::keyfile::load_provider_key(
        account,
        &omega_logging::Logger::new(omega_logging::Level::Warn, |_line: &str| {}),
    ) {
        Ok(key) => {
            println!("{key}");
            0
        }
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(id: &str) -> Provider {
        Provider {
            id: id.to_string(),
            ..Provider::default()
        }
    }

    #[test]
    fn find_provider_matches_the_writers_naming() {
        let providers = vec![provider("nvidia1"), provider("tokenharbor")];
        assert_eq!(
            find_provider(&providers, "nvidia1").map(|p| p.id.as_str()),
            Some("nvidia1")
        );
        assert_eq!(
            find_provider(&providers, "tokenharbor").map(|p| p.id.as_str()),
            Some("tokenharbor")
        );
        assert!(find_provider(&providers, "coarena").is_none());
    }

    /// The bridge credential is printed for a bridge-pointed client, and only
    /// the credential reaches stdout.
    #[test]
    fn bridge_credential_is_printed_when_no_provider_is_named() {
        let mut cfg = Config {
            bridge_token: "bridge-token".to_string(),
            ..Config::default()
        };
        // The command writes to stdout, so the exit code is what a test can
        // assert without capturing the process's stdout.
        assert_eq!(run_token_command(&[], &cfg), 0);
        assert_eq!(run_token_command(&["--bridge".to_string()], &cfg), 0);
        // Without a configured token the command refuses.
        cfg.bridge_token = String::new();
        assert_eq!(run_token_command(&[], &cfg), 1);
    }

    /// An unknown account is refused rather than printing nothing.
    #[test]
    fn unknown_provider_is_refused() {
        let cfg = Config::default();
        assert_eq!(
            run_token_command(&["--provider".to_string(), "coarena".to_string()], &cfg),
            1
        );
    }
}
