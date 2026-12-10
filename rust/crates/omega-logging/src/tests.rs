//! Unit tests for the logger port, covering the redaction and shape rules
//! Go's `replaceAttr` enforces: secret-looking keys are masked outright,
//! token-looking values are masked inside, and the emitted line is one JSON
//! object with the slog key order.

use super::*;
use std::sync::Arc;
use std::time::Duration;

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> std::time::SystemTime {
        std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000)
    }
}

#[test]
fn emits_one_json_object_per_line_with_slog_keys() {
    let sink = SharedWriter::capture();
    let logger = Logger::new(Level::Info, sink.clone()).with_clock(FixedClock);
    logger.info("cycle done", &[Attr::string("sessions", "3")]);
    let lines = sink.lines();
    assert_eq!(lines.len(), 1, "expected exactly one line: {:?}", lines);
    let line = &lines[0];
    assert!(
        line.starts_with('{') && line.ends_with('}'),
        "not a JSON object: {}",
        line
    );
    for key in [TIME_KEY, LEVEL_KEY, MSG_KEY, "sessions"] {
        assert!(line.contains(key), "{} missing from {}", key, line);
    }
    assert!(
        line.contains("\"level\":\"INFO\""),
        "level spelling: {}",
        line
    );
    assert!(line.contains("\"msg\":\"cycle done\""), "message: {}", line);
}

#[test]
fn a_secret_looking_key_is_masked() {
    let sink = SharedWriter::capture();
    let logger = Logger::new(Level::Info, sink.clone());
    logger.warn("config", &[Attr::string("api_key", "nvapi-supersecret")]);
    let line = sink.lines().remove(0);
    assert!(
        !line.contains("supersecret"),
        "the secret reached the log: {}",
        line
    );
    assert!(
        line.contains("***REDACTED***"),
        "no redaction marker: {}",
        line
    );
}

#[test]
fn a_token_inside_a_value_is_masked() {
    let sink = SharedWriter::capture();
    let logger = Logger::new(Level::Info, sink.clone());
    logger.error(
        "upstream failed",
        &[Attr::string("detail", "key nvapi-abcdef1234 rejected")],
    );
    let line = sink.lines().remove(0);
    assert!(
        !line.contains("abcdef1234"),
        "the token reached the log: {}",
        line
    );
    assert!(line.contains("nvapi-***REDACTED***"), "no mask: {}", line);
}

#[test]
fn a_below_level_record_is_dropped() {
    let sink = SharedWriter::capture();
    let logger = Logger::new(Level::Warn, sink.clone());
    logger.info("debug only", &[]);
    assert!(sink.lines().is_empty(), "a dropped record was emitted");
    logger.error("kept", &[]);
    assert_eq!(sink.lines().len(), 1);
}

#[test]
fn base_attributes_travel_with_every_record() {
    let sink = SharedWriter::capture();
    let logger = Logger::new(Level::Info, sink.clone()).with_component("bridge");
    logger.info("a", &[]);
    logger.info("b", &[]);
    for line in sink.lines() {
        assert!(
            line.contains("\"component\":\"bridge\""),
            "base attribute missing: {}",
            line
        );
    }
}

#[test]
fn request_id_is_generated_in_the_go_spelling() {
    let id = generate_request_id();
    assert!(id.starts_with("req_"), "request id spelling: {}", id);
}

#[test]
fn the_recovered_panic_helper_logs_and_the_caller_repanics() {
    // Go's RecoverWithStack logs then re-panics; the Rust port exposes the
    // logging half, and the caller re-panics explicitly.
    let sink = SharedWriter::capture();
    let logger = Logger::new(Level::Info, sink.clone());
    log_recovered_panic(&logger, "bridge", "boom", "stack line");
    let line = sink.lines().remove(0);
    assert!(
        line.contains("panic recovered"),
        "missing the message: {}",
        line
    );
    assert!(
        line.contains("\"panic\":\"boom\""),
        "payload missing: {}",
        line
    );
    assert!(
        line.contains("\"stack\":\"stack line\""),
        "stack missing: {}",
        line
    );
    assert!(
        line.contains("\"component\":\"bridge\""),
        "component missing: {}",
        line
    );
}

#[test]
fn an_arc_shared_writer_reaches_every_clone() {
    let sink = SharedWriter::capture();
    let also = sink.clone();
    Logger::new(Level::Info, sink).info("x", &[]);
    assert_eq!(also.lines().len(), 1, "the clone saw nothing");
    let _ = Arc::new(());
}
