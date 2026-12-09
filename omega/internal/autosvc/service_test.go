package autosvc

import (
	"bytes"
	"context"
	"encoding/json"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

func rcPath(cfg Config, provider Provider) string {
	return filepath.Join(cfg.ConfigDir, provider.ID+"-models.rc")
}

func statePath(cfg Config, provider Provider) string {
	return filepath.Join(cfg.ProviderDir, provider.ID+".state.json")
}

func seedState(t *testing.T, cfg Config, provider Provider, state ProviderState) {
	t.Helper()
	if err := ensureStateDirs(cfg); err != nil {
		t.Fatalf("ensure state dirs: %v", err)
	}
	if err := saveProviderState(statePath(cfg, provider), state); err != nil {
		t.Fatalf("seed state: %v", err)
	}
}

func seedAllowlist(t *testing.T, cfg Config, provider Provider, available []string) {
	t.Helper()
	if err := ensureConfigDir(cfg); err != nil {
		t.Fatalf("ensure config dir: %v", err)
	}
	if err := atomicWrite(rcPath(cfg, provider), buildAllowlist(provider, available), 0o600); err != nil {
		t.Fatalf("seed allowlist: %v", err)
	}
}

func TestServiceHappyPath(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b", "org/c")
	fake.setModelsBody(`{"data":[{"id":"org/a","context_window":64000},{"id":"org/b","context_window":128000},{"id":"org/c","context_window":262144}]}`)

	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	fake.setKey(provider.Key)
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, provider.Key)

	var logs bytes.Buffer
	report := newTestService(t, cfg, bufferLogger(&logs)).RunCycle(context.Background())
	if len(report.Providers) != 1 {
		t.Fatalf("providers = %d", len(report.Providers))
	}
	got := report.Providers[0]
	if !got.Applied || got.Reason != "applied" {
		t.Fatalf("report = %+v", got)
	}
	if got.Total != 3 || got.Available != 3 || got.ObservedAvailable != 3 || got.PreviousAvailable != 0 {
		t.Errorf("report = %+v", got)
	}

	wantRC := strings.Join([]string{
		"model add 'nvidia1/org/a' --name 'a' --supports-images false --max-attachments 0 --reasoning-effort max --context-window 64000",
		"model add 'nvidia1/org/b' --name 'b' --supports-images false --max-attachments 0 --reasoning-effort max --context-window 128000",
		"model add 'nvidia1/org/c' --name 'c' --supports-images false --max-attachments 0 --reasoning-effort max --context-window 262144",
		"model large 'nvidia1/org/a'",
		"model small 'nvidia1/org/b'",
		"",
	}, "\n")
	if rc := string(readFile(t, rcPath(cfg, provider))); rc != wantRC {
		t.Errorf("allowlist:\n%s\nwant:\n%s", rc, wantRC)
	}

	state, source := loadProviderState(cfg, provider, discardLogger())
	if source != "json" {
		t.Errorf("source = %q", source)
	}
	if len(state.Models) != 3 || state.OKCount() != 3 {
		t.Errorf("state = %+v", state.Models)
	}
	if state.Models["org/a"].ContextWindow != 64000 {
		t.Errorf("org/a context window = %d", state.Models["org/a"].ContextWindow)
	}
	for path, wantMode := range map[string]os.FileMode{
		rcPath(cfg, provider):    0o600,
		statePath(cfg, provider): 0o600,
	} {
		info, err := os.Stat(path)
		if err != nil {
			t.Fatalf("stat %s: %v", path, err)
		}
		if info.Mode().Perm() != wantMode {
			t.Errorf("%s mode = %04o", path, info.Mode().Perm())
		}
	}

	if strings.Contains(logs.String(), "nvapi-happy-secret") {
		t.Error("secret leaked into logs")
	}
	assertNoSecretInTree(t, cfg.ConfigDir, "nvapi-happy-secret", provider.KeyFile)
	assertNoSecretInTree(t, cfg.StateDir, "nvapi-happy-secret", "")
}

func TestServiceNoInternetKeepsAllowlist(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b")
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")
	service := newTestService(t, cfg, discardLogger())

	first := service.RunCycle(context.Background())
	if !first.Providers[0].Applied {
		t.Fatalf("first cycle did not apply: %+v", first.Providers[0])
	}
	rcBefore := readFile(t, rcPath(cfg, provider))
	stateBefore := readFile(t, statePath(cfg, provider))

	fake.server.Close()
	second := service.RunCycle(context.Background())
	got := second.Providers[0]
	if got.Applied {
		t.Fatal("cycle applied during a network outage")
	}
	if got.Reason != "model list failed" {
		t.Errorf("reason = %q", got.Reason)
	}
	if got.Error == nil {
		t.Error("expected an error")
	}
	if got.Total != 0 || got.Available != 2 || got.PreviousAvailable != 2 || got.ObservedAvailable != 0 {
		t.Errorf("report = %+v", got)
	}
	if rc := readFile(t, rcPath(cfg, provider)); !bytes.Equal(rc, rcBefore) {
		t.Error("allowlist changed during a network outage")
	}
	if state := readFile(t, statePath(cfg, provider)); !bytes.Equal(state, stateBefore) {
		t.Error("state changed during a network outage")
	}
}

