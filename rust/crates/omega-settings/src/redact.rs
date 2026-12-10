//! The redacted copy of the settings tree.
//!
//! Ported from `omega/internal/settings/redact.go` (`RedactedValue`,
//! `Settings.Redacted`, `Settings.HasSecret`).
//!
//! The secrets are the feed and bridge bearer tokens, the database password,
//! the storage access and secret keys, the NVIDIA API key and every value of
//! the providers account map. A redacted copy is what `config show` and
//! `config get` print, so a screenshot or a pasted terminal transcript
//! cannot leak a credential. The receiver is never modified: the accounts
//! map is copied before it is masked.

use crate::settings::Settings;

/// The placeholder that replaces every secret in a redacted copy of the
/// settings.
///
/// Ported from `omega/internal/settings/redact.go` (`RedactedValue`).
pub const REDACTED_VALUE: &str = "***REDACTED***";

impl Settings {
    /// Returns a copy of the settings with every secret masked.
    ///
    /// Ported from `omega/internal/settings/redact.go` (`Settings.Redacted`).
    pub fn redacted(&self) -> Settings {
        let mut out = self.clone();
        if !out.feed.auth_token.is_empty() {
            out.feed.auth_token = REDACTED_VALUE.to_string();
        }
        if !out.bridge.auth_token.is_empty() {
            out.bridge.auth_token = REDACTED_VALUE.to_string();
        }
        if !out.database.password.is_empty() {
            out.database.password = REDACTED_VALUE.to_string();
        }
        if !out.storage.access_key.is_empty() {
            out.storage.access_key = REDACTED_VALUE.to_string();
        }
        if !out.storage.secret_key.is_empty() {
            out.storage.secret_key = REDACTED_VALUE.to_string();
        }
        if !out.nvidia.api_key.is_empty() {
            out.nvidia.api_key = REDACTED_VALUE.to_string();
        }
        if !out.providers.accounts.is_empty() {
            let mut accounts = std::collections::BTreeMap::new();
            for (name, key) in &out.providers.accounts {
                if !key.is_empty() {
                    accounts.insert(name.clone(), REDACTED_VALUE.to_string());
                } else {
                    accounts.insert(name.clone(), key.clone());
                }
            }
            out.providers.accounts = accounts;
        }
        out
    }

    /// Reports whether the settings carry at least one secret. It is a
    /// convenience for callers that want to warn before printing a raw
    /// document.
    ///
    /// Ported from `omega/internal/settings/redact.go` (`Settings.HasSecret`).
    pub fn has_secret(&self) -> bool {
        !self.feed.auth_token.is_empty()
            || !self.bridge.auth_token.is_empty()
            || !self.database.password.is_empty()
            || !self.storage.access_key.is_empty()
            || !self.storage.secret_key.is_empty()
            || !self.nvidia.api_key.is_empty()
            || !self.providers.accounts.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defaults::default_settings;

    fn with_secrets() -> Settings {
        let mut settings = default_settings().expect("default settings");
        settings.feed.auth_token = "feed-token".to_string();
        settings.bridge.auth_token = "bridge-token".to_string();
        settings.database.password = "db-password".to_string();
        settings.storage.access_key = "access-key".to_string();
        settings.storage.secret_key = "secret-key".to_string();
        settings.nvidia.api_key = "nvidia-key".to_string();
        settings
            .providers
            .accounts
            .insert("NVIDIA_AGENT_1".to_string(), "nvapi-1".to_string());
        settings
            .providers
            .accounts
            .insert("TOKENHARBOR_AGENT1".to_string(), "thk_1".to_string());
        settings
    }

    #[test]
    fn redacted_masks_every_secret() {
        let original = with_secrets();
        let redacted = original.redacted();
        assert_eq!(redacted.feed.auth_token, REDACTED_VALUE);
        assert_eq!(redacted.bridge.auth_token, REDACTED_VALUE);
        assert_eq!(redacted.database.password, REDACTED_VALUE);
        assert_eq!(redacted.storage.access_key, REDACTED_VALUE);
        assert_eq!(redacted.storage.secret_key, REDACTED_VALUE);
        assert_eq!(redacted.nvidia.api_key, REDACTED_VALUE);
        for (name, value) in &redacted.providers.accounts {
            assert_eq!(value, REDACTED_VALUE, "account {name}");
        }
        assert!(redacted.has_secret());

        // The original keeps its values: redaction never mutates the receiver.
        assert_eq!(original.feed.auth_token, "feed-token");
        assert_eq!(
            original
                .providers
                .accounts
                .get("NVIDIA_AGENT_1")
                .map(String::as_str),
            Some("nvapi-1")
        );
    }

    #[test]
    fn redacted_output_hides_no_raw_secret() {
        let settings = with_secrets();
        let out = crate::json::marshal_indent(&settings.redacted().to_json());
        for secret in [
            "feed-token",
            "bridge-token",
            "db-password",
            "access-key",
            "secret-key",
            "nvidia-key",
            "nvapi-1",
            "thk_1",
        ] {
            assert!(!out.contains(secret), "redacted document leaked {secret}");
        }
        assert!(
            out.contains(REDACTED_VALUE),
            "redacted document has no placeholder"
        );
    }
}
