// Rust port of Go package omega/internal/memory.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

// ============================================================================
// Config
// ============================================================================

#[derive(Clone, Debug)]
pub struct Config {
    pub enabled: bool,
    pub dir: Option<String>,
    pub after_turns: i32,
    pub token_pct: i32,
    pub token_limit: i32,
    pub keep_turns: i32,
    pub tool_cap: i64,
    pub strategy: String,
    pub model: String,
    pub redact: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: true,
            after_turns: 20,
            token_pct: 70,
            token_limit: 90000,
            keep_turns: 5,
            tool_cap: 8192,
            strategy: "model".to_string(),
            model: String::new(),
            redact: true,
            dir: None,
        }
    }
}

pub fn default_config() -> Config {
    Config::default()
}
pub type DefaultConfig = Config;

// ============================================================================
// Error Types
// ============================================================================

#[derive(Debug)]
pub enum StoreError {
    NoRoot,
    Io(io::Error),
    UnknownSection(String),
    LedgerCorruption(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRoot => write!(f, "memory: workspace root is required"),
            Self::Io(e) => write!(f, "memory: {}", e),
            Self::UnknownSection(s) => write!(f, "memory: unknown section {:?}", s),
            Self::LedgerCorruption(s) => write!(f, "memory: ledger corruption: {}", s),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
impl From<io::Error> for StoreError {
    fn from(e: io::Error) -> Self {
        StoreError::Io(e)
    }
}

// ============================================================================
// Types
// ============================================================================

#[derive(Debug, Clone)]
pub struct Status {
    pub turns: i32,
    pub est_tokens: i32,
    pub due: bool,
    pub reasons: Vec<String>,
    pub checkpoints: i32,
}

#[derive(Debug, Clone, Default)]
pub struct Checkpoint {
    pub summary: String,
    pub goal: Option<String>,
    pub decisions: Option<Vec<String>>,
    pub facts: Option<Vec<String>>,
    pub questions: Option<Vec<String>>,
    pub errors: Option<Vec<String>>,
    pub files: Option<Vec<String>>,
    pub commands: Option<Vec<String>>,
    pub turns: i32,
    pub estimated_tokens: i32,
    pub dropped_bytes: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct CompactResult {
    pub checkpoint_id: String,
    pub item_ids: HashMap<String, String>,
    pub digest: String,
    pub ledger_path: String,
    pub ledger_bytes: i32,
    pub checkpoint_path: String,
    pub metrics: HashMap<String, i64>,
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub source: String,
    pub line: String,
    pub section: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct LedgerDoc {
    pub sections: HashMap<String, Vec<String>>,
}

// ============================================================================
// Store
// ============================================================================

pub struct Store {
    base: PathBuf,
    session: String,
}

impl Store {
    pub fn open(
        root: PathBuf,
        session: impl Into<String>,
        cfg: Config,
    ) -> Result<Self, StoreError> {
        let session = if root.as_os_str().is_empty() {
            return Err(StoreError::NoRoot);
        } else {
            sanitize_session(session.into())
        };
        let session = if session.is_empty() {
            "default".to_string()
        } else {
            session
        };
        let base = if cfg.dir.as_ref().map(|s| s.is_empty()).unwrap_or(false) {
            root.join(".omega")
        } else if let Some(ref dir) = cfg.dir {
            if Path::new(dir).is_absolute() {
                PathBuf::from(dir)
            } else {
                root.join(dir)
            }
        } else {
            root.join(".omega")
        };
        let progress_dir = base.join("progress");
        let summaries_dir = base.join("summaries");
        fs::create_dir_all(&progress_dir)?;
        fs::create_dir_all(&summaries_dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&base, fs::Permissions::from_mode(0o700))?;
            fs::set_permissions(&progress_dir, fs::Permissions::from_mode(0o700))?;
            fs::set_permissions(&summaries_dir, fs::Permissions::from_mode(0o700))?;
        }
        let gitignore = base.join(".gitignore");
        if !gitignore.exists() {
            atomic_write(&gitignore, "*\n", 0o600)?;
        }
        Ok(Store { base, session })
    }
    pub fn ledger_path(&self) -> PathBuf {
        self.base
            .join("progress")
            .join(format!("PROGRESS-{}.md", self.session))
    }

    /// Appends one entry to a section and returns the id it was given.
    ///
    /// The id is the section's own prefix plus the next free number, assigned by
    /// reading the section rather than by a counter the process keeps: a ledger
    /// written by an earlier run must not restart at 1 and collide.
    pub fn append(&self, section: &str, entry: &str) -> Result<String, StoreError> {
        let normalized = normalize_section(section)
            .ok_or_else(|| StoreError::UnknownSection(section.to_string()))?;
        let path = self.ledger_path();
        let text = read_or_empty(&path)?;
        let (mut lines, ids) = parse_ledger(&text);
        let prefix = normalized.id_prefix;
        let next = ids.get(normalized.key).copied().unwrap_or(0) + 1;
        let id = if prefix.is_empty() {
            String::new()
        } else {
            format!("{prefix}{next}")
        };

        let rendered = if id.is_empty() {
            format!("- {entry}")
        } else {
            format!("- {id} {entry}")
        };
        insert_entry(&mut lines, normalized, rendered);
        write_ledger(&path, &lines, &self.session)?;
        Ok(id)
    }

    /// Reads the whole ledger as one document, in file order.
    pub fn read(&self) -> Result<LedgerDoc, StoreError> {
        let path = self.ledger_path();
        let (lines, _) = parse_ledger(&read_or_empty(&path)?);
        let mut doc = LedgerDoc::default();
        let mut current = "preamble".to_string();
        for line in lines {
            if let Some(name) = section_of(&line) {
                current = name;
                doc.sections.entry(current.clone()).or_default();
                continue;
            }
            if line.trim().is_empty() {
                continue;
            }
            doc.sections.entry(current.clone()).or_default().push(line);
        }
        Ok(doc)
    }

    /// Reads one section; an unknown section is an error, not an empty list, so
    /// a typo in a caller is visible instead of silently reading nothing.
    pub fn read_section(&self, section: &str) -> Result<Vec<String>, StoreError> {
        let normalized = normalize_section(section)
            .ok_or_else(|| StoreError::UnknownSection(section.to_string()))?;
        Ok(self
            .read()?
            .sections
            .get(normalized.key)
            .cloned()
            .unwrap_or_default())
    }

    /// The ledger's size and whether compaction is due, so a caller can ask
    /// before deciding to compact rather than after.
    pub fn status(&self, cfg: &Config) -> Result<Status, StoreError> {
        let path = self.ledger_path();
        let (bytes, entries) = match fs::metadata(&path) {
            Ok(meta) => {
                let text = read_or_empty(&path)?;
                (meta.len() as i64, count_entries(&text))
            }
            Err(_) => (0, 0),
        };
        let checkpoints = self.count_checkpoints()?;
        // A token is four bytes as a working estimate; the limit is the
        // operator's own number, so the estimate only decides "due", never a
        // value that is reported as fact.
        let est_tokens = (bytes / 4) as i32;
        let limit = if cfg.token_limit > 0 {
            cfg.token_limit
        } else {
            Config::default().token_limit
        };
        let pct = if cfg.token_pct > 0 {
            cfg.token_pct
        } else {
            Config::default().token_pct
        };
        let turns = entries as i32;
        let mut reasons = Vec::new();
        if cfg.after_turns > 0 && turns >= cfg.after_turns {
            reasons.push(format!(
                "{turns} entries recorded, the threshold is {after}",
                after = cfg.after_turns
            ));
        }
        if est_tokens >= limit.saturating_mul(pct) / 100 {
            reasons.push(format!(
                "the ledger estimates {est_tokens} tokens against a {pct}% threshold of {limit}"
            ));
        }
        if !reasons.is_empty() && checkpoints == 0 {
            reasons.push("no checkpoint has been taken yet".to_string());
        }
        Ok(Status {
            turns,
            est_tokens,
            due: !reasons.is_empty(),
            reasons,
            checkpoints,
        })
    }

    /// Writes a checkpoint beside the ledger and returns what it recorded.
    ///
    /// The checkpoint is the compact digest: the same shape the caller supplies,
    /// with the id, timestamp, paths and byte counts filled in. The ledger is
    /// left alone — compaction is a snapshot, and destroying the ledger would
    /// destroy the only record of what was decided.
    pub fn compact(&self, checkpoint: Checkpoint) -> Result<CompactResult, StoreError> {
        let next = self.count_checkpoints()? + 1;
        let id = format!("CP{next}");
        let path = self
            .base
            .join("summaries")
            .join(format!("{id}-{}.json", self.session));
        let created = now_rfc3339();
        let document = json_object(&[
            ("id", json_string(&id)),
            ("session", json_string(&self.session)),
            ("created", json_string(&created)),
            ("summary", json_string(&checkpoint.summary)),
            ("goal", json_opt_string(checkpoint.goal.as_deref())),
            ("turns", checkpoint.turns.to_string()),
            ("estimated_tokens", checkpoint.estimated_tokens.to_string()),
            ("dropped_bytes", json_opt_i64(checkpoint.dropped_bytes)),
            (
                "decisions",
                json_opt_strings(checkpoint.decisions.as_deref()),
            ),
            ("facts", json_opt_strings(checkpoint.facts.as_deref())),
            (
                "questions",
                json_opt_strings(checkpoint.questions.as_deref()),
            ),
            ("errors", json_opt_strings(checkpoint.errors.as_deref())),
            ("files", json_opt_strings(checkpoint.files.as_deref())),
            ("commands", json_opt_strings(checkpoint.commands.as_deref())),
        ]);
        atomic_write(&path, &document, 0o600)?;

        let ledger = self.ledger_path();
        let ledger_bytes = fs::metadata(&ledger).map(|meta| meta.len()).unwrap_or(0);
        Ok(CompactResult {
            checkpoint_id: id.clone(),
            item_ids: HashMap::new(),
            digest: digest_of(&document),
            ledger_path: ledger.to_string_lossy().into_owned(),
            ledger_bytes: ledger_bytes as i32,
            checkpoint_path: path.to_string_lossy().into_owned(),
            metrics: HashMap::from([
                ("turns".to_string(), checkpoint.turns as i64),
                (
                    "estimated_tokens".to_string(),
                    checkpoint.estimated_tokens as i64,
                ),
            ]),
        })
    }

    /// Finds every ledger line mentioning a term, with the section it is in, so
    /// a reader can answer "what did we decide about X" without reading the file.
    pub fn search(&self, query: &str) -> Result<Vec<Hit>, StoreError> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return Ok(Vec::new());
        }
        let doc = self.read()?;
        let mut hits = Vec::new();
        for (section, lines) in &doc.sections {
            for line in lines {
                if line.to_ascii_lowercase().contains(&needle) {
                    hits.push(Hit {
                        source: self.ledger_path().to_string_lossy().into_owned(),
                        line: line.trim_start_matches("- ").to_string(),
                        section: if section == "preamble" {
                            None
                        } else {
                            Some(section.clone())
                        },
                    });
                }
            }
        }
        Ok(hits)
    }

    fn count_checkpoints(&self) -> Result<i32, StoreError> {
        let dir = self.base.join("summaries");
        let mut count = 0;
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with("CP") && name.ends_with(".json") {
                    count += 1;
                }
            }
        }
        Ok(count)
    }
}

