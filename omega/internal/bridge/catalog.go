package bridge

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"
)

// stateFileCache returns the parsed form of a persisted state file, reading
// and parsing it only when the stat changed since the cached copy. The daemon
// is the only writer, and it writes atomically, so mtime+size is a sound
// validity check. A request that cannot stat the file keeps the previous
// parse rather than dropping state: a transient read error should not read as
// "this account has no models".
func (s *Server) stateFileCache(path string) (persistedAccount, persistedProvider, bool) {
	if s.cfg.StateDir == "" {
		return persistedAccount{}, persistedProvider{}, false
	}
	info, err := os.Stat(path)
	if err != nil {
		return persistedAccount{}, persistedProvider{}, false
	}
	s.stateMu.Lock()
	defer s.stateMu.Unlock()
	if cached, ok := s.stateCache[path]; ok && cached.size == info.Size() && cached.modTime.Equal(info.ModTime()) {
		return cached.account, cached.provider, true
	}
	data, err := os.ReadFile(path)
	if err != nil {
		return persistedAccount{}, persistedProvider{}, false
	}
	entry := cachedStateFile{modTime: info.ModTime(), size: info.Size()}
	// Both files share one cache entry per path: an account file fails to
	// parse as a provider and vice versa, so a failed parse simply leaves
	// that half zero and the caller's type assertion decides which it wanted.
	_ = json.Unmarshal(data, &entry.account)
	_ = json.Unmarshal(data, &entry.provider)
	s.stateCache[path] = entry
	return entry.account, entry.provider, true
}

// loadAccountState reads the daemon's persisted tier/limit state for an account.
func (s *Server) loadAccountState(accountID string) persistedAccount {
	account, _, _ := s.stateFileCache(filepath.Join(s.cfg.StateDir, accountID+".account.json"))
	return account
}

// loadModelState reads the daemon's persisted model state for one model.
func (s *Server) loadModelState(accountID, model string) (persistedModel, bool) {
	_, provider, ok := s.stateFileCache(filepath.Join(s.cfg.StateDir, accountID+".state.json"))
	if !ok {
		return persistedModel{}, false
	}
	entry, ok := provider.Models[model]
	return entry, ok
}

// upstreamEntry mirrors the fields the bridge reads from GET /v1/models.
// The pricing block carries both spellings providers use (Token Harbor's
// *_usd_per_1m and Coarena's prompt/completion/input_cache_write) and both
// encodings (number or quoted string); Endpoint names a provider-specific
// route when the catalog declares one (100milionseek's /v1/systemone).
type upstreamEntry struct {
	ID            string           `json:"id"`
	Label         string           `json:"label"`
	Name          string           `json:"name"`
	Endpoint      string           `json:"endpoint"`
	ContextLength int              `json:"context_length"`
	ContextWindow int              `json:"context_window"`
	MaxOutput     int              `json:"max_output_tokens"`
	Pricing       *upstreamPricing `json:"pricing"`
}

// upstreamPricing is the per-model pricing block. A price that arrives as a
// JSON number or a JSON string keeps the safe assumption: absent or zero means
// free, an unreadable value means "not free" rather than free.
type upstreamPricing struct {
	Input      priceValue `json:"input_usd_per_1m"`
	Output     priceValue `json:"output_usd_per_1m"`
	CacheRead  priceValue `json:"cache_read_usd_per_1m"`
	CacheWrite priceValue `json:"cache_write_usd_per_1m"`
	Prompt     priceValue `json:"prompt"`
	Completion priceValue `json:"completion"`
	CacheInput priceValue `json:"input_cache_write"`
}

// allZero reports whether every price in the block is absent or zero, which is
// what a free-tier entry looks like. An unrecognised price field carries no
// value here, so a block of only-unknown fields reads as free, the safe
// direction for a family whose free models exist.
func (p *upstreamPricing) allZero() bool {
	if p == nil {
		return false
	}
	for _, price := range []priceValue{p.Input, p.Output, p.CacheRead, p.CacheWrite, p.Prompt, p.Completion, p.CacheInput} {
		if !price.Zero() {
			return false
		}
	}
	return true
}

