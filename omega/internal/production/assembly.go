package production

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"

	"omega/internal/quality"
)

type Assembler struct {
	ffmpegPath  string
	ffprobePath string
	// probe reports each clip's frame rate and whether it has audio. It is a
	// field so tests can supply known values without a media file.
	probe ClipProber
}

type Timeline struct {
	ID    string `json:"id"`
	Name  string `json:"name"`
	Clips []Clip `json:"clips"`
}

type Clip struct {
	ID          string  `json:"id"`
	AssetRef    string  `json:"asset_ref"`
	StartTime   float64 `json:"start_time"`
	DurationSec float64 `json:"duration_sec"`
	OrderIndex  int     `json:"order_index"`
}

// Out returns the clip's out point in seconds: the in point plus its duration.
// A clip without a duration runs to the end of its source, reported as out < 0
// so callers can tell "no out point" from "out point zero".
func (c Clip) Out() float64 {
	if c.DurationSec <= 0 {
		return -1
	}
	return c.StartTime + c.DurationSec
}

type ExportConfig struct {
	Format       string `json:"format,omitempty"`
	Resolution   string `json:"resolution,omitempty"`
	FrameRate    int    `json:"frame_rate,omitempty"`
	AudioBitrate string `json:"audio_bitrate,omitempty"`
	VideoBitrate string `json:"video_bitrate,omitempty"`
	// QualityCheck runs the production quality rules against the exported file
	// and fails the export when a rule rejects it.
	QualityCheck bool `json:"quality_check,omitempty"`
}

// MixOptions selects the optional passes MixAudio applies. The zero value is a
// plain amix, which is the historical behaviour.
type MixOptions struct {
	// Loudnorm normalises the mix to broadcast loudness (EBU R128) with a two
	// pass measurement: the first pass measures, the second one applies.
	Loudnorm bool
	// Duck lowers every track after the first under the first track (the
	// dialogue) with a sidechain compressor, so music and effects get out of
	// the way when someone speaks.
	Duck bool
	// TargetI / TargetTP / TargetLRA are the loudnorm targets in LUFS, dBTP
	// and LU. Zero values fall back to the common -16 LUFS / -1.5 dBTP / 11 LU
	// delivery settings.
	TargetI   float64
	TargetTP  float64
	TargetLRA float64
}

// Sidechain compressor settings for ducking: a deep ratio with a fast attack
// and a slow release so dialogue ducks the bed tracks without pumping.
const (
	duckThreshold = 0.05
	duckRatio     = 8.0
	duckAttack    = 20
	duckRelease   = 400
)

// Default loudness targets (EBU R128 online delivery).
const (
	defaultTargetI   = -16.0
	defaultTargetTP  = -1.5
	defaultTargetLRA = 11.0
)

func (o MixOptions) targets() (i, tp, lra float64) {
	i, tp, lra = defaultTargetI, defaultTargetTP, defaultTargetLRA
	if o.TargetI != 0 {
		i = o.TargetI
	}
	if o.TargetTP != 0 {
		tp = o.TargetTP
	}
	if o.TargetLRA != 0 {
		lra = o.TargetLRA
	}
	return i, tp, lra
}

func NewAssembler() *Assembler {
	return &Assembler{
		ffmpegPath:  "ffmpeg",
		ffprobePath: "ffprobe",
		probe:       probeClipWithFFprobe,
	}
}

// orderedClips returns the clips in timeline order. A stable sort keeps the
// given order for clips that share an order index (including the common case
// where every index is zero), so ordering is explicit without reshuffling a
// timeline that was already ordered by its author.
func orderedClips(clips []Clip) []Clip {
	ordered := make([]Clip, len(clips))
	copy(ordered, clips)
	sort.SliceStable(ordered, func(i, j int) bool {
		return ordered[i].OrderIndex < ordered[j].OrderIndex
	})
	return ordered
}

// AssembleTimeline concatenates every clip of a timeline into one video, in
// timeline order. Each clip becomes its own ffmpeg input with its own trim and
// frame-rate normalisation, and the filter graph concatenates all of them, so
// no clip after the first is dropped.
func (a *Assembler) AssembleTimeline(ctx context.Context, timeline *Timeline, outputPath string) error {
	if timeline == nil || len(timeline.Clips) == 0 {
		return fmt.Errorf("timeline has no clips to assemble")
	}
	clips := orderedClips(timeline.Clips)

	args, err := a.buildAssembleCommand(ctx, clips)
	if err != nil {
		return err
	}
	args = append(args, outputPath)
	return runFFmpeg(ctx, a.ffmpegPath, ffmpegTimeout, args)
}

