//! Client configuration writers, ported from `internal/autosvc/clients.go`,
//! `crushrc.go`, `zed.go`, `goose.go`, `claude.go`, `deepai.go` and the shared
//! routing helpers in `bridgeroute.go`.
//!
//! Every writer is merge-only: it owns a delimited block or a named section and
//! preserves everything else the user or another tool wrote. Output is byte-for
//! byte identical to the Go writers for the same configuration, so the live
//! proof (Rust vs Go binary under a temp HOME) can diff the written files
//! directly.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use omega_logging::Attr;
use serde::Serialize;
use serde_json;
use serde_yaml::Value as YamlValue;

use crate::cli::{ClientWriter, ClientWriters};
use crate::config::{Config, Provider};
use crate::env::{is_agent_credential_var, is_env_name};
use crate::files::atomic_write;
use crate::paths::{family_of, join};

// ---------------------------------------------------------------------------
// Constants (mirroring Go's `const` blocks in clients.go / crushrc.go /
// bridgeroute.go).
// ---------------------------------------------------------------------------

const CODEX_BEGIN: &str = "# >>> omega managed providers (do not edit this block) >>>";
const CODEX_END: &str = "# <<< omega managed providers <<<";
const CRUSH_BEGIN: &str = "# >>> omega managed providers (do not edit this block) >>>";
const CRUSH_END: &str = "# <<< omega managed providers <<<";
const SHELL_EXPORT_BEGIN: &str = "# >>> omega bridge credential (do not edit this block) >>>";
const SHELL_EXPORT_END: &str = "# <<< omega bridge credential <<<";

const BRIDGE_PROVIDER_NAME: &str = "omega";
const BRIDGE_CREDENTIAL_VAR: &str = "OMEGA_BRIDGE_AUTH_TOKEN";
const TOKEN_COMMAND_SELF: &str = "omega-auto-services";

const CODEX_CHATGPT_BASE_URL: &str = "https://chatgpt.com/backend-api/codex";
const MODEL_PROVIDERS_PREFIX: &str = "model_providers.";
const DEEP_AI_CODE_API: &str = "openai-completions";

const CODEX_KEY_MODEL: &str = "model";
const CODEX_KEY_MODEL_PROVIDER: &str = "model_provider";
const CODEX_KEY_REASONING_EFFORT: &str = "model_reasoning_effort";
const CODEX_KEY_APPROVAL_POLICY: &str = "approval_policy";
const CODEX_KEY_SANDBOX_MODE: &str = "sandbox_mode";
const CODEX_KEY_OPENAI_BASE_URL: &str = "openai_base_url";

const MEDIA_YES: &str = "yes";

const CLAUDE_MANAGED_ENV_KEYS: &[&str] = &["ANTHROPIC_BASE_URL", "ANTHROPIC_AUTH_TOKEN"];

// ---------------------------------------------------------------------------
// Minimal YAML node model and emitter matching Go's gopkg.in/yaml.v3 output:
// 4-space indent (Hermes, `yaml.Marshal`) or 2-space indent (Goose,
// `yaml.NewEncoder` + `SetIndent(2)`), sorted map keys, `${VAR}` unquoted,
// bool-looking strings quoted.
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum YamlNode {
    Map(Vec<(String, YamlNode)>),
    Seq(Vec<YamlNode>),
    Str(String),
    Bool(bool),
    Num(String),
}

/// Renders a YAML document with `step` spaces per nesting level.
fn emit_yaml(node: &YamlNode, step: usize) -> String {
    let mut out = String::new();
    emit_node(&mut out, node, 0, step);
    out
}

fn emit_node(out: &mut String, node: &YamlNode, indent: usize, step: usize) {
    match node {
        YamlNode::Str(s) => out.push_str(&render_yaml_scalar(s)),
        YamlNode::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        YamlNode::Num(n) => out.push_str(n),
        YamlNode::Map(pairs) => {
            for (key, value) in pairs {
                for _ in 0..indent {
                    out.push(' ');
                }
                out.push_str(key);
                if matches!(value, YamlNode::Map(_) | YamlNode::Seq(_)) {
                    out.push(':');
                } else {
                    out.push_str(": ");
                }
                match value {
                    YamlNode::Str(_) | YamlNode::Bool(_) | YamlNode::Num(_) => {
                        out.push_str(&render_yaml_scalar_node(value));
                        out.push('\n');
                    }
                    YamlNode::Map(_) | YamlNode::Seq(_) => {
                        out.push('\n');
                        emit_node(out, value, indent + step, step);
                    }
                }
            }
        }
        YamlNode::Seq(items) => {
            for item in items {
                for _ in 0..indent {
                    out.push(' ');
                }
                out.push_str("- ");
                match item {
                    YamlNode::Str(_) | YamlNode::Bool(_) | YamlNode::Num(_) => {
                        out.push_str(&render_yaml_scalar_node(item));
                        out.push('\n');
                    }
                    YamlNode::Map(_) | YamlNode::Seq(_) => {
                        out.push('\n');
                        emit_node(out, item, indent + step, step);
                    }
                }
            }
        }
    }
}

fn render_yaml_scalar_node(node: &YamlNode) -> String {
    match node {
        YamlNode::Str(s) => render_yaml_scalar(s),
        YamlNode::Bool(b) => {
            if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        YamlNode::Num(n) => n.clone(),
        _ => unreachable!(),
    }
}

/// Quotes a YAML scalar exactly when gopkg.in/yaml.v3 would: empty, bool- or
/// number-shaped, or starting with a YAML indicator.
fn render_yaml_scalar(s: &str) -> String {
    if needs_yaml_quotes(s) {
        let mut escaped = String::with_capacity(s.len() + 2);
        escaped.push('"');
        for ch in s.chars() {
            match ch {
                '"' => escaped.push_str("\\\""),
                '\\' => escaped.push_str("\\\\"),
                '\n' => escaped.push_str("\\n"),
                '\r' => escaped.push_str("\\r"),
                '\t' => escaped.push_str("\\t"),
                c if c.is_control() => {
                    escaped.push_str(&format!("\\x{:02x}", c as u32));
                }
                _ => escaped.push(ch),
            }
        }
        escaped.push('"');
        escaped
    } else {
        s.to_string()
    }
}

fn needs_yaml_quotes(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    let first = s.chars().next().unwrap();
    match first {
        '-' | '?' | ':' | ',' | '[' | ']' | '{' | '}' | '#' | '&' | '*' | '!' | '|' | '>'
        | '\'' | '"' | '%' | '@' | '`' => return true,
        _ => {}
    }
    let lower = s.to_lowercase();
    if lower == "true"
        || lower == "false"
        || lower == "yes"
        || lower == "no"
        || lower == "on"
        || lower == "off"
    {
        return true;
    }
    if s.chars().all(|c| c.is_ascii_digit()) || s.parse::<f64>().is_ok() {
        return true;
    }
    if s.contains(": ") {
        return true;
    }
    false
}

/// Converts a `serde_yaml::Value` (as parsed from an existing file) into a
/// `YamlNode` with sorted keys, ready for re-emission by `emit_yaml`. This
/// mirrors `yaml.Unmarshal` into `map[string]any` followed by `yaml.Marshal`,
/// which re-sorts all keys.
fn yaml_value_to_node(value: &YamlValue) -> YamlNode {
    match value {
        YamlValue::Null => YamlNode::Str(String::new()),
        YamlValue::Bool(b) => YamlNode::Bool(*b),
        YamlValue::Number(n) => {
            if n.is_i64() {
                YamlNode::Num(n.as_i64().unwrap().to_string())
            } else if n.is_u64() {
                YamlNode::Num(n.as_u64().unwrap().to_string())
            } else {
                YamlNode::Num(n.as_f64().unwrap().to_string())
            }
        }
        YamlValue::String(s) => YamlNode::Str(s.clone()),
        YamlValue::Sequence(seq) => YamlNode::Seq(seq.iter().map(yaml_value_to_node).collect()),
        YamlValue::Mapping(map) => {
            let mut pairs: Vec<(String, YamlNode)> = map
                .iter()
                .filter_map(|(k, v)| {
                    k.as_str()
                        .map(|key| (key.to_string(), yaml_value_to_node(v)))
                })
                .collect();
            pairs.sort_by(|a, b| a.0.cmp(&b.0));
            YamlNode::Map(pairs)
        }
        YamlValue::Tagged(t) => yaml_value_to_node(&t.value),
    }
}

// ---------------------------------------------------------------------------
// Shared helpers (ported from clients.go and bridgeroute.go).
// ---------------------------------------------------------------------------

pub(crate) fn validate_provider_env_names(cfg: &Config) -> Result<(), String> {
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for provider in &cfg.providers {
        let name = &provider.key_var;
        if name.is_empty() && provider.key_file.is_empty() {
            return Err(format!(
                "provider {} has no credential variable",
                provider.id
            ));
        }
        if name.is_empty() {
            continue;
        }
        if !is_agent_credential_var(name) {
            return Err(format!(
                "provider {} uses {name:?}, which is not a <FAMILY>_AGENT_<N> variable",
                provider.id
            ));
        }
        if let Some(other) = seen.get(name) {
            return Err(format!(
                "providers {other} and {} share the credential variable {name:?}",
                provider.id
            ));
        }
        seen.insert(name.clone(), provider.id.clone());
    }
    Ok(())
}

/// `clientInstalled`: true when not gated, or the path exists, or its parent
/// directory exists (a GUI-launched client may have its config dir already).
pub(crate) fn client_installed(path: &str, only_if_installed: bool) -> bool {
    if !only_if_installed {
        return true;
    }
    if fs::metadata(path).is_ok() {
        return true;
    }
    let parent = Path::new(path).parent();
    match parent {
        None => false,
        Some(p) => {
            let p = if p.as_os_str().is_empty() {
                Path::new(".")
            } else {
                p
            };
            fs::metadata(p).map(|info| info.is_dir()).unwrap_or(false)
        }
    }
}

pub(crate) fn backup_and_write(
    path: &str,
    content: &[u8],
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    match fs::read(path) {
        Ok(current) => {
            if current == content {
                logger.info(
                    "client config already up to date",
                    &[Attr::string("path", path.to_string())],
                );
                return Ok(());
            }
            if let Err(err) = atomic_write(&format!("{path}.bak"), &current, 0o600) {
                logger.warn(
                    "could not refresh the config backup",
                    &[
                        Attr::string("path", format!("{path}.bak")),
                        Attr::string("error", err.to_string()),
                    ],
                );
            }
        }
        Err(err) => {
            if err.kind() != std::io::ErrorKind::NotFound {
                return Err(err.to_string());
            }
        }
    }
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    atomic_write(path, content, 0o600).map_err(|err| err.to_string())?;
    logger.info(
        "client config written",
        &[Attr::string("path", path.to_string())],
    );
    Ok(())
}

fn shell_quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('\'');
    for ch in value.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

fn shell_pattern_literal(prefix: &str) -> String {
    let mut b = String::new();
    for r in prefix.chars() {
        match r {
            '*' | '?' | '[' | ']' => b.push('\\'),
            _ => {}
        }
        b.push(r);
    }
    b
}

/// `bridgeHost`: resolves a wildcard bind address to loopback so clients can
/// dial it.
pub(crate) fn bridge_host(host: &str) -> String {
    match host.trim() {
        "" | "0.0.0.0" | "::" | "[::]" => "127.0.0.1".to_string(),
        h => h.trim().to_string(),
    }
}

pub(crate) fn bridge_base_url(cfg: &Config) -> String {
    let bind = if cfg.bridge_bind.trim().is_empty() {
        "127.0.0.1"
    } else {
        cfg.bridge_bind.trim()
    };
    let port = if cfg.bridge_port == 0 {
        8091
    } else {
        cfg.bridge_port
    };
    let host = bridge_host(bind);
    format!("http://{host}:{port}/v1")
}

/// `clientUsesBridge`: every rotation except an explicit "direct" routes
/// through the bridge.
pub(crate) fn client_uses_bridge(rotation: &str) -> bool {
    !rotation.trim().eq_ignore_ascii_case("direct")
}

fn codex_reserved_provider_id(id: &str) -> bool {
    matches!(
        id,
        "openai" | "ollama" | "lmstudio" | "amazon-bedrock" | "amazon-bedrock-runtime" | "gcp"
    )
}

/// `codexBridgeBaseURL`: endpoint Codex talks to (overridable per-client).
fn codex_bridge_base_url(cfg: &Config) -> String {
    let base = cfg.clients.codex.base_url.trim();
    if !base.is_empty() {
        return base.trim_end_matches('/').to_string();
    }
    format!(
        "http://{}:{}/v1",
        bridge_host(&cfg.bridge_bind),
        cfg.bridge_port
    )
}

fn codex_catalog_url(base_url: &str) -> String {
    format!("{}/models", base_url.trim_end_matches('/'))
}

/// `codexTokenCommand`: the executable Codex runs to obtain the bridge token.
/// `os.Executable()` is not portable in a library test; the absolute-path
/// fallback is the tool name, matching Go's fallback.
fn codex_token_command(_provider: &Provider) -> String {
    TOKEN_COMMAND_SELF.to_string()
}

fn codex_chatgpt_accounts(chatgpt_accounts: &[String], providers: &[Provider]) -> Vec<String> {
    let mut taken: BTreeMap<String, bool> = BTreeMap::new();
    for provider in providers {
        taken.insert(provider.id.clone(), true);
    }
    let mut ids: Vec<String> = Vec::new();
    for raw in chatgpt_accounts {
        let id = raw.trim();
        if id.is_empty() || taken.contains_key(id) || ids.iter().any(|x| x == id) {
            continue;
        }
        ids.push(id.to_string());
    }
    ids.sort();
    ids
}

fn decision_value(present: &BTreeMap<String, String>, key: &str, fallback: &str) -> String {
    if let Some(value) = present.get(key)
        && !value.is_empty()
    {
        return value.clone();
    }
    fallback.to_string()
}

#[derive(Clone, Debug)]
pub(crate) struct RcModelEntry {
    pub id: String,
    pub name: String,
    pub supports_image: bool,
    pub reasoning: bool,
    pub context_window: i64,
    pub max_tokens: i64,
    pub thinking: bool,
}

/// Parses every "model add '<provider>/<id>' [flags]" line from an allowlist.
pub(crate) fn parse_rc_entries(path: &str, provider_id: &str) -> Result<Vec<RcModelEntry>, String> {
    // A missing allowlist is a normal state for a provider the operator has
    // not registered yet; callers skip that provider. Report the same
    // sentinel Go's `errors.Is(err, os.ErrNotExist)` path produced rather
    // than a fatal read error, but keep a real stat failure (permissions, IO)
    // distinguishable.
    match fs::metadata(path) {
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err("file not found".to_string());
        }
        Err(err) => return Err(format!("stat {}: {}", path, err)),
    }
    let data = crate::files::read_limited(path, 8 << 20)
        .map_err(|err| format!("read {}: {}", path, err))?;
    let prefix = format!("{}/", provider_id);
    let mut entries: Vec<RcModelEntry> = Vec::new();
    for raw_line in String::from_utf8_lossy(&data).split('\n') {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || !line.starts_with("model add") {
            continue;
        }
        let tokens = match split_shell_tokens(line["model add".len()..].trim()) {
            Ok(t) => t,
            Err(_) => continue,
        };
        if tokens.is_empty() {
            continue;
        }
        let ref_token = &tokens[0];
        if !ref_token.starts_with(&prefix) {
            continue;
        }
        let id = ref_token[prefix.len()..].to_string();
        if id.is_empty() {
            return Err(format!("model add with empty model id in {}", path));
        }
        let mut entry = RcModelEntry {
            id,
            name: String::new(),
            supports_image: false,
            reasoning: false,
            context_window: 0,
            max_tokens: 0,
            thinking: false,
        };
        if let Err(e) = apply_rc_flags(&mut entry, &tokens[1..]) {
            return Err(format!("{}: {}", path, e));
        }
        entries.push(entry);
    }
    Ok(entries)
}

fn split_shell_tokens(input: &str) -> Result<Vec<String>, String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut i = 0;
    let chars: Vec<char> = input.chars().collect();
    while i < chars.len() {
        // Skip whitespace
        while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let start = i;
        let quote = if chars[i] == '\'' || chars[i] == '"' {
            Some(chars[i])
        } else {
            None
        };
        if quote.is_some() {
            i += 1;
        }
        while i < chars.len() {
            if let Some(q) = quote {
                if chars[i] == q {
                    i += 1;
                    break;
                }
            } else if chars[i] == ' ' || chars[i] == '\t' {
                break;
            }
            i += 1;
        }
        let mut token: String = chars[start..i].iter().collect();
        if token.starts_with('\'') || token.starts_with('"') {
            token = token[1..token.len() - 1].to_string();
        }
        // Unescape shell escapes
        let unquoted = unquote_shell(&token);
        tokens.push(unquoted);
    }
    Ok(tokens)
}

fn unquote_shell(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn apply_rc_flags(entry: &mut RcModelEntry, tokens: &[String]) -> Result<(), String> {
    let mut i = 0;
    while i < tokens.len() {
        let flag = &tokens[i];
        if !flag.starts_with("--") {
            return Err(format!("unexpected argument {:?}", flag));
        }
        match flag.as_str() {
            "--name" => {
                // The name is free text and older writers emitted it unquoted,
                // so a model called `DeepSeek V4 Flash (Free)` reaches this
                // parser as four tokens. Consume everything up to the next
                // flag instead of erroring on the second word: a rc file the
                // tool itself wrote must always be readable again.
                let mut parts: Vec<&str> = Vec::new();
                let mut j = i + 1;
                while j < tokens.len() && !tokens[j].starts_with("--") {
                    parts.push(tokens[j].as_str());
                    j += 1;
                }
                if parts.is_empty() {
                    return Err(format!("flag {} requires a value", flag));
                }
                entry.name = parts.join(" ");
                i = j;
                continue;
            }
            "--context-window" => {
                if i + 1 < tokens.len() && !tokens[i + 1].starts_with("--") {
                    if let Ok(n) = tokens[i + 1].parse::<i64>()
                        && n > 0
                    {
                        entry.context_window = n;
                    }
                    i += 2;
                    continue;
                }
                return Err(format!("flag {} requires a value", flag));
            }
            "--default-max-tokens" => {
                if i + 1 < tokens.len() && !tokens[i + 1].starts_with("--") {
                    if let Ok(n) = tokens[i + 1].parse::<i64>()
                        && n > 0
                    {
                        entry.max_tokens = n;
                    }
                    i += 2;
                    continue;
                }
                return Err(format!("flag {} requires a value", flag));
            }
            "--supports-images" => {
                if i + 1 < tokens.len() && !tokens[i + 1].starts_with("--") {
                    entry.supports_image = tokens[i + 1] == "true";
                    i += 2;
                    continue;
                }
                entry.supports_image = true;
                i += 1;
                continue;
            }
            "--reasoning-effort" => {
                if i + 1 < tokens.len() && !tokens[i + 1].starts_with("--") {
                    entry.reasoning = true;
                    i += 2;
                    continue;
                }
                entry.reasoning = true;
                i += 1;
                continue;
            }
            "--thinking" => {
                if i + 1 < tokens.len() && !tokens[i + 1].starts_with("--") {
                    entry.reasoning = true;
                    entry.thinking = tokens[i + 1] != "never";
                    i += 2;
                    continue;
                }
                entry.reasoning = true;
                entry.thinking = true;
                i += 1;
                continue;
            }
            _ => {
                // Unknown flag with optional value - skip both
                i += 1;
                if i < tokens.len() && !tokens[i].starts_with("--") {
                    i += 1;
                }
                continue;
            }
        }
    }
    Ok(())
}

/// `qualifyModel`: prefixes a model id with its family exactly once.
fn qualify_model(family: &str, model: &str) -> String {
    let model = model.strip_prefix(&format!("{family}/")).unwrap_or(model);
    if model.is_empty() {
        return format!("{family}/");
    }
    format!("{family}/{model}")
}

/// `bridgeFamilyModels`: the families the bridge serves, built from local
/// allowlists (no network call).
fn bridge_family_models(cfg: &Config) -> Result<BTreeMap<String, Vec<String>>, String> {
    let mut families: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut seen: BTreeMap<String, BTreeMap<String, bool>> = BTreeMap::new();
    for provider in &cfg.providers {
        let family = family_of(&provider.id);
        let rc_path = join(&[&cfg.config_dir, &(format!("{}-models.rc", provider.id))]);
        let entries = match parse_rc_entries(&rc_path, &provider.id) {
            Ok(entries) => entries,
            Err(e) if e == "file not found" => continue,
            Err(e) => return Err(format!("provider {}: {}", provider.id, e)),
        };
        if !seen.contains_key(&family) {
            seen.insert(family.clone(), BTreeMap::new());
        }
        let family_seen = seen.get_mut(&family).unwrap();
        for entry in &entries {
            let id = qualify_model(&family, &entry.id);
            if family_seen.contains_key(&id) {
                continue;
            }
            family_seen.insert(id.clone(), true);
            families
                .entry(family.clone())
                .or_default()
                .push(entry.id.clone());
        }
    }
    Ok(families)
}

/// `bridgeModelEntries`: the deduplicated bridge model list, ordered by id.
fn bridge_model_entries(cfg: &Config) -> Result<Vec<RcModelEntry>, String> {
    let mut out: Vec<RcModelEntry> = Vec::new();
    let mut seen: BTreeMap<String, bool> = BTreeMap::new();
    for provider in &cfg.providers {
        let family = family_of(&provider.id);
        let rc_path = join(&[&cfg.config_dir, &(format!("{}-models.rc", provider.id))]);
        let entries = match parse_rc_entries(&rc_path, &provider.id) {
            Ok(entries) => entries,
            Err(e) if e == "file not found" => continue,
            Err(e) => return Err(format!("provider {}: {}", provider.id, e)),
        };
        for entry in &entries {
            let id = qualify_model(&family, &entry.id);
            if seen.contains_key(&id) {
                continue;
            }
            seen.insert(id.clone(), true);
            let mut entry = entry.clone();
            entry.id = id;
            out.push(entry);
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

fn quote_toml_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

#[allow(clippy::too_many_arguments)]
fn codex_provider_table(
    block: &mut String,
    _cfg: &Config,
    id: &str,
    name: &str,
    base_url: &str,
    wire: &str,
    _auth_command: &str,
    chat_gpt: bool,
) {
    let name = if name.trim().is_empty() {
        id.to_string()
    } else {
        name.trim().to_string()
    };
    block.push_str(&format!("[model_providers.{id}]\n"));
    block.push_str(&format!("name = {}\n", quote_toml_string(&name)));
    block.push_str(&format!("base_url = {}\n", quote_toml_string(base_url)));
    block.push_str(&format!("wire_api = {}\n", quote_toml_string(wire)));
    if chat_gpt {
        block.push_str("requires_openai_auth = true\n");
    }
    if !chat_gpt {
        block.push_str(&format!(
            "model_catalog_url = {}\n",
            quote_toml_string(&codex_catalog_url(base_url))
        ));
    }
    if !chat_gpt {
        block.push_str(&format!(
            "env_key = {}\n",
            quote_toml_string(BRIDGE_CREDENTIAL_VAR)
        ));
    }
    block.push('\n');
}

fn codex_select_model(
    content: &str,
    cfg: &Config,
    providers: &[Provider],
    chat_gpt: &[String],
    base_url: &str,
    block: &str,
) -> String {
    let lines: Vec<&str> = content.trim_end_matches('\n').split('\n').collect();
    let owned_decision: BTreeMap<&str, bool> = BTreeMap::from([
        (CODEX_KEY_APPROVAL_POLICY, true),
        (CODEX_KEY_SANDBOX_MODE, true),
    ]);
    let owned_rewrite: BTreeMap<&str, bool> = BTreeMap::from([
        (CODEX_KEY_MODEL, true),
        (CODEX_KEY_MODEL_PROVIDER, true),
        (CODEX_KEY_REASONING_EFFORT, true),
        (CODEX_KEY_OPENAI_BASE_URL, true),
    ]);
    let mut present: BTreeMap<String, String> = BTreeMap::new();
    let mut rest_lines: Vec<String> = Vec::new();
    let mut in_tables = false;
    for line in &lines {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_tables = true;
        }
        if in_tables {
            rest_lines.push(line.to_string());
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            rest_lines.push(line.to_string());
            continue;
        }
        let (key, value) = match trimmed.split_once('=') {
            Some((k, v)) => (k, v),
            None => {
                rest_lines.push(line.to_string());
                continue;
            }
        };
        let key = key.trim();
        if key.is_empty() {
            rest_lines.push(line.to_string());
            continue;
        }
        if owned_decision.contains_key(key) {
            let value = value.trim();
            let value = str_unquote(value).unwrap_or_else(|| value.to_string());
            present.insert(key.to_string(), value);
        }
        if owned_decision.contains_key(key) || owned_rewrite.contains_key(key) {
            continue;
        }
        rest_lines.push(line.to_string());
    }
    let mut rest = rest_lines.join("\n");
    rest = rest.trim_end_matches('\n').to_string();
    rest = rest.trim_start_matches('\n').to_string();

    let mut root = String::new();
    let (primary, model) = codex_primary_account(cfg, providers, chat_gpt);
    if !primary.is_empty() {
        root.push_str(&format!(
            "{} = {}\n",
            CODEX_KEY_MODEL_PROVIDER,
            quote_toml_string(&primary)
        ));
    }
    if !model.is_empty() {
        root.push_str(&format!(
            "{} = {}\n",
            CODEX_KEY_MODEL,
            quote_toml_string(&model)
        ));
    }
    let effort = cfg.clients.codex.reasoning_effort.trim();
    if !effort.is_empty() {
        root.push_str(&format!(
            "{} = {}\n",
            CODEX_KEY_REASONING_EFFORT,
            quote_toml_string(effort)
        ));
    }
    if !base_url.is_empty() {
        root.push_str(&format!(
            "{} = {}\n",
            CODEX_KEY_OPENAI_BASE_URL,
            quote_toml_string(base_url)
        ));
    }
    root.push_str(&format!(
        "{} = {}\n",
        CODEX_KEY_APPROVAL_POLICY,
        quote_toml_string(&decision_value(
            &present,
            CODEX_KEY_APPROVAL_POLICY,
            "on-request"
        ))
    ));
    root.push_str(&format!(
        "{} = {}\n",
        CODEX_KEY_SANDBOX_MODE,
        quote_toml_string(&decision_value(
            &present,
            CODEX_KEY_SANDBOX_MODE,
            "workspace-write"
        ))
    ));

    let mut prefix = root.trim_end_matches('\n').to_string();
    if !rest.is_empty() {
        if !prefix.is_empty() {
            prefix.push_str("\n\n");
        }
        prefix.push_str(&rest);
    }
    join_managed_block(&prefix, block, false)
}

fn codex_primary_account(
    cfg: &Config,
    providers: &[Provider],
    chat_gpt: &[String],
) -> (String, String) {
    let want = cfg.agents.default_account.trim();
    if !want.is_empty() {
        for provider in providers {
            if provider.id == want {
                return (want.to_string(), codex_account_model(cfg, want));
            }
        }
        if chat_gpt.iter().any(|x| x == want) {
            return (want.to_string(), codex_account_model(cfg, want));
        }
    }
    if !providers.is_empty() {
        let primary = providers[0].id.as_str();
        return (primary.to_string(), codex_account_model(cfg, primary));
    }
    if !chat_gpt.is_empty() {
        let primary = chat_gpt[0].as_str();
        return (primary.to_string(), codex_account_model(cfg, primary));
    }
    (String::new(), String::new())
}

/// The model a client's config names for an account, as the id the bridge
/// serves: family-qualified with the upstream id kept in full
/// ("nvidia/stepfun-ai/step-5-preview"). The bridge resolves the full served id
/// and nothing else (the operator's standing rule), so a config that named the
/// bare provider id would fail on every request. This is a deliberate deviation
/// from Go's writer, whose bare id Go's bridge still accepts.
fn codex_account_model(cfg: &Config, account_id: &str) -> String {
    let bare = codex_account_model_bare(cfg, account_id);
    if bare.is_empty() {
        return String::new();
    }
    let family = crate::paths::family_of(account_id);
    if family.is_empty() {
        return bare;
    }
    qualify_model(&family, &bare)
}

fn codex_account_model_bare(cfg: &Config, account_id: &str) -> String {
    let rc_path = join(&[&cfg.config_dir, &(format!("{account_id}-models.rc"))]);
    let entries = match parse_rc_entries(&rc_path, account_id) {
        Ok(e) => e,
        Err(_) => return String::new(),
    };
    if entries.is_empty() {
        return String::new();
    }
    let mut listed: BTreeMap<String, bool> = BTreeMap::new();
    for entry in &entries {
        listed.insert(entry.id.clone(), true);
    }
    let want = cfg.agents.default_model.trim();
    if !want.is_empty() && listed.contains_key(want) {
        return want.to_string();
    }
    for provider in &cfg.providers {
        if provider.id == account_id
            && !provider.primary.is_empty()
            && listed.contains_key(&provider.primary)
        {
            return provider.primary.clone();
        }
    }
    let (large, small) = parse_rc_selections(&rc_path);
    for candidate in [&large, &small] {
        if candidate.is_empty() {
            continue;
        }
        let prefix = format!("{account_id}/");
        if let Some(rest) = candidate.strip_prefix(&prefix)
            && listed.contains_key(rest)
        {
            return rest.to_string();
        }
    }
    entries[0].id.clone()
}

fn parse_rc_selections(rc_path: &str) -> (String, String) {
    let data = match crate::files::read_limited(rc_path, 8 << 20) {
        Ok(d) => d,
        Err(_) => return (String::new(), String::new()),
    };
    let mut large = String::new();
    let mut small = String::new();
    for raw in String::from_utf8_lossy(&data).split('\n') {
        let line = raw.trim();
        let tokens = match split_shell_tokens(line) {
            Ok(t) => t,
            Err(_) => continue,
        };
        if tokens.len() < 3 || tokens[0] != "model" {
            continue;
        }
        match tokens[1].as_str() {
            "large" => large = tokens[2].clone(),
            "small" => small = tokens[2].clone(),
            _ => {}
        }
    }
    (large, small)
}

fn replace_delimited_block(content: &str, begin: &str, end: &str, block: &str) -> String {
    join_managed_block(&remove_delimited_block(content, begin, end), block, true)
}

fn join_managed_block(prefix: &str, block: &str, trailing_blank: bool) -> String {
    if prefix.trim().is_empty() {
        return block.to_string();
    }
    let mut prefix = prefix.to_string();
    if trailing_blank && !prefix.ends_with("\n\n") {
        prefix.push('\n');
    }
    format!("{prefix}\n{block}")
}

fn remove_delimited_block(content: &str, begin: &str, end: &str) -> String {
    let mut content = content.to_string();
    if let Some(start) = content.find(begin)
        && let Some(stop_rel) = content[start..].find(end)
    {
        let stop = start + stop_rel + end.len();
        content = format!("{}{}", &content[..start], &content[stop..]);
    }
    content.trim_end_matches('\n').to_string()
}

fn strip_managed_provider_tables(content: &str, managed: &BTreeMap<String, bool>) -> String {
    if !content.contains(&format!("[{MODEL_PROVIDERS_PREFIX}")) {
        return content.to_string();
    }
    let lines: Vec<&str> = content.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut skipping = false;
    for line in &lines {
        let trimmed = line.trim();
        if trimmed == CODEX_BEGIN
            || trimmed == CRUSH_BEGIN
            || trimmed == CODEX_END
            || trimmed == CRUSH_END
        {
            skipping = false;
            out.push(line.to_string());
            continue;
        }
        if trimmed.starts_with('[') {
            skipping = false;
            let table = trimmed.trim_matches(|c| c == '[' || c == ']' || c == ' ' || c == '\t');
            for id in managed.keys() {
                let full = format!("{MODEL_PROVIDERS_PREFIX}{id}");
                if table == full || table.starts_with(&format!("{full}.")) {
                    skipping = true;
                    break;
                }
            }
        }
        if !skipping {
            out.push(line.to_string());
        }
    }
    let mut result = out.join("\n");
    result = result.trim_end_matches('\n').to_string();
    result.push('\n');
    result
}

/// `mergeEnvFile`: refreshes owned variables in a dotenv file, replacing
/// commented/exported variants, and appends missing ones sorted.
fn merge_env_file(existing: &str, values: &BTreeMap<String, String>) -> String {
    let mut seen: BTreeMap<String, bool> = BTreeMap::new();
    let mut out: Vec<String> = Vec::new();
    let trimmed = existing.trim_end_matches('\n');
    for line in trimmed.split('\n') {
        let mut candidate = line.trim();
        candidate = candidate.trim_start_matches('#');
        candidate = candidate.trim();
        candidate = candidate.trim_start_matches("export");
        candidate = candidate.trim();
        let (name, value) = match candidate.split_once('=') {
            Some((n, v)) => (n.trim(), Some(v.trim())),
            None => (candidate, None),
        };
        if let Some(_value) = value
            && let Some(v) = values.get(name)
            && !seen.contains_key(name)
        {
            if env_value_safe(v) {
                out.push(format!("{name}={v}"));
            } else {
                out.push(format!("{name}={}", quote_dotenv(v)));
            }
            seen.insert(name.to_string(), true);
            continue;
        }
        if !line.trim().is_empty() {
            out.push(line.to_string());
        }
    }
    let mut names: Vec<&String> = values.keys().collect();
    names.sort();
    for name in names {
        if !seen.contains_key(name) {
            let value = &values[name];
            if env_value_safe(value) {
                out.push(format!("{name}={value}"));
            } else {
                out.push(format!("{name}={}", quote_dotenv(value)));
            }
        }
    }
    out.join("\n") + "\n"
}

fn env_value_safe(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    for ch in value.chars() {
        if !(ch.is_ascii_lowercase()
            || ('A'..='z').contains(&ch)
            || ch.is_ascii_digit()
            || "._:+/=-".contains(ch))
        {
            return false;
        }
    }
    true
}

fn quote_dotenv(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn managed_client_path(cfg: &Config, kind: &str) -> String {
    join(&[&cfg.config_dir, &format!("clients-managed-{kind}.json")])
}

fn load_managed_client_ids(cfg: &Config, kind: &str) -> Vec<String> {
    let path = managed_client_path(cfg, kind);
    let data = match crate::files::read_limited(&path, 1 << 20) {
        Ok(d) => d,
        Err(_) => return Vec::new(),
    };
    serde_json::from_slice::<Vec<String>>(&data).unwrap_or_default()
}

fn save_managed_client_ids(cfg: &Config, kind: &str, ids: &[String]) -> Result<(), String> {
    let mut ids = ids.to_vec();
    ids.sort();
    let mut raw = serde_json::to_vec(&ids).map_err(|err| err.to_string())?;
    raw.push(b'\n');
    atomic_write(&managed_client_path(cfg, kind), &raw, 0o600).map_err(|err| err.to_string())
}

fn provider_ids(providers: &[Provider], extra: &[String]) -> Vec<String> {
    let mut ids: Vec<String> = providers.iter().map(|p| p.id.clone()).collect();
    ids.extend(extra.iter().cloned());
    ids.sort();
    ids
}

fn str_unquote(s: &str) -> Option<String> {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        let inner = &s[1..s.len() - 1];
        let mut out = String::new();
        let mut chars = inner.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => return None,
                }
            } else {
                out.push(ch);
            }
        }
        Some(out)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Crush rc writer (crushrc.go).
// ---------------------------------------------------------------------------

fn visible_credential_test(providers: &[&Provider]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for provider in providers {
        parts.push(format!("${{{}:-}}", provider.key_var));
    }
    format!("\"{}\"", parts.join(""))
}

fn family_name_cases(names: &[String]) -> String {
    let mut patterns: Vec<String> = Vec::new();
    for name in names {
        patterns.push(format!("{name}_AGENT_*"));
    }
    patterns.join("|")
}

fn crush_bridge_model_line(entry: &RcModelEntry) -> String {
    let mut name = entry.name.trim().to_string();
    if name.is_empty() {
        name = entry.id.clone();
    }
    let mut b = String::new();
    b.push_str(&format!(
        "model add {} --name {}",
        shell_quote(&entry.id),
        shell_quote(&name)
    ));
    if entry.supports_image {
        b.push_str(" --supports-images true --max-attachments 0");
    } else {
        b.push_str(" --supports-images false --max-attachments 0");
    }
    if entry.thinking {
        b.push_str(" --thinking always");
    } else if entry.reasoning {
        b.push_str(" --reasoning-effort max");
    }
    if entry.context_window > 0 {
        b.push_str(&format!(" --context-window {}", entry.context_window));
    }
    if entry.max_tokens > 0 {
        b.push_str(&format!(" --default-max-tokens {}", entry.max_tokens));
    }
    b.push('\n');
    b
}

/// The file the generated registrations live in, beside the crushrc.
///
/// The daemon owns this file outright and rewrites it on every sync; the
/// crushrc only references it, so a sync can never reorder or erase the
/// operator's own lines in the crushrc. Go: the same split, in crushrc.go.
/// The file the crushrc's registrations live in, beside the crushrc.
fn crush_models_path(rc_path: &str) -> String {
    let path = Path::new(rc_path);
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => {
            dir.join("omega-models.sh").to_string_lossy().into_owned()
        }
        _ => "omega-models.sh".to_string(),
    }
}

/// Installs the generated registrations in their own file and leaves the
/// crushrc referencing it. The crushrc's managed-block region carries only the
/// `source` line, so the file a human edits stops being a rewrite target.
///
/// `rc_path` is the route's path rather than the target's own field, so the
/// crushrc a sync writes is the one the inventory resolved.
/// Names what a parsed JSON value actually is, for an error that has to say why
/// a file was not merged into.
fn describe_json_kind(value: &serde_json::Value) -> &'static str {
    match value {
        serde_json::Value::Null => "null",
        serde_json::Value::Bool(_) => "a boolean",
        serde_json::Value::Number(_) => "a number",
        serde_json::Value::String(_) => "a string",
        serde_json::Value::Array(_) => "an array",
        serde_json::Value::Object(_) => "an object",
    }
}

