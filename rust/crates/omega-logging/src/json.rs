//! JSON encoding helpers for the port of Go's `log/slog` `JSONHandler`, as
//! configured by `internal/logging/logger.go`
//! (`slog.NewJSONHandler(output, &slog.HandlerOptions{Level: level, AddSource:
//! true, ReplaceAttr: replaceAttr})`).
//!
//! Go reuses `encoding/json`'s escaping rules and `time.RFC3339Nano`; this module
//! reimplements those two rules with std only, because the crate must stay
//! dependency-free. Everything documented below is a verbatim port of the Go
//! implementation cited on each function.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Go: `time.RFC3339Nano` = `"2006-01-02T15:04:05.999999999Z07:00"`.
///
/// The layout keeps up to nine fractional digits and drops trailing zeroes (and
/// the whole fraction when it is zero).
pub const RFC3339_NANO_FORMAT: &str = "2006-01-02T15:04:05.999999999Z07:00";

/// Go: the error slog reports when the record time cannot be rendered as
/// RFC3339 — `errors.New("time.Time year outside of range [0,9999]")` inside
/// `appendJSONTime`. The value is rendered as a string attribute.
pub const TIME_YEAR_RANGE_ERROR: &str = "time.Time year outside of range [0,9999]";

const SECONDS_PER_DAY: i128 = 86_400;
const NANOS_PER_SECOND: i128 = 1_000_000_000;
/// Go: the number of days between 0000-03-01 and 1970-01-01 (Hinnant's algorithm).
const DAYS_FROM_CIVIL_ERA: i128 = 719_468;
/// Go: days in a 400-year era of the civil calendar.
const DAYS_PER_ERA: i128 = 146_097;

/// Renders `t` the way Go's `time.Time.AppendFormat(t, time.RFC3339Nano)` does.
///
/// The timestamp is rendered in UTC: `std` has no local-timezone API, so the
/// `Z` designator is used instead of Go's local offset (`+01:00`). The layout,
/// the fractional-second trimming and the out-of-range behaviour are identical.
///
/// Go: `appendJSONTime` in `log/slog/json_handler.go`.
///
/// # Errors
///
/// [`TIME_YEAR_RANGE_ERROR`] when the year falls outside `[0, 9999]`, which is
/// what slog renders in place of the value.
pub fn format_rfc3339_nano(t: SystemTime) -> Result<String, &'static str> {
    let (seconds, nanos) = split_time(t);
    let days = seconds.div_euclid(SECONDS_PER_DAY);
    let seconds_of_day = seconds.rem_euclid(SECONDS_PER_DAY);

    let (year, month, day) = civil_from_days(days);
    if !(0..10_000).contains(&year) {
        return Err(TIME_YEAR_RANGE_ERROR);
    }

    let hour = seconds_of_day / 3_600;
    let minute = (seconds_of_day % 3_600) / 60;
    let second = seconds_of_day % 60;

    let mut out = format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}");
    if nanos != 0 {
        // Go's ".999999999" drops trailing zeroes and emits nothing at all when
        // the fraction is zero.
        let fraction = format!("{nanos:09}");
        let fraction = fraction.trim_end_matches('0');
        out.push('.');
        out.push_str(fraction);
    }
    out.push('Z');
    Ok(out)
}

/// Splits a [`SystemTime`] into whole seconds since the Unix epoch plus the
/// nanosecond remainder, in Go's `time.Unix(sec, nsec)` convention (a remainder
/// that is never negative).
fn split_time(t: SystemTime) -> (i128, u32) {
    let total_nanos: i128 = match t.duration_since(UNIX_EPOCH) {
        Ok(elapsed) => i128::try_from(elapsed.as_nanos()).unwrap_or(i128::MAX),
        Err(earlier) => -i128::try_from(earlier.duration().as_nanos()).unwrap_or(i128::MAX),
    };
    let seconds = total_nanos.div_euclid(NANOS_PER_SECOND);
    let nanos = u32::try_from(total_nanos.rem_euclid(NANOS_PER_SECOND)).unwrap_or(0);
    (seconds, nanos)
}

/// Converts a day count relative to the Unix epoch into a `(year, month, day)`
/// triple.
///
/// Go: the calendar arithmetic behind `time.Time.Date()`, here via Howard
/// Hinnant's `civil_from_days` (days since 1970-01-01, floor division, so
/// pre-epoch dates work exactly like Go's).
fn civil_from_days(days_since_epoch: i128) -> (i128, u32, u32) {
    let z = days_since_epoch + DAYS_FROM_CIVIL_ERA;
    let era = z.div_euclid(DAYS_PER_ERA);
    let day_of_era = z - era * DAYS_PER_ERA; // [0, 146096]

    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365; // [0, 399]
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100); // [0, 365]
    let month_index = (5 * day_of_year + 2) / 153; // [0, 11]
    let day = day_of_year - (153 * month_index + 2) / 5 + 1; // [1, 31]
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    }; // [1, 12]
    let year = if month <= 2 { year + 1 } else { year };
    (year, month as u32, day as u32)
}

