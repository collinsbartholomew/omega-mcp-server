package jobs

import (
	"testing"
)

func TestJobStatusConstants(t *testing.T) {
	if JobStatusPending != "pending" {
		t.Errorf("expected JobStatusPending 'pending', got %s", JobStatusPending)
	}
	if JobStatusCompleted != "completed" {
		t.Errorf("expected JobStatusCompleted 'completed', got %s", JobStatusCompleted)
	}
	if JobStatusFailed != "failed" {
		t.Errorf("expected JobStatusFailed 'failed', got %s", JobStatusFailed)
	}
	if JobStatusCancelled != "cancelled" {
		t.Errorf("expected JobStatusCancelled 'cancelled', got %s", JobStatusCancelled)
	}
}

func TestJobCreation(t *testing.T) {
	job := &Job{
		ID:         "test_job_1",
		ModelID:    "nvidia.flux.1-dev",
		Status:     JobStatusPending,
		Priority:   0,
		MaxRetries: 3,
	}

	if job.ID != "test_job_1" {
		t.Errorf("expected ID test_job_1, got %s", job.ID)
	}
	if job.Status != JobStatusPending {
		t.Errorf("expected status pending, got %s", job.Status)
	}
}