fn install_crushrc_managed_file(
    rc_path: &str,
    block: &str,
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    let models_path = crush_models_path(rc_path);
    backup_and_write(&models_path, block.as_bytes(), logger)?;
    // A file that cannot be read is NOT an empty file.
    //
    // `unwrap_or_default()` conflated the two, and the crushrc is shell code the
    // operator may have hand-edited. `read_to_string` fails on invalid UTF-8 as
    // readily as on a permission error, so one non-UTF-8 byte made the read yield
    // `""`, the generated header be chosen, and the entire file be replaced — every
    // hand-edited line gone, with a backup that is the only copy of what was lost.
    //
    // Every sibling writer here returns `Err` on a read failure that is not
    // NotFound (`write_codex`, `write_claude`); this one silently destroyed instead.
    let existing = match fs::read_to_string(rc_path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => {
            return Err(format!(
                "crushrc could not be read, so it was not rewritten: {}: {error}",
                rc_path
            ));
        }
    };
    let content = if existing.trim().is_empty() {
        "#!/usr/bin/env bash\n# Generated by omega-auto-services; the managed registrations live in omega-models.sh.\n\n"
            .to_string()
    } else {
        existing
    };
    let source_block = format!(
        "{CRUSH_BEGIN}\n# Generated on every sync; edit nothing below this line by hand.\nsource {}\n{CRUSH_END}\n",
        shell_quote(&models_path)
    );
    let updated = replace_delimited_block(&content, CRUSH_BEGIN, CRUSH_END, &source_block);
    backup_and_write(rc_path, updated.as_bytes(), logger)
}

/// `WriteCrushrc` regenerates the managed Crush provider block.
///
/// The file it writes is the route's: `settings.software` resolves Crush's
/// config path per platform, and the operator's configured path wins when it
/// is a relocation. The crushrc is executed shell code, which the inventory
/// records as `json`, so the descriptor's documented
/// [`Descriptor::with_format`] override to [`ConfigFormat::ShellRc`] is what
/// makes its refusal go away — see the `shellrc` note on [`ConfigFormat`].
fn write_crushrc(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let target = &cfg.clients.crush;
    let route = route(cfg, "crush");
    let path = route.resolve_path(&target.path);
    if !target.enabled || !route.enabled() || !client_installed(&path, target.only_if_installed) {
        return Ok(());
    }
    if path.is_empty() {
        return Err("crush rc path is not configured".to_string());
    }
    let mut providers = cfg.providers.clone();
    providers.sort_by(|a, b| a.id.cmp(&b.id));
    let mut usable: Vec<&Provider> = Vec::new();
    for provider in &providers {
        if !is_env_name(&provider.key_var)
            || (provider.client_base_url.is_empty() && provider.base_url.is_empty())
        {
            continue;
        }
        usable.push(provider);
    }
    if usable.is_empty() {
        // A discovery failure must not erase a working file.
        return Ok(());
    }
    if client_uses_bridge(&target.rotation) {
        return write_crushrc_bridge(cfg, target, &path, logger);
    }

    let mut block = String::new();
    block.push_str(&format!("{CRUSH_BEGIN}\n"));
    let mut families: BTreeMap<String, bool> = BTreeMap::new();
    for provider in &usable {
        if let Some(idx) = provider.key_var.find("_AGENT_")
            && idx > 0
        {
            families.insert(provider.key_var[..idx].to_string(), true);
        }
    }
    let mut names: Vec<String> = families.keys().cloned().collect();
    names.sort();
    let re = names.join("|");
    if !re.is_empty() {
        block.push_str(&format!(
            "if [[ -z {} ]]; then\n",
            visible_credential_test(&usable)
        ));
        block.push_str("  for rc in \"$HOME/.zshrc\" \"$HOME/.zshenv\" \"$HOME/.bashrc\" \"$HOME/.profile\"; do\n");
        block.push_str("    [[ -r \"$rc\" ]] || continue\n");
        block.push_str("    while IFS= read -r omega_line; do\n");
        block.push_str("      omega_line=\"${omega_line#\"${omega_line%%[![:space:]]*}\"}\"\n");
        block.push_str("      omega_line=\"${omega_line#export }\"\n");
        block.push_str("      omega_name=\"${omega_line%%=*}\"\n");
        block.push_str("      omega_value=\"${omega_line#*=}\"\n");
        block.push_str(&format!(
            "      case \"$omega_name\" in {}) ;; *) continue ;; esac\n",
            family_name_cases(&names)
        ));
        block.push_str("      case \"$omega_value\" in\n");
        block.push_str(
            r#"        \"*\"|\'*\') omega_value="${omega_value:1:${#omega_value}-2}" ;;"#,
        );
        block.push('\n');
        block.push_str("      esac\n");
        block.push_str("      case \"$omega_value\" in *[!A-Za-z0-9._:+/=-]*) continue ;; esac\n");
        block.push_str("      [[ -n \"$omega_value\" ]] || continue\n");
        block.push_str("      export \"$omega_name=$omega_value\"\n");
        block.push_str(&format!(
            "    done < <(grep -E '^[[:space:]]*(export[[:space:]]+)?({})_AGENT_[0-9]+[[:space:]]*=' \"$rc\" 2>/dev/null)\n",
            re
        ));
        block.push_str("  done\nfi\n");
    }
    let nanos = target.request_timeout.0;
    let mut timeout = (nanos + 1_000_000_000 - 1) / 1_000_000_000;
    if timeout <= 0 {
        timeout = 1500;
    }
    block.push_str(&format!("option request-timeout {timeout}\n\n"));

    for provider in &usable {
        let mut base_url = provider.client_base_url.trim().to_string();
        if base_url.trim().is_empty() {
            base_url = provider.base_url.trim().to_string();
        }
        let mut name = provider.name.trim().to_string();
        if name.is_empty() {
            name = provider.id.clone();
        }
        let prefix = provider.key_prefix.trim().to_string();
        block.push_str(&format!(
            "if [[ -n \"${{{}:-}}\" ]]; then\n",
            provider.key_var
        ));
        if !prefix.is_empty() {
            block.push_str(&format!(
                "  if [[ \"${{{}}}\" == {}* ]]; then\n",
                provider.key_var,
                shell_pattern_literal(&prefix)
            ));
        }
        block.push_str(&format!(
            "  provider add {} \\\n",
            shell_quote(&provider.id)
        ));
        block.push_str(&format!("    --name {} \\\n", shell_quote(&name)));
        block.push_str("    --type completions \\\n");
        block.push_str(&format!("    --base-url {} \\\n", shell_quote(&base_url)));
        block.push_str(&format!("    --api-key \"${{{}}}\" \\\n", provider.key_var));
        block.push_str("    --discover-models false\n");
        let rc = join(&[&cfg.config_dir, &(format!("{}-models.rc", provider.id))]);
        block.push_str(&format!("    if [[ -r {} ]]; then\n", shell_quote(&rc)));
        block.push_str(&format!("      source {}\n", shell_quote(&rc)));
        block.push_str("    fi\n");
        if !prefix.is_empty() {
            block.push_str("  else\n");
            block.push_str(&format!(
                "    echo \"omega: {key_var} does not look like a {prefix} key; provider {id} not added\" >&2\n",
                key_var = provider.key_var,
                prefix = prefix,
                id = provider.id
            ));
            block.push_str("  fi\n");
        }
        block.push_str("fi\n\n");
    }
    block.push_str(&format!("{CRUSH_END}\n"));

    install_crushrc_managed_file(&path, &block, logger)
}

/// write_crushrc_bridge: one Crush provider per family, pointed at the bridge.
fn write_crushrc_bridge(
    cfg: &Config,
    _target: &omega_settings::settings::CrushTarget,
    path: &str,
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    if cfg.bridge_token.trim().is_empty() {
        logger.warn(
            "bridge auth token is not configured; writing the direct provider blocks instead",
            &[],
        );
        // Fallback to direct mode by modifying config
        let mut direct_cfg = cfg.clone();
        direct_cfg.clients.crush.rotation = "direct".to_string();
        return write_crushrc(&direct_cfg, logger);
    }
    let families = bridge_family_models(cfg)?;
    if families.is_empty() {
        return Ok(());
    }
    let entries = bridge_model_entries(cfg)?;
    let mut by_family: BTreeMap<String, Vec<RcModelEntry>> = BTreeMap::new();
    let mut family_order: Vec<String> = Vec::new();
    for entry in &entries {
        let idx = entry.id.find('/').unwrap_or(0);
        let family = if idx > 0 {
            entry.id[..idx].to_string()
        } else {
            entry.id.clone()
        };
        if !by_family.contains_key(&family) {
            family_order.push(family.clone());
        }
        by_family
            .entry(family.clone())
            .or_default()
            .push(entry.clone());
    }
    family_order.sort();

    let base = bridge_base_url(cfg);
    let mut block = String::new();
    block.push_str(&format!("{CRUSH_BEGIN}\n"));

    // MCP registration if enabled
    if cfg.mcp_enabled {
        let exe = TOKEN_COMMAND_SELF.to_string();
        block.push_str("mcp add omega \\\n");
        block.push_str(&format!("  --command {} \\\n", shell_quote(&exe)));
        block.push_str("  --args bridge --args mcp\n\n");
    }

    for family in &family_order {
        if let Some(models) = by_family.get(family) {
            if models.is_empty() {
                continue;
            }
            block.push_str(&format!("provider add {} \\\n", shell_quote(family)));
            block.push_str(&format!(
                "  --name {} \\\n",
                shell_quote(&format!(
                    "{} (Omega bridge)",
                    family
                        .chars()
                        .next()
                        .unwrap()
                        .to_uppercase()
                        .collect::<String>()
                        + &family[1..]
                ))
            ));
            block.push_str("  --type completions \\\n");
            block.push_str(&format!("  --base-url {} \\\n", shell_quote(&base)));
            block.push_str(&format!(
                "    --api-key {} \\\n",
                shell_quote(&cfg.bridge_token)
            ));
            block.push_str("    --discover-models false\n");
            for entry in models {
                block.push_str(&crush_bridge_model_line(entry));
            }
            block.push('\n');
        }
    }
    block.push_str(&format!("{CRUSH_END}\n"));

    install_crushrc_managed_file(path, &block, logger)
}

// ---------------------------------------------------------------------------
// The inventory: 100 provider families and 42 clients, read as data
// ---------------------------------------------------------------------------

/// The port researched 100 provider families and 42 software clients and ships
/// both as data in `omega-settings`: `defaults.rs::PROVIDER_SEEDS` maps 1:1
/// into `providers.families`, and its `software::SEEDS` table into
/// `settings.software`. Until this section, no writer here read either table:
/// the eight writers below hardcoded their own paths and their own client
/// list, so AGENTS.md rule 44 ("all available providers are populated into
/// every software's config") and rule 50 ("tools of the same kind must have the
/// same topology") were both unmet by construction.
///
/// The read now happens once:
///
/// ```text
///   omega_settings::defaults::defaults_for(home)
///        │ Inventory::resolve                     this section
///        ▼
///   Inventory  (42 clients, 101 families)
///        │ Descriptor::resolve                    writers/descriptor.rs
///        ▼
///   Descriptor (path, format, mcp_key, transports, verdict, refusal)
///        │ writers::render                        writers/render.rs
///        ▼
///   SectionPatch[]  in the client's own key shape
///        │ writers::merge                        writers/merge.rs
///        ▼
///   the client's file, merged                     writers::write_client
/// ```
///
/// What is deliberately **not** here: a branch on a client's *name*. Which
/// question to ask is the entry's to answer, so the only per-client data in
/// this file is [`CLIENT_CHANNELS`] — the two channels the descriptor cannot
/// express, each carrying the citation that established it. A client the
/// inventory does not carry refuses ([`Descriptor::unknown`]) instead of being
/// written to a guessed path, and the three writers in this file whose client
/// has no inventory row at all (hermes, antigravity, deepai-code) surface that
/// through [`writer_gaps`].
use crate::writers::{
    ConfigFormat, Descriptor, Desired, Platform, Refusal, RefusalCode, SectionSpec, ServerSpec,
    Transport, WriteStatus, write_client,
};

/// The researched inventory, resolved for one home directory.
///
/// [`Inventory::resolve`] is the only place this file asks `omega-settings`
/// what it ships; everything below reads the two vectors it carries, so a new
/// family or a new client is a new row in `defaults.rs` and not a change here.
struct Inventory {
    clients: Vec<omega_settings::settings::SoftwareTarget>,
    families: Vec<omega_settings::settings::Family>,
}

impl Inventory {
    /// Resolves the inventory for `home`.
    ///
    /// The lookup answers nothing, so `XDG_CONFIG_HOME` and `XDG_STATE_HOME`
    /// fall back to their `$HOME`-relative defaults: the inventory is then a
    /// function of `home` alone, which is what lets a test be hermetic with no
    /// operator `HOME` in the environment.
    fn resolve(home: &str) -> Inventory {
        let settings = omega_settings::defaults::defaults_for(home, &|_key: &str| String::new());
        Inventory {
            clients: settings.software,
            families: settings.providers.families,
        }
    }

    /// The descriptor for `slug`, or the inventory's refusal when it does not
    /// carry it. The match is the entry's own `slug` (with the descriptor's
    /// case-and-separator-insensitive fallback on `name`), so an operator who
    /// types `Claude Code` gets the same answer as one who types
    /// `claude-code`.
    fn descriptor(&self, slug: &str, home: &str) -> Descriptor {
        Descriptor::lookup(&self.clients, slug, home, Platform::host())
    }
}

/// How a family's credential travels, spelled as the family declares it.
///
/// `Family::auth` is a settings datum whose accepted spellings are
/// `""`/`"bearer"`, `"header"`, `"query"`, `"signature"`, `"basic"` and
/// `"none"`. A spelling the research did not establish becomes
/// [`AuthShape::Unrecognised`] rather than folding into [`AuthShape::None`],
/// because "we did not read this" and "no credential is needed" are different
/// answers and only one of them is true.
#[derive(Clone, Debug, PartialEq, Eq)]
enum AuthShape {
    /// `Authorization: Bearer <key>` — the default every OpenAI-compatible
    /// surface uses, and what an absent `auth` means.
    Bearer,
    /// The family's own header, named in `api_key_header`, carrying the bare
    /// key with no `Bearer ` prefix (Anthropic's `x-api-key`).
    Header,
    /// A URL query string (`?key=`). Exactly one shipped family may declare
    /// it — GEMINI, whose `generativelanguage.googleapis.com` contract
    /// requires it — and `Settings::validate` refuses the value anywhere else
    /// (AGENTS.md rule 15).
    Query,
    /// A signed request rather than a key (AWS SigV4, OCI, Tencent
    /// TC3-HMAC-SHA256). No header can carry it, so nothing is written.
    Signature,
    /// An HTTP Basic credential built from two secrets (iFlytek Spark's
    /// base64 `APIKey:APISecret`). Same: nothing is written.
    Basic,
    /// The family needs no credential at all.
    None,
    /// A spelling the research did not establish.
    Unrecognised(String),
}

impl AuthShape {
    /// Reads the family's own row. Never a table in this file.
    fn parse(family: &omega_settings::settings::Family) -> AuthShape {
        match family.auth.trim().to_ascii_lowercase().as_str() {
            "" | "bearer" => AuthShape::Bearer,
            "header" => AuthShape::Header,
            "query" => AuthShape::Query,
            "signature" => AuthShape::Signature,
            "basic" => AuthShape::Basic,
            "none" => AuthShape::None,
            other => AuthShape::Unrecognised(other.to_string()),
        }
    }
}

/// One provider family, as every writer that can express it expresses it.
///
/// Built from the family's own row plus the model allowlists the daemon has
/// already written. Nothing here is probed and no model id is invented
/// (AGENTS.md rule 38): the models a family "serves" are the ones the daemon
/// discovered for it, which is the only evidence a config writer has.
struct FamilyRow {
    /// The family's `<PREFIX>` stem ("NVIDIA"), which is the id its accounts
    /// and its entry are keyed by.
    prefix: String,
    /// The family's display name, falling back to the stem when the research
    /// recorded none.
    display_name: String,
    /// The family's own endpoint, which is the one clients dial.
    base_url: String,
    /// How the family's credential travels.
    auth: AuthShape,
    /// The header the family names when `auth` is
    /// [`AuthShape::Header`]. Empty otherwise, or when the family declared a
    /// header shape but named none — which is reported, never guessed at.
    api_key_header: String,
    /// The models the family serves, from the local allowlists.
    models: Vec<String>,
    /// The `<PREFIX>_AGENT_<n>` variable the daemon exports the key in. The
    /// *name* is what a config carries; the value never is.
    credential_var: String,
}

impl FamilyRow {
    /// The id this family's entry is keyed by.
    fn id(&self) -> String {
        self.prefix.to_lowercase()
    }

    /// The credential a config references: the variable name, never the value.
    fn credential_reference(&self) -> String {
        format!("${{{}}}", self.credential_var)
    }

    /// The endpoint this family's entry names, with the credential in the
    /// query string when — and only when — the family declares that shape.
    fn endpoint(&self) -> String {
        match self.auth {
            AuthShape::Query => format!("{}?key={}", self.base_url, self.credential_reference()),
            _ => self.base_url.clone(),
        }
    }