// ============================================================================
// Ledger format
// ============================================================================

/// One section of the ledger: the header a reader sees, the key it is stored
/// under, and the prefix its entry ids carry. The headings are the operator's
/// own vocabulary, so a section is named the way the ledger spells it and not
/// the way a caller guesses.
struct SectionSpec {
    /// The `## ...` heading, without the hashes.
    heading: &'static str,
    /// The key entries are grouped under when read.
    key: &'static str,
    /// The id prefix, or empty for a section whose entries carry no id.
    id_prefix: &'static str,
}

const SECTIONS: &[SectionSpec] = &[
    SectionSpec {
        heading: "Goal",
        key: "goal",
        id_prefix: "",
    },
    SectionSpec {
        heading: "Plan",
        key: "plan",
        id_prefix: "P",
    },
    SectionSpec {
        heading: "Decisions",
        key: "decisions",
        id_prefix: "D",
    },
    SectionSpec {
        heading: "Facts / Verified",
        key: "facts",
        id_prefix: "F",
    },
    SectionSpec {
        heading: "Open questions",
        key: "questions",
        id_prefix: "Q",
    },
    SectionSpec {
        heading: "Errors / dead ends",
        key: "errors",
        id_prefix: "E",
    },
    SectionSpec {
        heading: "Files touched",
        key: "files",
        id_prefix: "",
    },
    SectionSpec {
        heading: "Commands run",
        key: "commands",
        id_prefix: "C",
    },
];

