//! The session media fixer, ported from `internal/autosvc/mediafix.go`.
//!
//! ## What it is for
//!
//! Crush stores session history in a per-project SQLite database
//! (`<root>/crush.db`). Two things in that history make a provider reject an
//! entire request with a 422:
//!
//! * a base64 media blob (an image a tool returned) that has accumulated past
//!   a threshold, and
//! * a single C0 control byte (a NUL hole in a log file dumped into the
//!   session, a DEL byte in a metadata field).
//!
//! The fixer sweeps those databases and removes both. RUST-PORT-PLAN.md §6.5
//! lists the behaviour that must be preserved exactly; the short version is
//! that every detection rule is the Go one, that the plan is streamed one
//! message at a time, and that the write is a compare-and-swap UPDATE so a
//! live session is never reverted.
//!
//! ## Storage
//!
//! Go talks to SQLite through `modernc.org/sqlite` (CGO-free). This milestone
//! of the port is std-only — no crates.io dependencies, and there is no pure
//! Rust SQLite driver to reach for — so the statements the Go code issues are
//! spelled out verbatim here as the [`SessionStore`] port, and the reference
//! [`MemoryStore`] implementation carries the same predicates so the sweep
//! logic is exercised end to end. Plugging a real driver into the port is a
//! later milestone's job; nothing above the port changes when it lands.

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

use omega_logging::Attr;
use omega_settings::settings::MediaFix as SettingsMediaFix;

/// How many messages one control-byte sweep cleans per database when the
/// setting is unset.
///
/// Go: `defaultControlRowsPerSweep = 2000`.
pub const DEFAULT_CONTROL_ROWS_PER_SWEEP: i64 = 2000;

/// Controls the session media-fixer that prevents 422 "content safety
/// screening" errors from NVIDIA NIM by stripping base64 images from Crush
/// session history before they accumulate past the threshold.
///
/// Go: `type MediaFixConfig struct`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaFixConfig {
    pub enabled: bool,
    /// Images to keep per session (most recent).
    pub keep: i64,
    /// Strip when a session has this many images.
    pub threshold: i64,
    /// Poll interval for the daemon ticker.
    pub interval: Duration,
    /// Extra directories to search for `crush.db`.
    pub db_roots: Vec<String>,
    /// Skip databases larger than this (0 = no limit).
    pub max_db_bytes: i64,
    /// Caps how many messages one control-byte sweep cleans per database. A
    /// cleaned message stops matching the scan predicate, so the backlog
    /// drains over successive sweeps while memory stays flat (0 = the
    /// built-in default).
    pub max_control_rows_per_sweep: i64,
    /// Strips NUL and other C0 control bytes from message parts: one such
    /// byte makes the provider reject the entire request with 422 "input
    /// rejected by content safety screening", which kills every later turn of
    /// the session.
    pub sanitize_controls: bool,
}

impl MediaFixConfig {
    /// The effective per-sweep control-row cap.
    ///
    /// Go: `if maxRows <= 0 { maxRows = defaultControlRowsPerSweep }`.
    pub fn control_rows_per_sweep(&self) -> i64 {
        if self.max_control_rows_per_sweep > 0 {
            self.max_control_rows_per_sweep
        } else {
            DEFAULT_CONTROL_ROWS_PER_SWEEP
        }
    }
}

/// The built-in media fix defaults, used when the settings file omits a value.
///
/// Go: `func defaultMediaFixConfig() MediaFixConfig`.
pub fn default_media_fix_config() -> MediaFixConfig {
    MediaFixConfig {
        enabled: true,
        keep: 1,
        threshold: 2, // strip when a session has 2+ images (422 triggers ~10-15)
        interval: Duration::from_secs(60),
        max_db_bytes: 268435456,
        max_control_rows_per_sweep: DEFAULT_CONTROL_ROWS_PER_SWEEP,
        ..MediaFixConfig::default()
    }
}

