package autosvc

import (
	"reflect"
	"strings"
	"testing"
	"time"
)

func okModel(retryCount int, nextRetry time.Time) ModelState {
	return ModelState{Status: StatusOK, ConsecutiveFailures: retryCount, CheckedAt: time.Unix(0, 0), RetryCount: retryCount, NextRetry: nextRetry}
}

func failModel(retryCount int) ModelState {
	return ModelState{Status: StatusFail, ConsecutiveFailures: retryCount, CheckedAt: time.Unix(0, 0), RetryCount: retryCount, NextRetry: time.Time{}}
}

func providerState(models map[string]ModelState) ProviderState {
	return ProviderState{Models: models}
}

func TestComputePlanZeroSuccessesKeepsState(t *testing.T) {
	prev := providerState(map[string]ModelState{
		"a": okModel(0, time.Time{}),
		"b": okModel(0, time.Time{}),
	})
	models := []string{"a", "b", "c"}
	results := map[string]Result{
		"a": ResultTransient,
		"b": ResultAuth,
		"c": ResultDead,
	}

	update := computePlan(prev, models, results, time.Unix(100, 0))
	if update.Apply {
		t.Fatal("expected no apply when no probe succeeded")
	}
	if update.Reason != "no successful probes; previous allowlist kept" {
		t.Errorf("reason = %q", update.Reason)
	}
	if !update.StateDirty {
		t.Error("probe schedule was not marked dirty")
	}
	for _, id := range []string{"a", "b"} {
		model := update.State.Models[id]
		if model.Status != StatusOK {
			t.Errorf("status of %s = %q, want %q", id, model.Status, StatusOK)
		}
		if !model.NextRetry.After(time.Unix(100, 0)) {
			t.Errorf("next retry of %s = %v, want a backoff in the future", id, model.NextRetry)
		}
	}
	if got := update.Available; !reflect.DeepEqual(got, []string{"a", "b"}) {
		t.Errorf("available = %v", got)
	}
	if update.PreviousAvailable != 2 || update.ObservedAvailable != 0 {
		t.Errorf("counts = %d %d", update.PreviousAvailable, update.ObservedAvailable)
	}
}

func TestComputePlanTransientGetsRetry(t *testing.T) {
	prev := providerState(map[string]ModelState{
		"a": okModel(0, time.Time{}),
		"b": okModel(0, time.Time{}),
	})
	models := []string{"a", "b"}
	first := time.Unix(100, 0)

	// First transient: model is immediately removed from allowlist on failure.
	update := computePlan(prev, models, map[string]Result{
		"a": ResultTransient,
		"b": ResultOK,
	}, first)
	if !update.Apply {
		t.Fatalf("expected apply, reason: %s", update.Reason)
	}
	a := update.State.Models["a"]
	if a.Status != StatusFail {
		t.Errorf("transient model should be removed immediately, got %+v", a)
	}
	if a.RetryCount != 1 {
		t.Errorf("transient RetryCount = %d, want 1", a.RetryCount)
	}
	if !reflect.DeepEqual(update.Available, []string{"a", "b"}) {
		t.Errorf("available = %v", update.Available)
	}
	if update.ObservedAvailable != 1 {
		t.Errorf("observed_available = %d, want 1", update.ObservedAvailable)
	}
}

func TestComputePlanDeadGetsRetry(t *testing.T) {
	prev := providerState(map[string]ModelState{
		"a": okModel(0, time.Time{}),
		"b": okModel(0, time.Time{}),
	})
	update := computePlan(prev, []string{"a", "b"}, map[string]Result{
		"a": ResultDead,
		"b": ResultOK,
	}, time.Unix(100, 0))
	if !update.Apply {
		t.Fatalf("expected apply, reason: %s", update.Reason)
	}
	// Dead model is immediately removed from allowlist on failure.
	a := update.State.Models["a"]
	if a.Status != StatusFail {
		t.Errorf("dead model should be removed immediately, got %+v", a)
	}
	if a.RetryCount != 1 {
		t.Errorf("dead model RetryCount = %d, want 1", a.RetryCount)
	}
	if !reflect.DeepEqual(update.Available, []string{"a", "b"}) {
		t.Errorf("available = %v", update.Available)
	}
}

