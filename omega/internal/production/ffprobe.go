package production

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"os/exec"
	"slices"
	"strconv"
	"strings"
	"time"
)

// Timeouts for the external media tools. Encoding a long timeline legitimately
// takes minutes, but nothing may run forever: every process is started with a
// context and killed when its deadline passes.
const (
	// ffmpegTimeout is the default budget for a full encode.
	ffmpegTimeout = 30 * time.Minute
	// audioTimeout is the budget for an audio-only pass (a mix plus a loudnorm
	// measurement are both bounded by it).
	audioTimeout = 15 * time.Minute
	// framesTimeout is the budget for still extraction.
	framesTimeout = 15 * time.Minute
	// ffprobeTimeout is the budget for a metadata probe.
	ffprobeTimeout = time.Minute
)

// waitDelay bounds how long a killed process may hold its pipes open.
const waitDelay = 10 * time.Second

// defaultFrameRate is used when a clip's frame rate cannot be read from the
// file itself.
const defaultFrameRate = 30

// ClipProber reports the properties the assembler needs from a source clip. It
// is a field of the assembler so callers (and tests) can supply known values
// without a media file on disk.
type ClipProber func(ctx context.Context, path string) (ClipInfo, error)

// ClipInfo is what the assembler needs to know about a source clip before it
// can build a filter graph.
type ClipInfo struct {
	// FPS is the frame rate reported by the container.
	FPS float64
	// HasAudio is true when the clip carries at least one audio stream.
	HasAudio bool
}

// runFFmpeg executes ffmpeg with a hard deadline. The process is killed when
// the deadline passes (or when the caller's context is cancelled), and its
// stderr is folded into the error so a failed encode says why.
func runFFmpeg(ctx context.Context, bin string, timeout time.Duration, args []string) error {
	_, err := runCapture(ctx, bin, timeout, args, false)
	return err
}

// runCapture executes a media tool, optionally capturing its standard error
// (ffprobe and the loudnorm measurement pass report there).
func runCapture(ctx context.Context, bin string, timeout time.Duration, args []string, captureStderr bool) (string, error) {
	if _, err := exec.LookPath(bin); err != nil {
		return "", fmt.Errorf("%s not found: %w", bin, err)
	}
	if ctx == nil {
		ctx = context.Background()
	}
	cctx, cancel := context.WithTimeout(ctx, timeout)
	defer cancel()

	cmd := exec.CommandContext(cctx, bin, args...)
	var stderr bytes.Buffer
	if captureStderr {
		cmd.Stderr = &stderr
	}
	// Once the deadline kills the process, stop waiting on its pipes.
	cmd.WaitDelay = waitDelay

	if err := cmd.Run(); err != nil {
		if cctx.Err() != nil && ctx.Err() == nil {
			return stderr.String(), fmt.Errorf("%s timed out after %s and was killed: %w", bin, timeout, err)
		}
		if ctx.Err() != nil {
			return stderr.String(), fmt.Errorf("%s cancelled: %w", bin, ctx.Err())
		}
		if msg := strings.TrimSpace(stderr.String()); msg != "" {
			return stderr.String(), fmt.Errorf("%s failed: %w: %s", bin, err, lastLine(msg))
		}
		return stderr.String(), fmt.Errorf("%s failed: %w", bin, err)
	}
	return stderr.String(), nil
}

// lastLine reduces multi-line tool output to the line that carries the reason.
func lastLine(msg string) string {
	lines := strings.Split(strings.TrimSpace(msg), "\n")
	for _, line := range slices.Backward(lines) {
		if trimmed := strings.TrimSpace(line); trimmed != "" {
			return trimmed
		}
	}
	return ""
}

// probeClipWithFFprobe reads a clip's frame rate and whether it has audio with
// ffprobe. It is the default ClipProber.
func probeClipWithFFprobe(ctx context.Context, path string) (ClipInfo, error) {
	out, err := runCapture(ctx, "ffprobe", ffprobeTimeout, []string{
		"-v", "quiet",
		"-print_format", "json",
		"-show_streams",
		path,
	}, false)
	if err != nil {
		return ClipInfo{}, err
	}

	var payload struct {
		Streams []struct {
			CodecType    string `json:"codec_type"`
			RFrameRate   string `json:"r_frame_rate"`
			AvgFrameRate string `json:"avg_frame_rate"`
		} `json:"streams"`
	}
	if err := json.Unmarshal([]byte(out), &payload); err != nil {
		return ClipInfo{}, fmt.Errorf("cannot read ffprobe output for %s: %w", path, err)
	}

	var info ClipInfo
	for _, s := range payload.Streams {
		switch s.CodecType {
		case "video":
			if info.FPS == 0 {
				if fps, err := parseFrameRate(s.RFrameRate); err == nil && fps > 0 {
					info.FPS = fps
				} else if fps, err := parseFrameRate(s.AvgFrameRate); err == nil && fps > 0 {
					info.FPS = fps
				}
			}
		case "audio":
			info.HasAudio = true
		}
	}
	return info, nil
}

// parseFrameRate reads a rational frame rate ("30/1", "30000/1001") the way
// ffprobe writes it. "0/0" (a still or an unknown rate) is an error so callers
// fall back to defaultFrameRate.
func parseFrameRate(value string) (float64, error) {
	value = strings.TrimSpace(value)
	if value == "" {
		return 0, fmt.Errorf("empty frame rate")
	}
	if !strings.Contains(value, "/") {
		fps, err := strconv.ParseFloat(value, 64)
		if err != nil {
			return 0, fmt.Errorf("invalid frame rate %q", value)
		}
		return fps, nil
	}
	parts := strings.SplitN(value, "/", 2)
	num, err := strconv.ParseFloat(strings.TrimSpace(parts[0]), 64)
	if err != nil {
		return 0, fmt.Errorf("invalid frame rate %q", value)
	}
	den, err := strconv.ParseFloat(strings.TrimSpace(parts[1]), 64)
	if err != nil {
		return 0, fmt.Errorf("invalid frame rate %q", value)
	}
	if den == 0 {
		return 0, fmt.Errorf("invalid frame rate %q: zero denominator", value)
	}
	return num / den, nil
}

// formatRate renders a frame rate for a filter argument.
func formatRate(fps float64) string {
	return strconv.FormatFloat(fps, 'f', 6, 64)
}

// formatSeconds renders a trim point for a filter argument.
func formatSeconds(sec float64) string {
	return strconv.FormatFloat(sec, 'f', 6, 64)
}