/// Maps the settings section onto the daemon's media fix configuration.
///
/// Go: the `MediaFix: MediaFixConfig{...}` literal inside `configFromSettings`.
pub fn media_fix_from_settings(settings: &SettingsMediaFix) -> MediaFixConfig {
    MediaFixConfig {
        enabled: settings.enabled,
        keep: settings.keep,
        threshold: settings.threshold,
        interval: Duration::from_nanos(settings.interval.nanos().max(0) as u64),
        db_roots: settings.db_roots.clone(),
        max_db_bytes: settings.max_db_bytes.0,
        sanitize_controls: settings.sanitize_controls,
        max_control_rows_per_sweep: settings.max_control_rows_per_sweep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_go_values() {
        let cfg = default_media_fix_config();
        assert!(cfg.enabled);
        assert_eq!(cfg.keep, 1);
        assert_eq!(cfg.threshold, 2);
        assert_eq!(cfg.interval, Duration::from_secs(60));
        assert_eq!(cfg.max_db_bytes, 268435456);
        assert_eq!(cfg.control_rows_per_sweep(), 2000);
    }

    #[test]
    fn settings_map_onto_the_runtime_config() {
        let settings = SettingsMediaFix {
            enabled: true,
            keep: 3,
            threshold: 5,
            interval: omega_settings::Duration(2 * 60 * 1_000_000_000),
            max_db_bytes: omega_settings::Size(1024),
            sanitize_controls: true,
            max_control_rows_per_sweep: 7,
            db_roots: vec!["/data".to_string()],
        };
        let cfg = media_fix_from_settings(&settings);
        assert_eq!(cfg.keep, 3);
        assert_eq!(cfg.threshold, 5);
        assert_eq!(cfg.interval, Duration::from_secs(120));
        assert_eq!(cfg.max_db_bytes, 1024);
        assert_eq!(cfg.control_rows_per_sweep(), 7);
        assert_eq!(cfg.db_roots, vec!["/data".to_string()]);
        // A zero or negative cap falls back to the built-in default, like Go.
        let mut zero = cfg.clone();
        zero.max_control_rows_per_sweep = 0;
        assert_eq!(
            zero.control_rows_per_sweep(),
            DEFAULT_CONTROL_ROWS_PER_SWEEP
        );
    }

    // ---------------------------------------------------------------
    // The sweep, end to end over the reference store.
    //
    // Go: `internal/autosvc/mediafix_test.go`. The helpers below are the Go
    // ones (`mediaPayload`, `binaryParts`, `toolResultParts`), so the payloads
    // the assertions talk about are the payloads a real client produces.
    // ---------------------------------------------------------------

    /// A logger that discards everything, so a sweep logs nothing in tests.
    fn quiet_logger() -> omega_logging::Logger {
        omega_logging::Logger::new(omega_logging::Level::Info, |_line: &str| {})
    }

    /// Standard base64 with padding, Go's `base64.StdEncoding.EncodeToString`.
    fn encode_base64(data: &[u8]) -> String {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in data.chunks(3) {
            let group = [
                chunk[0],
                *chunk.get(1).unwrap_or(&0),
                *chunk.get(2).unwrap_or(&0),
            ];
            let bits = ((group[0] as u32) << 16) | ((group[1] as u32) << 8) | group[2] as u32;
            out.push(ALPHABET[(bits >> 18) as usize & 63] as char);
            out.push(ALPHABET[(bits >> 12) as usize & 63] as char);
            out.push(if chunk.len() > 1 {
                ALPHABET[(bits >> 6) as usize & 63] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                ALPHABET[bits as usize & 63] as char
            } else {
                '='
            });
        }
        out
    }

    /// A realistic base64 media blob: a genuine PNG signature plus padding,
    /// because the fixer validates the decoded signature.
    ///
    /// Go: `mediaPayload(seed)`.
    fn media_payload(seed: &str) -> String {
        let mut raw = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        for _ in 0..400 {
            raw.extend_from_slice(seed.as_bytes());
        }
        encode_base64(&raw)
    }

    /// A message whose parts carry a binary image part.
    ///
    /// Go: `binaryParts(payload)` — `json.Marshal` of the two-part array, with
    /// Go's sorted map keys.
    fn binary_parts(payload: &str) -> String {
        format!(
            r#"[{{"data":{{"Data":"{payload}","MIMEType":"image/png"}},"type":"binary"}},{{"data":{{"text":"hello"}},"type":"text"}}]"#
        )
    }

    /// A message whose parts carry a tool result holding the payload inline.
    ///
    /// Go: `toolResultParts(payload)`.
    fn tool_result_parts(payload: &str) -> String {
        format!(r#"[{{"data":{{"data":"{payload}"}},"type":"tool_result"}}]"#)
    }

    /// Go: `TestFixSessionKeepsMostRecentImage`.
    #[test]
    fn fix_session_keeps_most_recent_image() {
        let mut store = MemoryStore::new();
        store.add_session("session-a", "session-a");
        let first = media_payload("A");
        let second = media_payload("B");
        let third = media_payload("C");
        store.add_message("m1", "session-a", &binary_parts(&first));
        store.add_message("m2", "session-a", &tool_result_parts(&second));
        store.add_message("m3", "session-a", &binary_parts(&third));

        let plan = plan_session_images(&store, "session-a").unwrap();
        assert_eq!(plan.images.len(), 3, "three blobs were planned");
        let (updated, removed) = apply_session_plan(&store, &plan, 1).unwrap();
        assert_eq!(updated, 2, "two messages were rewritten");
        assert_eq!(removed, (first.len() + second.len()) as i64);
        assert!(
            !store.message_parts("m1").unwrap().contains(&first),
            "m1 kept its image"
        );
        assert!(
            !store.message_parts("m2").unwrap().contains(&second),
            "m2 kept its image"
        );
        assert!(
            store.message_parts("m3").unwrap().contains(&third),
            "m3 lost the kept image"
        );
    }

    /// Go: `TestFixSessionLeavesNonMediaToolResultsAlone` — a long "AAAA..."
    /// text payload must never be mistaken for MP4 media.
    #[test]
    fn fix_session_leaves_non_media_tool_results_alone() {
        let mut store = MemoryStore::new();
        store.add_session("session-text", "session-text");
        let text = format!("AAAA{}", "not an image ".repeat(80));
        store.add_message("t1", "session-text", &tool_result_parts(&text));

        let plan = plan_session_images(&store, "session-text").unwrap();
        assert!(plan.images.is_empty(), "a text tool result is not media");
        let (updated, removed) = apply_session_plan(&store, &plan, 0).unwrap();
        assert_eq!((updated, removed), (0, 0));
        assert!(
            store.message_parts("t1").unwrap().contains("not an image"),
            "the text was destroyed"
        );
    }

    /// Go: `TestFixSessionKeepZeroStripsEveryImage`.
    #[test]
    fn fix_session_keep_zero_strips_every_image() {
        let mut store = MemoryStore::new();
        store.add_session("session-b", "session-b");
        let payload = media_payload("D");
        store.add_message("m1", "session-b", &binary_parts(&payload));
        store.add_message("m2", "session-b", &binary_parts(&payload));

        let plan = plan_session_images(&store, "session-b").unwrap();
        let (updated, removed) = apply_session_plan(&store, &plan, 0).unwrap();
        assert_eq!(updated, 2);
        assert_eq!(removed, 2 * payload.len() as i64);
        assert!(
            !store.message_parts("m2").unwrap().contains(&payload),
            "m2 kept its image"
        );
    }

    /// Go: `TestPlanSessionImagesCountsMediaMessages`.
    #[test]
    fn plan_session_images_counts_media_messages() {
        let mut store = MemoryStore::new();
        store.add_session("session-c", "session-c");
        store.add_message("m1", "session-c", &binary_parts(&media_payload("E")));
        store.add_message("m2", "session-c", &binary_parts(&media_payload("F")));
        store.add_message(
            "m3",
            "session-c",
            r#"[{"data":{"text":"plain"},"type":"text"}]"#,
        );

        let plan = plan_session_images(&store, "session-c").unwrap();
        assert_eq!(plan.media_messages, 2);
        assert_eq!(plan.images.len(), 2);
    }

    /// Go: `TestPlanSessionImagesKeepsNonMediaBinaries`.
    #[test]
    fn plan_session_images_keeps_non_media_binaries() {
        let mut store = MemoryStore::new();
        store.add_session("session-f", "session-f");
        store.add_message(
            "m1",
            "session-f",
            &format!(
                r#"[{{"data":{{"Data":"{}","MIMEType":"text/plain","Path":"notes.txt"}},"type":"binary"}}]"#,
                "z".repeat(800)
            ),
        );

        let plan = plan_session_images(&store, "session-f").unwrap();
        assert!(plan.images.is_empty(), "a text attachment is not media");
    }

    /// The compare-and-swap guard: a message rewritten between the plan and
    /// the write keeps the newer content instead of being reverted.
    ///
    /// Go: the `skipped` branch of `applySessionPlan`.
    #[test]
    fn apply_session_plan_skips_a_message_that_changed() {
        let mut store = MemoryStore::new();
        store.add_session("session-live", "session-live");
        let payload = media_payload("L");
        store.add_message("m1", "session-live", &binary_parts(&payload));
        store.add_message("m2", "session-live", &binary_parts(&payload));
        store.add_message("m3", "session-live", &binary_parts(&media_payload("M")));

        // The plan is taken, then the session writes to m1 before the sweep's
        // UPDATE runs: the store's compare-and-swap refuses the write, so the
        // newer content survives and the message is not counted as updated.
        let plan = plan_session_images(&store, "session-live").unwrap();
        let rewritten = r#"[{"data":{"text":"newer"},"type":"text"}]"#;
        store
            .update_parts("m1", rewritten, &store.message_parts("m1").unwrap())
            .unwrap();
        let (updated, _removed) = apply_session_plan(&store, &plan, 1).unwrap();
        assert_eq!(
            updated, 1,
            "only the message that still matched was rewritten; m1 and m2 were stripped"
        );
        assert_eq!(
            store.message_parts("m1").unwrap(),
            r#"[{"data":{"text":"newer"},"type":"text"}]"#,
            "the live write was reverted"
        );
    }

    /// Go: `TestApplySessionPlanVerifiesStrip`.
    #[test]
    fn apply_session_plan_verifies_strip() {
        let mut store = MemoryStore::new();
        store.add_session("session-a", "session-a");
        let first = media_payload("A");
        let second = media_payload("B");
        store.add_message("m1", "session-a", &binary_parts(&first));
        store.add_message("m2", "session-a", &binary_parts(&second));

        let plan = plan_session_images(&store, "session-a").unwrap();
        assert_eq!(plan.images.len(), 2);
        let (updated, removed) = apply_session_plan(&store, &plan, 1).unwrap();
        assert_eq!(updated, 1);
        assert!(removed > 0);
        let left = count_media_blobs(&store, "session-a").unwrap();
        assert_eq!(left, THRESHOLD_KEPT, "one blob is kept");
        assert!(
            !store.message_parts("m1").unwrap().contains(&first),
            "m1 kept its image"
        );
        assert!(
            store.message_parts("m2").unwrap().contains(&second),
            "m2 lost the kept image"
        );
    }

    /// Go: `TestRunMediaFixStripsAndThenSkipsUnchangedSession` — the sweep
    /// records the session's scan state so the next pass does nothing.
    #[test]
    fn run_media_fix_strips_and_then_skips_unchanged_session() {
        let home = tempfile::tempdir().unwrap();
        let well_known = home.path().join(".crush");
        std::fs::create_dir_all(&well_known).unwrap();
        std::fs::write(well_known.join("crush.db"), b"not a real database").unwrap();
        let lookup = |key: &str| {
            if key == "HOME" {
                home.path().to_string_lossy().into_owned()
            } else {
                String::new()
            }
        };

        let mut store = MemoryStore::new();
        store.add_session("session-d", "session-d");
        let payload = media_payload("G");
        store.add_message("m1", "session-d", &binary_parts(&payload));
        store.add_message("m2", "session-d", &binary_parts(&payload));

        let logger = quiet_logger();
        let cfg = MediaFixConfig {
            enabled: true,
            keep: 1,
            threshold: 2,
            interval: Duration::from_secs(60),
            db_roots: Vec::new(),
            ..MediaFixConfig::default()
        };
        let scans = SessionScanCache::new();
        let discovery = DiscoveryCache::new();
        let fixed =
            run_media_fix(&store, &cfg, &logger, &scans, &discovery, None, &lookup).unwrap();
        assert_eq!(fixed, 1, "one session was fixed");
        let key = format!(
            "{}\u{0}session-d",
            well_known.join("crush.db").to_string_lossy()
        );
        let state = scans.get(&key).expect("the scan state was recorded");
        assert_eq!(state.messages, 2);

        // The second pass finds the same state and does nothing.
        let fixed =
            run_media_fix(&store, &cfg, &logger, &scans, &discovery, None, &lookup).unwrap();
        assert_eq!(fixed, 0, "the unchanged session was skipped");
    }

    /// Go: `TestRunMediaFixSkipsOversizedDatabase`.
    #[test]
    fn run_media_fix_skips_oversized_database() {
        let home = tempfile::tempdir().unwrap();
        let well_known = home.path().join(".crush");
        std::fs::create_dir_all(&well_known).unwrap();
        std::fs::write(well_known.join("crush.db"), b"x".repeat(64)).unwrap();
        let lookup = |key: &str| {
            if key == "HOME" {
                home.path().to_string_lossy().into_owned()
            } else {
                String::new()
            }
        };

        let mut store = MemoryStore::new();
        store.add_session("session-e", "session-e");
        let payload = media_payload("H");
        store.add_message("m1", "session-e", &binary_parts(&payload));
        store.add_message("m2", "session-e", &binary_parts(&payload));

        let logger = quiet_logger();
        let cfg = MediaFixConfig {
            enabled: true,
            keep: 1,
            threshold: 2,
            interval: Duration::from_secs(60),
            db_roots: Vec::new(),
            max_db_bytes: 1,
            ..MediaFixConfig::default()
        };
        let scans = SessionScanCache::new();
        let discovery = DiscoveryCache::new();
        let fixed =
            run_media_fix(&store, &cfg, &logger, &scans, &discovery, None, &lookup).unwrap();
        assert_eq!(fixed, 0, "the oversized database was skipped");
    }

    /// A disabled sweep does nothing at all.
    #[test]
    fn run_media_fix_is_a_no_op_when_disabled() {
        let home = tempfile::tempdir().unwrap();
        let lookup = |key: &str| {
            if key == "HOME" {
                home.path().to_string_lossy().into_owned()
            } else {
                String::new()
            }
        };
        let store = MemoryStore::new();
        let cfg = MediaFixConfig {
            db_roots: vec![home.path().to_string_lossy().into_owned()],
            ..MediaFixConfig::default()
        };
        let scans = SessionScanCache::new();
        let discovery = DiscoveryCache::new();
        assert_eq!(
            run_media_fix(
                &store,
                &cfg,
                &quiet_logger(),
                &scans,
                &discovery,
                None,
                &lookup
            )
            .unwrap(),
            0
        );
    }

    /// Go: `TestSanitizeSessionControlsStripsNUL`.
    #[test]
    fn sanitize_session_controls_strips_nul() {
        let mut store = MemoryStore::new();
        store.add_session("session-a", "session-a");
        store.add_message(
            "m1",
            "session-a",
            r#"[{"data":{"text":"before\u0000after"},"type":"text"},{"data":{"text":"bell\u0007here"},"type":"text"}]"#,
        );
        store.add_message(
            "m2",
            "session-a",
            r#"[{"data":{"text":"clean\ttext\nwith\tlegal\tcontrols"},"type":"text"}]"#,
        );

        let updated = sanitize_session_controls(&store, 0, &quiet_logger(), "/tmp/x/crush.db");
        assert_eq!(updated, 1);
        let got = store.message_parts("m1").unwrap();
        assert!(
            !got.contains("\\u0000") && !got.contains("\\u0007"),
            "control escapes survived: {got}"
        );
        assert!(
            got.contains("beforeafter") && got.contains("bellhere"),
            "surrounding text was lost: {got}"
        );
        assert_eq!(
            store.message_parts("m2").unwrap(),
            r#"[{"data":{"text":"clean\ttext\nwith\tlegal\tcontrols"},"type":"text"}]"#,
            "a clean message was rewritten"
        );
    }

    /// The unset cap falls back to the built-in default, like Go.
    #[test]
    fn sanitize_session_controls_uses_the_default_cap() {
        let mut store = MemoryStore::new();
        store.add_session("session-a", "session-a");
        for index in 0..DEFAULT_CONTROL_ROWS_PER_SWEEP + 3 {
            store.add_message(
                &format!("m{index}"),
                "session-a",
                r#"[{"data":{"text":"poisoned\u0000here"},"type":"text"}]"#,
            );
        }
        let updated = sanitize_session_controls(&store, 0, &quiet_logger(), "/tmp/x/crush.db");
        assert_eq!(
            updated, DEFAULT_CONTROL_ROWS_PER_SWEEP,
            "one sweep is capped"
        );
    }

    /// Go: `TestSanitizeSessionControlsCleansEveryField`.
    #[test]
    fn sanitize_session_controls_cleans_every_field() {
        let mut store = MemoryStore::new();
        store.add_session("session-a", "session-a");
        store.add_message(
            "m1",
            "session-a",
            r#"[{"data":{"input":"a\u007fb","metadata":{"tool":"x\u0000y"},"text":"clean"},"type":"tool_result"}]"#,
        );

        let updated = sanitize_session_controls(&store, 0, &quiet_logger(), "/tmp/x/crush.db");
        assert_eq!(updated, 1);
        let got = store.message_parts("m1").unwrap();
        assert!(
            !got.contains("\\u007f") && !got.contains("\\u0000"),
            "DEL and NUL survived: {got}"
        );
        assert!(
            got.contains("clean") && got.contains(r#""tool":"xy""#),
            "payloads were mangled: {got}"
        );
    }

    /// Go: `TestSanitizeSessionControlsDrainsBacklogAcrossSweeps` — a deep
    /// backlog drains over successive sweeps, not in one.
    #[test]
    fn sanitize_session_controls_drains_backlog_across_sweeps() {
        let mut store = MemoryStore::new();
        store.add_session("session-a", "session-a");
        const BACKLOG: i64 = 5;
        for index in 0..BACKLOG {
            store.add_message(
                &format!("m{index}"),
                "session-a",
                r#"[{"data":{"text":"before\u0000after"},"type":"text"}]"#,
            );
        }

        let logger = quiet_logger();
        let mut cleaned = 0;
        for _ in 0..BACKLOG + 1 {
            if cleaned >= BACKLOG {
                break;
            }
            cleaned += sanitize_session_controls(&store, 2, &logger, "/tmp/x/crush.db");
        }
        assert_eq!(cleaned, BACKLOG, "the whole backlog was drained");
        for index in 0..BACKLOG {
            let got = store.message_parts(&format!("m{index}")).unwrap();
            assert!(
                !got.contains("\\u0000"),
                "message m{index} is still poisoned: {got}"
            );
        }
    }

    /// Go: `TestStripControlCharacters`.
    #[test]
    fn strip_control_characters_cases() {
        assert_eq!(
            strip_control_characters("keep\ttab\nand\r\nnewlines"),
            "keep\ttab\nand\r\nnewlines"
        );
        assert_eq!(strip_control_characters("ab\u{0}c"), "abc");
        assert_eq!(strip_control_characters("plain text"), "plain text");
    }

    /// The detector's key shapes: a genuine PNG/JPEG/GIF/WEBP/RIFF/MP4/WebM
    /// signature is media, and a long non-media blob never is.
    ///
    /// Go: `TestIsBase64Media`.
    #[test]
    fn is_base64_media_checks_the_decoded_signature() {
        for accepted in [
            "iVBORw0KGgoAAAANSUhEUg",
            "/9j/4AAQSkZJRgABAQ",
            "R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7",
            "UklGRiQAAABXRUJQVlA4",
            "AAAAIGZ0eXBhdmlm",
            &webm_payload(),
        ] {
            assert!(is_base64_media(accepted), "{accepted} was refused");
        }
        for refused in [
            "",
            "not base64 at all",
            "AAAA not an image, just a long text payload with a four-byte prefix",
            "//5gQUJD", // decodes, but no known signature
        ] {
            assert!(!is_base64_media(refused), "{refused} was accepted");
        }
        // A payload that decodes to fewer than 12 bytes is never media.
        assert!(!is_base64_media("iVBORw0KGgo="));
    }

    /// A base64 payload whose decoded form is the WebM/Matroska EBML magic
    /// followed by eight more bytes, so the detector's 12-byte floor is met.
    fn webm_payload() -> String {
        let raw = [
            0x1A, 0x45, 0xDF, 0xA3, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        encode_base64(&raw)
    }

    /// The SQL pre-filter accepts every shape the detector finds, and nothing
    /// else.
    #[test]
    fn media_candidate_predicate_matches_the_detector_shapes() {
        assert!(matches_media_candidate_predicate(&binary_parts(
            &media_payload("A")
        )));
        assert!(matches_media_candidate_predicate(&tool_result_parts(
            &media_payload("A")
        )));
        assert!(!matches_media_candidate_predicate(
            r#"[{"data":{"text":"plain"},"type":"text"}]"#
        ));
    }

    /// Go: the discovery walk. Well-known locations are always checked, the
    /// skip directories are never entered, and the depth limit holds.
    #[test]
    fn find_crush_dbs_checks_the_well_known_locations_and_skips_dirs() {
        let home = tempfile::tempdir().unwrap();
        let lookup = |key: &str| {
            if key == "HOME" {
                home.path().to_string_lossy().into_owned()
            } else {
                String::new()
            }
        };
        let well_known = home.path().join(".crush");
        std::fs::create_dir_all(&well_known).unwrap();
        std::fs::write(well_known.join("crush.db"), b"db").unwrap();
        // A database inside a skipped directory must not be found.
        let node_modules = home.path().join("node_modules").join("deep");
        std::fs::create_dir_all(&node_modules).unwrap();
        std::fs::write(node_modules.join("crush.db"), b"db").unwrap();
        // A configured root is walked in full, whatever its depth.
        let root = home.path().join("project");
        let deep = root.join("a").join("b").join("c");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("crush.db"), b"db").unwrap();
        // Go's add() stats both well-known paths of a configured root, so both
        // must exist for the discovery to report no error.
        std::fs::write(root.join("crush.db"), b"db").unwrap();
        std::fs::create_dir_all(root.join(".crush")).unwrap();
        std::fs::write(root.join(".crush").join("crush.db"), b"db").unwrap();

        let (found, error) = find_crush_dbs(&[root.to_string_lossy().into_owned()], &lookup);
        assert!(error.is_none(), "discovery error: {error:?}");
        assert!(
            found.contains(&well_known.join("crush.db").to_string_lossy().into_owned()),
            "the home well-known database was not found"
        );
        assert!(
            found.contains(&root.join("crush.db").to_string_lossy().into_owned()),
            "the configured root's own database was not found"
        );
        assert!(
            found.contains(&deep.join("crush.db").to_string_lossy().into_owned()),
            "a configured root is walked in full, whatever its depth"
        );
        assert!(
            !found.contains(&node_modules.join("crush.db").to_string_lossy().into_owned()),
            "a skip directory was walked: {:?}",
            found
        );
        // The result is sorted, like Go's `sort.Strings`.
        let mut sorted = found.clone();
        sorted.sort();
        assert_eq!(found, sorted);
    }

    /// Go: the home walk rotates, so consecutive sweeps together cover the
    /// whole tree.
    #[test]
    fn walk_home_rotating_covers_every_entry() {
        let home = tempfile::tempdir().unwrap();
        let lookup = |key: &str| {
            if key == "HOME" {
                home.path().to_string_lossy().into_owned()
            } else {
                String::new()
            }
        };
        let mut expected = std::collections::BTreeSet::new();
        for index in 0..4 {
            let entry = home.path().join(format!("dir{index}"));
            std::fs::create_dir_all(&entry).unwrap();
            std::fs::write(entry.join("crush.db"), b"db").unwrap();
            expected.insert(entry.join("crush.db").to_string_lossy().into_owned());
        }
        // The budget is generous; the rotation is what advances the start.
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..8 {
            let (found, _) = find_crush_dbs(&[], &lookup);
            seen.extend(found);
        }
        assert!(
            expected.is_subset(&seen),
            "the rotation left part of home unvisited: {seen:?}"
        );
    }

    /// Go: the scan cache evicts a batch of the oldest entries, not all of
    /// them, so one full cache does not force every session to be re-planned.
    #[test]
    fn session_scan_cache_evicts_a_batch() {
        let cache = SessionScanCache::new();
        for index in 0..MAX_SESSION_SCAN_ENTRIES + 5 {
            cache.set(
                &format!("key{index}"),
                SessionScanState {
                    messages: 1,
                    max_row_id: 1,
                },
            );
        }
        // One eviction batch (a quarter of the cap) leaves when the cap is
        // reached: the oldest entries go, the rest stay.
        assert!(cache.get("key0").is_none(), "the oldest entry was evicted");
        assert!(
            cache
                .get(&format!("key{}", SESSION_SCAN_EVICT_BATCH))
                .is_some(),
            "a too-large batch was evicted"
        );
        assert!(
            cache
                .get(&format!("key{}", MAX_SESSION_SCAN_ENTRIES + 4))
                .is_some(),
            "the newest entry is present"
        );
    }

    /// Go: `mergeKnownDBs` unions the previous list with the fresh one and
    /// drops what no longer exists.
    #[test]
    fn merge_known_dbs_drops_deleted_databases() {
        let dir = tempfile::tempdir().unwrap();
        let kept = dir.path().join("kept");
        std::fs::create_dir_all(&kept).unwrap();
        let live = kept.join("crush.db");
        std::fs::write(&live, b"db").unwrap();
        let gone = dir.path().join("gone");
        std::fs::create_dir_all(&gone).unwrap();

        let merged = merge_known_dbs(
            &[
                live.to_string_lossy().into_owned(),
                gone.join("crush.db").to_string_lossy().into_owned(),
            ],
            &[live.to_string_lossy().into_owned()],
        );
        assert_eq!(
            merged,
            vec![live.to_string_lossy().into_owned()],
            "a deleted database was kept"
        );
    }

    /// Go: `trimSessionToSize` deletes the oldest messages until the session's
    /// total parts size is under the limit, in batches of 50.
    #[test]
    fn trim_session_to_size_deletes_the_oldest_messages() {
        let mut store = MemoryStore::new();
        store.add_session("session-trim", "session-trim");
        for index in 0..10 {
            store.add_message(
                &format!("m{index}"),
                "session-trim",
                &format!(
                    r#"[{{"data":{{"text":"{}"}},"type":"text"}}]"#,
                    "x".repeat(10)
                ),
            );
        }
        let (deleted, freed) = trim_session_to_size(&store, "session-trim", 100);
        assert!(deleted > 0, "nothing was deleted");
        assert!(freed > 0, "nothing was freed");
        assert!(
            session_total_bytes(&store, "session-trim") <= 100,
            "the session is still too large"
        );
        // A session already under the limit is left alone.
        assert_eq!(
            trim_session_to_size(&store, "session-trim", 1 << 20),
            (0, 0)
        );
    }

    // ---------------------------------------------------------------
    // Real-database sweep tests: the media fixer over an actual SQLite
    // `crush.db` built with `omega_database::store::Database` and swept
    // through `DatabaseStore` (the real `SessionStore`), matching Go's
    // discovery/skip/keep/CAS/sanitise behaviour end to end.
    // ---------------------------------------------------------------

    use crate::mediafix_store::DatabaseStore;
    use omega_database::format::Value;
    use omega_database::store::Database;
    use std::path::{Path, PathBuf};

    /// Builds a real `crush.db` in `dir` whose `messages` table holds
    /// `media_count` media messages (newest last, `created_at` rising with
    /// insertion order) followed by `clean_count` text messages, plus one
    /// `sessions` row. Returns the database path and the root pages allocated
    /// to `messages` and `sessions` (2 and 3 when `messages` is created
    /// first, matching `service.rs`'s hard-coded attach pages). The writes are
    /// synced to disk before returning so a second handle can reopen the file.
    fn build_real_crush_db(
        dir: &Path,
        session_id: &str,
        media_count: usize,
        clean_count: usize,
    ) -> std::io::Result<(PathBuf, u32, u32)> {
        let db_path = dir.join("crush.db");
        let mut db = Database::open_or_create(&db_path)?;
        let messages_root = db.create_table(
            "messages",
            vec![
                "id".to_string(),
                "session_id".to_string(),
                "parts".to_string(),
                "created_at".to_string(),
            ],
            "id",
        )?;
        let sessions_root = db.create_table(
            "sessions",
            vec![
                "id".to_string(),
                "title".to_string(),
                "message_count".to_string(),
                "created_at".to_string(),
            ],
            "id",
        )?;
        db.insert_row(
            "sessions",
            session_id,
            &[
                Value::Text(session_id.to_string()),
                Value::Text(session_id.to_string()),
                Value::Integer((media_count + clean_count) as i64),
                Value::Integer(1),
            ],
        )?;
        let mut created_at: i64 = 1;
        for i in 0..media_count {
            // Single-char seeds keep each payload under one 4095-byte leaf
            // page (the pager writes every row of a table to one page).
            let payload = media_payload(&format!("{i}"));
            let parts = binary_parts(&payload);
            db.insert_row(
                "messages",
                &format!("msg-media-{i}"),
                &[
                    Value::Text(session_id.to_string()),
                    Value::Text(parts),
                    Value::Integer(created_at),
                ],
            )?;
            created_at += 1;
        }
        for i in 0..clean_count {
            db.insert_row(
                "messages",
                &format!("msg-clean-{i}"),
                &[
                    Value::Text(session_id.to_string()),
                    Value::Text(r#"[{"data":{"text":"clean"},"type":"text"}]"#.to_string()),
                    Value::Integer(created_at),
                ],
            )?;
            created_at += 1;
        }
        db.sync()?;
        Ok((db_path, messages_root, sessions_root))
    }

    fn real_db_cfg() -> MediaFixConfig {
        MediaFixConfig {
            enabled: true,
            keep: 1,
            threshold: 2,
            ..MediaFixConfig::default()
        }
    }

    /// Go: `TestFixSessionKeepsMostRecentImage` over a real SQLite `crush.db`.
    /// The sweep strips all-but-recent-`keep` media via CAS and the post-write
    /// verification count passes.
    #[test]
    fn real_db_sweep_keeps_recent_media() {
        let dir = tempfile::tempdir().unwrap();
        let (db_path, messages_root, sessions_root) =
            build_real_crush_db(dir.path(), "session-real", 3, 1).unwrap();
        let db_path_str = db_path.to_string_lossy().into_owned();
        let store = DatabaseStore::open(&db_path, messages_root, sessions_root).unwrap();
        let cfg = real_db_cfg();
        let scans = SessionScanCache::new();
        let fixed =
            run_media_fix_on_db(&store, &db_path_str, &cfg, &quiet_logger(), &scans, None).unwrap();
        assert_eq!(fixed, 1, "one session was fixed");
        // The most recent media message keeps its payload.
        let newest = store.message_parts("msg-media-2").unwrap().unwrap();
        assert!(
            newest.contains(&media_payload("2")),
            "newest media was stripped: {newest}"
        );
        // Older media messages are blanked.
        let oldest = store.message_parts("msg-media-0").unwrap().unwrap();
        assert!(
            !oldest.contains(&media_payload("0")),
            "oldest media survived: {oldest}"
        );
        // The verification pass: exactly the kept blob remains.
        assert_eq!(
            count_media_blobs(&store, "session-real").unwrap(),
            1,
            "one blob should remain"
        );
    }

    /// `keep = 0` strips every media blob.
    #[test]
    fn real_db_sweep_keep_zero_strips_all_media() {
        let dir = tempfile::tempdir().unwrap();
        let (db_path, messages_root, sessions_root) =
            build_real_crush_db(dir.path(), "session-zero", 2, 0).unwrap();
        let db_path_str = db_path.to_string_lossy().into_owned();
        let store = DatabaseStore::open(&db_path, messages_root, sessions_root).unwrap();
        let mut cfg = real_db_cfg();
        cfg.keep = 0;
        let scans = SessionScanCache::new();
        let fixed =
            run_media_fix_on_db(&store, &db_path_str, &cfg, &quiet_logger(), &scans, None).unwrap();
        assert_eq!(fixed, 1, "one session was fixed");
        for id in ["msg-media-0", "msg-media-1"] {
            let parts = store.message_parts(id).unwrap().unwrap();
            assert!(
                !parts.contains(&media_payload("0")) && !parts.contains(&media_payload("1")),
                "{id} still carries media: {parts}"
            );
        }
        assert_eq!(
            count_media_blobs(&store, "session-zero").unwrap(),
            0,
            "no blobs should remain"
        );
    }

    /// Control bytes (`\u00`, `\u{7f}`, `\u{1b}` as Go's JSON escapes) are
    /// sanitised through the compare-and-swap UPDATE.
    #[test]
    fn real_db_sanitize_control_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let (db_path, messages_root, sessions_root) =
            build_real_crush_db(dir.path(), "session-ctrl", 0, 1).unwrap();
        let db_path_str = db_path.to_string_lossy().into_owned();
        let store = DatabaseStore::open(&db_path, messages_root, sessions_root).unwrap();
        let raw = store.message_parts("msg-clean-0").unwrap().unwrap();
        // Poison the clean message with every control escape Go's encoder
        // writes: NUL (\u0000), DEL (\u007f) and ESC (\u001b). A raw string
        // keeps the backslash sequences literal, exactly as JSON stores them.
        let poisoned = r#"[{"data":{"text":"a\u0000b\u007fc\u001bd"},"type":"text"}]"#;
        assert!(
            store.update_parts("msg-clean-0", poisoned, &raw).unwrap(),
            "the poisoned parts were written"
        );
        let updated = sanitize_session_controls(&store, 0, &quiet_logger(), &db_path_str);
        assert_eq!(updated, 1, "one message was sanitised");
        let got = store.message_parts("msg-clean-0").unwrap().unwrap();
        assert!(
            !got.contains("\\u00") && !got.contains('\u{7f}') && !got.contains('\u{1b}'),
            "control escapes survived: {got}"
        );
        assert!(got.contains("abcd"), "surrounding text was lost: {got}");
    }

    /// A database over `max_db_bytes` is skipped without being touched.
    #[test]
    fn real_db_skips_oversized() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("crush.db");
        std::fs::write(&db_path, vec![0u8; 1024]).unwrap();
        let db_path_str = db_path.to_string_lossy().into_owned();
        // `MemoryStore` is never consulted: the oversize check returns first.
        let store = MemoryStore::new();
        let mut cfg = real_db_cfg();
        cfg.max_db_bytes = 1;
        let scans = SessionScanCache::new();
        let fixed =
            run_media_fix_on_db(&store, &db_path_str, &cfg, &quiet_logger(), &scans, None).unwrap();
        assert_eq!(fixed, 0, "oversized database was skipped");
    }

    /// A second sweep over an unchanged database skips every session via the
    /// scan cache (keyed `db_path\0session_id`).
    #[test]
    fn real_db_second_sweep_skips_via_scan_cache() {
        let dir = tempfile::tempdir().unwrap();
        let (db_path, messages_root, sessions_root) =
            build_real_crush_db(dir.path(), "session-cache", 3, 0).unwrap();
        let db_path_str = db_path.to_string_lossy().into_owned();
        let store = DatabaseStore::open(&db_path, messages_root, sessions_root).unwrap();
        let cfg = real_db_cfg();
        let scans = SessionScanCache::new();
        let first =
            run_media_fix_on_db(&store, &db_path_str, &cfg, &quiet_logger(), &scans, None).unwrap();
        assert_eq!(first, 1, "the first sweep fixed a session");
        let second =
            run_media_fix_on_db(&store, &db_path_str, &cfg, &quiet_logger(), &scans, None).unwrap();
        assert_eq!(second, 0, "the unchanged session was skipped");
    }
}
/// One message as the fixer sees it.
///
/// Go: a row of `messages` (`id`, `session_id`, `parts`), kept in insertion
/// order so `ORDER BY created_at ASC, id ASC` is the natural order here.
#[derive(Clone, Debug)]
struct Message {
    id: String,
    session_id: String,
    parts: String,
}

/// One session as the fixer sees it.
///
/// Go: a row of `sessions`.
#[derive(Clone, Debug)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub message_count: i64,
}

/// The in-memory reference implementation of [`SessionStore`].
///
/// Go: `modernc.org/sqlite` through `database/sql`. The Rust port has no SQLite
/// driver this milestone (std only, no crates.io), so the store the sweep is
/// tested against carries the same rows, the same ordering and — crucially —
/// the same two pre-filter predicates the Go SQL uses. Every assertion the Go
/// tests make about the sweep's behaviour therefore holds here too.
#[derive(Default)]
pub struct MemoryStore {
    /// The guarded rows. `SessionStore::update_parts` takes `&self` (the SQL
    /// UPDATE works on a shared connection), so the reference store needs
    /// interior mutability rather than a cast from a shared reference.
    state: std::sync::Mutex<MemoryState>,
}

/// The rows of a [`MemoryStore`].
#[derive(Default)]
struct MemoryState {
    sessions: Vec<Session>,
    messages: Vec<Message>,
}

impl MemoryStore {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a session row.
    pub fn add_session(&mut self, id: &str, title: &str) {
        self.state.lock().unwrap().sessions.push(Session {
            id: id.to_string(),
            title: title.to_string(),
            message_count: 0,
        });
    }

    /// Adds a message row.
    pub fn add_message(&mut self, id: &str, session_id: &str, parts: &str) {
        let mut state = self.state.lock().unwrap();
        state.messages.push(Message {
            id: id.to_string(),
            session_id: session_id.to_string(),
            parts: parts.to_string(),
        });
        if let Some(session) = state.sessions.iter_mut().find(|s| s.id == session_id) {
            session.message_count += 1;
        }
    }

    /// Reads a message's parts, the way `messageParts` does.
    pub fn message_parts(&self, id: &str) -> Option<String> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .messages
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.parts.clone())
    }

    /// The number of messages in a session, like `sessionState`'s `COUNT(*)`.
    fn message_count(&self, session_id: &str) -> i64 {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .messages
            .iter()
            .filter(|m| m.session_id == session_id)
            .count() as i64
    }
}

