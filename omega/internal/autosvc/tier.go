package autosvc

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"path/filepath"
	"strings"
	"time"

	"omega/internal/version"
)

// Tier is the billing capability of one account/key.
type Tier string

const (
	// TierFree can serve free models only (its free allowance, subject to
	// exhaustion).
	TierFree Tier = "free"
	// TierPro holds a paid plan (Token Harbor Pass) and can serve paid models.
	TierPro Tier = "pro"
	// TierUnknown could not be determined; treated as free for safety.
	TierUnknown Tier = "unknown"
)

// AccountState is the persisted billing state of one provider account. It is
// what lets the tool decide, per model, whether a key may serve it and whether
// the account is currently exhausted.
type AccountState struct {
	Tier               Tier      `json:"tier"`
	PlanName           string    `json:"plan_name,omitempty"`
	OnPlan             bool      `json:"on_plan"`
	PlanExhausted      bool      `json:"plan_exhausted"`
	FreeExhausted      bool      `json:"free_exhausted"`
	ModelsEnabled      bool      `json:"models_enabled"`
	ModelsEnabledKnown bool      `json:"models_enabled_known,omitempty"`
	UsedPct            int       `json:"used_pct"`
	PlanUsedPct        int       `json:"plan_used_pct"`
	FreeModels         []string  `json:"free_models,omitempty"`
	ResetAt            time.Time `json:"reset_at,omitempty"`
	CheckedAt          time.Time `json:"checked_at"`
	Error              string    `json:"error,omitempty"`
	// Account-level limit derived from the allowance: quota exhaustion with a
	// reset time, so the daemon and the bridge can avoid the key until lifted.
	LimitKind   string    `json:"limit_kind,omitempty"`
	LimitUntil  time.Time `json:"limit_until,omitempty"`
	LimitReason string    `json:"limit_reason,omitempty"`
	// Failures counts consecutive failed tier lookups; the ageing policy uses
	// it to stop honouring a stale pro tier.
	Failures int `json:"failures,omitempty"`
}

// CanServe reports whether the account may serve a model of the given billing
// class right now.
func (a AccountState) CanServe(free bool, model string) bool {
	if free {
		if a.FreeExhausted {
			return false
		}
		if a.ModelsEnabledKnown && !a.ModelsEnabled {
			return false
		}
		if len(a.FreeModels) > 0 && a.ModelsEnabledKnown {
			for _, id := range a.FreeModels {
				if id == model || id+":free" == model || strings.TrimSuffix(model, ":free") == id {
					return true
				}
			}
			return false
		}
		return true
	}
	return a.OnPlan && !a.PlanExhausted
}

func accountStatePath(cfg Config, provider Provider) string {
	return filepath.Join(cfg.ProviderDir, provider.ID+".account.json")
}

func loadAccountState(cfg Config, provider Provider) AccountState {
	data, err := readLimited(accountStatePath(cfg, provider), 1<<20)
	if err != nil {
		// No account file yet. A family with no tier endpoint bills its key
		// directly (the key IS the paid access), so paid models are servable;
		// a family with a tier endpoint has not been probed yet, which is
		// the unknown state.
		return AccountState{Tier: TierUnknown, OnPlan: provider.TierURL == ""}
	}
	var state AccountState
	if err := json.Unmarshal(data, &state); err != nil {
		return AccountState{Tier: TierUnknown, OnPlan: provider.TierURL == ""}
	}
	if state.Tier == "" {
		state.Tier = TierUnknown
	}
	if provider.TierURL == "" && state.Tier == TierUnknown {
		// Same rule for a file written before the family carried a tier URL.
		state.OnPlan = true
	}
	return state
}

func saveAccountState(cfg Config, provider Provider, state AccountState) error {
	data, err := json.MarshalIndent(state, "", "  ")
	if err != nil {
		return err
	}
	data = append(data, '\n')
	return atomicWrite(accountStatePath(cfg, provider), data, 0o600)
}

// tierPayload mirrors the Token Harbor free-tier contract; unknown fields are
// ignored so the shape can grow.
type tierPayload struct {
	PlanName         *string  `json:"plan_name"`
	OnPlan           bool     `json:"on_plan"`
	PlanUsedPct      int      `json:"plan_used_pct"`
	PlanExhausted    bool     `json:"plan_exhausted"`
	ModelsEnabledPtr *bool    `json:"models_enabled"`
	UsedPct          int      `json:"used_pct"`
	Exhausted        bool     `json:"exhausted"`
	Activated        bool     `json:"activated"`
	ResetAt          string   `json:"reset_at"`
	Models           []string `json:"models"`
}