// priceValue is a price that arrives as a JSON number or a JSON string
// (Coarena sends "0.00000018"). It keeps the safe assumption: absent or
// unparsable means "not free" unless the value is numerically zero.
type priceValue struct {
	set   bool
	value float64
}

func (p *priceValue) UnmarshalJSON(data []byte) error {
	text := strings.Trim(string(data), `"`)
	if text == "" || text == "null" {
		return nil
	}
	value, err := strconv.ParseFloat(text, 64)
	if err != nil {
		return nil // an unreadable price is treated as unknown, not zero
	}
	p.set = true
	p.value = value
	return nil
}

// Zero reports whether the price is absent or numerically zero.
func (p priceValue) Zero() bool {
	return !p.set || p.value == 0
}

// free reports whether the entry is served from the free tier: a ":free" or
// "-free" id (100milionseek spells its free models deepseek-v4.1-flash-free),
// or a catalog entry whose every price is zero. A missing pricing block is
// not treated as free, so a paid-only endpoint is unaffected.
func (e upstreamEntry) free() bool {
	if strings.HasSuffix(e.ID, ":free") || strings.HasSuffix(e.ID, "-free") {
		return true
	}
	return e.Pricing.allZero()
}

// isChatRoute reports whether an endpoint route is a chat-completions route.
// A model the provider serves from any other route (100milionseek's
// /v1/systemone judge surface, NVIDIA's /v1/decisions) cannot be spoken by a
// chat client, so the catalog must not advertise it.
func isChatRoute(route string) bool {
	switch strings.TrimRight(route, "/") {
	case "/v1/chat/completions", "/chat/completions", "/v1/completions":
		return true
	}
	return false
}

// modelGated reports whether the persisted per-model limit excludes this model
// right now (same rule as tier eligibility in eligible()).
func modelGated(state persistedModel, now time.Time) bool {
	return state.LimitKind != "" && (state.LimitUntil.IsZero() || state.LimitUntil.After(now))
}

// accountGated reports whether the persisted account-level limit excludes this
// account right now.
func accountGated(state persistedAccount, now time.Time) bool {
	return state.LimitKind != "" && (state.LimitUntil.IsZero() || state.LimitUntil.After(now))
}

// tierEligible applies the same gating rules as eligible() to a catalog entry
// candidate: free vs paid tier, exhaustion and the models_enabled flag.
func tierEligible(state persistedAccount, free bool, modelsPolicy string) bool {
	if free {
		if state.FreeExhausted {
			return false
		}
	} else if !state.OnPlan || state.PlanExhausted {
		return false
	}
	// models_enabled gates every model from this account, free or paid, once
	// the daemon knows the flag (same rule as tier eligibility in eligible()).
	if state.ModelsEnabledKnown && !state.ModelsEnabled {
		return false
	}
	if !free && !strings.EqualFold(modelsPolicy, "all") {
		return false
	}
	return true
}