/// What a store must provide for the sweep. The statements are Go's, verbatim
/// in the doc comments, so the port is unambiguous when a driver lands.
pub trait SessionStore {
    /// Go: `SELECT id, title, message_count FROM sessions ORDER BY created_at
    /// DESC`.
    fn sessions(&self) -> Result<Vec<Session>, String>;
    /// Go: `SELECT COUNT(*), COALESCE(MAX(rowid), 0) FROM messages WHERE
    /// session_id = ?`.
    fn session_state(&self, session_id: &str) -> Result<(i64, i64), String>;
    /// Go: `SELECT id, parts FROM messages WHERE session_id = ? AND
    /// <mediaCandidatePredicate> ORDER BY created_at ASC, id ASC`, streamed one
    /// row at a time.
    fn plan_rows(
        &self,
        session_id: &str,
        visit: &mut dyn FnMut(&str, &str) -> Result<(), String>,
    ) -> Result<(), String>;
    /// Go: `SELECT parts FROM messages WHERE id = ?`.
    fn message_parts(&self, id: &str) -> Result<Option<String>, String>;
    /// Go: `UPDATE messages SET parts = ? WHERE id = ? AND parts = ?`,
    /// reporting whether a row was affected.
    fn update_parts(&self, id: &str, parts: &str, expected: &str) -> Result<bool, String>;
    /// Go: `SELECT parts FROM messages WHERE session_id = ?` (the verification
    /// pass), streamed one row at a time.
    fn each_message_parts(
        &self,
        session_id: &str,
        visit: &mut dyn FnMut(&str) -> Result<(), String>,
    ) -> Result<(), String>;
    /// Go: `SELECT id FROM messages WHERE <controlEscapePredicate> LIMIT ?`.
    fn control_candidate_ids(&self, max_rows: i64) -> Result<Vec<String>, String>;
    /// Go: `SELECT id, LENGTH(parts) FROM messages WHERE session_id = ? ORDER
    /// BY created_at ASC`, the rows `trimSessionToSize` deletes from.
    fn message_sizes_oldest_first(&self, session_id: &str) -> Result<Vec<(String, i64)>, String>;
    /// Go: `DELETE FROM messages WHERE id = ?`, reporting whether a row went.
    fn delete_message(&self, id: &str) -> Result<bool, String>;
}