/// Resolves the name a caller used to its section. A section is matched by its
/// key, by its heading, or by the heading's first word, so "decisions",
/// "decision" and "Decisions" all reach the same place.
fn normalize_section(name: &str) -> Option<&'static SectionSpec> {
    let wanted = name.trim().to_ascii_lowercase();
    if wanted.is_empty() {
        return None;
    }
    SECTIONS.iter().find(|spec| {
        spec.key == wanted
            || spec.heading.to_ascii_lowercase() == wanted
            || spec
                .heading
                .to_ascii_lowercase()
                .split_whitespace()
                .next()
                .is_some_and(|first| first == wanted)
    })
}

/// The section a line belongs to, or `None` when it is the preamble.
fn section_of(line: &str) -> Option<String> {
    let rest = line.strip_prefix("## ")?;
    let heading = rest.trim();
    SECTIONS
        .iter()
        .find(|spec| spec.heading == heading)
        .map(|spec| spec.key.to_string())
}

/// Splits the ledger into its lines and the highest id per section, so the next
/// append continues the sequence an earlier run started.
fn parse_ledger(text: &str) -> (Vec<String>, HashMap<String, u64>) {
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut ids: HashMap<String, u64> = HashMap::new();
    let mut current: Option<&'static str> = None;
    for line in &lines {
        if let Some(key) = section_of(line) {
            current = SECTIONS
                .iter()
                .find(|spec| spec.key == key)
                .map(|spec| spec.key);
            continue;
        }
        let Some(key) = current else { continue };
        let Some(spec) = SECTIONS.iter().find(|spec| spec.key == key) else {
            continue;
        };
        if spec.id_prefix.is_empty() {
            continue;
        }
        // "- D12 the entry text" — the id is the token after the dash.
        let after = line.trim_start().strip_prefix("- ").unwrap_or("");
        if let Some(token) = after.split_whitespace().next()
            && let Some(number) = token
                .strip_prefix(spec.id_prefix)
                .and_then(|rest| rest.parse::<u64>().ok())
        {
            let slot = ids.entry(spec.key.to_string()).or_insert(0);
            *slot = (*slot).max(number);
        }
    }
    (lines, ids)
}

