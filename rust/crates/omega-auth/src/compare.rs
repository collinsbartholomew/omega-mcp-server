//! Constant-time comparison of two byte slices.
//!
//! Mirrors Go `crypto/subtle.ConstantTimeCompare`: it returns `true` only
//! when the slices are equal, always iterating every byte so the result does
//! not leak which position (if any) differs.

/// Compare `a` and `b` in constant time.
///
/// Returns `true` if the slices have the same length and every byte matches,
/// `false` otherwise. The comparison always touches all `a.len()` bytes when
/// the lengths match, so the elapsed time does not depend on the position of
/// a mismatch.
pub fn constant_time_compare(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut result: u8 = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        result |= x ^ y;
    }
    result == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_slices_match() {
        assert!(constant_time_compare(b"abc", b"abc"));
        assert!(constant_time_compare(b"", b""));
        assert!(constant_time_compare(b"nvapi-abc123", b"nvapi-abc123"));
    }

    #[test]
    fn differing_length_never_matches() {
        assert!(!constant_time_compare(b"abc", b"abcd"));
        assert!(!constant_time_compare(b"", b"a"));
        assert!(!constant_time_compare(b"a", b""));
    }

    #[test]
    fn same_length_different_content_does_not_match() {
        assert!(!constant_time_compare(b"abc", b"abd"));
        assert!(!constant_time_compare(b"nvapi-aaa", b"nvapi-bbb"));
        assert!(!constant_time_compare(b"\x00\x01\x02", b"\x00\x01\x03"));
    }

    #[test]
    fn prefix_mismatch_detected() {
        // First byte differs.
        assert!(!constant_time_compare(b"\x01\x02\x03", b"\x02\x02\x03"));
        // Last byte differs.
        assert!(!constant_time_compare(b"\x01\x02\x03", b"\x01\x02\x04"));
        // Middle byte differs.
        assert!(!constant_time_compare(b"\x01\x02\x03", b"\x01\xff\x03"));
    }
}
