//! Redaction rules of the Go file `internal/logging/logger.go`.
//!
//! The Go package compiles three regular expressions:
//!
//! ```go
//! secretKeyRe   = regexp.MustCompile(`(?i)(password|secret|api_key|token|authorization|nvapi)`)
//! nvapiPrefixRe = regexp.MustCompile(`nvapi-[A-Za-z0-9_.\-]+`)
//! dsnRe         = regexp.MustCompile(`(password|secret)=[^ &\n]+`)
//! ```
//!
//! `regexp` is not available to this milestone (std only), so the three patterns
//! are matched and replaced by hand. Each function documents the exact Go
//! semantics it reproduces, including the left-to-right, non-overlapping,
//! longest-match-at-each-position scan order of `Regexp.ReplaceAllString`.

/// Go: `secretKeyRe` — case-insensitive substring search for any of the six
/// spellings. Used by `replaceAttr` to redact an attribute whose *key* looks like
/// a secret.
///
/// Go's `(?i)` is a Unicode case fold; the needles are pure ASCII, so an ASCII
/// case-insensitive scan is equivalent for every key a caller can build.
#[must_use]
pub fn secret_key_matches(key: &str) -> bool {
    const NEEDLES: [&str; 6] = [
        "password",
        "secret",
        "api_key",
        "token",
        "authorization",
        "nvapi",
    ];

    let lowered = key.to_ascii_lowercase();
    NEEDLES.iter().any(|needle| lowered.contains(needle))
}

/// The replacement Go substitutes for a redacted key's value.
///
/// Go: `slog.StringValue("***REDACTED***")` inside `replaceAttr`.
pub const REDACTED: &str = "***REDACTED***";

/// The replacement Go substitutes for the whole matched token.
///
/// Go: `nvapiPrefixRe.ReplaceAllString(s, "nvapi-***REDACTED***")`.
pub const MASKED_NVAPI: &str = "nvapi-***REDACTED***";

/// The replacement template Go substitutes for a matched `password=`/`secret=`
/// pair, where `$1` is the matched spelling preserving its original case.
///
/// Go: `dsnRe.ReplaceAllString(s, "$1=***REDACTED***")`.
pub const MASKED_DSN_TEMPLATE: &str = "$1=***REDACTED***";

/// Reports whether `s` contains a token matching `nvapiPrefixRe`.
///
/// Go: `nvapiPrefixRe.MatchString(s)` inside `replaceAttr`.
#[must_use]
pub fn nvapi_prefix_matches(s: &str) -> bool {
    find_nvapi(s).is_some()
}

/// Reports whether `s` contains a `password=`/`secret=` pair with a non-empty
/// value, as `dsnRe` describes it.
///
/// Go: `dsnRe.MatchString(s)` inside `replaceAttr`. The pattern is
/// case-*sensitive* (no `(?i)`), so only the lower-case spellings match, and the
/// value must not contain a space, `&` or a newline.
#[must_use]
pub fn dsn_matches(s: &str) -> bool {
    find_dsn(s).is_some()
}

/// Replaces every `nvapi-…` token in `s` and returns the result.
///
/// Go: `maskSecrets`, first line:
/// `s = nvapiPrefixRe.ReplaceAllString(s, "nvapi-***REDACTED***")`.
#[must_use]
pub fn mask_nvapi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(found) = find_nvapi(rest) {
        out.push_str(&rest[..found.start]);
        out.push_str(MASKED_NVAPI);
        rest = &rest[found.end..];
    }
    out.push_str(rest);
    out
}

/// Replaces every `password=`/`secret=` pair in `s` and returns the result.
///
/// Go: `maskSecrets`, second line:
/// `s = dsnRe.ReplaceAllString(s, "$1=***REDACTED***")`. The captured spelling is
/// written back unchanged, so `Password=` would keep its capital while `password=`
/// keeps its lower case — and since the pattern is case-sensitive only the latter
/// is ever matched.
#[must_use]
pub fn mask_dsn(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(found) = find_dsn(rest) {
        out.push_str(&rest[..found.start]);
        out.push_str(found.spelling);
        out.push('=');
        out.push_str(REDACTED);
        rest = &rest[found.end..];
    }
    out.push_str(rest);
    out
}

/// Applies both Go masks in Go's order.
///
/// Go: `func maskSecrets(s string) string`.
#[must_use]
pub fn mask_secrets(s: &str) -> String {
    mask_dsn(&mask_nvapi(s))
}

/// Shortens a source path to its last two components.
///
/// Go: `func shortenPath(path string) string` in `internal/logging/logger.go`,
/// called from `replaceAttr` for the `slog.SourceKey` attribute. Go walks the
/// path backwards looking for the last and the second-to-last `'/'`; this port
/// does the same over the bytes of the string.
#[must_use]
pub fn shorten_path(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut last_slash: Option<usize> = None;
    let mut second_last_slash: Option<usize> = None;

    for index in (0..bytes.len()).rev() {
        if bytes[index] == b'/' {
            if last_slash.is_none() {
                last_slash = Some(index);
            } else {
                second_last_slash = Some(index);
                break;
            }
        }
    }

    if let Some(index) = second_last_slash {
        return path[index + 1..].to_string();
    }
    if let Some(index) = last_slash {
        return path[index + 1..].to_string();
    }
    path.to_string()
}

