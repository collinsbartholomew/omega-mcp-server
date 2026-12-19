//! The merge discipline: how a write becomes an append instead of a clobber.
//!
//! # The invariant this file exists to keep
//!
//! A write never consumes the only copy of what was there. Three cases, and
//! only three:
//!
//! | The file is | The writer |
//! |---|---|
//! | absent, or empty but for whitespace | **created** — a fresh document is rendered whole |
//! | present and it parses | **merged** — the tool's own sections are replaced, *every other byte is preserved* |
//! | present and it does not parse | **refused**, naming the path and the reason; the file is left exactly as it was |
//!
//! The third case is why this module parses before it edits and returns an
//! [`Err`] instead of falling back to a whole-file rewrite. A rewrite that
//! "fixes" a file it could not read is how an operator loses their providers.
//!
//! # How "preserved byte-for-byte" is achieved
//!
//! Not by round-tripping through a data model. Re-serialising a JSON or YAML
//! document reformats every key the operator owns — their indentation, their
//! key order, their comments, the quoting style they were written in. So this
//! module does the opposite: it **locates the byte spans the tool owns and edits
//! only those**, leaving every other byte of the file untouched, including bytes
//! this module cannot parse into a model at all.
//!
//! Concretely, for JSON/JSONC a scanner walks the document tracking strings,
//! escapes and (for JSONC) comments, and records the byte span of every member
//! of every object — the root and the tool's section alike. Every span is
//! **absolute**, so a nested object is scanned in place rather than in a
//! substring whose offsets would have to be added back. A replaced entry is one
//! `(start, end, text)` edit; a removed entry is one edit that also swallows
//! exactly one adjacent separator so the remaining members keep their own
//! spacing; an appended entry is one insertion. Nothing else moves.
//!
//! YAML and TOML use the same idea line-wise: a section is a run of lines, an
//! entry is a run of lines inside it, and the runs the tool does not own are
//! copied out verbatim.
//!
//! # Ownership, not name similarity
//!
//! "Same-name-wins inside the tool's block; a name the operator owns outside it
//! is never touched" needs a definition of *the tool's block*. For a section
//! whose members are the operator's own too — `mcpServers` holds the operator's
//! servers as well as the tool's — name shape cannot answer it, so the caller
//! declares ownership: [`SectionPatch::owned`] names the entries the tool
//! believes it put there. Every other member of the section, and every other
//! top-level member of the document, is preserved untouched.
//!
//! That also makes removal honest: a name in `owned` that is not in `entries` is
//! a registration the tool used to write and no longer wants, and it is removed.
//! A name the operator wrote is never removed, because it is not in `owned`.

use std::collections::BTreeSet;

use crate::writers::descriptor::ConfigFormat;

/// One named piece of text the tool wants inside a section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    /// The entry's name.
    pub name: String,
    /// The entry rendered in the document's own syntax, with its leading
    /// indentation and no trailing separator.
    ///
    /// The meaning of `text` is per format, and [`merge`] knows which:
    ///
    /// * **JSON / JSONC** — the `"name": value` pair. The merge splits it at
    ///   the first colon that is outside a string and replaces only the value,
    ///   so the operator's own quoting of the key is never rewritten.
    /// * **YAML** — the `name:` block, key line and body.
    /// * **TOML** — the complete `[section.name]` table.
    /// * **shell rc** — one line of the block's body.
    pub text: String,
}

/// The comment-delimited region a shell rc writer owns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelimitedBlock {
    /// The marker line that opens the block.
    pub begin: String,
    /// The marker line that closes it.
    pub end: String,
    /// The block's body, already wrapped in its markers.
    pub text: String,
}

/// One top-level section the tool owns in a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionPatch {
    /// The top-level member (or TOML table prefix) the tool owns. Empty means
    /// the tool owns the delimited [`SectionPatch::block`] instead, which is how
    /// a shell rc is written.
    pub key: String,
    /// The entry names the tool believes it already owns inside this section.
    pub owned: Vec<String>,
    /// The entries to write.
    pub entries: Vec<Named>,
    /// The section as it appears in a document that does not exist yet, used
    /// only on the fresh path and when the section is absent from an existing
    /// document.
    pub fresh: String,
    /// The delimited region, for [`ConfigFormat::ShellRc`].
    pub block: Option<DelimitedBlock>,
}

impl SectionPatch {
    /// A patch with no entries and no ownership — "the tool owns this section
    /// and there is nothing in it right now", which removes the tool's previous
    /// registrations and nothing else.
    #[must_use]
    pub fn empty(key: impl Into<String>) -> SectionPatch {
        SectionPatch {
            key: key.into(),
            owned: Vec::new(),
            entries: Vec::new(),
            fresh: String::new(),
            block: None,
        }
    }

    /// The names this patch controls: what it writes plus what it believes it
    /// already owns.
    #[must_use]
    pub fn controlled(&self) -> Vec<String> {
        let mut names: BTreeSet<String> = self.entries.iter().map(|e| e.name.clone()).collect();
        names.extend(self.owned.iter().cloned());
        names.into_iter().collect()
    }

    /// Whether this patch names anything at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.key.is_empty()
            && self.block.is_none()
            && self.owned.is_empty()
            && self.entries.is_empty()
    }
}

/// What a merge produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    /// The whole new file.
    pub text: String,
    /// Whether anything changed. `false` is the no-op the idempotence test
    /// bites on: write, read, write again, and the second write changes
    /// nothing.
    pub changed: bool,
    /// The top-level names the merge left byte-for-byte alone.
    pub preserved: Vec<String>,
    /// The entry names inside the tool's sections after the merge.
    pub managed: Vec<String>,
    /// Entries the tool removed because it owned them and no longer wants them.
    pub removed: Vec<String>,
    /// How many leading and trailing bytes of the original document a merge
    /// carried over untouched. A merge of a large file into a small section
    /// reports almost all of it.
    pub preserved_bytes: usize,
}

impl Applied {
    /// An applied result that changed nothing.
    fn untouched(original: &str) -> Applied {
        Applied {
            text: original.to_string(),
            changed: false,
            preserved: Vec::new(),
            managed: Vec::new(),
            removed: Vec::new(),
            preserved_bytes: original.len(),
        }
    }

    fn new(
        original: &str,
        text: String,
        preserved: Vec<String>,
        managed: Vec<String>,
        removed: Vec<String>,
    ) -> Applied {
        let changed = text != original;
        // The byte count is computed from `text` before it is moved into the
        // result, so the borrow ends with the statement that owns it.
        let preserved_bytes = if changed {
            carried_over(original, &text)
        } else {
            original.len()
        };
        Applied {
            text,
            changed,
            preserved,
            managed,
            removed,
            preserved_bytes,
        }
    }
}

/// The number of bytes two documents share as a common prefix and suffix, which
/// is what "how much of the operator's file survived" honestly means.
fn carried_over(before: &str, after: &str) -> usize {
    let max = before.len().min(after.len());
    let mut prefix = 0;
    while prefix < max && before.as_bytes()[prefix] == after.as_bytes()[prefix] {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < max - prefix
        && before.as_bytes()[before.len() - 1 - suffix]
            == after.as_bytes()[after.len() - 1 - suffix]
    {
        suffix += 1;
    }
    prefix + suffix
}

/// Merges `patches` into `original`.
///
/// `original` is `None` when the file does not exist, and `Some("")` /
/// `Some("   \n")` when it exists but is empty; both take the fresh path.
///
/// # Errors
///
/// Returns a message naming the format and the complaint when the file exists
/// and does not parse, and when a section the tool owns holds something that is
/// not a mapping. A section that is a string, a number or a list is the
/// operator's data, and overwriting it is exactly the loss this module refuses.
pub fn merge(
    format: ConfigFormat,
    original: Option<&str>,
    patches: &[SectionPatch],
) -> Result<Applied, String> {
    let existing = original.unwrap_or("");
    match format {
        ConfigFormat::Json | ConfigFormat::Jsonc => merge_json(&format, existing, patches),
        ConfigFormat::Yaml => merge_yaml(&format, existing, patches),
        ConfigFormat::Toml => merge_toml(existing, patches),
        ConfigFormat::ShellRc => merge_shell_rc(existing, patches),
        ConfigFormat::Unsupported(name) => Err(format!(
            "no writer implements the {name} format; the file was not touched"
        )),
    }
}

// ---------------------------------------------------------------------------
// JSON / JSONC
// ---------------------------------------------------------------------------

/// A byte span in a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
    start: usize,
    end: usize,
}

/// One member of a JSON object, with the byte spans around it.
#[derive(Clone, Debug)]
struct JsonMember {
    name: String,
    /// The byte index of the key's opening quote.
    key_start: usize,
    /// The value's byte span.
    value: Span,
    /// The bytes between the previous member's value (or the `{`) and this
    /// member's key: a comma and any whitespace, when there is a predecessor.
    pre: Span,
    /// The bytes between this member's value and the next member's key (or the
    /// `}`): a comma and any whitespace, when there is a successor.
    post: Span,
}

