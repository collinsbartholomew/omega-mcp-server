//! The `filepath` helpers the daemon uses, ported from Go's `path/filepath`.
//!
//! Go's `filepath` is platform-aware (`/` on unix, `\` on Windows) and every
//! path the daemon builds goes through it: `filepath.Join` for the state
//! layout, `filepath.Clean` for the settings-derived directories,
//! `filepath.Dir`/`Base` for log labels. `std::path` covers most of this but
//! not `Clean` (which is purely lexical, unlike `std::fs::canonicalize` and
//! unlike `Path::components`, which keeps `.`), so the few functions the
//! daemon needs are written out here with the same rules Go applies.

/// The platform path separator, the way `os.PathSeparator` reports it.
#[cfg(windows)]
pub const SEPARATOR: char = '\\';
#[cfg(not(windows))]
pub const SEPARATOR: char = '/';

/// The list separator Go uses in `filepath.SplitList` (`PATH`-style).
#[cfg(windows)]
pub const LIST_SEPARATOR: char = ';';
#[cfg(not(windows))]
pub const LIST_SEPARATOR: char = ':';

/// Joins path elements the way `filepath.Join` does: the elements are joined
/// with the separator and the result is `Clean`ed. An empty list yields "".
pub fn join(parts: &[&str]) -> String {
    // Go's filepath.Join ignores empty elements entirely, so Join("", "a",
    // "", "b") is "a/b" and not "/a//b" (which would clean to a rooted path).
    let mut joined = String::new();
    for part in parts.iter().filter(|part| !part.is_empty()) {
        if !joined.is_empty() {
            joined.push(SEPARATOR);
        }
        joined.push_str(part);
    }
    clean(&joined)
}

/// Cleans a path lexically, the way `filepath.Clean` does: `.` elements are
/// dropped, `..` elements cancel the preceding element, duplicate and trailing
/// separators are removed. A rooted path keeps its root; an empty result is
/// reported as "." exactly like Go.
pub fn clean(path: &str) -> String {
    if path.is_empty() {
        return ".".to_string();
    }
    let rooted = is_abs(path);
    let mut out: Vec<&str> = Vec::new();
    for element in path.split(SEPARATOR) {
        match element {
            "" | "." => {}
            ".." => {
                if let Some(last) = out.last() {
                    if *last != ".." {
                        out.pop();
                        continue;
                    }
                }
                if !rooted {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    let mut joined = out.join(&SEPARATOR.to_string());
    if rooted {
        joined.insert(0, SEPARATOR);
    }
    if joined.is_empty() {
        // Go: a rooted path that cleaned away to nothing is "/", an
        // unrooted one is ".".
        return if rooted {
            SEPARATOR.to_string()
        } else {
            ".".to_string()
        };
    }
    joined
}

/// Reports whether `path` is absolute, the way `filepath.IsAbs` does.
///
/// Go: rooted on unix (`/x`), on Windows `X:\x` or `\\host\share` (a rooted
/// path without a drive is not absolute there).
#[cfg(unix)]
pub fn is_abs(path: &str) -> bool {
    path.starts_with('/')
}

/// See [`is_abs`].
#[cfg(windows)]
pub fn is_abs(path: &str) -> bool {
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return true;
    }
    // A UNC root (\host\share) is absolute; a bare \path is only rooted.
    path.starts_with('\\')
}

/// The directory portion of a path, the way `filepath.Dir` does: everything
/// before the last separator, minus that separator. A path without one yields
/// ".".
pub fn dir(path: &str) -> String {
    let cleaned = clean(path);
    let index = cleaned.rfind(SEPARATOR);
    match index {
        None => ".".to_string(),
        Some(0) => SEPARATOR.to_string(),
        Some(at) => cleaned[..at].to_string(),
    }
}

/// The last element of a path, the way `filepath.Base` does: the text after
/// the last separator, or "." for an empty or all-separator path.
pub fn base(path: &str) -> String {
    let cleaned = clean(path);
    if cleaned.ends_with(SEPARATOR) {
        // A rooted path whose last element is the root itself.
        return SEPARATOR.to_string();
    }
    match cleaned.rfind(SEPARATOR) {
        None => cleaned,
        Some(at) => cleaned[at + 1..].to_string(),
    }
}

/// Splits a `PATH`-style list, the way `filepath.SplitList` does.
pub fn split_list(list: &str) -> Vec<String> {
    if list.is_empty() {
        return Vec::new();
    }
    list.split(LIST_SEPARATOR)
        .filter(|part| !part.is_empty())
        .map(|part| part.to_string())
        .collect()
}

/// The trailing digits of an id ("nvidia3" -> "3"), the way the Go helper
/// `digitsSuffix` does. Kept next to the path helpers because the same rule
/// is spelled out in three Go files (`digitsSuffix`, `digitsOf`).
pub fn digits_suffix(id: &str) -> String {
    let mut start = id.len();
    for (index, ch) in id.char_indices().rev() {
        if !ch.is_ascii_digit() {
            break;
        }
        start = index;
    }
    id[start..].to_string()
}

/// The family name of a provider id: the id lowercased with its trailing
/// digits removed ("nvidia3" -> "nvidia").
pub fn family_of(id: &str) -> String {
    // Go: `strings.ToLower(strings.TrimSuffix(p.ID, digitsSuffix(p.ID)))`.
    // The id is not trimmed first: a padded id keeps its digits, and a
    // provider id never carries padding anyway.
    let trimmed = id.trim_end_matches(|ch: char| ch.is_ascii_digit());
    trimmed.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_like_go() {
        assert_eq!(
            join(&["/home/omega", ".config", "crush"]),
            "/home/omega/.config/crush"
        );
        assert_eq!(join(&["/tmp", "custom", "crushrc"]), "/tmp/custom/crushrc");
        assert_eq!(join(&["", "a", "", "b"]), "a/b");
        assert_eq!(join(&["/a", "b", "c"]), "/a/b/c");
    }

    #[test]
    fn cleans_like_go() {
        assert_eq!(clean("/a/b/../c"), "/a/c");
        assert_eq!(clean("/a/./b//c/"), "/a/b/c");
        assert_eq!(clean("a/b/../../c"), "c");
        assert_eq!(clean(""), ".");
        assert_eq!(clean("/"), "/");
        assert_eq!(clean(".."), "..");
        assert_eq!(clean("a/.."), ".");
        assert_eq!(clean("/a/../../b"), "/b");
    }

    #[test]
    fn dir_and_base_match_go() {
        assert_eq!(dir("/a/b/c"), "/a/b");
        assert_eq!(dir("a"), ".");
        assert_eq!(dir("/a"), "/");
        assert_eq!(base("/a/b/c"), "c");
        assert_eq!(base("a"), "a");
        assert_eq!(base("/"), "/");
        assert_eq!(base(""), ".");
    }

    #[test]
    fn is_absolute_matches_go() {
        assert!(is_abs("/home/test"));
        assert!(!is_abs("relative/home"));
    }

    #[test]
    fn digits_suffix_and_family() {
        assert_eq!(digits_suffix("nvidia3"), "3");
        assert_eq!(digits_suffix("nvidia"), "");
        assert_eq!(family_of("nvidia3"), "nvidia");
        assert_eq!(family_of("tokenharbor"), "tokenharbor");
        // Go does not trim the id: a trailing space stops the digit scan, so
        // digitsSuffix(" HMS2 ") is empty and the family keeps its digits.
        assert_eq!(family_of(" HMS2 "), " hms2 ");
        assert_eq!(family_of("hms2"), "hms");
    }
}
