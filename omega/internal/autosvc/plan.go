package autosvc

import (
	"fmt"
	"time"
)

const (
	// failureBackoffBase is the delay before a failing model is probed again.
	failureBackoffBase = 5 * time.Minute
	// failureBackoffMax caps the exponential failure backoff.
	failureBackoffMax = 60 * time.Minute
	// defaultHealthyRecheck is how long a healthy model keeps its verified
	// state before it is probed again.
	defaultHealthyRecheck = time.Hour
)

// retryBackoff returns the delay before the next retry attempt for a model.
// The delay doubles with every consecutive failure and is capped, so a model
// that keeps failing is retried without hammering the provider.
func retryBackoff(retryCount int) time.Duration {
	if retryCount < 1 {
		retryCount = 1
	}
	delay := failureBackoffBase
	for i := 1; i < retryCount; i++ {
		delay *= 2
		if delay >= failureBackoffMax {
			return failureBackoffMax
		}
	}
	return delay
}

type plan struct {
	Apply             bool
	Reason            string
	State             ProviderState
	Available         []string
	ObservedAvailable int
	PreviousAvailable int
	// StateDirty marks a state whose probe schedule changed even though the
	// allowlist was not rewritten. The schedule still has to be persisted,
	// otherwise the same models are probed again on every cycle.
	StateDirty bool
	// Deferred marks an apply that was skipped because there was nothing to
	// do or the provider is transiently unavailable: no model was due for
	// probing, or no probe succeeded and the previous allowlist was kept.
	// A deferred pass is a normal outcome (the overloaded provider is asked
	// again next cycle), not a cycle failure.
	Deferred bool
}

// listedOK returns the OK model IDs from prev that are still present in the
// provider's current model list. Models no longer returned by the endpoint
// (e.g. preview-only or paid models outside the free NVIDIA endpoints) are
// dropped so they are not loaded into Crush.
func listedOK(prev ProviderState, models []string) []string {
	listed := make(map[string]struct{}, len(models))
	for _, id := range models {
		listed[id] = struct{}{}
	}
	ids := prev.OKIDs()
	kept := ids[:0]
	for _, id := range ids {
		if _, ok := listed[id]; ok {
			kept = append(kept, id)
		}
	}
	return kept
}

// backoffState keeps the recorded model status but pushes the next probe
// attempt into the future. It is used when a cycle is not conclusive: the
// allowlist stays as it is, but the daemon must not re-probe the same models
// on every cycle.
func backoffState(prev ProviderState, results map[string]Result, now time.Time, recheck time.Duration) ProviderState {
	next := prev
	next.UpdatedAt = now
	if next.Models == nil {
		next.Models = make(map[string]ModelState)
	}
	for id, result := range results {
		ms, ok := next.Models[id]
		if !ok {
			continue
		}
		ms.CheckedAt = now
		switch result {
		case ResultOK:
			ms.RetryCount = 0
			ms.NextRetry = now.Add(recheck)
		case ResultOverloaded:
			ms.NextRetry = now.Add(retryBackoff(1))
		default:
			ms.RetryCount++
			ms.NextRetry = now.Add(retryBackoff(ms.RetryCount))
		}
		next.Models[id] = ms
	}
	return next
}

func computePlan(prev ProviderState, models []string, results map[string]Result, now time.Time) plan {
	return computePlanVision(prev, models, results, nil, now)
}

func computePlanVision(prev ProviderState, models []string, results map[string]Result, media map[string]map[string]mediaResult, now time.Time) plan {
	return computePlanTimed(prev, models, results, media, now, defaultHealthyRecheck)
}

// computePlanTimed builds the next provider state. Healthy models are not
// probed again until their recheck window elapses, and failing models wait
// for an exponential backoff. Without this the daemon re-probed every model
// on every cycle, which saturated the NVIDIA router queue and made Crush
// sessions fail with 503 "Overloaded" responses.
func computePlanTimed(prev ProviderState, models []string, results map[string]Result, media map[string]map[string]mediaResult, now time.Time, recheck time.Duration) plan {
	return computePlanTimedWithErrors(prev, models, results, media, now, recheck, nil)
}