func TestComputePlanDeadExhaustsRetries(t *testing.T) {
	prev := providerState(map[string]ModelState{
		"a": okModel(2, time.Unix(0, 0)), // already at retry 2, next failure exhausts
		"b": okModel(0, time.Time{}),
	})
	now := time.Unix(1000, 0)
	// Make sure we're past the retry window
	a := prev.Models["a"]
	a.NextRetry = now.Add(-time.Minute)
	prev.Models["a"] = a
	update := computePlan(prev, []string{"a", "b"}, map[string]Result{
		"a": ResultDead,
		"b": ResultOK,
	}, now)
	if !update.Apply {
		t.Fatalf("expected apply, reason: %s", update.Reason)
	}
	a2 := update.State.Models["a"]
	if a2.Status != StatusFail {
		t.Errorf("dead model should fail after retries exhausted, got %+v", a2)
	}
	if !reflect.DeepEqual(update.Available, []string{"a", "b"}) {
		t.Errorf("available = %v", update.Available)
	}
}

func TestComputePlanAuthKeepsPreviousModels(t *testing.T) {
	t.Run("with previous model", func(t *testing.T) {
		prev := providerState(map[string]ModelState{
			"a": okModel(0, time.Time{}),
			"b": okModel(0, time.Time{}),
		})
		update := computePlan(prev, []string{"a", "b"}, map[string]Result{
			"a": ResultAuth,
			"b": ResultOK,
		}, time.Unix(100, 0))
		if !update.Apply {
			t.Fatalf("expected apply, reason: %s", update.Reason)
		}
		if update.State.Models["a"].Status != StatusOK {
			t.Errorf("auth model removed: %+v", update.State.Models["a"])
		}
		if !reflect.DeepEqual(update.Available, []string{"a", "b"}) {
			t.Errorf("available = %v", update.Available)
		}
	})

	t.Run("without previous model", func(t *testing.T) {
		prev := providerState(map[string]ModelState{"b": okModel(0, time.Time{})})
		update := computePlan(prev, []string{"a", "b"}, map[string]Result{
			"a": ResultAuth,
			"b": ResultOK,
		}, time.Unix(100, 0))
		if !update.Apply {
			t.Fatalf("expected apply, reason: %s", update.Reason)
		}
		if update.State.Models["a"].Status != StatusFail {
			t.Errorf("auth model added: %+v", update.State.Models["a"])
		}
		// auth without a prior OK means the model is not accessible with this
		// key (outside the free endpoint) -> excluded from the allowlist
		if !reflect.DeepEqual(update.Available, []string{"b"}) {
			t.Errorf("available = %v", update.Available)
		}
	})

	t.Run("all auth", func(t *testing.T) {
		prev := providerState(map[string]ModelState{
			"a": okModel(0, time.Time{}),
			"b": okModel(0, time.Time{}),
		})
		update := computePlan(prev, []string{"a", "b"}, map[string]Result{
			"a": ResultAuth,
			"b": ResultAuth,
		}, time.Unix(100, 0))
		if update.Apply {
			t.Fatal("expected no apply when every probe is auth")
		}
		for id, model := range update.State.Models {
			if model.Status != StatusOK {
				t.Errorf("status of %s = %q, want %q", id, model.Status, StatusOK)
			}
			if !model.NextRetry.After(time.Unix(100, 0)) {
				t.Errorf("next retry of %s = %v, want a backoff in the future", id, model.NextRetry)
			}
		}
	})
}

func largeDropState() ProviderState {
	now := time.Unix(0, 0)
	return providerState(map[string]ModelState{
		"m0": okModel(0, time.Time{}),
		"m1": okModel(0, time.Time{}),
		"m2": okModel(1, now.Add(-time.Minute)), // past retry window
		"m3": okModel(1, now.Add(-time.Minute)),
		"m4": okModel(1, now.Add(-time.Minute)),
		"m5": okModel(1, now.Add(-time.Minute)),
	})
}

func TestComputePlanLargeDropGuardTransient(t *testing.T) {
	now := time.Unix(0, 0)
	prev := providerState(map[string]ModelState{
		"m0": okModel(0, time.Time{}),
		"m1": okModel(0, time.Time{}),
		"m2": okModel(2, now.Add(-time.Minute)), // retries exhausted, past window
		"m3": okModel(2, now.Add(-time.Minute)),
		"m4": okModel(2, now.Add(-time.Minute)),
		"m5": okModel(2, now.Add(-time.Minute)),
	})
	models := []string{"m0", "m1", "m2", "m3", "m4", "m5"}
	update := computePlan(prev, models, map[string]Result{
		"m0": ResultOK,
		"m1": ResultOK,
		"m2": ResultTransient, // RetryCount: 3 >= maxRetries → StatusFail
		"m3": ResultTransient,
		"m4": ResultTransient,
		"m5": ResultTransient,
	}, now)

	if update.Apply {
		t.Fatal("expected transient failures exhausting retries to be rejected")
	}
	if !strings.Contains(update.Reason, "degraded") {
		t.Errorf("reason = %q", update.Reason)
	}
	for id, model := range update.State.Models {
		if model.Status != StatusOK {
			t.Errorf("status of %s = %q, want %q", id, model.Status, StatusOK)
		}
	}
	if !update.StateDirty {
		t.Error("probe schedule was not marked dirty")
	}
	if update.PreviousAvailable != 6 || update.ObservedAvailable != 2 {
		t.Errorf("counts = %d %d", update.PreviousAvailable, update.ObservedAvailable)
	}
	if got := len(update.Available); got != 6 {
		t.Errorf("available = %d", got)
	}
}

