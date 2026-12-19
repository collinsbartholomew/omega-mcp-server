//! The renderer: given a descriptor and the things to write, produce the
//! document.
//!
//! # The MCP registration shape comes from `mcp_key`, not from a client name
//!
//! There is no `match` on a slug anywhere in this file. The registration shape
//! is a row of [`SHAPES`] selected by the descriptor's [`Descriptor::mcp_key`],
//! which the inventory carries as data:
//!
//! | `mcp_key` | container | what a registration looks like |
//! |---|---|---|
//! | `mcpServers` | object member | the 21-member shared cluster: `command`/`args`/`env`, or `url` + `type` |
//! | `context_servers` | object member | Zed's *only* difference from the shared cluster is the key |
//! | `extensions` | sequence | goose: a list of `{name, type, cmd, args, envs}` |
//! | `mcp_servers` | TOML tables | Codex: one `[mcp_servers.<name>]` table per server |
//! | `mcp` | object member | Crush and Kilo Code; the one key whose schema *requires* an explicit `type` |
//! | *(empty)* | none | the client has no file-shaped MCP store; the writer reports it instead of guessing |
//!
//! A client the inventory does not carry cannot reach this file at all: its
//! [`Descriptor`] refuses first ([`crate::writers::descriptor`]). A *new* key
//! appearing in the inventory later means one new row here, not one new writer.
//!
//! # "Any kind of settings"
//!
//! [`Desired::sections`] is the general channel: any top-level name the caller
//! owns, with any JSON value. Providers, models and custom/local entries all
//! travel through it, because which *name* a provider lands under is per-client
//! data the inventory does not carry yet (see
//! [`crate::writers::descriptor::Descriptor::provider_key`]). A setting the
//! target format cannot express is returned in [`Rendered::skipped`] with its
//! reason rather than dropped silently — a report that claims a write and hides
//! half of it is the defect this module exists to avoid.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::writers::descriptor::{ConfigFormat, Descriptor};
// `Transport` lives in `descriptor` and is `pub` there. This module needs it for
// `ServerSpec`, and the client writers import it *through here*, so a private
// `use` made every one of those imports fail with E0603. Re-export it instead of
// hiding it: the type's home stays `descriptor`, and this module is a faithful
// re-export rather than a second definition.
pub use crate::writers::descriptor::Transport;
use crate::writers::merge::{Named, SectionPatch};

/// One MCP server the caller wants registered.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerSpec {
    /// The registration's name, which is also the key it lands under.
    pub name: String,
    /// How the client reaches it. Gated against the descriptor's transport list
    /// before it is rendered.
    pub transport: Transport,
    /// The executable for a stdio server.
    pub command: String,
    /// The arguments for a stdio server.
    pub args: Vec<String>,
    /// The endpoint for an `sse` or `streamable_http` server.
    pub url: Option<String>,
    /// Environment variables for a stdio server, in a stable order.
    pub env: BTreeMap<String, String>,
    /// HTTP headers for a remote server, in a stable order.
    pub headers: BTreeMap<String, String>,
    /// Whether the registration is written disabled.
    pub disabled: bool,
    /// Tools the client must not expose.
    pub disabled_tools: Vec<String>,
    /// The only tools the client may expose.
    pub enabled_tools: Vec<String>,
    /// The registration timeout in seconds, when the client's schema names one.
    pub timeout_seconds: Option<u64>,
    /// Every other key the client's own schema accepts, verbatim. This is how a
    /// per-client field is added without a per-client struct.
    pub extra: Vec<(String, Value)>,
}

/// One top-level section the caller owns, with any value.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionSpec {
    /// The top-level name.
    pub key: String,
    /// The section's value.
    pub value: Value,
}
/// Everything a caller wants written for one client.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Desired {
    /// The MCP servers to register under the descriptor's `mcp_key`.
    pub servers: Vec<ServerSpec>,
    /// Any other section the tool owns in this client's file: providers, model
    /// lists, custom/local plugin and model entries, arbitrary settings.
    pub sections: Vec<SectionSpec>,
    /// The MCP registration names the tool believes it already owns on disk.
    /// A name listed here and absent from `servers` is removed from the MCP
    /// section; a name the operator wrote is never in this list and is never
    /// touched.
    pub owned_mcp_names: Vec<String>,
}

