package bridge

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

// The catalog must advertise which modalities each model accepts, read from
// the daemon's persisted probe verdicts, so every surface (Codex's catalog
// URL, Claude Code, the models CLI) can tell a client what it may attach.
func TestCatalogAdvertisesModalities(t *testing.T) {
	stateDir := t.TempDir()
	writeState(t, stateDir, "anth", map[string]any{}, map[string]any{
		"models": map[string]any{
			"vision:free": map[string]any{"image_support": "yes", "audio_support": "yes"},
			"text:free":   map[string]any{"image_support": "no"},
		},
	})
	srv := newBridge(t, stateDir, Account{ID: "anth", Family: "anth", BaseURL: "http://127.0.0.1:1", Key: "k"})
	srv.SetCatalog([]CatalogEntry{
		{ID: "anth/vision:free", Family: "anth", Model: "vision:free", Free: true, Modalities: modalitiesOf(persistedModel{ImageSupport: "yes", AudioSupport: "yes"})},
		{ID: "anth/text:free", Family: "anth", Model: "text:free", Free: true, Modalities: modalitiesOf(persistedModel{ImageSupport: "no"})},
	})
	bridgeServer := httptest.NewServer(srv.Handler())
	t.Cleanup(bridgeServer.Close)
	req, _ := http.NewRequest(http.MethodGet, bridgeServer.URL+"/v1/models", nil)
	req.Header.Set("Authorization", "Bearer tok")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	var parsed struct {
		Data []struct {
			ID         string   `json:"id"`
			Modalities []string `json:"modalities"`
			ContextLen int      `json:"context_length"`
			Free       bool     `json:"free"`
		} `json:"data"`
	}
	if err := json.NewDecoder(resp.Body).Decode(&parsed); err != nil {
		t.Fatal(err)
	}
	byID := map[string]int{}
	for i, entry := range parsed.Data {
		byID[entry.ID] = i
	}
	vision := parsed.Data[byID["anth/vision:free"]]
	if strings.Join(vision.Modalities, ",") != "text,image,audio" {
		t.Errorf("vision modalities = %v", vision.Modalities)
	}
	text := parsed.Data[byID["anth/text:free"]]
	if len(text.Modalities) != 1 || text.Modalities[0] != "text" {
		t.Errorf("text modalities = %v, want text only", text.Modalities)
	}
}

// Free detection must agree with the daemon's own rules: a ":free" or "-free"
// id is free even without a pricing block (100milionseek spells its free model
// deepseek-v4.1-flash-free and returns no prices), a block whose every price is
// zero or absent is free, and a block with any real price is paid. A paid model
// on a family the account has no plan for is excluded from the catalog, which
// is how HMS ended up absent from the served list entirely.
func TestCatalogFreeDetectionMatchesDaemon(t *testing.T) {
	for _, tc := range []struct {
		name  string
		entry upstreamEntry
		want  bool
	}{
		{"free suffix", upstreamEntry{ID: "m:free"}, true},
		{"dash-free suffix without pricing", upstreamEntry{ID: "deepseek-v4.1-flash-free"}, true},
		{"no pricing block", upstreamEntry{ID: "paid-model"}, false},
		{"zero usd prices", upstreamEntry{ID: "paid-model", Pricing: &upstreamPricing{}}, true},
		{"string prompt price", upstreamEntry{ID: "paid-model", Pricing: &upstreamPricing{Prompt: price("0.00000018"), Completion: price("0.00000072")}}, false},
		{"string input price", upstreamEntry{ID: "paid-model", Pricing: &upstreamPricing{Input: price("0.5")}}, false},
		{"zero string price", upstreamEntry{ID: "paid-model", Pricing: &upstreamPricing{Input: price("0"), Output: price("0.000")}}, true},
		{"unreadable price reads as zero like the daemon", upstreamEntry{ID: "paid-model", Pricing: &upstreamPricing{Prompt: price("not-a-number")}}, true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			if got := tc.entry.free(); got != tc.want {
				t.Errorf("free(%q) = %v, want %v", tc.entry.ID, got, tc.want)
			}
		})
	}
}

func price(text string) priceValue {
	var value priceValue
	if err := value.UnmarshalJSON([]byte(`"` + text + `"`)); err != nil {
		panic(err)
	}
	return value
}

// A model the provider serves from a non-chat route (HMS's /v1/systemone judge
// surface) must never reach the served catalog: a chat client cannot speak it,
// so advertising it only hands a client an id every request would 404 on.
func TestRefreshCatalogSkipsNonChatRoutes(t *testing.T) {
	upstream := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/models" {
			w.WriteHeader(http.StatusNotFound)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		fmt.Fprint(w, `{"data":[
			{"id":"deepseek-v4.1-flash-free","context_length":198000,"max_output_tokens":65536},
			{"id":"jev-1.13-free","name":"JEV","endpoint":"/v1/systemone"}
		]}`)
	}))
	t.Cleanup(upstream.Close)
	stateDir := t.TempDir()
	writeState(t, stateDir, "hms1", map[string]any{}, map[string]any{
		"models": map[string]any{
			"deepseek-v4.1-flash-free": map[string]any{"free": true},
		},
	})
	srv := newBridge(t, stateDir, Account{ID: "hms1", Family: "hms1", BaseURL: upstream.URL, Key: "k", FreeSuffix: true})
	if err := srv.RefreshCatalog(context.Background()); err != nil {
		t.Fatal(err)
	}
	catalog := srv.Catalog()
	if len(catalog) != 1 {
		t.Fatalf("catalog = %+v, want the chat model only", catalog)
	}
	entry := catalog[0]
	if entry.ID != "hms1/deepseek-v4.1-flash-free" || !entry.Free {
		t.Errorf("entry = %+v, want hms1/deepseek-v4.1-flash-free marked free", entry)
	}
	if entry.Context != 198000 {
		t.Errorf("context = %d, want the provider's 198000", entry.Context)
	}
}