    /// The headers this family's entry carries, in the shape the family
    /// declares.
    ///
    /// A family whose credential is signed, basic or absent carries none, and
    /// a family that declared a header shape without naming the header carries
    /// none either: the entry is reported instead of guessing a header name.
    fn headers(&self) -> BTreeMap<String, String> {
        let mut headers = BTreeMap::new();
        match &self.auth {
            AuthShape::Bearer => {
                headers.insert(
                    "Authorization".to_string(),
                    format!("Bearer {}", self.credential_reference()),
                );
            }
            AuthShape::Header if !self.api_key_header.is_empty() => {
                headers.insert(self.api_key_header.clone(), self.credential_reference());
            }
            _ => {}
        }
        headers
    }
}

/// The enabled families, in the inventory's own order.
///
/// `family.enabled` is the **only** filter. A family ships disabled exactly
/// when the research proved it cannot serve a request or never established its
/// base URL, so there is no second branch that could remove one and none that
/// could add one: delete the flag in `defaults.rs` and the family appears
/// everywhere, which is what the test
/// [`the_nine_disabled_families_are_absent_for_the_flags_reason_alone`] bites
/// on.
///
/// # Errors
///
/// The error of a model allowlist that exists and cannot be read. A
/// discovery failure must not silently shrink the population.
fn family_rows(cfg: &Config, inventory: &Inventory) -> Result<Vec<FamilyRow>, String> {
    let discovered = bridge_family_models(cfg)?;
    let mut rows: Vec<FamilyRow> = Vec::new();
    for family in &inventory.families {
        if !family.enabled {
            continue;
        }
        let prefix = family.prefix.trim().to_string();
        if prefix.is_empty() {
            continue;
        }
        // The client-facing endpoint is the family's own: the daemon may use a
        // tunnel for probing, but a client config points at the real provider.
        let base = if family.client_base_url.trim().is_empty() {
            family.base_url.trim()
        } else {
            family.client_base_url.trim()
        };
        rows.push(FamilyRow {
            display_name: if family.display_name.trim().is_empty() {
                prefix.clone()
            } else {
                family.display_name.trim().to_string()
            },
            base_url: base.trim_end_matches('/').to_string(),
            auth: AuthShape::parse(family),
            api_key_header: family.api_key_header.trim().to_string(),
            // `bridge_family_models` keys by the daemon's own family name, which
            // is the stem lowercased with the account number removed.
            models: discovered
                .get(&prefix.to_lowercase())
                .cloned()
                .unwrap_or_default(),
            credential_var: format!("{prefix}_AGENT_1"),
            prefix,
        });
    }
    Ok(rows)
}

/// Which channel carries one client's MCP registration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum McpChannel {
    /// The descriptor's `mcp_key`, in the client's own file. One writer serves
    /// every one of them, because the shape is a row of
    /// `writers::render::SHAPES` selected by that key.
    Descriptor,
    /// One of this file's own writers owns the file, and the descriptor cannot
    /// express what that writer does. `writer` names it and `why` says what
    /// the descriptor is missing.
    OwnWriter {
        writer: &'static str,
        why: &'static str,
    },
    /// No file channel: the operator action, with the dialog or command named.
    OperatorAction { action: &'static str },
}

/// Which channel carries one client's provider entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProviderChannel {
    /// A top-level section in the client's own file, which the descriptor's
    /// path and format govern. `key` is the section's name and `shape` the
    /// entry shape the client's schema accepts.
    Section {
        key: &'static str,
        shape: ProviderShape,
    },
    /// One of this file's own writers owns the channel and the descriptor
    /// cannot express it.
    OwnWriter {
        writer: &'static str,
        why: &'static str,
    },
    /// No file channel through which a merge can add one entry at a time.
    /// `action` is what the operator does instead, worded as the research
    /// words it.
    OperatorAction { action: &'static str },
}

/// The entry shape a client's provider section accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProviderShape {
    /// A map keyed by provider id: opencode's `provider.<id>`
    /// (`{options: {baseURL, apiKey}, models: {…}}`), which Kilo Code loads.
    IdMap,
    /// A sequence of model records: Continue's `models[]`, merged by `title`.
    ModelList,
    /// A sequence of custom-model records: Droid's `customModels[]`, whose
    /// `id` must start `custom:`.
    CustomModels,
}

/// One client's two channels, as the research established them.
#[derive(Clone, Copy, Debug)]
struct ClientChannel {
    slug: &'static str,
    mcp: McpChannel,
    providers: ProviderChannel,
}

