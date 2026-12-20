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

use crate::defaults::equal_fold;
use crate::settings::Settings;

/// Records one validation problem, the way the nested `add` inside
/// `Settings::validate` does: the field path and the reason on one line.
fn note(problems: &mut Vec<String>, field: &str, reason: &str) {
    problems.push(format!("{field}: {reason}"));
}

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

/// Reports whether a software config path is one the writer can resolve on
/// every platform: it must be anchored at the user's home (`~/…`) or at a
/// Windows environment variable (`%USERPROFILE%…`, `%APPDATA%…`).
///
/// A bare relative path is the defect this exists to refuse. Resolved
/// against the daemon's working directory it silently writes into a file
/// nobody reads — the exact failure `rust/configs/software.40.md` names when
/// it says "a wrong path writes into a file that is not read".
pub fn is_anchored_config_path(path: &str) -> bool {
    let trimmed = path.trim();
    trimmed.starts_with("~/") || trimmed.starts_with("%")
}

/// Checks the `software` inventory: every entry that is switched on must
/// resolve to a real, platform-anchored config path on all three desktop
/// platforms, and no entry may name a path that resolves to the working
/// directory (AGENTS.md rule 26, rule 44 and rule 54).
fn validate_software(software: &[crate::settings::SoftwareTarget], problems: &mut Vec<String>) {
    const VERDICTS: &[&str] = &["FILE", "CLI", "MARKETPLACE-GUI", "API", "UNKNOWN", "NONE"];
    const TRANSPORTS: &[&str] = &["stdio", "sse", "streamable_http"];
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (index, entry) in software.iter().enumerate() {
        let field = format!("software[{index}]");
        let slug = entry.slug.trim();
        if slug.is_empty() {
            note(problems, &format!("{field}.slug"), "must not be empty");
            continue;
        }
        if !seen.insert(slug.to_ascii_lowercase()) {
            note(
                problems,
                &format!("{field}.slug"),
                "duplicate software slug",
            );
        }
        if !VERDICTS.contains(&entry.mcp_verdict.trim()) {
            note(
                problems,
                &format!("{field}.mcp_verdict"),
                "must be \"FILE\", \"CLI\", \"MARKETPLACE-GUI\", \"API\", \"UNKNOWN\" or \"NONE\"",
            );
        }
        for transport in &entry.transports {
            if !TRANSPORTS.contains(&transport.trim()) {
                note(
                    problems,
                    &format!("{field}.transports"),
                    "must contain only \"stdio\", \"sse\" and \"streamable_http\"",
                );
            }
        }
        // A file-installable client with no registration key cannot be
        // written to: the renderer has nowhere to put the entry.
        if entry.file_installable && entry.mcp_key.trim().is_empty() {
            note(
                problems,
                &format!("{field}.mcp_key"),
                "required when the client is file-installable",
            );
        }
        if !entry.enabled {
            continue;
        }
        for (platform, path) in [
            ("config_path_linux", &entry.config_path_linux),
            ("config_path_darwin", &entry.config_path_darwin),
            ("config_path_windows", &entry.config_path_windows),
        ] {
            if path.trim().is_empty() {
                note(
                    problems,
                    &format!("{field}.{platform}"),
                    "must not be empty when the entry is enabled",
                );
            } else if !is_anchored_config_path(path) {
                note(
                    problems,
                    &format!("{field}.{platform}"),
                    "must be anchored at the home directory (~/) or a Windows environment variable (%), never a path relative to the working directory",
                );
            }
        }
    }
}