// RefreshCatalog fetches every account's model list and rebuilds the served
// catalog, filtered by tier eligibility and the registration policy. Models
// whose id collides across accounts collapse to one entry (first family wins).
// On a failed fetch for any account the previously served catalog is kept for
// that account's models instead of dropping or caching an empty list.
func (s *Server) RefreshCatalog(ctx context.Context) error {
	now := time.Now()
	// Every account's model list is fetched in parallel: a serial pass over two
	// dozen accounts made the daemon's startup (and every restart) spend its
	// whole window waiting for the slowest provider one at a time, which is
	// what made a redeploy an outage for the agents using the bridge.
	type accountModels struct {
		account *accountState
		entries []upstreamEntry
		err     error
	}
	var pending []*accountState
	seenAccount := map[string]bool{}
	for _, accounts := range s.accounts {
		for _, account := range accounts {
			if seenAccount[account.account.ID] {
				continue
			}
			seenAccount[account.account.ID] = true
			pending = append(pending, account)
		}
	}
	results := make([]accountModels, len(pending))
	var wait sync.WaitGroup
	for i, account := range pending {
		wait.Add(1)
		go func(slot int, account *accountState) {
			defer wait.Done()
			entries, err := s.fetchModels(ctx, account)
			results[slot] = accountModels{account: account, entries: entries, err: err}
		}(i, account)
	}
	wait.Wait()

	byID := map[string]CatalogEntry{}
	var order []string
	for _, result := range results {
		if result.err != nil {
			s.logger.Warn("bridge catalog fetch failed; keeping previous model list", "provider", result.account.account.ID, "error", result.err)
			s.retainAccountModels(result.account, byID, &order)
			continue
		}
		state := s.loadAccountState(result.account.account.ID)
		for _, entry := range result.entries {
			// A model the provider serves from a non-chat route (HMS's
			// /v1/systemone judge surface) is not a chat model: advertising it
			// would only hand a client an id every chat request would 404 on.
			if route := strings.TrimSpace(entry.Endpoint); route != "" && !isChatRoute(route) {
				continue
			}
			// Families without a free/paid split (NVIDIA) are free by
			// definition even when their catalog carries no pricing.
			free := entry.free() || !result.account.account.FreeSuffix
			if !tierEligible(state, free, s.cfg.ModelsPolicy) {
				continue
			}
			if accountGated(state, now) {
				continue
			}
			if ms, ok := s.loadModelState(result.account.account.ID, entry.ID); ok && modelGated(ms, now) {
				continue
			}
			// The provider's own id may already carry the family prefix
			// (NVIDIA reports nvidia/nemotron-...). The served id carries
			// exactly one prefix; Model keeps the id in full because that is
			// what the upstream endpoint accepts — a client's bare id resolves
			// to the same entry without being forwarded bare.
			id := result.account.account.Family + "/" + strings.TrimPrefix(entry.ID, result.account.account.Family+"/")
			// The free marker is part of the served id, so it is decided
			// before the entry is built and before dedup: an entry keyed by
			// the bare id and advertised with the same id would be served
			// twice (once per mixed-ness) and would never show the :free
			// suffix the daemon's own allowlist carries.
			if entry.free() && result.account.account.FreeSuffix && !strings.HasSuffix(id, ":free") && s.accountMixed(result.account.account.ID, entry.ID) {
				id = id + ":free"
			}
			if _, exists := byID[id]; exists {
				continue
			}
			ctxWindow := entry.ContextLength
			if ctxWindow == 0 {
				ctxWindow = entry.ContextWindow
			}
			catalogEntry := CatalogEntry{
				ID: id, Family: result.account.account.Family, Model: entry.ID,
				Free: free, Label: entry.Label, Context: ctxWindow, MaxOutput: entry.MaxOutput,
			}
			if ms, ok := s.loadModelState(result.account.account.ID, entry.ID); ok {
				catalogEntry.Modalities = modalitiesOf(ms)
				// A catalog with no caps of its own borrows the daemon's
				// recorded ones, so a client that sizes its context window (Codex's
				// picker) sees the real number instead of zero.
				if catalogEntry.Context == 0 {
					catalogEntry.Context = ms.ContextWindow
				}
				if catalogEntry.MaxOutput == 0 {
					catalogEntry.MaxOutput = ms.MaxOutputTokens
				}
			}
			byID[id] = catalogEntry
			order = append(order, id)
		}
	}
	sort.Strings(order)
	catalog := make([]CatalogEntry, 0, len(order))
	for _, id := range order {
		catalog = append(catalog, byID[id])
	}
	s.mu.Lock()
	s.catalog = catalog
	s.byID = byID
	s.roster = mergeRoster(s.roster, catalog)
	s.mu.Unlock()
	s.logger.Info("bridge catalog refreshed", "models", len(catalog))
	return nil
}