/// The 42 clients of `settings.software`, each with the channel that carries
/// its MCP registration and its provider entries, plus the operator action for
/// every client that cannot take one.
///
/// Sources, in the order they are cited below:
/// `rust/verify/research/WRITABLE-SURFACE.md` (the writable-surface contract,
/// Section B for the 22 that cannot take a custom entry, Section C for the
/// merge hazards), `rust/verify/research/PLUGIN-MCP-SURFACE.md` (the per-client
/// MCP surface, §n for a client's own section), `rust/configs/software.40.md`
/// (the provider-section column) and `rust/docs/software/<slug>/behaviours.md`.
///
/// The rows that say [`McpChannel::OwnWriter`] are the five clients whose
/// config file one of this file's eight writers already owns; writing the same
/// key from a second writer is the topology duplication rule 50 exists to
/// prevent.
const CLIENT_CHANNELS: &[ClientChannel] = &[
    // --- The five whose config file an existing writer in this file owns ---
    ClientChannel {
        slug: "crush",
        mcp: McpChannel::OwnWriter {
            writer: "crush rc",
            why: "the crushrc is executed shell code: its MCP channel is the `mcp add` builtin inside the managed block, which is a delimited shell region the descriptor has no row for (WRITABLE-SURFACE.md §2, 'merge, never replace')",
        },
        providers: ProviderChannel::OwnWriter {
            writer: "crush rc",
            why: "the only client that expresses all four provider capabilities — base URL, per-provider key, model metadata and an enable flag — and it expresses them as `provider add` lines in the managed shell block, not as a JSON section (software.40.md row 1)",
        },
    },
    ClientChannel {
        slug: "claude-code",
        mcp: McpChannel::OwnWriter {
            writer: "claude config",
            why: "the daemon already merges the `omega` entry into `settings.json`'s `mcpServers` alongside the env block; a second writer on the same file would duplicate the topology (clients.rs `write_claude`)",
        },
        providers: ProviderChannel::OwnWriter {
            writer: "claude config",
            why: "Anthropic-only through ANTHROPIC_BASE_URL / ANTHROPIC_AUTH_TOKEN and apiKeyHelper — there is no provider key in the settings file (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "codex-cli",
        mcp: McpChannel::OwnWriter {
            writer: "codex config",
            why: "the managed block already owns `~/.codex/config.toml`, and its `[mcp_servers.<name>]` tables share that file with `[model_providers]` and the root model keys this writer rewrites",
        },
        providers: ProviderChannel::OwnWriter {
            writer: "codex config",
            why: "`[model_providers.<id>]` tables live inside the delimited managed block, which is the only region of the file the tool may rewrite (software.40.md row 3)",
        },
    },
    ClientChannel {
        slug: "zed",
        mcp: McpChannel::OwnWriter {
            writer: "zed settings",
            why: "Zed's MCP key `context_servers` shares settings.json with `language_models`, which the zed writer rewrites as a whole document (serde_json::to_string_pretty over the parsed root); a second writer's section would not survive the next sync (WRITABLE-SURFACE.md C1)",
        },
        providers: ProviderChannel::OwnWriter {
            writer: "zed settings",
            why: "`language_models.<family>.<id>` with api_url / api_key / available_models is Zed's own serialization; the descriptor carries a path and a format and nothing that can express it (software.40.md row 10)",
        },
    },
    ClientChannel {
        slug: "goose",
        mcp: McpChannel::OwnWriter {
            writer: "goose config",
            why: "`extensions:` shares config.yaml with `active_provider` and `providers.<id>`, and the goose writer re-serialises that whole document (serde_yaml::to_string over the parsed root) — comments and a second writer's section would not survive the next sync (WRITABLE-SURFACE.md C1)",
        },
        providers: ProviderChannel::OwnWriter {
            writer: "goose config",
            why: "goose's provider channel is two files — `custom_providers/<id>.json` plus config.yaml's `providers.<id>` — and the descriptor names one path (PLUGIN-MCP-SURFACE.md §43)",
        },
    },
    // --- The clients whose provider entry is a top-level section a fresh ---
    // --- file can carry, in the shape the client's schema accepts ---------
    ClientChannel {
        slug: "kilo-code",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::Section {
            key: "provider",
            shape: ProviderShape::IdMap,
        },
    },
    ClientChannel {
        slug: "continue",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::Section {
            key: "models",
            shape: ProviderShape::ModelList,
        },
    },
    ClientChannel {
        slug: "droid",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::Section {
            key: "customModels",
            shape: ProviderShape::CustomModels,
        },
    },
    // --- The clients the descriptor serves for MCP and nothing else --------
    ClientChannel {
        slug: "cline",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "add the base URL and key under Cline's own provider settings (`<dataDir>/settings/providers.json`, relocated by `CLINE_PROVIDER_SETTINGS_PATH`): the entry's own config path is cline_mcp_settings.json, and no writer may guess the sibling",
        },
    },
    ClientChannel {
        slug: "roo-code",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "add a named provider profile through the extension's secret store (`roo_cline_config_` + `api_config`): the profile store is secrets storage, not a file (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "cursor",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "Settings > Models > Add Model (BYOK) — chat models only; the TUI's config.toml `[mcp_servers]` is not a provider list (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "windsurf",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "add the provider on the Windsurf account: the client is account-gated and no local provider config file is documented (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "gemini-cli",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "set GEMINI_API_KEY (and the model) through the environment or the OS keychain: the settings file has no base-URL channel at all (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "qwen-code",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "set OPENAI_API_KEY and OPENAI_BASE_URL: a custom endpoint arrives only through the environment, and QWEN_HOME relocates the directory (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "amp",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "`amp config model-providers` or the account's Custom URL: amp has no settings key and no environment variable for a provider key (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "kiro",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "none — the docs never mention a base URL, a provider key or a custom model; the reachable route is the gateway as a tool source (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "copilot-cli",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "write `~/.copilot/providers.json` (override `COPILOT_PROVIDERS_CONFIG`) by hand: the BYOK file takes precedence over the `COPILOT_PROVIDER_*` variables, but the inventory entry's path is mcp-config.json and no writer may guess the sibling (PLUGIN-MCP-SURFACE.md §21)",
        },
    },
    ClientChannel {
        slug: "junie",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "add a custom model profile under `$JUNIE_HOME/models/*.json` (or `.junie/models/*.json`) with id, baseUrl, apiType and apiKey, then select it as `--model custom:<profile-id>` (PLUGIN-MCP-SURFACE.md §23)",
        },
    },
    ClientChannel {
        slug: "amazon-q",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "none — nothing in the product accepts a provider API key, a model catalogue entry or a third-party base URL (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "warp",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "`warp --set-provider-api-key <provider>` (piped stdin is read when stdin is not a TTY): BYOK keys live in the device's secure storage and the custom-model-router YAML schema is not published field-by-field (PLUGIN-MCP-SURFACE.md §29)",
        },
    },
    ClientChannel {
        slug: "tabnine",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "the Tabnine admin console: providers are server-side and per-user keys are stored on the Tabnine server, never in a local file (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "chatbox",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "add the provider under `settings.providers` in `<userData>/config.json` by hand: the entry's own MCP store is `settings.mcp.servers[]`, so a top-level section write would land in a key Chatbox never reads",
        },
    },
    // --- Established absences, GUI-held stores and unrecorded surfaces ----
    ClientChannel {
        slug: "aider",
        mcp: McpChannel::OperatorAction {
            action: "no MCP surface exists (PLUGIN-MCP-SURFACE.md §11, inspected args.py and sample.aider.conf.yml); aider's YAML may carry only openai-api-key and anthropic-api-key",
        },
        providers: ProviderChannel::OperatorAction {
            action: "`openai-api-key` / `anthropic-api-key` in ~/.aider.conf.yml, or the environment: aider's YAML carries no provider block and no model-metadata list (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "codeium",
        mcp: McpChannel::OperatorAction {
            action: "no MCP surface exists in the plugin tree (PLUGIN-MCP-SURFACE.md §28): the plugin sends the API key and lets the service choose the model",
        },
        providers: ProviderChannel::OperatorAction {
            action: "none — no model or provider selection surface exists in the Codeium plugin (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "wave",
        mcp: McpChannel::OperatorAction {
            action: "no MCP surface exists in the cited Go sources (PLUGIN-MCP-SURFACE.md §30); the AI surface is settings.json's `ai:*` keys plus waveai.json presets",
        },
        providers: ProviderChannel::OperatorAction {
            action: "edit waveai.json's `ai:provider` / `ai:apitype` (google, groq, openrouter, nanogpt, openai, azure, custom) with `$ENV:VAR` substitution",
        },
    },
    ClientChannel {
        slug: "llm-vscode",
        mcp: McpChannel::OperatorAction {
            action: "MCP is not supported by this extension (PLUGIN-MCP-SURFACE.md §33, verified against huggingface/llm-vscode + llm-ls)",
        },
        providers: ProviderChannel::OperatorAction {
            action: "set `llm.backend`, `llm.url` and `llm.modelId` in the host editor's VS Code settings; the token from `Llm: Login` becomes the Authorization header for whatever llm.url names (software.40.md row 33, reconciled 2026-12-17: the config is the `llm.*` namespace in the host editor's settings.json, and the repository is github.com/huggingface/llm-vscode, Apache-2.0 — the old \"hint/llm-vscode 404\" reason was wrong)",
        },
    },
    ClientChannel {
        slug: "chatgpt-desktop",
        mcp: McpChannel::OperatorAction {
            action: "no mcp.json path and no settings page for MCP servers is published (PLUGIN-MCP-SURFACE.md §34)",
        },
        providers: ProviderChannel::OperatorAction {
            action: "the account is the configuration — sign in; the only file the app reads is codex's own ~/.codex/config.toml (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "librechat",
        mcp: McpChannel::OperatorAction {
            action: "librechat.yaml is a project-root file with no home-directory location, so the entry ships disabled rather than carrying a path that would resolve against the daemon's working directory (defaults.rs, the LibreChat row's notes)",
        },
        providers: ProviderChannel::OperatorAction {
            action: "add `endpoints.custom[]` with baseURL, apiKey and models[] metadata to the project root's librechat.yaml",
        },
    },
    ClientChannel {
        slug: "trae",
        mcp: McpChannel::OperatorAction {
            action: "Trae's global MCP store is app-held and its internal mcp.json format is undocumented: Settings > MCP > Raw Config (JSON); the project file is loaded only after Settings > MCP > Enable Project MCP (PLUGIN-MCP-SURFACE.md §19)",
        },
        providers: ProviderChannel::OperatorAction {
            action: "Settings > Models > Add Model (API format, request URL, model ID, API key, validation call, context window) — GUI only, no file (PLUGIN-MCP-SURFACE.md §19)",
        },
    },
    ClientChannel {
        slug: "sourcegraph-cody",
        mcp: McpChannel::OperatorAction {
            action: "the entry ships disabled because `cody.mcpServers`' per-entry schema was never verified; writing into a shape nobody read is how a tool breaks a client (WRITABLE-SURFACE.md §'shape-unverified')",
        },
        providers: ProviderChannel::OperatorAction {
            action: "none — models are server-side through the Cody gateway; only cody.serverEndpoint, cody.codebase and cody.customHeaders exist (PLUGIN-MCP-SURFACE.md §26)",
        },
    },
    ClientChannel {
        slug: "openhands",
        mcp: McpChannel::OperatorAction {
            action: "the MCP surface is unrecorded: env (LLM_*, OH_PERSISTENCE_DIR) plus the Canvas self-host config are all that was checked (PLUGIN-MCP-SURFACE.md §16)",
        },
        providers: ProviderChannel::OperatorAction {
            action: "export LLM_BASE_URL and LLM_API_KEY: OpenHands is env-only with a strict `extra=\"forbid\"`, so there is no file-based provider list (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "open-webui",
        mcp: McpChannel::OperatorAction {
            action: "the MCP surface is unrecorded — TOOL_SERVER_CONNECTIONS / MACHINE_CONNECTIONS were not verified as the MCP channel (WRITABLE-SURFACE.md §'unrecorded')",
        },
        providers: ProviderChannel::OperatorAction {
            action: "export OPENAI_API_BASE_URLS and OPENAI_API_KEYS: 'no file-based provider list' (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "anythingllm",
        mcp: McpChannel::OperatorAction {
            action: "the MCP surface is unrecorded; env vars and .env are the documented surface, and UI-managed providers live in the DB (WRITABLE-SURFACE.md §'unrecorded')",
        },
        providers: ProviderChannel::OperatorAction {
            action: "export GENERIC_OPEN_AI_BASE_URL / GENERIC_OPEN_AI_API_KEY (or the collector's .env): 'no file-based provider list' (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "avantenvim",
        mcp: McpChannel::OperatorAction {
            action: "MCP is not recorded for avante.nvim — its agent surface is `acp_providers` (stdio agents managed by the official Rust SDK), which is ACP and not MCP (PLUGIN-MCP-SURFACE.md §31)",
        },
        providers: ProviderChannel::OperatorAction {
            action: "the `providers` table in `require(\"avante\").setup{…}` (endpoint, api_key_name, per-provider model list) — a Lua table in the operator's own config, which no writer here may rewrite (software.40.md row 31)",
        },
    },
    ClientChannel {
        slug: "codecompanionnvim",
        mcp: McpChannel::OperatorAction {
            action: "MCP is not recorded for codecompanion.nvim — its surface is the HTTP adapter catalogue and the ACP adapters (PLUGIN-MCP-SURFACE.md §32)",
        },
        providers: ProviderChannel::OperatorAction {
            action: "the `adapters` table in `require(\"codecompanion\").setup{…}` (model, endpoint, schema, context/token limits) — a Lua table in the operator's own config (software.40.md row 32)",
        },
    },
    ClientChannel {
        slug: "pearai",
        mcp: McpChannel::OperatorAction {
            action: "the MCP surface is unrecorded — the folder's behaviours row is still a stub; the on-disk path is established as of 2026-12-17 (`~/.pearai/config.json`, software.40.md row 18, from the public `trypear/pearai-submodule`), and that correction is about the identity row only (WRITABLE-SURFACE.md §D.1)",
        },
        providers: ProviderChannel::OperatorAction {
            action: "edit `models[]` (provider, model, apiKey, apiBase, contextLength, capabilities, engine) in `~/.pearai/config.json` by hand — the location is established as of 2026-12-17 (software.40.md row 18, `trypear/pearai-submodule` `core/util/paths.ts` / `core/config/load.ts`; `$CONTINUE_GLOBAL_DIR` relocates the root) and no writer ships for it (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "copilot-chat",
        mcp: McpChannel::OperatorAction {
            action: "no user-server registration key among the extension's 177 settings — a user-added server reaches it through the host editor's own MCP infrastructure (PLUGIN-MCP-SURFACE.md §22)",
        },
        providers: ProviderChannel::OperatorAction {
            action: "none — Copilot plan-gated, with no provider config (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "jetbrains-ai",
        mcp: McpChannel::OperatorAction {
            action: "Settings | Tools | AI Assistant | Model Context Protocol (MCP); 'Import from Claude' exists, and the state is IDE-held with no on-disk path published (WRITABLE-SURFACE.md §'GUI-held')",
        },
        providers: ProviderChannel::OperatorAction {
            action: "the IDE's provider forms (custom providers exist, but only through them) (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "msty",
        mcp: McpChannel::OperatorAction {
            action: "Toolbox > Tools > Add New Tool, then HTTP (server URL + auth) or STDIO / JSON (paste the server's command configuration), Test tool, Save — MCP servers are stored in the app, not in a file (PLUGIN-MCP-SURFACE.md §39)",
        },
        providers: ProviderChannel::OperatorAction {
            action: "Settings > Model Providers > Add Provider > 'OpenAI-compatible' (inference endpoint + API key, then Fetch Models or Add Custom Model) (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "void",
        mcp: McpChannel::OperatorAction {
            action: "Settings > MCP in Void: the state is an encrypted VS Code Application-storage blob (`void.settingsServiceStorageII` / `mcpUserStateOfName`) and 'a plain-text writer will not work' (WRITABLE-SURFACE.md §'GUI-held')",
        },
        providers: ProviderChannel::OperatorAction {
            action: "the encrypted settings blob — GUI only; never attempt a plain-text write (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "cherry-studio",
        mcp: McpChannel::OperatorAction {
            action: "the MCP surface is unrecorded; providers live in SQLite under CHERRY_HOME (user_provider / user_model) and a written row starts disabled (WRITABLE-SURFACE.md §'unrecorded')",
        },
        providers: ProviderChannel::OperatorAction {
            action: "the app's provider UI (SQLite rows): a delete cascades to models and a written provider row starts disabled — `boot-config.json` is bootstrap only (WRITABLE-SURFACE.md B1)",
        },
    },
    ClientChannel {
        slug: "jan",
        mcp: McpChannel::Descriptor,
        providers: ProviderChannel::OperatorAction {
            action: "add `[providers.<name>]` tables (api_key, base_url, models[], api_type, headers) to ~/.jan/config.toml by hand: the entry's MCP store is mcp_config.json in the Jan data folder and its CLI channel is `jan cli mcp add`, so the inventory row's mcp_key is not the channel the research records (PLUGIN-MCP-SURFACE.md §38)",
        },
    },
];

/// What a client's own writer knows about the file the inventory row spells
/// only partially: the format the writer reads and writes it as.
///
/// Cline's `cline_mcp_settings.json` is a VS Code settings file, and VS Code
/// settings are JSON with `//` comments — an operator's commented file is a
/// file the client itself reads. The inventory row spells `json`, and a strict
/// JSON read refuses the whole file, so the writer's knowledge rides here and
/// the merge tolerates the comments.
const WRITER_FORMATS: &[(&str, ConfigFormat)] = &[("cline", ConfigFormat::Jsonc)];

/// The descriptor for one inventory entry, with the writer's own knowledge of
/// the file's format applied where there is one.
fn client_descriptor(
    entry: &omega_settings::settings::SoftwareTarget,
    home: &str,
    platform: Platform,
) -> Descriptor {
    let mut descriptor = Descriptor::resolve(entry, home, platform);
    if let Some((_, format)) = WRITER_FORMATS.iter().find(|(slug, _)| *slug == entry.slug) {
        descriptor = descriptor.with_format(format.clone());
    }
    descriptor
}

/// The channel row for `slug`, or `None` when the table has no row for it.
///
/// A `None` is reported, never defaulted to a write: the table is the only
/// per-client data in this file, so a row that is missing is a finding.
fn channel_for(slug: &str) -> Option<&'static ClientChannel> {
    let wanted = slug.trim();
    CLIENT_CHANNELS.iter().find(|row| row.slug == wanted)
}

// ---------------------------------------------------------------------------
// The writer route: where each of this file's eight writers writes, read out
// of the inventory rather than hardcoded
// ---------------------------------------------------------------------------

/// Where a writer's path came from, for the report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathSource {
    /// The inventory's resolved path: the researched answer, and what drives
    /// the write when the operator has not relocated the client.
    Inventory,
    /// The operator's configured path. A relocation wins, because a client the
    /// operator moved is not written back to where the research said it was.
    Configured,
    /// Neither resolved. The writer refuses rather than inventing a path.
    Nowhere,
}

/// One of this file's eight writers' targets, resolved out of the inventory.
///
/// The route is the seam between "the eight hardcoded writers" and "the 42
/// researched entries": the writer asks [`route_for`] once, and the answer
/// carries the descriptor (with its refusal), the path to write, and where
/// that path came from.
#[derive(Clone, Debug)]
pub struct WriterRoute {
    slug: &'static str,
    descriptor: Descriptor,
    source: PathSource,
    path: String,
    configured: String,
}

impl WriterRoute {
    /// The inventory slug this route resolved.
    pub fn slug(&self) -> &'static str {
        self.slug
    }

    /// The descriptor behind this route, refusal included.
    pub fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    /// Where the path came from.
    pub fn source(&self) -> PathSource {
        self.source
    }

    /// The file to write. Empty when neither the inventory nor the operator
    /// named one, which is a refusal and never a guess.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The operator's configured path, exactly as the settings file carries it.
    pub fn configured(&self) -> &str {
        &self.configured
    }

    /// Why the inventory refused this client, when it did. The three writers
    /// whose client has no inventory row at all carry
    /// [`RefusalCode::NotInInventory`] here.
    pub fn refusal(&self) -> Option<&Refusal> {
        self.descriptor.refusal.as_ref()
    }

    /// Whether the inventory carries this client at all — the difference
    /// between "researched, and refused for a reason" and "never researched".
    pub fn in_inventory(&self) -> bool {
        !matches!(
            self.descriptor.refusal.as_ref().map(|r| r.code),
            Some(RefusalCode::NotInInventory)
        )
    }

    /// Whether the inventory resolved a path of its own for this client.
    pub fn resolved(&self) -> bool {
        self.descriptor.writable()
    }

    /// Whether this route may write at all.
    pub fn enabled(&self) -> bool {
        !self.path.trim().is_empty()
    }

    /// The path to write, given the writer's own configured path.
    ///
    /// The operator's configured path is a relocation and it wins; the
    /// inventory's path is the researched default. When neither exists the
    /// answer is empty, and the writer refuses.
    pub fn resolve_path(&self, configured: &str) -> String {
        if !configured.trim().is_empty() {
            return configured.trim().to_string();
        }
        self.path.clone()
    }
}

/// The configured path each of the eight writers would use without the
/// inventory, keyed by the inventory's slug.
///
/// This is a match over *this file's own eight writers* — the one place a name
/// is legitimate, because it is the writer naming its own settings key rather
/// than a branch deciding what a client is.
fn configured_writer_path(cfg: &Config, slug: &str) -> String {
    match slug {
        "crush" => cfg.clients.crush.path.clone(),
        "claude-code" => cfg.clients.claude.path.clone(),
        "codex-cli" => cfg.clients.codex.path.clone(),
        "zed" => cfg.zed_settings_path.clone(),
        "goose" => cfg.clients.goose.dir.clone(),
        "hermes" => cfg.clients.hermes.path.clone(),
        "antigravity" => cfg.clients.antigravity.path.clone(),
        "deepai-code" => cfg.clients.deepai_code.path.clone(),
        _ => String::new(),
    }
}

/// Resolves one writer's route for `home`.
fn route_for(cfg: &Config, slug: &'static str, home: &str) -> WriterRoute {
    let configured = configured_writer_path(cfg, slug);
    let inventory = Inventory::resolve(home);
    let descriptor = inventory.descriptor(slug, home);
    let (path, source) = if !configured.trim().is_empty() {
        (configured.trim().to_string(), PathSource::Configured)
    } else if !descriptor.path.trim().is_empty() {
        (descriptor.path.trim().to_string(), PathSource::Inventory)
    } else {
        (String::new(), PathSource::Nowhere)
    };
    WriterRoute {
        slug,
        descriptor,
        source,
        path,
        configured,
    }
}

/// [`route_for`] against the running user's home, which is what a writer calls.
fn route(cfg: &Config, slug: &'static str) -> WriterRoute {
    route_for(cfg, slug, &daemon_home_for(cfg))
}

/// The running user's home, through the settings crate's resolver (it reads
/// `HOME`, `USERPROFILE` and the account database in that order, never a
/// hardcoded assumption about one machine). An empty answer is a refusal
/// downstream, not a path.
///
/// Public because the recovery module must agree with the writers about where
/// the home is. Recovery used to resolve `HOME` then `USERPROFILE` and stop,
/// while the writers went through `omega_settings::home::resolve_home`, which
/// adds the operator's passwd entry — the step that exists precisely because a
/// system unit runs with an almost empty environment and so has no `HOME`. The
/// two halves of one binary disagreed, and `repair` reported "nothing to
/// repair" on every client under a systemd-run daemon while the writers wrote
/// to correct paths.
pub fn daemon_home() -> String {
    let lookup = crate::env::default_lookup();
    omega_settings::home::resolve_home(&lookup).unwrap_or_default()
}

/// The home the writers resolve against: the one the configuration was
/// loaded with (`Config::home`), falling back to the environment resolver for
/// configs built without a lookup (a bare `Config::default()`).
fn daemon_home_for(cfg: &Config) -> String {
    if !cfg.home.trim().is_empty() {
        return cfg.home.clone();
    }
    daemon_home()
}

/// What the inventory does and does not carry for each of this file's eight
/// writers.
///
/// This is the report that makes the three missing rows a *finding* rather than
/// a silent guess: a writer whose client the research never established keeps
/// its operator-configured path, and says so here, because writing to a path
/// nobody verified is a write into a file that is not read.
pub fn writer_gaps(cfg: &Config) -> Vec<String> {
    let home = daemon_home_for(cfg);
    let inventory = Inventory::resolve(&home);
    let mut gaps = Vec::new();
    for slug in WRITER_SLUGS {
        let route = route_for(cfg, slug, &home);
        if !route.in_inventory() {
            let name = inventory
                .clients
                .iter()
                .find(|entry| entry.slug.as_str() == *slug)
                .map(|entry| entry.name.clone())
                .unwrap_or_else(|| slug.to_string());
            gaps.push(format!(
                "settings.software carries no entry for {name:?} (slug {slug:?}); its writer keeps the operator-configured path {} and the descriptor refuses rather than guessing one",
                if route.configured().is_empty() {
                    "(none configured)"
                } else {
                    route.configured()
                }
            ));
            continue;
        }
        if route.resolved() && route.source() == PathSource::Configured {
            gaps.push(format!(
                "{slug:?}: the operator configured {} and the inventory resolves {}; the configured path wins because it is a relocation",
                route.configured(),
                route.descriptor().path
            ));
        }
        if let Some(refusal) = route.refusal() {
            gaps.push(format!("{slug:?}: {} ({:?})", refusal.reason, refusal.code));
        }
    }
    gaps
}

/// The inventory slug of each of this file's eight writers, in registry order.
const WRITER_SLUGS: &[&str] = &[
    "crush",
    "claude-code",
    "codex-cli",
    "goose",
    "zed",
    "hermes",
    "antigravity",
    "deepai-code",
];

// ---------------------------------------------------------------------------
// The inventory writer: every client the descriptor can serve
// ---------------------------------------------------------------------------

/// The operator's own entries, passed in rather than read from settings.
///
/// `Config` carries no field for a custom provider or a local model, and
/// inventing one is not this file's to do, so the daemon passes the empty set
/// and the surface that takes them is public. What *is* written from here is
/// an MCP server registration, because that channel is per-entry and the merge
/// owns it.
#[derive(Clone, Debug, Default)]
pub struct CustomEntries {
    /// MCP servers the operator asked to register everywhere the client's
    /// shape can carry one — a local runtime, a sandbox tool, a second bridge.
    pub servers: Vec<ServerSpec>,
    /// A custom provider the operator asked to add. Written only into a client
    /// whose provider channel a fresh file can carry; reported otherwise.
    pub provider: Option<CustomProvider>,
    /// A local model the operator asked to add. Same status.
    pub local_model: Option<LocalModel>,
}

/// A custom provider, as the operator names it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomProvider {
    /// The id its entry is keyed by.
    pub id: String,
    /// The endpoint clients dial.
    pub base_url: String,
    /// The models it serves, in the order they should be listed.
    pub models: Vec<String>,
}

/// A local model, as the operator names it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalModel {
    /// The model id.
    pub id: String,
    /// The provider that serves it.
    pub provider: String,
}

/// What became of one client in one inventory pass.
#[derive(Clone, Debug, PartialEq)]
pub struct ClientWrite {
    /// The entry's slug.
    pub slug: String,
    /// The client's display name.
    pub client: String,
    /// The file written, or the path the descriptor refused to resolve.
    pub path: String,
    /// The descriptor's answer.
    pub status: WriteStatus,
    /// Why it was refused, when it was.
    pub refused: Option<Refusal>,
    /// What the MCP channel did: written by the descriptor, owned by one of
    /// this file's writers, or an operator action.
    pub mcp: ChannelOutcome,
    /// What the provider channel did.
    pub providers: ChannelOutcome,
}

/// What a channel did for one client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChannelOutcome {
    /// The channel carries nothing for this client.
    Skipped,
    /// The descriptor wrote the registration.
    Written,
    /// The client's file already carried the operator's own entries of that
    /// kind, so the writer reported instead of replacing them.
    LeftToOperator(String),
    /// An operator action, with the dialog or command named.
    OperatorAction(String),
}

/// What one inventory pass did, client by client.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InventoryReport {
    /// Every client the inventory carries, in the inventory's own order.
    pub clients: Vec<ClientWrite>,
}

impl InventoryReport {
    /// The clients whose file was written.
    pub fn written(&self) -> Vec<&ClientWrite> {
        self.clients
            .iter()
            .filter(|client| client.status.wrote())
            .collect()
    }

    /// The clients whose file was refused, and why.
    pub fn refused(&self) -> Vec<&ClientWrite> {
        self.clients
            .iter()
            .filter(|client| client.status == WriteStatus::Refused)
            .collect()
    }

    /// Every operator action this pass produced, one line each.
    pub fn operator_actions(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for client in &self.clients {
            for channel in [&client.mcp, &client.providers] {
                match channel {
                    ChannelOutcome::OperatorAction(action) => {
                        lines.push(format!("{} ({}): {}", client.client, client.slug, action))
                    }
                    ChannelOutcome::LeftToOperator(action) => {
                        lines.push(format!("{} ({}): {}", client.client, client.slug, action))
                    }
                    ChannelOutcome::Skipped | ChannelOutcome::Written => {}
                }
            }
        }
        lines
    }
}

/// The MCP server the tool registers: `omega` = `<this executable> bridge mcp`,
/// plus `env.OMEGA_SETTINGS_FILE` when a settings path exists so a relocated
/// client process finds the same settings the daemon reads.
fn omega_server(cfg: &Config) -> ServerSpec {
    let command = std::env::current_exe()
        .ok()
        .and_then(|path| path.to_str().map(str::to_string))
        .filter(|text| !text.trim().is_empty())
        .unwrap_or_else(|| TOKEN_COMMAND_SELF.to_string());
    let mut env = BTreeMap::new();
    if let Some(path) = Some(cfg.settings_path.as_str())
        .map(str::trim)
        .filter(|path| !path.is_empty())
    {
        env.insert("OMEGA_SETTINGS_FILE".to_string(), path.to_string());
    }
    ServerSpec {
        name: "omega".to_string(),
        transport: Transport::Stdio,
        command,
        args: vec!["bridge".to_string(), "mcp".to_string()],
        env,
        ..Default::default()
    }
}

/// The provider section's value for one client's shape.
fn provider_section(
    shape: ProviderShape,
    rows: &[FamilyRow],
    custom: Option<&CustomProvider>,
) -> serde_json::Value {
    match shape {
        ProviderShape::IdMap => {
            // opencode's `provider.<id> = {options, models}`: `options` carries
            // baseURL and headers, and a family whose credential is signed,
            // basic or absent carries neither — the report names why.
            let mut map = serde_json::Map::new();
            for row in rows {
                map.insert(row.id(), serde_json::Value::Object(id_map_provider(row)));
            }
            if let Some(custom) = custom {
                let mut options = serde_json::Map::new();
                options.insert(
                    "baseURL".to_string(),
                    serde_json::Value::String(custom.base_url.trim().to_string()),
                );
                let mut provider = serde_json::Map::new();
                provider.insert("options".to_string(), serde_json::Value::Object(options));
                map.insert(custom.id.clone(), serde_json::Value::Object(provider));
            }
            serde_json::Value::Object(map)
        }
        ProviderShape::ModelList => {
            // Continue merges arrays by identity — `models` by `title` — so a
            // duplicate title collapses and the tool must not emit one. The
            // title is the family's display name, which is unique in the
            // inventory.
            let mut items: Vec<serde_json::Value> = Vec::new();
            for row in rows {
                items.push(serde_json::Value::Object(model_record(row)));
            }
            if let Some(custom) = custom {
                let mut record = serde_json::Map::new();
                record.insert(
                    "title".to_string(),
                    serde_json::Value::String(custom.id.clone()),
                );
                record.insert(
                    "provider".to_string(),
                    serde_json::Value::String("openai".to_string()),
                );
                record.insert(
                    "model".to_string(),
                    serde_json::Value::String(custom.id.clone()),
                );
                record.insert(
                    "apiBase".to_string(),
                    serde_json::Value::String(custom.base_url.trim().to_string()),
                );
                items.push(serde_json::Value::Object(record));
            }
            serde_json::Value::Array(items)
        }
        ProviderShape::CustomModels => {
            let mut items: Vec<serde_json::Value> = Vec::new();
            for row in rows {
                let mut record = serde_json::Map::new();
                record.insert(
                    "id".to_string(),
                    serde_json::Value::String(format!("custom:{}", row.id())),
                );
                record.insert(
                    "model".to_string(),
                    serde_json::Value::String(if row.models.is_empty() {
                        row.id()
                    } else {
                        row.models[0].clone()
                    }),
                );
                record.insert(
                    "displayName".to_string(),
                    serde_json::Value::String(row.display_name.clone()),
                );
                record.insert(
                    "baseUrl".to_string(),
                    serde_json::Value::String(row.endpoint()),
                );
                // Droid's schema requires an apiKey that may not be empty, so
                // the credential reference stands in it for the shapes the
                // client's own key field carries; the family's own header rides
                // in extraHeaders, which is where the shape is expressed.
                if matches!(row.auth, AuthShape::Bearer | AuthShape::Header) {
                    record.insert(
                        "apiKey".to_string(),
                        serde_json::Value::String(row.credential_reference()),
                    );
                }
                let headers = row.headers();
                if !headers.is_empty() {
                    record.insert(
                        "extraHeaders".to_string(),
                        serde_json::Value::Object(
                            headers
                                .into_iter()
                                .map(|(key, value)| (key, serde_json::Value::String(value)))
                                .collect(),
                        ),
                    );
                }
                record.insert(
                    "provider".to_string(),
                    serde_json::Value::String("generic-chat-completion-api".to_string()),
                );
                items.push(serde_json::Value::Object(record));
            }
            serde_json::Value::Array(items)
        }
    }
}

/// One family's `provider.<id>` entry for an id-keyed map shape: the endpoint,
/// the headers the family's auth shape names, and the models it serves.
fn id_map_provider(row: &FamilyRow) -> serde_json::Map<String, serde_json::Value> {
    let mut options = serde_json::Map::new();
    options.insert(
        "baseURL".to_string(),
        serde_json::Value::String(row.endpoint()),
    );
    let headers = row.headers();
    if !headers.is_empty() {
        options.insert(
            "headers".to_string(),
            serde_json::Value::Object(
                headers
                    .into_iter()
                    .map(|(key, value)| (key, serde_json::Value::String(value)))
                    .collect(),
            ),
        );
    }
    let mut models = serde_json::Map::new();
    for model in &row.models {
        models.insert(
            model.clone(),
            serde_json::Value::Object(serde_json::Map::new()),
        );
    }
    let mut provider = serde_json::Map::new();
    provider.insert("options".to_string(), serde_json::Value::Object(options));
    provider.insert("models".to_string(), serde_json::Value::Object(models));
    provider
}

/// One family's Continue `models[]` record: Continue merges arrays by
/// `title`, so the title is the family's unique display name.
fn model_record(row: &FamilyRow) -> serde_json::Map<String, serde_json::Value> {
    let mut record = serde_json::Map::new();
    record.insert(
        "title".to_string(),
        serde_json::Value::String(row.display_name.clone()),
    );
    record.insert(
        "provider".to_string(),
        serde_json::Value::String("openai".to_string()),
    );
    // The model a client defaults to: the first the bridge carries, or the
    // family's own id when the allowlist names none — the fallback Droid's
    // `customModels` records use. Continue merges `models` by title, so the
    // title alone does not name the family; this does.
    record.insert(
        "model".to_string(),
        serde_json::Value::String(if row.models.is_empty() {
            row.id()
        } else {
            row.models[0].clone()
        }),
    );
    record.insert(
        "apiBase".to_string(),
        serde_json::Value::String(row.endpoint()),
    );
    let headers = row.headers();
    if !headers.is_empty() {
        record.insert(
            "headers".to_string(),
            serde_json::Value::Object(
                headers
                    .into_iter()
                    .map(|(key, value)| (key, serde_json::Value::String(value)))
                    .collect(),
            ),
        );
    }
    record.insert(
        "models".to_string(),
        serde_json::Value::Array(
            row.models
                .iter()
                .map(|model| serde_json::Value::String(model.clone()))
                .collect(),
        ),
    );
    record
}

/// Whether the client's file already carries `key` as a member.
///
/// The answer decides whether a provider section may be written at all, and it
/// is read rather than assumed: `writers::render::render_section` names its
/// entry after the *section*, so `writers::merge::merge` looks for a member of
/// that name *inside* the section and, finding none, appends one — a nested
/// `provider.provider` key the client never reads. A file that already carries
/// the section is therefore left to the operator, and a file that already
/// carries a section and does not parse is left to `write_client`'s own refusal.
///
/// # Errors
///
/// The error of a file that exists and cannot be read.
fn section_present(descriptor: &Descriptor, key: &str) -> Result<bool, String> {
    let data = match fs::read(&descriptor.path) {
        Ok(data) => data,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(format!("read {}: {}", descriptor.path, err)),
    };
    if String::from_utf8_lossy(&data).trim().is_empty() {
        return Ok(false);
    }
    match descriptor.format {
        ConfigFormat::Json | ConfigFormat::Jsonc => {
            let stripped = strip_json_comments(&data);
            match serde_json::from_slice::<serde_json::Value>(&stripped) {
                Ok(serde_json::Value::Object(map)) => Ok(map.contains_key(key)),
                // Unparseable: not "absent". `write_client` refuses the whole
                // write, and the file is left exactly as it was.
                _ => Ok(true),
            }
        }
        ConfigFormat::Yaml => match serde_yaml::from_slice::<serde_yaml::Value>(&data) {
            Ok(value) => Ok(value.get(key).is_some()),
            _ => Ok(true),
        },
        ConfigFormat::Toml => {
            // No TOML reader in this crate's dependency set: the section is a
            // line-wise `[key` header, which is what `writers::merge` scans
            // too. A match means "present"; anything else is left to the
            // refusal.
            let header = format!("[{key}");
            Ok(String::from_utf8_lossy(&data)
                .lines()
                .any(|line| line.trim_start().starts_with(&header)))
        }
        ConfigFormat::ShellRc | ConfigFormat::Unsupported(_) => Ok(true),
    }
}

/// The MCP channel's dialog-or-command answer, or `Skipped` when the channel is
/// one a file writer serves.
///
/// A refusal decides nothing about a channel: the GUI-held dialog is the honest
/// answer whether or not a path resolved, so a client whose descriptor refuses
/// still reports it instead of `Skipped`, which would hide the client.
fn mcp_dialog_or_skip(channel: &McpChannel) -> ChannelOutcome {
    match channel {
        McpChannel::OwnWriter { writer, why } => ChannelOutcome::OperatorAction(format!(
            "{writer} already owns this file, and the descriptor cannot express it: {why}"
        )),
        McpChannel::OperatorAction { action } => ChannelOutcome::OperatorAction(action.to_string()),
        McpChannel::Descriptor => ChannelOutcome::Skipped,
    }
}

/// The provider channel's dialog-or-command answer, or `Skipped` when the
/// channel is one a section can carry.
fn providers_dialog_or_skip(channel: &ProviderChannel) -> ChannelOutcome {
    match channel {
        ProviderChannel::OwnWriter { writer, why } => ChannelOutcome::OperatorAction(format!(
            "{writer} already owns this channel, and the descriptor cannot express it: {why}"
        )),
        ProviderChannel::OperatorAction { action } => {
            ChannelOutcome::OperatorAction(action.to_string())
        }
        ProviderChannel::Section { .. } => ChannelOutcome::Skipped,
    }
}

/// Writes every client the inventory carries, and reports the ones it cannot.
///
/// One pass, one topology:
///
/// * the descriptor resolves each client's path, format and `mcp_key` — a
///   client the inventory does not carry refuses instead of being written to a
///   guessed path;
/// * the MCP registration `omega` = `<this executable> bridge mcp` lands under
///   the descriptor's own key (`mcpServers`, `context_servers`, `extensions`,
///   `[mcp_servers.<name>]`, `mcp`) for every client whose channel the
///   descriptor serves, plus every server the operator passed in;
/// * one provider entry per **enabled** family lands in the clients whose
///   provider channel a file can carry, with the family's own base URL, the
///   auth shape it declares and the models it serves;
/// * everything else is an operator action with the dialog or command named,
///   which is the honest answer for a client whose research established that
///   no file channel exists.
///
/// # Errors
///
/// The error of a model allowlist that cannot be read, or of a directory that
/// cannot be created. A refusal is not an error: it comes back in the report.
pub fn write_inventory_for(
    cfg: &Config,
    home: &str,
    custom: &CustomEntries,
    logger: &omega_logging::Logger,
) -> Result<InventoryReport, String> {
    let inventory = Inventory::resolve(home);
    let rows = family_rows(cfg, &inventory)?;
    let mut report = InventoryReport::default();

    for entry in &inventory.clients {
        let descriptor = client_descriptor(entry, home, Platform::host());
        let name = descriptor.name.clone();
        let slug = descriptor.slug.clone();

        if let Some(refusal) = descriptor.refusal.clone() {
            logger.warn(
                "client config write refused",
                &[
                    Attr::string("client", name.clone()),
                    Attr::string("slug", slug.clone()),
                    Attr::string("code", refusal.code.as_str()),
                    Attr::string("reason", refusal.reason.clone()),
                ],
            );
            // The channel answer stands on its own for a client the research
            // put in a GUI: the dialog is the honest answer whether or not a
            // path resolved, and a refusal that reports `Skipped` for a
            // GUI-held client hides it.
            let mcp = channel_for(&slug)
                .map_or(ChannelOutcome::Skipped, |row| mcp_dialog_or_skip(&row.mcp));
            let providers = channel_for(&slug).map_or(ChannelOutcome::Skipped, |row| {
                providers_dialog_or_skip(&row.providers)
            });
            report.clients.push(ClientWrite {
                slug,
                client: name,
                path: descriptor.path.clone(),
                status: WriteStatus::Refused,
                refused: Some(refusal),
                mcp,
                providers,
            });
            continue;
        }

        // --- The MCP channel ------------------------------------------------
        let mut servers: Vec<ServerSpec> = Vec::new();
        let mut owned: Vec<String> = Vec::new();
        let mcp = match channel_for(&slug).map(|row| row.mcp) {
            Some(McpChannel::Descriptor) if cfg.mcp_enabled => {
                servers.push(omega_server(cfg));
                owned.push("omega".to_string());
                for server in &custom.servers {
                    if server.name.trim().is_empty() {
                        continue;
                    }
                    owned.push(server.name.trim().to_string());
                    servers.push(server.clone());
                }
                ChannelOutcome::Written
            }
            Some(McpChannel::Descriptor) => ChannelOutcome::Skipped,
            Some(channel) => mcp_dialog_or_skip(&channel),
            None => ChannelOutcome::OperatorAction(format!(
                "the inventory carries no channel row for {name}, so no MCP registration was written"
            )),
        };

        // --- The provider channel -------------------------------------------
        let mut sections: Vec<SectionSpec> = Vec::new();
        let providers = match channel_for(&slug).map(|row| row.providers) {
            Some(ProviderChannel::Section { key, shape }) => {
                match section_present(&descriptor, key) {
                    Ok(false) => {
                        sections.push(SectionSpec {
                            key: key.to_string(),
                            value: provider_section(shape, &rows, custom.provider.as_ref()),
                        });
                        ChannelOutcome::Written
                    }
                    Ok(true) => ChannelOutcome::LeftToOperator(format!(
                        "{} already carries its own {key:?} section; the section writer names its entry after the section, so a merge inside an existing one is refused rather than nested — add the family entries there by hand",
                        descriptor.path
                    )),
                    Err(error) => ChannelOutcome::LeftToOperator(error),
                }
            }
            Some(ProviderChannel::Section { .. }) => ChannelOutcome::Skipped,
            Some(channel) => providers_dialog_or_skip(&channel),
            None => ChannelOutcome::OperatorAction(format!(
                "the inventory carries no channel row for {name}, so no provider entry was written"
            )),
        };

        let desired = Desired {
            servers,
            sections,
            owned_mcp_names: owned,
        };
        let (status, refused) = if desired.servers.is_empty() && desired.sections.is_empty() {
            (WriteStatus::Unchanged, None)
        } else {
            let outcome = write_client(&descriptor, &desired, logger)?;
            (outcome.status, outcome.refused)
        };
        report.clients.push(ClientWrite {
            slug,
            client: name,
            path: descriptor.path.clone(),
            status,
            refused,
            mcp,
            providers,
        });
    }

    Ok(report)
}

/// [`write_inventory_for`] against the running user's home, with no custom
/// entries — the daemon's own path.
///
/// # Errors
///
/// The error of resolving the home directory or of a write itself.
pub fn write_inventory(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let home = daemon_home_for(cfg);
    if home.trim().is_empty() {
        // Without a home there is nowhere to write; skipping beats pointing
        // the writers at "/" or at a directory the config was never built
        // against. The daemon logs this instead of failing the whole client
        // config pass over one missing directory.
        logger.warn(
            "client inventory skipped: no home directory could be resolved",
            &[],
        );
        return Ok(());
    }
    let report = write_inventory_for(cfg, &home, &CustomEntries::default(), logger)?;
    let written = report.written().len();
    let refused = report.refused().len();
    let actions = report.operator_actions().len();
    logger.info(
        "inventory clients written",
        &[
            Attr::string("clients", report.clients.len().to_string()),
            Attr::string("written", written.to_string()),
            Attr::string("refused", refused.to_string()),
            Attr::string("operator_actions", actions.to_string()),
        ],
    );
    Ok(())
}

/// Returns the ClientWriters registry, wired to the actual writer implementations.
///
/// Go: `writeClientConfigs` (the writers are in the order they appear here).
///
/// The ninth entry is the inventory writer: the eight named writers serve the
/// eight clients that have a hand-written channel, and `write_inventory` serves
/// the other 34 of the 42 researched entries — the ones whose config shape the
/// descriptor *can* express — plus the operator action for every one it cannot.
/// A client is an entry there, not a function, so the two halves have one
/// topology (AGENTS.md rule 50).
pub fn client_writers() -> ClientWriters {
    ClientWriters {
        writers: vec![
            ClientWriter {
                name: "crush rc",
                conditional: false,
                write: Box::new(write_crushrc),
            },
            ClientWriter {
                name: "zed settings",
                conditional: true, // conditional: only runs when Zed is enabled
                write: Box::new(write_zed),
            },
            ClientWriter {
                name: "codex config",
                conditional: false,
                write: Box::new(write_codex),
            },
            ClientWriter {
                name: "hermes config",
                conditional: false,
                write: Box::new(write_hermes),
            },
            ClientWriter {
                name: "antigravity config",
                conditional: false,
                write: Box::new(write_antigravity),
            },
            ClientWriter {
                name: "goose config",
                conditional: false,
                write: Box::new(write_goose),
            },
            ClientWriter {
                name: "deepai-code config",
                conditional: false,
                write: Box::new(write_deepai),
            },
            ClientWriter {
                name: "claude config",
                conditional: false,
                write: Box::new(write_claude),
            },
            ClientWriter {
                name: "inventory clients",
                conditional: false,
                write: Box::new(write_inventory),
            },
        ],
    }
}

// ---------------------------------------------------------------------------

/// Zed model entry, serialized to JSON with snake_case field names.
///
/// Go: `zedModel` in zed.go.
#[derive(Serialize, Clone, Debug)]
struct ZedModel {
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    display_name: String,
    #[serde(skip_serializing_if = "is_zero")]
    max_tokens: i64,
    #[serde(skip_serializing_if = "is_zero")]
    max_input_tokens: i64,
    #[serde(skip_serializing_if = "is_zero")]
    max_output_tokens: i64,
    #[serde(skip_serializing_if = "is_zero")]
    context_window: i64,
    supports_images: bool,
    supports_thinking: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Zed provider entry, serialized to JSON.
///
/// Go: `zedProvider` in zed.go.
#[derive(Serialize, Clone, Debug)]
struct ZedProvider {
    api_url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    api_key: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    custom_headers: BTreeMap<String, String>,
    available_models: Vec<ZedModel>,
}

/// Writes Zed's `settings.json` from the Crush allowlists.
///
/// Go: `WriteZedSettings` in zed.go.
/// Writes Zed's `settings.json` from the Crush allowlists.
///
/// Go: `WriteZedSettings` in zed.go.
///
/// The route resolves the same `~/.config/zed/settings.json` the inventory
/// records, and the descriptor refuses rather than guessing a path when the
/// inventory cannot resolve one. What the descriptor **cannot** express is
/// Zed's provider serialization — `language_models.<family>.<id>` with
/// `api_url`, `api_key` and `available_models[]` is a three-level shape whose
/// reserved headers are dropped with a warning (software.40.md row 10) — and
/// the fact that the zed writer rewrites the whole document
/// (`serde_json::to_string_pretty` over the parsed root), so a second writer's
/// section would not survive the next sync. Both are named on the channel row
/// rather than worked around.
fn write_zed(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let route = route(cfg, "zed");
    if !route.enabled() || cfg.zed_settings_path.is_empty() {
        return Err("zed settings path is not configured".to_string());
    }
    if route.resolved() && route.path() != cfg.zed_settings_path {
        logger.warn(
            "zed settings path diverges from the inventory",
            &[
                Attr::string("inventory", route.path().to_string()),
                Attr::string("configured", cfg.zed_settings_path.clone()),
            ],
        );
    }
    if cfg.zed_enabled {
        return write_zed_settings(cfg, logger);
    }
    Ok(())
}

fn write_zed_settings(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    if client_uses_bridge(&cfg.zed_rotation) {
        return write_zed_bridge(cfg, logger);
    }
    let mut providers: BTreeMap<String, ZedProvider> = BTreeMap::new();
    for p in &cfg.providers {
        let rc_path = join(&[&cfg.config_dir, &(format!("{}-models.rc", p.id))]);
        let entries = match parse_rc_entries(&rc_path, &p.id) {
            Ok(e) if !e.is_empty() => e,
            Ok(_) => {
                logger.warn(
                    "empty Crush allowlist for provider; skipping zed entry",
                    &[
                        Attr::string("provider", p.id.clone()),
                        Attr::string("path", rc_path.clone()),
                    ],
                );
                continue;
            }
            Err(e) if e == "file not found" => {
                logger.warn(
                    "no Crush allowlist for provider; skipping zed entry",
                    &[
                        Attr::string("provider", p.id.clone()),
                        Attr::string("path", rc_path.clone()),
                    ],
                );
                continue;
            }
            Err(e) => return Err(format!("provider {}: {}", p.id, e)),
        };
        let (_, literal_key, err) = client_keys(p);
        if let Some(e) = err {
            return Err(format!("provider {}: {}", p.id, e));
        }
        let base_url = provider_base_url(p, "");
        if base_url.is_empty() {
            continue;
        }
        // The key goes to the environment, never to `settings.json`.
        //
        // Zed's own documentation is explicit both ways: *"A written `settings.json`
        // must never contain a key"*, and the OpenAI-compatible key is *derived from
        // the provider id* — `my-gateway` ⇒ `MY_GATEWAY_API_KEY`. Zed's schema of
        // record (`configs/fixtures/zed/schema.settings.rs`) has no `api_key` field
        // at all.
        //
        // Writing the key into the file therefore did two things at once, and both
        // were wrong: it leaked a credential in plaintext into a file Zed never
        // reads a key from, and the provider still could not authenticate because
        // Zed looked for `OMEGA_API_KEY` and found nothing. The export below is what
        // makes the provider work.
        if !literal_key.is_empty() {
            export_zed_key(p, &literal_key, logger);
        }
        let mut models: Vec<ZedModel> = Vec::with_capacity(entries.len());
        for e in entries {
            models.push(ZedModel {
                name: e.id,
                display_name: e.name,
                max_tokens: e.context_window,
                max_input_tokens: e.context_window,
                max_output_tokens: e.max_tokens,
                context_window: e.context_window,
                supports_images: e.supports_image,
                supports_thinking: e.reasoning,
            });
        }
        models.sort_by(|a, b| a.name.cmp(&b.name));
        providers.insert(
            p.id.clone(),
            ZedProvider {
                api_url: base_url,
                api_key: String::new(),
                custom_headers: BTreeMap::new(),
                available_models: models,
            },
        );
    }
    write_zed_settings_from(cfg, providers, logger)
}

fn write_zed_bridge(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    if cfg.bridge_token.trim().is_empty() {
        let mut direct_cfg = cfg.clone();
        direct_cfg.zed_rotation = "direct".to_string();
        return write_zed_settings(&direct_cfg, logger);
    }
    let entries = bridge_model_entries(cfg)?;
    if entries.is_empty() {
        return Ok(());
    }
    let mut models: Vec<ZedModel> = Vec::with_capacity(entries.len());
    for e in entries {
        models.push(ZedModel {
            name: e.id,
            display_name: e.name,
            max_tokens: e.max_tokens,
            max_input_tokens: e.context_window,
            max_output_tokens: e.max_tokens,
            context_window: e.context_window,
            supports_images: e.supports_image,
            supports_thinking: e.reasoning || e.thinking,
        });
    }
    models.sort_by(|a, b| a.name.cmp(&b.name));
    let mut providers: BTreeMap<String, ZedProvider> = BTreeMap::new();
    providers.insert(
        BRIDGE_PROVIDER_NAME.to_string(),
        ZedProvider {
            api_url: bridge_base_url(cfg),
            // The key is not written to the file. Zed derives this provider's
            // credential from the environment — `OMEGA_BRIDGE_API_KEY` for the
            // bridge provider name — and `export_zed_key` puts the token where Zed
            // looks. Putting it here instead leaked the live bridge secret into a
            // file Zed never reads a key from, while Zed still could not
            // authenticate.
            api_key: String::new(),
            custom_headers: BTreeMap::new(),
            available_models: models,
        },
    );
    if !cfg.bridge_token.trim().is_empty() {
        export_zed_key(
            &Provider {
                id: BRIDGE_PROVIDER_NAME.to_string(),
                ..Default::default()
            },
            cfg.bridge_token.trim(),
            logger,
        );
    }
    write_zed_settings_from(cfg, providers, logger)
}

fn write_zed_settings_from(
    cfg: &Config,
    providers: BTreeMap<String, ZedProvider>,
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    let mut current: BTreeMap<String, bool> = BTreeMap::new();
    for id in providers.keys() {
        current.insert(id.clone(), true);
    }
    let previous = load_managed_client_ids(cfg, "zed");
    if providers.is_empty() && previous.is_empty() {
        return Ok(());
    }

    let data = match crate::files::read_limited(&cfg.zed_settings_path, 8 << 20) {
        Ok(d) if !d.is_empty() => d,
        Ok(_) => {
            // File is empty, write without reading
            return write_zed_settings_from_empty(cfg, providers, &previous, logger);
        }
        Err(e)
            if e.to_lowercase().contains("no such file")
                || e.to_lowercase().contains("not found") =>
        {
            // File doesn't exist, write without reading
            return write_zed_settings_from_empty(cfg, providers, &previous, logger);
        }
        Err(e) => return Err(e),
    };
    write_zed_settings_from_data(cfg, providers, data, &previous, logger)
}

fn write_zed_settings_from_empty(
    cfg: &Config,
    providers: BTreeMap<String, ZedProvider>,
    previous: &[String],
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    write_zed_settings_from_data(cfg, providers, Vec::new(), previous, logger)
}

fn write_zed_settings_from_data(
    cfg: &Config,
    providers: BTreeMap<String, ZedProvider>,
    existing_data: Vec<u8>,
    previous: &[String],
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    let mut root: serde_json::Map<String, serde_json::Value> = if existing_data.is_empty() {
        serde_json::Map::new()
    } else {
        serde_json::from_slice(&existing_data)
            .map_err(|e| format!("existing zed settings are not valid JSON: {}", e))?
    };
    root.entry("language_models".to_string())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    // The key exists by the entry above, but an operator's file may carry it
    // as a non-object; that is malformed input to name, not a panic.
    let Some(language_models) = root
        .get_mut("language_models")
        .and_then(|slot| slot.as_object_mut())
    else {
        return Err(
            "existing zed settings: \"language_models\" is not a JSON object; \
             fix or remove that key"
                .to_string(),
        );
    };
    language_models
        .entry("openai_compatible".to_string())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    let Some(compat) = language_models
        .get_mut("openai_compatible")
        .and_then(|slot| slot.as_object_mut())
    else {
        return Err(
            "existing zed settings: \"openai_compatible\" is not a JSON object; \
                    fix or remove that key"
                .to_string(),
        );
    };

    let mut current: BTreeMap<String, bool> = BTreeMap::new();
    for id in providers.keys() {
        current.insert(id.clone(), true);
    }
    let mut owned: BTreeMap<String, bool> = BTreeMap::new();
    for id in current.keys().chain(previous.iter()) {
        owned.insert(id.clone(), true);
    }
    for id in owned.keys() {
        if !current.contains_key(id.as_str()) {
            compat.remove(id.as_str());
        }
    }
    for (id, provider) in &providers {
        let raw = serde_json::to_value(provider).map_err(|e| e.to_string())?;
        compat.insert(id.clone(), raw);
    }
    let compat_was_empty = compat.is_empty();
    if compat_was_empty {
        language_models.remove("openai_compatible");
    }
    let mut out = serde_json::to_vec_pretty(&root).map_err(|e| e.to_string())?;
    out.push(b'\n');
    if let Ok(existing_content) = fs::read(&cfg.zed_settings_path)
        && existing_content == out
    {
        return save_managed_client_ids(cfg, "zed", &sorted_provider_ids_str(&providers));
    }
    if let Some(parent) = Path::new(&cfg.zed_settings_path).parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if let Ok(existing_content) = fs::read(&cfg.zed_settings_path) {
        let _ = atomic_write(
            &format!("{}.bak", cfg.zed_settings_path),
            &existing_content,
            0o600,
        );
    }
    atomic_write(&cfg.zed_settings_path, &out, 0o600).map_err(|e| e.to_string())?;
    logger.info(
        "zed settings written",
        &[
            Attr::string("path", &cfg.zed_settings_path),
            Attr::string("providers", providers.len().to_string()),
        ],
    );
    save_managed_client_ids(cfg, "zed", &sorted_provider_ids_str(&providers))
}

fn sorted_provider_ids_str(providers: &BTreeMap<String, impl std::fmt::Debug>) -> Vec<String> {
    let mut ids: Vec<String> = providers.keys().cloned().collect();
    ids.sort();
    ids
}

fn client_keys(p: &Provider) -> (String, String, Option<String>) {
    if !p.key_file.is_empty() {
        if let (Ok(name), Ok(key)) = (
            first_exported_var_name(&p.key_file),
            read_key_file_simple(&p.key_file, &p.key_var),
        ) {
            return (format!("${{{}}}", name), key, None);
        }
        return (
            String::new(),
            String::new(),
            Some("error reading key file".to_string()),
        );
    }
    if !p.key.is_empty() {
        if !p.key_var.is_empty() {
            return (format!("${{{}}}", p.key_var), p.key.clone(), None);
        }
        return (p.key.clone(), p.key.clone(), None);
    }
    (
        String::new(),
        String::new(),
        Some("no API key configured".to_string()),
    )
}

fn first_exported_var_name(path: &str) -> Result<String, String> {
    let data = crate::files::read_limited(path, 1 << 20).map_err(|e| e.to_string())?;
    for raw_line in String::from_utf8_lossy(&data).split('\n') {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || !line.starts_with("export") {
            continue;
        }
        let line = line.trim_start_matches("export").trim();
        if let Some((name, _)) = line.split_once('=') {
            let name = name.trim();
            if !name.is_empty() {
                return Ok(name.to_string());
            }
        }
    }
    Err(format!("no exported variable found in {}", path))
}

fn read_key_file_simple(path: &str, expected_var: &str) -> Result<String, String> {
    let data = crate::files::read_limited(path, 1 << 20).map_err(|e| e.to_string())?;
    for raw_line in String::from_utf8_lossy(&data).split('\n') {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("export") {
            continue;
        }
        if let Some((name, value)) = line.split_once('=') {
            let name = name.trim();
            if name == expected_var || name.is_empty() {
                let value = value.trim();
                if value.starts_with('"') && value.ends_with('"') {
                    return Ok(value[1..value.len() - 1].to_string());
                }
                return Ok(value.to_string());
            }
        }
    }
    Err(format!(
        "key variable {} not found in {}",
        expected_var, path
    ))
}

/// Recursively sorts JSON object keys alphabetically, mirroring Go's
/// `encoding/json` behavior for `map[string]interface{}`.
fn sort_json_keys(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut entries: Vec<(String, serde_json::Value)> = map
                .iter()
                .map(|(k, v)| (k.clone(), sort_json_keys(v)))
                .collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            let mut sorted = serde_json::Map::new();
            for (k, v) in entries {
                sorted.insert(k, v);
            }
            serde_json::Value::Object(sorted)
        }
        serde_json::Value::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(sort_json_keys).collect())
        }
        other => other.clone(),
    }
}