// A chat route declared by the provider (some gateways name it explicitly) is
// still served, and the context window survives the entry round-trip.
func TestRefreshCatalogKeepsDeclaredChatRoutes(t *testing.T) {
	upstream := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		fmt.Fprint(w, `{"data":[{"id":"gw-model","endpoint":"/v1/chat/completions","context_window":123456}]}`)
	}))
	t.Cleanup(upstream.Close)
	srv := newBridge(t, t.TempDir(), Account{ID: "gw", Family: "gw", BaseURL: upstream.URL, Key: "k"})
	if err := srv.RefreshCatalog(context.Background()); err != nil {
		t.Fatal(err)
	}
	catalog := srv.Catalog()
	if len(catalog) != 1 || catalog[0].Model != "gw-model" || catalog[0].Context != 123456 {
		t.Fatalf("catalog = %+v", catalog)
	}
}

// Codex's model picker reads context_window and max_output_tokens off the
// served list, so the provider's own numbers must reach the client under the
// OpenAI spelling as well as the bridge's, and a model the provider describes
// with no output cap must not gain an invented one.
func TestModelsEndpointServesContextAndOutputCaps(t *testing.T) {
	upstream := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		fmt.Fprint(w, `{"data":[
			{"id":"bounded","context_length":200000,"max_output_tokens":65536},
			{"id":"openended","context_length":1000}
		]}`)
	}))
	t.Cleanup(upstream.Close)
	stateDir := t.TempDir()
	srv := newBridge(t, stateDir, Account{ID: "caps", Family: "caps", BaseURL: upstream.URL, Key: "k"})
	if err := srv.RefreshCatalog(context.Background()); err != nil {
		t.Fatal(err)
	}
	bridgeServer := httptest.NewServer(srv.Handler())
	t.Cleanup(bridgeServer.Close)
	req, _ := http.NewRequest(http.MethodGet, bridgeServer.URL+"/v1/models", nil)
	req.Header.Set("Authorization", "Bearer tok")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	var parsed struct {
		Data []struct {
			ID           string `json:"id"`
			ContextLen   int    `json:"context_length"`
			ContextWin   int    `json:"context_window"`
			MaxOutputPtr *int   `json:"max_output_tokens"`
		} `json:"data"`
	}
	if err := json.NewDecoder(resp.Body).Decode(&parsed); err != nil {
		t.Fatal(err)
	}
	byID := map[string]int{}
	for i, entry := range parsed.Data {
		byID[entry.ID] = i
	}
	bounded := parsed.Data[byID["caps/bounded"]]
	if bounded.ContextWin != 200000 || bounded.ContextLen != 200000 {
		t.Errorf("context = %d/%d, want 200000 under both spellings", bounded.ContextWin, bounded.ContextLen)
	}
	if bounded.MaxOutputPtr == nil || *bounded.MaxOutputPtr != 65536 {
		t.Errorf("max_output_tokens = %v, want the provider's 65536", bounded.MaxOutputPtr)
	}
	if open := parsed.Data[byID["caps/openended"]]; open.MaxOutputPtr != nil {
		t.Errorf("a model with no output cap was given one: %d", *open.MaxOutputPtr)
	}
}

// A provider whose catalog carries no caps (NVIDIA's /v1/models) must not
// advertise a model with a zero context window: the bridge fills the caps from
// the daemon's recorded verdicts, which is what a client that sizes its context
// (Codex's picker) reads.
func TestCatalogBorrowsCapsFromDaemonState(t *testing.T) {
	upstream := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		fmt.Fprint(w, `{"data":[{"id":"capful"}]}`)
	}))
	t.Cleanup(upstream.Close)
	stateDir := t.TempDir()
	writeState(t, stateDir, "nim", nil, map[string]any{
		"models": map[string]any{
			"capful": map[string]any{
				"free": true, "context_window": 131072, "max_output_tokens": 4096,
				"image_support": "yes",
			},
		},
	})
	srv := newBridge(t, stateDir, Account{ID: "nim", Family: "nim", BaseURL: upstream.URL, Key: "k"})
	if err := srv.RefreshCatalog(context.Background()); err != nil {
		t.Fatal(err)
	}
	catalog := srv.Catalog()
	if len(catalog) != 1 {
		t.Fatalf("catalog = %+v", catalog)
	}
	entry := catalog[0]
	if entry.Context != 131072 || entry.MaxOutput != 4096 {
		t.Errorf("caps = %d/%d, want the daemon's 131072/4096", entry.Context, entry.MaxOutput)
	}
	if len(entry.Modalities) != 2 || entry.Modalities[1] != "image" {
		t.Errorf("modalities = %v, want text,image from the daemon verdict", entry.Modalities)
	}
}