func TestServiceNoInternetNeverCreatesFiles(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	fake.server.Close()
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")

	report := newTestService(t, cfg, discardLogger()).RunCycle(context.Background())
	if report.Providers[0].Applied {
		t.Fatal("cycle applied without a network")
	}
	if _, err := os.Stat(rcPath(cfg, provider)); !os.IsNotExist(err) {
		t.Errorf("allowlist was created: %v", err)
	}
	if _, err := os.Stat(statePath(cfg, provider)); !os.IsNotExist(err) {
		t.Errorf("state was created: %v", err)
	}
}

func TestServiceModelListFailuresKeepAllowlist(t *testing.T) {
	tests := []struct {
		name      string
		configure func(*fakeNIM)
	}{
		{name: "empty", configure: func(fake *fakeNIM) { fake.setModelsBody(`{"data":[]}`) }},
		{name: "server error", configure: func(fake *fakeNIM) { fake.setModelsStatus(503) }},
		{name: "unauthorized", configure: func(fake *fakeNIM) { fake.setKey("wrong-key") }},
		{name: "malformed", configure: func(fake *fakeNIM) { fake.setModelsBody("{not json") }},
	}

	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			fake := newFakeNIM(t, "org/a", "org/b", "org/c")
			test.configure(fake)
			cfg := testConfig(t)
			provider := nvidia1Provider(cfg, fake.URL())
			cfg.Providers = []Provider{provider}
			writeProviderKey(t, provider, "test-key")

			seedState(t, cfg, provider, ProviderState{Models: map[string]ModelState{
				"org/a": okModel(0, time.Time{}),
				"org/b": okModel(0, time.Time{}),
				"org/c": okModel(0, time.Time{}),
			}})
			rawRC := "model add 'nvidia1/org/a' --name 'a'\n"
			writeTestFile(t, rcPath(cfg, provider), rawRC)
			stateBefore := readFile(t, statePath(cfg, provider))

			report := newTestService(t, cfg, discardLogger()).RunCycle(context.Background())
			got := report.Providers[0]
			if got.Applied {
				t.Fatal("cycle applied after a model list failure")
			}
			if got.Reason != "model list failed" || got.Error == nil {
				t.Errorf("report = %+v", got)
			}
			if got.Available != 3 || got.PreviousAvailable != 3 || got.Total != 0 {
				t.Errorf("report = %+v", got)
			}
			if rc := string(readFile(t, rcPath(cfg, provider))); rc != rawRC {
				t.Errorf("allowlist changed: %q", rc)
			}
			if state := readFile(t, statePath(cfg, provider)); !bytes.Equal(state, stateBefore) {
				t.Error("state changed")
			}
		})
	}
}

func TestServiceAllProbesFailKeepsAllowlist(t *testing.T) {
	tests := []struct {
		name   string
		status int
	}{
		{name: "dead", status: 404},
		{name: "transient", status: 500},
	}
	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			fake := newFakeNIM(t, "org/a", "org/b")
			fake.setDefaultBehavior(fakeBehavior{status: test.status})
			cfg := testConfig(t)
			provider := nvidia1Provider(cfg, fake.URL())
			cfg.Providers = []Provider{provider}
			writeProviderKey(t, provider, "test-key")

			seedState(t, cfg, provider, ProviderState{Models: map[string]ModelState{
				"org/a": okModel(0, time.Time{}),
				"org/b": okModel(0, time.Time{}),
			}})
			rawRC := "model add 'nvidia1/org/a' --name 'a'\nmodel add 'nvidia1/org/b' --name 'b'\n"
			writeTestFile(t, rcPath(cfg, provider), rawRC)

			service := newTestService(t, cfg, discardLogger())
			report := service.RunCycle(context.Background())
			got := report.Providers[0]
			if got.Applied {
				t.Fatal("cycle applied when every probe failed")
			}
			if got.Reason != "no successful probes; previous allowlist kept" {
				t.Errorf("reason = %q", got.Reason)
			}
			if got.Total != 2 || got.Available != 2 || got.ObservedAvailable != 0 || got.PreviousAvailable != 2 {
				t.Errorf("report = %+v", got)
			}
			if rc := string(readFile(t, rcPath(cfg, provider))); rc != rawRC {
				t.Errorf("allowlist changed: %q", rc)
			}
			state, _ := loadProviderState(cfg, provider, discardLogger())
			for id, model := range state.Models {
				if model.Status != StatusOK {
					t.Errorf("status of %s = %q, want %q", id, model.Status, StatusOK)
				}
				if !model.NextRetry.After(service.now()) {
					t.Errorf("next retry of %s = %v, want a backoff in the future", id, model.NextRetry)
				}
			}
		})
	}
}

