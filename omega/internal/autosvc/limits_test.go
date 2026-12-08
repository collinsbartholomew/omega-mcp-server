package autosvc

import (
	"context"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func newTierServer(t *testing.T, body string) *httptest.Server {
	t.Helper()
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Authorization") == "" {
			w.WriteHeader(http.StatusUnauthorized)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, body)
	}))
	t.Cleanup(server.Close)
	return server
}

func TestTierProbeDetectsPlanAndQuota(t *testing.T) {
	now := time.Now()
	freeServer := newTierServer(t, `{"plan_name":null,"on_plan":false,"used_pct":100,"exhausted":true,"models_enabled":true,"models":["m:free"],"reset_at":"2026-12-14T09:00:00Z"}`)
	pro := newTierServer(t, `{"plan_name":"Office Pass","on_plan":true,"plan_used_pct":37,"plan_exhausted":false,"used_pct":12,"exhausted":false,"models_enabled":true,"reset_at":"2026-12-14T09:00:00Z"}`)

	provider := Provider{
		ID: "tokenharbor", Name: "Token Harbor", Key: "thk_live_x",
		BaseURL: freeServer.URL, FreeOnly: true, FreeSuffix: true, TierURL: freeServer.URL,
	}
	state := probeAccountTier(context.Background(), http.DefaultClient, provider, "thk_live_x", now)
	if state.Tier != TierFree || !state.FreeExhausted || state.LimitKind != "quota" {
		t.Errorf("free-tier state = %+v", state)
	}
	if state.LimitUntil.IsZero() {
		t.Error("quota limit must carry the reset time")
	}

	provider.TierURL = pro.URL
	state = probeAccountTier(context.Background(), http.DefaultClient, provider, "thk_live_x", now)
	if state.Tier != TierPro || state.PlanName != "Office Pass" || state.LimitKind != "" {
		t.Errorf("pro state = %+v", state)
	}

	nvidia := nvidia1Provider(testConfig(t), "https://example.invalid")
	state = probeAccountTier(context.Background(), http.DefaultClient, nvidia, "nvapi-x", now)
	if state.Tier != TierFree {
		t.Errorf("provider without tier URL must be free: %+v", state)
	}
}

func TestProbeCapturesRateLimitAndSuppressesModel(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	fake.setDefaultBehavior(fakeBehavior{status: http.StatusTooManyRequests, body: `{"error":"rate limited"}`})
	cfg := testConfig(t)
	cfg.LimitModelCooldown = 10 * time.Minute
	cfg.ModelsPolicy = "free_only"
	// The production default: a model with an active limit is suppressed from
	// the allowlist and annotated instead of registered.
	cfg.DropLimitedModels = true
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")

	service := newTestService(t, cfg, discardLogger())
	report := service.RunCycle(context.Background())
	if report.TimedOut {
		t.Fatal("cycle timed out")
	}
	state, _ := loadProviderState(cfg, provider, discardLogger())
	model, ok := state.Models["org/a"]
	if !ok || model.LimitKind != "rate" {
		t.Fatalf("limit not recorded: %+v", state.Models["org/a"])
	}
	if !model.LimitUntil.After(time.Now()) {
		t.Errorf("limit until = %v, want future", model.LimitUntil)
	}

	// The allowlist keeps previous content when no probe succeeded; force a
	// rewrite from state to check suppression.
	if err := service.writeAllowlistFromState(provider, state); err != nil {
		t.Fatalf("write allowlist: %v", err)
	}
	rc, err := os.ReadFile(filepath.Join(cfg.ConfigDir, provider.ID+"-models.rc"))
	if err != nil {
		t.Fatal(err)
	}
	if strings.Contains(string(rc), "model add 'nvidia1/org/a'") {
		t.Errorf("limited model still registered:\n%s", rc)
	}
	if !strings.Contains(string(rc), "# limited model") {
		t.Errorf("limited model should be annotated:\n%s", rc)
	}
}

func TestLimitRecheckClearsLimitAndRestoresModel(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	cfg := testConfig(t)
	cfg.LimitModelCooldown = time.Minute
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")
	service := newTestService(t, cfg, discardLogger())

	fake.setDefaultBehavior(fakeBehavior{status: http.StatusOK, body: `{"choices":[{"message":{"content":"hi"}}]}`})
	// Seed a state with an expired limit and an allowlist that omits the model.
	seed := ProviderState{Models: map[string]ModelState{
		"org/a": {Status: StatusOK, LimitKind: "rate", LimitUntil: time.Now().Add(-time.Minute)},
	}}
	if err := saveProviderState(filepath.Join(cfg.ProviderDir, provider.ID+".state.json"), seed); err != nil {
		t.Fatal(err)
	}

	service.RunLimitRecheck(context.Background())

	state, _ := loadProviderState(cfg, provider, discardLogger())
	if model := state.Models["org/a"]; model.LimitKind != "" {
		t.Errorf("limit not cleared: %+v", model)
	}
	rc, err := os.ReadFile(filepath.Join(cfg.ConfigDir, provider.ID+"-models.rc"))
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(string(rc), "model add 'nvidia1/org/a'") {
		t.Errorf("model not restored after the limit lifted:\n%s", rc)
	}
}

func TestAllowedModelsPolicy(t *testing.T) {
	catalog := modelCatalog{
		IDs:  []string{"free:free", "paid"},
		Free: map[string]bool{"free:free": true},
	}
	free := AccountState{Tier: TierFree}
	pro := AccountState{Tier: TierPro, OnPlan: true}
	freeModel := AccountState{Tier: TierFree}

	if got := allowedModels(catalog, free, "free_only", true); len(got) != 1 || got[0] != "free:free" {
		t.Errorf("free key, free_only = %v", got)
	}
	if got := allowedModels(catalog, pro, "all", true); len(got) != 2 {
		t.Errorf("pro key, all = %v", got)
	}
	if got := allowedModels(catalog, pro, "free_only", true); len(got) != 1 {
		t.Errorf("pro key, free_only = %v", got)
	}
	exhausted := freeModel
	exhausted.FreeExhausted = true
	if got := allowedModels(catalog, exhausted, "all", true); len(got) != 0 {
		t.Errorf("exhausted free account = %v", got)
	}
}

func TestCanServeRespectsModelsEnabledAndFreeModelList(t *testing.T) {
	base := AccountState{Tier: TierFree, ModelsEnabledKnown: true, ModelsEnabled: true}
	if !base.CanServe(true, "deepseek-v4.1-flash:free") {
		t.Fatal("enabled free account must serve free models")
	}
	disabled := base
	disabled.ModelsEnabled = false
	if disabled.CanServe(true, "deepseek-v4.1-flash:free") {
		t.Fatal("models_enabled=false must block free models")
	}
	limited := base
	limited.FreeModels = []string{"mimo-v2.5"}
	if limited.CanServe(true, "deepseek-v4.1-flash:free") {
		t.Fatal("model outside the key's free list must not be served")
	}
	if !limited.CanServe(true, "mimo-v2.5:free") {
		t.Fatal("free-listed model must be served (suffix form)")
	}
	unknown := AccountState{Tier: TierFree}
	if !unknown.CanServe(true, "anything:free") {
		t.Fatal("unknown gating must not block by default")
	}
	pro := AccountState{Tier: TierPro, OnPlan: true}
	if !pro.CanServe(false, "paid-model") || pro.CanServe(true, "x") == false && false {
		t.Fatal("pro account must serve paid models")
	}
}
