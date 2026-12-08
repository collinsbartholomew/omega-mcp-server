package autosvc

import (
	"bytes"
	"encoding/json"
	"os"
	"strings"
	"testing"
	"time"
)

func TestWriteStatus(t *testing.T) {
	cfg := testConfig(t)
	if err := ensureStateDirs(cfg); err != nil {
		t.Fatalf("ensure dirs: %v", err)
	}
	errorText := "model list HTTP 503"
	now := time.Unix(1_700_000_000, 0).UTC()
	next := now.Add(30 * time.Minute)
	report := CycleReport{
		StartedAt: now.Add(-2 * time.Minute),
		Duration:  2 * time.Minute,
		TimedOut:  true,
		Providers: []ProviderReport{
			{
				ID:                "nvidia1",
				Name:              "NVIDIA 1",
				Total:             10,
				Available:         7,
				ObservedAvailable: 7,
				PreviousAvailable: 8,
				Applied:           true,
				Reason:            "applied",
			},
			{
				ID:                "nvidia2",
				Name:              "NVIDIA 2",
				Total:             10,
				Available:         3,
				ObservedAvailable: 0,
				PreviousAvailable: 3,
				Applied:           false,
				Reason:            "model list failed",
				Error:             &errorText,
			},
		},
	}

	if err := writeStatus(cfg, report, &next, now); err != nil {
		t.Fatalf("write status: %v", err)
	}
	info, err := os.Stat(cfg.StatusFile)
	if err != nil {
		t.Fatalf("stat status: %v", err)
	}
	assertPerm(t, info, 0o600)

	data := readFile(t, cfg.StatusFile)
	var status Status
	if err := json.Unmarshal(data, &status); err != nil {
		t.Fatalf("unmarshal status: %v", err)
	}
	if !status.UpdatedAt.Equal(now) {
		t.Errorf("updated at = %v", status.UpdatedAt)
	}
	if status.IntervalSeconds != 1800 {
		t.Errorf("interval = %d", status.IntervalSeconds)
	}
	if status.NextProbeAt == nil || !status.NextProbeAt.Equal(next) {
		t.Errorf("next = %v", status.NextProbeAt)
	}
	if !status.CycleTimedOut {
		t.Error("timed out = false")
	}
	if status.DurationSeconds != 120 {
		t.Errorf("duration = %v", status.DurationSeconds)
	}
	first := status.Providers["nvidia1"]
	if first.Name != "NVIDIA 1" || first.Total != 10 || first.Available != 7 || !first.Applied {
		t.Errorf("nvidia1 status = %+v", first)
	}
	second := status.Providers["nvidia2"]
	if second.Applied || second.Reason != "model list failed" || second.Error == nil || *second.Error != errorText {
		t.Errorf("nvidia2 status = %+v", second)
	}
}

func TestWriteStatusWithoutNextProbe(t *testing.T) {
	cfg := testConfig(t)
	if err := ensureStateDirs(cfg); err != nil {
		t.Fatalf("ensure dirs: %v", err)
	}
	report := CycleReport{Providers: []ProviderReport{{ID: "nvidia1", Name: "NVIDIA 1"}}}
	if err := writeStatus(cfg, report, nil, time.Unix(100, 0)); err != nil {
		t.Fatalf("write status: %v", err)
	}
	var status Status
	if err := json.Unmarshal(readFile(t, cfg.StatusFile), &status); err != nil {
		t.Fatalf("unmarshal: %v", err)
	}
	if status.NextProbeAt != nil {
		t.Errorf("next = %v", status.NextProbeAt)
	}
}

func TestWriteStatusClampsNegativeDuration(t *testing.T) {
	cfg := testConfig(t)
	if err := ensureStateDirs(cfg); err != nil {
		t.Fatalf("ensure dirs: %v", err)
	}
	report := CycleReport{Duration: -time.Second}
	if err := writeStatus(cfg, report, nil, time.Unix(100, 0)); err != nil {
		t.Fatalf("write status: %v", err)
	}
	var status Status
	if err := json.Unmarshal(readFile(t, cfg.StatusFile), &status); err != nil {
		t.Fatalf("unmarshal: %v", err)
	}
	if status.DurationSeconds != 0 {
		t.Errorf("duration = %v", status.DurationSeconds)
	}
}

func TestPrintStatus(t *testing.T) {
	cfg := testConfig(t)
	if err := ensureStateDirs(cfg); err != nil {
		t.Fatalf("ensure dirs: %v", err)
	}
	report := CycleReport{Providers: []ProviderReport{{ID: "nvidia1", Name: "NVIDIA 1", Total: 2, Available: 1}}}
	if err := writeStatus(cfg, report, nil, time.Unix(100, 0)); err != nil {
		t.Fatalf("write status: %v", err)
	}

	var output bytes.Buffer
	if err := printStatus(cfg.StatusFile, &output); err != nil {
		t.Fatalf("print status: %v", err)
	}
	if !strings.Contains(output.String(), `"providers"`) || !strings.Contains(output.String(), `"nvidia1"`) {
		t.Errorf("output = %q", output.String())
	}

	output.Reset()
	if err := printStatus(cfg.StatusFile+".missing", &output); err != nil {
		t.Fatalf("print missing status: %v", err)
	}
	if strings.TrimSpace(output.String()) != "no status yet" {
		t.Errorf("output = %q", output.String())
	}

	output.Reset()
	if err := printStatus(cfg.StatusFile, &output); err != nil {
		t.Fatalf("print status: %v", err)
	}

	if err := os.WriteFile(cfg.StatusFile, []byte("{invalid"), 0o600); err != nil {
		t.Fatalf("write invalid: %v", err)
	}
	if err := printStatus(cfg.StatusFile, &output); err == nil {
		t.Fatal("expected error for invalid status")
	}
}