func TestServiceAllProbesFailNeverCreatesAllowlist(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b")
	fake.setDefaultBehavior(fakeBehavior{status: 404})
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")

	report := newTestService(t, cfg, discardLogger()).RunCycle(context.Background())
	if report.Providers[0].Applied {
		t.Fatal("cycle applied when every probe failed")
	}
	if _, err := os.Stat(rcPath(cfg, provider)); !os.IsNotExist(err) {
		t.Errorf("allowlist was created: %v", err)
	}
	// The probe schedule is still persisted so the same models are not probed
	// again on the next cycle.
	if _, err := os.Stat(statePath(cfg, provider)); err != nil {
		t.Errorf("state was not created: %v", err)
	}
}

func TestServicePartialUpdatePromotesAndPrunes(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b", "org/c", "org/d")
	fake.setBehavior("org/c", fakeBehavior{status: 404})
	fake.setBehavior("org/d", fakeBehavior{status: 500})

	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")
	service := newTestService(t, cfg, discardLogger())

	first := service.RunCycle(context.Background())
	got := first.Providers[0]
	// org/c (404/NotRouted) is outside the endpoint's served set and is NOT
	// registered; org/d (500/Transient) → health StatusFail, still registered.
	if !got.Applied || got.Available != 3 || got.ObservedAvailable != 2 {
		t.Fatalf("first report = %+v", got)
	}
	if states := strings.Count(string(readFile(t, rcPath(cfg, provider))), "model add"); states != 3 {
		t.Errorf("first allowlist entries = %d", states)
	}
	state, _ := loadProviderState(cfg, provider, discardLogger())
	if state.Models["org/c"].Status != StatusFail {
		t.Errorf("org/c = %+v", state.Models["org/c"])
	}
	if state.Models["org/d"].Status != StatusFail {
		t.Errorf("org/d = %+v", state.Models["org/d"])
	}

	// Second cycle after the failure backoff elapsed - the failed models are
	// probed again and keep their StatusFail state.
	service.now = func() time.Time { return time.Now().Add(10 * time.Minute) }
	second := service.RunCycle(context.Background())
	got = second.Providers[0]
	if !got.Applied || got.Available != 3 {
		t.Fatalf("second report = %+v", got)
	}
	state, _ = loadProviderState(cfg, provider, discardLogger())
	if state.Models["org/c"].Status != StatusFail {
		t.Errorf("org/c = %+v", state.Models["org/c"])
	}
	if state.Models["org/d"].Status != StatusFail {
		t.Errorf("org/d = %+v", state.Models["org/d"])
	}
}

func largeDropProviderState() ProviderState {
	return ProviderState{Models: map[string]ModelState{
		"m0": okModel(0, time.Time{}),
		"m1": okModel(0, time.Time{}),
		"m2": okModel(1, time.Time{}),
		"m3": okModel(1, time.Time{}),
		"m4": okModel(1, time.Time{}),
		"m5": okModel(1, time.Time{}),
	}}
}

func TestServiceLargeDropGuard(t *testing.T) {
	fake := newFakeNIM(t, "m0", "m1", "m2", "m3", "m4", "m5")
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")

	// First cycle: all models OK → apply, all available
	service := newTestService(t, cfg, discardLogger())
	first := service.RunCycle(context.Background())
	got := first.Providers[0]
	if !got.Applied || got.Available != 6 {
		t.Fatalf("first cycle should apply all 6 models, got %+v", got)
	}

	// Second cycle: m2-m5 return 404 (not routed). Not-routed models are
	// definitively outside the endpoint's served set: the guard counts them as
	// definitive drops, so the cycle applies and excludes them from the
	// allowlist (health stays StatusFail in state).
	for _, id := range []string{"m2", "m3", "m4", "m5"} {
		fake.setBehavior(id, fakeBehavior{status: 404})
	}
	second := service.RunCycle(context.Background())
	got = second.Providers[0]
	if !got.Applied || got.Available != 2 {
		t.Fatalf("second cycle applies with only routed models available, got %+v", got)
	}
	state, _ := loadProviderState(cfg, provider, discardLogger())
	for _, id := range []string{"m2", "m3", "m4", "m5"} {
		if state.Models[id].Status != StatusFail {
			t.Errorf("%s = %+v, expected StatusFail", id, state.Models[id])
		}
	}
}

func TestServiceTruncatedModelListKeepsAllowlist(t *testing.T) {
	fake := newFakeNIM(t, "m0", "m1")
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")

	seedState(t, cfg, provider, largeDropProviderState())
	seedAllowlist(t, cfg, provider, []string{"m0", "m1", "m2", "m3", "m4", "m5"})
	rcBefore := readFile(t, rcPath(cfg, provider))

	report := newTestService(t, cfg, discardLogger()).RunCycle(context.Background())
	got := report.Providers[0]
	if got.Applied {
		t.Fatal("truncated model list was applied")
	}
	if !strings.Contains(got.Reason, "degraded") {
		t.Errorf("reason = %q", got.Reason)
	}
	if rc := readFile(t, rcPath(cfg, provider)); !bytes.Equal(rc, rcBefore) {
		t.Error("allowlist changed")
	}
}