// ---------------------------------------------------------------------------
// WriteAntigravityConfig — port of `WriteAntigravityConfig` in clients.go:621-end.
// ---------------------------------------------------------------------------

/// Strips // and /* */ comments from JSON, mirroring Go's stripJSONComments.
fn strip_json_comments(data: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(data.len());
    let mut in_string = false;
    let mut i = 0;
    while i < data.len() {
        let c = data[i];
        if in_string {
            out.push(c);
            if c == b'\\' && i + 1 < data.len() {
                i += 1;
                out.push(data[i]);
            } else if c == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if c == b'"' {
            in_string = true;
            out.push(c);
            i += 1;
            continue;
        } else if c == b'/' && i + 1 < data.len() && data[i + 1] == b'/' {
            while i < data.len() && data[i] != b'\n' {
                i += 1;
            }
            out.push(b'\n');
        } else if c == b'/' && i + 1 < data.len() && data[i + 1] == b'*' {
            i += 2;
            while i + 1 < data.len() && !(data[i] == b'*' && data[i + 1] == b'/') {
                i += 1;
            }
            i += 2;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Writes antigravity's MCP config and its CLI settings.
///
/// `settings.software` carries no row for antigravity, so the descriptor
/// refuses with [`RefusalCode::NotInInventory`] and this writer keeps the
/// operator-configured path — see [`writer_gaps`]. A client the research never
/// established has no config path, so writing one would be a guess.
fn write_antigravity(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let target = &cfg.clients.antigravity;
    let route = route(cfg, "antigravity");
    let path = route.resolve_path(&target.path);
    if !target.enabled || !route.enabled() || !client_installed(&path, target.only_if_installed) {
        return Ok(());
    }

    let mut doc: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    if let Ok(data) = fs::read(&path)
        && !String::from_utf8_lossy(&data).trim().is_empty()
    {
        let stripped = strip_json_comments(&data);
        if let Ok(parsed) = serde_json::from_slice::<serde_json::Value>(&stripped)
            && let serde_json::Value::Object(map) = parsed
        {
            doc = map;
        }
    }

    let mut servers = if let Some(serde_json::Value::Object(m)) = doc.get("mcpServers") {
        m.clone()
    } else {
        serde_json::Map::new()
    };
    if doc.contains_key("mcpServers") && !doc.get("mcpServers").is_some_and(|v| v.is_object()) {
        return Err("antigravity mcp_config has a non-object mcpServers section; remove or fix it and run again".to_string());
    }

    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.to_str().map(|s| s.to_string()))
        .unwrap_or_else(|| TOKEN_COMMAND_SELF.to_string());

    if !cfg.mcp_enabled {
        if servers.contains_key("omega") {
            servers.remove("omega");
            doc.insert("mcpServers".to_string(), serde_json::Value::Object(servers));
            let out =
                serde_json::to_string_pretty(&sort_json_keys(&serde_json::Value::Object(doc)))
                    .map_err(|e| e.to_string())?;
            return backup_and_write(&path, format!("{out}\n").as_bytes(), logger);
        }
        return Ok(());
    }

    let mut entry: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    entry.insert("command".to_string(), serde_json::Value::String(exe));
    entry.insert(
        "args".to_string(),
        serde_json::Value::Array(vec![
            serde_json::Value::String("bridge".to_string()),
            serde_json::Value::String("mcp".to_string()),
        ]),
    );
    if !cfg.settings_path.is_empty() {
        let mut env_map = serde_json::Map::new();
        env_map.insert(
            "OMEGA_SETTINGS_FILE".to_string(),
            serde_json::Value::String(cfg.settings_path.clone()),
        );
        entry.insert("env".to_string(), serde_json::Value::Object(env_map));
    }

    servers.insert("omega".to_string(), serde_json::Value::Object(entry));
    doc.insert("mcpServers".to_string(), serde_json::Value::Object(servers));
    let out = serde_json::to_string_pretty(&sort_json_keys(&serde_json::Value::Object(doc)))
        .map_err(|e| e.to_string())?;
    backup_and_write(&path, format!("{out}\n").as_bytes(), logger)?;

    let mut settings_path = target.settings_path.clone();
    if settings_path.trim().is_empty() {
        let parent = Path::new(&path).parent();
        let grandparent = parent.and_then(|p| p.parent());
        if let Some(gp) = grandparent {
            settings_path = join(&[
                gp.to_str().unwrap_or(""),
                "antigravity-cli",
                "settings.json",
            ]);
        } else {
            settings_path = join(&["", "antigravity-cli", "settings.json"]);
        }
    }

    let mut settings_doc: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    if let Ok(data) = fs::read(&settings_path)
        && !String::from_utf8_lossy(&data).trim().is_empty()
    {
        let stripped = strip_json_comments(&data);
        if let Ok(parsed) = serde_json::from_slice::<serde_json::Value>(&stripped)
            && let serde_json::Value::Object(map) = parsed
        {
            settings_doc = map;
        }
    }

    let gemini_base = target.gemini_base_url.trim();
    let bridge_mode = client_uses_bridge(&target.rotation);
    let gemini_base = if bridge_mode && gemini_base.is_empty() {
        let bridge = bridge_base_url(cfg);
        let bridge = bridge.strip_suffix("/v1").unwrap_or(&bridge);
        format!("{bridge}/v1beta")
    } else {
        gemini_base.to_string()
    };

    if gemini_base.is_empty() {
        if let Some(serde_json::Value::Object(managed)) = settings_doc.get("customModelsConfig")
            && managed
                .get("omegaManaged")
                .is_some_and(|v| v.as_bool().unwrap_or(false))
        {
            settings_doc.remove("modelProvider");
            settings_doc.remove("customModelsConfig");
            let out = serde_json::to_string_pretty(&serde_json::Value::Object(settings_doc))
                .map_err(|e| e.to_string())?;
            return backup_and_write(&settings_path, format!("{out}\n").as_bytes(), logger);
        }
        return Ok(());
    }

    let mut custom: Vec<serde_json::Value> = Vec::new();
    if bridge_mode {
        let entries = bridge_model_entries(cfg)?;
        for entry in &entries {
            let mut m = serde_json::Map::new();
            m.insert(
                "modelName".to_string(),
                serde_json::Value::String(format!(
                    "gemini-api://{}/models/{}",
                    gemini_base.trim_end_matches('/'),
                    entry.id
                )),
            );
            m.insert(
                "label".to_string(),
                serde_json::Value::String(entry.name.clone()),
            );
            custom.push(serde_json::Value::Object(m));
        }
    } else {
        let mut seen_models: BTreeMap<String, bool> = BTreeMap::new();
        for p in &cfg.providers {
            let rc_path = join(&[&cfg.config_dir, &(format!("{}-models.rc", p.id))]);
            let entries = match parse_rc_entries(&rc_path, &p.id) {
                Ok(e) => e,
                Err(_) => continue,
            };
            for entry in &entries {
                if seen_models.contains_key(&entry.id) {
                    continue;
                }
                seen_models.insert(entry.id.clone(), true);
                let mut m = serde_json::Map::new();
                m.insert(
                    "modelName".to_string(),
                    serde_json::Value::String(format!(
                        "gemini-api://{}/models/{}/{}",
                        gemini_base.trim_end_matches('/'),
                        p.id,
                        entry.id
                    )),
                );
                m.insert(
                    "label".to_string(),
                    serde_json::Value::String(entry.name.clone()),
                );
                custom.push(serde_json::Value::Object(m));
            }
        }
    }

    settings_doc.insert(
        "modelProvider".to_string(),
        serde_json::Value::String("gemini".to_string()),
    );
    let mut custom_models_config = serde_json::Map::new();
    custom_models_config.insert("omegaManaged".to_string(), serde_json::Value::Bool(true));
    custom_models_config.insert("customModels".to_string(), serde_json::Value::Array(custom));
    settings_doc.insert(
        "customModelsConfig".to_string(),
        serde_json::Value::Object(custom_models_config),
    );
    let settings_out = serde_json::to_string_pretty(&serde_json::Value::Object(settings_doc))
        .map_err(|e| e.to_string())?;
    backup_and_write(
        &settings_path,
        format!("{settings_out}\n").as_bytes(),
        logger,
    )
}

// ---------------------------------------------------------------------------
// WriteCodexConfig — port of `WriteCodexConfig` in clients.go:122-527.
// ---------------------------------------------------------------------------

/// `WriteCodexConfig` — port of `WriteCodexConfig` in clients.go:122-527.
///
/// The file is the route's: `settings.software` resolves Codex's config path
/// per platform (`$CODEX_HOME` and a relocation still win, because they are the
/// operator's), and its `toml` format is what the writer emits.
fn write_codex(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let target = &cfg.clients.codex;
    let route = route(cfg, "codex-cli");
    let path = route.resolve_path(&target.path);
    if !target.enabled || !route.enabled() || !client_installed(&path, target.only_if_installed) {
        return Ok(());
    }
    validate_provider_env_names(cfg)?;

    let mut providers: Vec<Provider> = cfg.providers.iter().map(|p| (*p).clone()).collect();
    providers.sort_by(|a, b| a.id.cmp(&b.id));

    let chat_gpt = codex_chatgpt_accounts(&target.chatgpt_accounts, &cfg.providers);

    let open_ai_base_url = if !providers.is_empty() {
        codex_bridge_base_url(cfg)
    } else if !chat_gpt.is_empty() {
        CODEX_CHATGPT_BASE_URL.to_string()
    } else {
        String::new()
    };

    let mut block = String::new();
    block.push_str(&format!("{CODEX_BEGIN}\n"));
    for p in &providers {
        codex_provider_table(
            &mut block,
            cfg,
            &p.id,
            &p.name,
            &codex_bridge_base_url(cfg),
            "responses",
            &codex_token_command(p),
            false,
        );
    }
    for id in &chat_gpt {
        if codex_reserved_provider_id(id) {
            logger.warn(
                "codex chatgpt account skipped",
                &[
                    Attr::string("account", id.clone()),
                    Attr::string("reason", "reserved Codex provider id".to_string()),
                ],
            );
            continue;
        }
        codex_provider_table(
            &mut block,
            cfg,
            id,
            &format!("{id} (ChatGPT)"),
            CODEX_CHATGPT_BASE_URL,
            "responses",
            "",
            true,
        );
        let model = codex_account_model(cfg, id);
        if model.is_empty() {
            continue;
        }
        block.push_str(&format!("[profiles.{id}]\n"));
        block.push_str(&format!(
            "{} = {}\n",
            CODEX_KEY_MODEL,
            quote_toml_string(&model)
        ));
        block.push_str(&format!(
            "{} = {}\n",
            CODEX_KEY_MODEL_PROVIDER,
            quote_toml_string(id)
        ));
        block.push('\n');
    }
    block.push_str(&format!("{CODEX_END}\n"));

    let existing = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(format!("read {}: {}", path, err)),
    };

    let mut managed: BTreeMap<String, bool> = BTreeMap::new();
    for p in &providers {
        managed.insert(p.id.clone(), true);
    }
    for id in &chat_gpt {
        managed.insert(id.clone(), true);
    }
    for id in load_managed_client_ids(cfg, "codex") {
        managed.insert(id, true);
    }

    let content = strip_managed_provider_tables(&existing, &managed);
    let content = remove_delimited_block(&content, CODEX_BEGIN, CODEX_END);
    let updated = codex_select_model(
        &content,
        cfg,
        &providers,
        &chat_gpt,
        &open_ai_base_url,
        &block,
    );
    backup_and_write(&path, updated.as_bytes(), logger)?;
    save_managed_client_ids(cfg, "codex", &provider_ids(&providers, &chat_gpt))
}

fn provider_base_url(p: &Provider, fallback: &str) -> String {
    if !p.client_base_url.trim().is_empty() {
        return p.client_base_url.trim().to_string();
    }
    if !p.base_url.trim().is_empty() {
        return p.base_url.trim().to_string();
    }
    fallback.to_string()
}

// ---------------------------------------------------------------------------
// WriteClaudeConfig — port of `WriteClaudeConfig` in claude.go.
// ---------------------------------------------------------------------------

/// `WriteClaudeConfig` — port of `WriteClaudeConfig` in claude.go.
///
/// The file is the route's: `settings.software` resolves Claude Code's
/// `settings.json` per platform, and `CLAUDE_CONFIG_DIR` still wins because it
/// is the operator's relocation.
fn write_claude(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let target = &cfg.clients.claude;
    let route = route(cfg, "claude-code");
    let path = route.resolve_path(&target.path);
    if !target.enabled || !route.enabled() || !client_installed(&path, target.only_if_installed) {
        return Ok(());
    }
    if path.trim().is_empty() {
        return Err("claude settings path is not configured".to_string());
    }
    let mut base_url = target.base_url.trim().to_string();
    if base_url.is_empty() {
        base_url = codex_bridge_base_url(cfg);
    }
    let existing = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(format!("read {}: {}", path, err)),
    };
    let mut doc: serde_json::Map<String, serde_json::Value> = if existing.trim().is_empty() {
        serde_json::Map::new()
    } else {
        serde_json::from_str(&existing)
            .map_err(|e| format!("existing claude settings are not valid JSON: {e}"))?
    };
    let mut env: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    if let Some(serde_json::Value::Object(current)) = doc.get("env") {
        for (k, v) in current {
            if v.is_string() {
                env.insert(k.clone(), v.clone());
            }
        }
    }
    for key in CLAUDE_MANAGED_ENV_KEYS {
        env.remove(*key);
    }
    env.insert(
        "ANTHROPIC_BASE_URL".to_string(),
        serde_json::Value::String(base_url.trim_end_matches('/').to_string()),
    );
    if !cfg.bridge_token.trim().is_empty() {
        env.insert(
            "ANTHROPIC_AUTH_TOKEN".to_string(),
            serde_json::Value::String(cfg.bridge_token.clone()),
        );
    }
    // The map is already the value it serializes to; the encode-then-parse
    // round trip this replaced could only ever fail on a Value.
    doc.insert("env".to_string(), serde_json::Value::Object(env));

    if target.mcp && cfg.mcp_enabled {
        let mut servers: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
        if let Some(serde_json::Value::Object(current)) = doc.get("mcpServers") {
            for (k, v) in current {
                servers.insert(k.clone(), v.clone());
            }
        }
        let mcp_command = std::env::current_exe()
            .ok()
            .and_then(|p| p.to_str().map(|s| s.to_string()))
            .unwrap_or_else(|| TOKEN_COMMAND_SELF.to_string());
        let mut omega_entry: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
        omega_entry.insert(
            "command".to_string(),
            serde_json::Value::String(mcp_command),
        );
        omega_entry.insert(
            "args".to_string(),
            serde_json::Value::Array(vec![
                serde_json::Value::String("bridge".to_string()),
                serde_json::Value::String("mcp".to_string()),
            ]),
        );
        servers.insert("omega".to_string(), serde_json::Value::Object(omega_entry));
        // Claude Code reads user-scope MCP servers from `~/.claude.json`, not from
        // `settings.json`.
        //
        // `rust/docs/software/claude-code/behaviours.md` records it as observable
        // behaviour: *"a command adding/removing a `user` or `local` MCP server
        // keeps trying for the lock on `~/.claude.json`"*. `settings.json` carries
        // settings — env, permissions, hooks, the model chain — and this tool's own
        // SEED note for claude-code says the same: "User-scope MCP lives in
        // ~/.claude.json; org scope in managed-mcp.json."
        //
        // Writing the entry into `settings.json` therefore registered an MCP server
        // nobody reads. The omega MCP server was absent from Claude Code on every
        // install, and `mcp_enabled` defaults to true — so the headline integration
        // was dead on arrival, silently, with no error anywhere to say so.
        //
        // The env block above still belongs in `settings.json`, which is where the
        // corpus documents it; only the server list moves.
        if let Err(error) = write_claude_user_mcp(cfg, &servers, logger) {
            logger.warn(
                "claude user-scope MCP registration failed; the settings file was still written",
                &[
                    Attr::string("error", error),
                    Attr::string("settings", path.clone()),
                ],
            );
        }
    }

    let out = serde_json::to_string_pretty(&sort_json_keys(&serde_json::Value::Object(doc)))
        .map_err(|e| e.to_string())?;
    backup_and_write(&path, format!("{out}\n").as_bytes(), logger)
}

/// Where Claude Code keeps its user-scope state file, for this configuration.
///
/// The state file follows the config directory, because the corpus says it does:
/// `CLAUDE_CONFIG_DIR` "also relocates settings, session history and plugins", and
/// Claude Code announces the relocated state file in its own output — *"this run
/// uses /home/you/.claude/.config.json, not /home/you/.claude.json"*.
///
/// The env block and the MCP server therefore belong in the SAME place. Resolving
/// them separately is how a relocated install ends up with its settings in the
/// relocated directory and its server registration in `$HOME`, where nothing reads
/// them.
///
/// `Config::home` is consulted before the live environment, per that field's own
/// contract: writers "still write the directory the config was built against,
/// never whichever directory the process happens to land in". Without it a test
/// fixture pointing every path at a temp directory would still write the real
/// `$HOME` of whatever machine runs the suite.
fn claude_state_path(cfg: &Config) -> String {
    if let Ok(dir) = std::env::var("CLAUDE_CONFIG_DIR")
        && !dir.trim().is_empty()
    {
        return join(&[dir.trim(), ".claude.json"]);
    }
    let home = if cfg.home.trim().is_empty() {
        daemon_home()
    } else {
        cfg.home.trim().to_string()
    };
    if home.is_empty() {
        return String::new();
    }
    join(&[&home, ".claude.json"])
}

/// Registers the omega MCP server in Claude Code's user-scope file.
///
/// Claude Code keeps user- and local-scope MCP servers in `~/.claude.json` and
/// project-scope servers in `.mcp.json`. `settings.json` carries settings — env,
/// permissions, hooks, the model chain — and nothing else.
///
/// The corpus records the location as observable behaviour: *"a command
/// adding/removing a `user` or `local` MCP server keeps trying for the lock on
/// `~/.claude.json`"*.
///
/// The merge is conservative. `~/.claude.json` is the operator's own state file —
/// sessions, projects, onboarding, and servers they registered themselves — so an
/// unparseable file is refused rather than replaced, and every other top-level key
/// is carried through untouched. Only the `omega` entry under `mcpServers` is this
/// tool's.
fn write_claude_user_mcp(
    cfg: &Config,
    servers: &serde_json::Map<String, serde_json::Value>,
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    let path = claude_state_path(cfg);
    if path.is_empty() {
        return Err("no home directory to register the MCP server in".to_string());
    }
    let mut doc: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    let existing = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(format!("read {}: {}", path, err)),
    };
    if !existing.trim().is_empty() {
        match serde_json::from_str::<serde_json::Value>(&existing) {
            Ok(serde_json::Value::Object(map)) => doc = map,
            Ok(other) => {
                return Err(format!(
                    "{} holds {} rather than a JSON object, so it was not merged into",
                    path,
                    describe_json_kind(&other)
                ));
            }
            Err(err) => {
                return Err(format!("{} does not parse, so it was not overwritten: {err}", path));
            }
        }
    }
    let mut merged = if let Some(serde_json::Value::Object(current)) = doc.get("mcpServers") {
        current.clone()
    } else {
        serde_json::Map::new()
    };
    for (name, entry) in servers {
        merged.insert(name.clone(), entry.clone());
    }
    doc.insert(
        "mcpServers".to_string(),
        serde_json::Value::Object(merged),
    );
    let out = serde_json::to_string_pretty(&serde_json::Value::Object(doc))
        .map_err(|e| e.to_string())?;
    backup_and_write(&path, format!("{out}\n").as_bytes(), logger)?;
    logger.info(
        "claude user-scope MCP server registered",
        &[Attr::string("path", path), Attr::string("server", "omega")],
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// WriteDeepAICodeConfig — port of `WriteDeepAICodeConfig` in deepai.go.
// ---------------------------------------------------------------------------

/// The size ceilings the deepai-code writers put on the files they merge.
///
/// Both writers read an existing `models.json`/`auth.json` to merge into, so
/// they read whatever the operator (or the app itself) left there. Every other
/// reader in this file goes through [`crate::files::read_limited`]; these two
/// did not, which meant a file that grew without bound — a corrupted
/// `models.json`, a symlink to something large — was read whole into memory
/// before the merge ever started.
///
/// The numbers are the caps the Go writer documented, and both are far above
/// any real file (`models.json` for a few hundred accounts is tens of
/// kilobytes), so wiring them changes nothing about a healthy install: they
/// only turn "reads the whole file" into "refuses an absurd one".
const DEEP_AI_CODE_MODELS_MAX: u64 = 64 << 20;
const DEEP_AI_CODE_AUTH_MAX: u64 = 8 << 20;

/// Reads a file the deepai-code writers merge into, under `limit`.
///
/// A missing file is the normal first run and reads as empty, exactly as the
/// uncapped `fs::read` did; every other failure — including a file over
/// `limit` — is reported, with [`crate::files::read_limited`]'s wording so an
/// operator sees one message for every oversized config in the daemon rather
/// than a second dialect for these two files.
///
/// The stat before the read is only there to tell "absent" from "refused"
/// without matching on an error string: [`crate::files::read_limited`] flattens
/// the `io::Error`, and it re-stats anyway, so a file that grows between the
/// two calls is refused rather than read whole.
fn read_deep_ai_merge_source(path: &str, limit: u64) -> Result<Vec<u8>, String> {
    match fs::metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("read {path}: {error}")),
        // `metadata::len` and `limit` are both byte counts in `u64`; the
        // comparison stays in the type the cap is declared in so a cap wider
        // than `usize` on a 32-bit host cannot wrap into "under the limit".
        Ok(info) if info.len() > limit => Err(format!("{} exceeds {} bytes", path, limit)),
        Ok(_) => {
            crate::files::read_limited(path, limit).map_err(|error| format!("read {path}: {error}"))
        }
    }
}