impl SessionStore for MemoryStore {
    fn sessions(&self) -> Result<Vec<Session>, String> {
        // Go orders by created_at DESC; the reference store appends newest
        // last, so it walks the list backwards.
        Ok(self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .sessions
            .iter()
            .rev()
            .cloned()
            .collect())
    }

    fn session_state(&self, session_id: &str) -> Result<(i64, i64), String> {
        Ok((
            self.message_count(session_id),
            self.state.lock().unwrap().messages.len() as i64,
        ))
    }

    fn plan_rows(
        &self,
        session_id: &str,
        visit: &mut dyn FnMut(&str, &str) -> Result<(), String>,
    ) -> Result<(), String> {
        for message in &self.state.lock().unwrap().messages {
            if message.session_id != session_id {
                continue;
            }
            if !matches_media_candidate_predicate(&message.parts) {
                continue;
            }
            visit(&message.id, &message.parts)?;
        }
        Ok(())
    }

    fn message_parts(&self, id: &str) -> Result<Option<String>, String> {
        Ok(self.message_parts(id))
    }

    fn update_parts(&self, id: &str, parts: &str, expected: &str) -> Result<bool, String> {
        let mut state = self.state.lock().unwrap();
        if let Some(message) = state.messages.iter_mut().find(|m| m.id == id) {
            if message.parts != expected {
                // The message changed underneath us; leave it to the next
                // sweep instead of losing the newer content.
                return Ok(false);
            }
            message.parts = parts.to_string();
            return Ok(true);
        }
        Ok(false)
    }

    fn each_message_parts(
        &self,
        session_id: &str,
        visit: &mut dyn FnMut(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        for message in &self.state.lock().unwrap().messages {
            if message.session_id == session_id {
                visit(&message.parts)?;
            }
        }
        Ok(())
    }

    fn control_candidate_ids(&self, max_rows: i64) -> Result<Vec<String>, String> {
        let mut ids = Vec::new();
        for message in &self.state.lock().unwrap().messages {
            if ids.len() as i64 >= max_rows {
                break;
            }
            if matches_control_escape_predicate(&message.parts) {
                ids.push(message.id.clone());
            }
        }
        Ok(ids)
    }

    fn message_sizes_oldest_first(&self, session_id: &str) -> Result<Vec<(String, i64)>, String> {
        Ok(self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .messages
            .iter()
            .filter(|m| m.session_id == session_id)
            .map(|m| (m.id.clone(), m.parts.len() as i64))
            .collect())
    }

    fn delete_message(&self, id: &str) -> Result<bool, String> {
        let mut state = self.state.lock().unwrap();
        let before = state.messages.len();
        state.messages.retain(|m| m.id != id);
        Ok(state.messages.len() != before)
    }
}

/// One base64 media blob inside a message parts array.
///
/// Go: `type imageRef struct` / `type mediaSlot struct` (the same shape
/// spelled twice in Go).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MediaSlot {
    pub part_index: usize,
    /// `"tool_result"` | `"tool_result_nested"` | `"binary"`.
    pub kind: &'static str,
    pub size: usize,
}