/// Inserts a rendered entry at the end of its section, creating the section
/// when the ledger does not have it yet.
fn insert_entry(lines: &mut Vec<String>, spec: &SectionSpec, entry: String) {
    let heading = format!("## {}", spec.heading);
    if let Some(index) = lines.iter().position(|line| line.trim() == heading) {
        // Walk past the section's existing entries to its last line.
        let mut end = index + 1;
        while end < lines.len() {
            let line = lines[end].trim();
            if line.starts_with("## ") {
                break;
            }
            end += 1;
        }
        lines.insert(end, entry);
        return;
    }
    // A missing section is appended as a new heading, separated by a blank line.
    if lines
        .last()
        .map(|line| !line.trim().is_empty())
        .unwrap_or(false)
    {
        lines.push(String::new());
    }
    lines.push(heading);
    lines.push(entry);
}

/// Rewrites the ledger, refreshing the meta comment so the recorded timestamp is
/// the moment of the write rather than the moment the file was created.
fn write_ledger(path: &Path, lines: &[String], session: &str) -> Result<(), StoreError> {
    let mut text = lines.join("\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    let stamp = format!(
        "<!-- omega:meta {{\"updated\":\"{stamp}\",\"session\":\"{session}\"}} -->",
        stamp = now_rfc3339()
    );
    if text.contains("<!-- omega:meta") {
        // Replace the comment's payload in place so its position survives: the
        // comment is the ledger's second line, and a reader that opens the file
        // expects the title first and the stamp under it.
        let mut out = String::new();
        for line in text.lines() {
            if line.contains("<!-- omega:meta") {
                out.push_str(&stamp);
            } else {
                out.push_str(line);
            }
            out.push('\n');
        }
        text = out;
    } else {
        // A ledger with no comment yet gets one at the top — as the first line
        // when there is no title, otherwise directly under it. Appending it at
        // the end would put it inside the last section, where a reader would
        // parse it as an entry.
        let mut out = String::new();
        let mut placed = false;
        for line in text.lines() {
            if !placed && line.starts_with("# ") {
                out.push_str(line);
                out.push('\n');
                out.push_str(&stamp);
                out.push('\n');
                placed = true;
                continue;
            }
            out.push_str(line);
            out.push('\n');
        }
        if !placed {
            let mut with_stamp = stamp.clone();
            with_stamp.push('\n');
            with_stamp.push_str(&text);
            if !with_stamp.ends_with('\n') {
                with_stamp.push('\n');
            }
            text = with_stamp;
        } else {
            text = out;
        }
    }
    atomic_write(path, &text, 0o600).map_err(StoreError::Io)
}

