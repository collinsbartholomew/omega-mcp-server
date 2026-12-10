//! `Duration` and `Size` are the two custom scalar types of the settings
//! file.
//!
//! Ported from `omega/internal/settings/settings.go` (`Duration`,
//! `Size`, `Duration.MarshalJSON`, `Duration.UnmarshalJSON`,
//! `Size.MarshalJSON`, `Size.UnmarshalJSON`). The Go side leans on
//! `time.ParseDuration` and `time.Duration.String()`; both are
//! reimplemented here because the crate is dependency-free.

use std::fmt;

use crate::json;

/// Nanoseconds per unit, mirroring Go's `time` package constants.
const NANOSECOND: i64 = 1;
const MICROSECOND: i64 = 1_000;
const MILLISECOND: i64 = 1_000_000;
const SECOND: i64 = 1_000_000_000;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;

/// A `time.Duration` that reads and writes `"10m"`-style strings, and also
/// accepts a bare number of seconds so hand-written files stay readable.
///
/// Ported from `omega/internal/settings/settings.go` (`Duration`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Duration(pub i64);

impl Duration {
    /// Returns the duration in nanoseconds, the way `time.Duration(d)` does.
    pub fn nanos(&self) -> i64 {
        self.0
    }

    /// Formats the duration the way Go's `time.Duration.String()` does.
    pub fn to_go_string(&self) -> String {
        format_go_duration(self.0)
    }

    /// Returns the duration in seconds as a float, which is what the Go
    /// `Duration` unmarshaller computes for a bare JSON number.
    pub fn seconds_f64(&self) -> f64 {
        self.0 as f64 / SECOND as f64
    }

    /// Marshals the duration the way `Duration.MarshalJSON` does: a quoted
    /// Go duration string.
    pub fn marshal_json(&self) -> String {
        json::quote(&self.to_go_string())
    }
}

impl fmt::Display for Duration {
    /// Same output as Go's `time.Duration.String()`, which is what the JSON
    /// marshaller emits for a `Duration`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&format_go_duration(self.0))
    }
}

/// Formats nanoseconds the way Go's `time.Duration.String()` does: at most
/// hours, minutes and seconds, with trailing fractional zeros dropped.
///
/// Ported from Go's `time.Duration.String()`.
pub fn format_go_duration(nanos: i64) -> String {
    if nanos == 0 {
        return "0s".to_string();
    }
    let negative = nanos < 0;
    let value = (nanos as i128).unsigned_abs();
    let mut body = if value < SECOND as u128 {
        // Sub-second durations print with the smallest fitting unit.
        let precision;
        let unit;
        if value < MICROSECOND as u128 {
            precision = 0;
            unit = "ns";
        } else if value < MILLISECOND as u128 {
            precision = 3;
            unit = "\u{b5}s";
        } else {
            precision = 6;
            unit = "ms";
        }
        let (whole, fraction) = format_fraction(value as u64, precision);
        if fraction.is_empty() {
            format!("{}{}", whole, unit)
        } else {
            format!("{}.{}{}", whole, fraction, unit)
        }
    } else {
        let total_seconds = (value / SECOND as u128) as u64;
        let (_, fraction) = format_fraction((value % SECOND as u128) as u64, 9);
        let seconds = total_seconds % 60;
        let minutes_total = total_seconds / 60;
        let minutes = minutes_total % 60;
        let hours = minutes_total / 60;
        let mut text = String::new();
        if hours > 0 {
            text.push_str(&format!("{}h", hours));
        }
        if minutes_total > 0 {
            text.push_str(&format!("{}m", minutes));
        }
        text.push_str(&seconds.to_string());
        if !fraction.is_empty() {
            text.push('.');
            text.push_str(&fraction);
        }
        text.push('s');
        text
    };
    if negative {
        body.insert(0, '-');
    }
    body
}

/// Formats `value` as `<integer>.<fraction>` with `precision` decimal
/// places, dropping trailing zeros (and the dot with them). This is Go's
/// `fmtFrac`/`fmtInt` pair used by `time.Duration.String()`.
fn format_fraction(value: u64, precision: u32) -> (String, String) {
    let mut rest = value;
    let mut digits: Vec<u8> = Vec::new();
    for _ in 0..precision {
        let digit = (rest % 10) as u8;
        rest /= 10;
        if digit != 0 || !digits.is_empty() {
            digits.push(digit);
        }
    }
    digits.reverse();
    let fraction: String = digits.iter().map(|d| (b'0' + *d) as char).collect();
    (rest.to_string(), fraction)
}

