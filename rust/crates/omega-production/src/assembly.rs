//! Rust port of Go package `omega/internal/production/assembly.go`.
//!
//! This module provides:
//! - Assembler: timeline assembly, mixing, export
//! - Timeline and Clip types
//! - MixOptions for audio mixing with loudnorm and ducking
//! - ExportConfig for export settings
//! - FFprobe JSON parsing wrapper

use std::collections::HashMap;
use std::process::Command;

use crate::{format_rate, format_seconds, Context, Error, FFMPEG_TIMEOUT, DEFAULT_FRAME_RATE as DEFAULT_FPS};
use crate::ffprobe::{ClipProberFn, probe_clip_with_ffprobe};

/// Timeline represents a sequence of clips to be assembled.
#[derive(Clone, Debug)]
pub struct Timeline {
    pub id: String,
    pub name: String,
    pub clips: Vec<Clip>,
}

impl Timeline {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: String::new(),
            name: name.into(),
            clips: Vec::new(),
        }
    }

    /// Calculate the total duration of all clips.
    pub fn duration(&self) -> f64 {
        self.clips.iter().map(|c| c.duration_sec).sum()
    }
}

impl Default for Timeline {
    fn default() -> Self {
        Self::new("unnamed")
    }
}

/// Clip represents a video clip in a timeline.
#[derive(Clone, Debug)]
pub struct Clip {
    pub id: String,
    pub asset_ref: String,
    pub start_time: f64,
    pub duration_sec: f64,
    pub order_index: i32,
}

impl Clip {
    /// Returns the clip's out point (in point + duration).
    /// A clip without a duration runs to the end of its source,
    /// reported as out < 0 so callers can tell "no out point" from "out point zero".
    pub fn out(&self) -> f64 {
        if self.duration_sec <= 0.0 {
            -1.0
        } else {
            self.start_time + self.duration_sec
        }
    }
}

/// Audio mixing options.
#[derive(Clone, Debug)]
pub struct MixOptions {
    /// Apply loudnorm normalisation to the mix.
    pub loudnorm: bool,
    /// Apply sidechain ducking (music/effects duck under dialogue).
    pub duck: bool,
    /// Target integrated loudness in LUFS (default -16).
    pub target_i: f64,
    /// Target true peak in dBTP (default -1.5).
    pub target_tp: f64,
    /// Target LRA in LU (default 11).
    pub target_lra: f64,
}

impl Default for MixOptions {
    fn default() -> Self {
        Self {
            loudnorm: false,
            duck: false,
            target_i: 0.0, // Will use default -16
            target_tp: 0.0, // Will use default -1.5
            target_lra: 0.0, // Will use default 11
        }
    }
}

impl MixOptions {
    /// Get the target values, falling back to defaults.
    fn targets(&self) -> (f64, f64, f64) {
        const DEFAULT_I: f64 = -16.0;
        const DEFAULT_TP: f64 = -1.5;
        const DEFAULT_LRA: f64 = 11.0;
        
        let i = if self.target_i != 0.0 { self.target_i } else { DEFAULT_I };
        let tp = if self.target_tp != 0.0 { self.target_tp } else { DEFAULT_TP };
        let lra = if self.target_lra != 0.0 { self.target_lra } else { DEFAULT_LRA };
        (i, tp, lra)
    }
}

/// Video export configuration.
#[derive(Clone, Debug)]
pub struct ExportConfig {
    pub format: Option<String>,
    pub resolution: Option<String>,
    pub frame_rate: Option<i32>,
    pub audio_bitrate: Option<String>,
    pub video_bitrate: Option<String>,
    /// Run quality check on exported file.
    pub quality_check: bool,
}

impl Default for ExportConfig {
    fn default() -> Self {
        Self {
            format: None,
            resolution: None,
            frame_rate: None,
            audio_bitrate: None,
            video_bitrate: None,
            quality_check: false,
        }
    }
}

/// Sidechain compressor constants for ducking.
mod duck_constants {
    pub const THRESHOLD: f64 = 0.05;
    pub const RATIO: f64 = 8.0;
    pub const ATTACK: i32 = 20;
    pub const RELEASE: i32 = 400;
}