fn read_or_empty(path: &Path) -> Result<String, StoreError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(StoreError::Io(error)),
    }
}

fn count_entries(text: &str) -> usize {
    text.lines()
        .filter(|line| line.trim_start().starts_with("- "))
        .count()
}

/// A compact digest of the checkpoint: the byte length plus a rolling sum, so a
/// reader can tell two checkpoints apart without carrying the whole document.
fn digest_of(text: &str) -> String {
    let mut sum = 0u64;
    for byte in text.as_bytes() {
        sum = sum.wrapping_mul(31).wrapping_add(u64::from(*byte));
    }
    format!("bytes:{} sum:{sum:016x}", text.len())
}

fn now_rfc3339() -> String {
    // Whole seconds since the epoch, converted with the civil-from-days
    // algorithm, so a checkpoint stamp needs no date library and no dependency.
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    let days = (seconds / 86_400) as i64;
    let clock = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        clock / 3600,
        (clock % 3600) / 60,
        clock % 60
    )
}

/// Days since 1970-01-01 to a calendar date, per Howard Hinnant's algorithm.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

// Minimal JSON writing, hand-written because this crate takes no dependencies
// and a checkpoint is a small, known shape.

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if (control as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", control as u32));
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn json_opt_string(value: Option<&str>) -> String {
    match value {
        Some(text) => json_string(text),
        None => "null".to_string(),
    }
}

fn json_opt_strings(values: Option<&[String]>) -> String {
    match values {
        Some(items) => {
            let rendered: Vec<String> = items.iter().map(|item| json_string(item)).collect();
            format!("[{}]", rendered.join(","))
        }
        None => "null".to_string(),
    }
}

fn json_opt_i64(value: Option<i64>) -> String {
    match value {
        Some(number) => number.to_string(),
        None => "null".to_string(),
    }
}

fn json_object(fields: &[(&str, String)]) -> String {
    let rendered: Vec<String> = fields
        .iter()
        .map(|(key, value)| format!("{}:{}", json_string(key), value))
        .collect();
    format!("{{{}}}", rendered.join(","))
}

// ============================================================================
// Redaction
// ============================================================================

pub fn redact(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut pos = 0;
    while pos < text.len() {
        let remaining = &text[pos..];
        if let Some(replacement) = try_redact_pattern(remaining) {
            let skip = skip_redact_pattern(remaining);
            result.push_str(replacement);
            pos += skip;
        } else {
            // Advance past the whole character, not past one byte of it: a
            // byte offset is not a character index once the text carries a
            // multi-byte character, and slicing at a mid-character boundary
            // panics. Every credential and every log line passes through
            // here, so a panic takes the daemon down while it is telling the
            // truth about a key.
            let width = remaining.chars().next().map(char::len_utf8).unwrap_or(1);
            result.push_str(&text[pos..pos + width]);
            pos += width;
        }
    }
    result
}

fn try_redact_pattern(s: &str) -> Option<&'static str> {
    if s.starts_with("nvapi-") {
        return Some("[redacted]");
    }
    if s.starts_with("thk_live_") {
        return Some("[redacted]");
    }
    if s.starts_with("sk-") && s.len() >= 19 {
        let after = &s[3..];
        if after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .count()
            >= 16
        {
            return Some("[redacted]");
        }
    }
    None
}