// computePlanTimedWithErrors is computePlanTimed plus the provider's own
// failure text per model, so a model the catalog lists but this account cannot
// serve keeps an explanation instead of silently vanishing.
func computePlanTimedWithErrors(prev ProviderState, models []string, results map[string]Result, media map[string]map[string]mediaResult, now time.Time, recheck time.Duration, prober *Prober) plan {
	failureReason := func(id string, result Result) string {
		if prober == nil {
			return ""
		}
		return prober.ModelError(id)
	}
	if recheck <= 0 {
		recheck = defaultHealthyRecheck
	}
	sanitizeState(&prev)
	previousAvailable := prev.OKCount()

	// setMediaSupport records conclusive probe results on a model state.
	setMediaSupport := func(ms *ModelState, id string, media map[string]map[string]mediaResult) {
		if modelMedia, ok := media[id]; ok {
			if im, known := modelMedia["image"]; known && im.known {
				if im.supported {
					ms.ImageSupport = MediaYes
				} else {
					ms.ImageSupport = MediaNo
				}
			}
			if am, known := modelMedia["audio"]; known && am.known {
				if am.supported {
					ms.AudioSupport = MediaYes
				} else {
					ms.AudioSupport = MediaNo
				}
			}
			if vm, known := modelMedia["video"]; known && vm.known {
				if vm.supported {
					ms.VideoSupport = MediaYes
				} else {
					ms.VideoSupport = MediaNo
				}
			}
		}
	}

	successes := 0
	for _, id := range models {
		if results[id] == ResultOK {
			successes++
		}
	}

	if len(results) == 0 {
		return plan{
			Apply:             false,
			Reason:            "no models due for probing",
			Deferred:          true,
			State:             prev,
			Available:         listedOK(prev, models),
			ObservedAvailable: previousAvailable,
			PreviousAvailable: previousAvailable,
		}
	}

	if successes == 0 {
		return plan{
			Apply:             false,
			Reason:            "no successful probes; previous allowlist kept",
			Deferred:          true,
			State:             backoffState(prev, results, now, recheck),
			Available:         listedOK(prev, models),
			ObservedAvailable: 0,
			PreviousAvailable: previousAvailable,
			StateDirty:        len(results) > 0,
		}
	}

	next := ProviderState{
		UpdatedAt: now,
		Models:    make(map[string]ModelState, len(models)),
	}

	for _, id := range models {
		result, ok := results[id]
		if !ok {
			// Model was not probed (skipped due to retry window). Keep prior state unchanged.
			if prior, hadPrior := prev.Models[id]; hadPrior {
				next.Models[id] = prior
			} else {
				next.Models[id] = ModelState{Status: StatusFail, Type: classifyModel(id), CheckedAt: now}
			}
			continue
		}
		prior, hadPrior := prev.Models[id]
		mediaCheckedAt := prior.MediaCheckedAt
		if _, probed := media[id]; probed {
			mediaCheckedAt = now
		}

		switch result {
		case ResultOK:
			ms := ModelState{
				Type:                classifyModel(id),
				Status:              StatusOK,
				ConsecutiveFailures: 0,
				CheckedAt:           now,
				RetryCount:          0,
				NextRetry:           now.Add(recheck),
				MediaCheckedAt:      mediaCheckedAt,
			}
			setMediaSupport(&ms, id, media)
			next.Models[id] = ms
		case ResultDead:
			// A model that doesn't respond to a prompt is immediately removed
			// from the allowlist. It gets a fresh chance after the backoff.
			retry := nextRetryCount(prior, hadPrior)
			ms := ModelState{
				Type:                classifyModel(id),
				Status:              StatusFail,
				ConsecutiveFailures: prior.ConsecutiveFailures + 1,
				CheckedAt:           now,
				RetryCount:          retry,
				NextRetry:           now.Add(retryBackoff(retry)),
				MediaCheckedAt:      mediaCheckedAt,
				LastError:           failureReason(id, result),
			}
			setMediaSupport(&ms, id, media)
			next.Models[id] = ms
		case ResultAuth:
			if hadPrior {
				next.Models[id] = prior
			} else {
				next.Models[id] = ModelState{
					Status: StatusFail, Type: classifyModel(id), CheckedAt: now, Excluded: true,
					RetryCount: prior.RetryCount + 1, NextRetry: now.Add(retryBackoff(prior.RetryCount + 1)),
				}
			}
		case ResultOverloaded:
			// The provider queue was saturated. That is an endpoint condition,
			// not a model failure, so the previous state is kept and the model
			// is retried after the backoff.
			if hadPrior {
				retry := prior.RetryCount + 1
				ms := prior
				ms.CheckedAt = now
				ms.RetryCount = retry
				ms.NextRetry = now.Add(retryBackoff(retry))
				next.Models[id] = ms
			} else {
				next.Models[id] = ModelState{
					Type:       classifyModel(id),
					Status:     StatusFail,
					CheckedAt:  now,
					RetryCount: 1,
					NextRetry:  now.Add(retryBackoff(1)),
				}
			}
		case ResultNotRouted:
			// 404/410: the endpoint does not serve this id with this key. The
			// model is excluded so the offline writers (write-rc, the model
			// list refresh, the limit re-check) cannot resurrect it, and the
			// provider's own reason is kept for the allowlist annotation.
			retry := nextRetryCount(prior, hadPrior)
			ms := ModelState{
				Type:           classifyModel(id),
				Status:         StatusFail,
				Excluded:       true,
				CheckedAt:      now,
				RetryCount:     retry,
				NextRetry:      now.Add(retryBackoff(retry)),
				MediaCheckedAt: mediaCheckedAt,
				LastError:      failureReason(id, result),
			}
			setMediaSupport(&ms, id, media)
			next.Models[id] = ms
		default: // transient
			// A model that does not answer right now is removed from the
			// allowlist until it does; the backoff grows with each failure.
			retry := nextRetryCount(prior, hadPrior)
			ms := ModelState{
				Type:                classifyModel(id),
				Status:              StatusFail,
				ConsecutiveFailures: prior.ConsecutiveFailures + 1,
				CheckedAt:           now,
				RetryCount:          retry,
				NextRetry:           now.Add(retryBackoff(retry)),
				MediaCheckedAt:      mediaCheckedAt,
				LastError:           failureReason(id, result),
			}
			setMediaSupport(&ms, id, media)
			next.Models[id] = ms
		}
	}

	// Guard against a single bad cycle wiping out the allowlist: if more than
	// half of previously available models fail the probe with a non-definitive
	// result, keep the previous allowlist. Models that were definitively dead
	// are excluded from this check.
	if previousAvailable >= 5 {
		nextOKCount := 0
		for _, ms := range next.Models {
			if ms.Status == StatusOK {
				nextOKCount++
			}
		}
		if nextOKCount*2 < previousAvailable {
			deadCount := 0
			for _, result := range results {
				if result == ResultDead || result == ResultNotRouted {
					deadCount++
				}
			}
			nonDefinitive := nextOKCount + deadCount
			if nonDefinitive*2 < previousAvailable {
				// The previous allowlist is protected from a bad cycle, but
				// models that DID probe healthy are still added: withholding
				// them hides a working model behind a sibling's failure until
				// the next full cycle.
				available := listedOK(prev, models)
				for _, id := range models {
					if results[id] != ResultOK {
						continue
					}
					if containsString(available, id) {
						continue
					}
					available = append(available, id)
				}
				return plan{
					Apply:             false,
					Reason:            fmt.Sprintf("degraded: %d of %d models probe OK; previous allowlist kept, %d new models admitted", nextOKCount, previousAvailable, len(available)-len(listedOK(prev, models))),
					State:             backoffState(prev, results, now, recheck),
					Available:         available,
					ObservedAvailable: successes,
					PreviousAvailable: previousAvailable,
					StateDirty:        len(results) > 0,
				}
			}
		}
	}

	// Models returned by the endpoint are registered in Crush, EXCEPT those
	// definitively outside what this key can serve: not routed/EOL (404/410)
	// or unauthorized (401/403 without a prior OK). A 400/422 probe failure
	// may just be parameter incompatibility, so those models stay available.
	available := make([]string, 0, len(models))
	for _, id := range models {
		result, probed := results[id]
		if !probed {
			available = append(available, id)
			continue
		}
		if result == ResultNotRouted {
			continue
		}
		if result == ResultAuth {
			if prior, ok := prev.Models[id]; !ok || prior.Status != StatusOK {
				continue
			}
		}
		available = append(available, id)
	}
	return plan{
		Apply:             true,
		Reason:            "applied",
		State:             next,
		Available:         available,
		ObservedAvailable: successes,
		PreviousAvailable: previousAvailable,
	}
}

// nextRetryCount is the retry counter a failing model carries into its next
// state: one more than the prior count, or one when the model fails for the
// first time. The healthy branch of the plan resets the count when the model
// answers again.
func nextRetryCount(prior ModelState, hadPrior bool) int {
	if !hadPrior || prior.RetryCount < 0 {
		return 1
	}
	return prior.RetryCount + 1
}
