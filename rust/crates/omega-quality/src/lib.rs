//! Rust port of Go package `omega/internal/quality` (controller.go).
//!
//! This module implements production quality rules for media assets.
//! The controller evaluates assets against minimum requirements for
//! resolution, duration, frame rate, and audio presence.

use std::fmt;

/// Minimum image dimensions for production-ready assets.
pub const MIN_IMAGE_WIDTH: i32 = 512;
pub const MIN_IMAGE_HEIGHT: i32 = 512;

/// Minimum video dimensions for production-ready assets.
pub const MIN_VIDEO_WIDTH: i32 = 640;
pub const MIN_VIDEO_HEIGHT: i32 = 360;

/// Minimum video duration in seconds.
pub const MIN_VIDEO_DURATION: f64 = 0.5;

/// Minimum video frame rate in fps.
pub const MIN_VIDEO_FPS: f64 = 12.0;

/// Minimum audio sample rate in Hz.
pub const MIN_AUDIO_SAMPLE_RATE: i32 = 32000;

/// MediaSpec is the metadata a rule can evaluate. It is either built directly or
/// parsed from an ffprobe JSON document.
#[derive(Clone, Debug, Default)]
pub struct MediaSpec {
    /// Width and Height are the coded video dimensions in pixels.
    pub width: i32,
    pub height: i32,
    /// DurationSec is the container duration in seconds.
    pub duration_sec: f64,
    /// FPS is the frame rate of the video stream.
    pub fps: f64,
    /// HasAudio is true when the asset carries at least one audio stream.
    pub has_audio: bool,
    /// AudioChannels and SampleRate describe the audio stream when present.
    pub audio_channels: i32,
    pub sample_rate: i32,
}

impl MediaSpec {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Result of a single check execution.
#[derive(Clone, Debug)]
pub struct CheckResult {
    pub passed: bool,
    pub rule_id: String,
    pub message: String,
}

/// A validation rule that can be added to the Controller.
pub struct Rule {
    pub id: String,
    pub category: String,
    check: fn(&MediaSpec) -> (bool, String),
}

impl Rule {
    pub fn new(
        id: impl Into<String>,
        category: impl Into<String>,
        check: fn(&MediaSpec) -> (bool, String),
    ) -> Self {
        Self {
            id: id.into(),
            category: category.into(),
            check,
        }
    }

    pub fn run(&self, spec: &MediaSpec) -> CheckResult {
        let (passed, message) = (self.check)(spec);
        CheckResult {
            passed,
            rule_id: self.id.clone(),
            message,
        }
    }
}

/// The quality controller that runs validation rules.
pub struct Controller {
    rules: Vec<Rule>,
}

impl Controller {
    pub fn new() -> Self {
        Self { rules: Vec::new() }
    }

    /// Add a rule to the controller.
    pub fn add_rule(&mut self, rule: Rule) {
        self.rules.push(rule);
    }

    /// Run all applicable rules for the given category.
    pub fn run(&self, category: &str, spec: &MediaSpec) -> Vec<CheckResult> {
        self.rules
            .iter()
            .filter(|r| r.category.is_empty() || r.category == category)
            .map(|r| r.run(spec))
            .collect()
    }