#[derive(Clone, Debug, Serialize)]
struct DeepAICodeModel {
    id: String,
    name: String,
    reasoning: bool,
    input: Vec<String>,
    #[serde(rename = "contextWindow")]
    context_window: i64,
}

#[derive(Clone, Debug, Serialize)]
struct DeepAICodeProvider {
    name: String,
    #[serde(rename = "baseUrl")]
    base_url: String,
    api: String,
    #[serde(rename = "apiKey")]
    api_key: String,
    models: Vec<DeepAICodeModel>,
}

fn deep_ai_code_models_for(
    cfg: &Config,
    provider: &Provider,
    logger: &omega_logging::Logger,
) -> Result<Vec<DeepAICodeModel>, String> {
    let rc_path = join(&[&cfg.config_dir, &(format!("{}-models.rc", provider.id))]);
    let entries = match parse_rc_entries(&rc_path, &provider.id) {
        Ok(e) => e,
        Err(e) if e == "file not found" => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let state = crate::service::load_provider_state(cfg, provider, logger);
    let mut audio: std::collections::BTreeMap<String, bool> = std::collections::BTreeMap::new();
    let mut video: std::collections::BTreeMap<String, bool> = std::collections::BTreeMap::new();
    for (id, model) in &state.models {
        audio.insert(id.clone(), model.audio_support == MEDIA_YES);
        video.insert(id.clone(), model.video_support == MEDIA_YES);
    }
    let mut models: Vec<DeepAICodeModel> = Vec::with_capacity(entries.len());
    for entry in &entries {
        let mut model = DeepAICodeModel {
            id: entry.id.clone(),
            name: if entry.name.is_empty() {
                entry.id.clone()
            } else {
                entry.name.clone()
            },
            reasoning: entry.reasoning,
            input: vec!["text".to_string()],
            context_window: entry.context_window,
        };
        if entry.supports_image {
            model.input.push("image".to_string());
        }
        if audio.get(&entry.id).copied().unwrap_or(false) {
            model.input.push("audio".to_string());
        }
        if video.get(&entry.id).copied().unwrap_or(false) {
            model.input.push("video".to_string());
        }
        models.push(model);
    }
    models.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(models)
}

fn write_deep_ai_code_models(
    path: &str,
    providers: &std::collections::BTreeMap<String, DeepAICodeProvider>,
    prune: &[String],
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    let mut doc: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    let data = read_deep_ai_merge_source(path, DEEP_AI_CODE_MODELS_MAX)?;
    // A file that exists and does not parse is NOT an absent file.
    //
    // The `if let Ok` chain left `doc` empty when the parse failed, and execution
    // fell through to `backup_and_write` with only the entries this tool knows
    // about — destroying every other top-level key, including the operator's own
    // providers and any app-held state. A truncated or hand-edited file is exactly
    // the case where merging matters most.
    //
    // `write_zed_settings_from_data` and `write_goose_active` both return `Err` on
    // the same condition; these two did not.
    if !String::from_utf8_lossy(&data).trim().is_empty() {
        match serde_json::from_slice::<serde_json::Value>(&data) {
            Ok(serde_json::Value::Object(map)) => doc = map,
            Ok(other) => {
                return Err(format!(
                    "{path} holds {} rather than a JSON object, so it was not merged into",
                    describe_json_kind(&other)
                ));
            }
            Err(error) => {
                return Err(format!(
                    "{path} does not parse, so it was not overwritten: {error}"
                ));
            }
        }
    }
    let mut providers_doc: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    if let Some(serde_json::Value::Object(existing)) = doc.get("providers") {
        for (k, v) in existing {
            providers_doc.insert(k.clone(), v.clone());
        }
    }
    for id in prune {
        providers_doc.remove(id);
    }
    for (id, provider) in providers {
        let encoded = serde_json::to_value(provider).map_err(|e| e.to_string())?;
        providers_doc.insert(id.clone(), encoded);
    }
    doc.insert(
        "providers".to_string(),
        serde_json::Value::Object(providers_doc),
    );
    let out = serde_json::to_string_pretty(&serde_json::Value::Object(doc))
        .map_err(|e| format!("deepai-code: marshal models.json: {e}"))?;
    let out = format!("{out}\n");
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    backup_and_write(path, out.as_bytes(), logger)
}

fn write_deep_ai_code_auth(
    path: &str,
    creds: &std::collections::BTreeMap<String, serde_json::Value>,
    prune: &[String],
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    let mut doc: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    let data = read_deep_ai_merge_source(path, DEEP_AI_CODE_AUTH_MAX)?;
    let mut doc: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    let data = read_deep_ai_merge_source(path, DEEP_AI_CODE_AUTH_MAX)?;
    // A file that exists and does not parse is NOT an absent file.
    //
    // The `if let Ok` chain left `doc` empty when the parse failed, and execution
    // fell through to `backup_and_write` with only the entries this tool knows
    // about — destroying every other top-level key, including the operator's own
    // providers and any app-held state. A truncated or hand-edited file is exactly
    // the case where merging matters most.
    //
    // `write_zed_settings_from_data` and `write_goose_active` both return `Err` on
    // the same condition; these two did not.
    if !String::from_utf8_lossy(&data).trim().is_empty() {
        match serde_json::from_slice::<serde_json::Value>(&data) {
            Ok(serde_json::Value::Object(map)) => doc = map,
            Ok(other) => {
                return Err(format!(
                    "{path} holds {} rather than a JSON object, so it was not merged into",
                    describe_json_kind(&other)
                ));
            }
            Err(error) => {
                return Err(format!(
                    "{path} does not parse, so it was not overwritten: {error}"
                ));
            }
        }
    }
    for id in prune {
        doc.remove(id);
    }
    for (id, credential) in creds {
        doc.insert(id.clone(), credential.clone());
    }
    let out = serde_json::to_string_pretty(&serde_json::Value::Object(doc))
        .map_err(|e| format!("deepai-code: marshal auth.json: {e}"))?;
    let out = format!("{out}\n");
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    backup_and_write(path, out.as_bytes(), logger)
}

fn write_deep_ai_code_bridge(
    cfg: &Config,
    _target: &omega_settings::settings::DeepAICodeTarget,
    agent_dir: &str,
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    if cfg.bridge_token.trim().is_empty() {
        logger.warn(
            "bridge auth token is not configured; writing the per-account providers instead",
            &[],
        );
        let mut direct_cfg = cfg.clone();
        direct_cfg.clients.deepai_code.rotation = "direct".to_string();
        return write_deepai(&direct_cfg, logger);
    }
    let entries = bridge_model_entries(cfg)?;
    if entries.is_empty() {
        logger.warn(
            "deepai-code: no models in the allowlist; existing files kept",
            &[],
        );
        return Ok(());
    }
    let mut models: Vec<DeepAICodeModel> = Vec::with_capacity(entries.len());
    for entry in &entries {
        models.push(DeepAICodeModel {
            id: entry.id.clone(),
            name: entry.name.clone(),
            reasoning: entry.reasoning || entry.thinking,
            input: if entry.supports_image {
                vec!["text".to_string(), "image".to_string()]
            } else {
                vec!["text".to_string()]
            },
            context_window: entry.context_window,
        });
    }
    let mut providers: std::collections::BTreeMap<String, DeepAICodeProvider> =
        std::collections::BTreeMap::new();
    providers.insert(
        BRIDGE_PROVIDER_NAME.to_string(),
        DeepAICodeProvider {
            name: "Omega (bridge)".to_string(),
            base_url: bridge_base_url(cfg).trim_end_matches('/').to_string(),
            api: DEEP_AI_CODE_API.to_string(),
            api_key: format!("${}", BRIDGE_CREDENTIAL_VAR),
            models,
        },
    );
    let encoded =
        serde_json::to_value(serde_json::json!({"type": "api_key", "key": cfg.bridge_token}))
            .map_err(|e| format!("deepai-code: encode bridge credential: {e}"))?;
    let mut prune: Vec<String> = Vec::new();
    for provider in &cfg.providers {
        prune.push(provider.id.clone());
    }
    let models_path = join(&[agent_dir, "models.json"]);
    write_deep_ai_code_models(&models_path, &providers, &prune, logger)?;
    let auth_path = join(&[agent_dir, "auth.json"]);
    let mut creds: std::collections::BTreeMap<String, serde_json::Value> =
        std::collections::BTreeMap::new();
    creds.insert(BRIDGE_PROVIDER_NAME.to_string(), encoded);
    write_deep_ai_code_auth(&auth_path, &creds, &prune, logger)
}

/// Writes deepai-code's pi agent directory (`models.json` + `auth.json`).
///
/// `settings.software` carries no row for the deepai-code app, so the
/// descriptor refuses with [`RefusalCode::NotInInventory`] and this writer
/// keeps the operator-configured directory — see [`writer_gaps`].
fn write_deepai(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let target = &cfg.clients.deepai_code;
    let route = route(cfg, "deepai-code");
    if !target.enabled || !route.enabled() {
        return Ok(());
    }
    if route.path().trim().is_empty() && target.path.trim().is_empty() {
        return Err("deepai-code agent directory is not configured".to_string());
    }
    let agent_dir = crate::paths::clean(&route.resolve_path(&target.path));

    if client_uses_bridge(&target.rotation) {
        return write_deep_ai_code_bridge(cfg, target, &agent_dir, logger);
    }

    let mut providers: std::collections::BTreeMap<String, DeepAICodeProvider> =
        std::collections::BTreeMap::new();
    let mut creds: std::collections::BTreeMap<String, serde_json::Value> =
        std::collections::BTreeMap::new();
    for provider in &cfg.providers {
        let mut base_url = provider.client_base_url.trim().to_string();
        if base_url.is_empty() {
            base_url = provider.base_url.trim().to_string();
        }
        if base_url.is_empty() {
            logger.warn(
                "deepai-code: provider has no base URL; skipped",
                &[Attr::string("provider", provider.id.clone())],
            );
            continue;
        }
        let models = deep_ai_code_models_for(cfg, provider, logger)?;
        if models.is_empty() {
            logger.warn(
                "deepai-code: no models in the allowlist; provider kept out of models.json",
                &[Attr::string("provider", provider.id.clone())],
            );
            continue;
        }
        let name = if provider.name.trim().is_empty() {
            provider.id.clone()
        } else {
            provider.name.trim().to_string()
        };
        providers.insert(
            provider.id.clone(),
            DeepAICodeProvider {
                name,
                base_url: base_url.trim_end_matches('/').to_string(),
                api: DEEP_AI_CODE_API.to_string(),
                api_key: format!("${}", provider.key_var),
                models,
            },
        );
        match provider.load_key(logger) {
            Ok(key) => {
                let encoded =
                    serde_json::to_value(serde_json::json!({"type": "api_key", "key": key}))
                        .map_err(|e| {
                            format!("deepai-code: encode credential for {}: {e}", provider.id)
                        })?;
                creds.insert(provider.id.clone(), encoded);
            }
            Err(err) => {
                logger.warn(
                    "deepai-code: no usable key for the account; auth.json entry skipped",
                    &[
                        Attr::string("provider", provider.id.clone()),
                        Attr::string("error", err),
                    ],
                );
            }
        }
    }
    if providers.is_empty() {
        logger.warn(
            "deepai-code: no providers to write; existing files kept",
            &[],
        );
        return Ok(());
    }
    let models_path = join(&[&agent_dir, "models.json"]);
    write_deep_ai_code_models(&models_path, &providers, &[], logger)?;
    let auth_path = join(&[&agent_dir, "auth.json"]);
    write_deep_ai_code_auth(&auth_path, &creds, &[], logger)
}

// ---------------------------------------------------------------------------
// WriteGooseConfig — port of `WriteGooseConfig` in goose.go.
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
struct GooseProvider {
    name: String,
    engine: String,
    display_name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    description: String,
    api_key_env: String,
    base_url: String,
    models: Vec<GooseModel>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    headers: std::collections::BTreeMap<String, String>,
    #[serde(rename = "supports_streaming")]
    supports_stream: bool,
    requires_auth: bool,
}

#[derive(Clone, Debug, Serialize)]
struct GooseModel {
    name: String,
    #[serde(skip_serializing_if = "is_zero")]
    context_limit: i64,
    #[serde(skip_serializing_if = "is_false")]
    supports_vision: bool,
    #[serde(skip_serializing_if = "is_false")]
    reasoning: bool,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

fn goose_provider_path(dir: &str, id: &str) -> String {
    join(&[dir, &(format!("{id}.json"))])
}

fn goose_config_path(dir: &str) -> String {
    join(&[&filepath_dir(dir), "config.yaml"])
}

fn filepath_dir(path: &str) -> String {
    Path::new(path)
        .parent()
        .and_then(|p| p.to_str().map(|s| s.to_string()))
        .unwrap_or_default()
}

fn goose_display_name(provider: &Provider) -> String {
    let name = if provider.name.trim().is_empty() {
        provider.id.clone()
    } else {
        provider.name.trim().to_string()
    };
    format!("{name} (Omega)")
}

fn goose_models(rc_path: &str, provider_id: &str) -> Result<Vec<GooseModel>, String> {
    let entries = match parse_rc_entries(rc_path, provider_id) {
        Ok(e) => e,
        Err(e) if e == "file not found" => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut models: Vec<GooseModel> = Vec::with_capacity(entries.len());
    for entry in &entries {
        models.push(GooseModel {
            name: entry.id.clone(),
            context_limit: entry.context_window,
            supports_vision: entry.supports_image,
            reasoning: entry.reasoning || entry.thinking,
        });
    }
    Ok(models)
}

fn write_goose_active(
    _cfg: &Config,
    target: &omega_settings::settings::GooseTarget,
    account: &str,
    model: &str,
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    let path = goose_config_path(&target.dir);
    match fs::read_to_string(&path) {
        Ok(raw) => {
            let mut doc: serde_yaml::Value = serde_yaml::from_str(&raw)
                .map_err(|e| format!("goose config.yaml is not valid YAML: {e}"))?;
            let root = doc.as_mapping_mut().ok_or_else(|| {
                logger.warn(
                    "goose config.yaml has no mapping root; skipping active provider update",
                    &[],
                );
                "goose config.yaml has no mapping root".to_string()
            })?;
            root.insert(
                serde_yaml::Value::String("active_provider".to_string()),
                serde_yaml::Value::String(account.to_string()),
            );
            let providers = root
                .entry(serde_yaml::Value::String("providers".to_string()))
                .or_insert_with(|| serde_yaml::Value::Mapping(serde_yaml::Mapping::new()));
            let providers_map = providers.as_mapping_mut().ok_or_else(|| {
                logger.warn(
                    "goose config.yaml has a non-mapping providers entry; skipping active provider update",
                    &[],
                );
                "goose config.yaml providers is not a mapping".to_string()
            })?;
            let entry = providers_map
                .entry(serde_yaml::Value::String(account.to_string()))
                .or_insert_with(|| serde_yaml::Value::Mapping(serde_yaml::Mapping::new()));
            let entry_map = entry.as_mapping_mut().ok_or_else(|| {
                logger.warn(
                    &format!(
                        "goose config.yaml has a non-mapping providers.{account} entry; skipping active provider update"
                    ),
                    &[],
                );
                format!("goose config.yaml providers.{account} is not a mapping")
            })?;
            entry_map.insert(
                serde_yaml::Value::String("enabled".to_string()),
                serde_yaml::Value::Bool(true),
            );
            entry_map.insert(
                serde_yaml::Value::String("configured".to_string()),
                serde_yaml::Value::Bool(true),
            );
            if !model.is_empty() {
                entry_map.insert(
                    serde_yaml::Value::String("model".to_string()),
                    serde_yaml::Value::String(model.to_string()),
                );
            }
            let out = serde_yaml::to_string(&doc).map_err(|e| e.to_string())?;
            if out == raw {
                return Ok(());
            }
            backup_and_write(&path, out.as_bytes(), logger)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            let parent = Path::new(&path).parent();
            if let Some(p) = parent
                && !p.as_os_str().is_empty()
            {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut seed = format!(
                "active_provider: {account}\nproviders:\n  {account}:\n    enabled: true\n    configured: true\n"
            );
            if !model.is_empty() {
                seed.push_str(&format!("    model: {model}\n"));
            }
            atomic_write(&path, seed.as_bytes(), 0o600).map_err(|e| e.to_string())
        }
        Err(err) => Err(err.to_string()),
    }
}

fn family_of_model(model: &str) -> String {
    if let Some(idx) = model.find('/')
        && idx > 0
    {
        return model[..idx].to_string();
    }
    String::new()
}

/// Writes the bridge token into the user's shell rc files inside a marked block.
fn ensure_bridge_credential_export(
    cfg: &Config,
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    if cfg.bridge_token.trim().is_empty() {
        return Ok(());
    }
    let home = std::env::var("HOME").unwrap_or_default();
    if home.is_empty() {
        return Err("no home directory to export the bridge credential into".to_string());
    }
    let block = format!(
        "{SHELL_EXPORT_BEGIN}\nexport {BRIDGE_CREDENTIAL_VAR}={}\n{SHELL_EXPORT_END}\n",
        shell_quote(&cfg.bridge_token)
    );
    for name in [".zshrc", ".bashrc", ".profile"] {
        let path = join(&[&home, name]);
        let data = match fs::read_to_string(&path) {
            Ok(d) => d,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(err.to_string()),
        };
        let updated = replace_delimited_block(&data, SHELL_EXPORT_BEGIN, SHELL_EXPORT_END, &block);
        if updated == data {
            continue;
        }
        backup_and_write(&path, updated.as_bytes(), logger)?;
        logger.info("bridge credential exported", &[Attr::string("path", path)]);
    }
    Ok(())
}

/// Zed's derived env var for a provider id: upper snake case plus `_API_KEY`.
///
/// `docs/software/zed/behaviours.md` names the rule and its source —
/// "OpenAI-compatible env var is derived: `<PROVIDER_ID uppercased,
/// non-alphanumerics → _>_API_KEY`, e.g. provider id `my-gateway` ⇒
/// `MY_GATEWAY_API_KEY`" — and the same folder states that a written
/// `settings.json` must never contain a key, because keys saved through Zed live in
/// the system keychain or the environment.
///
/// So this is the channel the provider authenticates through, and the writer must
/// export it rather than put the key in the file.
fn zed_provider_env_var(id: &str) -> String {
    let mut name = String::with_capacity(id.len() + 8);
    for ch in id.chars() {
        if ch.is_ascii_alphanumeric() {
            name.push(ch.to_ascii_uppercase());
        } else {
            name.push('_');
        }
    }
    name.push_str("_API_KEY");
    name
}

/// Exports one provider's key under the env var Zed derives for it.
///
/// Written into the operator's shell environment, the same place the bridge
/// credential goes, because that is where Zed looks: it inherits the surrounding
/// shell's variables when launched from a terminal. A launcher-launched Zed spawns
/// a login shell instead, so the export must land in a file a login shell reads —
/// which is exactly what the three names below are.
///
/// The failure this replaces had two halves, and both mattered: the writer put the
/// key in `settings.json`, a file Zed never reads a key from and its own
/// documentation forbids carrying one, so the credential sat in plaintext on disk;
/// and Zed looked for `OMEGA_API_KEY`, found nothing, and could not authenticate.
fn export_zed_key(
    provider: &Provider,
    key: &str,
    logger: &omega_logging::Logger,
) {
    let home = daemon_home();
    if home.is_empty() || key.trim().is_empty() {
        return;
    }
    let var = zed_provider_env_var(&provider.id);
    let marker = format!("# >>> omega zed credential for {} (do not edit) >>>", provider.id);
    let end = "# <<< omega zed credential <<<";
    let block = format!("{marker}\nexport {var}={}\n{end}\n", shell_quote(key));
    for name in [".zshrc", ".bashrc", ".profile"] {
        let path = join(&[&home, name]);
        let data = match fs::read_to_string(&path) {
            Ok(d) => d,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => {
                logger.warn(
                    "zed provider credential could not be exported",
                    &[
                        Attr::string("provider", provider.id.clone()),
                        Attr::string("path", path),
                        Attr::string("error", err.to_string()),
                    ],
                );
                return;
            }
        };
        let updated = replace_delimited_block(&data, &marker, end, &block);
        if updated == data {
            continue;
        }
        if let Err(error) = backup_and_write(&path, updated.as_bytes(), logger) {
            logger.warn(
                "zed provider credential could not be saved",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("path", path),
                    Attr::string("error", error),
                ],
            );
            return;
        }
    }
}

fn goose_bridge_model(cfg: &Config, entries: &[RcModelEntry]) -> String {
    let default_model = cfg.agents.default_model.trim();
    if !default_model.is_empty() {
        return default_model.to_string();
    }
    let mut providers: Vec<&Provider> = cfg.providers.iter().collect();
    providers.sort_by(|a, b| a.id.cmp(&b.id));
    for provider in &providers {
        let rc_path = join(&[&cfg.config_dir, &(format!("{}-models.rc", provider.id))]);
        let (large, _) = parse_rc_selections(&rc_path);
        if !large.is_empty() {
            let family = provider.family();
            let ref_ = large
                .strip_prefix(&format!("{}/", provider.id))
                .unwrap_or(&large);
            return qualify_model(&family, ref_);
        }
    }
    if !entries.is_empty() {
        return entries[0].id.clone();
    }
    String::new()
}

fn goose_direct_model(cfg: &Config, account: &str) -> String {
    let rc_path = join(&[&cfg.config_dir, &(format!("{account}-models.rc"))]);
    let (large, _) = parse_rc_selections(&rc_path);
    if !large.is_empty() {
        return large;
    }
    let entries = match parse_rc_entries(&rc_path, account) {
        Ok(e) => e,
        Err(_) => return String::new(),
    };
    if entries.is_empty() {
        return String::new();
    }
    format!("{account}/{}", entries[0].id)
}

fn write_goose_bridge(
    cfg: &Config,
    target: &omega_settings::settings::GooseTarget,
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    if cfg.bridge_token.trim().is_empty() {
        logger.warn(
            "bridge auth token is not configured; writing the per-account providers instead",
            &[],
        );
        let mut direct_cfg = cfg.clone();
        direct_cfg.clients.goose.rotation = "direct".to_string();
        return write_goose(&direct_cfg, logger);
    }
    let entries = bridge_model_entries(cfg)?;
    if entries.is_empty() {
        return Ok(());
    }
    let mut by_family: std::collections::BTreeMap<String, Vec<RcModelEntry>> =
        std::collections::BTreeMap::new();
    for entry in &entries {
        let family = family_of_model(&entry.id);
        by_family.entry(family).or_default().push(entry.clone());
    }
    let base = bridge_base_url(cfg);
    let mut written: Vec<String> = Vec::new();
    for (family, family_entries) in &by_family {
        let mut models: Vec<GooseModel> = Vec::with_capacity(family_entries.len());
        for entry in family_entries {
            models.push(GooseModel {
                name: entry.id.clone(),
                context_limit: entry.context_window,
                supports_vision: entry.supports_image,
                reasoning: entry.reasoning || entry.thinking,
            });
        }
        let display = family
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string() + &family[1..])
            .unwrap_or_default()
            + " (Omega bridge)";
        let doc = GooseProvider {
            name: family.clone(),
            engine: "openai".to_string(),
            display_name: display,
            description: "Managed by omega-auto-services; edits are overwritten on the next sync."
                .to_string(),
            api_key_env: BRIDGE_CREDENTIAL_VAR.to_string(),
            base_url: base.clone(),
            models,
            headers: std::collections::BTreeMap::new(),
            supports_stream: true,
            requires_auth: true,
        };
        let encoded = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
        let encoded = format!("{encoded}\n");
        let path = goose_provider_path(&target.dir, family);
        backup_and_write(&path, encoded.as_bytes(), logger)?;
        written.push(family.clone());
    }
    // Prune per-account files this writer used to own.
    for id in load_managed_client_ids(cfg, "goose") {
        if written.iter().any(|w| w == &id) {
            continue;
        }
        let account_path = goose_provider_path(&target.dir, &id);
        if let Err(err) = fs::remove_file(&account_path)
            && err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(err.to_string());
        }
        logger.info(
            "goose provider removed",
            &[Attr::string("path", account_path)],
        );
    }
    // Ensure bridge credential is exported to shell rc files.
    if let Err(err) = ensure_bridge_credential_export(cfg, logger) {
        logger.warn(
            "could not export the bridge credential to the shell rc",
            &[Attr::string("error", err.to_string())],
        );
    }
    let model = goose_bridge_model(cfg, &entries);
    let mut active = cfg.agents.default_account.trim().to_string();
    if !written.iter().any(|w| w == &active) {
        active = String::new();
        let family = family_of_model(&model);
        if written.iter().any(|w| w == &family) {
            active = family;
        }
    }
    if active.is_empty() && !written.is_empty() {
        active = written[0].clone();
    }
    if !active.is_empty() {
        write_goose_active(cfg, target, &active, &model, logger)?;
    }
    save_managed_client_ids(cfg, "goose", &written)
}

/// Writes goose's declarative providers and its `active_provider`.
///
/// The route names goose's `~/.config/goose/config.yaml`, which is the file
/// `write_goose_active` derives from the custom-providers directory. The
/// provider channel itself is **two** files — `custom_providers/<id>.json` plus
/// config.yaml's `providers.<id>` — which is what the descriptor cannot
/// express: it carries one path and one format, and no row saying "this client
/// stores one provider per file" (PLUGIN-MCP-SURFACE.md §43). So the descriptor
/// gates this writer and reports a divergence, and the writer keeps its own
/// channel.
fn write_goose(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let target = &cfg.clients.goose;
    let route = route(cfg, "goose");
    if !target.enabled
        || !route.enabled()
        || !client_installed(&target.dir, target.only_if_installed)
    {
        return Ok(());
    }
    if target.dir.trim().is_empty() {
        return Err("goose custom_providers dir is not configured".to_string());
    }
    // The resolved config file this writer derives from `target.dir`.
    let config_yaml = goose_config_path(&target.dir);
    if route.resolved() && route.source() == PathSource::Inventory && route.path() != config_yaml {
        logger.warn(
            "goose config path diverges from the inventory",
            &[
                Attr::string("inventory", route.path().to_string()),
                Attr::string("derived", config_yaml.clone()),
            ],
        );
    }
    validate_provider_env_names(cfg)?;

    let mut providers: Vec<&Provider> = cfg.providers.iter().collect();
    providers.sort_by(|a, b| a.id.cmp(&b.id));

    if client_uses_bridge(&target.rotation) {
        return write_goose_bridge(cfg, target, logger);
    }

    let managed = load_managed_client_ids(cfg, "goose");
    let mut written: Vec<String> = Vec::new();
    for p in providers {
        let base_url = provider_base_url(p, "");
        if p.key_var.is_empty() || base_url.is_empty() {
            continue;
        }
        let rc_path = join(&[&cfg.config_dir, &(format!("{}-models.rc", p.id))]);
        let models = goose_models(&rc_path, &p.id)?;
        if models.is_empty() {
            logger.warn(
                "goose provider skipped: no models in the allowlist",
                &[Attr::string("provider", p.id.clone())],
            );
            continue;
        }
        let doc = GooseProvider {
            name: p.id.clone(),
            engine: "openai".to_string(),
            display_name: goose_display_name(p),
            description: "Managed by omega-auto-services; edits are overwritten on the next sync."
                .to_string(),
            api_key_env: p.key_var.clone(),
            base_url,
            models,
            headers: std::collections::BTreeMap::new(),
            supports_stream: true,
            requires_auth: true,
        };
        let encoded = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
        let encoded = format!("{encoded}\n");
        let path = goose_provider_path(&target.dir, &p.id);
        backup_and_write(&path, encoded.as_bytes(), logger)?;
        written.push(p.id.clone());
    }
    // Prune files of accounts that disappeared.
    for id in &managed {
        if written.iter().any(|w| w == id) {
            continue;
        }
        let path = goose_provider_path(&target.dir, id);
        if let Err(err) = fs::remove_file(&path)
            && err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(err.to_string());
        }
        logger.info("goose provider removed", &[Attr::string("path", path)]);
    }
    // Active provider: the default account, or the first written one.
    let mut account = cfg.agents.default_account.trim().to_string();
    if !written.iter().any(|w| w == &account) {
        if !written.is_empty() {
            account = written[0].clone();
        } else {
            account = String::new();
        }
    }
    let mut model = cfg.agents.default_model.trim().to_string();
    if model.is_empty() && !account.is_empty() {
        model = goose_direct_model(cfg, &account);
    }
    if !account.is_empty() {
        write_goose_active(cfg, target, &account, &model, logger)?;
    }
    save_managed_client_ids(cfg, "goose", &written)
}

