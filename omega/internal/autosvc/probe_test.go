package autosvc

import (
	"context"
	"errors"
	"reflect"
	"sync"
	"testing"
	"time"
)

func TestFetchModels(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b", "org/a", " ")
	prober := NewProber(newHTTPClient(2), fake.URL()+"/v1", "test-key")

	models, err := prober.fetchModels(context.Background())
	if err != nil {
		t.Fatalf("fetch models: %v", err)
	}
	if !reflect.DeepEqual(models, []string{"org/a", "org/b"}) {
		t.Errorf("models = %v", models)
	}
}

func TestFetchModelCatalogContextWindows(t *testing.T) {
	fake := newFakeNIM(t)
	fake.setModelsBody(`{"data":[{"id":"org/a","context_window":1048576},{"id":"org/b"},{"id":"org/c","context_window":0},{"id":"org/d","context_window":-1}]}`)
	prober := NewProber(newHTTPClient(2), fake.URL()+"/v1", "test-key")

	catalog, err := prober.fetchModelCatalog(context.Background())
	if err != nil {
		t.Fatalf("fetch model catalog: %v", err)
	}
	if !reflect.DeepEqual(catalog.IDs, []string{"org/a", "org/b", "org/c", "org/d"}) {
		t.Errorf("models = %v", catalog.IDs)
	}
	wantWindows := map[string]int{"org/a": 1048576}
	if !reflect.DeepEqual(catalog.ContextWindows, wantWindows) {
		t.Errorf("context windows = %v, want %v", catalog.ContextWindows, wantWindows)
	}
}

func TestFetchModelsErrors(t *testing.T) {
	t.Run("empty list", func(t *testing.T) {
		fake := newFakeNIM(t)
		prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
		_, err := prober.fetchModels(context.Background())
		if !errors.Is(err, errNoModels) {
			t.Fatalf("error = %v", err)
		}
	})

	t.Run("unauthorized", func(t *testing.T) {
		fake := newFakeNIM(t, "org/a")
		fake.setKey("different-key")
		prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
		_, err := prober.fetchModels(context.Background())
		var status *statusError
		if !errors.As(err, &status) || status.Code != 401 {
			t.Fatalf("error = %v", err)
		}
	})

	t.Run("server error", func(t *testing.T) {
		fake := newFakeNIM(t, "org/a")
		fake.setModelsStatus(503)
		prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
		_, err := prober.fetchModels(context.Background())
		var status *statusError
		if !errors.As(err, &status) || status.Code != 503 {
			t.Fatalf("error = %v", err)
		}
	})

	t.Run("malformed", func(t *testing.T) {
		fake := newFakeNIM(t, "org/a")
		fake.setModelsBody("{not json")
		prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
		if _, err := prober.fetchModels(context.Background()); err == nil {
			t.Fatal("expected malformed model list error")
		}
	})

	t.Run("null data", func(t *testing.T) {
		fake := newFakeNIM(t, "org/a")
		fake.setModelsBody(`{"data":null}`)
		prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
		_, err := prober.fetchModels(context.Background())
		if !errors.Is(err, errNoModels) {
			t.Fatalf("error = %v", err)
		}
	})

	t.Run("network error", func(t *testing.T) {
		fake := newFakeNIM(t, "org/a")
		prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
		fake.server.Close()
		if _, err := prober.fetchModels(context.Background()); err == nil {
			t.Fatal("expected network error")
		}
	})
}

func TestProbeOneClassification(t *testing.T) {
	tests := []struct {
		name     string
		behavior fakeBehavior
		want     Result
	}{
		{name: "success", behavior: fakeBehavior{status: 200, body: `{"choices":[{"message":{"content":"ok"}}]}`}, want: ResultOK},
		{name: "empty choices", behavior: fakeBehavior{status: 200, body: `{"choices":[]}`}, want: ResultDead},
		{name: "null choices", behavior: fakeBehavior{status: 200, body: `{"choices":null}`}, want: ResultDead},
		{name: "empty object", behavior: fakeBehavior{status: 200, body: `{}`}, want: ResultDead},
		{name: "error body", behavior: fakeBehavior{status: 200, body: `{"error":{"message":"boom"}}`}, want: ResultTransient},
		{name: "malformed body", behavior: fakeBehavior{status: 200, body: `{not json`}, want: ResultTransient},
		{name: "unauthorized", behavior: fakeBehavior{status: 401}, want: ResultAuth},
		{name: "forbidden", behavior: fakeBehavior{status: 403}, want: ResultAuth},
		{name: "bad request", behavior: fakeBehavior{status: 400}, want: ResultDead},
		{name: "not found", behavior: fakeBehavior{status: 404}, want: ResultNotRouted},
		{name: "gone", behavior: fakeBehavior{status: 410}, want: ResultNotRouted},
		{name: "method not allowed", behavior: fakeBehavior{status: 405}, want: ResultDead},
		{name: "unprocessable", behavior: fakeBehavior{status: 422}, want: ResultDead},
		{name: "request timeout", behavior: fakeBehavior{status: 408}, want: ResultTransient},
		{name: "conflict", behavior: fakeBehavior{status: 409}, want: ResultTransient},
		{name: "too early", behavior: fakeBehavior{status: 425}, want: ResultTransient},
		{name: "rate limited", behavior: fakeBehavior{status: 429}, want: ResultTransient},
		{name: "server error", behavior: fakeBehavior{status: 500}, want: ResultTransient},
		{name: "unavailable", behavior: fakeBehavior{status: 503}, want: ResultOverloaded},
		{name: "teapot", behavior: fakeBehavior{status: 418}, want: ResultTransient},
	}

	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			fake := newFakeNIM(t, "org/a")
			fake.setBehavior("org/a", test.behavior)
			prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
			if got := prober.probeOne(context.Background(), "org/a"); got != test.want {
				t.Errorf("result = %s, want %s", got, test.want)
			}
		})
	}
}