    /// Returns true if all results passed.
    pub fn all_passed(&self, results: &[CheckResult]) -> bool {
        results.iter().all(|r| r.passed)
    }
}

/// Default image rules for production quality.
pub fn default_image_rules() -> Vec<Rule> {
    vec![
        Rule::new("img_resolution", "image", |spec| {
            if spec.width < MIN_IMAGE_WIDTH || spec.height < MIN_IMAGE_HEIGHT {
                (
                    false,
                    format!(
                        "resolution {}x{} is below the {}x{} minimum",
                        spec.width, spec.height, MIN_IMAGE_WIDTH, MIN_IMAGE_HEIGHT
                    ),
                )
            } else {
                (
                    true,
                    format!(
                        "resolution {}x{} meets the {}x{} minimum",
                        spec.width, spec.height, MIN_IMAGE_WIDTH, MIN_IMAGE_HEIGHT
                    ),
                )
            }
        }),
        Rule::new("img_no_blur", "image", |_spec| {
            // Sharpness needs decoded pixels, which this controller does not
            // load; it is a manual check, not something to fake here.
            (
                true,
                "blur not evaluated: pixel analysis is out of scope for metadata checks"
                    .to_string(),
            )
        }),
    ]
}

/// Default video rules for production quality.
pub fn default_video_rules() -> Vec<Rule> {
    vec![
        Rule::new("vid_resolution", "video", |spec| {
            if spec.width < MIN_VIDEO_WIDTH || spec.height < MIN_VIDEO_HEIGHT {
                (
                    false,
                    format!(
                        "resolution {}x{} is below the {}x{} minimum",
                        spec.width, spec.height, MIN_VIDEO_WIDTH, MIN_VIDEO_HEIGHT
                    ),
                )
            } else {
                (
                    true,
                    format!(
                        "resolution {}x{} meets the {}x{} minimum",
                        spec.width, spec.height, MIN_VIDEO_WIDTH, MIN_VIDEO_HEIGHT
                    ),
                )
            }
        }),
        Rule::new("vid_duration", "video", |spec| {
            if spec.duration_sec <= 0.0 {
                (
                    false,
                    "duration is unknown: the container reports none".to_string(),
                )
            } else if spec.duration_sec < MIN_VIDEO_DURATION {
                (
                    false,
                    format!(
                        "duration {:.3}s is below the {:.3}s minimum",
                        spec.duration_sec, MIN_VIDEO_DURATION
                    ),
                )
            } else {
                (
                    true,
                    format!(
                        "duration {:.3}s is at least {:.3}s",
                        spec.duration_sec, MIN_VIDEO_DURATION
                    ),
                )
            }
        }),
        Rule::new("vid_frame_rate", "video", |spec| {
            if spec.fps <= 0.0 {
                (
                    false,
                    "frame rate is unknown: the container reports none".to_string(),
                )
            } else if spec.fps < MIN_VIDEO_FPS {
                (
                    false,
                    format!(
                        "frame rate {:.2}fps is below the {}fps minimum",
                        spec.fps, MIN_VIDEO_FPS as i32
                    ),
                )
            } else {
                (
                    true,
                    format!(
                        "frame rate {:.2}fps meets the {}fps minimum",
                        spec.fps, MIN_VIDEO_FPS as i32
                    ),
                )
            }
        }),
        Rule::new("vid_audio_presence", "video", |spec| {
            if !spec.has_audio {
                (false, "video has no audio stream".to_string())
            } else {
                (
                    true,
                    format!(
                        "video carries an audio stream ({} channel(s) at {}Hz)",
                        spec.audio_channels, spec.sample_rate
                    ),
                )
            }
        }),
    ]
}

/// Default audio rules for production quality.
pub fn default_audio_rules() -> Vec<Rule> {
    vec![
        Rule::new("audio_stream_presence", "audio", |spec| {
            if !spec.has_audio {
                (false, "asset has no audio stream".to_string())
            } else {
                (
                    true,
                    format!(
                        "asset carries an audio stream ({} channel(s) at {}Hz)",
                        spec.audio_channels, spec.sample_rate
                    ),
                )
            }
        }),
        Rule::new("audio_sample_rate", "audio", |spec| {
            if spec.sample_rate == 0 {
                (
                    false,
                    "sample rate is unknown: the container reports none".to_string(),
                )
            } else if spec.sample_rate < MIN_AUDIO_SAMPLE_RATE {
                (
                    false,
                    format!(
                        "sample rate {}Hz is below the {}Hz minimum",
                        spec.sample_rate, MIN_AUDIO_SAMPLE_RATE
                    ),
                )
            } else {
                (
                    true,
                    format!(
                        "sample rate {}Hz meets the {}Hz minimum",
                        spec.sample_rate, MIN_AUDIO_SAMPLE_RATE
                    ),
                )
            }
        }),
        Rule::new("audio_no_clipping", "audio", |_spec| {
            // Clipping needs decoded samples; this controller reads metadata.
            (
                true,
                "clipping not evaluated: sample analysis is out of scope for metadata checks"
                    .to_string(),
            )
        }),
        Rule::new("audio_loudness", "audio", |_spec| {
            // Loudness needs decoded samples; run ffmpeg's loudnorm measurement.
            (
                true,
                "loudness not evaluated: sample analysis is out of scope for metadata checks"
                    .to_string(),
            )
        }),
    ]
}

/// Validate an asset of the given type.
/// Returns (passed, issues) where issues is empty if passed is true.
pub fn validate_asset(asset_type: &str, spec: &MediaSpec) -> (bool, Vec<String>) {
    let mut issues = Vec::new();
    let mut controller = Controller::new();

    match asset_type {
        "image" => {
            for r in default_image_rules() {
                controller.add_rule(r);
            }
        }
        "video" => {
            for r in default_video_rules() {
                controller.add_rule(r);
            }
        }
        "audio" => {
            for r in default_audio_rules() {
                controller.add_rule(r);
            }
        }
        _ => {
            // Unknown type fails closed - no rules can prove it good.
            return (false, vec![format!("unknown asset type {:?}", asset_type)]);
        }
    }

    let results = controller.run(asset_type, spec);
    for r in results {
        if !r.passed {
            issues.push(format!("{}: {}", r.rule_id, r.message));
        }
    }

    (issues.is_empty(), issues)
}

/// Check an image asset.
pub fn check_image(spec: &MediaSpec) -> (bool, Vec<String>) {
    validate_asset("image", spec)
}

/// Check a video asset.
pub fn check_video(spec: &MediaSpec) -> (bool, Vec<String>) {
    validate_asset("video", spec)
}

/// Check an audio asset.
pub fn check_audio(spec: &MediaSpec) -> (bool, Vec<String>) {
    validate_asset("audio", spec)
}

/// Returns true if the asset passed all checks.
pub fn is_production_ready(passed: bool, issues: &[String]) -> bool {
    passed && issues.is_empty()
}

/// Format issues for display.
pub fn format_issues(issues: &[String]) -> String {
    issues.join("; ")
}

impl Default for Controller {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for MediaSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "MediaSpec {{ {}x{}, {:.3}s, {:.2}fps, audio: {} ({ch}ch @ {sr}Hz) }}",
            self.width,
            self.height,
            self.duration_sec,
            self.fps,
            self.has_audio,
            ch = self.audio_channels,
            sr = self.sample_rate
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_resolution_rules_pass_for_valid_dimensions() {
        let spec = MediaSpec {
            width: 1920,
            height: 1080,
            ..Default::default()
        };
        let rules = default_image_rules();
        for rule in rules {
            let result = rule.run(&spec);
            assert!(result.passed, "rule {}: {}", rule.id, result.message);
        }
    }