// buildAssembleCommand returns the ffmpeg arguments (without the output path)
// that concatenate the clips in the given order. One input per clip: the caller
// supplies them already ordered.
func (a *Assembler) buildAssembleCommand(ctx context.Context, clips []Clip) ([]string, error) {
	fps, err := a.targetFrameRate(ctx, clips, 0)
	if err != nil {
		return nil, err
	}

	var inputs, filterParts []string
	for i, clip := range clips {
		inputs = append(inputs, "-i", clip.AssetRef)
		filterParts = append(filterParts, fmt.Sprintf("[%d:v]%ssetpts=PTS-STARTPTS,fps=%s[v%d];",
			i, trimFilter(clip), formatRate(fps), i))
	}

	var labels []string
	for i := range clips {
		labels = append(labels, fmt.Sprintf("[v%d]", i))
	}
	filterComplex := strings.Join(filterParts, "") +
		fmt.Sprintf("%sconcat=n=%d:v=1:a=0[outv]", strings.Join(labels, ""), len(clips))

	args := append(inputs,
		"-filter_complex", filterComplex,
		"-map", "[outv]",
		"-c:v", "libx264",
		"-preset", "fast",
		"-pix_fmt", "yuv420p",
		"-movflags", "+faststart",
	)
	return args, nil
}

// trimFilter renders the trim= prefix that honours a clip's in and out points.
// It returns "" when the clip carries no trim information at all.
func trimFilter(clip Clip) string {
	switch {
	case clip.DurationSec > 0:
		return fmt.Sprintf("trim=start=%s:end=%s,", formatSeconds(clip.StartTime), formatSeconds(clip.Out()))
	case clip.StartTime > 0:
		return fmt.Sprintf("trim=start=%s,", formatSeconds(clip.StartTime))
	default:
		return ""
	}
}

// MixAudio mixes the given tracks into one file. With MixOptions.Loudnorm the
// mix is measured first and then normalised (EBU R128); with MixOptions.Duck
// every track after the first is sidechain-compressed under the first.
func (a *Assembler) MixAudio(ctx context.Context, tracks []string, outputPath string, opts MixOptions) error {
	if len(tracks) == 0 {
		return fmt.Errorf("no audio tracks to mix")
	}

	var measured map[string]string
	if opts.Loudnorm {
		// Pass one: measure the mix so pass two can normalise linearly.
		m, err := a.measureLoudness(ctx, tracks, opts)
		if err != nil {
			// A failed measurement degrades to a single (dynamic) pass rather
			// than failing the whole mix.
			measured = nil
		} else {
			measured = m
		}
	}

	var inputs []string
	for _, track := range tracks {
		inputs = append(inputs, "-i", track)
	}

	filter := mixFilter(len(tracks), opts, measured)
	outLabel := "[mix]"
	if opts.Loudnorm {
		outLabel = "[aout]"
	}

	args := append(inputs,
		"-filter_complex", filter,
		"-map", outLabel,
		"-c:a", "pcm_s16le",
		outputPath,
	)
	return runFFmpeg(ctx, a.ffmpegPath, audioTimeout, args)
}

// measureLoudness runs the mix and reports what the loudnorm filter measured,
// parsed from ffmpeg's JSON report on stderr.
func (a *Assembler) measureLoudness(ctx context.Context, tracks []string, opts MixOptions) (map[string]string, error) {
	var inputs []string
	for _, track := range tracks {
		inputs = append(inputs, "-i", track)
	}
	i, tp, lra := opts.targets()
	measureFilter := fmt.Sprintf("%s[mix]loudnorm=I=%g:TP=%g:LRA=%g:print_format=json[aout]",
		mixFilter(len(tracks), opts, nil), i, tp, lra)

	args := append(inputs,
		"-filter_complex", measureFilter,
		"-map", "[aout]",
		"-f", "null",
		"-",
	)
	stderr, err := runCapture(ctx, a.ffmpegPath, audioTimeout, args, true)
	if err != nil {
		return nil, err
	}
	return parseLoudnorm(stderr)
}

