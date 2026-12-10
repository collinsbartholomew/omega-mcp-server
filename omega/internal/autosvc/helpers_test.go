package autosvc

import (
	"bytes"
	"encoding/json"
	"io"
	"log"
	"log/slog"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"testing"
	"time"
)

type fakeBehavior struct {
	status int
	body   string
	delay  time.Duration
}

type fakeNIM struct {
	t      *testing.T
	server *httptest.Server

	mu              sync.Mutex
	models          []string
	modelsStatus    int
	modelsBody      string
	modelsDelay     time.Duration
	key             string
	behaviors       map[string]fakeBehavior
	defaultBehavior fakeBehavior
	visionStatus    int
	visionBody      string
	modelsHook      func(*http.Request)
	// minMaxTokens emulates providers that reject a too-small request budget.
	minMaxTokens  int
	requests      []string
	current       int
	maxConcurrent int
}

func newFakeNIM(t *testing.T, models ...string) *fakeNIM {
	t.Helper()
	fake := &fakeNIM{
		t:         t,
		models:    models,
		key:       "test-key",
		behaviors: make(map[string]fakeBehavior),
	}
	server := httptest.NewUnstartedServer(http.HandlerFunc(fake.handle))
	server.Config.ErrorLog = log.New(io.Discard, "", 0)
	server.Start()
	fake.server = server
	t.Cleanup(server.Close)
	return fake
}

func (f *fakeNIM) URL() string {
	return f.server.URL
}

func (f *fakeNIM) setKey(key string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.key = key
}

func (f *fakeNIM) setModelsStatus(status int) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.modelsStatus = status
}

func (f *fakeNIM) setModelsBody(body string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.modelsBody = body
}

func (f *fakeNIM) setModelsDelay(delay time.Duration) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.modelsDelay = delay
}

func (f *fakeNIM) setMinMaxTokens(min int) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.minMaxTokens = min
}

func (f *fakeNIM) setModelsHook(hook func(*http.Request)) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.modelsHook = hook
}

func (f *fakeNIM) setModels(models []string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.models = append([]string(nil), models...)
}

func (f *fakeNIM) setBehavior(model string, behavior fakeBehavior) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.behaviors[model] = behavior
}

// setVisionBehavior controls the response to image-probe requests (bodies
// containing image_url). Default is a 400 image-modality rejection.
func (f *fakeNIM) setVisionBehavior(status int, body string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.visionStatus = status
	f.visionBody = body
}

func (f *fakeNIM) setDefaultBehavior(behavior fakeBehavior) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.defaultBehavior = behavior
}

func (f *fakeNIM) snapshotRequests() []string {
	f.mu.Lock()
	defer f.mu.Unlock()
	return append([]string(nil), f.requests...)
}

func (f *fakeNIM) snapshotMaxConcurrent() int {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.maxConcurrent
}

func (f *fakeNIM) handle(w http.ResponseWriter, r *http.Request) {
	f.mu.Lock()
	key := f.key
	f.mu.Unlock()

	if key != "" && r.Header.Get("Authorization") != "Bearer "+key {
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(http.StatusUnauthorized)
		io.WriteString(w, `{"error":{"message":"unauthorized"}}`)
		return
	}

	path := strings.TrimPrefix(r.URL.Path, "/v1")
	switch path {
	case "/models":
		f.mu.Lock()
		status := f.modelsStatus
		body := f.modelsBody
		delay := f.modelsDelay
		hook := f.modelsHook
		models := append([]string(nil), f.models...)
		f.mu.Unlock()

		if hook != nil {
			hook(r)
		}

		if status == 0 {
			status = http.StatusOK
		}
		if body == "" {
			type entry struct {
				ID string `json:"id"`
			}
			list := make([]entry, 0, len(models))
			for _, id := range models {
				list = append(list, entry{ID: id})
			}
			raw, err := json.Marshal(map[string]any{"data": list})
			if err != nil {
				f.t.Errorf("marshal fake model list: %v", err)
				status = http.StatusInternalServerError
				body = `{"error":"internal"}`
			} else {
				body = string(raw)
			}
		}
		waitForRequest(r, delay)
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(status)
		io.WriteString(w, body)
	case "/chat/completions":
		raw, _ := io.ReadAll(io.LimitReader(r.Body, 1<<20))
		var payload struct {
			Model     string `json:"model"`
			MaxTokens int    `json:"max_tokens"`
		}
		if err := json.Unmarshal(raw, &payload); err != nil {
			http.Error(w, "bad request", http.StatusBadRequest)
			return
		}
		f.mu.Lock()
		minMaxTokens := f.minMaxTokens
		f.mu.Unlock()
		if minMaxTokens > 0 && payload.MaxTokens > 0 && payload.MaxTokens < minMaxTokens {
			w.Header().Set("Content-Type", "application/json")
			w.WriteHeader(http.StatusBadRequest)
			io.WriteString(w, `{"error":{"message":"max_tokens must be at least 512"}}`)
			return
		}
		f.mu.Lock()
		f.requests = append(f.requests, payload.Model)
		f.current++
		if f.current > f.maxConcurrent {
			f.maxConcurrent = f.current
		}
		behavior, ok := f.behaviors[payload.Model]
		if !ok {
			behavior = f.defaultBehavior
		}
		defer func() {
			f.mu.Lock()
			f.current--
			f.mu.Unlock()
		}()
		if strings.Contains(string(raw), "image_url") || strings.Contains(string(raw), "input_audio") || strings.Contains(string(raw), "video_url") {
			status := f.visionStatus
			body := f.visionBody
			if status == 0 {
				status = http.StatusBadRequest
			}
			if body == "" {
				body = `{"error":{"message":"This model does not support image data."}}`
			}
			f.mu.Unlock()
			w.Header().Set("Content-Type", "application/json")
			w.WriteHeader(status)
			io.WriteString(w, body)
			return
		}
		f.mu.Unlock()

		if behavior.status == 0 {
			behavior.status = http.StatusOK
		}
		if behavior.body == "" {
			behavior.body = `{"choices":[{"message":{"content":"ok"}}]}`
		}
		waitForRequest(r, behavior.delay)
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(behavior.status)
		io.WriteString(w, behavior.body)
	default:
		http.NotFound(w, r)
	}
}