/// A parsed JSON object, holding byte positions rather than values so the
/// caller can edit spans and leave everything else alone.
#[derive(Clone, Debug)]
struct JsonObject {
    open: usize,
    close: usize,
    members: Vec<JsonMember>,
}

impl JsonObject {
    fn find(&self, name: &str) -> Option<usize> {
        self.members.iter().position(|m| m.name == name)
    }

    fn names(&self) -> Vec<String> {
        self.members.iter().map(|m| m.name.clone()).collect()
    }

    /// The indentation the members of this object use, taken from the first
    /// member's own line so an appended member matches the file.
    fn member_indent(&self, src: &str) -> String {
        let anchor = self.members.first().map_or(self.close, |m| m.key_start);
        indent_of(src, anchor)
    }
}

/// The whitespace run on the line that precedes byte `at`.
fn indent_of(src: &str, at: usize) -> String {
    let at = at.min(src.len());
    let line_start = src[..at].rfind('\n').map_or(0, |i| i + 1);
    let prefix = &src[line_start..at];
    if prefix.chars().all(|c| c == ' ' || c == '\t') {
        prefix.to_string()
    } else {
        String::new()
    }
}

/// Walks a JSON (or JSONC) document over its full text, so every span it
/// reports is absolute. `comments` turns on `//` and `/* */` trivia, which is
/// the only difference between the two formats here.
struct Scanner<'a> {
    src: &'a [u8],
    text: &'a str,
    i: usize,
    comments: bool,
}

impl<'a> Scanner<'a> {
    fn new(text: &'a str, comments: bool) -> Scanner<'a> {
        Scanner {
            src: text.as_bytes(),
            text,
            i: 0,
            comments,
        }
    }

    /// A scanner positioned at an absolute byte offset into the same text.
    fn at(mut self, offset: usize) -> Scanner<'a> {
        self.i = offset;
        self
    }

    fn eof(&self) -> bool {
        self.i >= self.src.len()
    }

    fn cur(&self) -> Option<u8> {
        self.src.get(self.i).copied()
    }

    /// Skips whitespace and, in JSONC, comments.
    fn trivia(&mut self) {
        loop {
            match self.cur() {
                Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r') => self.i += 1,
                Some(b'/') if self.comments => match self.src.get(self.i + 1) {
                    Some(b'/') => {
                        while !self.eof() && self.cur() != Some(b'\n') {
                            self.i += 1;
                        }
                    }
                    Some(b'*') => {
                        self.i += 2;
                        loop {
                            if self.eof() {
                                break;
                            }
                            if self.cur() == Some(b'*')
                                && self.src.get(self.i + 1).copied() == Some(b'/')
                            {
                                self.i += 2;
                                break;
                            }
                            self.i += 1;
                        }
                    }
                    _ => return,
                },
                _ => return,
            }
        }
    }

    /// Reads a string literal and returns its decoded value. Assumes the current
    /// byte is `"`.
    fn string(&mut self) -> Result<String, String> {
        if self.cur() != Some(b'"') {
            return Err(format!("expected a string at byte {}", self.i));
        }
        let start = self.i;
        self.i += 1;
        loop {
            match self.cur() {
                None => return Err("the document ends inside a string".to_string()),
                Some(b'\\') => self.i = (self.i + 2).min(self.src.len()),
                Some(b'"') => {
                    self.i += 1;
                    break;
                }
                _ => self.i += 1,
            }
        }
        serde_json::from_slice(&self.src[start..self.i])
            .map_err(|e| format!("the key at byte {start} is not a valid string: {e}"))
    }

    /// Skips one value of any shape.
    fn value(&mut self) -> Result<(), String> {
        match self.cur() {
            Some(b'"') => self.string().map(|_| ()),
            Some(b'{') => self.object_discard(),
            Some(b'[') => self.array_discard(),
            Some(b'-') | Some(b'0'..=b'9') | Some(b't') | Some(b'f') | Some(b'n') => self.literal(),
            other => Err(format!(
                "unexpected byte {other:?} where a value was expected at byte {}",
                self.i
            )),
        }
    }

    fn literal(&mut self) -> Result<(), String> {
        let start = self.i;
        while !self.eof() && !matches!(self.cur(), Some(b',') | Some(b'}') | Some(b']')) {
            self.i += 1;
        }
        if start == self.i {
            return Err(format!("a value was expected at byte {start}"));
        }
        Ok(())
    }

    fn array_discard(&mut self) -> Result<(), String> {
        self.i += 1;
        loop {
            self.trivia();
            match self.cur() {
                None => return Err("the document ends inside an array".to_string()),
                Some(b']') => {
                    self.i += 1;
                    return Ok(());
                }
                Some(b',') => self.i += 1,
                _ => self.value()?,
            }
        }
    }

    /// Skips an object without recording its members.
    fn object_discard(&mut self) -> Result<(), String> {
        self.i += 1;
        loop {
            self.trivia();
            match self.cur() {
                None => return Err("the document ends inside an object".to_string()),
                Some(b'}') => {
                    self.i += 1;
                    return Ok(());
                }
                Some(b',') => self.i += 1,
                Some(b'"') => {
                    self.string()?;
                    self.trivia();
                    if self.cur() != Some(b':') {
                        return Err(format!("expected ':' at byte {}", self.i));
                    }
                    self.i += 1;
                    self.trivia();
                    self.value()?;
                }
                other => {
                    return Err(format!(
                        "unexpected byte {other:?} inside an object at byte {}",
                        self.i
                    ));
                }
            }
        }
    }

    /// Reads the object the scanner is sitting on, recording every member's byte
    /// span in absolute coordinates.
    fn object(&mut self) -> Result<JsonObject, String> {
        if self.cur() != Some(b'{') {
            return Err(format!("expected an object at byte {}", self.i));
        }
        let open = self.i;
        self.i += 1;
        let mut members: Vec<JsonMember> = Vec::new();
        loop {
            self.trivia();
            match self.cur() {
                None => return Err("the document ends inside an object".to_string()),
                Some(b'}') => {
                    let close = self.i;
                    self.i += 1;
                    return Ok(finish(open, close, members));
                }
                Some(b',') => self.i += 1,
                Some(b'"') => {
                    let key_start = self.i;
                    let name = self.string()?;
                    self.trivia();
                    if self.cur() != Some(b':') {
                        return Err(format!("expected ':' after {name:?} at byte {}", self.i));
                    }
                    self.i += 1;
                    self.trivia();
                    let start = self.i;
                    self.value()?;
                    members.push(JsonMember {
                        name,
                        key_start,
                        value: Span { start, end: self.i },
                        pre: Span { start: 0, end: 0 },
                        post: Span { start: 0, end: 0 },
                    });
                }
                Some(other) => {
                    return Err(format!(
                        "unexpected byte {other:?} inside an object at byte {}",
                        self.i
                    ));
                }
            }
        }
    }
}

/// Fills in the `pre`/`post` spans, which depend on the member after this one.
fn finish(open: usize, close: usize, mut members: Vec<JsonMember>) -> JsonObject {
    // Each member's `pre` starts where the previous member's value ends and its
    // `post` ends where the next member's value starts, so the spans depend on
    // the neighbours and cannot be read through the mutable borrow that writes
    // them. They are collected from the immutable view first, then applied.
    let spans: Vec<(usize, usize)> = (0..members.len())
        .map(|idx| {
            let pre_start = if idx == 0 {
                open + 1
            } else {
                members[idx - 1].value.end
            };
            let post_end = if idx + 1 == members.len() {
                close
            } else {
                // The *next member's key*, not its value: the post span is the
                // separator that follows this member's value, and a removal
                // that swallowed the successor's key would splice the tool's
                // new value onto the predecessor's name.
                members[idx + 1].key_start
            };
            (pre_start, post_end)
        })
        .collect();
    for (member, (pre_start, post_end)) in members.iter_mut().zip(spans) {
        member.pre = Span {
            start: pre_start,
            end: member.key_start,
        };
        member.post = Span {
            start: member.value.end,
            end: post_end,
        };
    }
    JsonObject {
        open,
        close,
        members,
    }
}

/// The edits to apply to a document, collected then applied right-to-left so
/// earlier byte positions stay valid.
#[derive(Default)]
struct Edits(Vec<(usize, usize, String)>);

impl Edits {
    fn replace(&mut self, start: usize, end: usize, text: impl Into<String>) {
        self.0.push((start, end, text.into()));
    }

    fn apply(self, src: &str) -> String {
        let mut edits = self.0;
        // Right-to-left, and for equal starts the longer span first, so an
        // insertion at the same offset as an edit cannot be shifted by it.
        edits.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
        let mut out = src.to_string();
        for (start, end, text) in edits {
            out.replace_range(start..end, &text);
        }
        out
    }
}

