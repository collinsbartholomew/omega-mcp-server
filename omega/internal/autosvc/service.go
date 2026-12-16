package autosvc

import (
	"context"
	"encoding/json"
	"fmt"
	"log/slog"
	"net/http"
	"os"
	"path/filepath"
	"runtime/debug"
	"strings"
	"sync"
	"time"
)

type Service struct {
	cfg    Config
	logger *slog.Logger
	client *http.Client
	now    func() time.Time

	lastFullRerun time.Time
	fullRerunPath string

	mediaFixMu sync.Mutex

	probeSlots chan struct{}
	pauseMu    sync.Mutex
	paused     map[string]time.Time

	mediaMu      sync.Mutex
	mediaChecked map[string]time.Time
}

func NewService(cfg Config, logger *slog.Logger) (*Service, error) {
	if err := ensureStateDirs(cfg); err != nil {
		return nil, err
	}
	if err := ensureConfigDir(cfg); err != nil {
		return nil, err
	}

	s := &Service{
		cfg:           cfg,
		logger:        logger,
		client:        newHTTPClient(cfg.Concurrency),
		now:           time.Now,
		fullRerunPath: filepath.Join(cfg.StateDir, "full-rerun.json"),
		probeSlots:    make(chan struct{}, probeSlotLimit(cfg.MaxProbeConcurrency)),
		paused:        map[string]time.Time{},
		mediaChecked:  map[string]time.Time{},
	}

	if err := s.loadLastFullRerun(); err != nil {
		logger.Warn("could not load last full rerun time", "error", err)
	}

	return s, nil
}

// probeSlotLimit returns the number of probe requests that may be in flight
// at the same time across all providers.
func probeSlotLimit(configured int) int {
	if configured < 1 {
		return 6
	}
	return configured
}

// providerPaused reports whether a provider is in an overload cooldown.
func (s *Service) providerPaused(providerID string) (time.Time, bool) {
	s.pauseMu.Lock()
	defer s.pauseMu.Unlock()
	until, ok := s.paused[providerID]
	if !ok {
		return time.Time{}, false
	}
	if !s.now().Before(until) {
		delete(s.paused, providerID)
		return time.Time{}, false
	}
	return until, true
}

// pauseProvider puts a provider on hold after the endpoint reported an
// overload, so the daemon stops adding pressure while it recovers.
func (s *Service) pauseProvider(providerID string, until time.Time) {
	s.pauseMu.Lock()
	defer s.pauseMu.Unlock()
	s.paused[providerID] = until
}

// mediaCheckKey namespaces the per-model media probe timestamp by provider.
func mediaCheckKey(providerID, modelID string) string {
	return providerID + "/" + modelID
}

// mediaCheckedAt returns the most recent media probe attempt for a model. It
// combines the persisted state with the in-process record: a cycle that ends
// without applying its plan does not write the state file, and without the
// in-process record every following cycle would probe media again.
func (s *Service) mediaCheckedAt(providerID, modelID string, prior time.Time) time.Time {
	s.mediaMu.Lock()
	defer s.mediaMu.Unlock()
	if recorded, ok := s.mediaChecked[mediaCheckKey(providerID, modelID)]; ok && recorded.After(prior) {
		return recorded
	}
	return prior
}

// recordMediaChecked marks a media probe attempt for a model.
func (s *Service) recordMediaChecked(providerID, modelID string, at time.Time) {
	s.mediaMu.Lock()
	defer s.mediaMu.Unlock()
	s.mediaChecked[mediaCheckKey(providerID, modelID)] = at
}

func (s *Service) loadLastFullRerun() error {
	data, err := readLimited(s.fullRerunPath, 8<<20)
	if err != nil {
		if os.IsNotExist(err) {
			return nil
		}
		return err
	}
	var t time.Time
	if err := json.Unmarshal(data, &t); err != nil {
		return err
	}
	s.lastFullRerun = t
	return nil
}

