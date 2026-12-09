package autosvc

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"time"
)

type ProviderReport struct {
	ID                string
	Name              string
	Total             int
	Available         int
	ObservedAvailable int
	PreviousAvailable int
	Applied           bool
	// Deferred reports a provider that was not updated because nothing was due
	// or it is transiently unavailable with its previous allowlist kept. It is
	// not a cycle failure: the provider is asked again next cycle.
	Deferred bool
	Reason   string
	Error    *string
	Tier     string
}

type CycleReport struct {
	StartedAt time.Time
	Duration  time.Duration
	Providers []ProviderReport
	TimedOut  bool
}

type ProviderStatus struct {
	Name              string  `json:"name"`
	Total             int     `json:"total"`
	Available         int     `json:"available"`
	ObservedAvailable int     `json:"observed_available"`
	Applied           bool    `json:"applied"`
	Deferred          bool    `json:"deferred,omitempty"`
	Reason            string  `json:"reason"`
	Error             *string `json:"error"`
	Tier              string  `json:"tier,omitempty"`
}

type Status struct {
	UpdatedAt       time.Time                 `json:"updated_at"`
	Providers       map[string]ProviderStatus `json:"providers"`
	IntervalSeconds int                       `json:"interval_seconds"`
	NextProbeAt     *time.Time                `json:"next_probe_at"`
	CycleTimedOut   bool                      `json:"cycle_timed_out"`
	DurationSeconds float64                   `json:"duration_seconds"`
	// Warnings carries provider-discovery problems (broken or duplicate keys,
	// unreadable legacy key files) so they are visible without digging into
	// the daemon logs.
	Warnings []string `json:"warnings,omitempty"`
}

func writeStatus(cfg Config, report CycleReport, next *time.Time, now time.Time) error {
	status := Status{
		UpdatedAt:       now,
		Providers:       make(map[string]ProviderStatus, len(report.Providers)),
		IntervalSeconds: int(cfg.Interval / time.Second),
		NextProbeAt:     next,
		CycleTimedOut:   report.TimedOut,
		DurationSeconds: report.Duration.Seconds(),
		Warnings:        cfg.Warnings,
	}
	if status.DurationSeconds < 0 {
		status.DurationSeconds = 0
	}
	for _, provider := range report.Providers {
		status.Providers[provider.ID] = ProviderStatus{
			Name:              provider.Name,
			Total:             provider.Total,
			Available:         provider.Available,
			ObservedAvailable: provider.ObservedAvailable,
			Applied:           provider.Applied,
			Deferred:          provider.Deferred,
			Reason:            provider.Reason,
			Error:             provider.Error,
			Tier:              provider.Tier,
		}
	}

	data, err := json.MarshalIndent(status, "", "  ")
	if err != nil {
		return err
	}
	data = append(data, '\n')
	return atomicWrite(cfg.StatusFile, data, 0o600)
}

func printStatus(path string, w io.Writer) error {
	data, err := readLimited(path, 8<<20)
	if err != nil {
		if os.IsNotExist(err) {
			fmt.Fprintln(w, "no status yet")
			return nil
		}
		return err
	}
	var pretty bytes.Buffer
	if err := json.Indent(&pretty, data, "", "  "); err != nil {
		return fmt.Errorf("invalid status file: %w", err)
	}
	fmt.Fprintln(w, pretty.String())
	return nil
}