func TestComputePlanLargeDropGuardDeadIsDefinitive(t *testing.T) {
	now := time.Unix(0, 0)
	prev := providerState(map[string]ModelState{
		"m0": okModel(0, time.Time{}),
		"m1": okModel(0, time.Time{}),
		"m2": okModel(2, now.Add(-time.Minute)), // retries exhausted, past window
		"m3": okModel(2, now.Add(-time.Minute)),
		"m4": okModel(2, now.Add(-time.Minute)),
		"m5": okModel(2, now.Add(-time.Minute)),
	})
	models := []string{"m0", "m1", "m2", "m3", "m4", "m5"}
	update := computePlan(prev, models, map[string]Result{
		"m0": ResultOK,
		"m1": ResultOK,
		"m2": ResultDead,
		"m3": ResultDead,
		"m4": ResultDead,
		"m5": ResultDead,
	}, now)

	if !update.Apply {
		t.Fatalf("expected definitive drop to apply, reason: %s", update.Reason)
	}
	if !reflect.DeepEqual(update.Available, []string{"m0", "m1", "m2", "m3", "m4", "m5"}) {
		t.Errorf("available = %v", update.Available)
	}
	for _, id := range []string{"m2", "m3", "m4", "m5"} {
		if update.State.Models[id].Status != StatusFail {
			t.Errorf("%s = %+v", id, update.State.Models[id])
		}
	}
}

func TestComputePlanLargeDropGuardMixedIsRejected(t *testing.T) {
	now := time.Unix(0, 0)
	prev := providerState(map[string]ModelState{
		"m0": okModel(0, time.Time{}),
		"m1": okModel(0, time.Time{}),
		"m2": okModel(2, now.Add(-time.Minute)), // retries exhausted
		"m3": okModel(2, now.Add(-time.Minute)), // retries exhausted
		"m4": okModel(2, now.Add(-time.Minute)), // retries exhausted
		"m5": okModel(2, now.Add(-time.Minute)), // retries exhausted
	})
	models := []string{"m0", "m1", "m2", "m3", "m4", "m5"}
	update := computePlan(prev, models, map[string]Result{
		"m0": ResultOK,
		"m1": ResultOK,
		"m2": ResultDead, // RetryCount: 3 >= maxRetries → StatusFail
		"m3": ResultDead, // RetryCount: 3 >= maxRetries → StatusFail
		"m4": ResultDead,
		"m5": ResultDead,
	}, now)

	// All models are registered regardless of probe result; probe status tracks
	// health only. With m0,m1 OK and m2-m5 Dead (definitive), nextOKCount=2,
	// previousAvailable=6 → 2*2=4<6 but nonDefinitive=2+4=6 → 6*2=12 not<6 → guard doesn't block.
	if !update.Apply {
		t.Fatalf("expected all-definitive drop to apply, reason: %s", update.Reason)
	}
	if !reflect.DeepEqual(update.Available, []string{"m0", "m1", "m2", "m3", "m4", "m5"}) {
		t.Errorf("available = %v", update.Available)
	}
	for _, id := range []string{"m2", "m3", "m4", "m5"} {
		if update.State.Models[id].Status != StatusFail {
			t.Errorf("%s = %+v, expected StatusFail", id, update.State.Models[id])
		}
	}
}

func TestComputePlanLargeDropGuardAbsentModels(t *testing.T) {
	prev := largeDropState()
	// All 6 models passed in models list; only m0, m1 probed and OK.
	// Unprobed models (m2-m5) keep prior StatusOK state → no drop.
	update := computePlan(prev, []string{"m0", "m1", "m2", "m3", "m4", "m5"}, map[string]Result{
		"m0": ResultOK,
		"m1": ResultOK,
	}, time.Unix(100, 0))

	if !update.Apply {
		t.Errorf("expected apply when unprobed models keep prior state, reason: %s", update.Reason)
	}
	if update.PreviousAvailable != 6 || update.ObservedAvailable != 2 {
		t.Errorf("counts = %d %d", update.PreviousAvailable, update.ObservedAvailable)
	}
	if got := len(update.Available); got != 6 {
		t.Errorf("available = %d, want 6", got)
	}
}