/// Parses a Go duration string such as `"1h30m"`, `"45m"` or `"1.5s"`.
///
/// Ported from Go's `time.ParseDuration`: the sign is optional, every
/// component carries a unit, and the accepted spellings are `ns`, `us`,
/// `\u{b5}s`, `\u{3bc}s`, `ms`, `s`, `m` and `h`. The error text matches
/// Go's.
pub fn parse_go_duration(text: &str) -> Result<i64, String> {
    let mut rest = text;
    let mut negative = false;
    if let Some(stripped) = rest.strip_prefix('-') {
        negative = true;
        rest = stripped;
    } else if let Some(stripped) = rest.strip_prefix('+') {
        rest = stripped;
    }
    // Go's special case: "0" (with an optional sign) is zero.
    if rest == "0" {
        return Ok(0);
    }
    if rest.is_empty() {
        return Err(format!("time: invalid duration {:?}", text));
    }
    let mut total: i64 = 0;
    while !rest.is_empty() {
        let (whole, fraction, after_number) = read_number(rest)?;
        rest = after_number;
        let (unit, after_unit) = read_unit(rest)?;
        rest = after_unit;
        let factor = match unit {
            "ns" => NANOSECOND,
            "us" | "\u{b5}s" | "\u{3bc}s" => MICROSECOND,
            "ms" => MILLISECOND,
            "s" => SECOND,
            "m" => MINUTE,
            "h" => HOUR,
            _ => {
                return Err(format!(
                    "time: unknown unit \"{}\" in duration \"{}\"",
                    unit, text
                ));
            }
        };
        // Go scales the integer part first and guards the overflow, then
        // adds the fraction through float64 so a fraction of an hour stays
        // nanosecond-accurate.
        if whole > (i64::MAX / factor) {
            return Err(format!("time: invalid duration \"{}\"", text));
        }
        let mut scaled = whole * factor;
        if let Some(fraction) = fraction {
            scaled += (fraction * factor as f64) as i64;
        }
        total = match total.checked_add(scaled) {
            Some(sum) => sum,
            None => return Err(format!("time: invalid duration \"{}\"", text)),
        };
        if total < 0 {
            return Err(format!("time: invalid duration \"{}\"", text));
        }
    }
    if negative {
        total = -total;
    }
    Ok(total)
}

/// Reads the leading `[0-9]*(\.[0-9]*)?` run of a duration component.
fn read_number(text: &str) -> Result<(i64, Option<f64>, &str), String> {
    let bytes = text.as_bytes();
    let mut index = 0;
    let mut saw_integer = false;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
        saw_integer = true;
    }
    let whole_text = &text[..index];
    let mut fraction = None;
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        let fraction_start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        let fraction_text = &text[fraction_start..index];
        if !fraction_text.is_empty() {
            fraction = Some(
                format!("0.{}", fraction_text)
                    .parse::<f64>()
                    .map_err(|_| format!("time: invalid fraction \"{}\"", text))?,
            );
        }
    }
    if !saw_integer && fraction.is_none() {
        return Err(format!("time: invalid duration \"{}\"", text));
    }
    let whole = if whole_text.is_empty() {
        0
    } else {
        whole_text
            .parse::<i64>()
            .map_err(|_| format!("time: invalid duration \"{}\"", text))?
    };
    Ok((whole, fraction, &text[index..]))
}

/// Reads the unit run of a duration component: the leading characters that
/// are neither digits nor a dot.
fn read_unit(text: &str) -> Result<(&str, &str), String> {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() && !(bytes[index].is_ascii_digit() || bytes[index] == b'.') {
        index += 1;
    }
    if index == 0 {
        return Err(format!("time: missing unit in duration \"{}\"", text));
    }
    Ok((&text[..index], &text[index..]))
}

/// A byte count that accepts plain numbers or `"512M"`/`"4G"` strings.
///
/// Ported from `omega/internal/settings/settings.go` (`Size`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Size(pub i64);

impl Size {
    /// Marshals the size the way `Size.MarshalJSON` does: the integer, or
    /// the literal `0` for a zero value.
    pub fn marshal_json(&self) -> String {
        self.0.to_string()
    }

    /// Reads the size the way `Size.UnmarshalJSON` does: a bare number, a
    /// quoted number, or a number with one of the Go suffixes (`k`, `K`,
    /// `m`, `M`, `g`, `G`). `null` and `""` leave the value untouched.
    pub fn unmarshal_json(&mut self, data: &str) -> Result<(), String> {
        let mut raw = data.trim().to_string();
        if raw == "null" || raw == "\"\"" {
            return Ok(());
        }
        if let Some(unquoted) = json::unquote(&raw) {
            raw = unquoted.trim().to_string();
        }
        let multiplier = match raw.chars().last() {
            Some('k') | Some('K') => 1 << 10,
            Some('m') | Some('M') => 1 << 20,
            Some('g') | Some('G') => 1 << 30,
            _ => 1,
        };
        if multiplier != 1 {
            raw.pop();
        }
        let value: i64 = raw
            .trim()
            .parse()
            .map_err(|_| format!("invalid size \"{}\"", raw.trim()))?;
        self.0 = value * multiplier;
        Ok(())
    }
}

