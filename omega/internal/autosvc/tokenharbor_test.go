package autosvc

import (
	"context"
	"reflect"
	"strings"
	"testing"
)

// TestFetchModelCatalogFreeOnly proves the free gate: paid routes never reach
// the catalog, and the metadata that drives context, thinking and naming is
// read from Token Harbor's field names (context_length, label, reasoning).
func TestFetchModelCatalogFreeOnly(t *testing.T) {
	fake := newFakeNIM(t)
	fake.setModelsBody(`{"data":[
		{"id":"deepseek-v4-flash:free","label":"DeepSeek V4 Flash (Free)","context_length":1000000,"max_output_tokens":128000,"pricing":{"input_usd_per_1m":0,"output_usd_per_1m":0,"cache_read_usd_per_1m":0,"cache_write_usd_per_1m":0},"reasoning":{"can_disable":null}},
		{"id":"deepseek-v4.1-flash:free","label":"DeepSeek V4.1 Flash (Free)","context_length":1048576,"pricing":{"input_usd_per_1m":0,"output_usd_per_1m":0,"cache_read_usd_per_1m":0,"cache_write_usd_per_1m":0},"reasoning":{"can_disable":true}},
		{"id":"gpt-6-luna","label":"GPT-6 Luna","context_length":320000,"pricing":{"input_usd_per_1m":3,"output_usd_per_1m":15,"cache_read_usd_per_1m":0.3,"cache_write_usd_per_1m":3},"reasoning":{"can_disable":true}},
		{"id":"claude-opus-5","label":"Claude Opus 5","context_length":95000,"pricing":{"input_usd_per_1m":15,"output_usd_per_1m":75,"cache_read_usd_per_1m":1.5,"cache_write_usd_per_1m":18.75}}
	]}`)
	prober := NewProber(newHTTPClient(1), fake.URL()+"/v1", "test-key")
	prober.SetFreeOnly(true)

	catalog, err := prober.fetchModelCatalog(context.Background())
	if err != nil {
		t.Fatalf("fetch model catalog: %v", err)
	}
	if !reflect.DeepEqual(catalog.IDs, []string{"deepseek-v4-flash:free", "deepseek-v4.1-flash:free"}) {
		t.Fatalf("free catalog = %v", catalog.IDs)
	}
	wantWindows := map[string]int{"deepseek-v4-flash:free": 1000000, "deepseek-v4.1-flash:free": 1048576}
	if !reflect.DeepEqual(catalog.ContextWindows, wantWindows) {
		t.Errorf("context windows = %v", catalog.ContextWindows)
	}
	if got := catalog.Labels["deepseek-v4-flash:free"]; got != "DeepSeek V4 Flash (Free)" {
		t.Errorf("label = %q", got)
	}
	if !catalog.Thinking["deepseek-v4.1-flash:free"] {
		t.Error("deepseek-v4.1-flash:free should be thinking-toggleable")
	}
	if catalog.Thinking["deepseek-v4-flash:free"] {
		t.Error("deepseek-v4-flash:free has can_disable=null and must not be marked toggleable")
	}
	if got := catalog.MaxOutput["deepseek-v4-flash:free"]; got != 128000 {
		t.Errorf("max output = %d", got)
	}
}

// TestFetchModelCatalogFreeOnlyKeepsSuffixWithoutPricing covers the second
// free signal: a ":free" id is free even when no pricing block is present.
func TestFetchModelCatalogFreeOnlyKeepsSuffixWithoutPricing(t *testing.T) {
	fake := newFakeNIM(t)
	fake.setModelsBody(`{"data":[{"id":"mimo-v2.5:free","context_length":1048576},{"id":"mimo-v2.5","context_length":1048576}]}`)
	prober := NewProber(newHTTPClient(1), fake.URL()+"/v1", "test-key")
	prober.SetFreeOnly(true)

	catalog, err := prober.fetchModelCatalog(context.Background())
	if err != nil {
		t.Fatalf("fetch model catalog: %v", err)
	}
	if !reflect.DeepEqual(catalog.IDs, []string{"mimo-v2.5:free"}) {
		t.Errorf("catalog = %v", catalog.IDs)
	}
}