// parseLoudnorm extracts the measurement object from ffmpeg's stderr report.
func parseLoudnorm(stderr string) (map[string]string, error) {
	start := strings.LastIndex(stderr, "{")
	end := strings.LastIndex(stderr, "}")
	if start < 0 || end < start {
		return nil, fmt.Errorf("no loudnorm measurement in ffmpeg output")
	}
	var measured map[string]string
	if err := json.Unmarshal([]byte(stderr[start:end+1]), &measured); err != nil {
		return nil, fmt.Errorf("cannot read loudnorm measurement: %w", err)
	}
	if measured["input_i"] == "" || measured["input_thresh"] == "" {
		return nil, fmt.Errorf("loudnorm measurement is incomplete")
	}
	return measured, nil
}

// mixFilter builds the audio filter graph up to the [mix] label, plus the
// loudnorm chain when requested. The output label is [aout] when loudness
// normalisation is applied and [mix] otherwise.
func mixFilter(trackCount int, opts MixOptions, measured map[string]string) string {
	var b strings.Builder

	if opts.Duck && trackCount >= 2 {
		// The first track is the dialogue: it goes to the mix and, as the
		// sidechain key, ducks every other track.
		b.WriteString("[0:a]asplit=2[mix0][sc0];")
		var bed []string
		for i := 1; i < trackCount; i++ {
			bed = append(bed, fmt.Sprintf("[%d:a]", i))
		}
		fmt.Fprintf(&b, "%samix=inputs=%d:duration=longest:normalize=0[bg];",
			strings.Join(bed, ""), trackCount-1)
		fmt.Fprintf(&b, "[bg][sc0]sidechaincompress=threshold=%g:ratio=%g:attack=%d:release=%d[ducked];",
			duckThreshold, duckRatio, duckAttack, duckRelease)
		b.WriteString("[mix0][ducked]amix=inputs=2:duration=longest:normalize=0[mix];")
	} else {
		var all []string
		for i := 0; i < trackCount; i++ {
			all = append(all, fmt.Sprintf("[%d:a]", i))
		}
		fmt.Fprintf(&b, "%samix=inputs=%d:duration=longest:normalize=0[mix];",
			strings.Join(all, ""), trackCount)
	}

	if opts.Loudnorm {
		i, tp, lra := opts.targets()
		chain := fmt.Sprintf("[mix]loudnorm=I=%g:TP=%g:LRA=%g", i, tp, lra)
		if len(measured) > 0 {
			// Linear normalisation with the measured values from pass one.
			chain += fmt.Sprintf(":measured_I=%s:measured_TP=%s:measured_LRA=%s:measured_thresh=%s:offset=%s:linear=true",
				measured["input_i"], measured["input_tp"], measured["input_lra"],
				measured["input_thresh"], measured["target_offset"])
		}
		b.WriteString(chain + "[aout];")
	}

	return strings.TrimSuffix(b.String(), ";")
}

// ExportVideo renders the timeline to its final deliverable. Clips are encoded
// in timeline order with their in/out points honoured, and the output is
// normalised to a single frame rate, a widely compatible pixel format and a
// fast-starting container.
func (a *Assembler) ExportVideo(ctx context.Context, timeline *Timeline, config ExportConfig, outputPath string) error {
	if timeline == nil || len(timeline.Clips) == 0 {
		return fmt.Errorf("timeline has no clips to export")
	}
	clips := orderedClips(timeline.Clips)

	args, err := a.buildExportCommand(ctx, clips, config)
	if err != nil {
		return err
	}

	if err := runFFmpeg(ctx, a.ffmpegPath, ffmpegTimeout, args); err != nil {
		return fmt.Errorf("ffmpeg export failed: %w", err)
	}

	if config.QualityCheck {
		passed, issues, err := a.VerifyOutput(ctx, outputPath)
		if err != nil {
			return fmt.Errorf("export finished but quality check could not run: %w", err)
		}
		if !passed {
			return fmt.Errorf("export failed quality control: %s", quality.FormatIssues(issues))
		}
	}
	return nil
}

