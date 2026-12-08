package bridge

import (
	"encoding/json"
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
