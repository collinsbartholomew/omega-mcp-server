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
fn parse_rc_entries(path: &str, provider_id: &str) -> Result<Vec<RcModelEntry>, String> {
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
                if i + 1 < tokens.len() && !tokens[i + 1].starts_with("--") {
                    entry.name = tokens[i + 1].clone();
                    i += 2;
                    continue;
                }
                return Err(format!("flag {} requires a value", flag));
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
fn crush_models_path(target: &omega_settings::settings::CrushTarget) -> String {
    let path = Path::new(&target.path);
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
fn install_crushrc_managed_file(
    target: &omega_settings::settings::CrushTarget,
    block: &str,
    logger: &omega_logging::Logger,
) -> Result<(), String> {
    let models_path = crush_models_path(target);
    backup_and_write(&models_path, block.as_bytes(), logger)?;
    let existing = fs::read_to_string(&target.path).unwrap_or_default();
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
    backup_and_write(&target.path, updated.as_bytes(), logger)
}

/// `WriteCrushrc` regenerates the managed Crush provider block.
fn write_crushrc(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let target = &cfg.clients.crush;
    if !target.enabled || !client_installed(&target.path, target.only_if_installed) {
        return Ok(());
    }
    if target.path.is_empty() {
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
        return write_crushrc_bridge(cfg, target, logger);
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

    install_crushrc_managed_file(target, &block, logger)
}

/// write_crushrc_bridge: one Crush provider per family, pointed at the bridge.
fn write_crushrc_bridge(
    cfg: &Config,
    target: &omega_settings::settings::CrushTarget,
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

    install_crushrc_managed_file(target, &block, logger)
}

// ---------------------------------------------------------------------------
// Placeholder sentinels removed below; real implementations follow.
// ---------------------------------------------------------------------------

/// Returns the ClientWriters registry, wired to the actual writer implementations.
///
/// Go: `writeClientConfigs` (the writers are in the order they appear here).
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
fn write_zed(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    if cfg.zed_settings_path.is_empty() {
        return Err("zed settings path is not configured".to_string());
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
                api_key: literal_key,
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
            api_key: cfg.bridge_token.clone(),
            custom_headers: BTreeMap::new(),
            available_models: models,
        },
    );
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

fn write_antigravity(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let target = &cfg.clients.antigravity;
    if !target.enabled || !client_installed(&target.path, target.only_if_installed) {
        return Ok(());
    }

    let mut doc: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    if let Ok(data) = fs::read(&target.path)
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
            return backup_and_write(&target.path, format!("{out}\n").as_bytes(), logger);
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
    backup_and_write(&target.path, format!("{out}\n").as_bytes(), logger)?;

    let mut settings_path = target.settings_path.clone();
    if settings_path.trim().is_empty() {
        let parent = Path::new(&target.path).parent();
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

fn write_codex(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let target = &cfg.clients.codex;
    if !target.enabled || !client_installed(&target.path, target.only_if_installed) {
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

    let existing = match fs::read_to_string(&target.path) {
        Ok(s) => s,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(format!("read {}: {}", target.path, err)),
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
    backup_and_write(&target.path, updated.as_bytes(), logger)?;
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

fn write_claude(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let target = &cfg.clients.claude;
    if !target.enabled || !client_installed(&target.path, target.only_if_installed) {
        return Ok(());
    }
    if target.path.trim().is_empty() {
        return Err("claude settings path is not configured".to_string());
    }
    let mut base_url = target.base_url.trim().to_string();
    if base_url.is_empty() {
        base_url = codex_bridge_base_url(cfg);
    }
    let existing = match fs::read_to_string(&target.path) {
        Ok(s) => s,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(format!("read {}: {}", target.path, err)),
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
        doc.insert("mcpServers".to_string(), serde_json::Value::Object(servers));
    }

    let out = serde_json::to_string_pretty(&sort_json_keys(&serde_json::Value::Object(doc)))
        .map_err(|e| e.to_string())?;
    backup_and_write(&target.path, format!("{out}\n").as_bytes(), logger)
}

// ---------------------------------------------------------------------------
// WriteDeepAICodeConfig — port of `WriteDeepAICodeConfig` in deepai.go.
// ---------------------------------------------------------------------------

#[allow(dead_code)]
const DEEP_AI_CODE_MODELS_MAX: u64 = 64 << 20;
#[allow(dead_code)]
const DEEP_AI_CODE_AUTH_MAX: u64 = 8 << 20;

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
    let data = match fs::read(path) {
        Ok(d) => d,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(err) => return Err(format!("read {path}: {err}")),
    };
    if !String::from_utf8_lossy(&data).trim().is_empty()
        && let Ok(parsed) = serde_json::from_slice::<serde_json::Value>(&data)
        && let serde_json::Value::Object(map) = parsed
    {
        doc = map;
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
    let data = match fs::read(path) {
        Ok(d) => d,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(err) => return Err(format!("read {path}: {err}")),
    };
    if !String::from_utf8_lossy(&data).trim().is_empty()
        && let Ok(parsed) = serde_json::from_slice::<serde_json::Value>(&data)
        && let serde_json::Value::Object(map) = parsed
    {
        doc = map;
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

fn write_deepai(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let target = &cfg.clients.deepai_code;
    if !target.enabled {
        return Ok(());
    }
    if target.path.trim().is_empty() {
        return Err("deepai-code agent directory is not configured".to_string());
    }
    let agent_dir = crate::paths::clean(&target.path);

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

fn write_goose(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let target = &cfg.clients.goose;
    if !target.enabled || !client_installed(&target.dir, target.only_if_installed) {
        return Ok(());
    }
    if target.dir.trim().is_empty() {
        return Err("goose custom_providers dir is not configured".to_string());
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

fn write_hermes(cfg: &Config, logger: &omega_logging::Logger) -> Result<(), String> {
    let target = &cfg.clients.hermes;
    if !target.enabled || !client_installed(&target.path, target.only_if_installed) {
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
    backup_and_write(&target.path, out.as_bytes(), logger)?;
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
}