/// A media blob tied to the message that contains it.
///
/// Go: `type plannedImage struct`.
#[derive(Clone, Debug)]
pub struct PlannedImage {
    pub msg_id: String,
    pub slot: MediaSlot,
}

/// Every media blob of one session, in message order. It stores locations
/// only, never payloads, so its memory cost does not depend on the size of the
/// images.
///
/// Go: `type sessionPlan struct`.
#[derive(Clone, Debug, Default)]
pub struct SessionPlan {
    pub images: Vec<PlannedImage>,
    pub media_messages: i64,
    /// The session the plan covers, used by the post-write verification pass.
    pub session_id: String,
}

/// Reports whether a MIME type is a media type the fixer strips.
///
/// Go: `func mediaTypePrefix(mime string) bool`.
pub fn media_type_prefix(mime: &str) -> bool {
    mime.starts_with("image/") || mime.starts_with("audio/") || mime.starts_with("video/")
}

/// The minimum payload length before a blob is considered media. Go uses the
/// same `> 500` floor on all three detection shapes.
const MIN_MEDIA_LEN: usize = 500;

/// Reports whether a string is a base64-encoded image, audio or video payload.
/// The first bytes must decode to a known container signature, so a long
/// non-media blob (a text tool result, a generic "AAAA..." string, a log dump)
/// is never mistaken for media and blanked.
///
/// Go: `func isBase64Media(s string) bool`.
pub fn is_base64_media(value: &str) -> bool {
    // Only the head matters: the signature is at the front, and a payload can
    // be megabytes long.
    let head: String = value.chars().take(8192).collect();
    let mut compact = String::with_capacity(head.len());
    for ch in head.chars() {
        if ch == '\n' || ch == '\r' || ch == ' ' || ch == '\t' {
            continue;
        }
        compact.push(ch);
    }
    let trimmed = compact.trim_end_matches('=');
    let Ok(decoded) = decode_base64_raw(trimmed) else {
        return false;
    };
    if decoded.len() < 12 {
        return false;
    }
    let has_prefix = |prefix: &[u8]| decoded.starts_with(prefix);
    if has_prefix(&[0x89, b'P', b'N', b'G']) {
        return true; // PNG
    }
    if has_prefix(&[0xFF, 0xD8, 0xFF]) {
        return true; // JPEG
    }
    if has_prefix(b"GIF8") {
        return true; // GIF
    }
    if has_prefix(b"RIFF") && (decoded[8..12] == *b"WAVE" || decoded[8..12] == *b"WEBP") {
        return true; // WAV or WebP
    }
    if &decoded[4..8] == b"ftyp" {
        return true; // MP4/MOV
    }
    if has_prefix(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return true; // WebM
    }
    false
}

/// Decodes unpadded standard base64.
///
/// Go: `base64.RawStdEncoding.DecodeString`.
fn decode_base64_raw(text: &str) -> Result<Vec<u8>, ()> {
    if text.len() % 4 == 1 {
        return Err(());
    }
    fn value(ch: u8) -> Option<u8> {
        match ch {
            b'A'..=b'Z' => Some(ch - b'A'),
            b'a'..=b'z' => Some(ch - b'a' + 26),
            b'0'..=b'9' => Some(ch - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out: Vec<u8> = Vec::with_capacity(text.len() / 4 * 3 + 3);
    let mut accumulator: u32 = 0;
    let mut bits = 0u32;
    for ch in text.bytes() {
        let digit = value(ch).ok_or(())?;
        accumulator = (accumulator << 6) | digit as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((accumulator >> bits) as u8);
        }
    }
    // The leftover bits must be zero padding, not data.
    if bits > 0 && (accumulator & ((1 << bits) - 1)) != 0 {
        return Err(());
    }
    Ok(out)
}

/// The 12-clause SQL pre-filter for media candidates.
///
/// Go: `mediaCandidatePredicate`. It follows the same structure the detection
/// uses, so ordinary text that happens to mention a base64 prefix is not pulled
/// into the scan. MP4/MOV begin with a four-byte box size (0x00000018...), so
/// their base64 starts "AAAA"; WebM starts with the EBML magic (0x1A45DFA3 ->
/// "GkXf"). These prefixes are deliberately loose pre-filters: every row they
/// match is checked by [`is_base64_media`] before anything is blanked.
pub const MEDIA_CANDIDATE_PREDICATE: &str = r#"(parts LIKE '%"MIMEType":"image/%' OR parts LIKE '%"MIMEType":"audio/%' OR parts LIKE '%"MIMEType":"video/%' OR parts LIKE '%"data":"iVBOR%' OR parts LIKE '%"data":"/9j/%' OR parts LIKE '%"data":"R0lGOD%' OR parts LIKE '%"data":"UklGR%' OR parts LIKE '%"data":"AAAA%' OR parts LIKE '%"data":"GkXf%' OR parts LIKE '%"Data":"iVBOR%' OR parts LIKE '%"Data":"/9j/%' OR parts LIKE '%"Data":"R0lGOD%' OR parts LIKE '%"Data":"UklGR%' OR parts LIKE '%"Data":"AAAA%' OR parts LIKE '%"Data":"GkXf%')"#;

/// The SQL pre-filter for control-byte candidates.
///
/// Go: `controlEscapePredicate`, which matches the JSON escapes Go's encoder
/// writes for C0 control bytes. `\t` (09), `\n` (0a) and `\r` (0d) are legal
/// and never appear as `\u` escapes, so every escaped `\u00xx` in a parts blob
/// is a poisoned byte.
pub const CONTROL_ESCAPE_PREDICATE: &str = r"parts LIKE '%\u00%' OR parts LIKE '%' || char(127) || '%' OR parts LIKE '%' || char(27) || '%'";

/// Evaluates [`MEDIA_CANDIDATE_PREDICATE`] against a parts blob, the way SQLite
/// would evaluate the `LIKE` clauses (each is a substring test once the leading
/// and trailing `%` are stripped).
pub fn matches_media_candidate_predicate(parts: &str) -> bool {
    const CLAUSES: [&str; 15] = [
        r#""MIMEType":"image/"#,
        r#""MIMEType":"audio/"#,
        r#""MIMEType":"video/"#,
        r#""data":"iVBOR"#,
        r#""data":"/9j/"#,
        r#""data":"R0lGOD"#,
        r#""data":"UklGR"#,
        r#""data":"AAAA"#,
        r#""data":"GkXf"#,
        r#""Data":"iVBOR"#,
        r#""Data":"/9j/"#,
        r#""Data":"R0lGOD"#,
        r#""Data":"UklGR"#,
        r#""Data":"AAAA"#,
        r#""Data":"GkXf"#,
    ];
    CLAUSES.iter().any(|clause| parts.contains(clause))
}

/// Evaluates [`CONTROL_ESCAPE_PREDICATE`] against a parts blob.
pub fn matches_control_escape_predicate(parts: &str) -> bool {
    parts.contains("\\u00") || parts.contains('\u{7f}') || parts.contains('\u{1b}')
}

/// Parses a parts array the way Go's `json.Unmarshal` into
/// `[]map[string]any` does.
///
/// A document that is not an array of objects is an error, and so is a
/// duplicate key... no: Go's decoder keeps the last value for a repeated key,
/// which [`omega_settings::json::parse`] does too.
fn parse_parts(text: &str) -> Result<Vec<Vec<(String, JsonValue)>>, ()> {
    let document = omega_settings::json::parse(text.as_bytes()).map_err(|_| ())?;
    let items = match document {
        JsonValue::Array(items) => items,
        _ => return Err(()),
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        match item {
            JsonValue::Object(entries) => out.push(entries),
            _ => return Err(()),
        }
    }
    Ok(out)
}

/// A JSON value of a parts document.
///
/// The fixer only ever reads strings and nested objects, so the subset is what
/// [`parse_parts`] returns.
type JsonValue = omega_settings::json::Json;

/// Writes a parts array the way Go's `json.Marshal` does for
/// `[]map[string]any`: object keys sorted, HTML-safe escaping, compact.
pub fn marshal_parts(parts: &[Vec<(String, JsonValue)>]) -> String {
    let mut out = String::new();
    out.push('[');
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('{');
        let mut ordered: Vec<&(String, JsonValue)> = part.iter().collect();
        ordered.sort_by(|a, b| a.0.cmp(&b.0));
        for (position, (key, value)) in ordered.iter().enumerate() {
            if position > 0 {
                out.push(',');
            }
            omega_settings::json::write_string(key, &mut out);
            out.push(':');
            write_json_compact(value, &mut out);
        }
        out.push('}');
    }
    out.push(']');
    out
}

/// Writes one JSON value compactly.
fn write_json_compact(value: &JsonValue, out: &mut String) {
    match value {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(true) => out.push_str("true"),
        JsonValue::Bool(false) => out.push_str("false"),
        JsonValue::Number(number) => out.push_str(number),
        JsonValue::String(text) => omega_settings::json::write_string(text, out),
        JsonValue::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_json_compact(item, out);
            }
            out.push(']');
        }
        JsonValue::Object(entries) => {
            out.push('{');
            let mut ordered: Vec<&(String, JsonValue)> = entries.iter().collect();
            ordered.sort_by(|a, b| a.0.cmp(&b.0));
            for (position, (key, item)) in ordered.iter().enumerate() {
                if position > 0 {
                    out.push(',');
                }
                omega_settings::json::write_string(key, out);
                out.push(':');
                write_json_compact(item, out);
            }
            out.push('}');
        }
    }
}

/// Returns the media blobs inside one message parts array.
///
/// Go: `func findMediaSlots(partsJSON string) []mediaSlot`.
pub fn find_media_slots(parts_json: &str) -> Vec<MediaSlot> {
    let Ok(parts) = parse_parts(parts_json) else {
        return Vec::new();
    };
    let mut slots = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let part_type = string_field(part, "type").unwrap_or_default();
        let Some(data) = object_field(part, "data") else {
            continue;
        };
        match part_type.as_str() {
            "tool_result" => {
                if let Some(inner) = string_field(data, "data")
                    && inner.len() > MIN_MEDIA_LEN
                    && is_base64_media(&inner)
                {
                    slots.push(MediaSlot {
                        part_index: index,
                        kind: "tool_result",
                        size: inner.len(),
                    });
                    continue;
                }
                // The nested payload must prove it is media before it is
                // blanked: a long text tool result (a log dump, a stack trace)
                // is payload the operator wants kept, and a size check alone
                // would destroy it.
                if let Some(inner_map) = object_field(data, "data")
                    && let Some(payload) = string_field(inner_map, "Data")
                    && payload.len() > MIN_MEDIA_LEN
                    && is_base64_media(&payload)
                {
                    slots.push(MediaSlot {
                        part_index: index,
                        kind: "tool_result_nested",
                        size: payload.len(),
                    });
                    continue;
                }
            }
            "binary" => {
                let mime = string_field(data, "MIMEType").unwrap_or_default();
                let payload = string_field(data, "Data").unwrap_or_default();
                if media_type_prefix(&mime) && payload.len() > MIN_MEDIA_LEN {
                    slots.push(MediaSlot {
                        part_index: index,
                        kind: "binary",
                        size: payload.len(),
                    });
                }
            }
            _ => {}
        }
    }
    slots
}

/// Reads a string field of a part.
fn string_field(part: &[(String, JsonValue)], key: &str) -> Option<String> {
    part.iter()
        .find(|(name, _)| name == key)
        .and_then(|(_, value)| value.as_str().map(|text| text.to_string()))
}

