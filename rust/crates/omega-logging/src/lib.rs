//! Rust port of Go package `omega/internal/logging`.
//!
//! ## Go files ported here
//! - `internal/logging/logger.go` — the `Logger` wrapper around `log/slog`
//!
//! ## What the port replaces
//!
//! | Go | Rust |
//! |---|---|
//! `slog.Logger` + `slog.NewJSONHandler` | [`crate::Logger`] plus [`crate::json`] |
//! `slog.Level` | [`crate::Level`] |
//! `slog.Attr`, `slog.Value`, `slog.Any` | [`crate::Attr`], [`crate::Value`] |
//! `io.Writer` | [`crate::Output`] |
//! `context.Context` logger plumbing | [`crate::Context`], [`crate::from_context`], [`crate::to_context`] |
//! `regexp` redaction | [`crate::redact`] |
//!
//! The package stays dependency-free (std only), so `slog`'s JSON handler, its
//! `encoding/json` escaping rules, its `time.RFC3339Nano` timestamp and the three
//! redaction regexes are reimplemented in the submodules above. Everything a
//! downstream golden test can observe — key order, the JSON shapes, the redaction
//! messages, the `***REDACTED***` spellings — is reproduced verbatim.

mod json;
mod logger;
mod redact;

pub use json::{
    RFC3339_NANO_FORMAT, TIME_YEAR_RANGE_ERROR, append_json_float, append_json_string,
    duration_nanos, format_rfc3339_nano, join_fragments,
};
pub use logger::{
    Attr, Clock, LEVEL_KEY, LOGGER_KEY, Level, Logger, MSG_KEY, Output, SOURCE_KEY, SharedWriter,
    SystemClock, TIME_KEY, capture_stack, from_context, generate_request_id, log_recovered_panic,
    to_context,
};
pub use redact::{
    MASKED_DSN_TEMPLATE, MASKED_NVAPI, REDACTED, dsn_matches, mask_dsn, mask_nvapi, mask_secrets,
    nvapi_prefix_matches, secret_key_matches, shorten_path,
};

#[cfg(test)]
mod tests;