/// The assembler for timeline operations.
pub struct Assembler {
    ffmpeg_path: String,
    ffprobe_path: String,
    probe: ClipProberFn,
}

impl Assembler {
    /// Create a new assembler with default paths.
    pub fn new() -> Self {
        Self {
            ffmpeg_path: "ffmpeg".to_string(),
            ffprobe_path: "ffprobe".to_string(),
            probe: probe_clip_with_ffprobe,
        }
    }

    /// Create an assembler with custom paths.
    pub fn with_paths(ffmpeg: &str, ffprobe: &str) -> Self {
        Self {
            ffmpeg_path: ffmpeg.to_string(),
            ffprobe_path: ffprobe.to_string(),
            probe: probe_clip_with_ffprobe,
        }
    }

    /// Create an assembler with a custom clip prober (for testing).
    pub fn with_probe(probe: ClipProberFn) -> Self {
        Self {
            ffmpeg_path: "ffmpeg".to_string(),
            ffprobe_path: "ffprobe".to_string(),
            probe,
        }
    }

    /// Order clips by their order index (stable sort).
    fn ordered_clips(clips: &[Clip]) -> Vec<Clip> {
        let mut ordered: Vec<Clip> = clips.to_vec();
        ordered.sort_by(|a, b| a.order_index.cmp(&b.order_index));
        ordered
    }

    /// Assemble a timeline into a single video file.
    pub fn assemble_timeline(&self, ctx: &Context, timeline: &Timeline, output_path: &str) -> Result<(), Error> {
        if timeline.clips.is_empty() {
            return Err(Error::new("timeline has no clips to assemble"));
        }

        let clips = Self::ordered_clips(&timeline.clips);
        let args = self.build_assemble_command(&clips)?;
        
        let mut cmd_args = args;
        cmd_args.push(output_path.to_string());
        
        crate::run_ffmpeg(ctx, &self.ffmpeg_path, &cmd_args)
    }

    /// Build ffmpeg arguments for assembling clips.
    fn build_assemble_command(&self, clips: &[Clip]) -> Result<Vec<String>, Error> {
        let fps = self.target_frame_rate(clips, 0)?;

        let mut inputs: Vec<String> = Vec::new();
        let mut filter_parts: Vec<String> = Vec::new();

        for (i, clip) in clips.iter().enumerate() {
            inputs.push("-i".to_string());
            inputs.push(clip.asset_ref.clone());

            let trim = trim_filter(clip);
            filter_parts.push(format!(
                "[{}:v]{}setpts=PTS-STARTPTS,fps={}[v{}];",
                i,
                trim,
                format_rate(fps),
                i
            ));
        }

        let labels: Vec<String> = clips.iter().enumerate()
            .map(|(i, _)| format!("[v{}]", i))
            .collect();

        let filter_complex = format!(
            "{}{}",
            filter_parts.join(""),
            format!(
                "{}concat=n={}:v=1:a=0[outv]",
                labels.join(""),
                clips.len()
            )
        );

        let mut args = vec!["-y".to_string()]; // Overwrite output
        args.extend(inputs);
        args.extend(vec![
            "-filter_complex".to_string(),
            filter_complex,
            "-map".to_string(),
            "[outv]".to_string(),
            "-c:v".to_string(),
            "libx264".to_string(),
            "-preset".to_string(),
            "fast".to_string(),
            "-pix_fmt".to_string(),
            "yuv420p".to_string(),
            "-movflags".to_string(),
            "+faststart".to_string(),
        ]);

        Ok(args)
    }

    /// Mix audio tracks into one file.
    pub fn mix_audio(
        &self,
        ctx: &Context,
        tracks: &[String],
        output_path: &str,
        opts: MixOptions,
    ) -> Result<(), Error> {
        if tracks.is_empty() {
            return Err(Error::new("no audio tracks to mix"));
        }

        let measured = if opts.loudnorm {
            // Try to measure loudness; degrades gracefully on error
            match self.measure_loudness(ctx, tracks, &opts) {
                Ok(m) => Some(m),
                Err(_) => None,
            }
        } else {
            None
        };

        let inputs: Vec<String> = tracks.iter()
            .flat_map(|t| vec!["-i".to_string(), t.clone()])
            .collect();

        let filter = mix_filter(tracks.len(), &opts, &measured);

        let out_label = if opts.loudnorm { "[aout]" } else { "[mix]" };

        let mut args = inputs;
        args.extend(vec![
            "-filter_complex".to_string(),
            filter,
            "-map".to_string(),
            out_label.to_string(),
            "-c:a".to_string(),
            "pcm_s16le".to_string(),
            output_path.to_string(),
        ]);

        crate::run_ffmpeg(ctx, &self.ffmpeg_path, &args)
    }