// TestFetchModelCatalogPaidProviderUnaffected guards the NVIDIA path: without
// free-only mode a catalog that has no pricing is passed through untouched.
func TestFetchModelCatalogPaidProviderUnaffected(t *testing.T) {
	fake := newFakeNIM(t)
	fake.setModelsBody(`{"data":[{"id":"org/a","context_window":8192},{"id":"org/b"}]}`)
	prober := NewProber(newHTTPClient(1), fake.URL()+"/v1", "test-key")

	catalog, err := prober.fetchModelCatalog(context.Background())
	if err != nil {
		t.Fatalf("fetch model catalog: %v", err)
	}
	if !reflect.DeepEqual(catalog.IDs, []string{"org/a", "org/b"}) {
		t.Errorf("catalog = %v", catalog.IDs)
	}
}

// TestCatalogMetaDrivesAllowlist is the end-to-end shape check: catalog
// metadata (context, label, thinking, max output) flows through the persisted
// state into the Crush allowlist exactly as Token Harbor needs it.
func TestCatalogMetaDrivesAllowlist(t *testing.T) {
	state := ProviderState{Models: map[string]ModelState{
		"deepseek-v4-flash:free":   {Status: StatusOK},
		"deepseek-v4.1-flash:free": {Status: StatusOK},
	}}
	catalog := modelCatalog{
		IDs:            []string{"deepseek-v4-flash:free", "deepseek-v4.1-flash:free"},
		ContextWindows: map[string]int{"deepseek-v4-flash:free": 1000000, "deepseek-v4.1-flash:free": 1048576},
		Labels:         map[string]string{"deepseek-v4-flash:free": "DeepSeek V4 Flash (Free)"},
		Thinking:       map[string]bool{"deepseek-v4.1-flash:free": true},
		MaxOutput:      map[string]int{"deepseek-v4-flash:free": 128000},
	}
	if updates := applyCatalogMeta(&state, catalog); updates == 0 {
		t.Fatal("applyCatalogMeta recorded no updates")
	}

	provider := Provider{ID: "tokenharbor", FreeOnly: true, DefaultMaxTokens: 128000}
	rc := string(buildAllowlistMeta(provider, []string{"deepseek-v4-flash:free", "deepseek-v4.1-flash:free"}, metaFromState(state)))

	if !strings.Contains(rc, "model add 'tokenharbor/deepseek-v4-flash:free' --name 'DeepSeek V4 Flash (Free)'") {
		t.Errorf("label was not used as the model name:\n%s", rc)
	}
	if !strings.Contains(rc, "--thinking always") {
		t.Errorf("reasoning model must default to thinking on:\n%s", rc)
	}
	if strings.Contains(rc, "--reasoning-effort") {
		t.Errorf("a free-only provider must not send a reasoning effort:\n%s", rc)
	}
	if !strings.Contains(rc, "--context-window 1000000") || !strings.Contains(rc, "--context-window 1048576") {
		t.Errorf("context windows missing:\n%s", rc)
	}
	if !strings.Contains(rc, "--default-max-tokens 128000") {
		t.Errorf("provider default max tokens missing:\n%s", rc)
	}
}

// TestBuildAllowlistKeepsNvidiaReasoningEffort guards against a regression in
// the NVIDIA output: without catalog metadata it must still emit the effort
// flag it always did.
func TestBuildAllowlistKeepsNvidiaReasoningEffort(t *testing.T) {
	provider := Provider{ID: "nvidia1", Key: "test-key", Primary: "org/a"}
	rc := string(buildAllowlistMeta(provider, []string{"org/a"}, allowlistMeta{}))
	if !strings.Contains(rc, "--reasoning-effort max") {
		t.Errorf("NVIDIA allowlist lost its reasoning effort:\n%s", rc)
	}
	if strings.Contains(rc, "--thinking") {
		t.Errorf("NVIDIA allowlist gained a thinking toggle:\n%s", rc)
	}
}
