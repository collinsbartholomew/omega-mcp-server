package production

import (
	"fmt"
	"os/exec"
	"path/filepath"
	"strings"
)

type Assembler struct {
	ffmpegPath string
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

type ExportConfig struct {
	Format       string `json:"format"`
	Resolution   string `json:"resolution,omitempty"`
	FrameRate    int    `json:"frame_rate,omitempty"`
	AudioBitrate string `json:"audio_bitrate,omitempty"`
	VideoBitrate string `json:"video_bitrate,omitempty"`
}

func NewAssembler() *Assembler {
	return &Assembler{ffmpegPath: "ffmpeg"}
}

func (a *Assembler) AssembleTimeline(timeline *Timeline, outputPath string) error {
	// Build FFmpeg filter complex for timeline assembly
	var inputs []string
	var filterParts []string

	for i, clip := range timeline.Clips {
		inputs = append(inputs, "-i", clip.AssetRef)
		filterParts = append(filterParts, fmt.Sprintf("[%d:v]trim=start_frame=0:end_frame=%d,setpts=PTS-STARTPTS[v%d];", i, int(clip.DurationSec*30), i))
	}

	filterComplex := strings.Join(filterParts, "")

	args := append(inputs,
		"-filter_complex", filterComplex,
		"-map", "[v0]",
		"-c:v", "libx264",
		"-preset", "fast",
		outputPath,
	)

	cmd := exec.Command(a.ffmpegPath, args...)
	if err := cmd.Run(); err != nil {
		return fmt.Errorf("ffmpeg assembly failed: %w", err)
	}
	return nil
}

func (a *Assembler) MixAudio(tracks []string, outputPath string) error {
	var inputs []string
	for _, track := range tracks {
		inputs = append(inputs, "-i", track)
	}

	// Build amix filter
	var amixInputs []string
	for i := range tracks {
		amixInputs = append(amixInputs, fmt.Sprintf("[%d:a]", i))
	}
	amixFilter := strings.Join(amixInputs, "") + fmt.Sprintf("amix=inputs=%d:duration=longest[aout]", len(tracks))

	args := append(inputs,
		"-filter_complex", amixFilter,
		"-map", "[aout]",
		"-c:a", "pcm_s16le",
		outputPath,
	)

	cmd := exec.Command(a.ffmpegPath, args...)
	if err := cmd.Run(); err != nil {
		return fmt.Errorf("ffmpeg audio mix failed: %w", err)
	}
	return nil
}

func (a *Assembler) ExportVideo(timeline *Timeline, config ExportConfig, outputPath string) error {
	// Validate FFmpeg is available
	if _, err := exec.LookPath(a.ffmpegPath); err != nil {
		return fmt.Errorf("ffmpeg not found: %w", err)
	}

	// Build export arguments
	args := []string{}
	args = append(args, "-y") // Overwrite output

	for _, clip := range timeline.Clips {
		args = append(args, "-i", clip.AssetRef)
	}

	// Add video codec settings
	if config.VideoBitrate != "" {
		args = append(args, "-b:v", config.VideoBitrate)
	}
	if config.Resolution != "" {
		args = append(args, "-s", config.Resolution)
	}
	if config.FrameRate > 0 {
		args = append(args, "-r", fmt.Sprintf("%d", config.FrameRate))
	}

	// Add audio settings
	if config.AudioBitrate != "" {
		args = append(args, "-b:a", config.AudioBitrate)
	}

	args = append(args, "-c:v", "libx264", "-c:a", "aac", outputPath)

	cmd := exec.Command(a.ffmpegPath, args...)
	if err := cmd.Run(); err != nil {
		return fmt.Errorf("ffmpeg export failed: %w", err)
	}
	return nil
}

func (a *Assembler) ExtractFrames(videoPath, outputPattern string, fps float64) error {
	args := []string{"-i", videoPath, "-vf", fmt.Sprintf("fps=%f", fps), outputPattern}
	cmd := exec.Command(a.ffmpegPath, args...)
	if err := cmd.Run(); err != nil {
		return fmt.Errorf("frame extraction failed: %w", err)
	}
	return nil
}

func (a *Assembler) GetMediaInfo(path string) (map[string]interface{}, error) {
	// Use ffprobe to get media info
	args := []string{
		"-v", "quiet",
		"-print_format", "json",
		"-show_format",
		"-show_streams",
		path,
	}
	cmd := exec.Command("ffprobe", args...)
	output, err := cmd.Output()
	if err != nil {
		return nil, fmt.Errorf("ffprobe failed: %w", err)
	}

	var info map[string]interface{}
	if err := unmarshalJSON(output, &info); err != nil {
		return nil, err
	}
	return info, nil
}

func unmarshalJSON(data []byte, v interface{}) error {
	// Simple JSON unmarshal - would use encoding/json in real implementation
	_ = data
	_ = v
	return nil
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