/// The whitespace-separated pair `"name": value` split at the colon that is
/// outside any string. A value holding a URL must not be split at the colon
/// inside it, which is why this is a scan and not a `find(':')`.
fn split_json_pair(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut in_string = false;
    while i < bytes.len() {
        match bytes[i] {
            b'"' if !in_string => in_string = true,
            b'"' if in_string => in_string = false,
            b':' if !in_string => {
                return Some(trim_trailing_comma(text[i + 1..].trim()));
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Drops exactly one trailing comma, if the rendered text carries one.
fn trim_trailing_comma(text: &str) -> String {
    let trimmed = text.trim_end();
    match trimmed.strip_suffix(',') {
        Some(stripped) => stripped.trim_end().to_string(),
        None => trimmed.to_string(),
    }
}

/// Prefixes every continuation line of a rendered value with `indent`, leaving
/// its first line where the caller puts it.
///
/// This is what makes the second write a no-op. A value rendered by
/// [`crate::writers::render`] carries two-space relative indentation; the
/// document it lands in has its own absolute depth, so the relative lines are
/// shifted by the depth of the member they belong to. Written once with that
/// shift and read back with it, the bytes are the same.
fn reindent(text: &str, indent: &str) -> String {
    if indent.is_empty() {
        return text.to_string();
    }
    let mut out = String::new();
    for (idx, line) in text.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
            if !line.trim().is_empty() {
                out.push_str(indent);
            }
            out.push_str(line);
        } else {
            out.push_str(line);
        }
    }
    out
}

/// The indentation the members of an object use, measured from the document.
///
/// An empty object has no member to measure, so the caller's own guess stands.
fn measured_member_indent(src: &str, members: &[JsonMember], fallback: &str) -> String {
    members
        .first()
        .map_or_else(|| fallback.to_string(), |m| indent_of(src, m.key_start))
}

/// Inserts a member into an object that does not have it, matching the file's
/// own member indentation.
fn insert_member(
    edits: &mut Edits,
    obj: &JsonObject,
    src: &str,
    name: &str,
    value_text: &str,
    member_indent: &str,
) {
    let pair = format!("\"{name}\": {value_text}");
    match obj.members.last() {
        Some(last) => edits.replace(
            last.value.end,
            last.value.end,
            format!(",\n{member_indent}{pair}"),
        ),
        None => {
            let base = indent_of(src, obj.open);
            let inner = if member_indent.is_empty() {
                "  ".to_string()
            } else {
                member_indent.to_string()
            };
            edits.replace(
                obj.open + 1,
                obj.open + 1,
                format!("\n{inner}{pair}\n{base}"),
            );
        }
    }
}

/// Removes a run of members with **one** edit, taking exactly one adjacent
/// separator with it so the remaining members keep their own spacing.
///
/// One edit per run is not a cosmetic choice. Removing two adjacent members
/// with one edit each produces two spans that overlap — the second member's
/// "comma before it" *is* the first member's "comma after it" — and applying
/// both right-to-left would then splice against an offset that has already
/// moved. A run is one span, so no two removal edits can overlap.
fn remove_run(edits: &mut Edits, obj: &JsonObject, run: &[usize]) {
    let Some(&lo) = run.first() else { return };
    let Some(&hi) = run.last() else { return };
    let first = &obj.members[lo];
    let last = &obj.members[hi];
    if run.len() == obj.members.len() {
        // Every member goes: the object becomes `{}`.
        edits.replace(first.pre.start, last.post.end, "");
    } else if hi + 1 == obj.members.len() {
        // The run reaches the end: drop it with the comma before it.
        edits.replace(first.pre.start, last.value.end, "");
    } else {
        // The run stops short: drop it with the comma after it, which leaves
        // the predecessor's own comma and the successor's own indentation
        // exactly where they were. The span starts at the member's *key*, not
        // its value: removing the value alone would strand the key with
        // nothing after its colon.
        edits.replace(first.key_start, last.post.end, "");
    }
}

/// Merges into a JSON or JSONC document.
///
/// Two passes, because two kinds of edit cannot share an offset safely. The
/// first replaces the values of entries the tool owns and deletes the runs it no
/// longer wants — all absolute, all disjoint. The second re-scans the result and
/// appends whatever is still missing, so an insertion never lands inside a span
/// the first pass removed.
fn merge_json(
    format: &ConfigFormat,
    existing: &str,
    patches: &[SectionPatch],
) -> Result<Applied, String> {
    let comments = matches!(format, ConfigFormat::Jsonc);

    // Parse before editing. A file that does not parse is refused here, so the
    // caller never reaches the splice and the only copy of it survives.
    validate_json(existing, comments)?;

    if existing.trim().is_empty() {
        return Ok(fresh_json(patches, existing));
    }

    let mut scanner = Scanner::new(existing, comments);
    scanner.trivia();
    if scanner.eof() {
        return Ok(fresh_json(patches, existing));
    }
    let root = scanner.object()?;
    let root_names = root.names();

    // --- Pass one: replace and remove. ------------------------------------
    let mut edits = Edits::default();
    let mut managed: Vec<String> = Vec::new();
    let mut removed: Vec<String> = Vec::new();
    let mut touched: Vec<String> = Vec::new();

    for patch in patches {
        if patch.key.is_empty() || patch.is_empty() {
            continue;
        }
        touched.push(patch.key.clone());

        let Some(section_index) = root.find(&patch.key) else {
            managed.extend(patch.entries.iter().map(|e| e.name.clone()));
            continue;
        };

        // Scanned in place at an absolute offset, so the spans below land in the
        // whole document rather than in a substring whose offsets would have to
        // be added back.
        let start = root.members[section_index].value.start;
        let section_object = Scanner::new(existing, comments).at(start).object()?;
        let section_names = section_object.names();
        // The depth this section's members actually sit at, measured from the
        // document. A value replaced here is shifted by it, which is what makes
        // a second write produce the same bytes.
        let member_indent = measured_member_indent(
            existing,
            &section_object.members,
            &format!(
                "{}  ",
                indent_of(existing, root.members[section_index].key_start)
            ),
        );

        let controlled: BTreeSet<String> = patch.controlled().into_iter().collect();
        let wanted: BTreeSet<String> = patch.entries.iter().map(|e| e.name.clone()).collect();

        // Entries the tool owned before and no longer wants are removed, one
        // edit per contiguous run.
        let mut run: Vec<usize> = Vec::new();
        for (idx, name) in section_names.iter().enumerate() {
            if controlled.contains(name) && !wanted.contains(name) {
                run.push(idx);
                removed.push(name.clone());
            }
        }
        if !run.is_empty() {
            remove_run(&mut edits, &section_object, &run);
        }

        // Entries the tool writes: same-name-wins inside its own section.
        for entry in &patch.entries {
            let Some(idx) = section_object.find(&entry.name) else {
                continue;
            };
            let value = split_json_pair(&entry.text).ok_or_else(|| {
                format!(
                    "the rendered entry for {:?} is not a \"name\": value pair; the file was not touched",
                    entry.name
                )
            })?;
            let span = section_object.members[idx].value;
            let value = reindent(&value, &member_indent);
            edits.replace(span.start, span.end, value);
        }
        // Whether an entry was already there or is about to be appended, the
        // tool owns it after this write.
        managed.extend(patch.entries.iter().map(|e| e.name.clone()));
    }

    let staged = edits.apply(existing);

    // --- Pass two: append what is still missing. --------------------------
    let text = append_missing(comments, &staged, patches)?;

    let preserved: Vec<String> = root_names
        .into_iter()
        .filter(|name| !touched.contains(name))
        .collect();
    Ok(Applied::new(existing, text, preserved, managed, removed))
}

/// Appends the sections and entries the staged document does not have yet, in
/// one edit per object so an append never collides with another append.
fn append_missing(
    comments: bool,
    staged: &str,
    patches: &[SectionPatch],
) -> Result<String, String> {
    let mut scanner = Scanner::new(staged, comments);
    scanner.trivia();
    if scanner.eof() {
        return Ok(staged.to_string());
    }
    let root = scanner.object()?;
    let mut edits = Edits::default();
    let indent = root.member_indent(staged);
    let section_indent = format!("{indent}  ");

    for patch in patches {
        if patch.key.is_empty() || patch.is_empty() {
            continue;
        }
        let Some(section_index) = root.find(&patch.key) else {
            if patch.fresh.trim().is_empty() {
                continue;
            }
            // `fresh` carries the section's own key, and `insert_member` writes
            // that key, so the key is split off here — the same split the entry
            // path does — or the member lands as `"key": "key": {…}` and the
            // document no longer parses.
            let value = split_json_pair(patch.fresh.trim()).ok_or_else(|| {
                format!(
                    "the rendered section for {:?} is not a \"key\": value pair; the file was not touched",
                    patch.key
                )
            })?;
            let rendered = reindent(&value, &section_indent);
            insert_member(
                &mut edits,
                &root,
                staged,
                &patch.key,
                &rendered,
                &section_indent,
            );
            continue;
        };

        let start = root.members[section_index].value.start;
        let section_object = Scanner::new(staged, comments).at(start).object()?;
        let missing: Vec<&Named> = patch
            .entries
            .iter()
            .filter(|entry| section_object.find(&entry.name).is_none())
            .collect();
        if missing.is_empty() {
            continue;
        }
        // The depth the section's own members sit at, measured from the staged
        // document, so an appended entry lines up with the ones already there
        // and a later write reads back the same bytes.
        let entry_indent = measured_member_indent(
            staged,
            &section_object.members,
            &format!(
                "{}  ",
                indent_of(staged, root.members[section_index].key_start)
            ),
        );
        // One insertion carrying every missing entry, in order. Two insertions
        // at the same offset would land in reverse order.
        let mut pair = String::new();
        for entry in &missing {
            let value = split_json_pair(&entry.text).ok_or_else(|| {
                format!(
                    "the rendered entry for {:?} is not a \"name\": value pair; the file was not touched",
                    entry.name
                )
            })?;
            let value = reindent(&value, &entry_indent);
            if !pair.is_empty() {
                pair.push('\n');
            }
            pair.push_str(&format!(",\n{entry_indent}\"{}\": {value}", entry.name));
        }
        match section_object.members.last() {
            Some(last) => edits.replace(last.value.end, last.value.end, pair),
            None => {
                let base = indent_of(staged, section_object.open);
                // `pair` opens with a comma for a predecessor that is not
                // there, so it is dropped and the members sit between the
                // braces on their own lines.
                let body = pair.strip_prefix(',').unwrap_or(&pair);
                edits.replace(
                    section_object.open + 1,
                    section_object.close,
                    format!("{body}\n{base}"),
                );
            }
        }
    }

    Ok(edits.apply(staged))
}

/// The fresh path: a whole document, or nothing when there is nothing to write.
fn fresh_json(patches: &[SectionPatch], existing: &str) -> Applied {
    let mut body = String::new();
    for patch in patches {
        if patch.key.is_empty() || patch.fresh.trim().is_empty() {
            continue;
        }
        if !body.is_empty() {
            body.push_str(",\n");
        }
        body.push_str(patch.fresh.trim());
    }
    if body.is_empty() {
        return Applied::untouched(existing);
    }
    Applied::new(
        existing,
        format!("{{\n{body}\n}}\n"),
        Vec::new(),
        patches
            .iter()
            .flat_map(|p| p.entries.iter().map(|e| e.name.clone()))
            .collect(),
        Vec::new(),
    )
}

/// Validates that a JSON/JSONC document parses, returning the complaint.
fn validate_json(src: &str, comments: bool) -> Result<(), String> {
    if src.trim().is_empty() {
        return Ok(());
    }
    let candidate = if comments {
        strip_json_comments(src)
    } else {
        src.to_string()
    };
    if candidate.trim().is_empty() {
        return Ok(());
    }
    serde_json::from_str::<serde_json::Value>(&candidate)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Blanks out JSONC comments so the document can be fed to a strict JSON parser
/// for validation, without moving any other byte.
///
/// `pub(crate)` because the per-client writers assert on the bytes they left on
/// disk, and a JSONC file's comments make a strict parse of those bytes fail:
/// they strip with this rather than keep a private copy each.
#[allow(dead_code)]
pub(crate) fn strip_json_comments(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut in_string = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            out.push(b as char);
            if b == b'\\' && i + 1 < bytes.len() {
                out.push(bytes[i + 1] as char);
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => {
                in_string = true;
                out.push(b as char);
                i += 1;
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i < bytes.len() && !(bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/')) {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
            }
            _ => {
                out.push(b as char);
                i += 1;
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// YAML
// ---------------------------------------------------------------------------

/// Splits a document into lines without losing the trailing-newline state. Any
/// `\r` of a CRLF file stays inside its line, so rejoining is byte-exact.
fn lines_of(src: &str) -> (Vec<String>, bool) {
    let trailing = src.ends_with('\n');
    let body = if trailing {
        &src[..src.len().saturating_sub(1)]
    } else {
        src
    };
    (body.split('\n').map(str::to_string).collect(), trailing)
}

fn join_lines(lines: &[String], trailing: bool) -> String {
    let mut out = lines.join("\n");
    if trailing && !lines.is_empty() {
        out.push('\n');
    }
    out
}

/// The indentation of a line, in bytes.
fn line_indent(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

/// Splits rendered entry text into lines, dropping trailing empty ones.
fn entry_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    lines
}

/// The rendered entry's lines at the section's own child indentation.
///
/// The entry's own leading indentation is stripped first, because a rendered
/// entry arrives in either of two shapes — the form `render` emits for a
/// top-level section, whose body already sits two spaces under its key, and the
/// bare `- `-led form a sequence item carries. Prefixing the child indent onto
/// text that already carries its own would place the entry one level deeper
/// than the section it belongs to, where YAML reads it as a key inside the
/// sibling above it.
fn indented(text: &str, indent: usize) -> Vec<String> {
    let pad = " ".repeat(indent);
    let lines = entry_lines(text);
    let common = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line_indent(line))
        .min()
        .unwrap_or(0);
    lines
        .into_iter()
        .map(|line| {
            if line.trim().is_empty() {
                String::new()
            } else {
                format!("{pad}{}", &line[common..])
            }
        })
        .collect()
}

/// The indentation a section's children use: the first child's own, or two
/// spaces deeper than the section key when the section is empty.
fn yaml_child_indent(lines: &[String], start: usize, end: usize) -> usize {
    for i in (start + 1)..end {
        let line = &lines[i];
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        return line_indent(line);
    }
    2
}

/// Merges into a YAML document.
fn merge_yaml(
    format: &ConfigFormat,
    existing: &str,
    patches: &[SectionPatch],
) -> Result<Applied, String> {
    let fresh = existing.trim().is_empty();

    // Parse before editing: serde_yaml speaks the clients' own grammar, so a
    // file it rejects is refused rather than rewritten.
    if !fresh {
        let parsed: serde_yaml::Value = serde_yaml::from_str(existing)
            .map_err(|e| format!("the existing {} file does not parse: {e}", format.as_str()))?;
        if !parsed.is_mapping() && !parsed.is_null() {
            return Err(format!(
                "the existing {} file is not a mapping at its top level, so the tool has no section to merge into; the file was not touched",
                format.as_str()
            ));
        }
    }

    if fresh {
        let mut body = String::new();
        for patch in patches {
            if !patch.fresh.trim().is_empty() {
                body.push_str(patch.fresh.trim_end());
                body.push('\n');
            }
        }
        return Ok(Applied::new(
            existing,
            body,
            Vec::new(),
            patches
                .iter()
                .flat_map(|p| p.entries.iter().map(|e| e.name.clone()))
                .collect(),
            Vec::new(),
        ));
    }

    let (mut lines, trailing) = lines_of(existing);
    let mut managed: Vec<String> = Vec::new();
    let mut removed: Vec<String> = Vec::new();
    let mut owned_sections: Vec<String> = Vec::new();

    for patch in patches {
        if patch.key.is_empty() || patch.is_empty() {
            continue;
        }
        owned_sections.push(patch.key.clone());
        let Some((start, end)) = yaml_section(&lines, &patch.key) else {
            // Absent: append the whole section at the end of the document,
            // preceded by a blank line, leaving everything above it alone.
            let rendered = patch.fresh.trim_end().to_string();
            if !rendered.is_empty() {
                let mut addition = vec![String::new()];
                addition.extend(entry_lines(&rendered));
                let at = lines.len();
                lines.splice(at..at, addition);
            }
            managed.extend(patch.entries.iter().map(|e| e.name.clone()));
            continue;
        };

        let controlled: BTreeSet<String> = patch.controlled().into_iter().collect();
        let wanted: BTreeSet<String> = patch.entries.iter().map(|e| e.name.clone()).collect();

        // A section is either a mapping of named children or a sequence of
        // items that name themselves. Goose's `extensions` is the sequence
        // case, and it is the same algorithm with a different way of finding
        // an item's name.
        let (children, child_indent) = match yaml_children(&lines, start, end) {
            Some(children) => (children, yaml_child_indent(&lines, start, end)),
            None => (
                yaml_seq_children(&lines, start, end),
                yaml_child_indent(&lines, start, end),
            ),
        };

        // Bottom-up, so the earlier line indices stay valid while splicing.
        let mut ops: Vec<(usize, usize, Vec<String>)> = Vec::new();
        let mut whole_section: Vec<&str> = Vec::new();
        for (child_start, child_end, name) in &children {
            if controlled.contains(name) && !wanted.contains(name) {
                ops.push((*child_start, *child_end, Vec::new()));
                removed.push(name.clone());
            }
        }
        for entry in &patch.entries {
            // An entry whose text is the section itself — the shape `render`
            // emits for a top-level section, whose body rides inside its key
            // line — is the section's whole content, not one more child of it.
            // Treating it as a child would nest the section's key inside
            // itself. Its body replaces the section's body, which is what
            // makes the second write a no-op.
            if let Some(body) = yaml_own_body(&entry.text, &patch.key) {
                ops.push((start + 1, end, indented(&body, child_indent)));
                whole_section.push(&entry.name);
                managed.push(entry.name.clone());
                continue;
            }
            if let Some(idx) = children.iter().position(|(_, _, n)| n == &entry.name) {
                let (s, e, _) = children[idx];
                ops.push((s, e, indented(&entry.text, child_indent)));
            }
            managed.push(entry.name.clone());
        }
        ops.sort_by(|a, b| b.0.cmp(&a.0));
        for (s, e, replacement) in ops {
            lines.splice(s..e, replacement);
        }

        // Anything the tool writes but the section did not have is appended
        // inside the section, at the position the section now ends at. An
        // entry that stands for the section itself is already accounted for.
        let missing: Vec<&Named> = patch
            .entries
            .iter()
            .filter(|entry| {
                !whole_section.contains(&entry.name.as_str())
                    && !children.iter().any(|(_, _, n)| n == &entry.name)
            })
            .collect();
        if !missing.is_empty() {
            let at = yaml_section(&lines, &patch.key).map_or(lines.len(), |(_, end)| end);
            let mut addition: Vec<String> = Vec::new();
            if at > 0 && !lines[at - 1].trim().is_empty() {
                addition.push(String::new());
            }
            for entry in &missing {
                addition.extend(indented(&entry.text, child_indent));
            }
            lines.splice(at..at, addition);
        }
    }

    let text = join_lines(&lines, trailing);
    let preserved = yaml_top_level_names(&lines)
        .into_iter()
        .filter(|name| !owned_sections.contains(name))
        .collect();
    Ok(Applied::new(existing, text, preserved, managed, removed))
}

/// The line range of a top-level YAML mapping key: `[start, end)`, with trailing
/// blank lines excluded so they stay with the document around the section.
fn yaml_section(lines: &[String], key: &str) -> Option<(usize, usize)> {
    let mut i = 0;
    while i < lines.len() {
        let line = &lines[i];
        let trimmed = line.trim_start();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with('%')
            || trimmed.starts_with("---")
        {
            i += 1;
            continue;
        }
        if line_indent(line) != 0 {
            // Indentation before any top-level key: not a mapping this tool can
            // merge into.
            return None;
        }
        if trimmed.starts_with('-') {
            return None; // a sequence, not a mapping
        }
        let name = yaml_key(trimmed)?;
        let start = i;
        let mut end = i + 1;
        while end < lines.len() {
            let next = &lines[end];
            let next_trimmed = next.trim_start();
            if next_trimmed.is_empty() || line_indent(next) > 0 || next_trimmed.starts_with('#') {
                end += 1;
            } else {
                break;
            }
        }
        while end > start + 1 && lines[end - 1].trim().is_empty() {
            end -= 1;
        }
        if name == key {
            return Some((start, end));
        }
        i = end.max(start + 1);
    }
    None
}

/// The `(start, end, name)` of every child of a YAML section whose body is a
/// mapping. Leading comment lines travel with the child that follows them, so a
/// comment the operator wrote above their own server is not orphaned by a
/// merge.
///
/// `None` when the body is not a mapping at all — a sequence, which
/// [`yaml_seq_children`] handles, or a scalar, which the caller leaves alone.
fn yaml_children(
    lines: &[String],
    start: usize,
    end: usize,
) -> Option<Vec<(usize, usize, String)>> {
    let mut children: Vec<(usize, usize, String)> = Vec::new();
    let mut pending: Option<usize> = None;
    let mut i = start + 1;
    while i < end {
        let line = &lines[i];
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }
        if trimmed.starts_with('#') {
            pending.get_or_insert(i);
            i += 1;
            continue;
        }
        if trimmed.starts_with('-') {
            // A sequence body: not a mapping section.
            return None;
        }
        let Some(name) = yaml_key(trimmed) else {
            i += 1;
            continue;
        };
        let child_start = pending.take().unwrap_or(i);
        let indent = line_indent(line);
        let mut child_end = i + 1;
        while child_end < end {
            let next = &lines[child_end];
            let next_trimmed = next.trim_start();
            if next_trimmed.is_empty() || line_indent(next) > indent {
                child_end += 1;
            } else {
                break;
            }
        }
        while child_end > child_start + 1 && lines[child_end - 1].trim().is_empty() {
            child_end -= 1;
        }
        children.push((child_start, child_end, name));
        i = child_end;
    }
    Some(children)
}

/// The `(start, end, name)` of every item of a YAML section whose body is a
/// sequence, which is how goose's `extensions` holds its registrations.
///
/// An item names itself with a `name:` field rather than being a mapping key, so
/// the name is read out of the item's first line (or the line after a bare `-`).
fn yaml_seq_children(lines: &[String], start: usize, end: usize) -> Vec<(usize, usize, String)> {
    let mut items: Vec<(usize, usize, String)> = Vec::new();
    let mut dash_indent: Option<usize> = None;
    let mut item_start: Option<usize> = None;
    let mut name = String::new();

    let mut i = start + 1;
    while i < end {
        let line = &lines[i];
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }
        // A dash at the sequence's own indent opens the next item. A dash DEEPER
        // than that is a nested list inside the current item's field — goose's
        // `args` entries — and opening an item on it would truncate the item
        // it belongs to, which is what made the second write splice its tail
        // back beside itself.
        let is_item =
            trimmed.starts_with('-') && dash_indent.is_none_or(|ind| line_indent(line) == ind);
        if is_item {
            close_seq_item(
                &mut items,
                lines,
                item_start.take(),
                std::mem::take(&mut name),
                i,
            );
            dash_indent = Some(line_indent(line));
            item_start = Some(i);
            name = yaml_field(trimmed.trim_start_matches('-').trim_start(), "name")
                .unwrap_or_default();
            i += 1;
            continue;
        }
        // A continuation line of the current item.
        if item_start.is_some() && dash_indent.is_some_and(|ind| line_indent(line) > ind) {
            if name.is_empty() {
                name = yaml_field(trimmed, "name").unwrap_or_default();
            }
            i += 1;
            continue;
        }
        break;
    }
    close_seq_item(&mut items, lines, item_start, name, end);
    items
}

/// Closes the item that started at `item_start`, trimming trailing blank lines
/// so they stay with the document around the sequence.
fn close_seq_item(
    items: &mut Vec<(usize, usize, String)>,
    lines: &[String],
    item_start: Option<usize>,
    name: String,
    end: usize,
) {
    let Some(s) = item_start else { return };
    let mut e = end;
    while e > s + 1 && lines[e - 1].trim().is_empty() {
        e -= 1;
    }
    items.push((s, e, name));
}

/// The value of `field:` on a line whose trimmed text starts with that field.
fn yaml_field(line: &str, field: &str) -> Option<String> {
    let prefix = format!("{field}:");
    let rest = line.strip_prefix(&prefix)?.trim_start();
    if rest.is_empty() {
        return Some(String::new());
    }
    Some(
        rest.strip_prefix('"')
            .and_then(|s| s.rfind('"').map(|i| s[..i].to_string()))
            .or_else(|| {
                rest.strip_prefix('\'')
                    .and_then(|s| s.rfind('\'').map(|i| s[..i].to_string()))
            })
            .unwrap_or_else(|| rest.to_string()),
    )
}

/// The top-level keys of a YAML document, in order.
fn yaml_top_level_names(lines: &[String]) -> Vec<String> {
    let mut names = Vec::new();
    for line in lines {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') || line_indent(line) != 0 {
            continue;
        }
        if let Some(name) = yaml_key(trimmed) {
            names.push(name);
        }
    }
    names
}

/// The key of a `key:` line, quotes stripped. `None` when the line is not a
/// mapping entry — `key:value` is a scalar in YAML, not a mapping entry.
fn yaml_key(trimmed: &str) -> Option<String> {
    let colon = trimmed.find(':')?;
    let head = trimmed[..colon].trim_end();
    let tail = &trimmed[colon + 1..];
    if head.is_empty() || !(tail.is_empty() || tail.starts_with([' ', '\t'])) {
        return None;
    }
    let unquoted = head
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| head.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
        .unwrap_or(head);
    Some(unquoted.to_string())
}

/// The body of an entry whose text is the section itself, or `None` when the
/// text is a child-shaped entry.
///
/// `render` emits a top-level section as its key line followed by its body, and
/// that whole block is what both `fresh` and the entry carry. A caller reading
/// the file back hands the same block to the merge as an entry, so the merge
/// has to recognise it: the body belongs under the section's key that is
/// already on disk, and inserting the key a second time nests the section
/// inside itself.
fn yaml_own_body(text: &str, key: &str) -> Option<String> {
    let lines = entry_lines(text);
    let first = lines.first()?.trim_start();
    if yaml_key(first)? != key {
        return None;
    }
    Some(lines[1..].join("\n"))
}

// ---------------------------------------------------------------------------
// TOML
// ---------------------------------------------------------------------------

/// One `[header]` region of a TOML document.
#[derive(Clone, Debug)]
struct TomlRegion {
    /// The name inside the brackets, which is the whole dotted path for a
    /// top-level table and `section.entry` for a sub-table.
    path: String,
    /// The first line of the region.
    start: usize,
}

impl TomlRegion {
    /// The entry name with the `prefix.` removed, for a region under
    /// `[prefix.]`. `None` when the region is not under the prefix.
    fn entry_under(&self, prefix: &str) -> Option<String> {
        self.path
            .strip_prefix(prefix)
            .map(|rest| rest.trim_start_matches('.').to_string())
            .filter(|rest| !rest.is_empty() && !rest.contains('.'))
    }
}

/// Scans a TOML document's table regions.
///
/// There is no TOML parser in this workspace's dependency set, so "does it
/// parse" is answered structurally: the scan tracks bracket depth and
/// multi-line strings, and refuses on anything it cannot account for (a header
/// that is never closed, a file that ends inside a multi-line string). That is
/// a weaker check than a grammar and it is stated here rather than hidden: a
/// malformed value inside a table the tool does not own passes this scan
/// untouched, which is the safe direction — the tool neither reads nor rewrites
/// it.
fn scan_toml(lines: &[String]) -> Result<Vec<TomlRegion>, String> {
    let mut regions: Vec<TomlRegion> = Vec::new();
    let mut depth: isize = 0;
    let mut in_string: Option<char> = None;

    for (idx, line) in lines.iter().enumerate() {
        if let Some(quote) = in_string {
            if line.contains(&triple(quote)) {
                in_string = None;
            }
            continue;
        }
        if depth == 0 {
            let trimmed = line.trim_start();
            if trimmed.starts_with('[') {
                let Some(closing) = trimmed.rfind(']') else {
                    return Err(format!(
                        "line {} opens a table header that is never closed: {}",
                        idx + 1,
                        line.trim()
                    ));
                };
                let header = trimmed[..=closing].trim().to_string();
                let path = header
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .trim()
                    .to_string();
                regions.push(TomlRegion { path, start: idx });
            }
        }
        depth = scan_toml_line(line, &mut in_string).max(0);
    }
    if in_string.is_some() {
        return Err("the file ends inside a multi-line string".to_string());
    }
    Ok(regions)
}

fn triple(quote: char) -> String {
    quote.to_string().repeat(3)
}

/// Updates the bracket depth for one line, reporting whether a multi-line
/// string opens on it. Strings and `#` comments are skipped so a bracket inside
/// either does not move the depth.
fn scan_toml_line(line: &str, in_string: &mut Option<char>) -> isize {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut delta: isize = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'#' {
            break;
        }
        if b == b'"' || b == b'\'' {
            let quote = b as char;
            if line[i..].starts_with(&triple(quote)) {
                let run = triple(quote);
                let after = i + 3;
                if line[after..].contains(&run) {
                    // Opens and closes on this line.
                    i = after + line[after..].find(&run).unwrap_or(0) + run.len();
                    continue;
                }
                *in_string = Some(quote);
                break;
            }
            // A single-quoted run: skip to its close.
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        match b {
            b'[' | b'{' => delta += 1,
            b']' | b'}' => delta -= 1,
            _ => {}
        }
        i += 1;
    }
    delta
}

/// The exclusive end line of the region starting at `start`.
fn region_end(regions: &[TomlRegion], total: usize, start: usize) -> usize {
    regions
        .iter()
        .find(|r| r.start > start)
        .map_or(total, |r| r.start)
}

/// Merges into a TOML document. The tool owns the `[<mcp_key>.<name>]` tables;
/// every other table, key and comment is copied out verbatim.
fn merge_toml(existing: &str, patches: &[SectionPatch]) -> Result<Applied, String> {
    let fresh = existing.trim().is_empty();
    if fresh {
        let mut body = String::new();
        for patch in patches {
            if !patch.fresh.trim().is_empty() {
                body.push_str(patch.fresh.trim_end());
                body.push('\n');
            }
        }
        return Ok(Applied::new(
            existing,
            body,
            Vec::new(),
            patches
                .iter()
                .flat_map(|p| p.entries.iter().map(|e| e.name.clone()))
                .collect(),
            Vec::new(),
        ));
    }

    let (mut lines, trailing) = lines_of(existing);
    let regions = scan_toml(&lines)?;
    let mut managed: Vec<String> = Vec::new();
    let mut removed: Vec<String> = Vec::new();
    let mut preserved: BTreeSet<String> = regions
        .iter()
        .map(|r| r.path.clone())
        .filter(|p| !p.is_empty())
        .collect();

    for patch in patches {
        if patch.key.is_empty() || patch.is_empty() {
            continue;
        }
        let prefix = patch.key.trim().trim_matches('.').to_string();
        let controlled: BTreeSet<String> = patch.controlled().into_iter().collect();
        let wanted: BTreeSet<String> = patch.entries.iter().map(|e| e.name.clone()).collect();
        preserved.retain(|path| !path.starts_with(&format!("{prefix}.")));

        // Re-scan after each patch: the previous patch's splices moved the
        // line numbers this one would otherwise splice against.
        let current = scan_toml(&lines)?;
        let mine: Vec<(usize, String)> = current
            .iter()
            .filter_map(|r| r.entry_under(&prefix).map(|name| (r.start, name)))
            .collect();

        let mut ops: Vec<(usize, usize, Vec<String>)> = Vec::new();
        for (start, name) in &mine {
            let end = region_end(&current, lines.len(), *start);
            if controlled.contains(name) && !wanted.contains(name) {
                ops.push((*start, end, Vec::new()));
                removed.push(name.clone());
            }
        }
        for entry in &patch.entries {
            if let Some((start, _)) = mine.iter().find(|(_, n)| n == &entry.name) {
                let end = region_end(&current, lines.len(), *start);
                ops.push((*start, end, entry_lines(&entry.text)));
            }
            managed.push(entry.name.clone());
        }
        ops.sort_by(|a, b| b.0.cmp(&a.0));
        for (s, e, replacement) in ops {
            lines.splice(s..e, replacement);
        }

        let missing: Vec<&Named> = patch
            .entries
            .iter()
            .filter(|entry| !mine.iter().any(|(_, n)| n == &entry.name))
            .collect();
        if !missing.is_empty() {
            let mut addition: Vec<String> = vec![String::new()];
            for entry in &missing {
                addition.extend(entry_lines(&entry.text));
            }
            let at = lines.len();
            lines.splice(at..at, addition);
        }
    }

    let text = join_lines(&lines, trailing);
    Ok(Applied::new(
        existing,
        text,
        preserved.into_iter().collect(),
        managed,
        removed,
    ))
}

// ---------------------------------------------------------------------------
// Shell rc
// ---------------------------------------------------------------------------

/// Merges into a shell rc file: the tool's delimited block is replaced, every
/// other line is copied out verbatim.
fn merge_shell_rc(existing: &str, patches: &[SectionPatch]) -> Result<Applied, String> {
    let Some(patch) = patches.iter().find(|p| p.block.is_some()) else {
        return Ok(Applied::untouched(existing));
    };
    let block = patch.block.clone().expect("found above");
    let managed: Vec<String> = patch.entries.iter().map(|e| e.name.clone()).collect();

    if existing.trim().is_empty() {
        return Ok(Applied::new(
            existing,
            format!("{}\n", block.text.trim_end()),
            Vec::new(),
            managed,
            Vec::new(),
        ));
    }

    let begin = block.begin.trim();
    let end = block.end.trim();
    let replacement = format!("{}\n", block.text.trim_end());
    match (existing.find(begin), existing.rfind(end)) {
        (Some(start), Some(stop)) if stop >= start => {
            let mut text = String::with_capacity(existing.len() + replacement.len());
            text.push_str(&existing[..start]);
            text.push_str(&replacement);
            // The old block's end marker was followed by the newline that
            // closed its line, and the replacement carries one of its own:
            // consuming that one newline is what keeps a second write a no-op
            // instead of stacking a blank line on every run.
            let tail = &existing[stop + end.len()..];
            text.push_str(tail.strip_prefix('\n').unwrap_or(tail));
            Ok(Applied::new(
                existing,
                text,
                Vec::new(),
                managed,
                Vec::new(),
            ))
        }
        _ => {
            let mut text = existing.to_string();
            if !text.ends_with('\n') {
                text.push('\n');
            }
            text.push('\n');
            text.push_str(&replacement);
            Ok(Applied::new(
                existing,
                text,
                Vec::new(),
                managed,
                Vec::new(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json_pair(name: &str, value: &str) -> Named {
        Named {
            name: name.to_string(),
            text: format!("  \"{name}\": {value}"),
        }
    }

    fn patch(key: &str, owned: Vec<String>, entries: Vec<Named>, fresh: &str) -> SectionPatch {
        SectionPatch {
            key: key.to_string(),
            owned,
            entries,
            fresh: fresh.to_string(),
            block: None,
        }
    }

    #[test]
    fn an_absent_file_is_created() {
        let applied = merge(
            ConfigFormat::Json,
            None,
            &[patch(
                "mcpServers",
                vec!["omega".to_string()],
                vec![json_pair("omega", "{ \"command\": \"omega\" }")],
                "  \"mcpServers\": {\n    \"omega\": { \"command\": \"omega\" }\n  }",
            )],
        )
        .unwrap();
        assert!(applied.changed);
        let parsed: serde_json::Value = serde_json::from_str(&applied.text).unwrap();
        assert_eq!(parsed["mcpServers"]["omega"]["command"], "omega");
    }

    #[test]
    fn a_jsonc_merge_leaves_the_operator_s_comment_and_keys_alone() {
        let original = "{\n  // the operator's own comment\n  \"theme\": \"dark\",\n  \"providers\": {\n    \"mine\": { \"url\": \"https://example.test/v1\" }\n  },\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep\" }\n  }\n}\n";
        let applied = merge(
            ConfigFormat::Jsonc,
            Some(original),
            &[patch(
                "mcpServers",
                vec!["omega".to_string()],
                vec![json_pair("omega", "{ \"command\": \"omega-auto\" }")],
                "",
            )],
        )
        .unwrap();
        assert!(applied.changed);
        assert!(applied.text.contains("// the operator's own comment"));
        assert!(applied.text.contains("\"theme\": \"dark\""));
        assert!(
            applied
                .text
                .contains("\"mine\": { \"url\": \"https://example.test/v1\" }")
        );
        assert!(
            applied
                .text
                .contains("\"theirs\": { \"command\": \"keep\" }")
        );
        assert!(applied.preserved.contains(&"theme".to_string()));
        assert!(applied.preserved.contains(&"providers".to_string()));

        let parsed: serde_json::Value =
            serde_json::from_str(&strip_json_comments(&applied.text)).unwrap();
        assert_eq!(
            parsed["providers"]["mine"]["url"],
            "https://example.test/v1"
        );
        assert_eq!(parsed["mcpServers"]["theirs"]["command"], "keep");
        assert_eq!(parsed["mcpServers"]["omega"]["command"], "omega-auto");
    }

    #[test]
    fn a_json_merge_appends_a_missing_section_without_reformatting() {
        let original = "{\n\t\"theme\":\t\"dark\",\n\t\"model\": \"gpt-6\"\n}\n";
        let applied = merge(
            ConfigFormat::Json,
            Some(original),
            &[patch(
                "mcpServers",
                vec!["omega".to_string()],
                vec![json_pair("omega", "{ \"command\": \"omega\" }")],
                "  \"mcpServers\": { \"omega\": { \"command\": \"omega\" } }",
            )],
        )
        .unwrap();
        assert!(applied.changed);
        // The operator's tab indentation is still tabs, untouched.
        assert!(original.lines().nth(1).unwrap().starts_with('\t'));
        assert!(applied.text.contains("\t\"theme\":\t\"dark\""));
        let parsed: serde_json::Value = serde_json::from_str(&applied.text).unwrap();
        assert_eq!(parsed["theme"], "dark");
        assert_eq!(parsed["mcpServers"]["omega"]["command"], "omega");
    }

    #[test]
    fn a_file_that_does_not_parse_is_refused_and_untouched() {
        let broken = "{\n  \"theme\": \"dark\",\n  \"mcpServers\": {\n}\n";
        let err = merge(
            ConfigFormat::Json,
            Some(broken),
            &[patch(
                "mcpServers",
                vec![],
                vec![json_pair("omega", "null")],
                "",
            )],
        )
        .unwrap_err();
        assert!(!err.is_empty());
        // The merge produced nothing, so the caller cannot have overwritten it.
        assert_eq!(
            broken,
            "{\n  \"theme\": \"dark\",\n  \"mcpServers\": {\n}\n"
        );
    }

    #[test]
    fn a_section_holding_a_non_object_is_refused() {
        // A string is not a mapping. The scanner only accepts `{`, so the
        // section is refused before any edit is queued and the file survives.
        let original = "{\n  \"mcpServers\": \"the operator wrote a string here\"\n}\n";
        let err = merge(
            ConfigFormat::Json,
            Some(original),
            &[patch(
                "mcpServers",
                vec![],
                vec![json_pair("omega", "null")],
                "",
            )],
        )
        .unwrap_err();
        assert!(err.contains("expected an object"), "{err}");
        assert_eq!(
            original,
            "{\n  \"mcpServers\": \"the operator wrote a string here\"\n}\n"
        );
    }

    #[test]
    fn a_same_name_inside_the_tool_s_block_wins_and_one_outside_it_is_untouched() {
        let original = "{\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep\" },\n    \"omega\": { \"command\": \"old\" }\n  }\n}\n";
        let first = merge(
            ConfigFormat::Json,
            Some(original),
            &[patch(
                "mcpServers",
                vec!["omega".to_string()],
                vec![json_pair("omega", "{ \"command\": \"new\" }")],
                "",
            )],
        )
        .unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&first.text).unwrap();
        assert_eq!(
            parsed["mcpServers"]["omega"]["command"], "new",
            "same-name-wins"
        );
        assert_eq!(
            parsed["mcpServers"]["theirs"]["command"], "keep",
            "not owned, not touched"
        );
    }

    #[test]
    fn an_owned_name_the_tool_no_longer_wants_is_removed_and_others_are_not() {
        let original = "{\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep\" },\n    \"stale\": { \"command\": \"gone\" },\n    \"omega\": { \"command\": \"here\" }\n  }\n}\n";
        let applied = merge(
            ConfigFormat::Json,
            Some(original),
            &[patch(
                "mcpServers",
                vec!["stale".to_string(), "omega".to_string()],
                vec![json_pair("omega", "{ \"command\": \"here\" }")],
                "",
            )],
        )
        .unwrap();
        assert_eq!(applied.removed, vec!["stale".to_string()]);
        let parsed: serde_json::Value = serde_json::from_str(&applied.text).unwrap();
        assert!(parsed["mcpServers"].get("stale").is_none());
        assert_eq!(parsed["mcpServers"]["theirs"]["command"], "keep");
        assert_eq!(parsed["mcpServers"]["omega"]["command"], "here");
    }

    #[test]
    fn writing_twice_changes_nothing_the_second_time() {
        let make = |owned: Vec<String>| {
            patch(
                "mcpServers",
                owned,
                vec![json_pair("omega", "{ \"command\": \"omega\" }")],
                "  \"mcpServers\": {\n    \"omega\": { \"command\": \"omega\" }\n  }",
            )
        };
        let first = merge(ConfigFormat::Json, None, &[make(vec!["omega".to_string()])]).unwrap();
        let second = merge(
            ConfigFormat::Json,
            Some(&first.text),
            &[make(first.managed.clone())],
        )
        .unwrap();
        assert!(
            !second.changed,
            "the second write must be a no-op:\n{}",
            second.text
        );
        assert_eq!(first.text, second.text);
    }

    #[test]
    fn yaml_keeps_the_operator_s_comments_keys_and_own_server() {
        let original = "# operator header\nmodel: gpt-6\nproviders:\n  mine:\n    url: https://example.test\nmcpServers:\n  theirs:\n    command: keep\n";
        let applied = merge(
            ConfigFormat::Yaml,
            Some(original),
            &[patch(
                "mcpServers",
                vec!["omega".to_string()],
                vec![Named {
                    name: "omega".to_string(),
                    text: "  omega:\n    command: omega-auto".to_string(),
                }],
                "mcpServers:\n  omega:\n    command: omega-auto",
            )],
        )
        .unwrap();
        assert!(applied.changed);
        assert!(
            applied
                .text
                .starts_with("# operator header\nmodel: gpt-6\n")
        );
        assert!(applied.text.contains("url: https://example.test"));
        assert!(applied.text.contains("command: keep"));
        assert!(applied.text.contains("command: omega-auto"));
        let parsed: serde_yaml::Value = serde_yaml::from_str(&applied.text).unwrap();
        assert_eq!(
            parsed["providers"]["mine"]["url"].as_str(),
            Some("https://example.test")
        );
        assert_eq!(
            parsed["mcpServers"]["theirs"]["command"].as_str(),
            Some("keep")
        );
        assert_eq!(
            parsed["mcpServers"]["omega"]["command"].as_str(),
            Some("omega-auto")
        );
    }

    #[test]
    fn yaml_appends_a_missing_section_and_round_trips() {
        let original = "# operator header\nmodel: gpt-6\n";
        let make = |owned: Vec<String>| {
            patch(
                "mcpServers",
                owned,
                vec![Named {
                    name: "omega".to_string(),
                    text: "mcpServers:\n  omega:\n    command: omega-auto".to_string(),
                }],
                "mcpServers:\n  omega:\n    command: omega-auto",
            )
        };
        let first = merge(
            ConfigFormat::Yaml,
            Some(original),
            &[make(vec!["omega".to_string()])],
        )
        .unwrap();
        assert!(first.changed);
        let parsed: serde_yaml::Value = serde_yaml::from_str(&first.text).unwrap();
        assert_eq!(parsed["model"].as_str(), Some("gpt-6"));
        assert_eq!(
            parsed["mcpServers"]["omega"]["command"].as_str(),
            Some("omega-auto")
        );
        let second = merge(
            ConfigFormat::Yaml,
            Some(&first.text),
            &[make(first.managed.clone())],
        )
        .unwrap();
        assert!(
            !second.changed,
            "second YAML write must be a no-op:\n{}",
            second.text
        );
    }

    #[test]
    fn a_yaml_file_that_does_not_parse_is_refused() {
        let broken = "model: gpt-6\n  bad-indent: true\n\ttab: no\n";
        let err = merge(
            ConfigFormat::Yaml,
            Some(broken),
            &[patch("mcpServers", vec![], vec![], "")],
        )
        .unwrap_err();
        assert!(err.contains("does not parse"), "{err}");
    }

    #[test]
    fn toml_replaces_only_its_own_tables() {
        let original = "model = \"gpt-6\"\n\n[profile.omega]\nkey = \"value\"\n\n[mcp_servers.theirs]\ncommand = \"keep\"\n";
        let applied = merge(
            ConfigFormat::Toml,
            Some(original),
            &[patch(
                "mcp_servers",
                vec!["omega".to_string()],
                vec![Named {
                    name: "omega".to_string(),
                    text: "[mcp_servers.omega]\ncommand = \"omega-auto\"\nargs = [\"bridge\", \"mcp\"]\n".to_string(),
                }],
                "[mcp_servers.omega]\ncommand = \"omega-auto\"\n",
            )],
        )
        .unwrap();
        assert!(applied.changed);
        assert!(applied.text.contains("model = \"gpt-6\""));
        assert!(applied.text.contains("[profile.omega]\nkey = \"value\""));
        assert!(applied.text.contains("command = \"keep\""));
        assert!(applied.text.contains("omega-auto"));
        assert!(applied.preserved.iter().any(|p| p == "profile.omega"));
    }

    #[test]
    fn toml_removes_an_owned_table_and_keeps_the_rest() {
        let original = "[profile]\nkey = \"value\"\n\n[mcp_servers.stale]\ncommand = \"gone\"\n\n[mcp_servers.theirs]\ncommand = \"keep\"\n";
        let applied = merge(
            ConfigFormat::Toml,
            Some(original),
            &[patch("mcp_servers", vec!["stale".to_string()], vec![], "")],
        )
        .unwrap();
        assert_eq!(applied.removed, vec!["stale".to_string()]);
        assert!(applied.text.contains("[profile]"));
        assert!(applied.text.contains("[mcp_servers.theirs]"));
        assert!(!applied.text.contains("stale"));
    }

    #[test]
    fn toml_does_not_mistake_a_continuation_line_for_a_header() {
        let original = "args = [\n  \"a\",\n  [\"nested\", \"table\"],\n]\n\n[mcp_servers.omega]\ncommand = \"x\"\n";
        let applied = merge(
            ConfigFormat::Toml,
            Some(original),
            &[patch(
                "mcp_servers",
                vec!["omega".to_string()],
                vec![Named {
                    name: "omega".to_string(),
                    text: "[mcp_servers.omega]\ncommand = \"y\"\n".to_string(),
                }],
                "",
            )],
        )
        .unwrap();
        assert!(applied.text.contains("[\"nested\", \"table\"]"));
        assert!(applied.text.contains("command = \"y\""));
        assert!(!applied.text.contains("command = \"x\""));
    }

    #[test]
    fn a_toml_file_that_ends_inside_a_multiline_string_is_refused() {
        let broken = "note = \"\"\"\nstill going\n";
        let err = merge(
            ConfigFormat::Toml,
            Some(broken),
            &[patch("mcp_servers", vec![], vec![], "")],
        )
        .unwrap_err();
        assert!(err.contains("multi-line string"), "{err}");
    }

    #[test]
    fn a_shell_rc_block_is_replaced_and_everything_else_is_kept() {
        let block = || {
            SectionPatch {
            key: String::new(),
            owned: vec!["omega".to_string()],
            entries: Vec::new(),
            fresh: String::new(),
            block: Some(DelimitedBlock {
                begin: "# >>> omega managed (do not edit) >>>".to_string(),
                end: "# <<< omega managed <<<".to_string(),
                text: "# >>> omega managed (do not edit) >>>\nsource /new/path.sh\n# <<< omega managed <<<".to_string(),
            }),
        }
        };
        let original = "#!/usr/bin/env bash\nexport PATH=/usr/bin\n# >>> omega managed (do not edit) >>>\nsource /old/path.sh\n# <<< omega managed <<<\nalias ll='ls -la'\n";
        let applied = merge(ConfigFormat::ShellRc, Some(original), &[block()]).unwrap();
        assert!(applied.changed);
        assert!(applied.text.contains("export PATH=/usr/bin"));
        assert!(applied.text.contains("alias ll='ls -la'"));
        assert!(applied.text.contains("source /new/path.sh"));
        assert!(!applied.text.contains("/old/path.sh"));
        let again = merge(ConfigFormat::ShellRc, Some(&applied.text), &[block()]).unwrap();
        assert!(
            !again.changed,
            "second shell write must be a no-op:\n{}",
            again.text
        );
    }

    #[test]
    fn a_shell_rc_without_the_block_gets_one_appended() {
        let original = "#!/usr/bin/env bash\nexport PATH=/usr/bin\n";
        let applied = merge(
            ConfigFormat::ShellRc,
            Some(original),
            &[SectionPatch {
                key: String::new(),
                owned: Vec::new(),
                entries: Vec::new(),
                fresh: String::new(),
                block: Some(DelimitedBlock {
                    begin: "# >>> omega managed >>>".to_string(),
                    end: "# <<< omega managed <<<".to_string(),
                    text: "# >>> omega managed >>>\nsource /new.sh\n# <<< omega managed <<<"
                        .to_string(),
                }),
            }],
        )
        .unwrap();
        assert!(applied.text.starts_with(original));
        assert!(applied.text.contains("source /new.sh"));
    }

    #[test]
    fn an_unimplemented_format_refuses() {
        let err = merge(
            ConfigFormat::Unsupported("sqlite".to_string()),
            Some("whatever"),
            &[SectionPatch::empty("mcp")],
        )
        .unwrap_err();
        assert!(err.contains("sqlite"), "{err}");
    }

    #[test]
    fn a_yaml_sequence_section_merges_by_the_name_field() {
        // Goose's `extensions` is a sequence whose items name themselves.
        let original = "active_provider: mine\nextensions:\n  - name: theirs\n    type: stdin\n    cmd: keep-me\n";
        let applied = merge(
            ConfigFormat::Yaml,
            Some(original),
            &[SectionPatch {
                key: "extensions".to_string(),
                owned: vec!["omega".to_string()],
                entries: vec![Named {
                    name: "omega".to_string(),
                    text: "- name: omega\n  type: stdio\n  cmd: omega-auto\n  args:\n    - bridge\n    - mcp".to_string(),
                }],
                fresh: String::new(),
                block: None,
            }],
        )
        .unwrap();
        assert!(applied.changed);
        assert!(
            applied.text.starts_with("active_provider: mine\n"),
            "{}",
            applied.text
        );
        let parsed: serde_yaml::Value = serde_yaml::from_str(&applied.text).unwrap();
        let items = parsed["extensions"].as_sequence().expect("a sequence");
        assert_eq!(items.len(), 2, "{}", applied.text);
        assert_eq!(items[0]["name"].as_str(), Some("theirs"));
        assert_eq!(items[0]["cmd"].as_str(), Some("keep-me"));
        assert_eq!(items[1]["name"].as_str(), Some("omega"));
        assert_eq!(items[1]["cmd"].as_str(), Some("omega-auto"));
        // And an owned item that is no longer wanted is removed by its name.
        let again = merge(
            ConfigFormat::Yaml,
            Some(&applied.text),
            &[SectionPatch {
                key: "extensions".to_string(),
                owned: vec!["omega".to_string(), "theirs".to_string()],
                entries: vec![Named {
                    name: "omega".to_string(),
                    text: "- name: omega\n  type: stdio\n  cmd: omega-auto\n  args:\n    - bridge\n    - mcp".to_string(),
                }],
                fresh: String::new(),
                block: None,
            }],
        )
        .unwrap();
        assert_eq!(again.removed, vec!["theirs".to_string()]);
        let parsed: serde_yaml::Value = serde_yaml::from_str(&again.text).unwrap();
        assert_eq!(parsed["extensions"].as_sequence().unwrap().len(), 1);
        assert!(!again.text.contains("keep-me"));
        assert!(again.text.contains("active_provider: mine"));
    }

    #[test]
    fn a_pair_is_split_outside_strings_so_a_url_survives() {
        assert_eq!(
            split_json_pair("  \"omega\": { \"url\": \"https://example.test/v1\" }").as_deref(),
            Some("{ \"url\": \"https://example.test/v1\" }")
        );
        assert_eq!(
            split_json_pair("\"a:b\": \"c\"").as_deref(),
            Some("\"c\""),
            "the colon inside the key must not split the pair"
        );
    }
}