func TestServiceProbeDeadlineAppliesPartialResults(t *testing.T) {
	fake := newFakeNIM(t, "a", "b", "c")
	fake.setBehavior("b", fakeBehavior{delay: 5 * time.Second})

	cfg := testConfig(t)
	cfg.ProbeTimeout = time.Second
	cfg.Concurrency = 1
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")

	start := time.Now()
	report := newTestService(t, cfg, discardLogger()).RunCycle(context.Background())
	if elapsed := time.Since(start); elapsed > 3*time.Second {
		t.Errorf("cycle took %v", elapsed)
	}
	got := report.Providers[0]
	if !report.TimedOut {
		t.Error("cycle did not report a timeout")
	}
	if !got.Applied {
		t.Fatalf("partial results were not applied: %+v", got)
	}
	if got.Total != 3 || got.Available != 3 || got.ObservedAvailable != 1 {
		t.Errorf("report = %+v", got)
	}
	rc := string(readFile(t, rcPath(cfg, provider)))
	if strings.Count(rc, "model add") != 3 {
		t.Errorf("allowlist should have 3 entries:\n%s", rc)
	}
	if !strings.Contains(rc, "nvidia1/a") {
		t.Errorf("model a should be in allowlist:\n%s", rc)
	}
	state, _ := loadProviderState(cfg, provider, discardLogger())
	if state.Models["a"].Status != StatusOK {
		t.Errorf("model a = %+v", state.Models["a"])
	}
	// Model b got a transient error (timeout) - health tracked as fail, still registered.
	if state.Models["b"].Status != StatusFail {
		t.Errorf("model b = %+v (health fail, still registered)", state.Models["b"])
	}
	// Model c was never probed (context timed out) - should be fail
	if state.Models["c"].Status != StatusFail {
		t.Errorf("model c = %+v", state.Models["c"])
	}
}

func TestServiceShutdownBeforeApplyKeepsAllowlist(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b")
	fake.setDefaultBehavior(fakeBehavior{delay: 5 * time.Second})

	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")
	seedState(t, cfg, provider, ProviderState{Models: map[string]ModelState{
		"org/a": okModel(0, time.Time{}),
		"org/b": okModel(0, time.Time{}),
	}})
	seedAllowlist(t, cfg, provider, []string{"org/a", "org/b"})
	rcBefore := readFile(t, rcPath(cfg, provider))
	stateBefore := readFile(t, statePath(cfg, provider))

	service := newTestService(t, cfg, discardLogger())
	ctx, cancel := context.WithCancel(context.Background())
	result := make(chan CycleReport, 1)
	go func() {
		result <- service.RunCycle(ctx)
	}()
	time.Sleep(100 * time.Millisecond)
	cancel()

	select {
	case report := <-result:
		got := report.Providers[0]
		if got.Applied {
			t.Fatal("cycle applied after shutdown")
		}
	case <-time.After(3 * time.Second):
		t.Fatal("cycle did not stop after cancellation")
	}
	if rc := readFile(t, rcPath(cfg, provider)); !bytes.Equal(rc, rcBefore) {
		t.Error("allowlist changed after shutdown")
	}
	if state := readFile(t, statePath(cfg, provider)); !bytes.Equal(state, stateBefore) {
		t.Error("state changed after shutdown")
	}
}

func TestServiceMissingSecondKeyIsSkipped(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b")
	fake.setKey("test-key")

	cfg := testConfig(t)
	first := nvidia1Provider(cfg, fake.URL())
	second := Provider{
		ID:      "nvidia2",
		Name:    "NVIDIA 2",
		KeyFile: filepath.Join(cfg.ConfigDir, "nim2.env"),
		BaseURL: fake.URL(),
	}
	cfg.Providers = []Provider{first, second}
	writeProviderKey(t, first, "test-key")

	report := newTestService(t, cfg, discardLogger()).RunCycle(context.Background())
	if len(report.Providers) != 2 {
		t.Fatalf("providers = %d", len(report.Providers))
	}
	if !report.Providers[0].Applied {
		t.Errorf("first provider = %+v", report.Providers[0])
	}
	got := report.Providers[1]
	if got.Applied {
		t.Errorf("second provider applied without a key: %+v", got)
	}
	if got.Reason != "skipped" || got.Error == nil {
		t.Errorf("second provider = %+v", got)
	}
	if _, err := os.Stat(rcPath(cfg, second)); !os.IsNotExist(err) {
		t.Errorf("second allowlist exists: %v", err)
	}
	if requests := fake.snapshotRequests(); len(requests) != 8 {
		t.Errorf("requests = %v (liveness + image + audio + video probe per model)", requests)
	}
}

func TestServiceKeyNeverLeaks(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b")

	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	fake.setKey(provider.Key)
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, provider.Key)

	var logs bytes.Buffer
	service := newTestService(t, cfg, bufferLogger(&logs))
	report := service.RunCycle(context.Background())
	if !report.Providers[0].Applied {
		t.Fatalf("cycle did not apply: %+v", report.Providers[0])
	}
	if err := writeStatus(cfg, report, nil, time.Unix(100, 0)); err != nil {
		t.Fatalf("write status: %v", err)
	}
	if strings.Contains(logs.String(), provider.Key) {
		t.Error("secret leaked into logs")
	}
	assertNoSecretInTree(t, cfg.ConfigDir, provider.Key, provider.KeyFile)
	assertNoSecretInTree(t, cfg.StateDir, provider.Key, "")
}