func (s *Service) saveLastFullRerun() error {
	data, err := json.MarshalIndent(s.lastFullRerun, "", "  ")
	if err != nil {
		return err
	}
	data = append(data, '\n')
	return atomicWrite(s.fullRerunPath, data, 0o600)
}

// resetRetryState clears RetryCount and NextRetry for all models so every model
// gets a fresh chance on the next probe cycle. Called during full rerun.
func resetRetryState(state *ProviderState) {
	if state.Models == nil {
		return
	}
	for id, model := range state.Models {
		model.RetryCount = 0
		model.NextRetry = time.Time{}
		state.Models[id] = model
	}
}

func (s *Service) RunCycle(ctx context.Context) CycleReport {
	start := s.now()
	cycleCtx, cancel := context.WithTimeout(ctx, s.cfg.ProbeTimeout)
	defer cancel()

	fullRerun := false
	if !s.lastFullRerun.IsZero() && s.cfg.FullRerunInterval > 0 {
		if start.Sub(s.lastFullRerun) >= s.cfg.FullRerunInterval {
			fullRerun = true
		}
	}

	reports := make([]ProviderReport, len(s.cfg.Providers))
	var workers sync.WaitGroup

	for index, provider := range s.cfg.Providers {
		workers.Go(func() {
			defer func() {
				if recovered := recover(); recovered != nil {
					s.logger.Error("provider cycle panicked",
						"provider", provider.ID,
						"panic", fmt.Sprint(recovered),
						"stack", string(debug.Stack()),
					)
					message := fmt.Sprintf("internal error: %v", recovered)
					reports[index] = ProviderReport{
						ID:     provider.ID,
						Name:   provider.Name,
						Reason: "internal error",
						Error:  &message,
					}
				}
			}()

			providerTimeout := s.cfg.ProviderTimeout
			if providerTimeout <= 0 {
				providerTimeout = s.cfg.ProbeTimeout
			}
			providerCtx, providerCancel := context.WithTimeout(cycleCtx, providerTimeout)
			defer providerCancel()

			// Full rerun: clear retry state so all models get re-probed.
			if fullRerun {
				s.logger.Info("full rerun: clearing retry state for all models", "provider", provider.ID)
				previous, _ := loadProviderState(s.cfg, provider, s.logger)
				resetRetryState(&previous)
				if err := saveProviderState(filepath.Join(s.cfg.ProviderDir, provider.ID+".state.json"), previous); err != nil {
					s.logger.Warn("could not save reset state", "provider", provider.ID, "error", err)
				}
			}

			report := s.runProvider(ctx, providerCtx, provider, start, fullRerun)

			reports[index] = report
		})
	}

	workers.Wait()
	duration := s.now().Sub(start)
	duration = max(duration, 0)

	if fullRerun {
		s.lastFullRerun = start
		if err := s.saveLastFullRerun(); err != nil {
			s.logger.Warn("could not save last full rerun time", "error", err)
		}
	}

	return CycleReport{
		StartedAt: start,
		Duration:  duration,
		Providers: reports,
		TimedOut:  cycleCtx.Err() == context.DeadlineExceeded,
	}
}

// WriteAllowlists regenerates every provider's Crush allowlist from its
// current state without contacting the API. State keys are exactly the models
// the provider's endpoint last listed, so the output matches what a full
// cycle would write, including vision flags and attachment limits.
func (s *Service) WriteAllowlists() error {
	var errs []string
	for _, provider := range s.cfg.Providers {
		state, _ := loadProviderState(s.cfg, provider, s.logger)
		available := make([]string, 0, len(state.Models))
		for id, model := range state.Models {
			if model.Excluded {
				continue // the provider does not serve this id with this key
			}
			available = append(available, id)
		}
		meta := metaFromState(state)
		meta.KeepLimited = !s.cfg.DropLimitedModels
		rcContent := buildAllowlistMeta(provider, available, meta)
		expected := allowlistExpectation(available, meta, meta.KeepLimited)
		if err := validateRC(rcContent, provider.ID, expected); err != nil {
			s.logger.Error("generated allowlist failed validation", "provider", provider.ID, "error", err)
			errs = append(errs, provider.ID+": "+err.Error())
			continue
		}
		path := filepath.Join(s.cfg.ConfigDir, provider.ID+"-models.rc")
		if err := atomicWrite(path, rcContent, 0o600); err != nil {
			s.logger.Error("could not write allowlist", "provider", provider.ID, "path", path, "error", err)
			errs = append(errs, provider.ID+": "+err.Error())
			continue
		}
		s.logger.Info("allowlist rewritten from state", "provider", provider.ID, "path", path, "chat_models", len(expected))
	}
	if len(errs) > 0 {
		return fmt.Errorf("write-rc failed: %s", strings.Join(errs, "; "))
	}
	return nil
}