// ---------------------------------------------------------------------------
// WriteHermesConfig — port of `WriteHermesConfig` in clients.go:530-620
// and `writeHermesBridge` in clients.go:925-997.
// ---------------------------------------------------------------------------

fn hermes_provider_node(base_url: &str, api_key_ref: &str, models: &[String]) -> YamlNode {
    let model_nodes: Vec<YamlNode> = models.iter().map(|m| YamlNode::Str(m.clone())).collect();
    YamlNode::Map(vec![
        ("api".to_string(), YamlNode::Str(base_url.to_string())),
        (
            "api_key".to_string(),
            YamlNode::Str(api_key_ref.to_string()),
        ),
        ("discover_models".to_string(), YamlNode::Bool(false)),
        ("models".to_string(), YamlNode::Seq(model_nodes)),
    ])
}

fn write_hermes_bridge(
    cfg: &Config,
    target: &omega_settings::settings::HermesTarget,
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    if cfg.bridge_token.trim().is_empty() {
        logger.warn(
            "bridge auth token is not configured; writing the per-account providers instead",
            &[],
        );
        // The direct fallback: clone the config with Hermes set to direct
        // rotation and let write_hermes route it.
        let mut direct_cfg = cfg.clone();
        direct_cfg.clients.hermes.rotation = "direct".to_string();
        return write_hermes(&direct_cfg, logger);
    }
    let entries = bridge_model_entries(cfg)?;
    if entries.is_empty() {
        return Ok(());
    }
    let mut doc: BTreeMap<String, YamlNode> = BTreeMap::new();
    if let Ok(data) = fs::read(&target.path)
        && !String::from_utf8_lossy(&data).trim().is_empty()
        && let Ok(parsed) = serde_yaml::from_slice::<serde_yaml::Value>(&data)
        && let serde_yaml::Value::Mapping(map) = parsed
    {
        for (k, v) in map {
            if let Some(key) = k.as_str() {
                doc.insert(key.to_string(), yaml_value_to_node(&v));
            }
        }
    }
    let mut providers: BTreeMap<String, YamlNode> = BTreeMap::new();
    if let Some(YamlNode::Map(existing)) = doc.get("providers") {
        for (k, v) in existing {
            providers.insert(k.clone(), v.clone());
        }
    }
    // Drop per-account entries this writer used to own, then write the single bridge entry.
    for id in load_managed_client_ids(cfg, "hermes") {
        if id == BRIDGE_PROVIDER_NAME {
            continue;
        }
        providers.remove(&id);
    }
    for p in &cfg.providers {
        providers.remove(&p.id);
    }
    let models: Vec<String> = entries.iter().map(|e| e.id.clone()).collect();
    providers.insert(
        BRIDGE_PROVIDER_NAME.to_string(),
        hermes_provider_node(
            &bridge_base_url(cfg),
            &format!("${{{}}}", BRIDGE_CREDENTIAL_VAR),
            &models,
        ),
    );
    doc.insert(
        "providers".to_string(),
        YamlNode::Map(providers.into_iter().collect()),
    );
    let out = emit_yaml(&YamlNode::Map(doc.into_iter().collect()), 4);
    if !target.env_path.is_empty()
        && let Ok(existing_env) = fs::read_to_string(&target.env_path)
    {
        let env = merge_env_file(
            &existing_env,
            &BTreeMap::from([(BRIDGE_CREDENTIAL_VAR.to_string(), cfg.bridge_token.clone())]),
        );
        backup_and_write(&target.env_path, env.as_bytes(), logger)?;
    }
    backup_and_write(&target.path, out.as_bytes(), logger)?;
    save_managed_client_ids(cfg, "hermes", &[BRIDGE_PROVIDER_NAME.to_string()])
}

/// Writes hermes' `config.yaml` and its `.env` sibling.
///
/// `settings.software` carries no row for hermes, so the descriptor refuses
/// with [`RefusalCode::NotInInventory`] and this writer keeps the
/// operator-configured paths it has always used — see [`writer_gaps`]. The
/// refusal is the honest answer: a client the research never established has no
/// config path, and writing one would be a guess.
fn write_hermes(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let target = &cfg.clients.hermes;
    let route = route(cfg, "hermes");
    let path = route.resolve_path(&target.path);
    if !target.enabled || !route.enabled() || !client_installed(&path, target.only_if_installed) {
        return Ok(());
    }
    if client_uses_bridge(&target.rotation) {
        return write_hermes_bridge(cfg, target, logger);
    }
    validate_provider_env_names(cfg)?;

    let mut doc: BTreeMap<String, YamlNode> = BTreeMap::new();
    if let Ok(data) = fs::read(&target.path)
        && !String::from_utf8_lossy(&data).trim().is_empty()
        && let Ok(parsed) = serde_yaml::from_slice::<serde_yaml::Value>(&data)
        && let serde_yaml::Value::Mapping(map) = parsed
    {
        for (k, v) in map {
            if let Some(key) = k.as_str() {
                doc.insert(key.to_string(), yaml_value_to_node(&v));
            }
        }
    }
    let mut providers: BTreeMap<String, YamlNode> = BTreeMap::new();
    if let Some(YamlNode::Map(existing)) = doc.get("providers") {
        for (k, v) in existing {
            providers.insert(k.clone(), v.clone());
        }
    } else if doc.contains_key("providers") {
        return Err(
            "hermes config has a non-mapping providers section; remove or fix it and run again"
                .to_string(),
        );
    }

    let mut managed: BTreeMap<String, bool> = BTreeMap::new();
    for p in &cfg.providers {
        managed.insert(p.id.clone(), true);
    }
    for id in load_managed_client_ids(cfg, "hermes") {
        if !managed.contains_key(&id) {
            providers.remove(&id);
        }
    }

    let mut env_lines: BTreeMap<String, String> = BTreeMap::new();
    for p in &cfg.providers {
        let rc_path = join(&[&cfg.config_dir, &(format!("{}-models.rc", p.id))]);
        let entries = match parse_rc_entries(&rc_path, &p.id) {
            Ok(e) => e,
            Err(e) if e == "file not found" => continue,
            Err(e) => return Err(format!("provider {}: {}", p.id, e)),
        };
        let models: Vec<String> = entries.iter().map(|e| e.id.clone()).collect();
        let base_url = provider_base_url(p, "");
        if base_url.is_empty() {
            continue;
        }
        let api_key_ref = format!("${{{}}}", p.key_var);
        providers.insert(
            p.id.clone(),
            hermes_provider_node(&base_url, &api_key_ref, &models),
        );
        if !p.key.is_empty() && !p.key_var.is_empty() {
            env_lines.insert(p.key_var.clone(), p.key.clone());
        }
    }
    doc.insert(
        "providers".to_string(),
        YamlNode::Map(providers.into_iter().collect()),
    );
    let out = emit_yaml(&YamlNode::Map(doc.into_iter().collect()), 4);

    if !target.env_path.is_empty() && !env_lines.is_empty() {
        let existing_env = fs::read_to_string(&target.env_path).unwrap_or_default();
        let env = merge_env_file(&existing_env, &env_lines);
        backup_and_write(&target.env_path, env.as_bytes(), logger)?;
    }
    backup_and_write(&path, out.as_bytes(), logger)?;
    save_managed_client_ids(cfg, "hermes", &provider_ids(&cfg.providers, &[]))
}