func TestServiceMigratesLegacyState(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b", "org/c")
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	fake.setKey(provider.Key)
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, provider.Key)
	if err := ensureStateDirs(cfg); err != nil {
		t.Fatalf("ensure dirs: %v", err)
	}
	legacyPath := filepath.Join(cfg.ProviderDir, "nvidia1.status.tsv")
	writeTestFile(t, legacyPath, "org/a\tok\t0\t1700000000\norg/b\tok\t0\t1700000000\norg/c\tok\t0\t1700000000\n")
	writeTestFile(t, rcPath(cfg, provider), "model add 'nvidia1/org/a' --name 'a'\n")

	report := newTestService(t, cfg, discardLogger()).RunCycle(context.Background())
	if !report.Providers[0].Applied {
		t.Fatalf("cycle did not apply: %+v", report.Providers[0])
	}
	if _, err := os.Stat(legacyPath); !os.IsNotExist(err) {
		t.Errorf("legacy file still exists: %v", err)
	}
	if _, err := os.Stat(legacyPath + ".migrated"); err != nil {
		t.Errorf("migrated file missing: %v", err)
	}
	state, source := loadProviderState(cfg, provider, discardLogger())
	if source != "json" {
		t.Errorf("source = %q", source)
	}
	if state.OKCount() != 3 {
		t.Errorf("state = %+v", state.Models)
	}
}

func TestRunCommandOnce(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b")
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")

	var logs bytes.Buffer
	if err := runCommand("once", cfg, bufferLogger(&logs)); err != nil {
		t.Fatalf("run once: %v", err)
	}
	var status Status
	if err := json.Unmarshal(readFile(t, cfg.StatusFile), &status); err != nil {
		t.Fatalf("unmarshal status: %v", err)
	}
	if status.NextProbeAt != nil {
		t.Errorf("next probe = %v", status.NextProbeAt)
	}
	if status.IntervalSeconds != 1800 {
		t.Errorf("interval = %d", status.IntervalSeconds)
	}
	if status.UpdatedAt.IsZero() {
		t.Error("updated at is zero")
	}
	got := status.Providers["nvidia1"]
	if !got.Applied || got.Total != 2 || got.Available != 2 {
		t.Errorf("provider status = %+v", got)
	}
	if strings.Contains(logs.String(), "test-key") {
		t.Error("key leaked into logs")
	}
}

func TestRunCommandOnceWithProbingDisabled(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")
	cfg.ProbingEnabled = false

	var logs bytes.Buffer
	if err := runCommand("once", cfg, bufferLogger(&logs)); err != nil {
		t.Fatalf("run once: %v", err)
	}
	if got := len(fake.snapshotRequests()); got != 0 {
		t.Errorf("provider requests = %d, want 0", got)
	}
	if _, err := os.Stat(rcPath(cfg, provider)); !os.IsNotExist(err) {
		t.Errorf("allowlist was written: %v", err)
	}
}

// A cycle in which no probe succeeded (every model 404s, say) keeps the
// previous allowlist and defers: the sync unit is not a failure, it asks again
// next cycle. Only a cycle that could not even read the provider's model list
// is a failure the operator must see.
func TestRunCommandOnceDefersWhenNoProbeSucceeded(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	fake.setDefaultBehavior(fakeBehavior{status: 404})
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")

	if err := runCommand("once", cfg, discardLogger()); err != nil {
		t.Fatalf("error = %v, want nil (the provider deferred, it did not fail)", err)
	}
	var status Status
	if err := json.Unmarshal(readFile(t, cfg.StatusFile), &status); err != nil {
		t.Fatalf("unmarshal status: %v", err)
	}
	entry := status.Providers["nvidia1"]
	if entry.Applied {
		t.Error("status reports applied")
	}
	if !entry.Deferred {
		t.Errorf("status does not mark the provider deferred: %+v", entry)
	}
}

func TestRunCommandOnceFailsWhenModelListFails(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	fake.setModelsStatus(404)
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")

	err := runCommand("once", cfg, discardLogger())
	if err == nil || !strings.Contains(err.Error(), "no provider was updated") {
		t.Fatalf("error = %v", err)
	}
}