// mergeRoster keeps the union of every catalog this bridge has served, so a
// model that is temporarily gated (a benched account, a probe in flight) is
// still recognised and reported as "known but unavailable until X" instead of
// the dead-end "unknown model" a client would otherwise get mid-refresh.
// Entries older than rosterTTL are dropped, so a model that disappears for
// good is eventually forgotten.
func mergeRoster(previous map[string]CatalogEntry, catalog []CatalogEntry) map[string]CatalogEntry {
	if previous == nil {
		previous = map[string]CatalogEntry{}
	}
	now := time.Now()
	for id, entry := range previous {
		if now.Sub(entry.SeenAt) > rosterTTL {
			delete(previous, id)
		}
	}
	for _, entry := range catalog {
		entry.SeenAt = now
		previous[entry.ID] = entry
	}
	return previous
}

// rosterTTL is how long a model stays recognisable after it last served.
const rosterTTL = 24 * time.Hour

// retainAccountModels carries an account's currently served models over to a
// rebuilt catalog so a failed upstream /models fetch never empties the list.
func (s *Server) retainAccountModels(account *accountState, byID map[string]CatalogEntry, order *[]string) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	for _, entry := range s.catalog {
		if entry.Family != account.account.Family {
			continue
		}
		if _, ok := s.byID[entry.ID]; !ok {
			continue
		}
		if _, exists := byID[entry.ID]; exists {
			continue
		}
		byID[entry.ID] = entry
		*order = append(*order, entry.ID)
	}
}

func (s *Server) fetchModels(ctx context.Context, account *accountState) ([]upstreamEntry, error) {
	request, err := http.NewRequestWithContext(ctx, http.MethodGet, strings.TrimRight(account.account.BaseURL, "/")+"/models", nil)
	if err != nil {
		return nil, err
	}
	keyHeader := account.account.APIKeyHeader
	if keyHeader == "" {
		keyHeader = "Authorization"
		request.Header.Set(keyHeader, "Bearer "+account.account.Key)
	} else {
		request.Header.Set(keyHeader, account.account.Key)
	}
	request.Header.Set("Accept", "application/json")
	for k, v := range account.account.ExtraHeaders {
		request.Header.Set(k, v)
	}
	resp, err := s.client.Do(request)
	if err != nil {
		return nil, err
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("model list HTTP %d", resp.StatusCode)
	}
	var body struct {
		Data []upstreamEntry `json:"data"`
	}
	if err := json.NewDecoder(io.LimitReader(resp.Body, 8<<20)).Decode(&body); err != nil {
		return nil, err
	}
	return body.Data, nil
}

// StartCatalogRefresher refreshes the catalog on an interval until ctx ends.
func (s *Server) StartCatalogRefresher(ctx context.Context, interval time.Duration) {
	if interval <= 0 {
		interval = time.Minute
	}
	go func() {
		ticker := time.NewTicker(interval)
		defer ticker.Stop()
		for {
			select {
			case <-ctx.Done():
				return
			case <-ticker.C:
				_ = s.RefreshCatalog(ctx)
			}
		}
	}()
}

// modalitiesOf turns the daemon's per-model probe verdicts into the input list
// the surfaces advertise. Text is always present; anything the probe has not
// answered conclusively stays out, so a client never gets a modality the
// provider would reject.
func modalitiesOf(state persistedModel) []string {
	modalities := []string{"text"}
	for _, verdict := range []struct{ flag, name string }{
		{state.ImageSupport, "image"},
		{state.AudioSupport, "audio"},
		{state.VideoSupport, "video"},
	} {
		if verdict.flag == "yes" {
			modalities = append(modalities, verdict.name)
		}
	}
	return modalities
}

func containsString(values []string, want string) bool {
	for _, value := range values {
		if value == want {
			return true
		}
	}
	return false
}

// accountMixed reports whether an account serves both free and paid models,
// which is when the :free marker is worth carrying (an all-free family like
// NVIDIA would only add noise).
func (s *Server) accountMixed(accountID, model string) bool {
	if s.cfg.StateDir == "" {
		return false
	}
	_, state, ok := s.stateFileCache(filepath.Join(s.cfg.StateDir, accountID+".state.json"))
	if !ok {
		return false
	}
	free, total := 0, 0
	for _, entry := range state.Models {
		if entry.Free {
			free++
		}
		total++
	}
	return free > 0 && free < total
}