func waitForRequest(r *http.Request, delay time.Duration) {
	if delay <= 0 {
		return
	}
	timer := time.NewTimer(delay)
	defer timer.Stop()
	select {
	case <-timer.C:
	case <-r.Context().Done():
	}
}

func testConfig(t *testing.T) Config {
	t.Helper()
	root := t.TempDir()
	cfg := Config{
		BaseURL:                "http://127.0.0.1:1/v1",
		Interval:               30 * time.Minute,
		ProbeTimeout:           15 * time.Minute,
		ProviderTimeout:        15 * time.Minute,
		FullRerunInterval:      3 * time.Hour,
		ModelsTimeout:          5 * time.Second,
		Concurrency:            4,
		MaxProbeConcurrency:    4,
		HealthyRecheckInterval: time.Nanosecond,
		MediaRecheckInterval:   time.Hour,
		OverloadCooldown:       time.Minute,
		ProbingEnabled:         true,
		ConfigDir:              filepath.Join(root, "config"),
		StateDir:               filepath.Join(root, "state"),
	}
	cfg.ProviderDir = filepath.Join(cfg.StateDir, "providers")
	cfg.LockFile = filepath.Join(cfg.StateDir, "lock")
	cfg.StatusFile = filepath.Join(cfg.StateDir, "status.json")
	return cfg
}

func nvidia1Provider(cfg Config, baseURL string) Provider {
	return Provider{
		ID:      "nvidia1",
		Name:    "NVIDIA 1",
		Key:     "test-key",
		KeyFile: filepath.Join(cfg.ConfigDir, "nim.env"),
		BaseURL: baseURL,
		Primary: "nvidia/nemotron-3-ultra-550b-a55b",
		Small:   "nvidia/nemotron-3.5-lightning-30b-a3b",
	}
}

func nvidia2Provider(cfg Config, baseURL string) Provider {
	return Provider{
		ID:      "nvidia2",
		Name:    "NVIDIA 2",
		Key:     "test-key",
		KeyFile: filepath.Join(cfg.ConfigDir, "nim2.env"),
		BaseURL: baseURL,
	}
}

func nvidia3Provider(cfg Config, baseURL string) Provider {
	return Provider{
		ID:      "nvidia3",
		Name:    "NVIDIA 3",
		Key:     "test-key",
		KeyFile: filepath.Join(cfg.ConfigDir, "nim3.env"),
		BaseURL: baseURL,
	}
}

func writeProviderKey(t *testing.T, provider Provider, key string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(provider.KeyFile), 0o700); err != nil {
		t.Fatalf("create key directory: %v", err)
	}
	content := "export API_KEY='" + key + "'\n"
	if err := os.WriteFile(provider.KeyFile, []byte(content), 0o600); err != nil {
		t.Fatalf("write key file: %v", err)
	}
	if err := os.Chmod(provider.KeyFile, 0o600); err != nil {
		t.Fatalf("chmod key file: %v", err)
	}
}

func discardLogger() *slog.Logger {
	return slog.New(slog.NewTextHandler(io.Discard, nil))
}