/// Reads an object field of a part.
fn object_field<'a>(
    part: &'a [(String, JsonValue)],
    key: &str,
) -> Option<&'a [(String, JsonValue)]> {
    part.iter()
        .find(|(name, _)| name == key)
        .and_then(|(_, value)| value.as_object())
}

/// Streams the messages of one session and records where the media blobs live.
/// Only one message is held in memory at a time, so the peak memory is bound by
/// the largest single message, not by the session size.
///
/// Go: `func planSessionImages(ctx context.Context, db *sql.DB, sessionID
/// string) (sessionPlan, error)`.
///
/// # Errors
///
/// The store's read error.
pub fn plan_session_images(
    store: &dyn SessionStore,
    session_id: &str,
) -> Result<SessionPlan, String> {
    let mut plan = SessionPlan {
        session_id: session_id.to_string(),
        ..SessionPlan::default()
    };
    let mut error = None;
    store.plan_rows(session_id, &mut |id, parts| {
        let slots = find_media_slots(parts);
        if slots.is_empty() {
            return Ok(());
        }
        plan.media_messages += 1;
        for slot in slots {
            plan.images.push(PlannedImage {
                msg_id: id.to_string(),
                slot,
            });
        }
        Ok(())
    })?;
    if let Some(error) = error.take() {
        return Err(error);
    }
    Ok(plan)
}

/// How many blobs a swept session may still keep (the most recent ones),
/// matching the fixer's keep policy.
///
/// Go: `thresholdKept = 1`.
const THRESHOLD_KEPT: i64 = 1;

/// Blanks every media blob except the most recent `keep` ones. Messages are
/// read and rewritten one at a time.
///
/// Go: `func applySessionPlan(ctx context.Context, db *sql.DB, plan
/// sessionPlan, keep int) (int, int, error)`.
///
/// # Errors
///
/// The store's read error, or the verification error
/// `"session <id> still carries <n> media blobs after the fix"` when the strip
/// did not land — a sweep that claims success while the blobs are still on disk
/// is the failure mode that made the earlier tool look healthy.
pub fn apply_session_plan(
    store: &dyn SessionStore,
    plan: &SessionPlan,
    keep: i64,
) -> Result<(i64, i64), String> {
    if plan.images.is_empty() {
        return Ok((0, 0));
    }
    let to_strip: &[PlannedImage] = if keep == 0 {
        &plan.images
    } else if plan.images.len() as i64 > keep {
        &plan.images[..plan.images.len() - keep as usize]
    } else {
        return Ok((0, 0)); // keep >= len(plan.images): nothing to strip
    };

    // Group the blobs by message, keeping the first-seen order.
    let mut work: Vec<(String, Vec<MediaSlot>)> = Vec::new();
    for image in to_strip {
        if let Some(entry) = work.iter_mut().find(|(id, _)| *id == image.msg_id) {
            entry.1.push(image.slot);
            continue;
        }
        work.push((image.msg_id.clone(), vec![image.slot]));
    }

    let mut updated: i64 = 0;
    let mut removed: i64 = 0;
    let mut skipped: i64 = 0;
    for (msg_id, slots) in work {
        let Some(raw_parts) = store.message_parts(&msg_id)? else {
            continue;
        };
        let Ok(mut parts) = parse_parts(&raw_parts) else {
            continue;
        };
        let mut changed = false;
        for slot in &slots {
            if slot.part_index >= parts.len() {
                continue;
            }
            let Some(data) = object_field(&parts[slot.part_index], "data") else {
                continue;
            };
            let data = data.to_vec();
            let mut blanked = 0;
            match slot.kind {
                "tool_result" => {
                    if let Some(value) = string_field(&data, "data")
                        && !value.is_empty()
                    {
                        set_field(&mut parts[slot.part_index], "data", |inner| {
                            set_string(inner, "data", "")
                        });
                        blanked = value.len();
                    }
                }
                "tool_result_nested" => {
                    if let Some(inner) = object_field(&data, "data")
                        && let Some(value) = string_field(inner, "Data")
                        && !value.is_empty()
                    {
                        set_field(&mut parts[slot.part_index], "data", |outer| {
                            set_string(outer, "Data", "")
                        });
                        blanked = value.len();
                    }
                }
                "binary" => {
                    if let Some(value) = string_field(&data, "Data")
                        && !value.is_empty()
                    {
                        set_field(&mut parts[slot.part_index], "data", |inner| {
                            set_string(inner, "Data", "")
                        });
                        blanked = value.len();
                    }
                }
                _ => {}
            }
            if blanked > 0 {
                changed = true;
                removed += blanked as i64;
            }
        }
        if !changed {
            continue;
        }
        let out = marshal_parts(&parts);
        // Compare-and-swap: only the process that last wrote the message may
        // rewrite it. A session streaming an assistant message between the
        // read above and this write keeps its content instead of being
        // silently reverted.
        if !store.update_parts(&msg_id, &out, &raw_parts)? {
            skipped += 1;
            continue;
        }
        updated += 1;
    }

    if updated > 0 || skipped > 0 {
        let left = count_media_blobs(store, &plan.session_id)?;
        if left > THRESHOLD_KEPT {
            return Err(format!(
                "session {} still carries {} media blobs after the fix",
                plan.session_id, left
            ));
        }
    }
    Ok((updated, removed))
}

/// Replaces the object held by one key of a part.
fn set_field(part: &mut [(String, JsonValue)], key: &str, edit: impl FnOnce(&mut JsonValue)) {
    if let Some((_, value)) = part.iter_mut().find(|(name, _)| name == key) {
        edit(value);
    }
}

/// Sets one string key inside an object value.
fn set_string(object: &mut JsonValue, key: &str, value: &str) {
    if let JsonValue::Object(entries) = object {
        if let Some((_, existing)) = entries.iter_mut().find(|(name, _)| name == key) {
            *existing = JsonValue::String(value.to_string());
        } else {
            entries.push((key.to_string(), JsonValue::String(value.to_string())));
        }
    }
}