/// Reports whether a value may be used as an HTTP header name, which RFC
/// 7230 §3.2 defines as a `token`: one or more of `!#$%&'*+-.^_`|~`, the
/// digits and the ASCII letters, with no spaces, colons or control
/// characters.
///
/// Go does not validate the family's key header, but a name outside the
/// token set is dropped by the HTTP stack, so the key would travel as an
/// anonymous request and every call on that family would fail. The port
/// refuses it here instead, naming the offending header.
pub fn valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|byte| match byte {
            b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'.' | b'^' | b'_'
            | b'`' | b'|' | b'~' => true,
            byte => byte.is_ascii_alphanumeric(),
        })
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
            // Position zero is the one place the separator is not allowed:
            // the id becomes a TOML table key and a profile file name, and
            // the refusal below promises "starting with a letter".
            '-' | '_' => index > 0,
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
            // The free-id marker is a settings datum, so a spelling the
            // consumers do not know must be refused here rather than read
            // as a guess downstream.
            match family.free_marker.trim().to_ascii_lowercase().as_str() {
                "" | "none" | ":free" | "-free" | "both" => {}
                _ => add(
                    &mut problems,
                    &format!("{}.free_marker", field),
                    "must be \"\", \"none\", \":free\", \"-free\" or \"both\"",
                ),
            }
            // The auth shape is the datum AGENTS.md rule 15 turns on: "the
            // auth token never travels in a URL query string except on the
            // Gemini surface", whose contract requires `?key=`. A token in a
            // URL lands in logs, shell history and crash reports, so the one
            // exception is pinned to the one family whose contract needs it
            // and every other family claiming it is refused here rather than
            // discovered in a log file.
            match family.auth.trim().to_ascii_lowercase().as_str() {
                "" | "bearer" | "header" | "query" | "signature" | "basic" | "none" => {}
                _ => add(
                    &mut problems,
                    &format!("{}.auth", field),
                    "must be \"\", \"bearer\", \"header\", \"query\", \"signature\", \"basic\" or \"none\"",
                ),
            }
            if family.auth.trim().eq_ignore_ascii_case("query")
                && !equal_fold(&family.prefix, "GEMINI")
            {
                add(
                    &mut problems,
                    &format!("{}.auth", field),
                    "a credential in a URL query string is allowed only on the Gemini surface (AGENTS.md rule 15)",
                );
            }
            // A family that authenticates with its own header must name it:
            // `auth: "header"` with an empty `api_key_header` would send the
            // key as a bearer token to an upstream that refuses one, and the
            // failure would look like a bad credential rather than a bad
            // entry.
            if family.auth.trim().eq_ignore_ascii_case("header")
                && !valid_header_name(&family.api_key_header)
            {
                add(
                    &mut problems,
                    &format!("{}.api_key_header", field),
                    "must name the family's own header when auth is \"header\"",
                );
            }
            // The key header carries a secret, so a name that cannot be an
            // HTTP header would be dropped by the stack and every call on
            // the family would go out anonymous. An empty value is valid:
            // it means the default `Authorization: Bearer`.
            const HEADER_PROBLEM: &str =
                "must be a valid HTTP header name (no spaces, colons or control characters)";
            if !family.api_key_header.is_empty() && !valid_header_name(&family.api_key_header) {
                add(
                    &mut problems,
                    &format!("{}.api_key_header", field),
                    &format!("{:?} {}", family.api_key_header, HEADER_PROBLEM),
                );
            }
            for name in family.extra_headers.keys() {
                if !valid_header_name(name) {
                    add(
                        &mut problems,
                        &format!("{}.extra_headers", field),
                        &format!("{:?} {}", name, HEADER_PROBLEM),
                    );
                }
            }
        }

        validate_software(&self.software, &mut problems);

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
            // The refusal names every spelling the match above accepts: a
            // message that omits one sends an operator to rewrite a level the
            // loader already understands.
            _ => add(
                &mut problems,
                "logging.level",
                "must be one of debug, info, warn, warning, error",
            ),
        }

        if self.server.port < 1 || self.server.port > 65535 {
            add(&mut problems, "server.port", "must be between 1 and 65535");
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
            // An enabled bridge with no token is not an error: the bridge is
            // on by default, and the loader mints and pins a random token on
            // first load (`ensure_bridge_token`), so an operator who sets no
            // token still gets an authenticated bridge. Only the two
            // genuinely contradictory configurations below are refused.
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

/// Reports the values that load and run but work against each other.
///
/// This is the advisory channel, and it is separate from `validate` on
/// purpose: everything here is a judgement call the operator is allowed to
/// make, so a note never refuses the file the way a problem does. The caller
/// decides whether to print it (`config validate` is the natural place).
impl Settings {
    /// Returns the advisory notes for this tree, empty when every value also
    /// reads the way it was meant.
    pub fn warnings(&self) -> Vec<String> {
        let mut notes: Vec<String> = Vec::new();
        // The bridge tunables are checked whether or not the bridge is
        // enabled. The file is the operator's intent, so a value that is
        // wrong today is wrong the day they enable the bridge; and a warning
        // about a section they never turn on costs nothing either way.
        //
        // An overload stand-down that outlasts the cooldown benches an
        // account for longer after a busy queue than after a provider-side
        // limit, which takes a key out of rotation that was never the
        // problem. Each value is clamped on its own by `normalize`, so this
        // is advice about the pair rather than a rule about either one.
        if self.bridge.overload_bench > self.bridge.cooldown {
            notes.push(format!(
                "bridge.overload_bench: {} is longer than bridge.cooldown ({}); an account stands \
                 down for longer after an overload than it would after a limit",
                self.bridge.overload_bench, self.bridge.cooldown
            ));
        }
        // The rate-limit queue: a deadline shorter than one gate means no
        // throttle can ever be waited out — the queue exists on paper and
        // every request takes the rotation path anyway. That is a coherent
        // setting only when the operator meant it, and a queue that cannot
        // serve one request is worth a sentence saying so.
        if self.bridge.limit_queue_capacity > 0
            && self.bridge.limit_queue < self.bridge.throttle_gate
        {
            notes.push(format!(
                "bridge.limit_queue: {} is shorter than bridge.throttle_gate ({}); a throttled \
                 request can never be held for one full gate, so the queue degrades to the \
                 rotation path on every request",
                self.bridge.limit_queue, self.bridge.throttle_gate
            ));
        }
        notes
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
    // The port is stripped WITHOUT splitting on a colon inside brackets.
    //
    // `split_once(':')` on an IPv6 literal cut at the first colon inside the
    // address: `http://[::1]:8090/v1` has host `[::1]:8090`, the split yielded
    // `"["`, and `trim_matches` turned that into `""`. So every IPv6 loopback URL
    // read as a URL with no host, `is_loopback` was false, and `secure` refused it
    // with "must use https://" — a valid local endpoint was unrepresentable in
    // `autoservices.base_url`, in any family's `base_url`, and in the update
    // manifest URL.
    //
    // The two comparisons against `"::1"` and `"[::1]"` below were dead code: the
    // brackets were always stripped first.
    let hostname = if hostname.starts_with('[') {
        // A bracketed literal ends at its own closing bracket; anything after it is
        // the port and is dropped.
        match hostname.find(']') {
            Some(close) => hostname[1..close].to_string(),
            None => hostname.trim_start_matches('[').to_string(),
        }
    } else {
        match hostname.split_once(':') {
            Some((name, _)) => name.to_string(),
            None => hostname,
        }
    };
    Some(ParsedUrl { scheme, hostname })
}

#[cfg(test)]
mod tests {
    use crate::defaults::defaults;
    use crate::settings::Settings;
    use crate::validate::valid_account_id;

    fn open_bridge(bind: &str) -> Settings {
        let mut settings = defaults("/home/test");
        settings.bridge.enabled = true;
        settings.bridge.allow_anonymous = true;
        settings.bridge.bind = bind.to_string();
        settings
    }

    /// The rule the refusal text states, checked against the rule the code
    /// applies: an id starts with a letter, and `-`/`_` are separators that
    /// only ever sit in the middle.
    #[test]
    fn an_account_id_starts_with_a_letter() {
        for id in ["work", "personal-2", "work_2", "a"] {
            assert!(valid_account_id(id), "{id:?} must be accepted");
        }
        for id in ["-work", "_work", "2work", "", "Work"] {
            assert!(!valid_account_id(id), "{id:?} must be refused");
        }
        let mut settings = defaults("/home/test");
        settings.clients.codex.chatgpt_accounts = vec!["_work".to_string()];
        let error = settings.validate().expect("a leading _ must be refused");
        assert!(
            error.contains("starting with a letter"),
            "the refusal must state the rule it enforces: {error}"
        );
    }

    #[test]
    fn bridge_anonymous_requires_loopback() {
        assert!(open_bridge("127.0.0.1").validate().is_none());
        assert!(open_bridge("0.0.0.0").validate().is_some());

        // An enabled bridge with no token is no longer a hard error: the
        // bridge ships enabled and the loader mints and pins a token on
        // first load (`ensure_bridge_token`), so the empty-token default
        // validates.
        let mut settings = defaults("/home/test");
        settings.bridge.enabled = true;
        assert!(settings.validate().is_none());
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

    /// Every accepted spelling of `free_marker` validates, and a spelling
    /// outside the set is refused with the set named.
    #[test]
    fn family_free_marker_names_its_accepted_set() {
        let mut settings = defaults("/home/test");
        // The shipped defaults are valid, NVIDIA's "marks nothing" value
        // included.
        assert_eq!(settings.validate(), None);

        for spelling in ["", "none", ":free", "-free", "both"] {
            settings.providers.families[0].free_marker = spelling.to_string();
            assert_eq!(
                settings.validate(),
                None,
                "{spelling:?} must be an accepted free_marker"
            );
        }

        settings.providers.families[0].free_marker = "colon".to_string();
        let error = settings
            .validate()
            .expect("an unknown spelling must be refused");
        assert!(
            error.contains("providers.families[0].free_marker"),
            "the error must name the field: {error}"
        );
        // The accepted set is named the way the other validations name theirs.
        for want in [":free", "-free", "both", "none"] {
            assert!(
                error.contains(want),
                "the error must name {want:?}: {error}"
            );
        }
        assert!(
            !error.contains("providers.families[0].wire_api"),
            "only the marker is wrong here: {error}"
        );
    }

    /// A family's key header and its extra-header names must be HTTP header
    /// tokens: a name the stack cannot carry would send every request
    /// anonymous. An empty key header is valid (it means the default), and
    /// every refusal names the offending header.
    #[test]
    fn family_key_header_must_be_a_valid_header_name() {
        let mut settings = defaults("/home/test");
        assert_eq!(settings.validate(), None);

        // An empty value means the default `Authorization: Bearer`.
        settings.providers.families[0].api_key_header = String::new();
        assert_eq!(settings.validate(), None);

        for name in [
            "x-api-key",
            "Authorization",
            "X_Goog_Api_Key",
            "anthropic-beta",
        ] {
            settings.providers.families[0].api_key_header = name.to_string();
            assert_eq!(
                settings.validate(),
                None,
                "{name:?} must be a valid header name"
            );
        }

        settings.providers.families[0].api_key_header = "x api key".to_string();
        let error = settings.validate().expect("a space must be refused");
        assert!(
            error.contains("providers.families[0].api_key_header"),
            "the error must name the field: {error}"
        );
        assert!(
            error.contains("x api key"),
            "the error must name the offending header: {error}"
        );

        settings.providers.families[0].api_key_header = "Authorization:".to_string();
        let error = settings.validate().expect("a colon must be refused");
        assert!(error.contains("api_key_header"), "{error}");

        settings.providers.families[0].api_key_header = "x-api-key\n".to_string();
        let error = settings
            .validate()
            .expect("a control character must be refused");
        assert!(error.contains("api_key_header"), "{error}");

        settings.providers.families[0].api_key_header = String::new();
        // The extra headers obey the same rule, and a well-formed set passes.
        settings.providers.families[0]
            .extra_headers
            .insert("User-Agent".to_string(), "claude-cli/2.1".to_string());
        assert_eq!(settings.validate(), None);

        settings.providers.families[0]
            .extra_headers
            .insert("bad header".to_string(), "v".to_string());
        let error = settings
            .validate()
            .expect("an extra header name with a space must be refused");
        assert!(
            error.contains("providers.families[0].extra_headers"),
            "the error must name the field: {error}"
        );
        assert!(
            error.contains("bad header"),
            "the error must name the offending header: {error}"
        );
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

    /// A validation that guards a knob the port does not use is worse than
    /// no validation: the `database.*` rules went with the section, so a
    /// binary that never opens a database is not killed at startup over a
    /// variable nobody set. A zero settings value — the shape
    /// `Config::default()` in `omega-config` builds from — must produce no
    /// problem that names the removed section. Restoring the rules fails
    /// this test, because a zero value carries an empty `database.host`,
    /// an empty `database.user` and an empty `database.name`.
    #[test]
    fn no_rule_refuses_a_database_this_port_does_not_open() {
        let problems = Settings::default().validate().unwrap_or_default();
        assert!(
            !problems.contains("database"),
            "a removed section must not be validated: {problems}"
        );
    }

    /// The rules that remain still fire: the removal took the dead knobs,
    /// not the validator.
    #[test]
    fn the_rules_that_remain_still_fire() {
        let mut settings = defaults("/home/test");
        settings.server.port = 0;
        let error = settings
            .validate()
            .expect("a zero server port must still be refused");
        assert!(error.contains("server.port"), "{error}");
    }

    /// The shipped defaults validate: the shipped file is the standard, so
    /// a rule re-added for any section the port dropped would surface here
    /// as a false fatal.
    #[test]
    fn the_shipped_defaults_validate() {
        assert_eq!(defaults("/home/test").validate(), None);
    }

    /// An overload stand-down that outlasts the cooldown is advice, not a
    /// refusal: the file still validates, the value is not rewritten, and the
    /// note names both fields so the operator can pick which one to move.
    #[test]
    fn overload_bench_above_the_cooldown_warns_without_refusing() {
        let mut settings = defaults("/home/test");
        // The shipped defaults sit inside the cooldown, so nothing to say.
        assert!(settings.warnings().is_empty());

        settings.bridge.overload_bench = crate::duration::Duration(5 * 60 * 1_000_000_000);
        let notes = settings.warnings();
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(
            notes[0].contains("bridge.overload_bench"),
            "the note must name the field: {}",
            notes[0]
        );
        assert!(notes[0].contains("bridge.cooldown"), "{}", notes[0]);
        // A warning never becomes an error, and never becomes a clamp either.
        assert_eq!(settings.validate(), None);
        assert_eq!(
            settings.bridge.overload_bench,
            crate::duration::Duration(5 * 60 * 1_000_000_000)
        );

        // At the cooldown itself there is nothing to warn about: an account
        // may stand down exactly as long as a limit benches it.
        settings.bridge.overload_bench = settings.bridge.cooldown;
        assert!(settings.warnings().is_empty());
    }

    /// The advisory is not gated on `bridge.enabled`: the file is the
    /// operator's intent, so a value that is wrong while the bridge is off is
    /// wrong the day they turn it on.
    #[test]
    fn overload_bench_warns_even_while_the_bridge_is_disabled() {
        let mut settings = defaults("/home/test");
        // The bridge ships enabled (rule 55); this test is about the disabled
        // case, so turn it off explicitly.
        settings.bridge.enabled = false;
        assert!(!settings.bridge.enabled);
        settings.bridge.overload_bench = crate::duration::Duration(10 * 60 * 1_000_000_000);
        let notes = settings.warnings();
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("bridge.overload_bench"), "{}", notes[0]);
        // The disabled bridge still validates, which is the point of keeping
        // the note out of `validate`.
        assert_eq!(settings.validate(), None);
    }
}
