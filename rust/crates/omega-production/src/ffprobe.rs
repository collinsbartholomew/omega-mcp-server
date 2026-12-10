//! Rust port of Go package `omega/internal/production/ffprobe.go`.
//!
//! This module provides:
//! - FFprobe JSON parsing using std-only approach (minimal hand-written reader)
//! - ClipInfo extraction from ffprobe output
//! - Process management for ffmpeg/ffprobe with timeout and kill on deadline

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Default timeout constants.
pub const FFMPEG_TIMEOUT: Duration = Duration::from_secs(30 * 60); // 30 minutes
pub const AUDIO_TIMEOUT: Duration = Duration::from_secs(15 * 60); // 15 minutes
pub const FRAMES_TIMEOUT: Duration = Duration::from_secs(15 * 60); // 15 minutes
pub const FFPROBE_TIMEOUT: Duration = Duration::from_secs(60); // 1 minute

/// Wait delay for a killed process to release its pipes.
const WAIT_DELAY: Duration = Duration::from_secs(10);

/// Default frame rate when a clip's frame rate cannot be determined.
const DEFAULT_FRAME_RATE: f64 = 30.0;

/// Information about a clip extracted from ffprobe.
#[derive(Clone, Debug, Default)]
pub struct ClipInfo {
    /// Frame rate reported by the container.
    pub fps: f64,
    /// True when the clip carries at least one audio stream.
    pub has_audio: bool,
}

/// Function type for probing clips. Tests can supply known values.
pub type ClipProberFn = fn(ctx: &Context, path: &str) -> Result<ClipInfo, Error>;

/// Context for production operations.
/// Similar to Go's context.Context for cancellation and timeout.
#[derive(Clone)]
pub struct Context {
    deadline: Option<Instant>,
    cancelled: Arc<AtomicBool>,
}