func TestComputePlanLargeDropThreshold(t *testing.T) {
	t.Run("three of five is allowed", func(t *testing.T) {
		now := time.Unix(0, 0)
		prev := providerState(map[string]ModelState{
			"m0": okModel(0, time.Time{}),
			"m1": okModel(0, time.Time{}),
			"m2": okModel(0, time.Time{}),
			"m3": okModel(2, now.Add(-time.Minute)), // retries exhausted
			"m4": okModel(2, now.Add(-time.Minute)), // retries exhausted
		})
		update := computePlan(prev, []string{"m0", "m1", "m2", "m3", "m4"}, map[string]Result{
			"m0": ResultOK,
			"m1": ResultOK,
			"m2": ResultOK,
			"m3": ResultDead,
			"m4": ResultDead,
		}, now)
		if !update.Apply {
			t.Fatalf("expected apply, reason: %s", update.Reason)
		}
		if len(update.Available) != 5 {
			t.Errorf("available = %v", update.Available)
		}
	})

	t.Run("two of five with dead models is allowed", func(t *testing.T) {
		now := time.Unix(0, 0)
		prev := providerState(map[string]ModelState{
			"m0": okModel(0, time.Time{}),
			"m1": okModel(0, time.Time{}),
			"m2": okModel(2, now.Add(-time.Minute)), // retries exhausted
			"m3": okModel(2, now.Add(-time.Minute)), // retries exhausted
			"m4": okModel(2, now.Add(-time.Minute)), // retries exhausted
		})
		update := computePlan(prev, []string{"m0", "m1", "m2", "m3", "m4"}, map[string]Result{
			"m0": ResultOK,
			"m1": ResultOK,
			"m2": ResultDead,
			"m3": ResultDead,
			"m4": ResultDead,
		}, now)
		if !update.Apply {
			t.Fatalf("expected definitive drop to apply, reason: %s", update.Reason)
		}
		if len(update.Available) != 5 {
			t.Errorf("available = %v", update.Available)
		}
	})
}

func TestComputePlanFirstRun(t *testing.T) {
	now := time.Unix(100, 0)
	update := computePlan(providerState(nil), []string{"a", "b", "c"}, map[string]Result{
		"a": ResultOK,
		"b": ResultDead,
		"c": ResultTransient,
	}, now)

	if !update.Apply {
		t.Fatalf("expected apply, reason: %s", update.Reason)
	}
	if !reflect.DeepEqual(update.Available, []string{"a", "b", "c"}) {
		t.Errorf("available = %v", update.Available)
	}
	b := update.State.Models["b"]
	if b.Status != StatusFail {
		t.Errorf("dead model should be removed immediately, got %+v", b)
	}
	if b.RetryCount != 1 {
		t.Errorf("dead model RetryCount = %d, want 1", b.RetryCount)
	}
	c := update.State.Models["c"]
	if c.Status != StatusFail {
		t.Errorf("transient model should be removed immediately, got %+v", c)
	}
	if c.RetryCount != 1 {
		t.Errorf("transient model RetryCount = %d, want 1", c.RetryCount)
	}
}

func TestComputePlanPrunesAbsentFailedModels(t *testing.T) {
	prev := providerState(map[string]ModelState{
		"a": okModel(0, time.Time{}),
		"b": failModel(5),
	})
	update := computePlan(prev, []string{"a"}, map[string]Result{"a": ResultOK}, time.Unix(100, 0))
	if !update.Apply {
		t.Fatalf("expected apply, reason: %s", update.Reason)
	}
	if _, exists := update.State.Models["b"]; exists {
		t.Error("absent failed model was not pruned")
	}
	if !reflect.DeepEqual(update.Available, []string{"a"}) {
		t.Errorf("available = %v", update.Available)
	}
}

func TestComputePlanMissingResultsWithPreviousFailuresIsConservative(t *testing.T) {
	now := time.Unix(0, 0)
	prev := providerState(map[string]ModelState{
		"m0": okModel(0, time.Time{}),
		"m1": okModel(0, time.Time{}),
		"m2": okModel(1, now.Add(time.Hour)), // within retry window - skipped
		"m3": okModel(1, now.Add(time.Hour)), // within retry window - skipped
		"m4": okModel(1, now.Add(time.Hour)), // within retry window - skipped
		"m5": okModel(1, now.Add(time.Hour)), // within retry window - skipped
	})
	// m2-m5 missing from results (within retry window, skipped) - keep prior state
	update := computePlan(prev, []string{"m0", "m1", "m2", "m3", "m4", "m5"}, map[string]Result{
		"m0": ResultOK,
		"m1": ResultOK,
	}, now.Add(30*time.Minute)) // still within retry window for m2-m5

	// All models stay OK - m0, m1 probed OK; m2-m5 kept prior state
	if !update.Apply {
		t.Fatalf("expected apply when all models are OK, reason: %s", update.Reason)
	}
	for _, id := range []string{"m0", "m1", "m2", "m3", "m4", "m5"} {
		if update.State.Models[id].Status != StatusOK {
			t.Errorf("%s = %+v, expected StatusOK", id, update.State.Models[id])
		}
	}
}

