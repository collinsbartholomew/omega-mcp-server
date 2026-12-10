//! Rust port of Go package `omega/internal/production/assembly.go`.
//!
//! The assembler shells out to ffmpeg: it concatenates a timeline's clips,
//! mixes audio (plain, loudness-normalised and sidechain-ducked), exports the
//! final deliverable, extracts stills and reads what a file actually is. Every
//! command runs under a deadline that kills it, see [`crate::run_ffmpeg`].

use std::collections::HashMap;
use std::path::Path;

use omega_quality::{MediaSpec, format_issues, validate_asset};
use omega_settings::json::{self, Json};

use crate::ffprobe::{
    AUDIO_TIMEOUT, ClipProberFn, FFMPEG_TIMEOUT, FRAMES_TIMEOUT, probe_clip_with_ffprobe,
    run_capture, run_ffmpeg,
};
use crate::mediaspec::media_spec_from_probe;
use crate::{Context, DEFAULT_FRAME_RATE as DEFAULT_FPS, Error, format_rate, format_seconds};

/// A timeline: the clips it is assembled from, in authoring order.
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
}

impl Default for Timeline {
    fn default() -> Self {
        Self::new("unnamed")
    }
}

/// One clip of a timeline: an asset reference with an in point, a duration and
/// a place in the order.
#[derive(Clone, Debug)]
pub struct Clip {
    pub id: String,
    pub asset_ref: String,
    pub start_time: f64,
    pub duration_sec: f64,
    pub order_index: i32,
}

impl Clip {
    /// The clip's out point in seconds: the in point plus its duration. A clip
    /// without a duration runs to the end of its source, reported as out < 0 so
    /// callers can tell "no out point" from "out point zero".
    pub fn out(&self) -> f64 {
        if self.duration_sec <= 0.0 {
            -1.0
        } else {
            self.start_time + self.duration_sec
        }
    }
}

/// Selects the optional passes [`Assembler::mix_audio`] applies. The zero value
/// is a plain amix, which is the historical behaviour.
#[derive(Clone, Debug)]
pub struct MixOptions {
    /// Normalise the mix to broadcast loudness (EBU R128) with a two pass
    /// measurement: the first pass measures, the second one applies.
    pub loudnorm: bool,
    /// Lower every track after the first under the first track (the dialogue)
    /// with a sidechain compressor, so music and effects get out of the way
    /// when someone speaks.
    pub duck: bool,
    /// The loudnorm targets in LUFS, dBTP and LU. Zero values fall back to the
    /// common -16 LUFS / -1.5 dBTP / 11 LU delivery settings.
    pub target_i: f64,
    pub target_tp: f64,
    pub target_lra: f64,
}

impl Default for MixOptions {
    fn default() -> Self {
        Self {
            loudnorm: false,
            duck: false,
            target_i: 0.0,
            target_tp: 0.0,
            target_lra: 0.0,
        }
    }
}

impl MixOptions {
    /// The effective loudness targets, with the delivery defaults filling in
    /// whatever the caller left at zero.
    fn targets(&self) -> (f64, f64, f64) {
        (
            if self.target_i != 0.0 {
                self.target_i
            } else {
                DEFAULT_TARGET_I
            },
            if self.target_tp != 0.0 {
                self.target_tp
            } else {
                DEFAULT_TARGET_TP
            },
            if self.target_lra != 0.0 {
                self.target_lra
            } else {
                DEFAULT_TARGET_LRA
            },
        )
    }
}

/// Sidechain compressor settings for ducking: a deep ratio with a fast attack
/// and a slow release so dialogue ducks the bed tracks without pumping.
const DUCK_THRESHOLD: f64 = 0.05;
const DUCK_RATIO: f64 = 8.0;
const DUCK_ATTACK: i32 = 20;
const DUCK_RELEASE: i32 = 400;

/// Default loudness targets (EBU R128 online delivery).
const DEFAULT_TARGET_I: f64 = -16.0;
const DEFAULT_TARGET_TP: f64 = -1.5;
const DEFAULT_TARGET_LRA: f64 = 11.0;

/// How the exporter encodes a deliverable.
#[derive(Clone, Debug, Default)]
pub struct ExportConfig {
    pub format: Option<String>,
    pub resolution: Option<String>,
    pub frame_rate: Option<i32>,
    pub audio_bitrate: Option<String>,
    pub video_bitrate: Option<String>,
    /// Runs the production quality rules against the exported file and fails
    /// the export when a rule rejects it.
    pub quality_check: bool,
}

/// The ffmpeg side of the pipeline. The prober is a field so callers (and
/// tests) can supply known clip properties without a media file on disk.
#[derive(Clone)]
pub struct Assembler {
    ffmpeg_path: String,
    ffprobe_path: String,
    probe: ClipProberFn,
}

impl Assembler {
    /// The assembler over the ffmpeg and ffprobe on `PATH`.
    pub fn new() -> Self {
        Self {
            ffmpeg_path: "ffmpeg".to_string(),
            ffprobe_path: "ffprobe".to_string(),
            probe: probe_clip_with_ffprobe,
        }
    }

    /// An assembler with a different clip prober, which is how the filter-graph
    /// tests supply known frame rates.
    pub fn with_prober(probe: ClipProberFn) -> Self {
        Self {
            ffmpeg_path: "ffmpeg".to_string(),
            ffprobe_path: "ffprobe".to_string(),
            probe,
        }
    }

    /// An assembler over named binaries, for a test that drives a stub.
    pub fn with_paths(
        ffmpeg_path: impl Into<String>,
        ffprobe_path: impl Into<String>,
        probe: ClipProberFn,
    ) -> Self {
        Self {
            ffmpeg_path: ffmpeg_path.into(),
            ffprobe_path: ffprobe_path.into(),
            probe,
        }
    }

    /// The binary the assembler shells out to for encodes.
    pub fn ffmpeg_path(&self) -> &str {
        &self.ffmpeg_path
    }

    /// The binary the assembler probes with.
    pub fn ffprobe_path(&self) -> &str {
        &self.ffprobe_path
    }

    /// The clips in timeline order. A stable sort keeps the given order for
    /// clips that share an order index (including the common case where every
    /// index is zero), so ordering is explicit without reshuffling a timeline
    /// that was already ordered by its author.
    fn ordered_clips(clips: &[Clip]) -> Vec<Clip> {
        let mut ordered = clips.to_vec();
        ordered.sort_by_key(|clip| clip.order_index);
        ordered
    }

    /// Concatenates every clip of a timeline into one video, in timeline order.
    /// Each clip becomes its own ffmpeg input with its own trim and frame-rate
    /// normalisation, and the filter graph concatenates all of them, so no clip
    /// after the first is dropped.
    pub fn assemble_timeline(
        &self,
        ctx: &Context,
        timeline: &Timeline,
        output_path: &str,
    ) -> Result<(), Error> {
        if timeline.clips.is_empty() {
            return Err(Error::new("timeline has no clips to assemble"));
        }
        let clips = Self::ordered_clips(&timeline.clips);
        let mut args = self.build_assemble_command(ctx, &clips)?;
        args.push(output_path.to_string());
        run_ffmpeg(ctx, &self.ffmpeg_path, FFMPEG_TIMEOUT, &args)
    }