// RunModelListRefresh is a lightweight cycle that only fetches the model list
// from each provider and immediately registers any NEW models in the allowlist
// (without probing them - probing happens in the next full cycle). This makes
// new models appear in Crush config within seconds instead of waiting for the
// full probe interval.
func (s *Service) RunModelListRefresh(ctx context.Context) {
	for _, provider := range s.cfg.Providers {
		select {
		case <-ctx.Done():
			return
		default:
		}
		s.refreshProviderModelList(ctx, provider)
	}
}

func (s *Service) refreshProviderModelList(ctx context.Context, provider Provider) {
	key, err := loadProviderKey(provider, s.logger)
	if err != nil {
		return
	}

	previous, _ := loadProviderState(s.cfg, provider, s.logger)

	prober := NewProber(s.client, provider.BaseURL, key)
	account := s.refreshAccountTier(ctx, provider, key, s.now())
	modelsCtx, cancel := context.WithTimeout(ctx, s.cfg.ModelsTimeout)
	catalog, err := prober.fetchModelCatalog(modelsCtx)
	cancel()
	prober.SetRoutes(catalog.Endpoints)
	if err != nil {
		s.logger.Warn("model list refresh failed", "provider", provider.ID, "error", err)
		return
	}
	models := allowedModels(catalog, account, policyFor(provider.ModelsPolicy, s.cfg.ModelsPolicy), provider.HasPricing)

	// Diff against the endpoint's current model list: models no longer listed
	// (preview-only or paid models outside the free NVIDIA endpoints) are
	// removed, new ones are registered.
	listed := make(map[string]struct{}, len(models))
	for _, id := range models {
		listed[id] = struct{}{}
	}
	var newModels, removed []string
	for _, id := range models {
		if _, exists := previous.Models[id]; !exists {
			newModels = append(newModels, id)
		}
	}
	for id := range previous.Models {
		if _, ok := listed[id]; !ok {
			removed = append(removed, id)
		}
	}
	// Keep only models still listed by the endpoint; add new ones as OK
	// (pending probe verification in the next full cycle).
	updated := previous
	if updated.Models == nil {
		updated.Models = make(map[string]ModelState)
	}
	for _, id := range removed {
		delete(updated.Models, id)
	}
	for _, id := range newModels {
		updated.Models[id] = ModelState{
			Status:    StatusOK, // registered immediately; probe verifies health later
			CheckedAt: s.now(),
		}
	}
	contextUpdates := applyCatalogMeta(&updated, catalog)
	if len(newModels) == 0 && len(removed) == 0 && contextUpdates == 0 {
		return
	}

	s.logger.Info("model catalog changed, refreshing allowlist",
		"provider", provider.ID,
		"new", newModels,
		"removed", removed,
		"context_updates", contextUpdates,
	)
	updated.UpdatedAt = s.now()

	// The allowlist is what the endpoint lists, minus models a previous cycle
	// proved this key cannot serve (not routed / unauthorized).
	allAvailable := make([]string, 0, len(models))
	for _, id := range models {
		if prior, ok := updated.Models[id]; ok && prior.Excluded {
			continue
		}
		allAvailable = append(allAvailable, id)
	}

	refreshMeta := metaFromState(updated)
	// The refresh path runs from the fast model-list tick; it must honour the
	// same drop_limited_models policy as every other writer, or the rc it
	// writes here disagrees with the probe cycle a minute later.
	refreshMeta.KeepLimited = !s.cfg.DropLimitedModels
	rcContent := buildAllowlistMeta(provider, allAvailable, refreshMeta)
	expected := allowlistExpectation(allAvailable, refreshMeta, refreshMeta.KeepLimited)
	if err := validateRC(rcContent, provider.ID, expected); err != nil {
		s.logger.Error("generated allowlist failed validation", "provider", provider.ID, "error", err)
		return
	}

	allowlistPath := filepath.Join(s.cfg.ConfigDir, provider.ID+"-models.rc")

	if err := atomicWrite(allowlistPath, rcContent, 0o600); err != nil {
		s.logger.Error("could not write refreshed allowlist", "provider", provider.ID, "error", err)
		return
	}

	statePath := filepath.Join(s.cfg.ProviderDir, provider.ID+".state.json")
	if err := saveProviderState(statePath, updated); err != nil {
		s.logger.Warn("could not save refreshed state", "provider", provider.ID, "error", err)
	}

	s.logger.Info("model list refreshed, new models registered",
		"provider", provider.ID,
		"total", len(models),
		"new", len(newModels),
		"available", len(allAvailable),
	)
}