fn skip_redact_pattern(s: &str) -> usize {
    if s.starts_with("nvapi-") {
        s[5..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == '.')
            .count()
            + 5
    } else if let Some(stripped) = s.strip_prefix("thk_live_") {
        stripped
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .count()
            + 9
    } else if s.starts_with("sk-") && s.len() >= 19 {
        let after = &s[3..];
        let cnt = after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .count();
        if cnt >= 16 { cnt + 3 } else { 0 }
    } else {
        0
    }
}

// ============================================================================
// Helpers
// ============================================================================

pub fn sanitize_session(s: impl AsRef<str>) -> String {
    let input = s.as_ref();
    let mut result = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' => result.push(c),
            _ => result.push('-'),
        }
    }
    if result.is_empty() {
        "default".to_string()
    } else {
        result
    }
}

fn atomic_write(path: &Path, content: &str, perm: u32) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
    let tmp_name = format!(".omega-mem-{}", std::process::id());
    let tmp_path = dir.join(tmp_name);
    let mut tmp = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)?;
    tmp.write_all(content.as_bytes())?;
    tmp.sync_all()?;
    tmp.flush()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(perm))?;
    }
    fs::rename(&tmp_path, path)
}

// ============================================================================
// Public API
// ============================================================================

pub const INSTRUCTIONS: &str = r#"Memory discipline (Omega MCP):
- At session start read PROGRESS via progress_read; update it as you work.
- After a milestone, decision, verified fact, failed approach or command result, append one line (progress_append) with the section it belongs to.
- When context_status says compaction is due (or you are running long), call context_compact with a structured summary: decisions, facts, open questions, errors, files. Never drop decisions, open questions, goal changes or errors.
- Use memory_search to retrieve anything that was compacted away; do not re-read large files to recover it.
- Keep entries one line; never store secrets."#;