func TestServiceProvidersRunInParallel(t *testing.T) {
	firstFake := newFakeNIM(t, "org/a")
	secondFake := newFakeNIM(t, "org/b")

	var arrived atomic.Int32
	gate := make(chan struct{})
	var once sync.Once
	hook := func(r *http.Request) {
		if arrived.Add(1) == 2 {
			once.Do(func() { close(gate) })
		}
		select {
		case <-gate:
		case <-r.Context().Done():
		}
	}
	firstFake.setModelsHook(hook)
	secondFake.setModelsHook(hook)

	cfg := testConfig(t)
	first := nvidia1Provider(cfg, firstFake.URL())
	second := nvidia2Provider(cfg, secondFake.URL())
	third := nvidia3Provider(cfg, secondFake.URL())
	cfg.Providers = []Provider{first, second, third}
	writeProviderKey(t, first, "test-key")
	writeProviderKey(t, second, "test-key")
	writeProviderKey(t, third, "test-key")

	service := newTestService(t, cfg, discardLogger())
	result := make(chan CycleReport, 1)
	go func() {
		result <- service.RunCycle(context.Background())
	}()

	select {
	case report := <-result:
		if len(report.Providers) != 3 {
			t.Fatalf("providers = %d", len(report.Providers))
		}
		for _, provider := range report.Providers {
			if !provider.Applied {
				t.Errorf("provider %s = %+v", provider.ID, provider)
			}
		}
	case <-time.After(3 * time.Second):
		t.Fatal("providers did not reach the model endpoint in parallel")
	}
}

func TestRetryBackoff(t *testing.T) {
	// The delay doubles with every consecutive failure and is capped.
	cases := []struct {
		retryCount int
		want       time.Duration
	}{
		{0, 5 * time.Minute},
		{1, 5 * time.Minute},
		{2, 10 * time.Minute},
		{3, 20 * time.Minute},
		{10, 60 * time.Minute},
	}
	for _, testCase := range cases {
		if got := retryBackoff(testCase.retryCount); got != testCase.want {
			t.Errorf("retryBackoff(%d) = %v, want %v", testCase.retryCount, got, testCase.want)
		}
	}
}

func TestResetRetryState(t *testing.T) {
	state := ProviderState{
		Models: map[string]ModelState{
			"model-a": {Status: StatusOK, RetryCount: 3, NextRetry: time.Now().Add(time.Hour)},
			"model-b": {Status: StatusFail, RetryCount: 4, NextRetry: time.Time{}},
			"model-c": {Status: StatusOK, RetryCount: 0, NextRetry: time.Time{}},
		},
	}

	resetRetryState(&state)

	if state.Models["model-a"].RetryCount != 0 {
		t.Errorf("model-a RetryCount = %d, want 0", state.Models["model-a"].RetryCount)
	}
	if !state.Models["model-a"].NextRetry.IsZero() {
		t.Error("model-a NextRetry should be cleared")
	}
	if state.Models["model-b"].RetryCount != 0 {
		t.Errorf("model-b RetryCount = %d, want 0", state.Models["model-b"].RetryCount)
	}
	if !state.Models["model-b"].NextRetry.IsZero() {
		t.Error("model-b NextRetry should be cleared")
	}
	if state.Models["model-c"].RetryCount != 0 {
		t.Errorf("model-c RetryCount = %d, want 0", state.Models["model-c"].RetryCount)
	}
}

func TestFullRerunInterval(t *testing.T) {
	cfg := testConfig(t)
	cfg.FullRerunInterval = 3 * time.Hour

	service := newTestService(t, cfg, discardLogger())

	// Initially no last full rerun
	if !service.lastFullRerun.IsZero() {
		t.Fatal("lastFullRerun should be zero initially")
	}

	// Simulate a full rerun by setting lastFullRerun to now
	service.lastFullRerun = service.now()
	if err := service.saveLastFullRerun(); err != nil {
		t.Fatalf("save last full rerun: %v", err)
	}

	// Create a new service to load the saved time
	service2 := newTestService(t, cfg, discardLogger())
	if service2.lastFullRerun.IsZero() {
		t.Fatal("lastFullRerun should be loaded from disk")
	}

	// Check that 3 hours hasn't elapsed yet
	if service2.now().Sub(service2.lastFullRerun) >= service2.cfg.FullRerunInterval {
		t.Fatal("full rerun interval should not have elapsed yet")
	}
}

func TestRCValidationFailureKeepsAllowlist(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b")
	fake.setKey("nvapi-validate-secret")

	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "nvapi-validate-secret")

	// Pre-seed an existing allowlist
	existing := []string{"org/a", "org/b"}
	seedAllowlist(t, cfg, provider, existing)

	service := newTestService(t, cfg, discardLogger())

	// Make all probes fail transiently so no successes
	fake.setDefaultBehavior(fakeBehavior{
		status: http.StatusInternalServerError,
	})

	report := service.RunCycle(context.Background())
	if report.Providers[0].Applied {
		t.Fatal("should not apply when all probes fail")
	}

	// Verify allowlist unchanged
	data := readFile(t, rcPath(cfg, provider))
	if !strings.Contains(string(data), "org/a") {
		t.Error("existing allowlist should be preserved")
	}
	if !strings.Contains(string(data), "org/b") {
		t.Error("existing allowlist should be preserved")
	}
}

