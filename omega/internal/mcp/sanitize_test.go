package mcp

import (
	"encoding/json"
	"strings"
	"testing"
)

func TestSanitizeTextStripsControlsAndCaps(t *testing.T) {
	if got := SanitizeText("keep\ttabs\nand\rnewlines", 0); got != "keep\ttabs\nand\rnewlines" {
		t.Errorf("legal whitespace changed: %q", got)
	}
	if got := SanitizeText("abc", 0); got != "abc" {
		t.Errorf("controls survived: %q", got)
	}
	capped := SanitizeText(strings.Repeat("x", 500), 100)
	if !strings.HasPrefix(capped, strings.Repeat("x", 100)) {
		t.Errorf("prefix lost: %d chars", len(capped))
	}
	if !strings.Contains(capped, "truncated") {
		t.Error("a truncation must be marked")
	}
}

func TestSanitizeValueWalksPayloads(t *testing.T) {
	payload := map[string]any{
		"job": map[string]any{
			"id":     "abcd",
			"labels": []any{"ab", 3, true, map[string]any{"nested": "xy"}},
		},
		"count": 2,
	}
	cleaned := sanitizeValue(payload).(map[string]any)
	job := cleaned["job"].(map[string]any)
	if job["id"] != "abcd" {
		t.Errorf("id = %q", job["id"])
	}
	labels := job["labels"].([]any)
	if labels[0] != "ab" || labels[1] != 3 || labels[2] != true {
		t.Errorf("labels = %v", labels)
	}
	nested := labels[3].(map[string]any)
	if nested["nested"] != "xy" {
		t.Errorf("nested = %q", nested["nested"])
	}
	if cleaned["count"] != 2 {
		t.Errorf("count = %v", cleaned["count"])
	}
	// The cleaned payload re-encodes without any \u00xx escape.
	encoded, err := json.Marshal(cleaned)
	if err != nil {
		t.Fatal(err)
	}
	if strings.Contains(string(encoded), `\u00`) {
		t.Errorf("escapes survived the re-encode: %s", encoded)
	}
}