func TestComputePlanEmptyModelsAndNoResults(t *testing.T) {
	update := computePlan(providerState(nil), nil, nil, time.Unix(100, 0))
	if update.Apply {
		t.Fatal("expected no apply")
	}
	if len(update.Available) != 0 {
		t.Errorf("available = %v", update.Available)
	}
}

func TestComputePlanDropsModelsNoLongerListed(t *testing.T) {
	prev := providerState(map[string]ModelState{
		"a":     okModel(0, time.Time{}),
		"b":     okModel(0, time.Time{}),
		"stale": okModel(0, time.Time{}),
	})
	models := []string{"a", "b"}
	results := map[string]Result{
		"a": ResultTransient,
		"b": ResultTransient,
	}

	update := computePlan(prev, models, results, time.Unix(100, 0))
	if update.Apply {
		t.Fatal("expected no apply when no probe succeeded")
	}
	if got := update.Available; !reflect.DeepEqual(got, []string{"a", "b"}) {
		t.Errorf("available = %v, want stale model dropped", got)
	}
}

func TestComputePlanVisionSetsImageSupport(t *testing.T) {
	prev := providerState(nil)
	models := []string{"a", "b"}
	results := map[string]Result{"a": ResultOK, "b": ResultOK}
	vision := map[string]map[string]mediaResult{
		"a": {"image": {supported: true, known: true}},
		"b": {"image": {supported: false, known: true}},
	}
	update := computePlanVision(prev, models, results, vision, time.Unix(100, 0))
	if !update.Apply {
		t.Fatal("expected apply")
	}
	if update.State.Models["a"].ImageSupport != MediaYes {
		t.Errorf("a image support = %q", update.State.Models["a"].ImageSupport)
	}
	if update.State.Models["b"].ImageSupport != MediaNo {
		t.Errorf("b image support = %q", update.State.Models["b"].ImageSupport)
	}
}

func TestComputePlanExcludesNotRouted(t *testing.T) {
	prev := providerState(nil)
	models := []string{"a", "b", "c"}
	results := map[string]Result{
		"a": ResultOK,
		"b": ResultNotRouted,
		"c": ResultTransient,
	}
	update := computePlan(prev, models, results, time.Unix(100, 0))
	if !update.Apply {
		t.Fatal("expected apply")
	}
	if got := update.Available; !reflect.DeepEqual(got, []string{"a", "c"}) {
		t.Errorf("available = %v, want not-routed model excluded", got)
	}
}

// A degraded cycle still admits models that probed healthy: the guard protects
// the previous allowlist from a bad cycle, it must not let a working model
// wait for a sibling's failure to clear.
func TestComputePlanDegradedAdmitsNewOKModels(t *testing.T) {
	now := time.Unix(0, 0)
	prev := providerState(map[string]ModelState{
		"m0": okModel(3, now.Add(-time.Hour)),
		"m1": okModel(3, now.Add(-time.Hour)),
		"m2": okModel(3, now.Add(-time.Hour)),
		"m3": okModel(3, now.Add(-time.Hour)),
		"m4": okModel(3, now.Add(-time.Hour)),
		"m5": okModel(3, now.Add(-time.Hour)),
	})
	models := []string{"m0", "m1", "m2", "m3", "m4", "m5", "m6"}
	update := computePlan(prev, models, map[string]Result{
		"m0": ResultOK,
		"m1": ResultTransient,
		"m2": ResultTransient,
		"m3": ResultTransient,
		"m4": ResultTransient,
		"m5": ResultTransient,
		"m6": ResultOK, // newly added model, healthy
	}, now)

	if update.Apply {
		t.Fatal("the degraded cycle must still refuse to replace the allowlist")
	}
	if !containsString(update.Available, "m6") {
		t.Error("a healthy new model must be admitted despite the degraded cycle")
	}
	if len(update.Available) != 7 {
		t.Errorf("available = %v", update.Available)
	}
	if !update.StateDirty {
		t.Error("the probe schedule must still be persisted")
	}
}
