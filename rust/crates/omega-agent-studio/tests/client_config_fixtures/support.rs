//! Shared harness for the client-config fixture tests.
//!
//! Four pieces:
//!
//! 1. **Fixture access** — [`fixture`] resolves `rust/configs/fixtures/<client>/<file>`
//!    from `CARGO_MANIFEST_DIR`, so the tests run from any working directory.
//! 2. **The operator's inventory as a contract** — [`inventory`] parses the
//!    client table in `rust/configs/software.40.md`. Every client's Linux path
//!    and format are asserted against it, so a fixture that drifts from the
//!    inventory fails here rather than quietly disagreeing with the docs.
//! 3. **A JSON Schema subset validator** — [`validate`]. It implements the
//!    keywords the vendored schemas actually use and *fails* on a keyword it
//!    does not implement, so a fixture can never pass by being unvalidated.
//!    `format` is treated as an annotation, which is the JSON Schema default.
//! 4. **A TOML reader for the subset the writers emit** — [`toml`]. It parses
//!    tables, dotted table headers, strings, booleans, integers and string
//!    arrays, and refuses anything else rather than guessing.

use std::path::{Path, PathBuf};

use omega_agent_studio::config::Config;
use serde_json::Value;

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// The `rust/configs/fixtures` directory, found by walking up from the crate.
pub fn fixtures_root() -> PathBuf {
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        let candidate = dir.join("configs").join("fixtures");
        if candidate.is_dir() {
            return candidate;
        }
        if !dir.pop() {
            panic!(
                "rust/configs/fixtures not found above {}",
                env!("CARGO_MANIFEST_DIR")
            );
        }
    }
}

/// One vendored fixture file, read as text.
pub fn fixture(client: &str, file: &str) -> String {
    let path = fixtures_root().join(client).join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "cannot read fixture {path:?}: {error}\nvendored under {}/",
            fixtures_root().join(client).display()
        )
    })
}

/// One vendored JSON fixture, parsed. Panics with the file named if it is not
/// JSON, which is what an *invalid* fixture is for.
pub fn fixture_json(client: &str, file: &str) -> Value {
    let text = fixture(client, file);
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("{client}/{file} is not JSON: {error}"))
}

/// The path of a fixture file without reading it, for tests that write the
/// fixture into a temp tree first.
pub fn fixture_path(client: &str, file: &str) -> PathBuf {
    fixtures_root().join(client).join(file)
}

/// Asserts the three fixture files a client must have exist. A client whose
/// sources were not reachable still carries fixtures: the schema file is then a
/// documented-shape file rather than a vendored upstream one, and its README
/// says so.
pub fn assert_fixture_set(client: &str, schema: &str, valid: &str, invalid: &str) {
    for file in [schema, valid, invalid] {
        let path = fixture_path(client, file);
        assert!(
            path.is_file(),
            "{client} is missing its fixture {file:?} under {}",
            fixtures_root().join(client).display()
        );
        let text = std::fs::read_to_string(&path).expect("read fixture");
        assert!(
            !text.trim().is_empty(),
            "{client}/{file} is an empty fixture"
        );
    }
    assert!(
        fixtures_root().join(client).join("README.md").is_file(),
        "{client} has no README recording where its fixtures came from"
    );
}

// ---------------------------------------------------------------------------
// The operator's inventory
// ---------------------------------------------------------------------------

/// One row of the client table in `software.40.md`.
#[derive(Clone, Debug)]
pub struct InventoryRow {
    pub number: String,
    pub name: String,
    pub linux_path: String,
    pub darwin_path: String,
    pub windows_path: String,
    pub format: String,
    pub schema_doc_url: String,
    pub has_providers_section: String,
    pub source_repo: String,
    pub license: String,
}