// probeAccountTier asks the provider what plan this key is on. Providers that
// are free by definition (empty TierURL) are classified free without a request.
func probeAccountTier(ctx context.Context, client *http.Client, provider Provider, key string, now time.Time) AccountState {
	state := AccountState{CheckedAt: now, Tier: TierFree}
	if strings.TrimSpace(provider.TierURL) == "" {
		return state
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, provider.TierURL, nil)
	if err != nil {
		state.Tier = TierUnknown
		state.Error = err.Error()
		return state
	}
	req.Header.Set("Authorization", "Bearer "+key)
	req.Header.Set("Accept", "application/json")
	req.Header.Set("User-Agent", "omega-auto-services/"+version.Version)
	resp, err := client.Do(req)
	if err != nil {
		state.Tier = TierUnknown
		state.Error = err.Error()
		return state
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode != http.StatusOK {
		state.Tier = TierUnknown
		state.Error = fmt.Sprintf("tier lookup HTTP %d", resp.StatusCode)
		return state
	}
	var payload tierPayload
	if err := json.NewDecoder(io.LimitReader(resp.Body, 1<<20)).Decode(&payload); err != nil {
		state.Tier = TierUnknown
		state.Error = fmt.Sprintf("tier payload: %v", err)
		return state
	}
	if payload.PlanName != nil {
		state.PlanName = *payload.PlanName
	}
	state.OnPlan = payload.OnPlan
	state.PlanExhausted = payload.PlanExhausted
	state.FreeExhausted = payload.Exhausted
	state.PlanUsedPct = payload.PlanUsedPct
	state.UsedPct = payload.UsedPct
	if payload.ModelsEnabledPtr != nil {
		state.ModelsEnabled = *payload.ModelsEnabledPtr
		state.ModelsEnabledKnown = true
	}
	state.FreeModels = payload.Models
	if payload.ResetAt != "" {
		if parsed, err := time.Parse(time.RFC3339, payload.ResetAt); err == nil {
			state.ResetAt = parsed
		}
	}
	state.Failures = 0
	if payload.OnPlan {
		state.Tier = TierPro
	} else {
		state.Tier = TierFree
	}
	switch {
	case payload.Exhausted && payload.OnPlan && payload.PlanExhausted:
		state.LimitKind = "quota"
		state.LimitReason = "free and plan allowances exhausted"
	case payload.PlanExhausted:
		state.LimitKind = "quota"
		state.LimitReason = "plan allowance exhausted"
	case payload.Exhausted:
		state.LimitKind = "quota"
		state.LimitReason = "free allowance exhausted"
	}
	if state.LimitKind != "" {
		state.LimitUntil = state.ResetAt
	}
	return state
}

// refreshAccountTier probes the account when its state is stale and persists
// the result. A failed probe keeps the previous state so a transient outage
// cannot silently demote a paid key.
func (s *Service) refreshAccountTier(ctx context.Context, provider Provider, key string, now time.Time) AccountState {
	previous := loadAccountState(s.cfg, provider)
	if provider.TierURL == "" {
		previous.Tier = TierFree
		return previous
	}
	interval := s.cfg.TierRecheckInterval
	if interval <= 0 {
		interval = time.Hour
	}
	if !previous.CheckedAt.IsZero() && now.Sub(previous.CheckedAt) < interval && previous.Failures == 0 {
		return previous
	}
	// A key whose tier cannot be re-verified ages out: OnPlan stops being
	// honoured after repeated failures so a lapsed plan is not trusted forever.
	if previous.Failures >= 3 {
		previous.Tier = TierUnknown
		previous.OnPlan = false
		previous.FreeExhausted = false
		previous.PlanExhausted = false
		previous.LimitKind = ""
		previous.LimitUntil = time.Time{}
	}
	probeCtx, cancel := context.WithTimeout(ctx, 30*time.Second)
	defer cancel()
	fresh := probeAccountTier(probeCtx, s.client, provider, key, now)
	if fresh.Tier == TierUnknown {
		previous.Failures++
		previous.CheckedAt = now
		previous.Error = fresh.Error
		s.logger.Warn("account tier lookup failed; applying the ageing policy",
			"provider", provider.ID, "error", fresh.Error, "failures", previous.Failures)
		_ = saveAccountState(s.cfg, provider, previous)
		return previous
	}
	previous.Failures = 0
	if err := saveAccountState(s.cfg, provider, fresh); err != nil {
		s.logger.Warn("could not persist account tier", "provider", provider.ID, "error", err)
	}
	s.logger.Info("account tier", "provider", provider.ID, "tier", fresh.Tier,
		"plan", fresh.PlanName, "free_exhausted", fresh.FreeExhausted, "plan_exhausted", fresh.PlanExhausted)
	return fresh
}