/// A match inside a haystack, as Go's `FindStringIndex` reports it.
struct Match {
    start: usize,
    end: usize,
    spelling: &'static str,
}

/// Finds the leftmost `nvapi-[A-Za-z0-9_.-]+` match.
///
/// Go's leftmost-first scan means: at each byte position try to match, take the
/// greedy longest run of the character class, and continue scanning after the
/// end of the match. A bare `nvapi-` with no following class character is not a
/// match, so scanning resumes one byte later.
fn find_nvapi(haystack: &str) -> Option<Match> {
    const PREFIX: &str = "nvapi-";
    let bytes = haystack.as_bytes();

    let mut start = 0;
    while let Some(offset) = haystack[start..].find(PREFIX) {
        let match_start = start + offset;
        let mut end = match_start + PREFIX.len();
        while end < bytes.len() && is_nvapi_char(bytes[end]) {
            end += 1;
        }
        if end > match_start + PREFIX.len() {
            return Some(Match {
                start: match_start,
                end,
                spelling: "nvapi",
            });
        }
        start = match_start + 1;
    }
    None
}

/// Go: the `[A-Za-z0-9_.\-]` class of `nvapiPrefixRe`.
fn is_nvapi_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'.' || byte == b'-'
}

/// Finds the leftmost `password=`/`secret=` match with a non-empty value.
///
/// The byte length of the character beginning at `index`, so a scan that walks
/// a `str` can step one character at a time instead of one byte. An index that
/// is not a character boundary yields 1 rather than panicking: the caller uses
/// it only to advance, and every index this function is handed began as a
/// boundary, so reaching a non-boundary means the walk already went wrong and
/// making progress matters more than reporting it.
fn next_char_len(haystack: &str, index: usize) -> usize {
    haystack[index..]
        .chars()
        .next()
        .map_or(1, |character| character.len_utf8())
}

/// Go: `dsnRe` — `(password|secret)=[^ &\n]+`. The value stops at the first
/// space, `&` or newline, so a query string masks each pair separately.
fn find_dsn(haystack: &str) -> Option<Match> {
    const SPELLINGS: [&str; 2] = ["password", "secret"];
    let bytes = haystack.as_bytes();

    // Advance by whole characters, never by a single byte. `haystack[start..]`
    // slices a `str` at a character boundary and panics anywhere else, and
    // `start += 1` walked the buffer one byte at a time — so a two-byte `§`, or
    // any character beyond ASCII, sitting where the next step landed inside it
    // took the redactor down mid-line. The redactor runs on every log line, so
    // that was a crash on ordinary input rather than an edge case.
    let mut start = 0;
    while start < bytes.len() {
        let matched = SPELLINGS.iter().find_map(|spelling| {
            haystack[start..]
                .starts_with(spelling)
                .then(|| (*spelling, start + spelling.len()))
        });

        let Some((spelling, value_start)) = matched else {
            start += next_char_len(haystack, start);
            continue;
        };
        // Go's `=` must follow the spelling and the value must be non-empty.
        if bytes.get(value_start) != Some(&b'=') {
            start += next_char_len(haystack, start);
            continue;
        }
        let mut end = value_start + 1;
        while end < bytes.len() && !matches!(bytes[end], b' ' | b'&' | b'\n') {
            end += 1;
        }
        if end > value_start + 1 {
            return Some(Match {
                start,
                end,
                spelling: match spelling {
                    "password" => "password",
                    _ => "secret",
                },
            });
        }
        start += next_char_len(haystack, start);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_key_is_recognised() {
        for key in ["password", "API_KEY", "Authorization", "nvapi", "my_token"] {
            assert!(
                secret_key_matches(key),
                "{} was not recognised as secret-looking",
                key
            );
        }
        for key in ["model", "account", "interval"] {
            assert!(
                !secret_key_matches(key),
                "{} was flagged as secret-looking",
                key
            );
        }
    }

    #[test]
    fn an_nvapi_token_inside_text_is_masked() {
        assert!(nvapi_prefix_matches("key nvapi-abc123 rejected"));
        assert_eq!(
            mask_nvapi("key nvapi-abc123 rejected"),
            "key nvapi-***REDACTED*** rejected"
        );
    }

    #[test]
    fn a_dsn_password_is_masked() {
        assert!(dsn_matches("postgres://h/db?password=hunter2"));
        let masked = mask_dsn("postgres://h/db?password=hunter2");
        assert!(
            !masked.contains("hunter2"),
            "the password survived: {}",
            masked
        );
        assert_eq!(masked, "postgres://h/db?password=***REDACTED***");
    }

    #[test]
    fn mask_secrets_covers_both_spellings() {
        let masked = mask_secrets("nvapi-abc and password=hunter2");
        assert!(!masked.contains("nvapi-abc"), "token survived: {}", masked);
        assert!(!masked.contains("hunter2"), "password survived: {}", masked);
    }

    #[test]
    fn shorten_path_keeps_two_segments_like_go() {
        assert_eq!(shorten_path("/a/b/c/file.go"), "c/file.go");
        assert_eq!(shorten_path("/top.go"), "top.go");
        assert_eq!(shorten_path("file.go"), "file.go");
    }
}