/// One thing the renderer could not express, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// What could not be written.
    pub what: String,
    /// Why not, in the words a report prints.
    pub reason: String,
}

/// What the renderer produced.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rendered {
    /// The sections to hand to [`crate::writers::merge::merge`].
    pub patches: Vec<SectionPatch>,
    /// What could not be expressed, with the reason.
    pub skipped: Vec<Skipped>,
}

/// How a `mcp_key` container holds its registrations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Container {
    /// A JSON/YAML object member keyed by server name.
    Object,
    /// A YAML sequence of registrations.
    Sequence,
    /// One TOML table per registration.
    TomlTables,
}

/// The registration shape one `mcp_key` names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shape {
    /// The key this row answers to, spelled as the inventory spells it.
    key: &'static str,
    /// How registrations are held.
    container: Container,
    /// Spaces per nesting level in the document's own style.
    indent: usize,
    /// Whether the client's schema requires an explicit `type` on every entry.
    requires_type: bool,
    /// The field a stdio registration names its executable by. Goose says `cmd`;
    /// the shared cluster says `command`.
    command_field: &'static str,
    /// The field a stdio registration names its environment by. Goose says
    /// `envs`; the shared cluster says `env`.
    env_field: &'static str,
}

/// The shape table. One row per `mcp_key` the inventory names, which is the
/// whole of the per-client divergence the renderer has to know.
const SHAPES: &[Shape] = &[
    Shape {
        key: "mcpServers",
        container: Container::Object,
        indent: 2,
        requires_type: false,
        command_field: "command",
        env_field: "env",
    },
    Shape {
        key: "context_servers",
        container: Container::Object,
        indent: 2,
        requires_type: false,
        command_field: "command",
        env_field: "env",
    },
    Shape {
        key: "extensions",
        container: Container::Sequence,
        indent: 2,
        requires_type: true,
        command_field: "cmd",
        env_field: "envs",
    },
    Shape {
        key: "mcp_servers",
        container: Container::TomlTables,
        indent: 0,
        requires_type: false,
        command_field: "command",
        env_field: "env",
    },
    Shape {
        key: "mcp",
        container: Container::Object,
        indent: 2,
        requires_type: true,
        command_field: "command",
        env_field: "env",
    },
];

/// The shape the descriptor's `mcp_key` names, or `None` when the client has no
/// file-shaped MCP store.
#[must_use]
pub fn shape_for(mcp_key: &str) -> Option<Shape> {
    let key = mcp_key.trim();
    // `Shape` is `Copy`, so the found reference is copied out rather than the
    // signature lying about what it returns.
    SHAPES.iter().find(|shape| shape.key == key).copied()
}

/// Renders everything the caller asked for into the sections a merge consumes.
#[must_use]
pub fn render(descriptor: &Descriptor, desired: &Desired) -> Rendered {
    let mut out = Rendered::default();

    if !descriptor.mcp_key.trim().is_empty() && !desired.servers.is_empty() {
        match render_mcp(descriptor, desired) {
            Ok(Some(patch)) => out.patches.push(patch),
            Ok(None) => {}
            Err(skipped) => out.skipped.push(skipped),
        }
    }

    for section in &desired.sections {
        match render_section(descriptor, section) {
            Ok(Some(patch)) => out.patches.push(patch),
            Ok(None) => {}
            Err(skipped) => out.skipped.push(skipped),
        }
    }

    out
}