/// Appends `s` as a JSON string literal (including the surrounding quotes).
///
/// Go: `appendEscapedJSONString` in `log/slog/json_handler.go`, a copy of
/// `encoding/json/encode.go` with `escapeHTML: false`, so only the ASCII control
/// characters, `"` and `\` are escaped — `<`, `>`, `&` and DEL are left alone.
/// U+2028/U+2029 are always escaped because they break JSONP.
pub fn append_json_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // Go escapes every other byte below 0x20 as \u00xx with lowercase hex.
            ch if (ch as u32) < 0x20 => {
                out.push_str("\\u00");
                out.push(char::from_digit((ch as u32) >> 4, 16).unwrap_or('0'));
                out.push(char::from_digit(ch as u32 & 0xF, 16).unwrap_or('0'));
            }
            // Go: U+2028 LINE SEPARATOR and U+2029 PARAGRAPH SEPARATOR.
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            ch => out.push(ch),
        }
    }
    out.push('"');
}

/// Appends `f` the way Go's `encoding/json` marshals a float64, which is what
/// `slog`'s JSON handler uses for `KindFloat64` values.
///
/// Go: `floatEncoder` in `encoding/json/encode.go` — `strconv.AppendFloat` with
/// the shortest representation that round-trips, switching to `'e'` style outside
/// `[1e-6, 1e21)` and stripping the leading zero of a two-digit negative
/// exponent. Non-finite values are unsupported by `encoding/json`; slog renders
/// the resulting error as the string `!ERROR:<msg>`.
pub fn append_json_float(out: &mut String, f: f64) {
    if !f.is_finite() {
        // Go: `&UnsupportedValueError{}` — "json: unsupported value: <float>".
        let unsupported = if f.is_nan() {
            "NaN".to_string()
        } else if f > 0.0 {
            "+Inf".to_string()
        } else {
            "-Inf".to_string()
        };
        out.push_str("!ERROR:json: unsupported value: ");
        out.push_str(&unsupported);
        return;
    }

    let abs = f.abs();
    if f != 0.0 && (abs < 1e-6 || abs >= 1e21) {
        // 'e' style. Rust's shortest exponent form carries no '+' sign and never
        // pads the exponent, so the rendering is normalised here.
        let rendered = format!("{f:e}");
        if let Some((mantissa, exponent)) = rendered.split_once('e') {
            let exponent: i32 = exponent.parse().unwrap_or_default();
            out.push_str(mantissa);
            out.push('e');
            out.push(if exponent < 0 { '-' } else { '+' });
            out.push_str(&exponent.unsigned_abs().to_string());
            return;
        }
        out.push_str(&rendered);
        return;
    }

    // 'f' style: the shortest round-tripping representation without an exponent.
    out.push_str(&format!("{f}"));
}

/// Renders a Go `time.Duration` the way slog's JSON handler does.
///
/// Go: `case KindDuration: *s.buf = strconv.AppendInt(*s.buf, int64(v.Duration()), 10)`
/// — durations are emitted as plain nanoseconds.
#[must_use]
pub fn duration_nanos(d: Duration) -> i128 {
    i128::try_from(d.as_nanos()).unwrap_or(i128::MAX)
}

/// Joins already-rendered JSON fragments into a single JSON object.
///
/// Go: `handleState.sep` tracks whether a `,` is needed before the next key; a
/// comma-join of the fragments is exactly that logic.
#[must_use]
pub fn join_fragments(fragments: &[String]) -> String {
    let mut out = String::from("{");
    for (index, fragment) in fragments.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(fragment);
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_strings_the_way_json_does() {
        let mut out = String::new();
        append_json_string(&mut out, "a\"b\\c\nd\te");
        assert_eq!(out, "\"a\\\"b\\\\c\\nd\\te\"");
    }

    #[test]
    fn escapes_control_characters_and_keeps_unicode() {
        let mut out = String::new();
        append_json_string(&mut out, "\u{01}é");
        assert!(out.contains("\\u0001"), "control byte not escaped: {}", out);
        assert!(out.contains('é'), "unicode was mangled: {}", out);
    }

    #[test]
    fn formats_rfc3339_nano_for_a_known_instant() {
        let t = std::time::UNIX_EPOCH;
        let stamp = format_rfc3339_nano(t).expect("format");
        assert!(
            stamp.starts_with("1970-01-01T00:00:00"),
            "unexpected stamp: {}",
            stamp
        );
    }

    #[test]
    fn nanosecond_precision_survives() {
        let t = std::time::UNIX_EPOCH + std::time::Duration::new(1_700_000_000, 123_456_789);
        let stamp = format_rfc3339_nano(t).expect("format");
        assert!(stamp.contains(".123456789"), "nanoseconds lost: {}", stamp);
    }

    #[test]
    fn floats_render_like_go() {
        let mut out = String::new();
        append_json_float(&mut out, 3.5);
        assert_eq!(out, "3.5");
        let mut whole = String::new();
        append_json_float(&mut whole, 4.0);
        assert_eq!(whole, "4");
    }

    #[test]
    fn duration_nanos_and_join_fragments() {
        assert_eq!(duration_nanos(Duration::from_millis(2)), 2_000_000);
        // Fragments of an emitted attribute path are joined with a comma, the
        // way a dotted path reads in the JSON the logger emits.
        let joined = join_fragments(&["a".to_string(), "b".to_string()]);
        assert_eq!(joined, "{a,b}");
        assert_eq!(join_fragments(&[]), "{}");
    }
}
