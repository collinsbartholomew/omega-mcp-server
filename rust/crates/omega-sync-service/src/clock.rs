//! Time: the hybrid logical clock's tick, and parsing the timestamps the
//! Instabox API reports.
//!
//! The API answers with RFC 3339 (`2026-12-21T07:36:48.618261Z`) or `-` for
//! "never", and the run cap arithmetic is done in epoch seconds, so both
//! directions of the conversion live here rather than being reinvented at each
//! call site.

/// Current wall-clock microseconds — the source of a hybrid logical clock tick.
pub fn now_micros() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros() as i64)
        .unwrap_or(0)
}

/// Days since the epoch for a civil date (Howard Hinnant's `days_from_civil`).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as i64;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Unix seconds for a civil date and time, always UTC.
pub fn civil_to_unix(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 {
    days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + s
}

/// Parse an RFC 3339 timestamp to whole epoch seconds.
///
/// Accepts an optional fractional part and a trailing `Z` or `±HH:MM`; anything
/// else (including the API's `-` for "never started") is `None` rather than a
/// wrong number, because a wrong remaining-time is what triggers a handover.
pub fn parse_rfc3339_secs(text: &str) -> Option<i64> {
    let t = text.trim();
    if t.is_empty() || t == "-" {
        return None;
    }
    let bytes: Vec<char> = t.chars().collect();
    // YYYY-MM-DDTHH:MM:SS
    if bytes.len() < 19 {
        return None;
    }
    let num = |start: usize, end: usize| -> Option<i64> {
        let s: String = bytes[start..end].iter().collect();
        if !s.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        s.parse().ok()
    };
    if bytes[4] != '-'
        || bytes[7] != '-'
        || !(bytes[10] == 'T' || bytes[10] == ' ')
        || bytes[13] != ':'
        || bytes[16] != ':'
    {
        return None;
    }
    let y = num(0, 4)?;
    let mo = num(5, 7)?;
    let d = num(8, 10)?;
    let h = num(11, 13)?;
    let mi = num(14, 16)?;
    let s = num(17, 19)?;
    // Ranges are checked, not just digits: a plausible-but-impossible date
    // would silently produce a wrong remaining time, and that number is what
    // decides whether a handover fires.
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let mut secs = civil_to_unix(y, mo, d, h, mi, s);

    // Skip a fractional-seconds part, if present; its value is read separately
    // by `parse_rfc3339_micros`.
    let mut i = 19usize;
    if i < bytes.len() && bytes[i] == '.' {
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
    }
    // Offset: Z, or ±HH:MM.
    if i < bytes.len() {
        match bytes[i] {
            'Z' | 'z' => {}
            '+' | '-' => {
                if i + 6 > bytes.len() {
                    return None;
                }
                let oh = num(i + 1, i + 3)?;
                let om = num(i + 4, i + 6)?;
                let off = oh * 3600 + om * 60;
                secs += if bytes[i] == '-' { off } else { -off };
            }
            _ => return None,
        }
    } else {
        // No zone at all: treat as UTC, which is what the API emits.
    }
    Some(secs)
}

/// Parse an RFC 3339 timestamp to epoch microseconds, for comparisons against
/// the hybrid logical clock.
pub fn parse_rfc3339_micros(text: &str) -> Option<i64> {
    let t = text.trim();
    if t.is_empty() || t == "-" {
        return None;
    }
    let secs = parse_rfc3339_secs(t)?;
    // The fraction is read as an exact integer of microseconds rather than
    // scaled through a float: 0.618261 * 1e6 lands on 618260.999… in binary
    // floating point, and truncating that loses a microsecond of ordering —
    // which is exactly the ordering last-writer-wins decides on.
    let micros: i64 = t
        .split('.')
        .nth(1)
        .map(|f| {
            let digits: String = f.chars().take_while(|c| c.is_ascii_digit()).take(6).collect();
            format!("{digits:0<6}").parse().unwrap_or(0)
        })
        .unwrap_or(0);
    Some(secs * 1_000_000 + micros)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_api_timestamps_parse_to_the_instants_they_name() {
        // The exact shapes `instabox ls --json` produces, cross-checked against
        // `date -u -d` on the two run-start times the machines reported.
        assert_eq!(parse_rfc3339_secs("2026-12-21T07:36:48.618261Z"), Some(1_797_838_608));
        assert_eq!(parse_rfc3339_secs("2026-12-21T07:05:34.356423Z"), Some(1_797_836_734));
        assert_eq!(parse_rfc3339_secs("2024-01-01T00:00:00Z"), Some(1_704_067_200));
    }

    #[test]
    fn never_started_and_junk_are_none_not_zero() {
        assert_eq!(parse_rfc3339_secs("-"), None);
        assert_eq!(parse_rfc3339_secs(""), None);
        assert_eq!(parse_rfc3339_secs("not a date"), None);
        assert_eq!(parse_rfc3339_secs("2026-13-45T99:99:99Z"), None);
    }

    #[test]
    fn offsets_move_the_instant() {
        assert_eq!(parse_rfc3339_secs("2024-01-01T00:00:00+00:00"), Some(1_704_067_200));
        assert_eq!(parse_rfc3339_secs("2024-01-01T00:00:00-05:00"), Some(1_704_085_200));
        assert_eq!(parse_rfc3339_secs("2024-01-01T00:00:00Z"), Some(1_704_067_200));
    }

    #[test]
    fn microseconds_keep_the_fraction() {
        assert_eq!(parse_rfc3339_micros("2026-12-21T07:36:48.618261Z"), Some(1_797_838_608_618_261));
        assert_eq!(parse_rfc3339_micros("2024-01-01T00:00:00Z"), Some(1_704_067_200_000_000));
        assert_eq!(parse_rfc3339_micros("-"), None);
    }

    #[test]
    fn civil_round_trips_through_the_epoch() {
        for &(y, mo, d, h, mi, s) in &[
            (1970i64, 1i64, 1i64, 0i64, 0i64, 0i64),
            (2024, 2, 29, 23, 59, 59),
            (2026, 12, 21, 8, 46, 24),
            (2000, 2, 29, 12, 0, 0),
        ] {
            let secs = civil_to_unix(y, mo, d, h, mi, s);
            let back = parse_rfc3339_secs(&format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
                y, mo, d, h, mi, s
            ));
            assert_eq!(back, Some(secs), "round trip failed for {y}-{mo}-{d}");
        }
    }

    #[test]
    fn the_clock_moves_forward() {
        let a = now_micros();
        let b = now_micros();
        assert!(b >= a);
        assert!(a > 1_700_000_000_000_000, "microseconds, not milliseconds: {a}");
    }
}
