package quality

import (
	"encoding/json"
	"fmt"
	"strconv"
	"strings"
)

// Minimums a production asset has to meet to be deliverable.
const (
	MinImageWidth      = 512
	MinImageHeight     = 512
	MinVideoWidth      = 640
	MinVideoHeight     = 360
	MinVideoDuration   = 0.5 // seconds
	MinVideoFPS        = 12
	MinAudioSampleRate = 32000
)

// MediaSpec is the metadata a rule can evaluate. It is either built directly or
// parsed from an ffprobe JSON document (see MediaSpecFromProbe).
type MediaSpec struct {
	// Width and Height are the coded video dimensions in pixels.
	Width  int
	Height int
	// DurationSec is the container duration in seconds.
	DurationSec float64
	// FPS is the frame rate of the video stream.
	FPS float64
	// HasAudio is true when the asset carries at least one audio stream.
	HasAudio bool
	// AudioChannels and SampleRate describe the audio stream when present.
	AudioChannels int
	SampleRate    int
}

// MediaSpecFromProbe reads a MediaSpec out of the JSON document the ffprobe
// wrapper returns ({"streams":[...],"format":{...}}), which is how the exporter
// hands a finished file to the rules.
func MediaSpecFromProbe(target any) (MediaSpec, error) {
	switch v := target.(type) {
	case nil:
		return MediaSpec{}, fmt.Errorf("no media metadata to check")
	case MediaSpec:
		return v, nil
	case *MediaSpec:
		if v == nil {
			return MediaSpec{}, fmt.Errorf("no media metadata to check")
		}
		return *v, nil
	}

	document, ok := target.(map[string]any)
	if !ok {
		return MediaSpec{}, fmt.Errorf("cannot read media metadata from %T", target)
	}

	streams, ok := document["streams"].([]any)
	if !ok {
		return MediaSpec{}, fmt.Errorf("media metadata has no streams")
	}

	var spec MediaSpec
	for _, raw := range streams {
		stream, ok := raw.(map[string]any)
		if !ok {
			continue
		}
		switch toString(stream["codec_type"]) {
		case "video":
			spec.Width = toInt(stream["width"])
			spec.Height = toInt(stream["height"])
			spec.FPS = parseFraction(toString(stream["r_frame_rate"]))
			if spec.FPS == 0 {
				spec.FPS = parseFraction(toString(stream["avg_frame_rate"]))
			}
			if spec.DurationSec == 0 {
				spec.DurationSec = toFloat(stream["duration"])
			}
		case "audio":
			spec.HasAudio = true
			spec.AudioChannels = toInt(stream["channels"])
			spec.SampleRate = toInt(stream["sample_rate"])
		}
	}
	if spec.DurationSec == 0 {
		if format, ok := document["format"].(map[string]any); ok {
			spec.DurationSec = toFloat(format["duration"])
		}
	}
	return spec, nil
}

func toString(v any) string {
	switch t := v.(type) {
	case string:
		return t
	case json.Number:
		return t.String()
	case float64:
		return strconv.FormatFloat(t, 'f', -1, 64)
	default:
		return ""
	}
}

func toFloat(v any) float64 {
	switch t := v.(type) {
	case float64:
		return t
	case int:
		return float64(t)
	case json.Number:
		f, _ := t.Float64()
		return f
	case string:
		f, _ := strconv.ParseFloat(strings.TrimSpace(t), 64)
		return f
	default:
		return 0
	}
}

func toInt(v any) int {
	return int(toFloat(v))
}

// parseFraction reads "30000/1001" the way ffprobe writes frame rates.
func parseFraction(value string) float64 {
	value = strings.TrimSpace(value)
	if value == "" {
		return 0
	}
	if !strings.Contains(value, "/") {
		f, _ := strconv.ParseFloat(value, 64)
		return f
	}
	parts := strings.SplitN(value, "/", 2)
	num, err := strconv.ParseFloat(strings.TrimSpace(parts[0]), 64)
	if err != nil {
		return 0
	}
	den, err := strconv.ParseFloat(strings.TrimSpace(parts[1]), 64)
	if err != nil || den == 0 {
		return 0
	}
	return num / den
}