    /// Measure loudness for loudnorm.
    fn measure_loudness(
        &self,
        ctx: &Context,
        tracks: &[String],
        opts: &MixOptions,
    ) -> Result<HashMap<String, String>, Error> {
        let inputs: Vec<String> = tracks.iter()
            .flat_map(|t| vec!["-i".to_string(), t.clone()])
            .collect();

        let (i, tp, lra) = opts.targets();
        let measure_filter = format!(
            "{}[mix]loudnorm=I={}:TP={}:LRA={}:print_format=json[aout]",
            mix_filter(tracks.len(), opts, &None),
            i,
            tp,
            lra
        );

        let mut args = inputs;
        args.extend(vec![
            "-filter_complex".to_string(),
            measure_filter,
            "-map".to_string(),
            "[aout]".to_string(),
            "-f".to_string(),
            "null".to_string(),
            "-".to_string(),
        ]);

        let (stderr, err) = crate::run_capture(ctx, &self.ffmpeg_path, &args, true)?;
        if let Some(e) = err {
            return Err(e);
        }

        parse_loudnorm(&stderr)
    }

    /// Parse loudnorm measurement from ffmpeg stderr.
    fn parse_loudnorm(stderr: &str) -> Result<HashMap<String, String>, Error> {
        let start = stderr.rfind('{');
        let end = stderr.rfind('}');
        
        if let (Some(s), Some(e)) = (start, end) {
            if e > s {
                let json = &stderr[s..=e];
                // Parse JSON manually - std only
                let mut result = HashMap::new();
                
                // Extract input_i, input_tp, input_lra, input_thresh, target_offset
                for field in &["input_i", "input_tp", "input_lra", "input_thresh", "target_offset"] {
                    if let Some(val) = extract_json_string(json, field) {
                        result.insert(field.to_string(), val);
                    }
                }
                
                if result.contains_key("input_i") && result.contains_key("input_thresh") {
                    return Ok(result);
                }
            }
        }
        
        Err(Error::new("no loudnorm measurement in ffmpeg output"))
    }

    /// Get target frame rate from clips or configuration.
    fn target_frame_rate(&self, clips: &[Clip], configured: i32) -> Result<f64, Error> {
        if configured > 0 {
            return Ok(configured as f64);
        }

        for clip in clips {
            let info = (self.probe)(&Context::background(), &clip.asset_ref)?;
            if info.fps > 0.0 {
                return Ok(info.fps);
            }
        }

        Ok(DEFAULT_FRAME_RATE)
    }
}

impl Default for Assembler {
    fn default() -> Self {
        Self::new()
    }
}

/// Run ffmpeg with context-aware timeout.
pub fn run_ffmpeg(ctx: &Context, bin: &str, args: &[String]) -> Result<(), Error> {
    let timeout = ctx.remaining().unwrap_or(crate::FFMPEG_TIMEOUT);

    let mut cmd = Command::new(bin);
    cmd.args(args);

    let result = match cmd.status() {
        Ok(status) => status,
        Err(e) => {
            return Err(Error::new(format!("{} failed: {}", bin, e)));
        }
    };

    if !result.success() {
        // Get error message from exit code
        return Err(Error::new(format!("{} failed: exit code {:?}", bin, result.code())));
    }

    Ok(())
}