func (s *Service) runProvider(parent, cycleCtx context.Context, provider Provider, now time.Time, fullRerun bool) ProviderReport {
	report := ProviderReport{
		ID:   provider.ID,
		Name: provider.Name,
	}

	key, err := loadProviderKey(provider, s.logger)
	if err != nil {
		message := err.Error()
		report.Reason = "skipped"
		report.Error = &message
		previous, _ := loadProviderState(s.cfg, provider, s.logger)
		report.Available = previous.OKCount()
		report.PreviousAvailable = report.Available
		return report
	}

	previous, source := loadProviderState(s.cfg, provider, s.logger)
	report.PreviousAvailable = previous.OKCount()
	report.Available = report.PreviousAvailable

	prober := NewProber(s.client, provider.BaseURL, key)
	prober.SetSlots(s.probeSlots)
	prober.SetMediaTimeout(time.Duration(s.cfg.MediaProbeTimeout))
	if provider.APIKeyHeader != "" {
		prober.SetAPIKeyHeader(provider.APIKeyHeader)
	}
	if len(provider.ExtraHeaders) > 0 {
		prober.SetExtraHeaders(provider.ExtraHeaders)
	}

	if until, paused := s.providerPaused(provider.ID); paused {
		report.Reason = "provider paused after overload"
		s.logger.Info("provider probe skipped after overload",
			"provider", provider.ID,
			"resume_in", until.Sub(now).String(),
		)
		return report
	}

	modelsCtx, cancelModels := context.WithTimeout(cycleCtx, s.cfg.ModelsTimeout)
	catalog, err := prober.fetchModelCatalog(modelsCtx)
	cancelModels()
	prober.SetRoutes(catalog.Endpoints)
	if err != nil {
		message := err.Error()
		report.Reason = "model list failed"
		report.Error = &message
		s.logger.Warn("provider model list failed", "provider", provider.ID, "error", message, "keeping", report.PreviousAvailable)
		return report
	}
	account := s.refreshAccountTier(cycleCtx, provider, key, now)
	report.Tier = string(account.Tier)
	models := allowedModels(catalog, account, policyFor(provider.ModelsPolicy, s.cfg.ModelsPolicy), provider.HasPricing)
	// A model the catalog serves from a non-chat endpoint (a judge/decision/
	// custom API route) cannot be registered as a chat model: Crush and every
	// other chat client can only speak chat/completions. It is excluded with
	// the provider's own reason so no writer registers it and the allowlist
	// explains why.
	for _, id := range catalog.NonChatModels() {
		reason := fmt.Sprintf("served only on POST %s, not a chat model", catalog.Endpoints[id])
		prior := previous.Models[id]
		if prior.Excluded && prior.LastError == reason {
			continue
		}
		prior.Excluded = true
		prior.LastError = reason
		if prior.Type == "" || prior.Type == TypeChat {
			prior.Type = classifyModel(id)
		}
		previous.Models[id] = prior
	}
	models = withoutExcludedNonChat(models, catalog)
	report.Total = len(models)

	// Filter models to probe: during full rerun, probe every model.
	// Otherwise, skip models that are within their retry backoff window.
	modelsToProbe := models
	if !fullRerun {
		modelsToProbe = nil
		for _, id := range models {
			prior, hadPrior := previous.Models[id]
			if !hadPrior {
				// New model - always probe
				modelsToProbe = append(modelsToProbe, id)
				continue
			}
			if prior.NextRetry.IsZero() || now.After(prior.NextRetry) {
				// Retry window has elapsed - probe again
				modelsToProbe = append(modelsToProbe, id)
			}
			// Otherwise: within retry window - skip probing, keep prior state
		}
	}

	// Media support costs three extra requests per model, so it is probed once
	// per media re-check window. An inconclusive probe (the provider did not
	// name the modality in its error) still counts as an attempt: re-running it
	// on every cycle kept the request rate high enough to saturate the NVIDIA
	// router queue and break concurrent Crush sessions.
	mediaTargets := map[string]bool{}
	for _, id := range modelsToProbe {
		prior, hadPrior := previous.Models[id]
		if !hadPrior {
			mediaTargets[id] = true
			continue
		}
		checked := s.mediaCheckedAt(provider.ID, id, prior.MediaCheckedAt)
		noVerdict := prior.ImageSupport == "" && prior.AudioSupport == "" && prior.VideoSupport == ""
		if noVerdict || checked.IsZero() || now.Sub(checked) >= s.cfg.MediaRecheckInterval {
			// A model with no verdict keeps its capability unknown, so it is
			// re-probed until one modality answers conclusively; consuming the
			// recheck window without a verdict hides the capability for hours.
			mediaTargets[id] = true
		}
	}

	results, media, timedOut := prober.probeAllFull(cycleCtx, modelsToProbe, s.cfg.Concurrency, mediaTargets)
	if !timedOut {
		// A model whose modality verdict is still unknown is NOT marked
		// checked: consuming the recheck window on an inconclusive probe hides
		// the capability for another six hours, which is exactly what the
		// media probe exists to establish.
		for id := range mediaTargets {
			if mediaConclusive(media, id) {
				s.recordMediaChecked(provider.ID, id, now)
			}
		}
	}
	if overloads := prober.Overloads(); overloads > 0 {
		s.pauseProvider(provider.ID, now.Add(s.cfg.OverloadCooldown))
		s.logger.Warn("provider endpoint reported overload",
			"provider", provider.ID,
			"overloaded_responses", overloads,
			"cooldown", s.cfg.OverloadCooldown.String(),
		)
	}
	if parent.Err() != nil {
		message := "shutdown before apply"
		report.Reason = "shutdown"
		report.Error = &message
		return report
	}

	// Catalog entries the policy or the account tier filtered out are recorded
	// with their reason, so the allowlist explains every absence.
	for id, reason := range filteredModels(catalog, account, policyFor(provider.ModelsPolicy, s.cfg.ModelsPolicy), provider.HasPricing) {
		if _, present := previous.Models[id]; !present {
			// Excluded keeps it out of the allowlist (it was never probed) and
			// the reason annotates why.
			previous.Models[id] = ModelState{Status: StatusFail, Excluded: true, LastError: reason}
		}
	}
	update := computePlanTimedWithErrors(previous, models, results, media, now, s.cfg.HealthyRecheckInterval, prober)
	report.ObservedAvailable = update.ObservedAvailable
	report.PreviousAvailable = update.PreviousAvailable

	if !update.Apply {
		message := update.Reason
		report.Reason = update.Reason
		report.Deferred = update.Deferred
		report.Error = &message
		report.Available = update.PreviousAvailable
		if update.StateDirty {
			// The allowlist stays as it is, but the probe schedule has to be
			// persisted: otherwise the same models are probed again on every
			// cycle and the provider never gets a break. Live limits observed
			// in this cycle are persisted too so the bridge can rotate away.
			recordProbeLimits(&update.State, prober, now, s.cfg)
			statePath := filepath.Join(s.cfg.ProviderDir, provider.ID+".state.json")
			if err := saveProviderState(statePath, update.State); err != nil {
				s.logger.Warn("could not save probe schedule", "provider", provider.ID, "error", err)
			}
		}
		s.logger.Warn("provider update not applied",
			"provider", provider.ID,
			"reason", update.Reason,
			"observed", update.ObservedAvailable,
			"previous", update.PreviousAvailable,
			"timed_out", timedOut,
		)
		return report
	}

	if parent.Err() != nil {
		message := "shutdown before apply"
		report.Reason = "shutdown"
		report.Error = &message
		return report
	}

	applyCatalogMeta(&update.State, catalog)
	recordProbeLimits(&update.State, prober, now, s.cfg)
	allowlistPath := filepath.Join(s.cfg.ConfigDir, provider.ID+"-models.rc")
	meta := metaFromState(update.State)
	meta.KeepLimited = !s.cfg.DropLimitedModels
	rcContent := buildAllowlistMeta(provider, update.Available, meta)

	expected := make(map[string]struct{}, len(update.Available))
	for _, id := range update.Available {
		if classifyModel(id) != TypeChat { // only chat models become "model add" lines
			continue
		}
		if _, limited := meta.Suppressed[id]; limited && !meta.KeepLimited {
			continue
		}
		expected[id] = struct{}{}
	}
	if err := validateRC(rcContent, provider.ID, expected); err != nil {
		message := fmt.Sprintf("invalid generated allowlist: %v", err)
		report.Reason = "allowlist validation failed"
		report.Error = &message
		report.Available = update.PreviousAvailable
		s.logger.Error("generated allowlist failed validation",
			"provider", provider.ID,
			"path", allowlistPath,
			"error", err,
		)
		// The allowlist is not replaced, but the probe schedule learned this
		// cycle must still be persisted: otherwise every model with a fresh
		// backoff is probed again on the next tick, which is exactly what the
		// backoff exists to prevent.
		s.persistSchedule(provider, update, prober, now)
		return report
	}

	if err := atomicWrite(allowlistPath, rcContent, 0o600); err != nil {
		message := fmt.Sprintf("write allowlist: %v", err)
		report.Reason = "allowlist write failed"
		report.Error = &message
		report.Available = update.PreviousAvailable
		s.logger.Error("could not write allowlist", "provider", provider.ID, "path", allowlistPath, "error", err)
		s.persistSchedule(provider, update, prober, now)
		return report
	}

	report.Applied = true
	report.Available = len(update.Available)
	report.Reason = "applied"

	statePath := filepath.Join(s.cfg.ProviderDir, provider.ID+".state.json")
	if err := saveProviderState(statePath, update.State); err != nil {
		message := fmt.Sprintf("write state: %v", err)
		report.Error = &message
		s.logger.Error("could not write state", "provider", provider.ID, "path", statePath, "error", err)
	} else if source == "legacy" {
		legacyPath := filepath.Join(s.cfg.ProviderDir, provider.ID+".status.tsv")
		if err := os.Rename(legacyPath, legacyPath+".migrated"); err != nil && !os.IsNotExist(err) {
			s.logger.Warn("could not archive legacy state", "path", legacyPath, "error", err)
		}
	}

	s.logger.Info("provider update applied",
		"provider", provider.ID,
		"total", report.Total,
		"observed", report.ObservedAvailable,
		"available", report.Available,
		"timed_out", timedOut,
	)
	return report
}