// buildExportCommand returns the ffmpeg arguments (without the output path)
// that encode the ordered clips into the final deliverable.
func (a *Assembler) buildExportCommand(ctx context.Context, clips []Clip, config ExportConfig) ([]string, error) {
	fps, err := a.targetFrameRate(ctx, clips, config.FrameRate)
	if err != nil {
		return nil, err
	}

	// The concat filter needs matching stream sets, so the export carries audio
	// only when every clip has an audio stream to concat.
	audioPerClip := make([]bool, len(clips))
	for i, clip := range clips {
		info, err := a.probe(ctx, clip.AssetRef)
		if err != nil {
			return nil, fmt.Errorf("cannot inspect clip %s: %w", clip.AssetRef, err)
		}
		audioPerClip[i] = info.HasAudio
	}
	withAudio := true
	for _, hasAudio := range audioPerClip {
		if !hasAudio {
			withAudio = false
		}
	}

	var inputs, filterParts []string
	for i, clip := range clips {
		inputs = append(inputs, "-i", clip.AssetRef)
		videoChain := fmt.Sprintf("[%d:v]%ssetpts=PTS-STARTPTS,fps=%s", i, trimFilter(clip), formatRate(fps))
		if config.Resolution != "" {
			videoChain += fmt.Sprintf(",scale=%s:force_original_aspect_ratio=decrease:force_divisible_by=2", config.Resolution)
		}
		filterParts = append(filterParts, videoChain+fmt.Sprintf("[v%d];", i))
		if withAudio && audioPerClip[i] {
			filterParts = append(filterParts, fmt.Sprintf("[%d:a]%sasetpts=PTS-STARTPTS[a%d];", i, audioTrimFilter(clip), i))
		}
	}

	var labels []string
	for i := range clips {
		labels = append(labels, fmt.Sprintf("[v%d]", i))
	}
	var filterComplex string
	if withAudio {
		var audioLabels []string
		for i := range clips {
			audioLabels = append(audioLabels, fmt.Sprintf("[a%d]", i))
		}
		filterComplex = strings.Join(filterParts, "") +
			fmt.Sprintf("%s%sconcat=n=%d:v=1:a=1[outv][outa]",
				strings.Join(labels, ""), strings.Join(audioLabels, ""), len(clips))
	} else {
		filterComplex = strings.Join(filterParts, "") +
			fmt.Sprintf("%sconcat=n=%d:v=1:a=0[outv]", strings.Join(labels, ""), len(clips))
	}

	args := []string{"-y"} // Overwrite output
	args = append(args, inputs...)
	args = append(args,
		"-filter_complex", filterComplex,
		"-map", "[outv]",
		"-c:v", "libx264",
		"-preset", "fast",
		// A deliverable plays everywhere: yuv420p for players, faststart for
		// progressive download.
		"-pix_fmt", "yuv420p",
		"-movflags", "+faststart",
	)
	if withAudio {
		args = append(args, "-map", "[outa]", "-c:a", "aac")
	} else {
		args = append(args, "-an")
	}
	if config.VideoBitrate != "" {
		args = append(args, "-b:v", config.VideoBitrate)
	}
	if config.AudioBitrate != "" && withAudio {
		args = append(args, "-b:a", config.AudioBitrate)
	}
	if format := strings.ToLower(strings.TrimSpace(config.Format)); format != "" {
		args = append(args, "-f", format)
	}
	return args, nil
}

// audioTrimFilter renders the atrim= prefix for a clip's audio, mirroring the
// video trim so both streams carry the same in and out points.
func audioTrimFilter(clip Clip) string {
	switch {
	case clip.DurationSec > 0:
		return fmt.Sprintf("atrim=start=%s:end=%s,", formatSeconds(clip.StartTime), formatSeconds(clip.Out()))
	case clip.StartTime > 0:
		return fmt.Sprintf("atrim=start=%s,", formatSeconds(clip.StartTime))
	default:
		return ""
	}
}