/// The table row `software.40.md` records for a client, matched on the name
/// column. Panics when the client is not in the inventory: a test then fails
/// loudly instead of asserting against a guess.
pub fn inventory(name: &str) -> InventoryRow {
    let text = std::fs::read_to_string(inventory_path()).expect("read software.40.md");
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            continue;
        }
        // A cell may carry an escaped pipe (`kilo.json\|kilo.jsonc`), so the
        // escapes are held out of the split and restored afterwards.
        let escaped = trimmed.replace("\\|", "\u{1}");
        let cells: Vec<String> = escaped
            .trim_matches('|')
            .split('|')
            .map(|cell| cell.trim().replace("\u{1}", "|"))
            .collect();
        if cells.len() < 10 || cells[1] != name {
            continue;
        }
        return InventoryRow {
            number: cells[0].clone(),
            name: cells[1].clone(),
            linux_path: cells[2].clone(),
            darwin_path: cells[3].clone(),
            windows_path: cells[4].clone(),
            format: cells[5].clone(),
            schema_doc_url: cells[6].clone(),
            has_providers_section: cells[7].clone(),
            source_repo: cells[8].clone(),
            license: cells[9].clone(),
        };
    }
    panic!("no inventory row for client {name:?} in software.40.md");
}

fn inventory_path() -> PathBuf {
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        let candidate = dir.join("configs").join("software.40.md");
        if candidate.is_file() {
            return candidate;
        }
        if !dir.pop() {
            panic!("configs/software.40.md not found above CARGO_MANIFEST_DIR");
        }
    }
}

/// Expands a documented `~/...` path against a fake home, the way a Linux
/// client resolves it.
pub fn expand_home(path: &str, home: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else if path == "~" {
        home.to_string()
    } else {
        path.to_string()
    }
}

/// The leading path token of an inventory cell. Several cells carry an
/// annotation after the path ("~/.config/crush/crushrc (+ crush.json
/// sibling)"), so a test asserts against the path itself rather than against
/// prose.
pub fn first_path_token(cell: &str) -> String {
    let trimmed = cell.trim();
    if trimmed.starts_with("~/") || trimmed.starts_with('/') {
        return trimmed
            .split_whitespace()
            .next()
            .unwrap_or(trimmed)
            .trim_end_matches(',')
            .trim_end_matches('/')
            .to_string();
    }
    trimmed.to_string()
}

// ---------------------------------------------------------------------------
// JSON Schema subset validation
// ---------------------------------------------------------------------------

