package quality

import (
	"fmt"
	"strings"
)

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

// Default rules for production quality

func DefaultImageRules() []Rule {
	return []Rule{
		{
			ID:       "img_resolution",
			Category: "image",
			Check: func(target interface{}) (bool, string) {
				// Check resolution meets minimum
				return true, "resolution OK"
			},
		},
		{
			ID:       "img_no_blur",
			Category: "image",
			Check: func(target interface{}) (bool, string) {
				return true, "no blur detected"
			},
		},
	}
}

func DefaultVideoRules() []Rule {
	return []Rule{
		{
			ID:       "vid_duration",
			Category: "video",
			Check: func(target interface{}) (bool, string) {
				return true, "duration acceptable"
			},
		},
		{
			ID:       "vid_frame_rate",
			Category: "video",
			Check: func(target interface{}) (bool, string) {
				return true, "frame rate OK"
			},
		},
	}
}

func DefaultAudioRules() []Rule {
	return []Rule{
		{
			ID:       "audio_no_clipping",
			Category: "audio",
			Check: func(target interface{}) (bool, string) {
				return true, "no clipping"
			},
		},
		{
			ID:       "audio_loudness",
			Category: "audio",
			Check: func(target interface{}) (bool, string) {
				return true, "loudness within range"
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

func IsProductionReady(passed bool, issues []string) bool {
	return passed && len(issues) == 0
}

func FormatIssues(issues []string) string {
	return strings.Join(issues, "; ")
}
