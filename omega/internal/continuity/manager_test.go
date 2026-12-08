package continuity

import (
	"testing"
)

func TestContinuityCheckResult(t *testing.T) {
	result := &ContinuityCheckResult{
		ShotID:     "SHOT-01",
		NextShotID: "SHOT-02",
		Consistent: true,
		Issues:     []string{},
	}

	if result.ShotID != "SHOT-01" {
		t.Errorf("expected ShotID SHOT-01, got %s", result.ShotID)
	}
	if !result.Consistent {
		t.Error("expected consistency to be true")
	}
}

func TestSceneSpec(t *testing.T) {
	spec := &SceneSpec{
		ID:             "spec_01",
		ShotID:         "SHOT-01",
		StartState:     "boy standing",
		EndState:       "boy running",
		CameraPosition: "wide shot",
		Motion:         "pan right",
		ContinuityReq:  "match lighting",
	}

	if spec.ShotID != "SHOT-01" {
		t.Errorf("expected ShotID SHOT-01, got %s", spec.ShotID)
	}
	if spec.EndState != "boy running" {
		t.Errorf("expected EndState boy running, got %s", spec.EndState)
	}
}