// allowedModels applies the registration policy to a catalog: free models are
// always eligible (unless the account's free allowance is spent); paid models
// only when the policy allows them and the account is on a paid plan.
// policyFor resolves the effective models policy: a family-level override
// wins, the global setting is the fallback.
func policyFor(familyPolicy, globalPolicy string) string {
	if strings.TrimSpace(familyPolicy) != "" {
		return strings.TrimSpace(familyPolicy)
	}
	return globalPolicy
}

func allowedModels(catalog modelCatalog, account AccountState, policy string, hasPricing bool) []string {
	allowPaid := strings.EqualFold(policy, "all")
	ids := make([]string, 0, len(catalog.IDs))
	for _, id := range catalog.IDs {
		free, known := catalog.Free[id]
		if !known {
			if hasPricing {
				free = strings.HasSuffix(id, ":free")
			} else {
				// Families without a free/paid split (NVIDIA) are free by
				// definition even though their catalog carries no pricing.
				free = true
			}
		}
		if !account.CanServe(free, id) {
			continue
		}
		if !free && !allowPaid {
			continue
		}
		ids = append(ids, id)
	}
	return ids
}

// filteredModels explains why a catalog entry was left out by allowedModels,
// so an absence is never silent: the reason reaches the state file and the
// allowlist annotation.
func filteredModels(catalog modelCatalog, account AccountState, policy string, hasPricing bool) map[string]string {
	allowPaid := strings.EqualFold(policy, "all")
	reasons := map[string]string{}
	for _, id := range catalog.IDs {
		free, known := catalog.Free[id]
		if !known {
			if hasPricing {
				free = strings.HasSuffix(id, ":free")
			} else {
				free = true
			}
		}
		switch {
		case !account.CanServe(free, id):
			reasons[id] = "account plan does not serve this model (tier/allowance)"
		case !free && !allowPaid:
			reasons[id] = "paid model under providers.models=free_only; set models=all to include it"
		}
	}
	return reasons
}