func TestProbeOneNetworkError(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
	fake.server.Close()
	if got := prober.probeOne(context.Background(), "org/a"); got != ResultTransient {
		t.Errorf("result = %s", got)
	}
}

func TestProbeOneTimeout(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	fake.setBehavior("org/a", fakeBehavior{delay: 2 * time.Second})
	prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")

	ctx, cancel := context.WithTimeout(context.Background(), 50*time.Millisecond)
	defer cancel()
	start := time.Now()
	if got := prober.probeOne(ctx, "org/a"); got != ResultTransient {
		t.Errorf("result = %s", got)
	}
	if elapsed := time.Since(start); elapsed > time.Second {
		t.Errorf("probe took %v", elapsed)
	}
}

func TestProbeAllBoundsConcurrency(t *testing.T) {
	fake := newFakeNIM(t)
	fake.setDefaultBehavior(fakeBehavior{delay: 20 * time.Millisecond})
	prober := NewProber(newHTTPClient(2), fake.URL(), "test-key")

	models := []string{"m0", "m1", "m2", "m3", "m4", "m5"}
	results, timedOut := prober.probeAll(context.Background(), models, 2)
	if timedOut {
		t.Error("unexpected timeout")
	}
	if len(results) != len(models) {
		t.Errorf("results = %d", len(results))
	}
	for _, id := range models {
		if results[id] != ResultOK {
			t.Errorf("%s = %s", id, results[id])
		}
	}
	if max := fake.snapshotMaxConcurrent(); max > 2 {
		t.Errorf("max concurrency = %d", max)
	}
}

func TestProbeAllRespectsDeadline(t *testing.T) {
	fake := newFakeNIM(t, "m0", "m1", "m2")
	fake.setDefaultBehavior(fakeBehavior{delay: 2 * time.Second})
	prober := NewProber(newHTTPClient(2), fake.URL(), "test-key")

	ctx, cancel := context.WithTimeout(context.Background(), 100*time.Millisecond)
	defer cancel()
	start := time.Now()
	results, timedOut := prober.probeAll(ctx, []string{"m0", "m1", "m2"}, 2)
	if !timedOut {
		t.Error("expected timed out")
	}
	if elapsed := time.Since(start); elapsed > time.Second {
		t.Errorf("probe all took %v", elapsed)
	}
	for id, result := range results {
		if result == ResultOK {
			t.Errorf("%s unexpectedly succeeded", id)
		}
	}
}

func TestProbeAllCanceledContext(t *testing.T) {
	fake := newFakeNIM(t, "m0")
	prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
	ctx, cancel := context.WithCancel(context.Background())
	cancel()

	results, timedOut := prober.probeAll(ctx, []string{"m0"}, 1)
	if !timedOut {
		t.Error("expected timed out")
	}
	for id, result := range results {
		if result == ResultOK {
			t.Errorf("%s unexpectedly succeeded", id)
		}
	}
}

func TestProberUsesAuthorizationHeader(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
	if got := prober.probeOne(context.Background(), "org/a"); got != ResultOK {
		t.Fatalf("result = %s (authorization header not accepted)", got)
	}
	requests := fake.snapshotRequests()
	if len(requests) != 1 || requests[0] != "org/a" {
		t.Errorf("requests = %v", requests)
	}
}

func TestConcurrentProbesDoNotRace(t *testing.T) {
	fake := newFakeNIM(t)
	fake.setDefaultBehavior(fakeBehavior{delay: 5 * time.Millisecond})
	prober := NewProber(newHTTPClient(4), fake.URL(), "test-key")

	var wg sync.WaitGroup
	for i := 0; i < 4; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			results, _ := prober.probeAll(context.Background(), []string{"a", "b", "c", "d"}, 4)
			if len(results) != 4 {
				t.Errorf("results = %d", len(results))
			}
		}()
	}
	wg.Wait()
}