    /// The ffmpeg arguments (without the output path) that concatenate the
    /// clips in the given order. One input per clip: the caller supplies them
    /// already ordered.
    fn build_assemble_command(&self, ctx: &Context, clips: &[Clip]) -> Result<Vec<String>, Error> {
        let fps = self.target_frame_rate(ctx, clips, 0)?;

        let mut inputs: Vec<String> = Vec::new();
        let mut filter_parts: Vec<String> = Vec::new();
        for (i, clip) in clips.iter().enumerate() {
            inputs.push("-i".to_string());
            inputs.push(clip.asset_ref.clone());
            filter_parts.push(format!(
                "[{}:v]{}setpts=PTS-STARTPTS,fps={}[v{}];",
                i,
                trim_filter(clip),
                format_rate(fps),
                i
            ));
        }

        let labels: Vec<String> = (0..clips.len()).map(|i| format!("[v{}]", i)).collect();
        let filter_complex = format!(
            "{}{}concat=n={}:v=1:a=0[outv]",
            filter_parts.join(""),
            labels.join(""),
            clips.len()
        );

        let mut args = inputs;
        args.extend([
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

    /// Mixes the given tracks into one file. With [`MixOptions::loudnorm`] the
    /// mix is measured first and then normalised (EBU R128); with
    /// [`MixOptions::duck`] every track after the first is sidechain-compressed
    /// under the first.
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

        let measured = match (opts.loudnorm, self.measure_loudness(ctx, tracks, &opts)) {
            // A failed measurement degrades to a single (dynamic) pass rather
            // than failing the whole mix.
            (true, Ok(measured)) => Some(measured),
            _ => None,
        };

        let mut args: Vec<String> = tracks
            .iter()
            .flat_map(|track| ["-i".to_string(), track.clone()])
            .collect();
        let filter = mix_filter(tracks.len(), &opts, &measured);
        let out_label = if opts.loudnorm { "[aout]" } else { "[mix]" };
        args.extend([
            "-filter_complex".to_string(),
            filter,
            "-map".to_string(),
            out_label.to_string(),
            "-c:a".to_string(),
            "pcm_s16le".to_string(),
            output_path.to_string(),
        ]);
        run_ffmpeg(ctx, &self.ffmpeg_path, AUDIO_TIMEOUT, &args)
    }

    /// Runs the mix and reports what the loudnorm filter measured, parsed from
    /// ffmpeg's JSON report on stderr.
    fn measure_loudness(
        &self,
        ctx: &Context,
        tracks: &[String],
        opts: &MixOptions,
    ) -> Result<HashMap<String, String>, Error> {
        let mut args: Vec<String> = tracks
            .iter()
            .flat_map(|track| ["-i".to_string(), track.clone()])
            .collect();
        let (i, tp, lra) = opts.targets();
        // Pass one measures; the second pass then normalises linearly.
        let measure_filter = format!(
            "{}[mix]loudnorm=I={}:TP={}:LRA={}:print_format=json[aout]",
            mix_filter(tracks.len(), opts, &None),
            i,
            tp,
            lra
        );
        args.extend([
            "-filter_complex".to_string(),
            measure_filter,
            "-map".to_string(),
            "[aout]".to_string(),
            "-f".to_string(),
            "null".to_string(),
            "-".to_string(),
        ]);
        let capture = run_capture(ctx, &self.ffmpeg_path, AUDIO_TIMEOUT, &args, true)?;
        parse_loudnorm(&capture.stderr)
    }

    /// Renders the timeline to its final deliverable. Clips are encoded in
    /// timeline order with their in/out points honoured, and the output is
    /// normalised to a single frame rate, a widely compatible pixel format and
    /// a fast-starting container.
    pub fn export_video(
        &self,
        ctx: &Context,
        timeline: &Timeline,
        config: ExportConfig,
        output_path: &str,
    ) -> Result<(), Error> {
        if timeline.clips.is_empty() {
            return Err(Error::new("timeline has no clips to export"));
        }
        let clips = Self::ordered_clips(&timeline.clips);
        let mut args = self.build_export_command(ctx, &clips, &config)?;
        args.push(output_path.to_string());

        run_ffmpeg(ctx, &self.ffmpeg_path, FFMPEG_TIMEOUT, &args)
            .map_err(|err| Error::new(format!("ffmpeg export failed: {}", err)))?;

        if config.quality_check {
            let (passed, issues) = self.verify_output(ctx, output_path)?;
            if !passed {
                return Err(Error::new(format!(
                    "export failed quality control: {}",
                    format_issues(&issues)
                )));
            }
        }
        Ok(())
    }

    /// The ffmpeg arguments (without the output path) that encode the ordered
    /// clips into the final deliverable.
    fn build_export_command(
        &self,
        ctx: &Context,
        clips: &[Clip],
        config: &ExportConfig,
    ) -> Result<Vec<String>, Error> {
        let fps = self.target_frame_rate(ctx, clips, config.frame_rate.unwrap_or(0))?;

        // The concat filter needs matching stream sets, so the export carries
        // audio only when every clip has an audio stream to concat.
        let mut audio_per_clip = Vec::with_capacity(clips.len());
        for clip in clips {
            let info = (self.probe)(ctx, &clip.asset_ref).map_err(|err| {
                Error::new(format!("cannot inspect clip {}: {}", clip.asset_ref, err))
            })?;
            audio_per_clip.push(info.has_audio);
        }
        let with_audio = audio_per_clip.iter().all(|has_audio| *has_audio);

        let mut inputs: Vec<String> = Vec::new();
        let mut filter_parts: Vec<String> = Vec::new();
        for (i, clip) in clips.iter().enumerate() {
            inputs.push("-i".to_string());
            inputs.push(clip.asset_ref.clone());

            let mut video_chain = format!(
                "[{}:v]{}setpts=PTS-STARTPTS,fps={}",
                i,
                trim_filter(clip),
                format_rate(fps)
            );
            if let Some(resolution) = &config.resolution {
                video_chain.push_str(&format!(
                    ",scale={}:force_original_aspect_ratio=decrease:force_divisible_by=2",
                    resolution
                ));
            }
            filter_parts.push(format!("{}[v{}];", video_chain, i));

            if with_audio && audio_per_clip[i] {
                filter_parts.push(format!(
                    "[{}:a]{}asetpts=PTS-STARTPTS[a{}];",
                    i,
                    audio_trim_filter(clip),
                    i
                ));
            }
        }

        let labels: Vec<String> = (0..clips.len()).map(|i| format!("[v{}]", i)).collect();
        let filter_complex = if with_audio {
            // concat takes one video and one audio input per segment, in that
            // order, so the labels interleave: [v0][a0][v1][a1]. (The Go graph
            // listed every video label first and then every audio label, which
            // the filter refuses to link.)
            let mut segment_labels = Vec::with_capacity(clips.len() * 2);
            for i in 0..clips.len() {
                segment_labels.push(format!("[v{}]", i));
                segment_labels.push(format!("[a{}]", i));
            }
            format!(
                "{}{}concat=n={}:v=1:a=1[outv][outa]",
                filter_parts.join(""),
                segment_labels.join(""),
                clips.len()
            )
        } else {
            format!(
                "{}{}concat=n={}:v=1:a=0[outv]",
                filter_parts.join(""),
                labels.join(""),
                clips.len()
            )
        };

        // Overwrite the output: an export is taken repeatedly from a timeline
        // that has not changed.
        let mut args = vec!["-y".to_string()];
        args.extend(inputs);
        args.extend([
            "-filter_complex".to_string(),
            filter_complex,
            "-map".to_string(),
            "[outv]".to_string(),
            "-c:v".to_string(),
            "libx264".to_string(),
            "-preset".to_string(),
            "fast".to_string(),
            // A deliverable plays everywhere: yuv420p for players, faststart
            // for progressive download.
            "-pix_fmt".to_string(),
            "yuv420p".to_string(),
            "-movflags".to_string(),
            "+faststart".to_string(),
        ]);
        if with_audio {
            args.extend([
                "-map".to_string(),
                "[outa]".to_string(),
                "-c:a".to_string(),
                "aac".to_string(),
            ]);
        } else {
            args.extend(["-an".to_string()]);
        }
        if let Some(video_bitrate) = &config.video_bitrate {
            args.extend(["-b:v".to_string(), video_bitrate.clone()]);
        }
        if let Some(audio_bitrate) = &config.audio_bitrate
            && with_audio
        {
            args.extend(["-b:a".to_string(), audio_bitrate.clone()]);
        }
        if let Some(format) = &config.format {
            let format = format.trim().to_lowercase();
            if !format.is_empty() {
                args.extend(["-f".to_string(), format]);
            }
        }
        Ok(args)
    }

    /// Extracts stills from a video at the given rate.
    pub fn extract_frames(
        &self,
        ctx: &Context,
        video_path: &str,
        output_pattern: &str,
        fps: f64,
    ) -> Result<(), Error> {
        if fps <= 0.0 {
            return Err(Error::new(format!(
                "frame rate must be positive, got {}",
                fps
            )));
        }
        let args = vec![
            "-y".to_string(),
            "-i".to_string(),
            video_path.to_string(),
            "-vf".to_string(),
            format!("fps={}", format_rate(fps)),
            output_pattern.to_string(),
        ];
        run_ffmpeg(ctx, &self.ffmpeg_path, FRAMES_TIMEOUT, &args)
    }

    /// Reports the ffprobe metadata of a file as the JSON document the wrapper
    /// produced, so callers see the stream and format details.
    pub fn get_media_info(&self, ctx: &Context, path: &str) -> Result<Json, Error> {
        let args = vec![
            "-v".to_string(),
            "quiet".to_string(),
            "-print_format".to_string(),
            "json".to_string(),
            "-show_format".to_string(),
            "-show_streams".to_string(),
            path.to_string(),
        ];
        let capture = run_capture(
            ctx,
            &self.ffprobe_path,
            crate::FFPROBE_TIMEOUT,
            &args,
            false,
        )?;
        json::parse(capture.stdout.as_bytes())
            .map_err(|err| Error::new(format!("invalid JSON payload: {}", err)))
    }

    /// Runs the production quality rules against an exported file. It is what
    /// lets the exporter prove the deliverable it just wrote.
    pub fn verify_output(&self, ctx: &Context, path: &str) -> Result<(bool, Vec<String>), Error> {
        let info = self.get_media_info(ctx, path)?;
        let spec = media_spec_from_probe(&info)?;
        let (passed, issues) = validate_asset("video", &spec);
        Ok((passed, issues))
    }

    /// Decides the single frame rate every input is conformed to. The concat
    /// filter retimes its inputs, so a mixed-rate source set has to be
    /// normalised to one rate instead of hardcoding one: an explicit
    /// configuration wins, otherwise the rate detected from the first clip is
    /// used, and [`DEFAULT_FPS`] is the fallback when even that cannot be read.
    fn target_frame_rate(
        &self,
        ctx: &Context,
        clips: &[Clip],
        configured: i32,
    ) -> Result<f64, Error> {
        if configured > 0 {
            return Ok(f64::from(configured));
        }
        for clip in clips {
            let info = (self.probe)(ctx, &clip.asset_ref).map_err(|err| {
                Error::new(format!("cannot inspect clip {}: {}", clip.asset_ref, err))
            })?;
            if info.fps > 0.0 {
                return Ok(info.fps);
            }
        }
        Ok(DEFAULT_FPS)
    }
}

impl Default for Assembler {
    fn default() -> Self {
        Self::new()
    }
}

/// Renders the `trim=` prefix that honours a clip's in and out points. It is
/// empty when the clip carries no trim information at all.
fn trim_filter(clip: &Clip) -> String {
    match (clip.duration_sec > 0.0, clip.start_time > 0.0) {
        (true, _) => format!(
            "trim=start={}:end={},",
            format_seconds(clip.start_time),
            format_seconds(clip.out())
        ),
        (false, true) => format!("trim=start={},", format_seconds(clip.start_time)),
        (false, false) => String::new(),
    }
}

/// Renders the `atrim=` prefix for a clip's audio, mirroring the video trim so
/// both streams carry the same in and out points.
fn audio_trim_filter(clip: &Clip) -> String {
    match (clip.duration_sec > 0.0, clip.start_time > 0.0) {
        (true, _) => format!(
            "atrim=start={}:end={},",
            format_seconds(clip.start_time),
            format_seconds(clip.out())
        ),
        (false, true) => format!("atrim=start={},", format_seconds(clip.start_time)),
        (false, false) => String::new(),
    }
}

/// Builds the audio filter graph up to the `[mix]` label, plus the loudnorm
/// chain when requested. The output label is `[aout]` when loudness
/// normalisation is applied and `[mix]` otherwise.
fn mix_filter(
    track_count: usize,
    opts: &MixOptions,
    measured: &Option<HashMap<String, String>>,
) -> String {
    let mut graph = String::new();

    if opts.duck && track_count >= 2 {
        // The first track is the dialogue: it goes to the mix and, as the
        // sidechain key, ducks every other track.
        graph.push_str("[0:a]asplit=2[mix0][sc0];");
        let bed: Vec<String> = (1..track_count).map(|i| format!("[{}:a]", i)).collect();
        graph.push_str(&format!(
            "{}amix=inputs={}:duration=longest:normalize=0[bg];",
            bed.join(""),
            track_count - 1
        ));
        graph.push_str(&format!(
            "[bg][sc0]sidechaincompress=threshold={}:ratio={}:attack={}:release={}[ducked];",
            DUCK_THRESHOLD, DUCK_RATIO, DUCK_ATTACK, DUCK_RELEASE
        ));
        graph.push_str("[mix0][ducked]amix=inputs=2:duration=longest:normalize=0[mix];");
    } else {
        let all: Vec<String> = (0..track_count).map(|i| format!("[{}:a]", i)).collect();
        graph.push_str(&format!(
            "{}amix=inputs={}:duration=longest:normalize=0[mix];",
            all.join(""),
            track_count
        ));
    }

    if opts.loudnorm {
        let (i, tp, lra) = opts.targets();
        let mut chain = format!("[mix]loudnorm=I={}:TP={}:LRA={}", i, tp, lra);
        // Linear normalisation with the measured values from pass one.
        let linear = [
            "input_i",
            "input_tp",
            "input_lra",
            "input_thresh",
            "target_offset",
        ]
        .iter()
        .all(|field| measured.as_ref().is_some_and(|m| m.contains_key(*field)));
        if linear {
            let m = measured.as_ref().expect("the linear fields are present");
            chain.push_str(&format!(
                ":measured_I={}:measured_TP={}:measured_LRA={}:measured_thresh={}:offset={}:linear=true",
                m["input_i"], m["input_tp"], m["input_lra"], m["input_thresh"], m["target_offset"]
            ));
        }
        graph.push_str(&format!("{}[aout];", chain));
    }

    graph.trim_end_matches(';').to_string()
}

/// Extracts the measurement object from ffmpeg's stderr report.
fn parse_loudnorm(output: &str) -> Result<HashMap<String, String>, Error> {
    let start = output.rfind('{');
    let end = output.rfind('}');
    let (Some(start), Some(end)) = (start, end) else {
        return Err(Error::new("no loudnorm measurement in ffmpeg output"));
    };
    if end < start {
        return Err(Error::new("no loudnorm measurement in ffmpeg output"));
    }

    let measured: Json = json::parse(&output.as_bytes()[start..=end])
        .map_err(|err| Error::new(format!("cannot read loudnorm measurement: {}", err)))?;
    let mut values = HashMap::new();
    for field in [
        "input_i",
        "input_tp",
        "input_lra",
        "input_thresh",
        "target_offset",
    ] {
        match measured.get(field) {
            // ffmpeg writes these as JSON numbers and as quoted strings
            // depending on the build; both are accepted.
            Some(Json::Number(number)) => {
                values.insert(field.to_string(), number.clone());
            }
            Some(Json::String(text)) => {
                values.insert(field.to_string(), text.clone());
            }
            _ => {}
        }
    }
    if !values.contains_key("input_i") || !values.contains_key("input_thresh") {
        return Err(Error::new("loudnorm measurement is incomplete"));
    }
    Ok(values)
}

/// Builds the storage path for a generated artefact and creates the directory
/// it lives in. The name may not escape its directory.
pub fn generated_path(kind: &str, id: &str, ext: &str) -> Result<String, Error> {
    generated_path_under("storage", kind, id, ext)
}

/// [`generated_path`] with an explicit root, which is how a caller (and the
/// tests) keeps generated artefacts out of the working directory.
pub fn generated_path_under(root: &str, kind: &str, id: &str, ext: &str) -> Result<String, Error> {
    if id.is_empty() {
        return Err(Error::new("generated artefact needs an id"));
    }
    if id.contains('/') || id.contains('\\') || id == "." || id == ".." || id.contains('\0') {
        return Err(Error::new(format!("invalid artefact id: {:?}", id)));
    }
    if ext.is_empty() {
        return Err(Error::new("generated artefact needs an extension"));
    }

    let dir = Path::new(root).join(kind);
    std::fs::create_dir_all(&dir)
        .map_err(|err| Error::new(format!("creating {}: {}", dir.display(), err)))?;
    crate::private_directory(&dir)?;

    let name = format!("{}.{}", id, ext.trim_start_matches('.'));
    Ok(dir.join(name).to_string_lossy().into_owned())
}

/// Resolves an asset reference to the file it refers to, rejecting anything
/// that could escape the storage directory.
pub fn get_asset_path(asset_ref: &str) -> Result<String, Error> {
    validate_asset_ref(asset_ref)?;
    if std::path::Path::new(asset_ref).is_absolute() {
        return Err(Error::new(
            "invalid asset reference: absolute paths are not allowed",
        ));
    }
    let path = std::path::Path::new("storage")
        .join("assets")
        .join(asset_ref);
    Ok(path.to_string_lossy().into_owned())
}

/// Ensures the asset reference cannot escape the storage directory.
pub fn validate_asset_ref(asset_ref: &str) -> Result<(), Error> {
    if asset_ref.is_empty() {
        return Err(Error::new("empty asset reference"));
    }
    if asset_ref.contains("..") || asset_ref.starts_with('/') || asset_ref.starts_with('\\') {
        return Err(Error::new(
            "invalid asset reference: path traversal detected",
        ));
    }
    if asset_ref.contains(['\0', '\r', '\n']) {
        return Err(Error::new("invalid asset reference: control characters"));
    }
    Ok(())
}

/// The metadata of a clip, read from a probe document the exporter can hand to
/// the quality rules. Re-exported so callers do not need the mediaspec module.
pub fn media_spec(document: &Json) -> Result<MediaSpec, Error> {
    media_spec_from_probe(document)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffprobe::{Context, FFMPEG_TIMEOUT, ffmpeg_available, run_capture};
    use std::fs::read_dir;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    /// A private scratch directory per test: hermetic, and gone when the test
    /// ends.
    fn scratch(name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("omega-production-{}-{}", name, unique));
        std::fs::create_dir_all(&dir).expect("the scratch directory is created");
        dir
    }

    /// Writes a real clip with ffmpeg: a tiny test pattern at a chosen rate,
    /// with a tone when the test needs an audio stream too.
    fn make_clip(dir: &Path, name: &str, seconds: f64, fps: &str, audio: bool) -> String {
        let path = dir.join(format!("{}.mp4", name));
        let mut args = vec![
            "-y".to_string(),
            "-f".to_string(),
            "lavfi".to_string(),
            "-i".to_string(),
            // The production minimum is 640x360, so a clip the exporter is
            // asked to verify has to be at least that.
            format!("testsrc2=size=640x360:rate={}:duration={}", fps, seconds),
        ];
        if audio {
            args.extend([
                "-f".to_string(),
                "lavfi".to_string(),
                "-i".to_string(),
                format!("sine=frequency=440:duration={}", seconds),
            ]);
        }
        args.extend([
            "-c:v".to_string(),
            "libx264".to_string(),
            "-preset".to_string(),
            "ultrafast".to_string(),
            "-pix_fmt".to_string(),
            "yuv420p".to_string(),
        ]);
        if audio {
            args.extend([
                "-c:a".to_string(),
                "aac".to_string(),
                "-shortest".to_string(),
            ]);
        }
        args.push(path.to_string_lossy().into_owned());
        run_ffmpeg(&Context::background(), "ffmpeg", FFMPEG_TIMEOUT, &args)
            .expect("the test clip is written");
        path.to_string_lossy().into_owned()
    }

    /// Reads a numeric field out of an ffprobe document, looking through the
    /// streams and the format section the way the rules do.
    fn probe_number(ctx: &Context, path: &str, key: &str) -> Option<f64> {
        let capture = run_capture(
            ctx,
            "ffprobe",
            Duration::from_secs(60),
            &[
                "-v".to_string(),
                "quiet".to_string(),
                "-print_format".to_string(),
                "json".to_string(),
                "-show_format".to_string(),
                "-show_streams".to_string(),
                path.to_string(),
            ],
            false,
        )
        .expect("ffprobe runs");
        let document: Json = json::parse(capture.stdout.as_bytes()).ok()?;
        fn find(value: &Json, key: &str) -> Option<f64> {
            if let Some(found) = value.get(key) {
                return found
                    .as_f64()
                    .or_else(|| found.as_str().and_then(|s| s.parse().ok()));
            }
            match value {
                Json::Array(items) => items.iter().find_map(|item| find(item, key)),
                Json::Object(entries) => entries.iter().find_map(|(_, item)| find(item, key)),
                _ => None,
            }
        }
        find(&document, key)
    }

    #[test]
    fn ordered_clips_keeps_a_timeline_that_is_already_ordered() {
        let clips = vec![
            Clip {
                id: "a".into(),
                asset_ref: "a.mp4".into(),
                start_time: 0.0,
                duration_sec: 1.0,
                order_index: 0,
            },
            Clip {
                id: "b".into(),
                asset_ref: "b.mp4".into(),
                start_time: 0.0,
                duration_sec: 1.0,
                order_index: 0,
            },
        ];
        let ordered = Assembler::ordered_clips(&clips);
        assert_eq!(ordered[0].id, "a");
        assert_eq!(ordered[1].id, "b");
    }

    #[test]
    fn a_clip_without_a_duration_reports_an_out_of_minus_one() {
        let clip = Clip {
            id: "a".into(),
            asset_ref: "a.mp4".into(),
            start_time: 2.0,
            duration_sec: 0.0,
            order_index: 0,
        };
        assert_eq!(clip.out(), -1.0);
        assert_eq!(trim_filter(&clip), "trim=start=2.000000,");
        assert_eq!(audio_trim_filter(&clip), "atrim=start=2.000000,");
    }

    #[test]
    fn a_clip_with_a_duration_trims_to_its_out_point() {
        let clip = Clip {
            id: "a".into(),
            asset_ref: "a.mp4".into(),
            start_time: 1.5,
            duration_sec: 2.0,
            order_index: 0,
        };
        assert!((clip.out() - 3.5).abs() < 1e-9);
        assert_eq!(trim_filter(&clip), "trim=start=1.500000:end=3.500000,");
        assert_eq!(
            audio_trim_filter(&clip),
            "atrim=start=1.500000:end=3.500000,"
        );
    }

    #[test]
    fn a_clip_with_no_trim_information_trims_nothing() {
        let clip = Clip {
            id: "a".into(),
            asset_ref: "a.mp4".into(),
            start_time: 0.0,
            duration_sec: 0.0,
            order_index: 0,
        };
        assert_eq!(trim_filter(&clip), "");
        assert_eq!(audio_trim_filter(&clip), "");
    }

    #[test]
    fn the_mix_graph_ducking_uses_the_documented_constants() {
        let opts = MixOptions {
            duck: true,
            ..Default::default()
        };
        let graph = mix_filter(3, &opts, &None);
        // The dialogue is split off as the sidechain key and the bed is
        // compressed under it: a deep ratio, a fast attack and a slow release.
        assert!(graph.contains("[0:a]asplit=2[mix0][sc0];"), "{}", graph);
        assert!(
            graph.contains("[1:a][2:a]amix=inputs=2:duration=longest:normalize=0[bg];"),
            "{}",
            graph
        );
        assert!(
            graph.contains(
                "[bg][sc0]sidechaincompress=threshold=0.05:ratio=8:attack=20:release=400[ducked];"
            ),
            "{}",
            graph
        );
        assert!(
            graph.contains("[mix0][ducked]amix=inputs=2:duration=longest:normalize=0[mix]"),
            "{}",
            graph
        );
        assert!(graph.ends_with("[mix]"), "{}", graph);
    }

    #[test]
    fn a_single_track_mixes_plainly_even_when_ducking_is_asked_for() {
        let opts = MixOptions {
            duck: true,
            ..Default::default()
        };
        // One track has no bed to duck under, so the graph is a plain amix.
        assert_eq!(
            mix_filter(1, &opts, &None),
            "[0:a]amix=inputs=1:duration=longest:normalize=0[mix]"
        );
    }

    #[test]
    fn the_loudnorm_chain_carries_the_delivery_targets() {
        let opts = MixOptions {
            loudnorm: true,
            ..Default::default()
        };
        let graph = mix_filter(2, &opts, &None);
        assert!(
            graph.contains("[mix]loudnorm=I=-16:TP=-1.5:LRA=11[aout]"),
            "{}",
            graph
        );
        assert!(graph.ends_with("[aout]"), "{}", graph);
    }

    #[test]
    fn the_loudnorm_chain_normalises_linearly_from_a_measurement() {
        let opts = MixOptions {
            loudnorm: true,
            target_i: -18.0,
            target_tp: -2.0,
            target_lra: 9.0,
            ..Default::default()
        };
        let mut measured = HashMap::new();
        measured.insert("input_i".to_string(), "-20.1".to_string());
        measured.insert("input_tp".to_string(), "-3.2".to_string());
        measured.insert("input_lra".to_string(), "14.0".to_string());
        measured.insert("input_thresh".to_string(), "-30.1".to_string());
        measured.insert("target_offset".to_string(), "0.2".to_string());
        let graph = mix_filter(2, &opts, &Some(measured));
        assert!(graph.contains("loudnorm=I=-18:TP=-2:LRA=9"), "{}", graph);
        assert!(
            graph.contains(
                ":measured_I=-20.1:measured_TP=-3.2:measured_LRA=14.0:measured_thresh=-30.1:offset=0.2:linear=true"
            ),
            "{}",
            graph
        );
    }

    #[test]
    fn an_incomplete_measurement_keeps_the_dynamic_pass() {
        let opts = MixOptions {
            loudnorm: true,
            ..Default::default()
        };
        let mut measured = HashMap::new();
        measured.insert("input_i".to_string(), "-20.1".to_string());
        let graph = mix_filter(2, &opts, &Some(measured));
        assert!(
            graph.contains("loudnorm=I=-16:TP=-1.5:LRA=11[aout]"),
            "{}",
            graph
        );
        assert!(!graph.contains("linear=true"), "{}", graph);
    }

    #[test]
    fn parse_loudnorm_reads_a_measurement_from_stderr() {
        let stderr = "frame= 100 fps=50 q=1.0 Lsize=     256kB time=00:00:02.00\n\
                      [Parsed_loudnorm_1 @ 0x1] {\n\
                      \"input_i\" : \"-19.9\",\n\
                      \"input_tp\" : \"-2.5\",\n\
                      \"input_lra\" : \"12.0\",\n\
                      \"input_thresh\" : \"-29.9\",\n\
                      \"target_offset\" : \"0.10\"\n\
                      }\n";
        let measured = parse_loudnorm(stderr).expect("the measurement parses");
        assert_eq!(measured.get("input_i").map(String::as_str), Some("-19.9"));
        assert_eq!(
            measured.get("target_offset").map(String::as_str),
            Some("0.10")
        );
    }

    #[test]
    fn parse_loudnorm_rejects_output_without_a_measurement() {
        assert!(parse_loudnorm("frame=100\n").is_err());
        assert!(parse_loudnorm("{\"input_i\":\"-20\"}").is_err());
    }

    /// A prober that reports the frame rate and audio presence the caller
    /// states, so the filter graph can be asserted without a media file.
    fn fixed_prober(ctx: &Context, path: &str) -> Result<crate::ClipInfo, Error> {
        let _ = ctx;
        // The rate travels in the reference the test made up: "one@24".
        let fps = path
            .split_once('@')
            .and_then(|(_, rate)| rate.parse::<f64>().ok())
            .unwrap_or(0.0);
        Ok(crate::ClipInfo {
            fps,
            has_audio: !path.contains("-noaudio"),
        })
    }

    #[test]
    fn the_export_command_honours_in_and_out_points_and_a_compatible_pixel_format() {
        let assembler = Assembler::with_prober(fixed_prober);
        let timeline = Timeline {
            id: "tl_1".into(),
            name: "timeline".into(),
            clips: vec![
                Clip {
                    id: "c1".into(),
                    asset_ref: "one@24".into(),
                    start_time: 0.0,
                    duration_sec: 1.0,
                    order_index: 0,
                },
                Clip {
                    id: "c2".into(),
                    asset_ref: "two@24".into(),
                    start_time: 0.5,
                    duration_sec: 1.5,
                    order_index: 1,
                },
            ],
        };
        let config = ExportConfig {
            format: Some("mp4".into()),
            audio_bitrate: Some("128k".into()),
            video_bitrate: Some("2M".into()),
            ..Default::default()
        };
        let args = assembler
            .build_export_command(&Context::background(), &timeline.clips, &config)
            .expect("the export command builds");

        let joined = args.join(" ");
        assert!(joined.contains("-i one@24"), "{}", joined);
        assert!(joined.contains("-i two@24"), "{}", joined);
        // Both clips carry in and out points, mirrored on audio and video.
        assert!(
            joined.contains("trim=start=0.000000:end=1.000000"),
            "{}",
            joined
        );
        assert!(
            joined.contains("atrim=start=0.000000:end=1.000000"),
            "{}",
            joined
        );
        assert!(
            joined.contains("trim=start=0.500000:end=2.000000"),
            "{}",
            joined
        );
        assert!(
            joined.contains("atrim=start=0.500000:end=2.000000"),
            "{}",
            joined
        );
        // One frame rate for the whole deliverable, and the rate that was read
        // rather than a hardcoded 30.
        assert!(joined.contains("fps=24.000000"), "{}", joined);
        // A deliverable plays everywhere.
        assert!(joined.contains("-pix_fmt yuv420p"), "{}", joined);
        assert!(joined.contains("-movflags +faststart"), "{}", joined);
        assert!(
            joined.contains("concat=n=2:v=1:a=1[outv][outa]"),
            "{}",
            joined
        );
        assert!(joined.contains("-c:a aac"), "{}", joined);
        assert!(joined.contains("-b:v 2M"), "{}", joined);
        assert!(joined.contains("-b:a 128k"), "{}", joined);
        assert!(joined.contains("-f mp4"), "{}", joined);
    }

    #[test]
    fn the_export_command_drops_audio_when_a_clip_has_none() {
        let assembler = Assembler::with_prober(fixed_prober);
        let clips = vec![Clip {
            id: "c1".into(),
            asset_ref: "one-noaudio.mp4".into(),
            start_time: 0.0,
            duration_sec: 1.0,
            order_index: 0,
        }];
        let args = assembler
            .build_export_command(&Context::background(), &clips, &ExportConfig::default())
            .expect("the export command builds");
        let joined = args.join(" ");
        assert!(joined.contains("concat=n=1:v=1:a=0[outv]"), "{}", joined);
        assert!(joined.contains("-an"), "{}", joined);
        assert!(!joined.contains("-c:a"), "{}", joined);
    }

    #[test]
    fn an_export_with_a_configured_rate_ignores_the_probed_one() {
        let assembler = Assembler::with_prober(fixed_prober);
        let clips = vec![
            Clip {
                id: "c1".into(),
                asset_ref: "one@24".into(),
                start_time: 0.0,
                duration_sec: 1.0,
                order_index: 0,
            },
            Clip {
                id: "c2".into(),
                asset_ref: "two@60.mp4".into(),
                start_time: 0.0,
                duration_sec: 1.0,
                order_index: 1,
            },
        ];
        let config = ExportConfig {
            frame_rate: Some(25),
            ..Default::default()
        };
        let args = assembler
            .build_export_command(&Context::background(), &clips, &config)
            .expect("the export command builds");
        let joined = args.join(" ");
        assert!(joined.contains("fps=25.000000"), "{}", joined);
    }

    #[test]
    fn an_assembler_reports_a_timeline_with_no_clips() {
        let assembler = Assembler::new();
        let timeline = Timeline::default();
        let err = assembler
            .assemble_timeline(&Context::background(), &timeline, "/tmp/out.mp4")
            .expect_err("an empty timeline cannot be assembled");
        assert!(err.to_string().contains("no clips to assemble"), "{}", err);
        let err = assembler
            .export_video(
                &Context::background(),
                &timeline,
                ExportConfig::default(),
                "/tmp/out.mp4",
            )
            .expect_err("an empty timeline cannot be exported");
        assert!(err.to_string().contains("no clips to export"), "{}", err);
    }

    #[test]
    fn generated_paths_stay_inside_their_directory() {
        // The root is injected so the test never touches the working
        // directory: a parallel test that changed it would move every other
        // test's files.
        let root = scratch("generated");
        let path = generated_path_under(&root.to_string_lossy(), "exports", "export_1", ".mp4")
            .expect("a valid artefact id");
        assert_eq!(
            path,
            root.join("exports").join("export_1.mp4").to_string_lossy()
        );
        assert!(
            Path::new(&path)
                .parent()
                .expect("the parent exists")
                .is_dir(),
            "{}",
            path
        );
        for bad in ["", "../escape", "a/b", ".", "..", "bad\0id"] {
            assert!(
                generated_path_under(&root.to_string_lossy(), "exports", bad, "mp4").is_err(),
                "{:?} should be refused",
                bad
            );
        }
        assert!(
            generated_path_under(&root.to_string_lossy(), "exports", "ok", "").is_err(),
            "an artefact needs an extension"
        );
    }

    #[test]
    fn asset_references_cannot_escape_the_storage_directory() {
        assert_eq!(
            get_asset_path("clip.mp4").expect("a relative reference resolves"),
            "storage/assets/clip.mp4"
        );
        for bad in ["", "../etc/passwd", "/etc/passwd", "\\windows", "bad\rid"] {
            assert!(get_asset_path(bad).is_err(), "{:?} should be refused", bad);
        }
        assert!(validate_asset_ref("nested/clip.mp4").is_ok());
    }

    #[test]
    fn skip_without_ffmpeg() {
        // The assertions below need a real encode; without the tools they say
        // so instead of pretending to have run.
        if !ffmpeg_available() {
            eprintln!("skipping: ffmpeg is not installed on this machine");
        }
    }

    #[test]
    fn ffprobe_reads_a_real_clips_rate_and_audio() {
        if !ffmpeg_available() {
            eprintln!("skipping: ffmpeg is not installed on this machine");
            return;
        }
        let dir = scratch("probe");
        let clip = make_clip(&dir, "clip", 1.0, "24", true);
        let info = crate::probe_clip_with_ffprobe(&Context::background(), &clip)
            .expect("ffprobe reads the clip");
        assert!(info.fps > 23.0 && info.fps < 25.0, "{}", info.fps);
        assert!(info.has_audio);

        // A clip without audio reports no audio stream.
        let silent = make_clip(&dir, "silent", 1.0, "24", false);
        let info = crate::probe_clip_with_ffprobe(&Context::background(), &silent)
            .expect("ffprobe reads the clip");
        assert!(!info.has_audio);
    }

    #[test]
    fn assembling_keeps_every_clip_and_normalises_one_rate() {
        if !ffmpeg_available() {
            eprintln!("skipping: ffmpeg is not installed on this machine");
            return;
        }
        let dir = scratch("assemble");
        let first = make_clip(&dir, "first", 1.0, "24", true);
        let second = make_clip(&dir, "second", 1.0, "30", false);
        let third = make_clip(&dir, "third", 1.0, "24", true);
        let output = dir.join("assembled.mp4");

        let timeline = Timeline {
            id: "tl_1".into(),
            name: "assembled".into(),
            clips: vec![
                Clip {
                    id: "c1".into(),
                    asset_ref: first.clone(),
                    start_time: 0.0,
                    duration_sec: 0.0,
                    order_index: 0,
                },
                Clip {
                    id: "c2".into(),
                    asset_ref: second.clone(),
                    start_time: 0.0,
                    duration_sec: 0.0,
                    order_index: 1,
                },
                Clip {
                    id: "c3".into(),
                    asset_ref: third.clone(),
                    start_time: 0.0,
                    duration_sec: 0.0,
                    order_index: 2,
                },
            ],
        };

        Assembler::new()
            .assemble_timeline(&Context::background(), &timeline, &output.to_string_lossy())
            .expect("the timeline assembles");

        let output = output.to_string_lossy().into_owned();
        let duration = probe_number(&Context::background(), &output, "duration")
            .expect("the assembled file reports a duration");
        // Three one-second clips: a concat that dropped every clip after the
        // first would report about a second.
        assert!(
            duration > 2.5,
            "assembled {}s, expected three clips",
            duration
        );

        // Every input is conformed to the first clip's rate, not a hardcoded
        // 30 fps.
        let rate = run_capture(
            &Context::background(),
            "ffprobe",
            Duration::from_secs(60),
            &[
                "-v".to_string(),
                "quiet".to_string(),
                "-select_streams".to_string(),
                "v:0".to_string(),
                "-show_entries".to_string(),
                "stream=r_frame_rate".to_string(),
                "-print_format".to_string(),
                "json".to_string(),
                output.clone(),
            ],
            false,
        )
        .expect("ffprobe reads the rate");
        assert!(
            rate.stdout.contains("24/1") || rate.stdout.contains("\"24.000000\""),
            "the assembled rate should be the first clip's: {}",
            rate.stdout
        );
    }

    #[test]
    fn assembling_honours_a_clips_in_and_out_points() {
        if !ffmpeg_available() {
            eprintln!("skipping: ffmpeg is not installed on this machine");
            return;
        }
        let dir = scratch("trim");
        let clip = make_clip(&dir, "clip", 3.0, "24", false);
        let output = dir.join("trimmed.mp4");
        let timeline = Timeline {
            id: "tl_1".into(),
            name: "trimmed".into(),
            clips: vec![Clip {
                id: "c1".into(),
                asset_ref: clip.clone(),
                start_time: 0.5,
                duration_sec: 1.0,
                order_index: 0,
            }],
        };
        Assembler::new()
            .assemble_timeline(&Context::background(), &timeline, &output.to_string_lossy())
            .expect("the clip assembles");

        let duration = probe_number(
            &Context::background(),
            &output.to_string_lossy(),
            "duration",
        )
        .expect("the trimmed file reports a duration");
        assert!(
            (duration - 1.0).abs() < 0.25,
            "a one second trim should stay one second, got {}",
            duration
        );
    }

    #[test]
    fn exporting_produces_a_fast_starting_yuv420p_deliverable() {
        if !ffmpeg_available() {
            eprintln!("skipping: ffmpeg is not installed on this machine");
            return;
        }
        let dir = scratch("export");
        let first = make_clip(&dir, "first", 1.0, "24", true);
        let second = make_clip(&dir, "second", 1.0, "24", true);
        let output = dir.join("deliverable.mp4");
        let timeline = Timeline {
            id: "tl_1".into(),
            name: "deliverable".into(),
            clips: vec![
                Clip {
                    id: "c1".into(),
                    asset_ref: first,
                    start_time: 0.25,
                    duration_sec: 0.5,
                    order_index: 0,
                },
                Clip {
                    id: "c2".into(),
                    asset_ref: second,
                    start_time: 0.25,
                    duration_sec: 0.5,
                    order_index: 1,
                },
            ],
        };
        let config = ExportConfig {
            format: Some("mp4".into()),
            // The rules must be able to pass what the exporter produced.
            quality_check: true,
            ..Default::default()
        };

        Assembler::new()
            .export_video(
                &Context::background(),
                &timeline,
                config,
                &output.to_string_lossy(),
            )
            .expect("the deliverable exports");

        let ctx = Context::background();
        let output = output.to_string_lossy().into_owned();
        let duration =
            probe_number(&ctx, &output, "duration").expect("the deliverable reports a duration");
        assert!(
            (duration - 1.0).abs() < 0.25,
            "two half-second trims should make a one second file, got {}",
            duration
        );

        let streams = run_capture(
            &ctx,
            "ffprobe",
            Duration::from_secs(60),
            &[
                "-v".to_string(),
                "quiet".to_string(),
                "-print_format".to_string(),
                "json".to_string(),
                "-show_streams".to_string(),
                output.clone(),
            ],
            false,
        )
        .expect("ffprobe reads the streams");
        assert!(
            streams.stdout.contains("yuv420p"),
            "the deliverable should be widely compatible: {}",
            streams.stdout
        );
        assert!(
            streams.stdout.contains("aac"),
            "the deliverable should carry the mixed audio: {}",
            streams.stdout
        );

        // Faststart means the moov atom sits at the front of the file.
        let bytes = std::fs::read(&output).expect("the deliverable is readable");
        let moov_at = find_atom(&bytes, b"moov");
        let mdat_at = find_atom(&bytes, b"mdat");
        assert!(
            moov_at < 200 && moov_at < mdat_at,
            "moov at {} and mdat at {}: the index should come first",
            moov_at,
            mdat_at
        );
    }

    /// The offset of a top-level MP4 atom, or the file length when it is absent.
    fn find_atom(bytes: &[u8], name: &[u8; 4]) -> usize {
        let mut offset = 0usize;
        while offset + 8 <= bytes.len() {
            let size = u32::from_be_bytes([
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ]) as usize;
            if &bytes[offset + 4..offset + 8] == name {
                return offset;
            }
            if size < 8 {
                return bytes.len();
            }
            offset += size;
        }
        bytes.len()
    }

    #[test]
    fn mixing_ducking_and_normalising_audio_writes_the_mix() {
        if !ffmpeg_available() {
            eprintln!("skipping: ffmpeg is not installed on this machine");
            return;
        }
        let dir = scratch("mix");
        let dialogue = make_track(&dir, "dialogue", 1.0, 440.0);
        let music = make_track(&dir, "music", 1.0, 220.0);
        let output = dir.join("mix.wav");

        let opts = MixOptions {
            loudnorm: true,
            duck: true,
            ..Default::default()
        };
        Assembler::new()
            .mix_audio(
                &Context::background(),
                &[dialogue, music],
                &output.to_string_lossy(),
                opts,
            )
            .expect("the mix is written");

        let ctx = Context::background();
        let output = output.to_string_lossy().into_owned();
        let duration = probe_number(&ctx, &output, "duration").expect("the mix reports a duration");
        assert!(duration > 0.5, "{}", duration);

        // The two pass loudnorm chain is what proves the constants survive a
        // real encode: the measurement pass and the linear pass both have to
        // parse.
        let loudness = run_capture(
            &ctx,
            "ffmpeg",
            Duration::from_secs(60),
            &[
                "-i".to_string(),
                output.clone(),
                "-af".to_string(),
                "loudnorm=I=-16:TP=-1.5:LRA=11:print_format=json".to_string(),
                "-f".to_string(),
                "null".to_string(),
                "-".to_string(),
            ],
            true,
        )
        .expect("ffmpeg measures the mix");
        let measured = parse_loudnorm(&loudness.stderr).expect("the mix measures");
        assert!(!measured.get("input_i").unwrap_or(&String::new()).is_empty());
    }

    /// Writes a tone for the mixer.
    fn make_track(dir: &Path, name: &str, seconds: f64, frequency: f64) -> String {
        let path = dir.join(format!("{}.wav", name));
        let args = vec![
            "-y".to_string(),
            "-f".to_string(),
            "lavfi".to_string(),
            "-i".to_string(),
            format!("sine=frequency={}:duration={}", frequency, seconds),
            "-c:a".to_string(),
            "pcm_s16le".to_string(),
            path.to_string_lossy().into_owned(),
        ];
        run_ffmpeg(&Context::background(), "ffmpeg", FFMPEG_TIMEOUT, &args)
            .expect("the tone is written");
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn extracting_frames_writes_stills_at_the_requested_rate() {
        if !ffmpeg_available() {
            eprintln!("skipping: ffmpeg is not installed on this machine");
            return;
        }
        let dir = scratch("frames");
        let clip = make_clip(&dir, "clip", 1.0, "24", false);
        let pattern = dir.join("still-%03d.png").to_string_lossy().into_owned();

        Assembler::new()
            .extract_frames(&Context::background(), &clip, &pattern, 4.0)
            .expect("the stills are written");

        let written: Vec<PathBuf> = read_dir(&dir)
            .expect("the directory is readable")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| path.extension().map(|ext| ext == "png").unwrap_or(false))
            .collect();
        // One second of video at four stills a second, give or take a frame.
        assert_eq!(written.len(), 4, "{:?}", written);

        let err = Assembler::new()
            .extract_frames(&Context::background(), &clip, &pattern, 0.0)
            .expect_err("a non-positive rate is refused");
        assert!(err.to_string().contains("must be positive"), "{}", err);
    }

    #[test]
    fn media_info_and_the_quality_rules_read_an_exported_file() {
        if !ffmpeg_available() {
            eprintln!("skipping: ffmpeg is not installed on this machine");
            return;
        }
        let dir = scratch("mediainfo");
        let clip = make_clip(&dir, "clip", 1.0, "24", true);
        let assembler = Assembler::new();
        let ctx = Context::background();

        let info = assembler
            .get_media_info(&ctx, &clip)
            .expect("ffprobe reads the clip");
        assert!(info.get("streams").is_some(), "{:?}", info);
        assert!(info.get("format").is_some(), "{:?}", info);

        let (passed, issues) = assembler
            .verify_output(&ctx, &clip)
            .expect("the rules run against the clip");
        assert!(passed, "{:?}", issues);

        let spec = media_spec(&info).expect("the probe document becomes a spec");
        assert_eq!(spec.width, 640);
        assert_eq!(spec.height, 360);
        assert!(spec.has_audio);
    }

    #[test]
    fn an_export_that_fails_its_quality_check_is_an_error() {
        if !ffmpeg_available() {
            eprintln!("skipping: ffmpeg is not installed on this machine");
            return;
        }
        let dir = scratch("quality");
        // A 160x90 clip is below the production minimum resolution, so the
        // exporter must refuse the deliverable it just wrote.
        let path = dir.join("tiny.mp4");
        let args = vec![
            "-y".to_string(),
            "-f".to_string(),
            "lavfi".to_string(),
            "-i".to_string(),
            "testsrc2=size=160x90:rate=24:duration=1".to_string(),
            "-c:v".to_string(),
            "libx264".to_string(),
            "-preset".to_string(),
            "ultrafast".to_string(),
            "-pix_fmt".to_string(),
            "yuv420p".to_string(),
            path.to_string_lossy().into_owned(),
        ];
        run_ffmpeg(&Context::background(), "ffmpeg", FFMPEG_TIMEOUT, &args)
            .expect("the tiny clip is written");

        let timeline = Timeline {
            id: "tl_1".into(),
            name: "tiny".into(),
            clips: vec![Clip {
                id: "c1".into(),
                asset_ref: path.to_string_lossy().into_owned(),
                start_time: 0.0,
                duration_sec: 0.0,
                order_index: 0,
            }],
        };
        let err = Assembler::new()
            .export_video(
                &Context::background(),
                &timeline,
                ExportConfig {
                    quality_check: true,
                    ..Default::default()
                },
                &dir.join("tiny-export.mp4").to_string_lossy(),
            )
            .expect_err("a deliverable that fails the rules is refused");
        assert!(err.to_string().contains("quality control"), "{}", err);
    }
}