func TestModelListRefreshPrunesUnlistedModels(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b")
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, provider.Key)
	seedState(t, cfg, provider, ProviderState{Models: map[string]ModelState{
		"org/a":     okModel(0, time.Time{}),
		"org/stale": okModel(0, time.Time{}),
	}})

	service := newTestService(t, cfg, discardLogger())
	service.RunModelListRefresh(context.Background())

	rc := string(readFile(t, rcPath(cfg, provider)))
	if strings.Contains(rc, "org/stale") {
		t.Errorf("stale model still in allowlist:\n%s", rc)
	}
	if !strings.Contains(rc, "org/a") || !strings.Contains(rc, "org/b") {
		t.Errorf("expected org/a and org/b in allowlist:\n%s", rc)
	}
	state, _ := loadProviderState(cfg, provider, discardLogger())
	if _, ok := state.Models["org/stale"]; ok {
		t.Error("stale model still in state")
	}
	if _, ok := state.Models["org/b"]; !ok {
		t.Error("new model org/b not registered in state")
	}
}

func TestModelListRefreshUpdatesContextWindows(t *testing.T) {
	fake := newFakeNIM(t)
	fake.setModelsBody(`{"data":[{"id":"org/a","context_window":131072}]}`)
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, provider.Key)
	seedState(t, cfg, provider, ProviderState{Models: map[string]ModelState{
		"org/a": {Status: StatusOK, ContextWindow: 64000},
	}})

	service := newTestService(t, cfg, discardLogger())
	service.RunModelListRefresh(context.Background())

	state, _ := loadProviderState(cfg, provider, discardLogger())
	if got := state.Models["org/a"].ContextWindow; got != 131072 {
		t.Errorf("context window = %d, want 131072", got)
	}
	rc := string(readFile(t, rcPath(cfg, provider)))
	if strings.Count(rc, "--context-window 131072") != 1 {
		t.Errorf("allowlist does not contain updated context window:\n%s", rc)
	}
	if strings.Contains(rc, "--context-window 64000") {
		t.Errorf("allowlist contains stale context window:\n%s", rc)
	}
}

func TestWriteAllowlistsFromState(t *testing.T) {
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, "http://127.0.0.1:1/v1")
	provider.Primary = "meta/llama-3.2-90b-vision-instruct"
	provider.Small = "bigcode/starcoder2-15b"
	cfg.Providers = []Provider{provider}
	seedState(t, cfg, provider, ProviderState{Models: map[string]ModelState{
		"meta/llama-3.2-90b-vision-instruct": {Status: StatusOK, ContextWindow: 131072},
		"bigcode/starcoder2-15b":             {Status: StatusOK, ContextWindow: 32768},
	}})

	service := newTestService(t, cfg, discardLogger())
	if err := service.WriteAllowlists(); err != nil {
		t.Fatalf("WriteAllowlists: %v", err)
	}
	want := strings.Join([]string{
		"model add 'nvidia1/bigcode/starcoder2-15b' --name 'starcoder2-15b' --supports-images false --max-attachments 0 --reasoning-effort max --context-window 32768 --default-max-tokens 16384",
		"model add 'nvidia1/meta/llama-3.2-90b-vision-instruct' --name 'llama-3.2-90b-vision-instruct' --supports-images true --max-attachments 0 --reasoning-effort max --context-window 131072 --default-max-tokens 32768",
		"model large 'nvidia1/meta/llama-3.2-90b-vision-instruct'",
		"model small 'nvidia1/bigcode/starcoder2-15b'",
		"",
	}, "\n")
	if rc := string(readFile(t, rcPath(cfg, provider))); rc != want {
		t.Errorf("allowlist:\n%s\nwant:\n%s", rc, want)
	}
}

func TestHealthyModelsAreNotReprobedWithinRecheckWindow(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	cfg := testConfig(t)
	cfg.HealthyRecheckInterval = 30 * time.Minute
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")
	service := newTestService(t, cfg, discardLogger())

	first := service.RunCycle(context.Background())
	if !first.Providers[0].Applied {
		t.Fatalf("first report = %+v", first.Providers[0])
	}
	probed := len(fake.snapshotRequests())
	if probed == 0 {
		t.Fatal("first cycle did not probe the model")
	}

	second := service.RunCycle(context.Background())
	if second.Providers[0].Applied {
		t.Fatalf("second cycle applied a change: %+v", second.Providers[0])
	}
	if got := len(fake.snapshotRequests()); got != probed {
		t.Errorf("healthy model was re-probed: requests = %d, want %d", got, probed)
	}
}

func TestMediaProbesOnlyRunForMediaTargets(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")
	service := newTestService(t, cfg, discardLogger())

	service.RunCycle(context.Background())
	first := len(fake.snapshotRequests())
	if first != 4 {
		t.Fatalf("first cycle requests = %d, want 4 (liveness + 3 media probes)", first)
	}

	service.now = func() time.Time { return time.Now().Add(time.Minute) }
	service.RunCycle(context.Background())
	second := len(fake.snapshotRequests())
	if second != first+1 {
		t.Errorf("second cycle requests = %d, want %d (liveness only)", second, first+1)
	}
}