// recordProbeLimits copies model-level limits observed during probing into the
// persisted state so client configs can drop the model and the bridge can avoid
// the key/model combination until the limit lifts.
func recordProbeLimits(state *ProviderState, prober *Prober, now time.Time, cfg Config) {
	for id, limit := range prober.Limits() {
		until := limit.until
		if until.IsZero() || !until.After(now) {
			until = now.Add(cfg.LimitModelCooldown)
		}
		SetModelLimit(state, id, limit.kind, until, "provider "+limit.kind)
	}
}

// RunLimitRecheck re-tests models and accounts that are currently limited,
// clears the ones that recovered, persists the rest, and rewrites the client
// configs when anything changed. It is cheap: it probes only limited models.
func (s *Service) RunLimitRecheck(ctx context.Context) {
	now := s.now()
	for _, provider := range s.cfg.Providers {
		key, err := loadProviderKey(provider, s.logger)
		if err != nil {
			continue
		}
		state, _ := loadProviderState(s.cfg, provider, s.logger)
		limited := PendingModelLimits(state)
		account := loadAccountState(s.cfg, provider)
		accountLimited := account.LimitKind != "" && (account.LimitUntil.IsZero() || account.LimitUntil.After(now))
		if len(limited) == 0 && !accountLimited {
			continue
		}
		changed := false
		if len(limited) > 0 {
			prober := NewProber(s.client, provider.BaseURL, key)
			prober.SetSlots(s.probeSlots)
			prober.SetMediaTimeout(time.Duration(s.cfg.ProbeTimeout))
			for _, id := range limited {
				// A provider that accepts the connection and never answers must
				// not hang the limit watcher: each re-probe gets its own
				// deadline.
				probeCtx, cancelProbe := context.WithTimeout(ctx, time.Duration(s.cfg.ProbeTimeout))
				status := prober.probeOne(probeCtx, id)
				cancelProbe()
				switch status {
				case ResultOK:
					ClearModelLimit(&state, id)
					changed = true
				default:
					until := now.Add(s.cfg.LimitModelCooldown)
					kind := "rate"
					if limit, ok := prober.Limits()[id]; ok {
						if !limit.until.IsZero() {
							until = limit.until
						}
						if limit.kind != "" {
							kind = limit.kind
						}
					}
					SetModelLimit(&state, id, kind, until, "provider "+kind)
					changed = true
				}
			}
		}
		if accountLimited {
			fresh := s.refreshAccountTier(ctx, provider, key, now)
			if fresh.LimitKind == "" || !fresh.LimitUntil.After(now) ||
				(fresh.LimitUntil.IsZero() && now.Sub(account.CheckedAt) >= s.cfg.LimitAccountCooldown) {
				changed = true
			}
		}
		if changed {
			if err := saveProviderState(filepath.Join(s.cfg.ProviderDir, provider.ID+".state.json"), state); err != nil {
				s.logger.Warn("could not save limit state", "provider", provider.ID, "error", err)
				continue
			}
			if err := s.writeAllowlistFromState(provider, state); err != nil {
				s.logger.Warn("could not rewrite allowlist after limit change", "provider", provider.ID, "error", err)
				continue
			}
			s.logger.Info("provider limits re-checked", "provider", provider.ID, "limited_models", len(PendingModelLimits(state)))
		}
	}
}