// targetFrameRate decides the single frame rate every input is conformed to.
// The concat filter retimes its inputs, so a mixed-rate source set has to be
// normalised to one rate instead of hardcoding one: an explicit configuration
// wins, otherwise the rate detected from the first clip is used, and 30 fps is
// the fallback when even that cannot be read.
func (a *Assembler) targetFrameRate(ctx context.Context, clips []Clip, configured int) (float64, error) {
	if configured > 0 {
		return float64(configured), nil
	}
	for _, clip := range clips {
		info, err := a.probe(ctx, clip.AssetRef)
		if err != nil {
			return 0, fmt.Errorf("cannot inspect clip %s: %w", clip.AssetRef, err)
		}
		if info.FPS > 0 {
			return info.FPS, nil
		}
	}
	return defaultFrameRate, nil
}

// ExtractFrames writes stills from a video at the given rate.
func (a *Assembler) ExtractFrames(ctx context.Context, videoPath, outputPattern string, fps float64) error {
	if fps <= 0 {
		return fmt.Errorf("frame rate must be positive, got %f", fps)
	}
	args := []string{
		"-y",
		"-i", videoPath,
		"-vf", fmt.Sprintf("fps=%s", formatRate(fps)),
		outputPattern,
	}
	return runFFmpeg(ctx, a.ffmpegPath, framesTimeout, args)
}

// GetMediaInfo reports the ffprobe metadata of a file as the JSON document the
// wrapper produced, so callers see the stream and format details.
func (a *Assembler) GetMediaInfo(ctx context.Context, path string) (map[string]any, error) {
	out, err := runCapture(ctx, a.ffprobePath, ffprobeTimeout, []string{
		"-v", "quiet",
		"-print_format", "json",
		"-show_format",
		"-show_streams",
		path,
	}, false)
	if err != nil {
		return nil, fmt.Errorf("ffprobe failed: %w", err)
	}

	var info map[string]any
	if err := unmarshalJSON([]byte(out), &info); err != nil {
		return nil, err
	}
	return info, nil
}

// VerifyOutput runs the production quality rules against an exported file. It
// is what lets the exporter prove the deliverable it just wrote.
func (a *Assembler) VerifyOutput(ctx context.Context, path string) (bool, []string, error) {
	info, err := a.GetMediaInfo(ctx, path)
	if err != nil {
		return false, nil, err
	}
	passed, issues := quality.ValidateAsset("video", info)
	return passed, issues, nil
}

// unmarshalJSON parses a JSON payload into v. The ffprobe wrapper returns
// encoding/json-compatible documents ({"streams":[...],"format":{...}}), so the
// caller's struct tags match the field names ffprobe writes.
func unmarshalJSON(data []byte, v any) error {
	if err := json.Unmarshal(data, v); err != nil {
		return fmt.Errorf("invalid JSON payload: %w", err)
	}
	return nil
}

// GeneratedPath builds the storage path for a generated artefact and creates
// the directory it lives in. The name may not escape its directory.
func GeneratedPath(kind, id, ext string) (string, error) {
	if id == "" {
		return "", fmt.Errorf("generated artefact needs an id")
	}
	if strings.ContainsAny(id, "/\\") || id == "." || id == ".." || strings.ContainsAny(id, "\x00") {
		return "", fmt.Errorf("invalid artefact id: %q", id)
	}
	if ext == "" {
		return "", fmt.Errorf("generated artefact needs an extension")
	}
	dir := filepath.Join("storage", kind)
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return "", fmt.Errorf("creating %s: %w", dir, err)
	}
	return filepath.Join(dir, id+"."+strings.TrimPrefix(ext, ".")), nil
}

// validateAssetRef ensures the asset reference cannot escape the storage directory.
func validateAssetRef(ref string) error {
	if ref == "" {
		return fmt.Errorf("empty asset reference")
	}
	if strings.Contains(ref, "..") || strings.HasPrefix(ref, "/") || strings.HasPrefix(ref, "\\") {
		return fmt.Errorf("invalid asset reference: path traversal detected")
	}
	if strings.ContainsAny(ref, "\x00\r\n") {
		return fmt.Errorf("invalid asset reference: control characters")
	}
	return nil
}

func GetAssetPath(assetRef string) (string, error) {
	if err := validateAssetRef(assetRef); err != nil {
		return "", err
	}
	// Convert asset reference to filesystem path
	if filepath.IsAbs(assetRef) {
		return "", fmt.Errorf("invalid asset reference: absolute paths are not allowed")
	}
	return filepath.Join("storage", "assets", assetRef), nil
}