func bufferLogger(buffer *bytes.Buffer) *slog.Logger {
	return slog.New(slog.NewTextHandler(buffer, &slog.HandlerOptions{Level: slog.LevelDebug}))
}

func newTestService(t *testing.T, cfg Config, logger *slog.Logger) *Service {
	t.Helper()
	if logger == nil {
		logger = discardLogger()
	}
	service, err := NewService(cfg, logger)
	if err != nil {
		t.Fatalf("new service: %v", err)
	}
	return service
}

// assertPerm checks a file mode on Unix and the only meaningful property on
// Windows, where os.FileMode is synthesized from the read-only attribute.
func assertPerm(t *testing.T, info os.FileInfo, perm os.FileMode) {
	t.Helper()
	if runtime.GOOS == "windows" {
		if info.Mode().Perm()&0o200 == 0 {
			t.Errorf("mode = %04o: file unexpectedly read-only on windows", info.Mode().Perm())
		}
		return
	}
	if info.Mode().Perm() != perm {
		t.Errorf("mode = %04o, want %04o", info.Mode().Perm(), perm)
	}
}

// testHome is an absolute home directory on the host OS: loadConfig rejects a
// HOME that filepath.IsAbs says is not absolute, and a rooted-but-driveless
// \home	est is not absolute on Windows.
func testHome() string {
	if runtime.GOOS == "windows" {
		return `C:\home\test`
	}
	return "/home/test"
}

// testPath turns a Unix-style absolute path into an absolute path on the host
// OS (on Windows a drive prefix is added).
func testPath(unixPath string) string {
	if runtime.GOOS != "windows" {
		return unixPath
	}
	return `C:\` + strings.TrimPrefix(strings.TrimPrefix(unixPath, "/"), "/")
}

func readFile(t *testing.T, path string) []byte {
	t.Helper()
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("read %s: %v", path, err)
	}
	return data
}

func assertNoSecretInTree(t *testing.T, root, secret, allowedPath string) {
	t.Helper()
	err := filepath.Walk(root, func(path string, info os.FileInfo, err error) error {
		if err != nil {
			return err
		}
		if info.IsDir() || filepath.Clean(path) == filepath.Clean(allowedPath) {
			return nil
		}
		data, err := os.ReadFile(path)
		if err != nil {
			return err
		}
		if strings.Contains(string(data), secret) {
			t.Errorf("secret found in %s", path)
		}
		return nil
	})
	if err != nil {
		t.Fatalf("walk %s: %v", root, err)
	}
}

// A cycle pass counts only genuine failures. A provider that was skipped
// because nothing was due, or one that is transiently unavailable and kept its
// previous allowlist, deferred instead of failed: counting those made the
// periodic sync unit report failure on every overloaded pass even though the
// cycle did exactly what it should.
func TestProviderFailuresIgnoresDeferredProviders(t *testing.T) {
	reason := func(text string) *string { return &text }
	report := CycleReport{Providers: []ProviderReport{
		{ID: "hms2", Applied: false, Deferred: true, Reason: "no successful probes; previous allowlist kept", Error: reason("no successful probes; previous allowlist kept")},
		{ID: "tokenharbor3", Applied: false, Deferred: true, Reason: "no models due for probing", Error: reason("no models due for probing")},
		{ID: "nvidia1", Applied: true, Reason: "updated"},
		{ID: "coarena4", Applied: false, Reason: "model list failed", Error: reason("model list failed")},
	}}
	if got := providerFailures(report); got != 1 {
		t.Fatalf("providerFailures = %d, want 1 (only the failed model list)", got)
	}
	onlyDeferred := CycleReport{Providers: []ProviderReport{
		{ID: "hms3", Applied: false, Deferred: true, Reason: "no successful probes; previous allowlist kept", Error: reason("no successful probes; previous allowlist kept")},
	}}
	if got := providerFailures(onlyDeferred); got != 0 {
		t.Fatalf("providerFailures(deferred only) = %d, want 0", got)
	}
}

// TestMain makes the whole package hermetic against the machine it runs on.
// The daemon exports its own credentials (OMEGA_BRIDGE_AUTH_TOKEN, the
// <FAMILY>_AGENT_<N> keys) into the shell rc files so GUI-launched clients can
// read them, and the settings loader gives the process environment precedence
// over the settings file - which is correct for the daemon and poison for a
// test: every OMEGA_* variable this shell exports would otherwise win over the
// file the test wrote, and the bridge token, base URL or a key would come from
// the developer's machine instead of the fixture.
func TestMain(m *testing.M) {
	for _, entry := range os.Environ() {
		name, _, _ := strings.Cut(entry, "=")
		if strings.HasPrefix(name, "OMEGA_") {
			_ = os.Unsetenv(name)
		}
	}
	os.Exit(m.Run())
}