// writeAllowlistFromState rebuilds and writes one provider's allowlist from
// persisted state (same rules as WriteAllowlists).
func (s *Service) writeAllowlistFromState(provider Provider, state ProviderState) error {
	available := make([]string, 0, len(state.Models))
	for id, model := range state.Models {
		if model.Excluded {
			continue
		}
		available = append(available, id)
	}
	meta := metaFromState(state)
	meta.KeepLimited = !s.cfg.DropLimitedModels
	rcContent := buildAllowlistMeta(provider, available, meta)
	expected := allowlistExpectation(available, meta, meta.KeepLimited)
	if err := validateRC(rcContent, provider.ID, expected); err != nil {
		return err
	}
	return atomicWrite(filepath.Join(s.cfg.ConfigDir, provider.ID+"-models.rc"), rcContent, 0o600)
}

// LoadAccountState exposes the persisted account tier/limit for other packages
// (the bridge reads it to rotate keys).
func LoadAccountState(cfg Config, provider Provider) AccountState {
	return loadAccountState(cfg, provider)
}

// LoadProviderState exposes the persisted model state for other packages.
func LoadProviderState(cfg Config, provider Provider, logger *slog.Logger) (ProviderState, string) {
	return loadProviderState(cfg, provider, logger)
}

// persistSchedule saves the probe schedule without touching the allowlist. It
// is the failure path of a cycle whose rc write was rejected or failed: the
// state (backoffs, retry counts, checked-at timestamps) is still worth
// keeping, and losing it re-probes the same models on the next cycle.
func (s *Service) persistSchedule(provider Provider, update plan, prober *Prober, now time.Time) {
	statePath := filepath.Join(s.cfg.ProviderDir, provider.ID+".state.json")
	if err := saveProviderState(statePath, update.State); err != nil {
		s.logger.Warn("could not persist probe schedule", "provider", provider.ID, "path", statePath, "error", err)
		return
	}
	recordProbeLimits(&update.State, prober, now, s.cfg)
}

// mediaConclusive reports whether at least one modality of the model got a
// definitive answer this cycle.
func mediaConclusive(media map[string]map[string]mediaResult, id string) bool {
	for _, result := range media[id] {
		if result.known {
			return true
		}
	}
	return false
}

// withoutExcludedNonChat drops the models the catalog serves from a non-chat
// endpoint, so they are never probed as chat models and never registered.
func withoutExcludedNonChat(models []string, catalog modelCatalog) []string {
	if len(catalog.NonChatModels()) == 0 {
		return models
	}
	skip := make(map[string]bool, len(catalog.Endpoints))
	for _, id := range catalog.NonChatModels() {
		skip[id] = true
	}
	out := make([]string, 0, len(models))
	for _, id := range models {
		if skip[id] {
			continue
		}
		out = append(out, id)
	}
	return out
}