/// Reads a `Duration` the way `Duration.UnmarshalJSON` does: a quoted Go
/// duration string, or a bare number of seconds. `null` and `""` leave the
/// value untouched (Go returns early without assigning).
pub fn unmarshal_duration(data: &str) -> Result<Option<Duration>, String> {
    let raw = data.trim();
    if raw == "null" || raw == "\"\"" {
        return Ok(None);
    }
    if let Some(unquoted) = json::unquote(raw) {
        return match parse_go_duration(&unquoted) {
            Ok(nanos) => Ok(Some(Duration(nanos))),
            Err(message) => Err(format!("invalid duration \"{}\": {}", unquoted, message)),
        };
    }
    let seconds: f64 = raw
        .parse()
        .map_err(|_| format!("invalid duration \"{}\"", raw))?;
    Ok(Some(Duration((seconds * SECOND as f64) as i64)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_go_durations() {
        assert_eq!(format_go_duration(0), "0s");
        assert_eq!(format_go_duration(45 * MINUTE), "45m0s");
        assert_eq!(format_go_duration(90 * MINUTE), "1h30m0s");
        assert_eq!(format_go_duration(10 * MINUTE), "10m0s");
        assert_eq!(format_go_duration(6 * HOUR), "6h0m0s");
        assert_eq!(format_go_duration(HOUR + 2 * MINUTE), "1h2m0s");
        assert_eq!(format_go_duration(30 * SECOND), "30s");
        assert_eq!(format_go_duration(2 * MINUTE), "2m0s");
        assert_eq!(format_go_duration(1 * MINUTE), "1m0s");
        assert_eq!(format_go_duration(59 * SECOND), "59s");
        assert_eq!(format_go_duration(SECOND + 500 * MILLISECOND), "1.5s");
        assert_eq!(
            format_go_duration(MICROSECOND + MICROSECOND / 2),
            "1.5\u{b5}s"
        );
        assert_eq!(format_go_duration(MILLISECOND + MILLISECOND / 4), "1.25ms");
        assert_eq!(format_go_duration(500 * NANOSECOND), "500ns");
        assert_eq!(format_go_duration(-5 * MINUTE), "-5m0s");
    }

    #[test]
    fn parses_go_durations() {
        assert_eq!(parse_go_duration("0"), Ok(0));
        assert_eq!(parse_go_duration("1h30m"), Ok(90 * MINUTE));
        assert_eq!(parse_go_duration("10m"), Ok(10 * MINUTE));
        assert_eq!(parse_go_duration("45m"), Ok(45 * MINUTE));
        assert_eq!(parse_go_duration("1.5s"), Ok(SECOND + 500 * MILLISECOND));
        assert_eq!(parse_go_duration("6h"), Ok(6 * HOUR));
        assert_eq!(parse_go_duration("1500s"), Ok(1500 * SECOND));
        assert_eq!(parse_go_duration("-5m"), Ok(-5 * MINUTE));
        assert!(parse_go_duration("nonsense").is_err());
        assert!(parse_go_duration("10").is_err());
        assert!(parse_go_duration("").is_err());
        assert!(parse_go_duration("5x").is_err());
    }

    #[test]
    fn unmarshals_duration_and_size() {
        let parsed = unmarshal_duration("\"1h30m\"").unwrap();
        assert_eq!(parsed, Some(Duration(90 * MINUTE)));
        assert_eq!(
            unmarshal_duration("600").unwrap(),
            Some(Duration(10 * MINUTE))
        );
        assert_eq!(unmarshal_duration("null").unwrap(), None);
        assert_eq!(unmarshal_duration("\"\"").unwrap(), None);
        assert!(unmarshal_duration("\"nonsense\"").is_err());

        let mut size = Size(0);
        size.unmarshal_json("\"512M\"").unwrap();
        assert_eq!(size, Size(512 << 20));
        size.unmarshal_json("4096").unwrap();
        assert_eq!(size, Size(4096));
        size.unmarshal_json("\"4G\"").unwrap();
        assert_eq!(size, Size(4 << 30));
        size.unmarshal_json("\"2k\"").unwrap();
        assert_eq!(size, Size(2048));
        assert_eq!(size.marshal_json(), "2048");
        assert_eq!(Size(0).marshal_json(), "0");
    }
}