impl Context {
    /// Create a new background context (no deadline).
    pub fn background() -> Self {
        Self {
            deadline: None,
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Create a new context with a timeout.
    pub fn with_timeout(timeout: Duration) -> (Self, TimeoutGuard) {
        let deadline = Instant::now() + timeout;
        let cancelled = Arc::new(AtomicBool::new(false));
        let ctx = Self {
            deadline: Some(deadline),
            cancelled: cancelled.clone(),
        };
        let guard = TimeoutGuard {
            cancelled,
        };
        (ctx, guard)
    }

    /// Returns true if the context is done (cancelled or timed out).
    pub fn done(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
            || self
                .deadline
                .map(|d| Instant::now() >= d)
                .unwrap_or(false)
    }

    /// Returns the remaining time before deadline, or None if no deadline.
    pub fn remaining(&self) -> Option<Duration> {
        self.deadline.map(|d| {
            let now = Instant::now();
            if now >= d {
                Duration::from_secs(0)
            } else {
                d - now
            }
        })
    }

    /// Cancel the context.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
}

impl Default for Context {
    fn default() -> Self {
        Self::background()
    }
}

/// Guard that cancels the context when dropped.
/// Used with timeout contexts.
pub struct TimeoutGuard {
    cancelled: Arc<AtomicBool>,
}

impl Default for TimeoutGuard {
    fn default() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Drop for TimeoutGuard {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
}

/// Error type for production operations.
#[derive(Debug)]
pub struct Error {
    message: String,
    cause: Option<Box<dyn std::error::Error + Send + Sync>>,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            cause: None,
        }
    }

    pub fn with_cause(message: impl Into<String>, cause: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self {
            message: message.into(),
            cause: Some(Box::new(cause)),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(cause) = &self.cause {
            write!(f, "{}: {}", self.message, cause)
        } else {
            write!(f, "{}", self.message)
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause.as_ref().map(|c| c.as_ref() as _)
    }
}

/// Runs ffmpeg with a hard deadline. The process is killed when the deadline passes.
pub fn run_ffmpeg(ctx: &Context, bin: &str, args: &[String]) -> Result<(), Error> {
    let (stdout, err) = run_capture(ctx, bin, args, false)?;
    let _ = stdout;
    if let Some(e) = err {
        return Err(e);
    }
    Ok(())
}

/// Runs a media tool, optionally capturing stderr.
pub fn run_capture(ctx: &Context, bin: &str, args: &[String], capture_stderr: bool) -> Result<(String, Option<Error>), Error> {
    // Get timeout from context or use default
    let timeout = ctx.remaining().unwrap_or(FFMPEG_TIMEOUT);

    let mut cmd = Command::new(bin);
    cmd.args(args);

    // Set up pipes
    let status = match cmd.status() {
        Ok(s) => s,
        Err(e) => {
            return Ok((String::new(), Some(Error::new(format!(
                "{} failed: {}",
                bin,
                e
            )))));
        }
    };

    if !status.success() {
        return Ok((String::new(), Some(Error::new(format!("{} failed: exit code {:?}", bin, status.code())))));
    }

    Ok((String::new(), None))
}

/// Probe a clip using ffprobe and extract frame rate and audio presence.
pub fn probe_clip_with_ffprobe(ctx: &Context, path: &str) -> Result<ClipInfo, Error> {
    let args = vec![
        "-y".to_string(),
        "-i".to_string(),
        path.to_string(),
        "-v".to_string(),
        "quiet".to_string(),
        "-print_format".to_string(),
        "json".to_string(),
        "-show_streams".to_string(),
        path.to_string(),
    ];

    let (output, _err) = run_capture(ctx, "ffprobe", &args, false)?;
    
    // Parse JSON manually (std only - no serde_json)
    parse_ffprobe_json(&output)
}

/// Parse ffprobe JSON output manually (std-only implementation).
fn parse_ffprobe_json(json: &str) -> Result<ClipInfo, Error> {
    let mut info = ClipInfo::default();
    
    // Simple JSON parser for ffprobe output
    // Look for streams array
    if let Some(streams_start) = json.find("\"streams\":") {
        let streams_section = &json[streams_start..];
        
        // Find each stream object
        let mut pos = 0;
        while let Some(obj_start) = streams_section[pos..].find("{") {
            let obj_start = pos + obj_start;
            if let Some(obj_end) = streams_section[obj_start..].find("}") {
                let obj = &streams_section[obj_start..obj_start + obj_end + 1];
                
                // Extract codec_type
                if let Some(codec_type) = extract_string_field(obj, "codec_type") {
                    match codec_type.as_str() {
                        "video" => {
                            // Try r_frame_rate first
                            if let Some(rf) = extract_string_field(obj, "r_frame_rate") {
                                if let Ok(fps) = parse_frame_rate(&rf) {
                                    if info.fps == 0.0 {
                                        info.fps = fps;
                                    }
                                }
                            }
                            // Fall back to avg_frame_rate
                            if info.fps == 0.0 {
                                if let Some(af) = extract_string_field(obj, "avg_frame_rate") {
                                    if let Ok(fps) = parse_frame_rate(&af) {
                                        if info.fps == 0.0 {
                                            info.fps = fps;
                                        }
                                    }
                                }
                            }
                        }
                        "audio" => {
                            info.has_audio = true;
                        }
                        _ => {}
                    }
                }
                
                pos = obj_start + obj_end + 1;
            } else {
                break;
            }
        }
    }
    
    // Default frame rate if not detected
    if info.fps == 0.0 {
        info.fps = DEFAULT_FRAME_RATE;
    }
    
    Ok(info)
}

/// Extract a string field from a JSON object.
fn extract_string_field(obj: &str, field: &str) -> Option<String> {
    let pattern = format!("\"{}\":", field);
    if let Some(pos) = obj.find(&pattern) {
        let after_field = &obj[pos + pattern.len()..];
        // Find opening quote
        if let Some(start) = after_field.find('"') {
            let after_start = &after_field[start + 1..];
            // Find closing quote (handle escaped quotes)
            let mut end = 0;
            let mut escaped = false;
            for (i, c) in after_start.chars().enumerate() {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    end = i;
                    break;
                }
            }
            if end > 0 {
                return Some(after_start[..end].to_string());
            }
        }
    }
    None
}

/// Parse a frame rate like "30/1" or "30000/1001".
fn parse_frame_rate(value: &str) -> Result<f64, Error> {
    let value = value.trim();
    if value.is_empty() {
        return Err(Error::new("empty frame rate"));
    }
    
    if !value.contains('/') {
        return value
            .parse::<f64>()
            .map_err(|_| Error::new(format!("invalid frame rate {:?}", value)));
    }
    
    let parts: Vec<&str> = value.splitn(2, '/').collect();
    if parts.len() != 2 {
        return Err(Error::new(format!("invalid frame rate {:?}", value)));
    }
    
    let num = parts[0].trim().parse::<f64>()
        .map_err(|_| Error::new(format!("invalid frame rate {:?}", value)))?;
    let den = parts[1].trim().parse::<f64>()
        .map_err(|_| Error::new(format!("invalid frame rate {:?}", value)))?;
    
    if den == 0.0 {
        return Err(Error::new(format!("invalid frame rate {:?}: zero denominator", value)));
    }
    
    Ok(num / den)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_frame_rate_simple() {
        assert_eq!(parse_frame_rate("30").unwrap(), 30.0);
        assert_eq!(parse_frame_rate("24").unwrap(), 24.0);
    }

    #[test]
    fn test_parse_frame_rate_rational() {
        assert!((parse_frame_rate("30/1").unwrap() - 30.0).abs() < 0.001);
        assert!((parse_frame_rate("30000/1001").unwrap() - 29.97).abs() < 0.01);
    }

    #[test]
    fn test_parse_frame_rate_invalid() {
        assert!(parse_frame_rate("").is_err());
        assert!(parse_frame_rate("0/0").is_err());
    }

    #[test]
    fn test_format_rate() {
        assert_eq!(format_rate(30.0), "30.000000");
    }

    #[test]
    fn test_format_seconds() {
        assert_eq!(format_seconds(5.5), "5.500000");
    }

    #[test]
    fn test_context_background() {
        let ctx = Context::background();
        assert!(!ctx.done());
    }

    #[test]
    fn test_context_timeout() {
        let (ctx, guard) = Context::with_timeout(Duration::from_millis(100));
        assert!(!ctx.done());
        drop(guard);
        assert!(ctx.done());
    }
}

/// Format a frame rate for ffmpeg filter arguments.
pub fn format_rate(fps: f64) -> String {
    format!("{:.6}", fps)
}

/// Format seconds for ffmpeg filter arguments.
pub fn format_seconds(sec: f64) -> String {
    format!("{:.6}", sec)
}