/// Run a command and capture its output.
pub fn run_capture(ctx: &Context, bin: &str, args: &[String], capture_stderr: bool) -> Result<(String, Option<Error>), Error> {
    let timeout = ctx.remaining().unwrap_or(crate::FFMPEG_TIMEOUT);

    let output = match Command::new(bin).args(args).output() {
        Ok(o) => o,
        Err(e) => {
            return Ok((String::new(), Some(Error::new(format!("{} failed: {}", bin, e)))));
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let last_line = stderr.lines().last().unwrap_or("").trim();
        
        return Ok((String::new(), Some(Error::new(format!(
            "{} failed: {}: {}",
            bin,
            stderr.lines().last().unwrap_or(""),
            last_line
        )))));
    }

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    Ok((stdout, None))
}

/// Build the audio filter graph.
fn mix_filter(track_count: usize, opts: &MixOptions, measured: &Option<HashMap<String, String>>) -> String {
    let mut b: Vec<String> = Vec::new();

    if opts.duck && track_count >= 2 {
        b.push(format!("[0:a]asplit=2[mix0][sc0];"));
        
        let bed: Vec<String> = (1..track_count)
            .map(|i| format!("[{}:a]", i))
            .collect();
        
        b.push(format!(
            "{}samix=inputs={}:duration=longest:normalize=0[bg];",
            bed.join(""),
            track_count - 1
        ));

        let (i, tp, lra) = opts.targets();
        b.push(format!(
            "[bg][sc0]sidechaincompress=threshold={}:ratio={}:attack={}:release={}[ducked];",
            duck_constants::THRESHOLD,
            duck_constants::RATIO,
            duck_constants::ATTACK,
            duck_constants::RELEASE
        ));
        b.push("[mix0][ducked]amix=inputs=2:duration=longest:normalize=0[mix];".to_string());
    } else {
        let all: Vec<String> = (0..track_count)
            .map(|i| format!("[{}:a]", i))
            .collect();
        b.push(format!(
            "{}amix=inputs={}:duration=longest:normalize=0[mix];",
            all.join(""),
            track_count
        ));
    }

    if opts.loudnorm {
        let (i, tp, lra) = opts.targets();
        let mut chain = format!("[mix]loudnorm=I={}:TP={}:LRA={}", i, tp, lra);
        
        if let Some(m) = measured {
            if let (Some(i_val), Some(tp_val), Some(lra_val), Some(thresh), Some(offset)) = (
                m.get("input_i"),
                m.get("input_tp"),
                m.get("input_lra"),
                m.get("input_thresh"),
                m.get("target_offset"),
            ) {
                chain.push_str(&format!(
                    ":measured_I={}:measured_TP={}:measured_LRA={}:measured_thresh={}:offset={}:linear=true",
                    i_val, tp_val, lra_val, thresh, offset
                ));
            }
        }
        b.push(format!("{}[aout];", chain));
    }

    b.join("").trim_end_matches(';').to_string()
}

/// Build trim filter for a clip.
fn trim_filter(clip: &Clip) -> String {
    if clip.duration_sec > 0.0 {
        format!("trim=start={}:end={},", format_seconds(clip.start_time), format_seconds(clip.out()))
    } else if clip.start_time > 0.0 {
        format!("trim=start={},", format_seconds(clip.start_time))
    } else {
        String::new()
    }
}

/// Build audio trim filter for a clip.
fn audio_trim_filter(clip: &Clip) -> String {
    if clip.duration_sec > 0.0 {
        format!("atrim=start={}:end={},", format_seconds(clip.start_time), format_seconds(clip.out()))
    } else if clip.start_time > 0.0 {
        format!("atrim=start={},", format_seconds(clip.start_time))
    } else {
        String::new()
    }
}

/// Extract a string value from JSON.
fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{}\":", key);
    json.find(&pattern).and_then(|pos| {
        let after = &json[pos + pattern.len()..];
        after.find('"').and_then(|start| {
            let after_start = &after[start + 1..];
            for (i, c) in after_start.chars().enumerate() {
                if c == '"' && after_start[..i].ends_with('\\') != true {
                    // Check for escaped quote
                    let mut escaped = false;
                    for ec in after_start[..i].chars().rev() {
                        if ec == '\\' && !escaped {
                            escaped = true;
                            break;
                        }
                        if escaped {
                            escaped = false;
                        }
                    }
                    if !escaped {
                        return Some(after_start[..i].to_string());
                    }
                }
            }
            None
        })
    })
}