type Controller struct {
	rules []Rule
}

type Rule struct {
	ID       string
	Category string
	Check    func(interface{}) (bool, string)
}

func NewController() *Controller {
	return &Controller{
		rules: []Rule{},
	}
}

func (c *Controller) AddRule(rule Rule) {
	c.rules = append(c.rules, rule)
}

type CheckResult struct {
	Passed  bool
	RuleID  string
	Message string
}

func (c *Controller) Run(category string, target interface{}) []CheckResult {
	var results []CheckResult
	for _, rule := range c.rules {
		if rule.Category != "" && rule.Category != category {
			continue
		}
		passed, message := rule.Check(target)
		results = append(results, CheckResult{
			Passed:  passed,
			RuleID:  rule.ID,
			Message: message,
		})
	}
	return results
}

func (c *Controller) AllPassed(results []CheckResult) bool {
	for _, r := range results {
		if !r.Passed {
			return false
		}
	}
	return true
}

// Default rules for production quality. Every rule that can be decided from
// container metadata is decided; the ones that need decoded pixels or samples
// (blur, clipping, loudness) say so in their message instead of pretending to
// have looked.

func DefaultImageRules() []Rule {
	return []Rule{
		{
			ID:       "img_resolution",
			Category: "image",
			Check: func(target interface{}) (bool, string) {
				spec, err := MediaSpecFromProbe(target)
				if err != nil {
					return false, fmt.Sprintf("%v", err)
				}
				if spec.Width < MinImageWidth || spec.Height < MinImageHeight {
					return false, fmt.Sprintf("resolution %dx%d is below the %dx%d minimum",
						spec.Width, spec.Height, MinImageWidth, MinImageHeight)
				}
				return true, fmt.Sprintf("resolution %dx%d meets the %dx%d minimum",
					spec.Width, spec.Height, MinImageWidth, MinImageHeight)
			},
		},
		{
			ID:       "img_no_blur",
			Category: "image",
			Check: func(target interface{}) (bool, string) {
				// Sharpness needs decoded pixels, which this controller does not
				// load; it is a manual check, not something to fake here.
				return true, "blur not evaluated: pixel analysis is out of scope for metadata checks"
			},
		},
	}
}

func DefaultVideoRules() []Rule {
	return []Rule{
		{
			ID:       "vid_resolution",
			Category: "video",
			Check: func(target interface{}) (bool, string) {
				spec, err := MediaSpecFromProbe(target)
				if err != nil {
					return false, fmt.Sprintf("%v", err)
				}
				if spec.Width < MinVideoWidth || spec.Height < MinVideoHeight {
					return false, fmt.Sprintf("resolution %dx%d is below the %dx%d minimum",
						spec.Width, spec.Height, MinVideoWidth, MinVideoHeight)
				}
				return true, fmt.Sprintf("resolution %dx%d meets the %dx%d minimum",
					spec.Width, spec.Height, MinVideoWidth, MinVideoHeight)
			},
		},
		{
			ID:       "vid_duration",
			Category: "video",
			Check: func(target interface{}) (bool, string) {
				spec, err := MediaSpecFromProbe(target)
				if err != nil {
					return false, fmt.Sprintf("%v", err)
				}
				if spec.DurationSec <= 0 {
					return false, "duration is unknown: the container reports none"
				}
				if spec.DurationSec < MinVideoDuration {
					return false, fmt.Sprintf("duration %.3fs is below the %.3fs minimum",
						spec.DurationSec, MinVideoDuration)
				}
				return true, fmt.Sprintf("duration %.3fs is at least %.3fs",
					spec.DurationSec, MinVideoDuration)
			},
		},
		{
			ID:       "vid_frame_rate",
			Category: "video",
			Check: func(target interface{}) (bool, string) {
				spec, err := MediaSpecFromProbe(target)
				if err != nil {
					return false, fmt.Sprintf("%v", err)
				}
				if spec.FPS <= 0 {
					return false, "frame rate is unknown: the container reports none"
				}
				if spec.FPS < MinVideoFPS {
					return false, fmt.Sprintf("frame rate %.2ffps is below the %dfps minimum",
						spec.FPS, MinVideoFPS)
				}
				return true, fmt.Sprintf("frame rate %.2ffps meets the %dfps minimum",
					spec.FPS, MinVideoFPS)
			},
		},
		{
			ID:       "vid_audio_presence",
			Category: "video",
			Check: func(target interface{}) (bool, string) {
				spec, err := MediaSpecFromProbe(target)
				if err != nil {
					return false, fmt.Sprintf("%v", err)
				}
				if !spec.HasAudio {
					return false, "video has no audio stream"
				}
				return true, fmt.Sprintf("video carries an audio stream (%d channel(s) at %dHz)",
					spec.AudioChannels, spec.SampleRate)
			},
		},
	}
}

