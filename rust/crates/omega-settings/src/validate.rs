//! The aggregated validator: every invalid value is reported at once, so a
//! user fixes the file in one pass instead of one error per run.
//!
//! Ported from `omega/internal/settings/validate.go` (`isLoopbackBind`,
//! `isFamilyPrefixRune`, `validateCodexChatGPTAccounts`, `validAccountID`,
//! `looksLikeEnvAccountID`, `Settings.Validate`).
//!
//! The URL check mirrors Go's `net/url.Parse`: a value parses when it has a
//! scheme and a host, and the https rule is relaxed for the loopback
//! hostnames.

use std::collections::BTreeSet;

use crate::settings::Settings;

/// Reports whether a bind address only accepts local traffic.
///
/// Ported from `omega/internal/settings/validate.go` (`isLoopbackBind`).
pub fn is_loopback_bind(addr: &str) -> bool {
    matches!(
        addr.trim().to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "::1" | "[::1]"
    )
}

/// Reports whether a rune may appear in a provider family prefix.
///
/// Ported from `omega/internal/settings/validate.go` (`isFamilyPrefixRune`).
pub fn is_family_prefix_rune(rune: char) -> bool {
    rune == '_' || rune.is_ascii_uppercase() || rune.is_ascii_digit()
}

/// Accepts the identifiers Codex and goose can use as a provider id or a
/// file stem.
///
/// Ported from `omega/internal/settings/validate.go` (`validAccountID`).
pub fn valid_account_id(id: &str) -> bool {
    if id.is_empty() || id.chars().count() > 64 {
        return false;
    }
    for (index, rune) in id.chars().enumerate() {
        let ok = match rune {
            'a'..='z' => true,
            '-' | '_' => true,
            '0'..='9' => index > 0,
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}

/// Reports whether an id would collide with a provider id derived from a
/// `<FAMILY>_AGENT_<N>` variable (nvidia1, nvidia12, tokenharbor2). The
/// trailing digits alone are not enough: "2fa" is a fine id.
///
/// Ported from `omega/internal/settings/validate.go` (`looksLikeEnvAccountID`).
pub fn looks_like_env_account_id(id: &str) -> bool {
    let prefix: String = id
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .to_string();
    !prefix.is_empty() && prefix != id
}

/// Checks the OAuth account ids Codex gets a provider table for. They end
/// up as TOML table keys and profile file names, so anything but a
/// lowercase word would silently produce an unusable config; a duplicate
/// silently drops one account, and the ids Codex reserves (plus the ids
/// Omega derives from the environment, which follow the same `<family><n>`
/// shape) would shadow a built-in or managed provider.
///
/// Ported from `omega/internal/settings/validate.go`
/// (`validateCodexChatGPTAccounts`).
fn validate_codex_chatgpt_accounts(accounts: &[String], problems: &mut Vec<String>) {
    let field = "clients.codex.chatgpt_accounts";
    let reserved: BTreeSet<&str> = [
        "openai",
        "ollama",
        "lmstudio",
        "amazon-bedrock",
        "amazon-bedrock-runtime",
        "gcp",
        "chatgpt",
        "codex",
        "omega",
    ]
    .into_iter()
    .collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for raw in accounts {
        let id = raw.trim();
        if !valid_account_id(id) {
            problems.push(format!(
                "{}: {:?} is not a valid account id (use lowercase letters, digits, '-' or '_', starting with a letter)",
                field, raw
            ));
            continue;
        }
        if reserved.contains(id) {
            problems.push(format!(
                "{}: {:?} is reserved by Codex; choose another id",
                field, id
            ));
            continue;
        }
        if looks_like_env_account_id(id) {
            let prefix: String = id
                .trim_end_matches(|c: char| c.is_ascii_digit())
                .to_string();
            problems.push(format!(
                "{}: {:?} collides with the id Omega derives from {}_AGENT_<N>; choose another id",
                field, id, prefix
            ));
            continue;
        }
        if seen.contains(id) {
            problems.push(format!("{}: {:?} is listed more than once", field, id));
            continue;
        }
        seen.insert(id.to_string());
    }
}

/// Reports every invalid value at once.
///
/// Ported from `omega/internal/settings/validate.go` (`Settings.Validate`).
impl Settings {
    /// Validates the whole tree and returns the aggregated error text, or
    /// `None` when every value is valid.
    pub fn validate(&self) -> Option<String> {
        let mut problems: Vec<String> = Vec::new();
        fn add(problems: &mut Vec<String>, field: &str, reason: &str) {
            problems.push(format!("{}: {}", field, reason));
        }
        fn secure(problems: &mut Vec<String>, field: &str, raw: &str) {
            if raw.trim().is_empty() {
                problems.push(format!("{}: must not be empty", field));
                return;
            }
            match parse_url(raw) {
                None => problems.push(format!("{}: {:?} is not a valid URL", field, raw)),
                Some(parsed) => {
                    let hostname = parsed.hostname.as_str();
                    let is_loopback = hostname == "localhost"
                        || hostname == "127.0.0.1"
                        || hostname == "::1"
                        || hostname == "[::1]";
                    if parsed.scheme != "https" && !is_loopback {
                        problems.push(format!(
                            "{}: must use https:// (http:// is allowed only for localhost)",
                            field
                        ));
                    }
                }
            }
        }

        secure(
            &mut problems,
            "autoservices.base_url",
            &self.auto_services.base_url,
        );
        if self.auto_services.config_dir.is_empty() {
            add(
                &mut problems,
                "autoservices.config_dir",
                "must not be empty",
            );
        }
        if self.auto_services.state_dir.is_empty() {
            add(&mut problems, "autoservices.state_dir", "must not be empty");
        }
        if self.auto_services.zed.enabled && self.auto_services.zed.path.is_empty() {
            add(
                &mut problems,
                "autoservices.zed.path",
                "must not be empty when zed is enabled",
            );
        }

        if self.media_fix.threshold < 1 {
            add(&mut problems, "media_fix.threshold", "must be >= 1");
        }
        if self.providers.families.is_empty() {
            add(
                &mut problems,
                "providers.families",
                "at least one family is required",
            );
        }
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for (index, family) in self.providers.families.iter().enumerate() {
            let field = format!("providers.families[{}]", index);
            let prefix = family.prefix.trim().to_uppercase();
            if prefix.is_empty() {
                add(
                    &mut problems,
                    &format!("{}.prefix", field),
                    "must not be empty",
                );
                continue;
            }
            for rune in prefix.chars() {
                if !is_family_prefix_rune(rune) {
                    add(
                        &mut problems,
                        &format!("{}.prefix", field),
                        "must contain only A-Z, 0-9 and _",
                    );
                    break;
                }
            }
            if seen.contains(&prefix) {
                add(
                    &mut problems,
                    &format!("{}.prefix", field),
                    "duplicate family prefix",
                );
            }
            seen.insert(prefix);
            secure(
                &mut problems,
                &format!("{}.base_url", field),
                &family.base_url,
            );
            if !family.client_base_url.is_empty() {
                secure(
                    &mut problems,
                    &format!("{}.client_base_url", field),
                    &family.client_base_url,
                );
            }
            if !family.tier_url.is_empty() {
                secure(
                    &mut problems,
                    &format!("{}.tier_url", field),
                    &family.tier_url,
                );
            }
            match family.wire_api.as_str() {
                "" | "chat" | "responses" => {}
                _ => add(
                    &mut problems,
                    &format!("{}.wire_api", field),
                    "must be \"chat\" or \"responses\"",
                ),
            }
        }

        if self.feed.enabled && self.feed.auth_token.is_empty() {
            add(
                &mut problems,
                "feed.auth_token",
                "required when the feed server is enabled",
            );
        }
        if self.feed.port < 1 || self.feed.port > 65535 {
            add(&mut problems, "feed.port", "must be between 1 and 65535");
        }

        match self.logging.level.trim().to_ascii_lowercase().as_str() {
            "debug" | "info" | "warn" | "warning" | "error" => {}
            _ => add(
                &mut problems,
                "logging.level",
                "must be one of debug, info, warn, error",
            ),
        }

        if self.server.port < 1 || self.server.port > 65535 {
            add(&mut problems, "server.port", "must be between 1 and 65535");
        }
        if self.database.host.is_empty() {
            add(&mut problems, "database.host", "must not be empty");
        }
        if self.database.user.is_empty() {
            add(&mut problems, "database.user", "must not be empty");
        }
        if self.database.name.is_empty() {
            add(&mut problems, "database.name", "must not be empty");
        }
        match self.database.ssl_mode.as_str() {
            "disable" | "require" | "verify-ca" | "verify-full" => {}
            _ => add(
                &mut problems,
                "database.ssl_mode",
                "must be one of disable, require, verify-ca, verify-full",
            ),
        }
        if self.nvidia.timeout <= crate::duration::Duration(0) {
            add(&mut problems, "nvidia.timeout", "must be positive");
        }
        match self.mcp.transport.as_str() {
            "stdio" | "http" => {}
            _ => add(
                &mut problems,
                "mcp.transport",
                "must be \"stdio\" or \"http\"",
            ),
        }
        if self.job.worker_count < 1 {
            add(&mut problems, "job.worker_count", "must be >= 1");
        }
        if self.job.queue_size < 1 {
            add(&mut problems, "job.queue_size", "must be >= 1");
        }
        if self.job.timeout <= crate::duration::Duration(0) {
            add(&mut problems, "job.timeout", "must be positive");
        }
        if self.update.enabled && !self.update.manifest_url.trim().is_empty() {
            secure(
                &mut problems,
                "update.manifest_url",
                &self.update.manifest_url,
            );
        }
        if self.update.check_interval <= crate::duration::Duration(0) {
            add(&mut problems, "update.check_interval", "must be positive");
        }
        match self.providers.models.trim().to_ascii_lowercase().as_str() {
            "free_only" | "all" => {}
            _ => add(
                &mut problems,
                "providers.models",
                "must be \"free_only\" or \"all\"",
            ),
        }
        if self.providers.tier_recheck_interval <= crate::duration::Duration(0) {
            add(
                &mut problems,
                "providers.tier_recheck_interval",
                "must be positive",
            );
        }
        if self.limits.monitor_interval <= crate::duration::Duration(0) {
            add(&mut problems, "limits.monitor_interval", "must be positive");
        }
        if self.limits.model_cooldown <= crate::duration::Duration(0) {
            add(&mut problems, "limits.model_cooldown", "must be positive");
        }
        if self.limits.account_cooldown <= crate::duration::Duration(0) {
            add(&mut problems, "limits.account_cooldown", "must be positive");
        }
        if self.clients.codex.enabled && self.clients.codex.path.is_empty() {
            add(
                &mut problems,
                "clients.codex.path",
                "must not be empty when enabled",
            );
        }
        if self.clients.hermes.enabled
            && (self.clients.hermes.path.is_empty() || self.clients.hermes.env_path.is_empty())
        {
            add(
                &mut problems,
                "clients.hermes.path/env_path",
                "must not be empty when enabled",
            );
        }
        if self.clients.antigravity.enabled && self.clients.antigravity.path.is_empty() {
            add(
                &mut problems,
                "clients.antigravity.path",
                "must not be empty when enabled",
            );
        }
        if !self.clients.antigravity.gemini_base_url.is_empty() {
            secure(
                &mut problems,
                "clients.antigravity.gemini_base_url",
                &self.clients.antigravity.gemini_base_url,
            );
        }
        validate_codex_chatgpt_accounts(&self.clients.codex.chatgpt_accounts, &mut problems);
        if self.clients.goose.enabled && self.clients.goose.dir.trim().is_empty() {
            add(
                &mut problems,
                "clients.goose.dir",
                "must not be empty when goose is enabled",
            );
        }
        let account = self.agents.default_account.trim().to_string();
        let model = self.agents.default_model.trim().to_string();
        if !account.is_empty() && model.is_empty() {
            add(
                &mut problems,
                "agents.default_model",
                "required when agents.default_account is set",
            );
        }
        if !model.is_empty() && account.is_empty() {
            add(
                &mut problems,
                "agents.default_account",
                "required when agents.default_model is set",
            );
        }
        if self.memory.enabled {
            match self
                .memory
                .compaction
                .strategy
                .trim()
                .to_ascii_lowercase()
                .as_str()
            {
                "model" | "deterministic" => {}
                _ => add(
                    &mut problems,
                    "memory.compaction.strategy",
                    "must be \"model\" or \"deterministic\"",
                ),
            }
            if self.memory.compaction.after_turns < 1 {
                add(
                    &mut problems,
                    "memory.compaction.after_turns",
                    "must be >= 1",
                );
            }
            if self.memory.compaction.token_budget_pct < 1
                || self.memory.compaction.token_budget_pct > 100
            {
                add(
                    &mut problems,
                    "memory.compaction.token_budget_pct",
                    "must be between 1 and 100",
                );
            }
            if self.memory.compaction.token_budget_tokens < 1 {
                add(
                    &mut problems,
                    "memory.compaction.token_budget_tokens",
                    "must be >= 1",
                );
            }
            if self.memory.compaction.keep_turns < 1 {
                add(
                    &mut problems,
                    "memory.compaction.keep_turns",
                    "must be >= 1",
                );
            }
            if self.memory.compaction.tool_output_cap_bytes < 1 {
                add(
                    &mut problems,
                    "memory.compaction.tool_output_cap_bytes",
                    "must be >= 1",
                );
            }
        }
        if self.bridge.enabled {
            if self.bridge.bind.is_empty() {
                add(&mut problems, "bridge.bind", "must not be empty");
            }
            if self.bridge.port < 1 || self.bridge.port > 65535 {
                add(&mut problems, "bridge.port", "must be between 1 and 65535");
            }
            if self.bridge.auth_token.trim().is_empty() && !self.bridge.allow_anonymous {
                add(
                    &mut problems,
                    "bridge.auth_token",
                    "required when the bridge is enabled (it fronts paid keys); set \
                     bridge.allow_anonymous=true to front it with no token",
                );
            }
            // Anything other than loopback without a token is an open proxy
            // to the configured provider keys.
            if self.bridge.allow_anonymous && !is_loopback_bind(&self.bridge.bind) {
                add(
                    &mut problems,
                    "bridge.allow_anonymous",
                    "only permitted with a loopback bind address",
                );
            }
            // allow_anonymous with a pinned token is contradictory: the
            // operator either opens the bridge or pins a token, not both.
            if self.bridge.allow_anonymous && !self.bridge.auth_token.trim().is_empty() {
                add(
                    &mut problems,
                    "bridge.allow_anonymous",
                    "must not be set together with bridge.auth_token; either pin a token or open \
                     the bridge, not both",
                );
            }
            match self.bridge.rotation.trim().to_ascii_lowercase().as_str() {
                "least_used" | "round_robin" | "sticky" => {}
                _ => add(
                    &mut problems,
                    "bridge.rotation",
                    "must be \"least_used\", \"round_robin\" or \"sticky\"",
                ),
            }
            match self.bridge.models.trim().to_ascii_lowercase().as_str() {
                "inherit" | "free_only" | "all" => {}
                _ => add(
                    &mut problems,
                    "bridge.models",
                    "must be \"inherit\", \"free_only\" or \"all\"",
                ),
            }
            if self.bridge.mcp.enabled {
                match self
                    .bridge
                    .mcp
                    .transport
                    .trim()
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "stdio" | "http" => {}
                    _ => add(
                        &mut problems,
                        "bridge.mcp.transport",
                        "must be \"stdio\" or \"http\"",
                    ),
                }
            }
        }

        if problems.is_empty() {
            None
        } else {
            Some(format!("settings invalid: {}", problems.join("; ")))
        }
    }
}

/// A parsed URL, reduced to what the validator looks at.
struct ParsedUrl {
    scheme: String,
    hostname: String,
}

/// Parses a URL the way `net/url.Parse` does for absolute URLs: a scheme
/// followed by `://` and a host. Returns `None` for a value Go would reject
/// or that carries no host.
fn parse_url(raw: &str) -> Option<ParsedUrl> {
    let trimmed = raw.trim();
    let (scheme, rest) = match trimmed.split_once(':') {
        Some((scheme, rest)) => (scheme.to_ascii_lowercase(), rest),
        None => return None,
    };
    if rest.trim_start_matches('/') != rest || !rest.starts_with("//") {
        // Go treats a scheme without an authority as host-less, and a value
        // with no scheme at all is relative: both fail the host check.
        if !trimmed.contains("://") {
            return Some(ParsedUrl {
                scheme,
                hostname: String::new(),
            });
        }
    }
    let authority = rest.trim_start_matches('/');
    let host = authority
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_string();
    let hostname = match host.rsplit_once('@') {
        Some((_, after)) => after.to_string(),
        None => host,
    };
    let hostname = match hostname.split_once(':') {
        Some((name, _)) => name.to_string(),
        None => hostname,
    };
    let hostname = hostname.trim_matches(['[', ']']).to_string();
    Some(ParsedUrl { scheme, hostname })
}

#[cfg(test)]
mod tests {
    use crate::defaults::defaults;
    use crate::settings::Settings;

    fn open_bridge(bind: &str) -> Settings {
        let mut settings = defaults("/home/test");
        settings.bridge.enabled = true;
        settings.bridge.allow_anonymous = true;
        settings.bridge.bind = bind.to_string();
        settings
    }

    #[test]
    fn bridge_anonymous_requires_loopback() {
        assert!(open_bridge("127.0.0.1").validate().is_none());
        assert!(open_bridge("0.0.0.0").validate().is_some());

        let mut settings = defaults("/home/test");
        settings.bridge.enabled = true;
        assert!(settings.validate().is_some());
    }

    #[test]
    fn bridge_anonymous_forbids_a_pinned_token() {
        let mut settings = defaults("/home/test");
        settings.bridge.enabled = true;
        settings.bridge.allow_anonymous = true;
        settings.bridge.auth_token = "tok".to_string();
        settings.bridge.bind = "127.0.0.1".to_string();
        let error = settings.validate().expect("pinned token must be rejected");
        assert!(
            error.contains("bridge.allow_anonymous"),
            "validation error does not name allow_anonymous: {error}"
        );

        // Opening the bridge with no token on loopback is still fine.
        settings.bridge.auth_token = String::new();
        assert_eq!(settings.validate(), None);
    }

    #[test]
    fn validate_aggregates_problems() {
        let mut settings = defaults("/home/test");
        settings.auto_services.base_url = "http://example.com/v1".to_string();
        settings.feed.enabled = true;
        settings.feed.auth_token = String::new();
        settings.logging.level = "loud".to_string();
        let duplicate = settings.providers.families[0].clone();
        settings.providers.families.push(duplicate);
        let error = settings.validate().expect("expected validation failure");
        for want in [
            "autoservices.base_url",
            "feed.auth_token",
            "logging.level",
            "duplicate family prefix",
        ] {
            assert!(
                error.contains(want),
                "validation error missing {want:?}: {error}"
            );
        }
    }
}