/// Renders the MCP section.
fn render_mcp(descriptor: &Descriptor, desired: &Desired) -> Result<Option<SectionPatch>, Skipped> {
    let Some(shape) = shape_for(&descriptor.mcp_key) else {
        return Err(Skipped {
            what: format!("MCP registrations for {}", descriptor.name),
            reason: format!(
                "the inventory records the MCP key {:?} for {} and no writer knows its shape; nothing was registered",
                descriptor.mcp_key, descriptor.name
            ),
        });
    };

    let mut entries: Vec<Named> = Vec::new();
    for server in &desired.servers {
        if !descriptor.accepts(server.transport) {
            return Err(Skipped {
                what: format!("MCP server {:?} for {}", server.name, descriptor.name),
                reason: format!(
                    "{} accepts {} but not {}; the registration was not written",
                    descriptor.name,
                    descriptor
                        .transports
                        .iter()
                        .map(|t| t.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    server.transport.as_str()
                ),
            });
        }
        entries.push(Named {
            name: server.name.clone(),
            text: render_server(descriptor, &shape, server),
        });
    }

    let owned = owned_names(desired);
    let key = descriptor.mcp_key.trim().to_string();
    let fresh = if entries.is_empty() {
        String::new()
    } else {
        fresh_section(&shape, &key, &entries, &descriptor.format)
    };

    Ok(Some(SectionPatch {
        key,
        owned,
        entries,
        fresh,
        block: None,
    }))
}

/// The names the tool owns in the MCP section: what it writes, plus what the
/// caller says it already owns there.
fn owned_names(desired: &Desired) -> Vec<String> {
    let mut names: Vec<String> = desired.servers.iter().map(|s| s.name.clone()).collect();
    for name in &desired.owned_mcp_names {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    names
}

/// One server's registration, in the shape its `mcp_key` names.
///
/// The returned text is the entry *as it appears among its siblings*: for an
/// object container it is the `"name": value` pair; for a sequence container it
/// is the `- `-led item lines with `name` as a field; for TOML it is the whole
/// `[mcp_key.name]` table. Nothing here adds the surrounding indentation — the
/// caller does, with [`indent_block`].
fn render_server(descriptor: &Descriptor, shape: &Shape, server: &ServerSpec) -> String {
    let mut value = server_value(shape, server);
    if shape.requires_type && !value.contains_key("type") {
        // `insert`, not `value["type"] = …`: serde_json's IndexMut panics when
        // the key is absent, and the guard above makes absent the only case
        // this branch ever sees.
        value.insert(
            "type".to_string(),
            Value::String(server.transport.wire().to_string()),
        );
    }
    match shape.container {
        // `server_value` builds a Map; `pretty` renders a Value. Wrapping here
        // rather than changing `pretty`'s signature keeps the sequence and TOML
        // arms, which also hand it a Value, unchanged.
        Container::Object => match descriptor.format {
            // YAML names its servers with a block mapping, not braces: a JSON
            // object spliced into a YAML file is a parse error, not a
            // registration.
            ConfigFormat::Yaml => format!(
                "{}:\n{}",
                yaml_key_text(&server.name),
                yaml_body(&Value::Object(std::mem::take(&mut value)), 2)
            ),
            _ => format!(
                "{}: {}",
                json_string(&server.name),
                pretty(&Value::Object(value))
            ),
        },
        Container::Sequence => {
            // A sequence item carries its name as a field, so the item is a
            // mapping whose first line is already marked as a list entry.
            let mut lines: Vec<String> = vec![format!(
                "- {}: {}",
                yaml_key_text("name"),
                yaml_scalar(&Value::String(server.name.clone()))
            )];
            let pad = "  ";
            for (key, field) in value.iter() {
                if key == "name" {
                    continue;
                }
                match field {
                    Value::Object(nested) if !nested.is_empty() => {
                        lines.push(format!("{pad}{}:", yaml_key_text(key)));
                        for (inner_key, inner) in nested {
                            lines.push(format!(
                                "{pad}  {}: {}",
                                yaml_key_text(inner_key),
                                yaml_scalar(inner)
                            ));
                        }
                    }
                    Value::Array(items) => {
                        lines.push(format!("{pad}{}:", yaml_key_text(key)));
                        for item in items {
                            lines.push(format!("{pad}  - {}", yaml_scalar(item)));
                        }
                    }
                    other => lines.push(format!(
                        "{pad}{}: {}",
                        yaml_key_text(key),
                        yaml_scalar(other)
                    )),
                }
            }
            lines.join("\n")
        }
        Container::TomlTables => {
            let mut body = String::new();
            body.push_str(&format!(
                "[{}.{}]\n",
                descriptor.mcp_key.trim(),
                server.name
            ));
            for (key, field) in &value {
                push_toml_entry(&mut body, key, field);
            }
            body
        }
    }
}

/// The registration's fields, minus the name and the container wrapper.
fn server_value(shape: &Shape, server: &ServerSpec) -> serde_json::Map<String, Value> {
    let mut value = serde_json::Map::new();
    match server.transport {
        Transport::Stdio => {
            if !server.command.is_empty() {
                value.insert(
                    shape.command_field.to_string(),
                    Value::String(server.command.clone()),
                );
            }
            if !server.args.is_empty() {
                value.insert(
                    "args".to_string(),
                    Value::Array(server.args.iter().cloned().map(Value::String).collect()),
                );
            }
            if !server.env.is_empty() {
                value.insert(
                    shape.env_field.to_string(),
                    Value::Object(
                        server
                            .env
                            .iter()
                            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                            .collect(),
                    ),
                );
            }
        }
        Transport::Sse | Transport::StreamableHttp => {
            if let Some(url) = &server.url {
                value.insert("url".to_string(), Value::String(url.clone()));
            }
            if !server.headers.is_empty() {
                value.insert(
                    "headers".to_string(),
                    Value::Object(
                        server
                            .headers
                            .iter()
                            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                            .collect(),
                    ),
                );
            }
        }
    }
    if server.disabled {
        value.insert("disabled".to_string(), Value::Bool(true));
    }
    if !server.disabled_tools.is_empty() {
        value.insert(
            "disabled_tools".to_string(),
            Value::Array(
                server
                    .disabled_tools
                    .iter()
                    .cloned()
                    .map(Value::String)
                    .collect(),
            ),
        );
    }
    if !server.enabled_tools.is_empty() {
        value.insert(
            "enabled_tools".to_string(),
            Value::Array(
                server
                    .enabled_tools
                    .iter()
                    .cloned()
                    .map(Value::String)
                    .collect(),
            ),
        );
    }
    if let Some(timeout) = server.timeout_seconds {
        value.insert("timeout".to_string(), Value::Number(timeout.into()));
    }
    // The loop variable must not shadow the map being built: binding it to
    // `value` put the `.insert` on the extra's own `Value`, which has no such
    // method, and the operator's extra headers would have been dropped either
    // way. `extra_key`/`extra_value` say what each one is.
    for (extra_key, extra_value) in &server.extra {
        value.insert(extra_key.clone(), extra_value.clone());
    }
    value
}

/// The whole MCP section as it appears in a document that does not exist yet.
///
/// The section's own key sits at column zero and its members at
/// `shape.indent * 2`; the caller shifts the whole block when the section lands
/// somewhere deeper. Keeping the key at zero is what lets the same rendered text
/// serve a fresh document and a merge into an existing one.
fn fresh_section(shape: &Shape, key: &str, entries: &[Named], format: &ConfigFormat) -> String {
    let child = " ".repeat(shape.indent * 2);
    match shape.container {
        Container::Object => match format {
            // YAML names its servers with a block mapping, not braces: a JSON
            // object spliced into a YAML file is a parse error, not a
            // registration.
            ConfigFormat::Yaml => {
                let body = entries
                    .iter()
                    .map(|entry| indent_block(&entry.text, &child))
                    .collect::<Vec<_>>()
                    .join("\n");
                format!("{}:\n{body}", yaml_key_text(key))
            }
            _ => {
                let body = entries
                    .iter()
                    .map(|entry| indent_block(&entry.text, &child))
                    .collect::<Vec<_>>()
                    .join(",\n");
                format!("{}: {{\n{body}\n}}", json_string(key))
            }
        },
        Container::Sequence => {
            let body = entries
                .iter()
                .map(|entry| indent_block(&entry.text, &child))
                .collect::<Vec<_>>()
                .join("\n");
            format!("{}:\n{body}", key)
        }
        Container::TomlTables => entries
            .iter()
            .map(|e| e.text.trim_end())
            .collect::<Vec<_>>()
            .join("\n\n"),
    }
}

/// Prefixes every non-blank line of `text` with `prefix`, which is how a
/// rendered value that spans several lines lands at the right indentation
/// instead of having only its first line moved.
fn indent_block(text: &str, prefix: &str) -> String {
    if prefix.is_empty() {
        return text.to_string();
    }
    text.lines()
        .map(|line| {
            if line.trim().is_empty() {
                String::new()
            } else {
                format!("{prefix}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Renders one arbitrary top-level section.
fn render_section(
    descriptor: &Descriptor,
    section: &SectionSpec,
) -> Result<Option<SectionPatch>, Skipped> {
    if section.key.trim().is_empty() {
        return Err(Skipped {
            what: "an unnamed section".to_string(),
            reason: "a section with no top-level name has nowhere to land".to_string(),
        });
    }
    let owned = vec![section.key.clone()];
    match &descriptor.format {
        ConfigFormat::Json | ConfigFormat::Jsonc => {
            let body = pretty(&section.value);
            Ok(Some(SectionPatch {
                key: section.key.clone(),
                owned: owned.clone(),
                entries: vec![Named {
                    name: section.key.clone(),
                    text: format!("{}: {}", json_string(&section.key), body),
                }],
                fresh: format!("{}: {}", json_string(&section.key), body),
                block: None,
            }))
        }
        ConfigFormat::Yaml => Ok(Some(SectionPatch {
            key: section.key.clone(),
            owned: owned.clone(),
            entries: vec![Named {
                name: section.key.clone(),
                text: format!("{}:\n{}", section.key, yaml_body(&section.value, 2)),
            }],
            fresh: format!("{}:\n{}", section.key, yaml_body(&section.value, 2)),
            block: None,
        })),
        ConfigFormat::Toml => match &section.value {
            Value::Object(map) => Ok(Some(SectionPatch {
                key: section.key.clone(),
                owned,
                entries: vec![Named {
                    name: section.key.clone(),
                    text: toml_table(&section.key, map),
                }],
                fresh: toml_table(&section.key, map),
                block: None,
            })),
            other => Err(Skipped {
                what: format!("section {:?}", section.key),
                reason: format!(
                    "a TOML top-level section is a table, and {} is a {}; the section was not written",
                    descriptor.format.as_str(),
                    toml_kind(other)
                ),
            }),
        },
        ConfigFormat::ShellRc => Err(Skipped {
            what: format!("section {:?}", section.key),
            reason: "a shell rc carries exports, not sections; the block writer owns that file"
                .to_string(),
        }),
        ConfigFormat::Unsupported(name) => Err(Skipped {
            what: format!("section {:?}", section.key),
            reason: format!("the {} format has no writer", name),
        }),
    }
}

/// A one-word description of a JSON value's kind, for a refusal message.
fn toml_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "table",
    }
}

/// Renders a TOML table and its sub-tables.
fn toml_table(key: &str, map: &serde_json::Map<String, Value>) -> String {
    let mut out = String::new();
    out.push_str(&format!("[{key}]\n"));
    let mut subtables: Vec<&String> = Vec::new();
    for (name, value) in map {
        match value {
            Value::Object(inner) => subtables.push(name),
            other => push_toml_entry(&mut out, name, other),
        }
    }
    out = out.trim_end().to_string();
    out.push('\n');
    for name in subtables {
        if let Some(Value::Object(inner)) = map.get(name) {
            out.push('\n');
            out.push_str(&toml_table(&format!("{key}.{name}"), inner));
        }
    }
    out
}

/// Writes one `key = value` line, skipping a null.
fn push_toml_entry(out: &mut String, key: &str, value: &Value) {
    if value.is_null() {
        return;
    }
    out.push_str(&format!("{key} = {}\n", toml_value(value)));
}

/// Renders a value in TOML syntax.
fn toml_value(value: &Value) -> String {
    match value {
        Value::Null => "''".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => json_string(s),
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(toml_value).collect();
            format!("[{}]", inner.join(", "))
        }
        Value::Object(map) => {
            let inner: Vec<String> = map
                .iter()
                .map(|(k, v)| format!("{} = {}", toml_key(k), toml_value(v)))
                .collect();
            format!("{{ {}}}", inner.join(", "))
        }
    }
}

/// A TOML bare key where the characters allow one, quoted otherwise.
fn toml_key(key: &str) -> String {
    if !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        key.to_string()
    } else {
        json_string(key)
    }
}

/// A JSON string literal, which is also valid YAML and JSONC quoting.
fn json_string(value: &str) -> String {
    serde_json::Value::String(value.to_string()).to_string()
}

/// Pretty JSON at two spaces, which is what the JSON and JSONC writers emit.
fn pretty(value: &Value) -> String {
    match serde_json::to_string_pretty(value) {
        Ok(text) => text,
        Err(_) => "null".to_string(),
    }
}

/// A YAML block body for a value, indented by `indent` spaces.
fn yaml_body(value: &Value, indent: usize) -> String {
    let pad = " ".repeat(indent);
    match value {
        Value::Object(map) if !map.is_empty() => {
            let mut out = String::new();
            for (key, inner) in map {
                match inner {
                    Value::Object(nested) if !nested.is_empty() => {
                        out.push_str(&pad);
                        out.push_str(&yaml_key_text(key));
                        out.push_str(":\n");
                        out.push_str(&yaml_body(inner, indent + 2));
                    }
                    Value::Array(items) if !items.is_empty() => {
                        out.push_str(&pad);
                        out.push_str(&yaml_key_text(key));
                        out.push_str(":\n");
                        for item in items {
                            out.push_str(&pad);
                            out.push_str("- ");
                            out.push_str(&yaml_scalar(item));
                            out.push('\n');
                        }
                    }
                    other => {
                        out.push_str(&pad);
                        out.push_str(&yaml_key_text(key));
                        out.push_str(": ");
                        out.push_str(&yaml_scalar(other));
                        out.push('\n');
                    }
                }
            }
            out.trim_end().to_string()
        }
        _ => yaml_scalar(value),
    }
}

/// The key part of a YAML mapping entry, quoted when YAML would misread it.
fn yaml_key_text(key: &str) -> String {
    if key.is_empty() {
        return "\"\"".to_string();
    }
    if key
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
        && !looks_like_yaml_scalar(key)
    {
        key.to_string()
    } else {
        json_string(key)
    }
}

/// A YAML scalar, quoted when a bare one would be read as something else.
fn yaml_scalar(value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => {
            if looks_like_yaml_scalar(s) {
                json_string(s)
            } else {
                s.clone()
            }
        }
        other => json_string(&other.to_string()),
    }
}

/// Whether a bare YAML scalar would be misread as a bool, a number, a null or a
/// reference rather than as the string it is.
fn looks_like_yaml_scalar(text: &str) -> bool {
    if text.is_empty() {
        return true;
    }
    matches!(
        text.trim().to_ascii_lowercase().as_str(),
        "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "~"
    ) || text.parse::<f64>().is_ok()
        || text.starts_with([
            '*', '&', '!', '|', '>', '{', '[', '#', '\'', '"', '%', '@', '`',
        ])
        || text.contains(": ")
        || text.contains(" #")
        || text.ends_with(':')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::descriptor::{ConfigFormat, McpVerdict, Platform, ProjectTrust};

    fn descriptor(mcp_key: &str, format: ConfigFormat) -> Descriptor {
        Descriptor {
            slug: "example".to_string(),
            name: "Example".to_string(),
            enabled: true,
            path: "/tmp/example.json".to_string(),
            raw_path: "~/.example".to_string(),
            format,
            mcp_key: mcp_key.to_string(),
            mcp_verdict: McpVerdict::File,
            file_installable: true,
            transports: vec![Transport::Stdio, Transport::Sse, Transport::StreamableHttp],
            project_path: String::new(),
            only_if_installed: false,
            rotation: "bridge".to_string(),
            notes: String::new(),
            project_trust: ProjectTrust::Required,
            provider_key: None,
            model_key: None,
            refusal: None,
        }
    }

    fn stdio(name: &str) -> ServerSpec {
        ServerSpec {
            name: name.to_string(),
            transport: Transport::Stdio,
            command: "/usr/bin/omega-auto-services".to_string(),
            args: vec!["bridge".to_string(), "mcp".to_string()],
            env: BTreeMap::from([("OMEGA_SETTINGS_FILE".to_string(), "/tmp/s.json".to_string())]),
            ..Default::default()
        }
    }

    #[test]
    fn the_shape_comes_from_the_key_not_from_the_client_name() {
        // Both sides are the owned shape: `shape_for` copies out of the table,
        // and the assertion compares like with like rather than an owned value
        // against a reference.
        assert_eq!(
            shape_for("mcpServers"),
            SHAPES.iter().find(|s| s.key == "mcpServers").copied()
        );
        assert_eq!(
            shape_for("context_servers").map(|s| s.container),
            Some(Container::Object)
        );
        assert_eq!(
            shape_for("extensions").map(|s| s.container),
            Some(Container::Sequence)
        );
        assert_eq!(
            shape_for("mcp_servers").map(|s| s.container),
            Some(Container::TomlTables)
        );
        assert_eq!(shape_for("mcp").map(|s| s.requires_type), Some(true));
        assert!(shape_for("").is_none(), "no key means no file-shaped store");
        assert!(shape_for("something-new").is_none());
    }

    #[test]
    fn a_registration_lands_under_the_descriptors_own_key() {
        for key in ["mcpServers", "context_servers", "mcp"] {
            let rendered = render(
                &descriptor(key, ConfigFormat::Json),
                &Desired {
                    servers: vec![stdio("omega")],
                    ..Default::default()
                },
            );
            let patch = &rendered.patches[0];
            assert_eq!(patch.key, key, "the section is the descriptor's own key");
            assert!(
                patch.entries[0].text.starts_with("\"omega\""),
                "{}",
                patch.entries[0].text
            );
        }
    }

    #[test]
    fn the_mcp_key_is_the_only_thing_that_differs_between_those_three() {
        let a = render(
            &descriptor("mcpServers", ConfigFormat::Json),
            &Desired {
                servers: vec![stdio("omega")],
                ..Default::default()
            },
        );
        let b = render(
            &descriptor("context_servers", ConfigFormat::Json),
            &Desired {
                servers: vec![stdio("omega")],
                ..Default::default()
            },
        );
        // Zed's only difference is the key, so the entry body is identical.
        assert_eq!(a.patches[0].entries[0].text, b.patches[0].entries[0].text);
        assert_eq!(
            a.patches[0].fresh.replace("mcpServers", "context_servers"),
            b.patches[0].fresh,
            "the section text is the same once the key is spelled the client's own way"
        );
    }

    #[test]
    fn a_key_that_requires_a_type_gets_one_and_a_key_that_does_not_stays_clean() {
        let crush = render(
            &descriptor("mcp", ConfigFormat::Json),
            &Desired {
                servers: vec![stdio("omega")],
                ..Default::default()
            },
        );
        assert!(
            crush.patches[0].entries[0]
                .text
                .contains("\"type\": \"stdio\"")
        );

        let shared = render(
            &descriptor("mcpServers", ConfigFormat::Json),
            &Desired {
                servers: vec![stdio("omega")],
                ..Default::default()
            },
        );
        assert!(!shared.patches[0].entries[0].text.contains("\"type\""));
    }

    #[test]
    fn goose_gets_a_sequence_with_its_own_field_names() {
        let rendered = render(
            &descriptor("extensions", ConfigFormat::Yaml),
            &Desired {
                servers: vec![stdio("omega")],
                ..Default::default()
            },
        );
        let text = &rendered.patches[0].fresh;
        assert!(text.starts_with("extensions:\n"), "{text}");
        assert!(text.contains("  - name: omega"), "{text}");
        assert!(text.contains("  type: stdio"), "{text}");
        assert!(
            text.contains("  cmd: "),
            "goose names the executable `cmd`: {text}"
        );
        assert!(
            text.contains("  envs:"),
            "goose names the environment `envs`: {text}"
        );
        assert!(!text.contains("command:"), "{text}");
        assert!(!text.contains(": envs2"), "{text}");
    }

    #[test]
    fn codex_gets_one_toml_table_per_server() {
        let rendered = render(
            &descriptor("mcp_servers", ConfigFormat::Toml),
            &Desired {
                servers: vec![stdio("omega")],
                ..Default::default()
            },
        );
        let text = &rendered.patches[0].fresh;
        assert!(text.starts_with("[mcp_servers.omega]"), "{text}");
        assert!(text.contains("command = "), "{text}");
        assert!(text.contains("args = [\"bridge\", \"mcp\"]"), "{text}");
        assert!(text.contains("env = { "), "{text}");
    }

    #[test]
    fn a_transport_the_client_does_not_accept_is_reported_not_written() {
        let mut d = descriptor("mcpServers", ConfigFormat::Json);
        d.transports = vec![Transport::Stdio];
        let mut server = stdio("remote");
        server.transport = Transport::Sse;
        server.url = Some("https://example.test/mcp".to_string());
        let rendered = render(
            &d,
            &Desired {
                servers: vec![server],
                ..Default::default()
            },
        );
        assert!(rendered.patches.is_empty());
        assert_eq!(rendered.skipped.len(), 1);
        assert!(
            rendered.skipped[0].reason.contains("sse"),
            "{:?}",
            rendered.skipped[0]
        );
    }

    #[test]
    fn a_key_no_writer_knows_is_reported_rather_than_guessed() {
        let rendered = render(
            &descriptor("someNewKey", ConfigFormat::Json),
            &Desired {
                servers: vec![stdio("omega")],
                ..Default::default()
            },
        );
        assert!(rendered.patches.is_empty());
        assert!(rendered.skipped[0].reason.contains("someNewKey"));
    }

    #[test]
    fn an_arbitrary_section_travels_in_every_mergeable_format() {
        let value = serde_json::json!({
            "providers": { "omega": { "base_url": "https://example.test/v1" } },
            "models": ["gpt-6", "deepseek-v4"]
        });
        let desired = Desired {
            sections: vec![SectionSpec {
                key: "$providers".to_string(),
                value: value.clone(),
            }],
            ..Default::default()
        };

        let json = render(&descriptor("$x", ConfigFormat::Json), &desired);
        assert_eq!(json.patches[0].key, "$providers");
        assert!(
            json.patches[0].entries[0]
                .text
                .starts_with("\"$providers\": {")
        );

        let yaml = render(&descriptor("$x", ConfigFormat::Yaml), &desired);
        assert!(yaml.patches[0].fresh.starts_with("$providers:\n"));
        assert!(yaml.patches[0].fresh.contains("  omega:"));

        let toml = render(&descriptor("x", ConfigFormat::Toml), &desired);
        assert!(toml.patches[0].fresh.starts_with("[$providers]\n"));
        assert!(
            toml.patches[0].fresh.contains(".providers]"),
            "{}",
            toml.patches[0].fresh
        );

        // A scalar is not a TOML table, so it is reported instead of written.
        let scalar = Desired {
            sections: vec![SectionSpec {
                key: "model".to_string(),
                value: Value::String("gpt-6".to_string()),
            }],
            ..Default::default()
        };
        let refused = render(&descriptor("x", ConfigFormat::Toml), &scalar);
        assert!(refused.patches.is_empty());
        assert!(refused.skipped[0].reason.contains("string"));
    }

    #[test]
    fn owned_names_are_what_the_tool_writes_plus_what_it_believes_it_owns() {
        let desired = Desired {
            servers: vec![stdio("omega")],
            owned_mcp_names: vec!["omega".to_string(), "stale".to_string()],
            ..Default::default()
        };
        let rendered = render(&descriptor("mcpServers", ConfigFormat::Json), &desired);
        let mut owned = rendered.patches[0].owned.clone();
        owned.sort();
        assert_eq!(owned, vec!["omega".to_string(), "stale".to_string()]);
    }

    #[test]
    fn yaml_scalars_that_would_be_misread_are_quoted() {
        assert_eq!(yaml_scalar(&Value::String("true".to_string())), "\"true\"");
        assert_eq!(yaml_scalar(&Value::String("1234".to_string())), "\"1234\"");
        assert_eq!(
            yaml_scalar(&Value::String("https://example.test".to_string())),
            "https://example.test"
        );
        assert_eq!(yaml_scalar(&Value::Bool(true)), "true");
        assert_eq!(yaml_key_text("mcpServers"), "mcpServers");
        assert_eq!(yaml_key_text("a key"), "\"a key\"");
    }
}