func TestProbeChatMedia(t *testing.T) {
	t.Run("supported", func(t *testing.T) {
		fake := newFakeNIM(t, "org/vlm")
		fake.setVisionBehavior(200, `{"choices":[{"message":{"content":"a pixel"}}]}`)
		prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
		v := prober.probeChatMedia(context.Background(), "org/vlm", "image")
		if !v.known || !v.supported {
			t.Errorf("media = %+v, want known+supported", v)
		}
	})
	t.Run("text-only rejection", func(t *testing.T) {
		fake := newFakeNIM(t, "org/text")
		fake.setVisionBehavior(400, `{"error":{"message":"This model does not support image data."}}`)
		prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
		v := prober.probeChatMedia(context.Background(), "org/text", "image")
		if !v.known || v.supported {
			t.Errorf("media = %+v, want known+unsupported", v)
		}
	})
	t.Run("inconclusive on 429", func(t *testing.T) {
		fake := newFakeNIM(t, "org/limited")
		fake.setVisionBehavior(429, `{"error":{"message":"rate limited"}}`)
		prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
		v := prober.probeChatMedia(context.Background(), "org/limited", "image")
		if v.known {
			t.Errorf("media = %+v, want unknown", v)
		}
	})
	t.Run("inconclusive on unrelated 400", func(t *testing.T) {
		fake := newFakeNIM(t, "org/badreq")
		fake.setVisionBehavior(400, `{"error":{"message":"max_tokens too large"}}`)
		prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
		v := prober.probeChatMedia(context.Background(), "org/badreq", "image")
		if v.known {
			t.Errorf("media = %+v, want unknown for non-modality 400", v)
		}
	})
}

func TestProbeAllFullCollectsMedia(t *testing.T) {
	fake := newFakeNIM(t, "org/a", "org/b")
	fake.setVisionBehavior(200, `{"choices":[{"message":{"content":"ok"}}]}`)
	prober := NewProber(newHTTPClient(2), fake.URL(), "test-key")
	results, media, _ := prober.probeAllFull(context.Background(), []string{"org/a", "org/b"}, 2, map[string]bool{"org/a": true, "org/b": true})
	if results["org/a"] != ResultOK {
		t.Errorf("liveness = %s", results["org/a"])
	}
	if m, ok := media["org/a"]; ok {
		if im, known := m["image"]; !known || !im.known || !im.supported {
			t.Errorf("media[org/a][image] = %+v", im)
		}
	}
}

func TestProbeAllFullSkipsMediaWithoutTarget(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	fake.setVisionBehavior(200, `{"choices":[{"message":{"content":"ok"}}]}`)
	prober := NewProber(newHTTPClient(2), fake.URL(), "test-key")
	results, media, _ := prober.probeAllFull(context.Background(), []string{"org/a"}, 2, nil)
	if results["org/a"] != ResultOK {
		t.Errorf("liveness = %s", results["org/a"])
	}
	if _, ok := media["org/a"]; ok {
		t.Errorf("media probes must be skipped when the model is not a media target")
	}
}

func TestProbeChatMediaTextOnlyRejectionPhrasings(t *testing.T) {
	cases := []struct {
		name      string
		status    int
		body      string
		modality  string
		wantSup   bool
		wantKnown bool
	}{
		{"multi-modal rejection", 400, `{"object":"error","message":"Your model does not support multi-modal inputs"}`, "image", false, true},
		{"image rejection", 400, `{"error":{"message":"This model does not support image data."}}`, "image", false, true},
		{"audio tower missing", 400, `{"error":{"message":"Audio input was provided but the model does not have an audio tower."}}`, "audio", false, true},
		{"video not supported", 400, `{"error":{"message":"This model does not support video input."}}`, "video", false, true},
		{"image-only model", 400, `{"object":"error","message":"Content cannot be a plain string. The model does not support text input."}`, "image", true, true},
		{"unrelated 400", 400, `{"error":{"message":"max_tokens too large"}}`, "image", false, false},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			fake := newFakeNIM(t, "org/m")
			fake.setVisionBehavior(tc.status, tc.body)
			prober := NewProber(newHTTPClient(1), fake.URL(), "test-key")
			v := prober.probeChatMedia(context.Background(), "org/m", tc.modality)
			if v.known != tc.wantKnown || (v.known && v.supported != tc.wantSup) {
				t.Errorf("media = %+v, want supported=%v known=%v", v, tc.wantSup, tc.wantKnown)
			}
		})
	}
}

// A model that rejects the probe's small token budget is reachable, not dead:
// the probe retries once with a realistic budget and registers it.
func TestProbeRetriesOnMaxTokensComplaint(t *testing.T) {
	fake := newFakeNIM(t, "org/a")
	fake.setMinMaxTokens(512) // the 16-token probe budget must be retried larger
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, fake.URL())
	cfg.Providers = []Provider{provider}
	writeProviderKey(t, provider, "test-key")
	service := newTestService(t, cfg, discardLogger())
	report := service.RunCycle(context.Background())
	if report.TimedOut {
		t.Fatal("cycle timed out")
	}
	state, _ := loadProviderState(cfg, provider, discardLogger())
	if got := state.Models["org/a"].Status; got != StatusOK {
		t.Errorf("status = %q, want ok (a token-budget 400 must not kill the model)", got)
	}
	// A gated attempt never reaches the request log, so one logged request is
	// the retry itself.
	fake.mu.Lock()
	attempts := len(fake.requests)
	fake.mu.Unlock()
	if attempts != 1 {
		t.Errorf("chat attempts = %d, want exactly the retry", attempts)
	}
}