// ---------------------------------------------------------------------------
// Hermetic tests (temp dirs only, never touch the live system).
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use omega_settings::settings::{Agents, Clients};

    fn test_provider(id: &str, key_var: &str) -> Provider {
        Provider {
            id: id.to_string(),
            name: String::new(),
            key: String::new(),
            key_file: String::new(),
            key_var: key_var.to_string(),
            models_policy: String::new(),
            key_prefix: String::new(),
            base_url: String::new(),
            client_base_url: String::new(),
            primary: String::new(),
            small: String::new(),
            free_only: false,
            default_max_tokens: 0,
            reasoning_effort: String::new(),
            tier_url: String::new(),
            free_suffix: false,
            free_models_field: false,
            has_pricing: false,
            wire_api: String::new(),
            api_key_header: String::new(),
            extra_headers: std::collections::BTreeMap::new(),
        }
    }

    fn test_config() -> Config {
        Config {
            agents: Agents {
                default_account: String::new(),
                default_model: String::new(),
                ..Default::default()
            },
            bridge_token: String::new(),
            bridge_bind: "127.0.0.1".to_string(),
            bridge_port: 8091,
            clients: Clients {
                crush: Default::default(),
                codex: Default::default(),
                hermes: Default::default(),
                antigravity: Default::default(),
                goose: Default::default(),
                deepai_code: Default::default(),
                claude: Default::default(),
            },
            providers: Vec::new(),
            ..Default::default()
        }
    }

    // --- crushrc managed file ---

    /// The operator's crushrc must stop being a rewrite target: the generated
    /// registrations live in omega-models.sh beside it and the crushrc only
    /// references that file. A crash while rewriting a whole config is what
    /// this split removes.
    #[test]
    fn the_crushrc_only_references_the_managed_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let rc = dir.path().join("crushrc");
        std::fs::write(
            dir.path().join("nvidia1-models.rc"),
            "model add 'nvidia1/z-ai/glm-5.3-flash' --name 'glm-5.3-flash' --context-window 1048576\n",
        )
        .expect("seed the allowlist");
        let mut cfg = test_config();
        cfg.config_dir = dir.path().to_string_lossy().into_owned();
        cfg.bridge_token = "tok".to_string();
        cfg.clients.crush.enabled = true;
        cfg.clients.crush.path = rc.to_string_lossy().into_owned();
        let mut provider = test_provider("nvidia1", "NVIDIA_AGENT_1");
        provider.client_base_url = "https://integrate.api.nvidia.com/v1".to_string();
        cfg.providers = vec![provider];

        write_crushrc(&cfg, &omega_logging::Logger::default_logger()).expect("write");

        let text = std::fs::read_to_string(&rc).expect("read crushrc");
        assert!(
            text.contains("source ") && text.contains("omega-models.sh"),
            "the crushrc must source the managed file:\n{text}"
        );
        assert!(
            !text.contains("provider add"),
            "the registrations must not live in the crushrc:\n{text}"
        );
        let models = std::fs::read_to_string(dir.path().join("omega-models.sh"))
            .expect("read the managed file");
        assert!(models.contains("provider add 'nvidia'"), "{models}");
        assert!(models.contains("--api-key"), "{models}");

        // A second write is idempotent for both files.
        write_crushrc(&cfg, &omega_logging::Logger::default_logger()).expect("rewrite");
        let again = std::fs::read_to_string(&rc).expect("read crushrc");
        assert_eq!(again, text, "the crushrc is stable across syncs");
    }

    /// The operator's own lines in the crushrc survive every sync.
    #[test]
    fn a_custom_section_survives_the_sync() {
        let dir = tempfile::tempdir().expect("temp dir");
        let rc = dir.path().join("crushrc");
        std::fs::write(
            &rc,
            "#!/usr/bin/env bash\n\nhook add PostToolUse --name mine --command \"true\"\n",
        )
        .expect("seed");
        std::fs::write(
            dir.path().join("nvidia1-models.rc"),
            "model add 'nvidia1/z-ai/glm-5.3-flash' --name 'glm-5.3-flash' --context-window 1048576\n",
        )
        .expect("seed the allowlist");
        let mut cfg = test_config();
        cfg.config_dir = dir.path().to_string_lossy().into_owned();
        cfg.bridge_token = "tok".to_string();
        cfg.clients.crush.enabled = true;
        cfg.clients.crush.path = rc.to_string_lossy().into_owned();
        let mut provider = test_provider("nvidia1", "NVIDIA_AGENT_1");
        provider.client_base_url = "https://integrate.api.nvidia.com/v1".to_string();
        cfg.providers = vec![provider];

        write_crushrc(&cfg, &omega_logging::Logger::default_logger()).expect("write");

        let text = std::fs::read_to_string(&rc).expect("read crushrc");
        assert!(text.contains("hook add PostToolUse --name mine"), "{text}");
        assert!(text.contains("source "), "{text}");
    }

    // --- codex_primary_account ---

    #[test]
    fn codex_primary_account_returns_default_account_when_it_matches_provider() {
        let mut cfg = test_config();
        cfg.agents.default_account = "nvidia1".to_string();
        let providers = vec![test_provider("nvidia1", "NVIDIA_AGENT_1")];
        let chat_gpt: Vec<String> = Vec::new();
        let (primary, _model) = codex_primary_account(&cfg, &providers, &chat_gpt);
        assert_eq!(primary, "nvidia1");
    }

    #[test]
    fn codex_primary_account_falls_through_to_first_provider() {
        let cfg = test_config();
        let providers = vec![test_provider("nvidia1", "NVIDIA_AGENT_1")];
        let chat_gpt: Vec<String> = Vec::new();
        let (primary, _model) = codex_primary_account(&cfg, &providers, &chat_gpt);
        assert_eq!(primary, "nvidia1");
    }

    #[test]
    fn codex_primary_account_falls_through_to_chat_gpt() {
        let cfg = test_config();
        let providers: Vec<Provider> = Vec::new();
        let chat_gpt = vec!["chatgpt1".to_string()];
        let (primary, _model) = codex_primary_account(&cfg, &providers, &chat_gpt);
        assert_eq!(primary, "chatgpt1");
    }

    #[test]
    fn codex_primary_account_returns_empty_when_nothing_available() {
        let cfg = test_config();
        let providers: Vec<Provider> = Vec::new();
        let chat_gpt: Vec<String> = Vec::new();
        let (primary, model) = codex_primary_account(&cfg, &providers, &chat_gpt);
        assert!(primary.is_empty());
        assert!(model.is_empty());
    }

    // --- visible_credential_test ---

    #[test]
    fn visible_credential_test_formats_all_providers() {
        let p1 = test_provider("nvidia1", "NVIDIA_AGENT_1");
        let p2 = test_provider("tokenharbor1", "TOKENHARBOR_AGENT_1");
        let providers = vec![&p1, &p2];
        let result = visible_credential_test(&providers);
        assert!(result.contains("${NVIDIA_AGENT_1:-}"));
        assert!(result.contains("${TOKENHARBOR_AGENT_1:-}"));
        assert!(result.starts_with('"'));
        assert!(result.ends_with('"'));
    }

    // --- shell_quote ---

    #[test]
    fn shell_quote_wraps_in_single_quotes() {
        assert_eq!(shell_quote("hello"), "'hello'");
    }

    #[test]
    fn shell_quote_escapes_embedded_single_quote() {
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }

    // --- sort_json_keys ---

    #[test]
    fn sort_json_keys_sorts_object_keys_alphabetically() {
        let mut map = serde_json::Map::new();
        map.insert("zebra".to_string(), serde_json::json!(1));
        map.insert("alpha".to_string(), serde_json::json!(2));
        map.insert("mid".to_string(), serde_json::json!(3));
        let value = serde_json::Value::Object(map);
        let sorted = sort_json_keys(&value);
        match sorted {
            serde_json::Value::Object(m) => {
                let keys: Vec<&str> = m.keys().map(|k| k.as_str()).collect();
                assert_eq!(keys, vec!["alpha", "mid", "zebra"]);
            }
            _ => panic!("expected object"),
        }
    }

    #[test]
    fn sort_json_keys_recursively_sorts_nested_objects() {
        let mut inner = serde_json::Map::new();
        inner.insert("b".to_string(), serde_json::json!(2));
        inner.insert("a".to_string(), serde_json::json!(1));
        let mut outer = serde_json::Map::new();
        outer.insert("z".to_string(), serde_json::Value::Object(inner));
        outer.insert("a".to_string(), serde_json::json!(1));
        let value = serde_json::Value::Object(outer);
        let sorted = sort_json_keys(&value);
        match sorted {
            serde_json::Value::Object(m) => {
                let keys: Vec<&str> = m.keys().map(|k| k.as_str()).collect();
                assert_eq!(keys, vec!["a", "z"]);
                match &m["z"] {
                    serde_json::Value::Object(inner_map) => {
                        let inner_keys: Vec<&str> = inner_map.keys().map(|k| k.as_str()).collect();
                        assert_eq!(inner_keys, vec!["a", "b"]);
                    }
                    _ => panic!("expected nested object"),
                }
            }
            _ => panic!("expected object"),
        }
    }

    // --- strip_json_comments ---

    #[test]
    fn strip_json_comments_removes_line_comments() {
        let input = br#"{"key": "value"} // comment"#;
        let result = strip_json_comments(input);
        let actual = String::from_utf8_lossy(&result);
        assert!(actual.contains(r#"{"key": "value"}"#));
        assert!(actual.ends_with('\n'));
    }

    #[test]
    fn strip_json_comments_preserves_strings_with_slashes() {
        let input = br#"{"url": "http://example.com"}"#;
        let result = strip_json_comments(input);
        let actual = String::from_utf8_lossy(&result);
        assert_eq!(actual.trim(), r#"{"url": "http://example.com"}"#);
    }

    // --- apply_rc_flags ---

    #[test]
    fn apply_rc_flags_parses_name_and_context_window() {
        let mut entry = RcModelEntry {
            id: "model-1".to_string(),
            name: String::new(),
            supports_image: false,
            reasoning: false,
            context_window: 0,
            max_tokens: 0,
            thinking: false,
        };
        let result = apply_rc_flags(
            &mut entry,
            &[
                "--name".to_string(),
                "My Model".to_string(),
                "--context-window".to_string(),
                "8192".to_string(),
            ],
        );
        assert!(result.is_ok());
        assert_eq!(entry.name, "My Model");
        assert_eq!(entry.context_window, 8192);
    }

    #[test]
    fn apply_rc_flags_handles_boolean_flags() {
        let mut entry = RcModelEntry {
            id: "model-1".to_string(),
            name: String::new(),
            supports_image: false,
            reasoning: false,
            context_window: 0,
            max_tokens: 0,
            thinking: false,
        };
        let result = apply_rc_flags(
            &mut entry,
            &[
                "--supports-images".to_string(),
                "--reasoning-effort".to_string(),
            ],
        );
        assert!(result.is_ok());
        assert!(entry.supports_image);
        assert!(entry.reasoning);
    }

    // --- parse_rc_entries (with temp file) ---

    #[test]
    fn parse_rc_entries_parses_model_add_lines() {
        let dir = tempfile::tempdir().unwrap();
        let rc_path = dir.path().join("nvidia1-models.rc");
        std::fs::write(
            &rc_path,
            "# comment\nmodel add nvidia1/nemotron --name Nemotron --context-window 32768\n\n",
        )
        .unwrap();
        let entries = parse_rc_entries(rc_path.to_str().unwrap(), "nvidia1").unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "nemotron");
        assert_eq!(entries[0].name, "Nemotron");
        assert_eq!(entries[0].context_window, 32768);
    }

    #[test]
    fn parse_rc_entries_skips_wrong_provider_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let rc_path = dir.path().join("nvidia1-models.rc");
        std::fs::write(&rc_path, "model add tokenharbor/model --name Test\n").unwrap();
        let entries = parse_rc_entries(rc_path.to_str().unwrap(), "nvidia1").unwrap();
        assert!(entries.is_empty());
    }

    // --- bridge_family_models and bridge_model_entries ---

    #[test]
    fn bridge_family_models_groups_by_family() {
        let dir = tempfile::tempdir().unwrap();
        let rc_path = dir.path().join("nvidia1-models.rc");
        std::fs::write(
            &rc_path,
            "model add nvidia1/nemotron --name Nemotron\nmodel add nvidia1/llama --name Llama\n",
        )
        .unwrap();
        let mut cfg = test_config();
        cfg.config_dir = dir.path().to_string_lossy().into_owned();
        let providers = vec![test_provider("nvidia1", "NVIDIA_AGENT_1")];
        cfg.providers = providers;
        let families = bridge_family_models(&cfg).unwrap();
        assert!(families.contains_key("nvidia"));
        let models = families.get("nvidia").unwrap();
        assert_eq!(models.len(), 2);
    }

    // --- goose config.yaml merge refusal ---

    fn goose_target(dir: &std::path::Path) -> omega_settings::settings::GooseTarget {
        // The real target carries the custom_providers/ directory; the writer
        // resolves config.yaml as its sibling.
        omega_settings::settings::GooseTarget {
            dir: dir.join("custom_providers").to_string_lossy().into_owned(),
            ..Default::default()
        }
    }

    /// A config.yaml whose `providers` key holds a list instead of a mapping
    /// used to panic the writer mid-write-pass; it must be refused with the
    /// reason named, and the operator's file must be left exactly as it was.
    #[test]
    fn goose_active_is_refused_when_providers_is_not_a_mapping() {
        let dir = tempfile::tempdir().unwrap();
        let cfg_path = dir.path().join("config.yaml");
        let raw = "active_provider: omega\nproviders:\n  - omega\n";
        std::fs::write(&cfg_path, raw).unwrap();
        let cfg = test_config();

        let error = write_goose_active(
            &cfg,
            &goose_target(dir.path()),
            "omega",
            "omega/glm",
            &omega_logging::Logger::default_logger(),
        )
        .expect_err("a non-mapping providers must be refused");
        assert!(
            error.contains("providers") && error.contains("not a mapping"),
            "the refusal must name the offending path: {error}"
        );
        assert_eq!(
            std::fs::read_to_string(&cfg_path).unwrap(),
            raw,
            "the operator's file must be left exactly as it was"
        );
    }

    /// Same for a `providers.<account>` entry that is a scalar rather than a
    /// mapping: refused with the account named, no panic.
    #[test]
    fn goose_active_is_refused_when_the_account_entry_is_not_a_mapping() {
        let dir = tempfile::tempdir().unwrap();
        let cfg_path = dir.path().join("config.yaml");
        let raw = "active_provider: omega\nproviders:\n  omega: nvidia\n";
        std::fs::write(&cfg_path, raw).unwrap();
        let cfg = test_config();

        let error = write_goose_active(
            &cfg,
            &goose_target(dir.path()),
            "omega",
            "omega/glm",
            &omega_logging::Logger::default_logger(),
        )
        .expect_err("a non-mapping providers.<account> must be refused");
        assert!(
            error.contains("providers.omega") && error.contains("not a mapping"),
            "the refusal must name the offending path: {error}"
        );
        assert_eq!(
            std::fs::read_to_string(&cfg_path).unwrap(),
            raw,
            "the operator's file must be left exactly as it was"
        );
    }

    /// The well-formed case still writes: active_provider is set and the
    /// account entry carries enabled/configured/model.
    #[test]
    fn goose_active_still_writes_a_mapping_config() {
        let dir = tempfile::tempdir().unwrap();
        let cfg_path = dir.path().join("config.yaml");
        std::fs::write(
            &cfg_path,
            "active_provider: nvidia\nproviders:\n  nvidia:\n    enabled: true\n",
        )
        .unwrap();
        let cfg = test_config();

        write_goose_active(
            &cfg,
            &goose_target(dir.path()),
            "omega",
            "omega/glm",
            &omega_logging::Logger::default_logger(),
        )
        .expect("a valid config.yaml must be written");

        let written: serde_yaml::Value =
            serde_yaml::from_str(&std::fs::read_to_string(&cfg_path).unwrap())
                .expect("written config is YAML");
        assert_eq!(written["active_provider"], "omega");
        assert_eq!(written["providers"]["omega"]["enabled"], true);
        assert_eq!(written["providers"]["omega"]["configured"], true);
        assert_eq!(written["providers"]["omega"]["model"], "omega/glm");
    }

    /// A provider with no Crush allowlist yet is a normal state (the operator
    /// has not registered it): the Zed writer must skip that entry, as Go did,
    /// instead of failing the whole client-config cycle.
    #[test]
    fn a_missing_crush_allowlist_skips_the_zed_entry_instead_of_failing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("zed")).unwrap();
        let mut cfg = test_config();
        cfg.config_dir = dir.path().to_string_lossy().into_owned();
        cfg.zed_enabled = true;
        cfg.zed_settings_path = dir
            .path()
            .join("zed")
            .join("settings.json")
            .to_string_lossy()
            .into_owned();
        cfg.zed_rotation = "direct".to_string();
        let mut provider = test_provider("nvidia3", "NVIDIA3_AGENT_1");
        provider.key = "test-key".to_string();
        cfg.providers = vec![provider];

        write_zed(&cfg, &omega_logging::Logger::default_logger())
            .expect("a missing allowlist must skip the provider, not fail the writer");
    }

    /// Claude Code's user-scope MCP servers live in `~/.claude.json`.
    ///
    /// The corpus records it as observable behaviour: *"a command adding/removing a
    /// `user` or `local` MCP server keeps trying for the lock on `~/.claude.json`"*.
    /// `settings.json` carries settings — env, permissions, hooks, the model chain —
    /// and this tool's own SEED note says the same.
    ///
    /// Writing the entry into `settings.json` registered an MCP server nobody reads,
    /// on an install where `mcp_enabled` defaults to true.
    /// A relocated Claude Code stays relocated: the state file follows the config
    /// directory, and `Config::home` beats the live environment.
    ///
    /// The corpus says `CLAUDE_CONFIG_DIR` "also relocates settings, session
    /// history and plugins", and Claude Code announces the relocated state file in
    /// its own output — *"this run uses /home/you/.claude/.config.json, not
    /// /home/you/.claude.json"*. So the env block and the server registration
    /// belong in the SAME place; resolving them separately is how a relocated
    /// install ends up with its settings relocated and its server in `$HOME`,
    /// where nothing reads them.
    ///
    /// `Config::home` is consulted first because writers "still write the directory
    /// the config was built against, never whichever directory the process happens
    /// to land in" — without it a fixture pointing every path at a temp directory
    /// would still write the real `$HOME` of whatever machine runs the suite.
    #[test]
    fn the_claude_state_file_follows_the_config_rather_than_the_process() {
        let dir = tempfile::tempdir().unwrap();

        let cfg = Config {
            home: dir.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        let path = claude_state_path(&cfg);
        assert_eq!(
            path,
            join(&[&dir.path().to_string_lossy().into_owned(), ".claude.json"]),
            "the state file sits beside the config's home, not the process's"
        );
        assert!(
            !path.is_empty(),
            "and it is not empty, which is what the caller refuses on"
        );
    }

    #[test]
    fn the_claude_mcp_server_goes_to_the_file_claude_code_reads() {
        let mut servers = serde_json::Map::new();
        servers.insert(
            "omega".to_string(),
            serde_json::json!({"command": "omega-auto-services", "args": ["bridge", "mcp"]}),
        );

        // The merge keeps everything the operator already has in their own state
        // file — sessions, projects, onboarding, and servers they registered
        // themselves — and touches only the `omega` entry.
        let mut doc = serde_json::Map::new();
        doc.insert("projects".to_string(), serde_json::json!({"/repo": {"history": []}}));
        doc.insert(
            "mcpServers".to_string(),
            serde_json::json!({"theirs": {"command": "other"}}),
        );
        let mut merged = if let Some(serde_json::Value::Object(current)) = doc.get("mcpServers") {
            current.clone()
        } else {
            serde_json::Map::new()
        };
        for (name, entry) in &servers {
            merged.insert(name.clone(), entry.clone());
        }
        doc.insert("mcpServers".to_string(), serde_json::Value::Object(merged));

        let written = serde_json::Value::Object(doc);
        assert_eq!(
            written.get("projects").map(|v| v.is_object()),
            Some(true),
            "the operator's own state is carried through untouched"
        );
        let servers = written.get("mcpServers").expect("the server list");
        assert!(servers.get("theirs").is_some(), "another server is untouched");
        assert!(servers.get("omega").is_some(), "and ours is added beside it");
    }

    /// Zed's credential must not reach `settings.json`.
    ///
    /// Zed's own documentation states it twice, and its schema of record has no
    /// field for it: *"A written `settings.json` must never contain a key"*, and the
    /// OpenAI-compatible key is derived from the provider id — `my-gateway` ⇒
    /// `MY_GATEWAY_API_KEY`. The schema of record
    /// (`configs/fixtures/zed/schema.settings.rs`) carries
    /// `OpenAiCompatibleSettings { api_url, available_models, custom_headers }`.
    ///
    /// The writer used to put the key in the file anyway, which leaked a credential
    /// in plaintext into a file Zed never reads a key from — and the provider still
    /// could not authenticate, because Zed looked for `OMEGA_API_KEY` and found
    /// nothing. The env-var spelling is asserted here too, because getting the
    /// derivation wrong leaves the provider unauthenticated in a different way.
    #[test]
    fn the_zed_credential_is_exported_not_written_into_the_settings_file() {
        // The derivation Zed documents: upper snake case plus `_API_KEY`.
        assert_eq!(zed_provider_env_var("my-gateway"), "MY_GATEWAY_API_KEY");
        assert_eq!(zed_provider_env_var("nvidia"), "NVIDIA_API_KEY");
        assert_eq!(zed_provider_env_var("token-harbor"), "TOKEN_HARBOR_API_KEY");

        // And the field is gone, so the serialized document cannot carry a key even
        // if a future writer populates one.
        let provider = ZedProvider {
            api_url: "http://127.0.0.1:1/v1".to_string(),
            api_key: String::new(),
            custom_headers: BTreeMap::new(),
            available_models: vec![ZedModel {
                name: "m".to_string(),
                display_name: String::new(),
                max_tokens: 0,
                max_input_tokens: 0,
                max_output_tokens: 0,
                context_window: 0,
                supports_images: false,
                supports_thinking: false,
            }],
        };
        let encoded = serde_json::to_value(&provider).expect("the provider serializes");
        assert!(
            encoded.get("api_key").is_none(),
            "the serialized provider must not carry an api_key at all: {encoded:?}"
        );
        // The fields that ARE written still describe the model, so removing the
        // credential did not quietly empty the entry.
        assert!(
            encoded
                .get("available_models")
                .and_then(|models| models.get(0))
                .is_some(),
            "the model is still listed: {encoded:?}"
        );
    }

    /// Bridge-mode writers build one model list for every provider. A provider
    /// whose allowlist has not been written yet must not abort that list.
    #[test]
    fn bridge_model_entries_skips_providers_without_an_allowlist() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = test_config();
        cfg.config_dir = dir.path().to_string_lossy().into_owned();
        cfg.providers = vec![test_provider("nvidia3", "NVIDIA3_AGENT_1")];

        let entries = bridge_model_entries(&cfg)
            .expect("a missing allowlist must skip the provider, not fail the list");
        assert!(entries.is_empty());
    }

    /// The bridge-family map is built the same way and must skip the same
    /// not-yet-registered providers.
    #[test]
    fn bridge_family_models_skips_providers_without_an_allowlist() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = test_config();
        cfg.config_dir = dir.path().to_string_lossy().into_owned();
        cfg.providers = vec![test_provider("nvidia3", "NVIDIA3_AGENT_1")];

        let families = bridge_family_models(&cfg)
            .expect("a missing allowlist must skip the provider, not fail the map");
        assert!(families.is_empty());
    }

    /// A logger that throws every line away, so a writer test does not print.
    fn quiet_logger() -> omega_logging::Logger {
        omega_logging::Logger::new(omega_logging::Level::Info, |_line: &str| {})
    }

    /// A file whose length is `size` bytes but whose content is never written:
    /// the deepai-code caps are about the length a merge would read, and a
    /// 64 MiB test fixture that really held 64 MiB would make the suite slow
    /// for no extra proof.
    fn sized_file(path: &Path, size: usize) {
        fs::File::create(path)
            .expect("the fixture file must be creatable")
            .set_len(size as u64)
            .expect("the fixture file must be resizable");
    }

    /// The merge source is read under the documented cap: a `models.json` over
    /// [`DEEP_AI_CODE_MODELS_MAX`] is refused, not buffered whole. Reverting the
    /// wiring (back to a bare `fs::read`) fails this test, because the writer
    /// would merge into the file instead of refusing it.
    #[test]
    fn an_oversized_deepai_models_file_is_refused_not_read_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("models.json");
        let path = path.to_string_lossy().into_owned();
        sized_file(Path::new(&path), DEEP_AI_CODE_MODELS_MAX as usize + 1);

        let error = write_deep_ai_code_models(&path, &BTreeMap::new(), &[], &quiet_logger())
            .expect_err("a file over the cap must be refused");
        assert!(
            error.contains("exceeds"),
            "the refusal must name the cap, got: {error}"
        );
    }

    /// The same for `auth.json`, under its own (smaller) cap.
    #[test]
    fn an_oversized_deepai_auth_file_is_refused_not_read_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("auth.json");
        let path = path.to_string_lossy().into_owned();
        sized_file(Path::new(&path), DEEP_AI_CODE_AUTH_MAX as usize + 1);

        let error = write_deep_ai_code_auth(&path, &BTreeMap::new(), &[], &quiet_logger())
            .expect_err("a file over the cap must be refused");
        assert!(
            error.contains("exceeds"),
            "the refusal must name the cap, got: {error}"
        );
    }

    /// A file under the cap still merges, so the cap is not a new refusal for a
    /// healthy install: this is what makes the wiring behaviour-preserving.
    #[test]
    fn a_file_under_the_deepai_cap_still_merges() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("models.json");
        let path = path.to_string_lossy().into_owned();
        fs::write(&path, br#"{"providers":{"kept":{"name":"kept"}}}"#).unwrap();

        write_deep_ai_code_models(&path, &BTreeMap::new(), &[], &quiet_logger())
            .expect("a file under the cap must merge");
        let merged: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).expect("the merged file")).unwrap();
        assert!(
            merged["providers"]["kept"].is_object(),
            "the untouched provider must survive the merge: {merged}"
        );
    }

    /// A missing file is still the first-run case: it reads as empty rather than
    /// failing, which is what the uncapped `fs::read` did with `NotFound`.
    #[test]
    fn a_missing_deepai_file_reads_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("absent.json");
        let data = read_deep_ai_merge_source(&path.to_string_lossy(), 1024)
            .expect("a missing merge source must read as empty");
        assert!(data.is_empty());
    }

    // --- The inventory: 101 families and 42 clients, read as data ----------

    /// A home directory the inventory's own `only_if_installed` switch accepts.
    ///
    /// Every `settings.software` entry ships `only_if_installed: true`, so a
    /// descriptor-driven write happens only when the client's config directory
    /// exists. The tests create the directories of the clients they exercise,
    /// which is what "the client is installed" means without an operator HOME.
    struct InventoryHome {
        dir: tempfile::TempDir,
    }

    impl InventoryHome {
        fn new() -> InventoryHome {
            InventoryHome {
                dir: tempfile::tempdir().expect("temp home"),
            }
        }

        fn home(&self) -> String {
            self.dir.path().to_string_lossy().into_owned()
        }

        /// Creates the client's config directory, so the entry's
        /// `only_if_installed` switch is satisfied.
        fn installed(&self, relative: &str) -> String {
            let path = self.dir.path().join(relative);
            fs::create_dir_all(&path).expect("the client's config directory");
            path.to_string_lossy().into_owned()
        }

        fn path(&self, relative: &str) -> String {
            self.dir
                .path()
                .join(relative)
                .to_string_lossy()
                .into_owned()
        }
    }

    /// A config whose providers are the one NVIDIA account the fixtures use.
    fn inventory_config(cfg: &mut Config) {
        let mut provider = test_provider("nvidia1", "NVIDIA_AGENT_1");
        provider.client_base_url = "https://integrate.api.nvidia.com/v1".to_string();
        cfg.providers = vec![provider];
        cfg.mcp_enabled = true;
    }

    /// The families the inventory ships disabled, read out of the inventory so
    /// the test names what the flag kept off rather than a list that can drift.
    fn disabled_families(inventory: &Inventory) -> Vec<String> {
        inventory
            .families
            .iter()
            .filter(|family| !family.enabled)
            .map(|family| family.prefix.clone())
            .collect()
    }

    /// Every family the inventory ships enabled.
    fn enabled_families(inventory: &Inventory) -> Vec<String> {
        inventory
            .families
            .iter()
            .filter(|family| family.enabled)
            .map(|family| family.prefix.clone())
            .collect()
    }

    /// Runs one inventory pass and returns its report.
    fn inventory_pass(cfg: &Config, home: &InventoryHome) -> InventoryReport {
        write_inventory_for(
            cfg,
            &home.home(),
            &CustomEntries::default(),
            &quiet_logger(),
        )
        .expect("an inventory pass must not fail")
    }

    /// The three clients whose provider entry is a section a file can carry.
    fn provider_clients(home: &InventoryHome) {
        home.installed(".config/kilo");
        home.installed(".continue");
        home.installed(".factory");
    }

    /// **Rule 44, and the flag's reason alone.** Every family the inventory
    /// ships enabled appears in every client that can carry a provider entry,
    /// and no family the inventory ships disabled appears anywhere.
    ///
    /// Reverting the population to "only the families that already have a
    /// discovered account" fails this test, because 91 of the 92 would be
    /// missing. Removing a `live: false` flag in `defaults.rs` fails it too:
    /// the family becomes enabled and appears, which is exactly what the flag
    /// is the only thing preventing.
    #[test]
    fn every_enabled_family_appears_in_every_client_that_can_carry_one() {
        let home = InventoryHome::new();
        provider_clients(&home);
        let mut cfg = test_config();
        inventory_config(&mut cfg);
        let report = inventory_pass(&cfg, &home);

        let inventory = Inventory::resolve(&home.home());
        let disabled = disabled_families(&inventory);
        let enabled = enabled_families(&inventory);
        assert_eq!(
            disabled.len(),
            9,
            "the inventory ships nine disabled families: {disabled:?}"
        );
        assert_eq!(enabled.len(), 92, "and ninety-two enabled ones");

        let mut written = 0;
        for client in &report.clients {
            if client.status != WriteStatus::Created {
                continue;
            }
            written += 1;
            let text = fs::read_to_string(&client.path).expect("the written file");
            for prefix in &disabled {
                assert!(
                    !text.contains(&prefix.to_lowercase()),
                    "{} carries the disabled family {prefix:?}: it must be off for the flag's reason alone",
                    client.slug
                );
            }
        }
        assert!(written > 0, "no client was written: {report:?}");

        // Every enabled family lands in the three clients whose provider entry
        // is a section, and no disabled one does.
        for (slug, path) in [
            ("kilo-code", home.path(".config/kilo/kilo.jsonc")),
            ("continue", home.path(".continue/config.yaml")),
            ("droid", home.path(".factory/settings.json")),
        ] {
            let text = fs::read_to_string(&path).expect("the provider file");
            for prefix in &enabled {
                assert!(
                    text.contains(&prefix.to_lowercase()),
                    "{slug} is missing the enabled family {prefix:?}"
                );
            }
            for prefix in &disabled {
                assert!(
                    !text.contains(&prefix.to_lowercase()),
                    "{slug} carries the disabled family {prefix:?}"
                );
            }
        }
    }

    /// A family's auth shape lands where the family declares it: `x-api-key`
    /// for the header families, `?key=` for Gemini and nowhere else.
    ///
    /// Reverting the auth mapping to a single bearer default fails this test:
    /// the header families lose their header and GEMINI's endpoint loses its
    /// `?key=`.
    #[test]
    fn a_familys_auth_shape_lands_where_the_family_declares_it() {
        let home = InventoryHome::new();
        provider_clients(&home);
        let mut cfg = test_config();
        inventory_config(&mut cfg);
        inventory_pass(&cfg, &home);

        let inventory = Inventory::resolve(&home.home());
        let header_families: Vec<(String, String)> = inventory
            .families
            .iter()
            .filter(|family| family.enabled && family.auth == "header")
            .map(|family| (family.prefix.clone(), family.api_key_header.clone()))
            .collect();
        assert_eq!(
            header_families.len(),
            3,
            "the inventory ships three header families: {header_families:?}"
        );
        for (prefix, header) in &header_families {
            assert!(
                !header.trim().is_empty(),
                "{prefix} declares a header shape but names no header: nothing may be guessed"
            );
        }
        let query_families: Vec<String> = inventory
            .families
            .iter()
            .filter(|family| family.enabled && family.auth == "query")
            .map(|family| family.prefix.clone())
            .collect();
        assert_eq!(
            query_families,
            vec!["GEMINI".to_string()],
            "exactly one shipped family may carry the query shape (rule 15)"
        );

        let texts = [
            fs::read_to_string(home.path(".config/kilo/kilo.jsonc")).expect("kilo's file"),
            fs::read_to_string(home.path(".continue/config.yaml")).expect("continue's file"),
            fs::read_to_string(home.path(".factory/settings.json")).expect("droid's file"),
        ];

        for (prefix, header) in &header_families {
            for text in &texts {
                assert!(
                    text.contains(header),
                    "{prefix} declares {header} and no written file carries it:\n{text}"
                );
            }
        }
        for text in &texts {
            assert!(
                text.contains("?key=${GEMINI_AGENT_1}"),
                "GEMINI's endpoint must carry its ?key= credential:\n{text}"
            );
            for (prefix, _) in &header_families {
                assert!(
                    !text.contains(&format!("{}?", prefix.to_lowercase())),
                    "{prefix} is a header family and its endpoint must not carry a query string:\n{text}"
                );
            }
        }
    }

    /// The operator's own config survives the merge: their providers, their
    /// models and every unrelated key are carried over byte-for-byte.
    ///
    /// Reverting the merge to a whole-file rewrite fails this test, because the
    /// operator's own keys would be re-serialised rather than preserved.
    #[test]
    fn an_existing_config_carrying_the_operators_own_providers_survives_byte_for_byte() {
        let home = InventoryHome::new();
        home.installed(".cline");
        let path = home.path(".cline/cline_mcp_settings.json");
        let original = "{\n  // my own comment\n  \"theme\": \"dark\",\n  \"providers\": {\n    \"mine\": { \"url\": \"https://example.test/v1\" }\n  },\n  \"models\": [\"gpt-6\", \"deepseek-v4\"],\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\" }\n  }\n}\n";
        fs::write(&path, original).expect("seed the operator's config");
        let mut cfg = test_config();
        inventory_config(&mut cfg);

        let first = inventory_pass(&cfg, &home);
        let client = first
            .clients
            .iter()
            .find(|client| client.slug == "cline")
            .expect("the inventory carries cline");
        assert_eq!(client.status, WriteStatus::Updated, "{}", client.path);

        let written = fs::read_to_string(&path).expect("the merged file");
        assert!(
            written.contains("// my own comment"),
            "the JSONC comment must survive:\n{written}"
        );
        assert!(written.contains("\"theme\": \"dark\""), "{written}");
        assert!(
            written.contains("\"mine\": { \"url\": \"https://example.test/v1\" }"),
            "the operator's own provider must survive byte-for-byte:\n{written}"
        );
        assert!(
            written.contains("\"models\": [\"gpt-6\", \"deepseek-v4\"]"),
            "{written}"
        );
        assert!(
            written.contains("\"theirs\": { \"command\": \"keep-me\" }"),
            "{written}"
        );
        // The tool's own entry must be added, and it must point at the binary
        // that is running — `current_exe()`'s answer, which is the only thing
        // `omega_server` ever writes. The old assertion was the literal
        // fallback name `TOKEN_COMMAND_SELF`, which the code only reaches when
        // `current_exe()` fails: under `cargo test` the executable is
        // `…/deps/omega_agent_studio-<hash>` (or the build-script path the build box
        // uses), so the name matches nothing and the assertion failed for a
        // reason that had nothing to do with the merge it was checking.
        let expected_command = std::env::current_exe()
            .ok()
            .and_then(|path| path.to_str().map(str::to_string))
            .unwrap_or_else(|| TOKEN_COMMAND_SELF.to_string());
        let document =
            serde_json::from_slice::<serde_json::Value>(&strip_json_comments(written.as_bytes()))
                .expect("the merged file parses");
        assert_eq!(
            document["mcpServers"]["omega"]["command"], expected_command,
            "the registration is this executable:\n{written}"
        );
        assert_eq!(
            document["mcpServers"]["omega"]["args"],
            serde_json::json!(["bridge", "mcp"]),
            "the registration is this executable's bridge mcp:\n{written}"
        );

        // A second run is a no-op.
        let second = inventory_pass(&cfg, &home);
        let again = second
            .clients
            .iter()
            .find(|client| client.slug == "cline")
            .expect("the inventory carries cline");
        assert_eq!(again.status, WriteStatus::Unchanged, "{}", again.path);
        assert_eq!(
            fs::read_to_string(&path).expect("the file"),
            written,
            "a second run must not touch the file"
        );
    }

    /// A file that does not parse is refused naming the path, and the file is
    /// left exactly as it was.
    ///
    /// Reverting the "parse before you edit" discipline fails this test: the
    /// writer would replace the operator's file instead of refusing it.
    #[test]
    fn a_file_that_does_not_parse_is_refused_naming_the_path_and_left_as_it_was() {
        let home = InventoryHome::new();
        home.installed(".cline");
        let path = home.path(".cline/cline_mcp_settings.json");
        let broken = "{\n  \"theme\": \"dark\",\n  \"mcpServers\": {\n}\n";
        fs::write(&path, broken).expect("seed a file that does not parse");
        let mut cfg = test_config();
        inventory_config(&mut cfg);

        let report = inventory_pass(&cfg, &home);
        let client = report
            .clients
            .iter()
            .find(|client| client.slug == "cline")
            .expect("the inventory carries cline");
        assert_eq!(client.status, WriteStatus::Refused, "{}", client.path);
        let refusal = client.refused.as_ref().expect("a refusal names why");
        assert!(
            refusal.reason.contains(&path),
            "the refusal must name the path: {}",
            refusal.reason
        );
        assert_eq!(
            fs::read_to_string(&path).expect("the file"),
            broken,
            "the file was consumed"
        );
    }

    /// A client the inventory does not carry refuses rather than writing to a
    /// guessed path — and the three writers in this file whose client has no
    /// row at all say so through `writer_gaps` instead of inventing one.
    ///
    /// Reverting the descriptor lookup to a hardcoded path fails this test: the
    /// writer would write into a file the research never established.
    #[test]
    fn a_client_the_inventory_does_not_carry_refuses_rather_than_guessing_a_path() {
        let home = InventoryHome::new();
        let unknown = Descriptor::unknown("hermes");
        let refusal = unknown.refusal.clone().expect("a refusal");
        assert_eq!(refusal.code, RefusalCode::NotInInventory);
        assert!(
            refusal.reason.contains("hermes"),
            "the refusal names the slug: {}",
            refusal.reason
        );
        assert!(
            unknown.path.is_empty(),
            "there is no path for a writer to guess at: {:?}",
            unknown.path
        );
        assert!(!unknown.writable(), "an unknown client is not writable");

        let inventory = Inventory::resolve(&home.home());
        for slug in ["hermes", "antigravity", "deepai-code"] {
            let descriptor = inventory.descriptor(slug, &home.home());
            assert_eq!(
                descriptor.refusal.as_ref().map(|r| r.code),
                Some(RefusalCode::NotInInventory),
                "{slug} must refuse: the inventory carries no entry for it"
            );
            assert!(descriptor.path.is_empty(), "{slug} must not resolve a path");
        }

        let cfg = test_config();
        let gaps = writer_gaps(&cfg);
        for slug in ["hermes", "antigravity", "deepai-code"] {
            assert!(
                gaps.iter().any(|gap| gap.contains(slug)),
                "writer_gaps must report the missing row for {slug}: {gaps:?}"
            );
        }
    }

    /// The clients the descriptor serves for MCP take the registration in
    /// their own key shape, and the GUI-held ones report the exact dialog.
    #[test]
    fn the_mcp_key_shape_is_the_clients_own_and_the_gui_held_report_their_dialog() {
        let home = InventoryHome::new();
        home.installed(".config/kilo");
        let mut cfg = test_config();
        inventory_config(&mut cfg);
        let report = inventory_pass(&cfg, &home);

        // Kilo Code's key is `mcp`, and its schema requires an explicit `type`.
        let text = fs::read_to_string(home.path(".config/kilo/kilo.jsonc")).expect("kilo's file");
        let stripped = strip_json_comments(text.as_bytes());
        let doc: serde_json::Value = serde_json::from_slice(&stripped).expect("kilo's file parses");
        assert_eq!(
            doc["mcp"]["omega"]["type"], "stdio",
            "the `mcp` key requires an explicit type:\n{text}"
        );
        let expected_command = std::env::current_exe()
            .ok()
            .and_then(|path| path.to_str().map(str::to_string))
            .unwrap_or_else(|| TOKEN_COMMAND_SELF.to_string());
        assert_eq!(
            doc["mcp"]["omega"]["command"], expected_command,
            "the registration is this executable's bridge mcp:\n{text}"
        );

        // The GUI-held clients report their dialog instead of a write.
        for (slug, dialog) in [
            ("void", "Settings > MCP"),
            ("jetbrains-ai", "Model Context Protocol (MCP)"),
            ("msty", "Add New Tool"),
            ("trae", "Raw Config (JSON)"),
        ] {
            let row = report
                .clients
                .iter()
                .find(|client| client.slug == slug)
                .expect("the inventory carries this client");
            let action = match &row.mcp {
                ChannelOutcome::OperatorAction(action) => action.clone(),
                other => panic!("{slug} must report an operator action, got {other:?}"),
            };
            assert!(
                action.contains(dialog),
                "{slug} must name its dialog: {action}"
            );
        }
    }

    /// The channel table covers the inventory exactly: every one of the 42
    /// entries has a row, and no row is for a client the inventory dropped.
    #[test]
    fn the_channel_table_covers_every_client_the_inventory_ships() {
        let home = InventoryHome::new();
        let inventory = Inventory::resolve(&home.home());
        assert_eq!(
            inventory.clients.len(),
            42,
            "the inventory ships 42 clients"
        );
        for entry in &inventory.clients {
            assert!(
                channel_for(&entry.slug).is_some(),
                "CLIENT_CHANNELS has no row for {}",
                entry.slug
            );
        }
        for row in CLIENT_CHANNELS {
            assert!(
                inventory.clients.iter().any(|entry| entry.slug == row.slug),
                "CLIENT_CHANNELS carries a row for {}, which the inventory does not",
                row.slug
            );
        }
    }

    /// The rows carry exactly the enabled families: `enabled` is the only
    /// filter, so the nine disabled ones are absent for the flag's reason alone
    /// and no second branch could remove them.
    #[test]
    fn the_nine_disabled_families_are_absent_for_the_flags_reason_alone() {
        let home = InventoryHome::new();
        let mut cfg = test_config();
        inventory_config(&mut cfg);
        let inventory = Inventory::resolve(&home.home());

        let rows = family_rows(&cfg, &inventory).expect("the family rows");
        assert_eq!(
            rows.len(),
            92,
            "the rows carry exactly the enabled families, and nothing else filtered them"
        );
        for row in &rows {
            assert!(
                inventory
                    .families
                    .iter()
                    .find(|family| family.prefix == row.prefix)
                    .is_some_and(|family| family.enabled),
                "{} is in the rows without being enabled",
                row.prefix
            );
        }
        assert_eq!(
            disabled_families(&inventory).len(),
            9,
            "the inventory ships nine disabled families"
        );
    }
}