func TestMediaProbesRepeatAfterRecheckWindow(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")
	service := newTestService(t, cfg, discardLogger())

	service.RunCycle(context.Background())
	first := len(fake.snapshotRequests())
	if first != 4 {
		t.Fatalf("first cycle requests = %d, want 4 (liveness + 3 media probes)", first)
	}

	service.now = func() time.Time { return time.Now().Add(cfg.MediaRecheckInterval + time.Minute) }
	service.RunCycle(context.Background())
	second := len(fake.snapshotRequests())
	if second != first+4 {
		t.Errorf("requests after media window = %d, want %d (liveness + 3 media probes)", second, first+4)
	}
}

func TestProbeSlotsAreSharedAcrossProviders(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b", "org/c", "org/d")
	fake.setDefaultBehavior(fakeBehavior{delay: 25 * time.Millisecond})
	cfg := testConfig(t)
	cfg.MaxProbeConcurrency = 2
	provider1 := nvidia1Provider(cfg, fake.URL())
	provider2 := nvidia2Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider1, provider2}
	writeProviderKey(t, provider1, "test-key")
	writeProviderKey(t, provider2, "test-key")
	service := newTestService(t, cfg, discardLogger())

	service.RunCycle(context.Background())
	if got := fake.snapshotMaxConcurrent(); got > cfg.MaxProbeConcurrency {
		t.Errorf("concurrent probe requests = %d, want at most %d", got, cfg.MaxProbeConcurrency)
	}
}

func TestOverloadKeepsModelStatus(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b")
	fake.setBehavior("org/a", fakeBehavior{status: 200, body: `{"choices":[{"message":{"content":"ok"}}]}`})
	fake.setBehavior("org/b", fakeBehavior{status: 503, body: `{"error":{"type":"Overloaded","code":503}}`})
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")
	seedState(t, cfg, provider, ProviderState{Models: map[string]ModelState{
		"org/a": {Status: StatusOK, Type: TypeChat, CheckedAt: time.Now().Add(-time.Hour)},
		"org/b": {Status: StatusOK, Type: TypeChat, CheckedAt: time.Now().Add(-time.Hour)},
	}})
	service := newTestService(t, cfg, discardLogger())

	service.RunCycle(context.Background())
	state, _ := loadProviderState(cfg, provider, discardLogger())
	model := state.Models["org/b"]
	if model.Status != StatusOK {
		t.Errorf("status after overload = %q, want %q", model.Status, StatusOK)
	}
	if !model.NextRetry.After(service.now()) {
		t.Errorf("next retry = %v, want a backoff in the future", model.NextRetry)
	}
	allowlist := string(readFile(t, rcPath(cfg, provider)))
	if !strings.Contains(allowlist, "'nvidia1/org/b'") {
		t.Errorf("overloaded model was dropped from the allowlist:\n%s", allowlist)
	}
}

func TestProbeStopsAfterOverload(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b", "org/c", "org/d", "org/e")
	fake.setDefaultBehavior(fakeBehavior{status: 503, body: `{"error":{"type":"Overloaded","code":503}}`})
	prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
	results, _, _ := prober.probeAllFull(context.Background(), []string{"org/a", "org/b", "org/c", "org/d", "org/e"}, 1, nil)
	if len(results) == 0 {
		t.Fatal("no probe result")
	}
	for id, result := range results {
		if result != ResultOverloaded {
			t.Errorf("result for %s = %s, want overloaded", id, result)
		}
	}
	if got := len(fake.snapshotRequests()); got >= 5 {
		t.Errorf("requests after overload = %d, want fewer than all models", got)
	}
}

func TestFailingModelsBackOffAcrossCycles(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b")
	fake.setBehavior("org/a", fakeBehavior{status: 500})
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")
	seedState(t, cfg, provider, ProviderState{Models: map[string]ModelState{
		"org/a": okModel(0, time.Time{}),
		"org/b": okModel(0, time.Time{}),
	}})
	service := newTestService(t, cfg, discardLogger())

	service.RunCycle(context.Background())
	first := len(fake.snapshotRequests())
	if first == 0 {
		t.Fatal("first cycle did not probe the models")
	}

	service.now = func() time.Time { return time.Now().Add(time.Minute) }
	service.RunCycle(context.Background())
	second := len(fake.snapshotRequests()) - first
	if second != 1 {
		t.Errorf("second cycle requests = %d, want 1 (only the healthy model)", second)
	}
}

func TestProviderIsPausedAfterOverload(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	fake.setDefaultBehavior(fakeBehavior{status: 503, body: `{"error":{"type":"Overloaded","code":503}}`})
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")
	service := newTestService(t, cfg, discardLogger())

	service.RunCycle(context.Background())
	until, paused := service.providerPaused(provider.ID)
	if !paused {
		t.Fatal("provider was not paused after an overloaded response")
	}
	if !until.After(service.now()) {
		t.Errorf("pause deadline = %v", until)
	}

	before := len(fake.snapshotRequests())
	service.RunCycle(context.Background())
	if got := len(fake.snapshotRequests()); got != before {
		t.Errorf("paused provider was probed again: requests = %d, want %d", got, before)
	}
}