/// Validates `instance` against `schema`, returning every problem found.
///
/// The supported keywords are the ones the vendored fixtures use. Anything else
/// is reported as unsupported so a future fixture cannot pass unvalidated.
pub fn validate(schema: &Value, instance: &Value) -> Result<(), Vec<String>> {
    let mut problems = Vec::new();
    validate_node(schema, instance, "", &mut problems);
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

fn validate_node(schema: &Value, instance: &Value, path: &str, problems: &mut Vec<String>) {
    let Some(object) = schema.as_object() else {
        problems.push(format!("{path}: schema is not an object"));
        return;
    };
    for (keyword, value) in object {
        match keyword.as_str() {
            // Reference keywords, resolved against the same document.
            "$ref" => {
                let target = resolve_ref(value.as_str().unwrap_or_default(), instance);
                let target = target.unwrap_or_else(|| {
                    panic!("unresolvable $ref {} in the vendored schema", value)
                });
                validate_node(&target, instance, path, problems);
            }
            "$defs" | "definitions" => {}
            // A document's own metadata.
            "$schema" | "$id" | "$comment" | "id" => {}
            // Assertions.
            "type" => check_type(value, instance, path, problems),
            "enum" => {
                let allowed = value.as_array().cloned().unwrap_or_default();
                if !allowed.iter().any(| candidate | candidate == instance) {
                    problems.push(format!(
                        "{path}: {instance} is not one of {}",
                        render(&allowed)
                    ));
                }
            }
            "const" => {
                if value != instance {
                    problems.push(format!("{path}: {instance} != const {}", render(&[value.clone()])));
                }
            }
            "minimum" => {
                if let (Some(bound), Some(number)) = (value.as_f64(), instance.as_f64())
                    && number < bound
                {
                    problems.push(format!("{path}: {number} is below the minimum {bound}"));
                }
            }
            "minLength" => {
                if let (Some(bound), Some(text)) = (value.as_u64(), instance.as_str())
                    && (text.chars().count() as u64) < bound
                {
                    problems.push(format!("{path}: {text:?} is shorter than {bound} characters"));
                }
            }
            "maxLength" => {
                if let (Some(bound), Some(text)) = (value.as_u64(), instance.as_str())
                    && (text.chars().count() as u64) > bound
                {
                    problems.push(format!("{path}: {text:?} is longer than {bound} characters"));
                }
            }
            "properties" => {
                let (Some(properties), Some(instance_object)) =
                    (value.as_object(), instance.as_object())
                else {
                    continue;
                };
                for (name, sub_schema) in properties {
                    if let Some(child) = instance_object.get(name) {
                        validate_node(
                            sub_schema,
                            child,
                            &join_path(path, name),
                            problems,
                        );
                    }
                }
            }
            "required" => {
                if let Some(instance_object) = instance.as_object() {
                    for name in value.as_array().cloned().unwrap_or_default() {
                        let name = name.as_str().unwrap_or_default().to_string();
                        if !instance_object.contains_key(&name) {
                            problems.push(format!("{}: missing required key {name:?}", path));
                        }
                    }
                }
            }
            "items" => {
                if let Some(items) = instance.as_array() {
                    for (index, item) in items.iter().enumerate() {
                        validate_node(value, item, &format!("{path}[{index}]"), problems);
                    }
                }
            }
            "additionalProperties" => {
                let Some(instance_object) = instance.as_object() else {
                    continue;
                };
                let declared: Vec<String> = object
                    .get("properties")
                    .and_then(|p| p.as_object())
                    .map(|props| props.keys().cloned().collect())
                    .unwrap_or_default();
                let patterns = object
                    .get("patternProperties")
                    .and_then(|p| p.as_object())
                    .cloned()
                    .unwrap_or_default();
                for (name, child) in instance_object {
                    if declared.contains(name) {
                        continue;
                    }
                    if patterns.keys().any(|pattern| glob_match(pattern, name)) {
                        continue;
                    }
                    match value {
                        Value::Bool(false) => problems.push(format!(
                            "{path}: key {name:?} is not permitted (additionalProperties: false)"
                        )),
                        Value::Bool(true) => {}
                        sub_schema => validate_node(
                            sub_schema,
                            child,
                            &join_path(path, name),
                            problems,
                        ),
                    }
                }
            }
            "patternProperties" => {
                let Some(instance_object) = instance.as_object() else {
                    continue;
                };
                let Some(patterns) = value.as_object() else {
                    continue;
                };
                for (pattern, sub_schema) in patterns {
                    for (name, child) in instance_object {
                        if glob_match(pattern, name) {
                            validate_node(sub_schema, child, &join_path(path, name), problems);
                        }
                    }
                }
            }
            "allOf" => {
                for sub in value.as_array().cloned().unwrap_or_default() {
                    validate_node(&sub, instance, path, problems);
                }
            }
            "anyOf" => {
                let sub_schemas = value.as_array().cloned().unwrap_or_default();
                let mut matched = false;
                let mut reasons = Vec::new();
                for sub in &sub_schemas {
                    match validate(sub, instance) {
                        Ok(()) => {
                            matched = true;
                            break;
                        }
                        Err(problems) => reasons.extend(problems),
                    }
                }
                if !matched {
                    problems.push(format!("{path}: no anyOf branch matched: {reasons:?}"));
                }
            }
            "oneOf" => {
                let sub_schemas = value.as_array().cloned().unwrap_or_default();
                let matches = sub_schemas
                    .iter()
                    .filter(|sub| validate(sub, instance).is_ok())
                    .count();
                if matches != 1 {
                    problems.push(format!(
                        "{path}: {matches} oneOf branches matched, want exactly one"
                    ));
                }
            }
            // Annotations, not assertions.
            "title" | "description" | "markdownDescription" | "default" | "examples"
            | "deprecated" | "format" => {}
            other if other.starts_with("x-") => {}
            other => problems.push(format!(
                "{path}: the vendored schema uses keyword {other:?}, which this validator does not implement"
            )),
        }
    }
}

fn check_type(expected: &Value, instance: &Value, path: &str, problems: &mut Vec<String>) {
    let matches = |name: &str| -> bool {
        match name {
            "object" => instance.is_object(),
            "array" => instance.is_array(),
            "string" => instance.is_string(),
            "boolean" => instance.is_boolean(),
            "null" => instance.is_null(),
            "integer" => instance.as_i64().is_some() || instance.as_u64().is_some(),
            "number" => instance.is_number(),
            other => panic!("unknown JSON Schema type {other:?} in the vendored schema"),
        }
    };
    let names: Vec<String> = match expected {
        Value::String(name) => vec![name.clone()],
        Value::Array(names) => names
            .iter()
            .map(|name| name.as_str().unwrap_or_default().to_string())
            .collect(),
        other => panic!("type is neither a string nor a list: {other}"),
    };
    if !names.iter().any(|name| matches(name)) {
        problems.push(format!(
            "{path}: {instance} is not of type {}",
            names.join(" | ")
        ));
    }
}

/// Resolves a local `#/...` reference. The root document is not available here,
/// so the caller passes it in through the instance's own document — instead,
/// references are resolved against a thread-local copy of the root schema set
/// by [`validate_with_root`].
fn resolve_ref(reference: &str, _instance: &Value) -> Option<Value> {
    ROOT_SCHEMA.with(|cell| {
        let root = cell.borrow();
        let root = root.as_ref()?;
        resolve_pointer(root, reference)
    })
}

thread_local! {
    static ROOT_SCHEMA: std::cell::RefCell<Option<Value>> = const { std::cell::RefCell::new(None) };
}

/// Validates with the root document available for `$ref` resolution.
pub fn validate_with_root(root: &Value, instance: &Value) -> Result<(), Vec<String>> {
    ROOT_SCHEMA.with(|cell| *cell.borrow_mut() = Some(root.clone()));
    let result = validate(root, instance);
    ROOT_SCHEMA.with(|cell| *cell.borrow_mut() = None);
    result
}

fn resolve_pointer(root: &Value, reference: &str) -> Option<Value> {
    let pointer = reference.strip_prefix("#")?;
    if pointer.is_empty() {
        return Some(root.clone());
    }
    let mut current = root.clone();
    for segment in pointer.trim_start_matches('/').split('/') {
        let segment = segment.replace("~1", "/").replace("~0", "~");
        current = current.get(&segment)?.clone();
    }
    Some(current)
}

fn join_path(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

fn render(values: &[Value]) -> String {
    let joined: Vec<String> = values.iter().map(|value| value.to_string()).collect();
    format!("[{}]", joined.join(", "))
}

/// A deliberately small glob matcher, for the `*` wildcards in `patternProperties`.
fn glob_match(pattern: &str, text: &str) -> bool {
    if let Some(prefix) = pattern.strip_suffix('*') {
        return text.starts_with(prefix);
    }
    if let Some(suffix) = pattern.strip_prefix('*') {
        return text.ends_with(suffix);
    }
    pattern == text
}

// ---------------------------------------------------------------------------
// A TOML reader for the subset the writers emit
// ---------------------------------------------------------------------------

/// Parses the TOML subset the port's writers emit: comments, `[table]` and
/// `[dotted.table]` headers, string / boolean / integer values and string
/// arrays. Anything else is refused, so a writer that starts emitting an exotic
/// value fails the test instead of silently parsing wrong.
pub mod toml {
    use serde_json::{Map, Value};

    pub fn parse(text: &str) -> Result<Value, String> {
        let mut root = Map::new();
        // The table current keys belong to, as a path of segments.
        let mut table: Vec<String> = Vec::new();
        for (index, raw_line) in text.lines().enumerate() {
            let line = strip_comment(raw_line).trim().to_string();
            if line.is_empty() {
                continue;
            }
            if let Some(header) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                let header = header.trim();
                if header.is_empty() {
                    return Err(format!("line {}: an empty table header", index + 1));
                }
                table = header
                    .split('.')
                    .map(|segment| segment.trim().to_string())
                    .collect();
                ensure_table(&mut root, &table)?;
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(format!(
                    "line {}: not a key = value line: {line}",
                    index + 1
                ));
            };
            let key = key.trim().to_string();
            if key.is_empty() {
                return Err(format!("line {}: a key with no name", index + 1));
            }
            let value = parse_value(value.trim())
                .map_err(|error| format!("line {}: {error}", index + 1))?;
            insert_key(&mut root, &table, key, value)?;
        }
        Ok(Value::Object(root))
    }

    fn strip_comment(line: &str) -> &str {
        // A `#` inside a quoted string is not a comment; the writers never emit
        // one, and a stray `#` inside a value is refused by the value parser.
        match line.find('#') {
            Some(index) => &line[..index],
            None => line,
        }
    }

    fn ensure_table(root: &mut Map<String, Value>, table: &[String]) -> Result<(), String> {
        let mut current = root;
        for segment in table {
            let entry = current
                .entry(segment.clone())
                .or_insert_with(|| Value::Object(Map::new()));
            if !entry.is_object() {
                return Err(format!("{segment} is already a value, not a table"));
            }
            current = entry.as_object_mut().expect("just checked");
        }
        Ok(())
    }

    fn insert_key(
        root: &mut Map<String, Value>,
        table: &[String],
        key: String,
        value: Value,
    ) -> Result<(), String> {
        let target = ensure_table_path(root, table)?;
        target.insert(key, value);
        Ok(())
    }

    fn ensure_table_path<'a>(
        root: &'a mut Map<String, Value>,
        table: &[String],
    ) -> Result<&'a mut Map<String, Value>, String> {
        let mut current = root;
        for segment in table {
            let entry = current
                .entry(segment.clone())
                .or_insert_with(|| Value::Object(Map::new()));
            if !entry.is_object() {
                return Err(format!("{segment} is already a value, not a table"));
            }
            current = entry.as_object_mut().expect("just checked");
        }
        Ok(current)
    }

    fn parse_value(text: &str) -> Result<Value, String> {
        if text.is_empty() {
            return Err("a value with no text".to_string());
        }
        if let Some(body) = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
            return Ok(Value::String(unescape(body)?));
        }
        if let Some(body) = text.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')) {
            // A literal string carries no escapes.
            if body.contains('\'') {
                return Err(format!("unterminated literal string {text}"));
            }
            return Ok(Value::String(body.to_string()));
        }
        if text == "true" {
            return Ok(Value::Bool(true));
        }
        if text == "false" {
            return Ok(Value::Bool(false));
        }
        if let Ok(number) = text.parse::<i64>() {
            return Ok(Value::from(number));
        }
        if let Some(body) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            let body = body.trim();
            if body.is_empty() {
                return Ok(Value::Array(Vec::new()));
            }
            let mut items = Vec::new();
            for item in split_array(body)? {
                items.push(parse_value(item.trim())?);
            }
            return Ok(Value::Array(items));
        }
        Err(format!("unsupported TOML value {text:?}"))
    }

    fn split_array(body: &str) -> Result<Vec<&str>, String> {
        let mut items = Vec::new();
        let mut depth = 0usize;
        let mut in_string = false;
        let mut string_delimiter = '"';
        let mut start = 0usize;
        for (index, character) in body.char_indices() {
            if in_string {
                if character == string_delimiter {
                    in_string = false;
                }
                continue;
            }
            match character {
                '"' | '\'' => {
                    in_string = true;
                    string_delimiter = character;
                }
                '[' => depth += 1,
                ']' => {
                    depth = depth
                        .checked_sub(1)
                        .ok_or_else(|| format!("unbalanced brackets in {body}"))?;
                }
                ',' if depth == 0 => {
                    items.push(&body[start..index]);
                    start = index + 1;
                }
                _ => {}
            }
        }
        if in_string {
            return Err(format!("unterminated string in [{body}]"));
        }
        items.push(&body[start..]);
        Ok(items)
    }

    fn unescape(body: &str) -> Result<String, String> {
        let mut out = String::with_capacity(body.len());
        let mut characters = body.chars();
        while let Some(character) = characters.next() {
            if character != '\\' {
                out.push(character);
                continue;
            }
            match characters.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => {
                    return Err(format!("unsupported escape \\{other} in {body:?}"));
                }
                None => return Err("a string ends in a backslash".to_string()),
            }
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Environment mutation, serialised
// ---------------------------------------------------------------------------

/// Sets environment variables for the duration of a test and restores the
/// previous values afterwards. Every mutation in this test binary goes through
/// one, and the lock a guard holds serialises them, so a parallel test never
/// observes another test's environment.
pub struct EnvGuard {
    /// Held for the guard's whole lifetime: while one test has redirected an
    /// environment variable, no other test in this binary may observe or
    /// clobber it.
    _lock: std::sync::MutexGuard<'static, ()>,
    previous: Vec<(String, Option<String>)>,
}

static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl EnvGuard {
    pub fn new(variables: &[(&str, &str)]) -> Self {
        let lock = ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut previous = Vec::new();
        for (name, _) in variables {
            previous.push((name.to_string(), std::env::var(name).ok()));
        }
        for (name, value) in variables {
            // SAFETY: the lock is held by this guard until it is dropped, so
            // every environment mutation in this binary is serialised, and the
            // previous values are restored by `Drop`.
            unsafe { std::env::set_var(name, value) };
        }
        EnvGuard {
            _lock: lock,
            previous,
        }
    }

    /// Redirects one more variable, recording what it was before so the drop
    /// restores it. Used where a test proves both the default resolution and
    /// the client's own override without two guards fighting over one lock.
    pub fn redirect(&mut self, name: &str, value: &str) {
        self.previous
            .push((name.to_string(), std::env::var(name).ok()));
        // SAFETY: as in `new`; the lock is held by this guard.
        unsafe { std::env::set_var(name, value) };
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (name, value) in &self.previous {
            match value {
                Some(value) => unsafe { std::env::set_var(name, value) },
                None => unsafe { std::env::remove_var(name) },
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The port's writers, driven through their public registry
// ---------------------------------------------------------------------------

/// Runs one named writer from `omega_agent_studio::clients::client_writers()`.
/// Panics when the port has no writer by that name, which is how a missing
/// writer is reported rather than skipped.
pub fn run_writer(name: &str, cfg: &Config) -> Result<(), String> {
    let registry = omega_agent_studio::clients::client_writers();
    let writer = registry
        .writers
        .iter()
        .find(|writer| writer.name == name)
        .unwrap_or_else(|| panic!("the port has no writer named {name:?}"));
    (writer.write)(cfg, &silent_logger())
}

/// The names of every writer the port ships, in registry order.
pub fn writer_names() -> Vec<String> {
    omega_agent_studio::clients::client_writers()
        .writers
        .iter()
        .map(|writer| writer.name.to_string())
        .collect()
}

/// Asserts the port ships no writer for `client`, and names the piece that is
/// missing. A client with no writer is not a skipped test: the assertion fails
/// loudly with the writers that do exist, so the gap is a fact in the suite
/// rather than a silence.
pub fn assert_no_writer(client: &str, expected: &[&str]) {
    let names = writer_names();
    assert!(
        !names.iter().any(|name| name == client),
        "the port now ships a writer for {client}; this test must grow into a writer test \
         instead of naming the gap (writers: {names:?})"
    );
    assert!(
        !expected.is_empty(),
        "{client}: name what its config must contain, so the missing writer is testable"
    );
}

/// A logger that drops every line: the tests assert on files, not on log text,
/// and a writer that logs an error must fail through its return value instead.
pub fn silent_logger() -> omega_logging::Logger {
    omega_logging::Logger::new(omega_logging::Level::Error, |_: &str| {})
}

/// Where a writer put its output, as text.
pub fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("cannot read {path:?}: {error}"))
}

/// A scratch directory that is removed when the test ends.
pub fn scratch(tag: &str) -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix(&format!("omega-fixture-{tag}-"))
        .tempdir()
        .expect("temp dir");
    dir
}

/// Seeds one provider allowlist file (`<config dir>/<id>-models.rc`), the way
/// the daemon's own refresh leaves them on disk.
pub fn seed_allowlist(
    config_dir: &Path,
    provider_id: &str,
    models: &[(&str, &str, i64, i64)],
) -> std::path::PathBuf {
    let path = config_dir.join(format!("{provider_id}-models.rc"));
    let mut text = String::new();
    for (id, name, context_window, max_tokens) in models {
        text.push_str(&format!(
            "model add '{provider_id}/{id}' --name '{name}' --context-window {context_window} --default-max-tokens {max_tokens}\n"
        ));
    }
    std::fs::write(&path, text).expect("seed allowlist");
    path
}

/// A config with every writer pointed at one temporary tree, in the shape of
/// `conformanceTargets` in the Go conformance harness.
pub struct Targets {
    pub dir: tempfile::TempDir,
    pub config: Config,
}

impl Targets {
    pub fn path(&self, relative: &str) -> PathBuf {
        self.dir.path().join(relative)
    }

    /// Writes a file inside the temporary tree, creating the parent directory
    /// the way a client's first run would have done.
    pub fn write(&self, relative: &str, contents: &str) {
        let path = self.path(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create the parent directory");
        }
        std::fs::write(&path, contents).expect("seed the file");
    }

    pub fn read(&self, relative: &str) -> String {
        read(&self.path(relative))
    }
}

/// Builds the shared fixture configuration: two provider accounts, one model
/// allowlist each, and every client target inside `dir`.
pub fn targets(tag: &str) -> Targets {
    use omega_agent_studio::config::Provider;
    use omega_settings::settings::{
        Agents, AntigravityTarget, ClaudeTarget, Clients, CodexTarget, CrushTarget,
        DeepAICodeTarget, GooseTarget, HermesTarget,
    };

    let dir = scratch(tag);
    let root = dir.path().to_path_buf();
    let config_dir = root.join("state");
    std::fs::create_dir_all(&config_dir).expect("create the state dir");
    seed_allowlist(
        &config_dir,
        "nvidia1",
        &[("z-ai/glm-5.3-flash", "GLM 5.3 Flash", 1_048_576, 32_768)],
    );
    seed_allowlist(
        &config_dir,
        "tokenharbor1",
        &[(
            "deepseek-v4-flash:free",
            "DeepSeek V4 Flash",
            128_000,
            8_192,
        )],
    );

    let mut nvidia = Provider {
        id: "nvidia1".to_string(),
        name: "NVIDIA 1".to_string(),
        key_var: "NVIDIA_AGENT_1".to_string(),
        key: "nvapi-fixture-key".to_string(),
        base_url: "https://integrate.api.nvidia.com/v1".to_string(),
        client_base_url: "https://integrate.api.nvidia.com/v1".to_string(),
        ..Default::default()
    };
    nvidia.key_prefix = "nvapi-".to_string();
    let tokenharbor = Provider {
        id: "tokenharbor1".to_string(),
        name: "Token Harbor 1".to_string(),
        key_var: "TOKENHARBOR_AGENT_1".to_string(),
        key: "thk_fixture-key".to_string(),
        base_url: "https://tokenharbor.ai/v1".to_string(),
        client_base_url: "https://tokenharbor.ai/v1".to_string(),
        ..Default::default()
    };

    let home = root.join("home");
    std::fs::create_dir_all(&home).expect("create the fake home");

    let config = Config {
        agents: Agents {
            default_account: "nvidia1".to_string(),
            default_model: "nvidia/z-ai/glm-5.3-flash".to_string(),
            ..Default::default()
        },
        base_url: "https://127.0.0.1:8091".to_string(),
        bridge_bind: "127.0.0.1".to_string(),
        bridge_port: 8091,
        bridge_token: "bridge-fixture-token".to_string(),
        bridge_enabled: true,
        mcp_enabled: true,
        config_dir: config_dir.to_string_lossy().into_owned(),
        state_dir: root.join("state").to_string_lossy().into_owned(),
        settings_path: root
            .join("state")
            .join("settings.json")
            .to_string_lossy()
            .into_owned(),
        zed_enabled: true,
        zed_rotation: "bridge".to_string(),
        zed_settings_path: root
            .join("zed")
            .join("settings.json")
            .to_string_lossy()
            .into_owned(),
        clients: Clients {
            crush: CrushTarget {
                enabled: true,
                path: root
                    .join("crush")
                    .join("crushrc")
                    .to_string_lossy()
                    .into_owned(),
                request_timeout: omega_settings::Duration(1_500 * 1_000_000_000),
                only_if_installed: false,
                rotation: "bridge".to_string(),
            },
            codex: CodexTarget {
                enabled: true,
                path: root
                    .join("codex")
                    .join("config.toml")
                    .to_string_lossy()
                    .into_owned(),
                chatgpt_accounts: Vec::new(),
                base_url: String::new(),
                reasoning_effort: String::new(),
                model: String::new(),
                only_if_installed: false,
                rotation: "bridge".to_string(),
            },
            hermes: HermesTarget {
                enabled: true,
                path: root
                    .join("hermes")
                    .join("config.yaml")
                    .to_string_lossy()
                    .into_owned(),
                env_path: root
                    .join("hermes")
                    .join(".env")
                    .to_string_lossy()
                    .into_owned(),
                model: String::new(),
                only_if_installed: false,
                rotation: "bridge".to_string(),
            },
            antigravity: AntigravityTarget {
                enabled: true,
                path: root
                    .join("gemini")
                    .join("config")
                    .join("mcp_config.json")
                    .to_string_lossy()
                    .into_owned(),
                gemini_base_url: String::new(),
                settings_path: root
                    .join("gemini")
                    .join("antigravity-cli")
                    .join("settings.json")
                    .to_string_lossy()
                    .into_owned(),
                model: String::new(),
                only_if_installed: false,
                rotation: "bridge".to_string(),
            },
            goose: GooseTarget {
                enabled: true,
                dir: home
                    .join(".config")
                    .join("goose")
                    .join("custom_providers")
                    .to_string_lossy()
                    .into_owned(),
                only_if_installed: false,
                rotation: "bridge".to_string(),
            },
            deepai_code: DeepAICodeTarget {
                enabled: true,
                path: root.join("pi").join("agent").to_string_lossy().into_owned(),
                rotation: "bridge".to_string(),
            },
            claude: ClaudeTarget {
                enabled: true,
                path: root
                    .join("claude")
                    .join("settings.json")
                    .to_string_lossy()
                    .into_owned(),
                base_url: String::new(),
                mcp: true,
                only_if_installed: false,
            },
        },
        providers: vec![nvidia, tokenharbor],
        // The writer's home, so nothing a writer reaches for escapes the fixture.
        //
        // A writer that resolves a home itself — Claude Code's state file, the
        // credential exports — used to fall through to the machine running the
        // suite, because `Config::home` defaulted to empty and those writers read
        // the live environment. This suite's own claim is that it touches no
        // operator HOME; this is what makes that claim true for every writer rather
        // than only the ones whose target paths are already redirected here.
        home: home.to_string_lossy().into_owned(),
        ..Default::default()
    };

    Targets { dir, config }
}

/// The bridge endpoint every writer points the clients at, as the writers
/// themselves compute it (`http://127.0.0.1:8091/v1` for the fixture config).
pub fn bridge_base_url(cfg: &Config) -> String {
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
    format!("http://{bind}:{port}/v1")
}
