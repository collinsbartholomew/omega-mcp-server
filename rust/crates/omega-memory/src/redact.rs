//! The secret redaction the ledger applies before anything is written to
//! disk: the five patterns from `internal/memory/memory.go`
//! (`secretPatterns`), each replaced with `[redacted]`.
//!
//! Go compiles those patterns with `regexp`; this crate is dependency-free, so
//! the same five shapes are matched by hand. Each matcher scans the text
//! left to right and reports the length of the match at a given offset, and
//! [`redact`] applies all five in the Go order, replacing every
//! non-overlapping match.

/// The replacement text every pattern writes.
const REDACTED: &str = "[redacted]";

/// `nvapi-[A-Za-z0-9_\-]+`
fn match_nvapi(text: &str) -> Option<usize> {
    const PREFIX: &str = "nvapi-";
    let rest = text.strip_prefix(PREFIX)?;
    let token = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .count();
    (token > 0).then(|| PREFIX.len() + token)
}

/// `thk_live_[A-Za-z0-9_\-]+`
fn match_thk_live(text: &str) -> Option<usize> {
    const PREFIX: &str = "thk_live_";
    let rest = text.strip_prefix(PREFIX)?;
    let token = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .count();
    (token > 0).then(|| PREFIX.len() + token)
}

/// `sk-[A-Za-z0-9]{16,}`: the run after the prefix must be at least sixteen
/// alphanumerics, otherwise the match fails at this offset entirely.
fn match_sk(text: &str) -> Option<usize> {
    const PREFIX: &str = "sk-";
    const MIN_TOKEN: usize = 16;
    let rest = text.strip_prefix(PREFIX)?;
    let token = rest.chars().take_while(|c| c.is_ascii_alphanumeric()).count();
    (token >= MIN_TOKEN).then(|| PREFIX.len() + token)
}

/// `(?i)bearer\s+[A-Za-z0-9._\-]+`
fn match_bearer(text: &str) -> Option<usize> {
    const PREFIX: &str = "bearer";
    let rest = text.get(..PREFIX.len())?.eq_ignore_ascii_case(PREFIX).then_some(&text[PREFIX.len()..])?;
    let spaces = rest
        .chars()
        .take_while(|c| c.is_whitespace())
        .count();
    if spaces == 0 {
        return None;
    }
    let token = rest[spaces..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '_' || *c == '-')
        .count();
    (token > 0).then_some(PREFIX.len() + spaces + token)
}

/// `(?i)(password|secret|api[_-]?key)\s*[=:]\s*\S+`
fn match_credential(text: &str) -> Option<usize> {
    for keyword in ["password", "secret"] {
        if let Some(rest) = strip_prefix_ci(text, keyword) {
            return finish_credential(text, keyword.len(), rest);
        }
    }
    // api[_-]?key matches "apikey", "api-key" and "api_key".
    for keyword in ["api-key", "api_key", "apikey"] {
        if let Some(rest) = strip_prefix_ci(text, keyword) {
            return finish_credential(text, keyword.len(), rest);
        }
    }
    None
}

/// The tail the three credential keywords share: optional space, a `=` or
/// `:`, optional space, then the non-space value.
fn finish_credential(text: &str, keyword_len: usize, rest: &str) -> Option<usize> {
    let spaces = rest.chars().take_while(|c| c.is_whitespace()).count();
    let rest = &rest[spaces..];
    let separator = rest.chars().next().filter(|c| *c == '=' || *c == ':')?;
    let rest = &rest[separator.len_utf8()..];
    let spaces = rest.chars().take_while(|c| c.is_whitespace()).count();
    let rest = &rest[spaces..];
    let value = rest.chars().take_while(|c| !c.is_whitespace()).count();
    let _ = text;
    (value > 0).then(|| {
        keyword_len
            + spaces
            + separator.len_utf8()
            + spaces
            + value
    })
}

/// Strips a keyword without regard to case, the way the `(?i)` flag does.
fn strip_prefix_ci<'a>(text: &'a str, keyword: &str) -> Option<&'a str> {
    let head = text.get(..keyword.len())?;
    head.eq_ignore_ascii_case(keyword).then(|| &text[keyword.len()..])
}

/// Replaces every non-overlapping match of one pattern with `[redacted]`.
fn replace_all(text: &str, find: fn(&str) -> Option<usize>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        let rest = &text[index..];
        if let Some(len) = find(rest) {
            out.push_str(REDACTED);
            index += len;
        } else {
            // Copy one character, never a byte: the text is UTF-8 and the
            // next match may start inside a multi-byte character's tail.
            let ch = rest.chars().next().unwrap_or('\u{0}');
            out.push(ch);
            index += ch.len_utf8();
        }
    }
    out
}

/// Applies the five Go patterns in the Go order, replacing every match.
pub fn redact(text: &str) -> String {
    let mut text = text.to_string();
    for pattern in [
        match_nvapi,
        match_thk_live,
        match_sk,
        match_bearer,
        match_credential,
    ] {
        text = replace_all(&text, pattern);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_an_nvidia_key() {
        assert_eq!(redact("key nvapi-abcdef0123456789 here"), "key [redacted] here");
    }

    #[test]
    fn redacts_a_tokenharbor_live_key() {
        assert_eq!(redact("token thk_live_abc123 is live"), "token [redacted] is live");
    }

    #[test]
    fn redacts_an_openai_style_key() {
        let long = "a".repeat(20);
        assert_eq!(redact(&format!("sk-{long} tail")), "[redacted] tail");
    }

    #[test]
    fn a_short_sk_prefix_is_not_a_secret() {
        // The Go pattern needs sixteen alphanumerics after "sk-".
        assert_eq!(redact("sk-short12 value"), "sk-short12 value");
    }

    #[test]
    fn redacts_a_bearer_token_case_insensitively() {
        assert_eq!(redact("BEARER  abc.def-123 ok"), "[redacted] ok");
        assert_eq!(redact("bearer\tabc.def-123 ok"), "[redacted] ok");
    }

    #[test]
    fn redacts_credential_assignments_in_every_spelling() {
        for text in [
            "password: hunter2",
            "PASSWORD=hunter2",
            "secret = s3cret",
            "api_key=abc123",
            "api-key: abc123",
            "apikey=abc123",
        ] {
            assert_eq!(redact(text), "[redacted]", "{text} was not redacted");
        }
    }

    #[test]
    fn a_credential_without_a_value_is_left_alone() {
        assert_eq!(redact("password: \nnext"), "password: \nnext");
    }

    #[test]
    fn ordinary_prose_is_untouched() {
        let text = "Decisions: keep the bridge rotation. Files touched: src/main.rs";
        assert_eq!(redact(text), text);
    }

    #[test]
    fn every_match_of_one_line_is_redacted() {
        assert_eq!(
            redact("a nvapi-111 b nvapi-222"),
            "a [redacted] b [redacted]"
        );
    }
}