    #[test]
    fn image_resolution_rules_fail_for_small_dimensions() {
        let spec = MediaSpec {
            width: 256,
            height: 256,
            ..Default::default()
        };
        let rules = default_image_rules();
        for rule in rules {
            let result = rule.run(&spec);
            if rule.id == "img_resolution" {
                assert!(!result.passed, "expected resolution rule to fail");
            }
        }
    }

    #[test]
    fn video_resolution_rules_pass_for_valid_dimensions() {
        let spec = MediaSpec {
            width: 1280,
            height: 720,
            duration_sec: 1.0,
            fps: 30.0,
            has_audio: true,
            audio_channels: 2,
            sample_rate: 48000,
        };
        let rules = default_video_rules();
        for rule in rules {
            let result = rule.run(&spec);
            assert!(result.passed, "rule {}: {}", rule.id, result.message);
        }
    }

    #[test]
    fn video_duration_rule_checks_duration() {
        // Below minimum
        let mut spec = MediaSpec::new();
        spec.width = 1280;
        spec.height = 720;
        spec.duration_sec = 0.1;
        let result = default_video_rules()[1].run(&spec); // vid_duration
        assert!(!result.passed);

        // At minimum
        spec.duration_sec = MIN_VIDEO_DURATION;
        let result = default_video_rules()[1].run(&spec);
        assert!(result.passed);

        // Above minimum
        spec.duration_sec = 10.0;
        let result = default_video_rules()[1].run(&spec);
        assert!(result.passed);

        // Unknown duration
        spec.duration_sec = 0.0;
        let result = default_video_rules()[1].run(&spec);
        assert!(!result.passed);
        assert!(result.message.contains("unknown"));
    }

    #[test]
    fn video_fps_rule_checks_frame_rate() {
        // Below minimum
        let mut spec = MediaSpec::new();
        spec.width = 1280;
        spec.height = 720;
        spec.fps = 6.0;
        let result = default_video_rules()[2].run(&spec); // vid_frame_rate
        assert!(!result.passed);

        // At minimum
        spec.fps = MIN_VIDEO_FPS;
        let result = default_video_rules()[2].run(&spec);
        assert!(result.passed);

        // Unknown FPS
        spec.fps = 0.0;
        let result = default_video_rules()[2].run(&spec);
        assert!(!result.passed);
        assert!(result.message.contains("unknown"));
    }