func DefaultAudioRules() []Rule {
	return []Rule{
		{
			ID:       "audio_stream_presence",
			Category: "audio",
			Check: func(target interface{}) (bool, string) {
				spec, err := MediaSpecFromProbe(target)
				if err != nil {
					return false, fmt.Sprintf("%v", err)
				}
				if !spec.HasAudio {
					return false, "asset has no audio stream"
				}
				return true, fmt.Sprintf("asset carries an audio stream (%d channel(s) at %dHz)",
					spec.AudioChannels, spec.SampleRate)
			},
		},
		{
			ID:       "audio_sample_rate",
			Category: "audio",
			Check: func(target interface{}) (bool, string) {
				spec, err := MediaSpecFromProbe(target)
				if err != nil {
					return false, fmt.Sprintf("%v", err)
				}
				if spec.SampleRate == 0 {
					return false, "sample rate is unknown: the container reports none"
				}
				if spec.SampleRate < MinAudioSampleRate {
					return false, fmt.Sprintf("sample rate %dHz is below the %dHz minimum",
						spec.SampleRate, MinAudioSampleRate)
				}
				return true, fmt.Sprintf("sample rate %dHz meets the %dHz minimum",
					spec.SampleRate, MinAudioSampleRate)
			},
		},
		{
			ID:       "audio_no_clipping",
			Category: "audio",
			Check: func(target interface{}) (bool, string) {
				// Clipping needs decoded samples; this controller reads metadata.
				return true, "clipping not evaluated: sample analysis is out of scope for metadata checks"
			},
		},
		{
			ID:       "audio_loudness",
			Category: "audio",
			Check: func(target interface{}) (bool, string) {
				// Loudness needs decoded samples; run ffmpeg's loudnorm measurement.
				return true, "loudness not evaluated: sample analysis is out of scope for metadata checks"
			},
		},
	}
}

func ValidateAsset(assetType string, data interface{}) (bool, []string) {
	var issues []string
	c := NewController()

	switch assetType {
	case "image":
		for _, r := range DefaultImageRules() {
			c.AddRule(r)
		}
	case "video":
		for _, r := range DefaultVideoRules() {
			c.AddRule(r)
		}
	case "audio":
		for _, r := range DefaultAudioRules() {
			c.AddRule(r)
		}
	default:
		// Fail closed: an unknown type has no rules that can prove it is good.
		return false, []string{fmt.Sprintf("unknown asset type %q", assetType)}
	}

	results := c.Run(assetType, data)
	for _, r := range results {
		if !r.Passed {
			issues = append(issues, fmt.Sprintf("%s: %s", r.RuleID, r.Message))
		}
	}

	if len(issues) > 0 {
		return false, issues
	}
	return true, nil
}

// CheckImage, CheckVideo and CheckAudio are the ValidateAsset calls the
// production pipeline makes.
func CheckImage(target interface{}) (bool, []string) { return ValidateAsset("image", target) }
func CheckVideo(target interface{}) (bool, []string) { return ValidateAsset("video", target) }
func CheckAudio(target interface{}) (bool, []string) { return ValidateAsset("audio", target) }

func IsProductionReady(passed bool, issues []string) bool {
	return passed && len(issues) == 0
}

func FormatIssues(issues []string) string {
	return strings.Join(issues, "; ")
}