/// Counts the base64 media blobs still present in a session, so a sweep can
/// prove it worked. It mirrors the planner's signature check instead of a
/// substring count.
///
/// Go: `func countMediaBlobs(ctx context.Context, db *sql.DB, sessionID string)
/// (int, error)`.
///
/// # Errors
///
/// The store's read error.
pub fn count_media_blobs(store: &dyn SessionStore, session_id: &str) -> Result<i64, String> {
    let mut count: i64 = 0;
    store.each_message_parts(session_id, &mut |parts_json| {
        let Ok(parts) = parse_parts(parts_json) else {
            return Ok(());
        };
        for part in &parts {
            let kind = string_field(part, "type").unwrap_or_default();
            let Some(data) = object_field(part, "data") else {
                continue;
            };
            let counts = |payload: Option<String>| -> i64 {
                match payload {
                    Some(payload) if payload.len() > MIN_MEDIA_LEN && is_base64_media(&payload) => {
                        1
                    }
                    _ => 0,
                }
            };
            match kind.as_str() {
                "binary" => count += counts(string_field(data, "Data")),
                "tool_result" => {
                    // The detector reads the lowercase "data" key for a tool
                    // result (a string) and the nested map's "Data" for the
                    // nested form; the verification must look at exactly the
                    // same places or it counts zero and reports success
                    // blindly.
                    if let Some(payload) = string_field(data, "data") {
                        count += counts(Some(payload));
                        continue;
                    }
                    if let Some(inner) = object_field(data, "data") {
                        count += counts(string_field(inner, "Data"));
                    }
                }
                "tool_result_nested" => {
                    if let Some(inner) = object_field(data, "data") {
                        count += counts(string_field(inner, "Data"));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    })?;
    Ok(count)
}

/// Returns the message parts with every C0 control byte removed, and whether
/// that changed anything. A blob that cannot be parsed is left untouched, and
/// so is one whose cleaned form is byte-identical: rewriting it would only
/// leave the message matching the scan predicate forever.
///
/// Go: `func stripControlEscapes(raw string) (string, bool)`.
pub fn strip_control_escapes(raw: &str) -> Option<String> {
    let mut parts = parse_parts(raw).ok()?;
    let mut changed = false;
    // Every string of the message is cleaned, not a known key list: an
    // allowlist missed metadata/input payloads, which is exactly where a 0x7f
    // or NUL survives.
    for part in &mut parts {
        if strip_controls_deep(part) {
            deep_clean(part);
            changed = true;
        }
    }
    if !changed {
        return None;
    }
    let cleaned = marshal_parts(&parts);
    if cleaned == raw {
        return None;
    }
    Some(cleaned)
}

/// Removes every C0 control byte except tab, newline and carriage return; a
/// NUL hole becomes nothing, so the surrounding text survives.
///
/// Go: `func stripControlCharacters(text string) string`.
pub fn strip_control_characters(text: &str) -> String {
    if !text.chars().any(is_control_byte) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if is_control_byte(ch) {
            continue;
        }
        out.push(ch);
    }
    out
}

/// Reports whether a rune is a control byte the sweep removes.
///
/// Go: `func isControlByte(r rune) bool`.
fn is_control_byte(ch: char) -> bool {
    match ch {
        '\t' | '\n' | '\r' => false,
        _ => ch < '\u{20}' || ch == '\u{7f}',
    }
}

/// Removes control bytes from every string inside `value` and reports whether
/// anything changed.
///
/// Go: `func stripControlsDeep(value any) bool`.
fn strip_controls_deep(value: &mut [(String, JsonValue)]) -> bool {
    let mut changed = false;
    for (_, inner) in value.iter_mut() {
        if controls_deep_value(inner) {
            deep_clean_value(inner);
            changed = true;
        }
    }
    changed
}

/// The value form of [`strip_controls_deep`].
fn controls_deep_value(value: &mut JsonValue) -> bool {
    match value {
        JsonValue::String(text) => strip_control_characters(text) != *text,
        JsonValue::Object(entries) => strip_controls_deep(entries),
        JsonValue::Array(items) => {
            let mut changed = false;
            for item in items.iter_mut() {
                if controls_deep_value(item) {
                    deep_clean_value(item);
                    changed = true;
                }
            }
            changed
        }
        _ => false,
    }
}

/// Returns `value` with control bytes stripped at every depth.
///
/// Go: `func deepClean(value any) any`.
fn deep_clean(value: &mut [(String, JsonValue)]) {
    for (_, inner) in value.iter_mut() {
        deep_clean_value(inner);
    }
}

/// The value form of [`deep_clean`].
fn deep_clean_value(value: &mut JsonValue) {
    match value {
        JsonValue::String(text) => *text = strip_control_characters(text),
        JsonValue::Object(entries) => deep_clean(entries),
        JsonValue::Array(items) => {
            for item in items.iter_mut() {
                deep_clean_value(item);
            }
        }
        _ => {}
    }
}

/// Bounds one discovery walk. A walk that runs out of budget returns what it
/// has found; the rotation advances the starting point so the unvisited part is
/// covered by a later sweep.
///
/// Go: `crushDBWalkBudget = 10 * time.Second`.
pub const CRUSH_DB_WALK_BUDGET: Duration = Duration::from_secs(10);

/// Caps how deep below home the discovery walk descends.
///
/// Go: `crushDBWalkDepth = 6`.
pub const CRUSH_DB_WALK_DEPTH: usize = 6;

/// Directories the discovery walk never enters: version control, dependency,
/// build and cache trees hold no session databases.
///
/// Go: `var skipDirs = map[string]bool`.
pub const SKIP_DIRS: [&str; 12] = [
    ".git",
    "node_modules",
    ".cache",
    "__pycache__",
    ".npm",
    ".cargo",
    ".rustup",
    ".volta",
    "target",
    "build",
    "dist",
    ".next",
];

/// Advances the home walk's starting entry by one per call.
///
/// Go: `var crushDBWalkRotation atomic.Int64`.
static WALK_ROTATION: AtomicI64 = AtomicI64::new(0);

/// Returns all `crush.db` files: the well-known locations (the daemon's own
/// data directory and every client's project tree), any explicitly configured
/// roots, and — under a hard time budget — the home directory itself.
///
/// The home walk rotates one top-level entry per call instead of always
/// starting at the same place: a full home directory is far too many stat calls
/// for a 60-second ticker, and always starting at the same entry would leave
/// the tail of the tree permanently unvisited. Rotating covers everything over
/// a few sweeps while any single sweep stays bounded.
///
/// Go: `func findCrushDBs(extraRoots []string) ([]string, error)`.
///
/// # Errors
///
/// The first stat error the walk met, which Go returns alongside the paths it
/// did find.
pub fn find_crush_dbs(
    extra_roots: &[String],
    lookup: &dyn Fn(&str) -> String,
) -> (Vec<String>, Option<String>) {
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut dbs: Vec<String> = Vec::new();
    let mut first_err: Option<String> = None;
    let mut add = |path: &str, first_err: &mut Option<String>| {
        if seen.contains(path) {
            return;
        }
        match std::fs::metadata(path) {
            Ok(info) => {
                if info.is_dir() || !path.ends_with("crush.db") {
                    return;
                }
                seen.insert(path.to_string());
                dbs.push(path.to_string());
            }
            Err(error) => {
                if first_err.is_none() {
                    *first_err = Some(error.to_string());
                }
            }
        }
    };

    // The injected lookup wins. Reading the process environment first made the
    // lookup dead in every real run and, in the test, walked the operator's
    // own $HOME up to a ten-second budget (AGENTS.md rule 26: no absolute
    // paths from a developer machine, no shared state). The environment is the
    // fallback for the production path, whose lookup is itself the
    // environment.
    let mut home = lookup("HOME").trim().to_string();
    if home.is_empty() {
        home = std::env::var("HOME").unwrap_or_default();
    }

    // Well-known locations cost a handful of stats, so they are always checked.
    add_well_known_dbs(&mut add, &mut first_err, &home, extra_roots, lookup);

    let budget = Instant::now() + CRUSH_DB_WALK_BUDGET;
    for root in extra_roots {
        if root.is_empty() || *root == home {
            continue;
        }
        walk_for_dbs(root, &home, budget, &mut add, &mut first_err);
    }
    if !home.is_empty() {
        walk_home_rotating(&home, budget, &mut add, &mut first_err);
    }

    dbs.sort();
    (dbs, first_err)
}

/// Checks the crush database locations that need no walk: the daemon's own
/// data directory, the XDG data and state directories, and the `.crush`
/// directory directly under each configured root.
///
/// Go: `func addWellKnownDBs(add func(string), home string, extraRoots
/// []string)`.
fn add_well_known_dbs(
    add: &mut dyn FnMut(&str, &mut Option<String>),
    first_err: &mut Option<String>,
    home: &str,
    extra_roots: &[String],
    lookup: &dyn Fn(&str) -> String,
) {
    if !home.is_empty() {
        let path = crate::paths::join(&[home, ".crush", "crush.db"]);
        add(&path, first_err);
    }
    for base in [lookup("XDG_DATA_HOME"), lookup("XDG_STATE_HOME")] {
        if !base.is_empty() {
            let path = crate::paths::join(&[&base, "crush", "crush.db"]);
            add(&path, first_err);
        }
    }
    for root in extra_roots {
        if root.is_empty() {
            continue;
        }
        let direct = crate::paths::join(&[root, "crush.db"]);
        add(&direct, first_err);
        let nested = crate::paths::join(&[root, ".crush", "crush.db"]);
        add(&nested, first_err);
    }
}

/// Walks the home directory starting from a rotating top-level entry, so
/// consecutive sweeps together cover the whole tree.
///
/// Go: `func walkHomeRotating(home string, deadline time.Time, add
/// func(string))`.
fn walk_home_rotating(
    home: &str,
    deadline: Instant,
    add: &mut dyn FnMut(&str, &mut Option<String>),
    first_err: &mut Option<String>,
) {
    let Ok(entries) = std::fs::read_dir(home) else {
        return;
    };
    let names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    if names.is_empty() {
        return;
    }
    let start =
        (WALK_ROTATION.fetch_add(1, Ordering::SeqCst) - 1).rem_euclid(names.len() as i64) as usize;
    for index in 0..names.len() {
        if Instant::now() > deadline {
            return;
        }
        let name = &names[(start + index) % names.len()];
        if SKIP_DIRS.contains(&name.as_str()) {
            continue;
        }
        let root = crate::paths::join(&[home, name]);
        walk_for_dbs(&root, home, deadline, add, first_err);
    }
}

/// Descends one directory tree collecting `crush.db` files. The depth limit is
/// counted relative to home (an extra root is walked in full, so a configured
/// root is trusted the way the operator wrote it).
///
/// Go: `func walkForDBs(root, home string, deadline time.Time, add
/// func(string))`.
fn walk_for_dbs(
    root: &str,
    home: &str,
    deadline: Instant,
    add: &mut dyn FnMut(&str, &mut Option<String>),
    first_err: &mut Option<String>,
) {
    // Go: `base := root; if strings.HasPrefix(root, home) { base = home }` —
    // the depth is measured from home for anything under it.
    let base = if !home.is_empty() && root.starts_with(home) {
        home
    } else {
        root
    };
    let mut stack: Vec<String> = vec![root.to_string()];
    while let Some(dir) = stack.pop() {
        if Instant::now() > deadline {
            return;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = crate::paths::join(&[&dir, &name]);
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                if SKIP_DIRS.contains(&name.as_str()) {
                    continue;
                }
                let relative = path.strip_prefix(base).unwrap_or(&path);
                let depth = relative
                    .trim_start_matches(crate::paths::SEPARATOR)
                    .split(crate::paths::SEPARATOR)
                    .filter(|part| !part.is_empty())
                    .count();
                if depth > CRUSH_DB_WALK_DEPTH {
                    continue;
                }
                stack.push(path);
                continue;
            }
            if Instant::now() > deadline {
                return;
            }
            if name == "crush.db" {
                add(&path, first_err);
            }
        }
    }
}

/// The size of a session the last time it was scanned, so sessions without new
/// messages are skipped on later cycles.
///
/// Go: `type sessionScanState struct`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionScanState {
    pub messages: i64,
    pub max_row_id: i64,
}

/// Remembers the last scan state of every session. The insertion order of the
/// keys lets the oldest entry be evicted on its own; dropping the whole map
/// instead forced every session of every database to be re-planned in one
/// sweep.
///
/// Go: `type sessionScanCache struct`, and `var sessionScans = &sessionScanCache{...}`.
#[derive(Default)]
pub struct SessionScanCache {
    entries: std::sync::Mutex<SessionScanCacheInner>,
}

/// The guarded state of a [`SessionScanCache`].
#[derive(Default)]
struct SessionScanCacheInner {
    entries: std::collections::HashMap<String, SessionScanState>,
    order: Vec<String>,
}

/// How many sessions the cache remembers.
///
/// Go: `maxSessionScanEntries = 20000`.
pub const MAX_SESSION_SCAN_ENTRIES: usize = 20_000;

/// How many of the oldest entries leave the cache when it is full, so the
/// eviction cost stays proportional to the eviction need.
///
/// Go: `sessionScanEvictBatch = maxSessionScanEntries / 8`.
pub const SESSION_SCAN_EVICT_BATCH: usize = MAX_SESSION_SCAN_ENTRIES / 8;

impl SessionScanCache {
    /// An empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the remembered state of a session.
    pub fn get(&self, key: &str) -> Option<SessionScanState> {
        self.entries.lock().unwrap().entries.get(key).copied()
    }

    /// Remembers the state of a session, evicting a batch of the oldest
    /// entries when the cache is full.
    pub fn set(&self, key: &str, state: SessionScanState) {
        let mut inner = self.entries.lock().unwrap();
        if inner.entries.contains_key(key) {
            inner.entries.insert(key.to_string(), state);
            return;
        }
        if inner.entries.len() >= MAX_SESSION_SCAN_ENTRIES {
            // Evict a small batch of the oldest entries instead of clearing
            // the cache: a full reset re-plans every session in the same sweep.
            for _ in 0..SESSION_SCAN_EVICT_BATCH {
                if inner.order.is_empty() {
                    break;
                }
                let oldest = inner.order.remove(0);
                inner.entries.remove(&oldest);
            }
        }
        inner.entries.insert(key.to_string(), state);
        inner.order.push(key.to_string());
    }
}

/// Caches the list of `crush.db` files so the fixer does not walk the entire
/// home directory on every cycle. Results merge across refreshes: the home walk
/// is budgeted and rotating, so one sweep may not reach every directory, and a
/// database that was found once stays found until it disappears from disk.
///
/// Go: `type discoveryCache struct` and `var crushDBCache = &discoveryCache{}`.
#[derive(Default)]
pub struct DiscoveryCache {
    state: std::sync::Mutex<DiscoveryCacheInner>,
}

/// The guarded state of a [`DiscoveryCache`].
#[derive(Default)]
struct DiscoveryCacheInner {
    dbs: Vec<String>,
    roots: String,
    expires: Option<Instant>,
}

/// How long a discovered database list is remembered.
///
/// Go: `time.Now().Add(60 * time.Second)`.
pub const DISCOVERY_CACHE_TTL: Duration = Duration::from_secs(60);

impl DiscoveryCache {
    /// An empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the known databases, refreshing the list when the cache is
    /// cold.
    pub fn get(
        &self,
        extra_roots: &[String],
        lookup: &dyn Fn(&str) -> String,
    ) -> Result<Vec<String>, String> {
        let roots_key = extra_roots.join("\u{0}");
        {
            let inner = self.state.lock().unwrap();
            if inner
                .expires
                .is_some_and(|expires| Instant::now() < expires)
                && !inner.dbs.is_empty()
                && inner.roots == roots_key
            {
                return Ok(inner.dbs.clone());
            }
        }
        let mut inner = self.state.lock().unwrap();
        // Double-check after acquiring the write lock.
        if inner
            .expires
            .is_some_and(|expires| Instant::now() < expires)
            && !inner.dbs.is_empty()
            && inner.roots == roots_key
        {
            return Ok(inner.dbs.clone());
        }
        let (found, first_err) = find_crush_dbs(extra_roots, lookup);
        if let Some(error) = first_err {
            // Go returns the discovery error, which the sweep turns into
            // "discover crush DBs: <err>".
            return Err(error);
        }
        inner.dbs = merge_known_dbs(&inner.dbs, &found);
        inner.roots = roots_key;
        inner.expires = Some(Instant::now() + DISCOVERY_CACHE_TTL);
        Ok(inner.dbs.clone())
    }
}

/// Unions the previous list with the freshly found one, dropping entries that
/// no longer exist on disk. The stat is one call per known path, far cheaper
/// than re-walking the home directory every cycle.
///
/// Go: `func mergeKnownDBs(previous, found []string) []string`.
pub fn merge_known_dbs(previous: &[String], found: &[String]) -> Vec<String> {
    let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut merged: Vec<String> = Vec::with_capacity(previous.len() + found.len());
    for list in [previous, found] {
        for path in list {
            if !seen.insert(path.clone()) {
                continue;
            }
            if std::fs::metadata(path).is_err() {
                continue; // deleted since the last sweep
            }
            merged.push(path.clone());
        }
    }
    merged.sort();
    merged
}

/// Returns the total size of all message parts in a session.
///
/// Go: `func sessionTotalBytes(dbPath, sessionID string) int64`, kept for
/// potential future use.
pub fn session_total_bytes(store: &dyn SessionStore, session_id: &str) -> i64 {
    let mut total: i64 = 0;
    let _ = store.each_message_parts(session_id, &mut |parts| {
        total += parts.len() as i64;
        Ok(())
    });
    total
}

/// Shortens a session id for log output.
///
/// Go: `func sessionLabel(id string) string`.
pub fn session_label(id: &str) -> String {
    if id.chars().count() <= 8 {
        return id.to_string();
    }
    id.chars().take(8).collect()
}

/// A numeric attribute.
///
/// Go: `slog.Int(key, value)`.
fn num(key: &str, value: i64) -> Attr {
    Attr {
        key: key.to_string(),
        value: value.to_string(),
    }
}

/// Claims the single-sweep slot and reports whether the caller now owns it.
/// The owner releases it with [`MediaFixSlot::release`] when its sweep ends. A
/// caller that did not get the slot must leave both the slot and any lock it
/// never released alone: unlocking a lock another holder took, or unlocking it
/// twice, is how a daemon ends up running without its lock.
///
/// Go: `func (s *Service) AcquireMediaFix() bool { return s.mediaFixMu.TryLock() }`
/// and `ReleaseMediaFix`.
#[derive(Default)]
pub struct MediaFixSlot {
    held: std::sync::Mutex<bool>,
}

impl MediaFixSlot {
    /// An unclaimed slot.
    pub fn new() -> Self {
        Self::default()
    }

    /// Claims the slot, returning false when another sweep holds it.
    pub fn acquire(&self) -> bool {
        let mut held = self.held.lock().unwrap();
        if *held {
            return false;
        }
        *held = true;
        true
    }

    /// Frees the slot.
    pub fn release(&self) {
        *self.held.lock().unwrap() = false;
    }
}

/// One sweep of every known database.
///
/// Go: `func (s *Service) runMediaFix(ctx context.Context, cfg MediaFixConfig)
/// (int, error)` — the caller owns the sweep slot for the whole call. A sweep
/// that finds another one already running returns immediately: one sweep at a
/// time is all a session database can take.
///
/// # Errors
///
/// The discovery error, prefixed with `"discover crush DBs: "`.
/// One sweep of one database.
///
/// Go: the database loop of `func (s *Service) runMediaFix` for one `dbPath`.
/// The caller owns the sweep slot for the whole call.
///
/// # Errors
///
/// A read error on `session_state` or `plan_session_images` aborts this
/// database and the sweep reports it; the remaining databases are still
/// swept by [`run_media_fix`].
pub fn run_media_fix_on_db(
    store: &dyn SessionStore,
    db_path: &str,
    cfg: &MediaFixConfig,
    logger: &omega_logging::Logger,
    session_scans: &SessionScanCache,
    deadline: Option<Instant>,
) -> Result<i64, String> {
    use omega_logging::Attr;
    if cfg.max_db_bytes > 0
        && let Ok(info) = std::fs::metadata(db_path)
        && info.len() > cfg.max_db_bytes as u64
    {
        logger.warn(
            "media-fix skipped oversized database",
            &[
                Attr::string("db", db_path.to_string()),
                num("size_bytes", info.len() as i64),
                num("max_bytes", cfg.max_db_bytes),
            ],
        );
        return Ok(0);
    }
    let db_name = crate::paths::base(&crate::paths::dir(db_path));

    let sessions = match store.sessions() {
        Ok(sessions) => sessions,
        Err(error) => {
            // Go: `listSessions` failure skips the database, not the sweep.
            logger.warn(
                "media-fix could not list sessions",
                &[
                    Attr::string("db", db_name.clone()),
                    Attr::string("error", error),
                ],
            );
            return Ok(0);
        }
    };
    let mut fixed: i64 = 0;
    for session in sessions {
        if deadline.is_some_and(|deadline| Instant::now() > deadline) {
            return Ok(fixed);
        }
        let state = store.session_state(&session.id)?;
        let state = SessionScanState {
            messages: state.0,
            max_row_id: state.1,
        };
        let key = format!("{db_path}\u{0}{}", session.id);
        if session_scans.get(&key) == Some(state) {
            continue;
        }
        let plan = plan_session_images(store, &session.id)?;
        if (plan.images.len() as i64) < cfg.threshold {
            session_scans.set(&key, state);
            continue;
        }
        match apply_session_plan(store, &plan, cfg.keep) {
            Ok((updated, removed)) => {
                session_scans.set(&key, state);
                if updated > 0 {
                    logger.info(
                        "media-fix stripped images",
                        &[
                            Attr::string("db", db_name.clone()),
                            Attr::string("session", session_label(&session.id)),
                            num("images_before", plan.media_messages),
                            num("messages_updated", updated),
                            num("bytes_removed", removed),
                            num("kept", cfg.keep),
                        ],
                    );
                    fixed += 1;
                }
            }
            Err(error) => {
                logger.warn(
                    "media-fix update failed",
                    &[
                        Attr::string("db", db_name.clone()),
                        Attr::string("session", session_label(&session.id)),
                        Attr::string("error", error),
                    ],
                );
                continue;
            }
        }
    }
    if cfg.sanitize_controls {
        // The control-byte sweep shares the sweep's deadline; an abort that
        // fired during the media pass must not start a second long pass.
        if deadline.is_some_and(|deadline| Instant::now() > deadline) {
            return Ok(fixed);
        }
        fixed += sanitize_session_controls(store, cfg.control_rows_per_sweep(), logger, db_path);
    }
    Ok(fixed)
}

/// One sweep of every known database.
///
/// Go: `func (s *Service) runMediaFix(ctx context.Context, cfg MediaFixConfig)
/// (int, error)` — the caller owns the sweep slot for the whole call. A sweep
/// that finds another one already running returns immediately: one sweep at a
/// time is all a session database can take.
///
/// # Errors
///
/// The discovery error, prefixed with `"discover crush DBs: "`.
pub fn run_media_fix(
    store: &dyn SessionStore,
    cfg: &MediaFixConfig,
    logger: &omega_logging::Logger,
    session_scans: &SessionScanCache,
    discovery: &DiscoveryCache,
    deadline: Option<Instant>,
    lookup: &dyn Fn(&str) -> String,
) -> Result<i64, String> {
    if !cfg.enabled {
        return Ok(0);
    }
    let dbs = discovery
        .get(&cfg.db_roots, lookup)
        .map_err(|error| format!("discover crush DBs: {}", error))?;

    let mut fixed: i64 = 0;
    for db_path in dbs {
        if deadline.is_some_and(|deadline| Instant::now() > deadline) {
            return Ok(fixed);
        }
        fixed += run_media_fix_on_db(store, &db_path, cfg, logger, session_scans, deadline)?;
    }
    Ok(fixed)
}

/// Lists the message ids worth inspecting, bounded by one sweep's cap. Only the
/// ids are held, so the memory cost does not grow with the size of the
/// messages.
///
/// Go: `func controlCandidateIDs(ctx context.Context, db *sql.DB, maxRows int)
/// ([]string, error)`.
pub fn control_candidate_ids(
    store: &dyn SessionStore,
    max_rows: i64,
) -> Result<Vec<String>, String> {
    store.control_candidate_ids(max_rows)
}

/// Strips NUL and other C0 control bytes from message parts. A provider screens
/// the request body and answers 422 "input rejected by content safety screening"
/// for the WHOLE payload when one message carries a control byte (a sparse NUL
/// hole in a log file dumped into the session is enough), so this sweep keeps
/// the session usable. It runs per database, not per session: control bytes are
/// rare and tiny, and the SQL predicate only matches messages that actually
/// contain an escape.
///
/// The scan streams: one message is held at a time, at most `max_rows` per
/// sweep, and the updates of a sweep share one transaction. A cleaned message
/// no longer matches the predicate, so successive sweeps walk forward through
/// the backlog. Reading the whole backlog into a slice first is what used to
/// blow the daemon past its memory cap on a large database.
///
/// Go: `func (s *Service) sanitizeSessionControls(ctx context.Context, db
/// *sql.DB, dbPath string, maxRows int) int`. The candidate ids are read first
/// and the cursor closed, then the writes happen: a live read cursor held open
/// across the write transaction on the same pool is what turns a checkpoint or
/// a second writer into "database is locked" mid-sweep.
pub fn sanitize_session_controls(
    store: &dyn SessionStore,
    max_rows: i64,
    logger: &omega_logging::Logger,
    db_path: &str,
) -> i64 {
    use omega_logging::Attr;
    // Go: `if maxRows <= 0 { maxRows = defaultControlRowsPerSweep }`.
    let mut max_rows = max_rows;
    if max_rows <= 0 {
        max_rows = DEFAULT_CONTROL_ROWS_PER_SWEEP;
    }
    let db_name = crate::paths::base(&crate::paths::dir(db_path));
    let ids = match control_candidate_ids(store, max_rows) {
        Ok(ids) => ids,
        Err(error) => {
            logger.warn(
                "control-byte scan failed",
                &[
                    Attr::string("db", db_name.clone()),
                    Attr::string("error", error),
                ],
            );
            return 0;
        }
    };
    let mut updated: i64 = 0;
    for id in ids {
        let Some(raw) = store.message_parts(&id).ok().flatten() else {
            continue;
        };
        let Some(cleaned) = strip_control_escapes(&raw) else {
            continue;
        };
        // Compare-and-swap, so a live session is never reverted.
        match store.update_parts(&id, &cleaned, &raw) {
            Ok(true) => updated += 1,
            Ok(false) => continue,
            Err(error) => {
                logger.warn(
                    "control-byte scan failed",
                    &[
                        Attr::string("db", db_name.clone()),
                        Attr::string("error", error),
                    ],
                );
                continue;
            }
        }
    }
    if updated > 0 {
        logger.info(
            "control bytes stripped from session",
            &[
                Attr::string("db", db_name.clone()),
                num("messages_updated", updated),
            ],
        );
    }
    if updated >= max_rows {
        // The backlog is deeper than one sweep; the next sweep picks up where
        // the cleaned rows stopped matching the predicate.
        logger.info(
            "control-byte sweep reached its per-sweep cap; the backlog continues next sweep",
            &[Attr::string("db", db_name), num("rows", max_rows)],
        );
    }
    updated
}

/// Strips base64 media from one session across all known databases.
///
/// Go: `func (s *Service) FixSessionByID(ctx context.Context, db *sql.DB, uuid
/// string, keep int) (int, error)`.
pub fn fix_session_by_id(
    store: &dyn SessionStore,
    session_id: &str,
    keep: i64,
) -> Result<i64, String> {
    let plan = plan_session_images(store, session_id)?;
    let (updated, _removed) = apply_session_plan(store, &plan, keep)?;
    Ok(updated)
}

/// Deletes oldest messages (oldest created_at first) until the session's total
/// parts size is under `max_bytes`.
///
/// Go: `func trimSessionToSize(dbPath, sessionID string, maxBytes int64) (int,
/// int64)`, kept for potential future use because compaction (Summarize)
/// handles large text history once `--context-window` is set on all models.
/// The 50-message batch size is Go's.
pub fn trim_session_to_size(
    store: &dyn SessionStore,
    session_id: &str,
    max_bytes: i64,
) -> (i64, i64) {
    const BATCH_SIZE: usize = 50;
    let mut total = session_total_bytes(store, session_id);
    if total <= max_bytes {
        return (0, 0);
    }
    let Ok(rows) = store.message_sizes_oldest_first(session_id) else {
        return (0, 0);
    };
    let mut deleted: i64 = 0;
    let mut freed: i64 = 0;
    let mut cursor = 0;
    while total > max_bytes {
        // Go reads a batch of 50 ids and deletes from it, so the re-read of
        // the remaining rows stays cheap on a large session.
        let batch: Vec<(String, i64)> =
            rows.iter().skip(cursor).take(BATCH_SIZE).cloned().collect();
        cursor += batch.len();
        if batch.is_empty() {
            break;
        }
        for (id, size) in batch {
            if total <= max_bytes {
                break;
            }
            if store.delete_message(&id).unwrap_or(false) {
                deleted += 1;
                freed += size;
                total -= size;
            }
        }
        if cursor >= rows.len() {
            break;
        }
    }
    (deleted, freed)
}