    #[test]
    fn video_audio_presence_rule_checks_audio() {
        // No audio should fail
        let spec = MediaSpec {
            has_audio: false,
            ..Default::default()
        };
        let result = default_video_rules()[3].run(&spec); // vid_audio_presence
        assert!(!result.passed);
        assert!(result.message.contains("no audio stream"));

        // With audio should pass
        let spec = MediaSpec {
            has_audio: true,
            audio_channels: 2,
            sample_rate: 48000,
            ..Default::default()
        };
        let result = default_video_rules()[3].run(&spec);
        assert!(result.passed);
        assert!(result.message.contains("2 channel"));
    }

    #[test]
    fn audio_sample_rate_rule_checks_sample_rate() {
        // Below minimum
        let spec = MediaSpec {
            has_audio: true,
            sample_rate: 22050,
            ..Default::default()
        };
        let result = default_audio_rules()[1].run(&spec); // audio_sample_rate
        assert!(!result.passed);

        // At minimum
        let spec = MediaSpec {
            has_audio: true,
            sample_rate: MIN_AUDIO_SAMPLE_RATE,
            ..Default::default()
        };
        let result = default_audio_rules()[1].run(&spec);
        assert!(result.passed);
    }

    #[test]
    fn validate_asset_returns_correct_results() {
        // Valid image
        let spec = MediaSpec {
            width: 1920,
            height: 1080,
            ..Default::default()
        };
        let (passed, issues) = validate_asset("image", &spec);
        assert!(passed);
        assert!(issues.is_empty());

        // Invalid image
        let spec = MediaSpec {
            width: 100,
            height: 100,
            ..Default::default()
        };
        let (passed, issues) = validate_asset("image", &spec);
        assert!(!passed);
        assert!(!issues.is_empty());

        // Unknown type
        let (passed, issues) = validate_asset("unknown", &MediaSpec::new());
        assert!(!passed);
        assert!(!issues.is_empty());
        assert!(issues[0].contains("unknown asset type"));
    }

    #[test]
    fn audio_clipping_and_loudness_rules_pass_with_note() {
        let spec = MediaSpec::new();

        let result = default_audio_rules()[2].run(&spec); // audio_no_clipping
        assert!(result.passed);
        assert!(result.message.contains("not evaluated"));

        let result = default_audio_rules()[3].run(&spec); // audio_loudness
        assert!(result.passed);
        assert!(result.message.contains("not evaluated"));
    }

    #[test]
    fn image_blur_rule_passes_with_note() {
        let spec = MediaSpec::new();

        let result = default_image_rules()[1].run(&spec); // img_no_blur
        assert!(result.passed);
        assert!(result.message.contains("blur"));
    }

    #[test]
    fn controller_runs_all_applicable_rules() {
        let mut controller = Controller::new();
        controller.add_rule(Rule::new("test1", "image", |_spec| {
            (true, "ok".to_string())
        }));
        controller.add_rule(Rule::new("test2", "video", |_spec| {
            (true, "ok".to_string())
        }));
        controller.add_rule(Rule::new("test3", "", |_spec| (true, "ok".to_string()))); // default rule

        let spec = MediaSpec::new();
        let results = controller.run("image", &spec);
        assert_eq!(results.len(), 2); // image-specific and default
    }

    #[test]
    fn controller_all_passed_returns_correct() {
        let mut controller = Controller::new();
        controller.add_rule(Rule::new("pass", "", |_spec| (true, "ok".to_string())));
        controller.add_rule(Rule::new("fail", "", |_spec| (false, "bad".to_string())));

        let spec = MediaSpec::new();
        let results = controller.run("", &spec);

        assert!(!controller.all_passed(&results));

        // All pass case
        let mut controller2 = Controller::new();
        controller2.add_rule(Rule::new("pass1", "", |_spec| (true, "ok".to_string())));
        let results2 = controller2.run("", &spec);
        assert!(controller2.all_passed(&results2));
    }

    #[test]
    fn is_production_ready_returns_correct_result() {
        assert!(is_production_ready(true, &[]));
        assert!(!is_production_ready(true, &["issue".to_string()]));
        assert!(!is_production_ready(false, &[]));
        assert!(!is_production_ready(false, &["issue".to_string()]));
    }

    #[test]
    fn format_issues_joins_with_semicolon() {
        let issues = vec!["issue1".to_string(), "issue2".to_string()];
        assert_eq!(format_issues(&issues), "issue1; issue2");
    }
}