pub fn open(root: PathBuf, session: impl Into<String>, cfg: Config) -> Result<Store, StoreError> {
    Store::open(root, session.into(), cfg)
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;
    fn temp_dir() -> PathBuf {
        let mut path = std::env::temp_dir();
        let ts = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        path.push(format!(
            "omega-test-{}-{}",
            std::process::id(),
            ts.as_nanos()
        ));
        std::fs::create_dir_all(&path).expect("failed to create temp dir");
        path
    }

    #[test]
    fn test_sanitize_session() {
        assert_eq!(sanitize_session(""), "default");
        assert_eq!(sanitize_session("session-a"), "session-a");
        assert_eq!(sanitize_session("session_a"), "session_a");
        assert_eq!(sanitize_session("session.a"), "session-a");
        assert_eq!(sanitize_session("session@#$a"), "session---a");
        assert_eq!(sanitize_session("123abc"), "123abc");
        assert_eq!(sanitize_session("@#$%"), "----");
    }
    #[test]
    fn test_open_store() {
        let tmp = temp_dir();
        let store = Store::open(tmp.clone(), "test-session", Config::default());
        assert!(store.is_ok());
        let _ = std::fs::remove_dir_all(tmp);
    }

    /// A ledger that already exists keeps its shape: appending writes into the
    /// existing section, continues that section's own id sequence, and refreshes
    /// the meta comment in place rather than duplicating or moving it.
    #[test]
    fn append_continues_an_existing_ledgers_sequence() {
        let tmp = temp_dir();
        let store = Store::open(tmp.clone(), "s1", Config::default()).expect("open");
        std::fs::create_dir_all(store.base.join("progress")).expect("dir");
        std::fs::write(
            store.ledger_path(),
            "# Progress — session s1\n<!-- omega:meta {\"updated\":\"2020-01-01T00:00:00Z\",\"session\":\"s1\"} -->\n\n## Decisions\n- D1 the first decision\n",
        )
        .expect("seed");
        let id = store
            .append("decisions", "the second decision")
            .expect("append");
        assert_eq!(id, "D2", "the next id continues the existing sequence");
        let text = std::fs::read_to_string(store.ledger_path()).expect("read");
        assert!(text.contains("- D2 the second decision"), "{text}");
        assert!(text.contains("- D1 the first decision"), "{text}");
        assert!(
            text.contains("- D1 the first decision\n- D2 the second decision"),
            "the entry lands at the end of its section: {text}"
        );
        assert!(text.contains("\"session\":\"s1\""), "{text}");
        assert_eq!(
            text.matches("<!-- omega:meta").count(),
            1,
            "one meta comment: {text}"
        );
        let _ = std::fs::remove_dir_all(tmp);
    }

    /// An unknown section is an error, so a caller's typo is visible instead of
    /// silently appending nowhere.
    #[test]
    fn an_unknown_section_is_refused() {
        let tmp = temp_dir();
        let store = Store::open(tmp.clone(), "s2", Config::default()).expect("open");
        assert!(matches!(
            store.append("notasection", "text"),
            Err(StoreError::UnknownSection(_))
        ));
        assert!(store.read_section("notasection").is_err());
        let _ = std::fs::remove_dir_all(tmp);
    }

    /// A missing section is created, so the first append to a fresh ledger
    /// produces a usable document rather than an error.
    #[test]
    fn a_missing_section_is_created() {
        let tmp = temp_dir();
        let store = Store::open(tmp.clone(), "s3", Config::default()).expect("open");
        assert_eq!(
            store.append("facts", "a verified fact").expect("append"),
            "F1"
        );
        let text = std::fs::read_to_string(store.ledger_path()).expect("read");
        assert!(text.contains("## Facts / Verified"), "{text}");
        assert!(text.contains("- F1 a verified fact"), "{text}");
        let _ = std::fs::remove_dir_all(tmp);
    }

    /// Reading groups by section and search finds a term with its section, so a
    /// reader can answer "what did we decide about X" without reading the file.
    #[test]
    fn read_and_search_group_by_section() {
        let tmp = temp_dir();
        let store = Store::open(tmp.clone(), "s4", Config::default()).expect("open");
        store
            .append("decisions", "keep the bridge lock-free")
            .expect("a");
        store
            .append("facts", "the gate is 779 tests green")
            .expect("b");
        let doc = store.read().expect("read");
        assert_eq!(doc.sections["decisions"].len(), 1);
        assert_eq!(doc.sections["facts"].len(), 1);

        let hits = store.search("lock-free").expect("search");
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].section.as_deref(), Some("decisions"));
        assert!(hits[0].line.contains("keep the bridge lock-free"));

        assert!(store.search("   ").expect("empty search").is_empty());
        let _ = std::fs::remove_dir_all(tmp);
    }

    /// Status reports size and whether compaction is due from the operator's own
    /// thresholds, and compact writes the checkpoint beside the ledger.
    #[test]
    fn status_and_compact_record_what_the_caller_supplied() {
        let tmp = temp_dir();
        let store = Store::open(tmp.clone(), "s5", Config::default()).expect("open");
        store.append("decisions", "one").expect("a");
        let status = store.status(&Config::default()).expect("status");
        assert!(status.turns >= 1);
        assert_eq!(status.checkpoints, 0);

        let result = store
            .compact(Checkpoint {
                summary: "a summary".to_string(),
                goal: Some("a goal".to_string()),
                decisions: Some(vec!["one".to_string()]),
                turns: 3,
                estimated_tokens: 40,
                dropped_bytes: Some(0),
                ..Checkpoint::default()
            })
            .expect("compact");
        assert_eq!(result.checkpoint_id, "CP1");
        assert!(std::path::Path::new(&result.checkpoint_path).exists());
        let document = std::fs::read_to_string(&result.checkpoint_path).expect("read");
        assert!(document.contains("\"id\":\"CP1\""), "{document}");
        assert!(document.contains("\"summary\":\"a summary\""), "{document}");
        assert!(document.contains("\"created\":\"20"), "{document}");

        // A second checkpoint does not overwrite the first.
        let second = store.compact(Checkpoint::default()).expect("compact");
        assert_eq!(second.checkpoint_id, "CP2");
        assert!(std::path::Path::new(&result.checkpoint_path).exists());
        let status = store.status(&Config::default()).expect("status");
        assert_eq!(status.checkpoints, 2);
        let _ = std::fs::remove_dir_all(tmp);
    }

    /// The timestamp is a real RFC 3339 instant, so a checkpoint stamp is
    /// comparable rather than decorative.
    #[test]
    fn the_timestamp_is_rfc3339() {
        let stamp = now_rfc3339();
        assert!(stamp.ends_with('Z'), "{stamp}");
        assert_eq!(stamp.len(), 20, "{stamp}");
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(
            civil_from_days(19_000),
            (2022, 1, 8),
            "a known date round-trips"
        );
    }
    #[test]
    fn test_open_store_with_empty_root() {
        let store = Store::open(PathBuf::new(), "test", Config::default());
        assert!(matches!(store, Err(StoreError::NoRoot)));
    }
    #[test]
    fn test_ledger_path() {
        let tmp = temp_dir();
        let store = Store::open(tmp.clone(), "my-session", Config::default()).unwrap();
        assert!(
            store
                .ledger_path()
                .to_string_lossy()
                .contains("PROGRESS-my-session.md")
        );
        let _ = std::fs::remove_dir_all(tmp);
    }
    #[test]
    fn test_config_defaults() {
        let cfg = Config::default();
        assert!(cfg.enabled);
        assert_eq!(cfg.after_turns, 20);
        assert_eq!(cfg.token_pct, 70);
        assert_eq!(cfg.token_limit, 90000);
        assert_eq!(cfg.keep_turns, 5);
        assert_eq!(cfg.tool_cap, 8192);
        assert_eq!(cfg.strategy, "model");
        assert!(cfg.redact);
        assert!(cfg.dir.is_none());
    }
    #[test]
    fn test_redact_nvapi() {
        let r = redact("nvapi-abcdef0123456789");
        assert!(!r.contains("abcdef0123456789"));
        assert!(r.contains("[redacted]"));
    }

    /// A non-ASCII character must not walk the cursor off a character boundary
    /// and panic. The walk is over characters; a byte offset is not a character
    /// index, and this function runs on every credential and every log line.
    /// ASCII-only tests cannot catch it: `é` is two bytes, so a byte walk
    /// slices at index 1, which is inside the character.
    #[test]
    fn redact_survives_non_ascii_text() {
        // Every one of these panics on the byte-indexed walk.
        for text in [
            "é",
            "日本語のキー nvapi-secret123",
            "🎉 émigré résumé",
            "Ω-model nvapi-abcdef0123456789 trailing",
            "a\0b",
        ] {
            let r = redact(text);
            assert!(!r.is_empty(), "{text} produced nothing");
            assert!(r.chars().count() > 0);
        }
        // A key that follows a non-ASCII run is still redacted.
        let r = redact("日本語 nvapi-abcdef0123456789 done");
        assert!(!r.contains("nvapi-abcdef0123456789"), "the key leaked");
        assert!(r.contains("[redacted]"));
    }
    #[test]
    fn test_redact_thk_live() {
        let r = redact("thk_live_abc123");
        assert!(!r.contains("abc123"));
        assert!(r.contains("[redacted]"));
    }
    #[test]
    fn test_redact_sk_key() {
        let r = redact("sk-abcdef1234567890abcdef");
        assert!(!r.contains("abcdef1234567890abcdef"));
        assert!(r.contains("[redacted]"));
    }
    #[test]
    fn test_redact_preserves_other_text() {
        let t = "use nvapi-123 to connect to the bridge";
        let r = redact(t);
        assert!(r.contains("[redacted]"));
        assert!(!r.contains("nvapi-123"));
    }

    /// Go: `TestGitignoreProtectsDirectory` in `internal/memory/memory_test.go`
    /// — opening a store writes a `.gitignore` beside the ledger that masks
    /// the whole directory, and the ledger never lands with group/other
    /// access when it exists. The ledger does not exist yet in this port
    /// (no append path), so the mode assertion is skipped exactly as Go skips
    /// it when the file is absent.
    #[test]
    fn test_gitignore_protects_directory() {
        let tmp = temp_dir();
        let store = Store::open(tmp.clone(), "session-a", Config::default()).unwrap();

        let gitignore = tmp.join(".omega").join(".gitignore");
        let content = std::fs::read_to_string(&gitignore).unwrap();
        assert_eq!(content.trim(), "*", "gitignore = {content:?}");

        let ledger = store.ledger_path();
        if let Ok(metadata) = std::fs::metadata(&ledger) {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(
                    metadata.permissions().mode() & 0o077,
                    0,
                    "ledger mode too open: {:04o}",
                    metadata.permissions().mode() & 0o077
                );
            }
        }
        let _ = std::fs::remove_dir_all(tmp);
    }
}
