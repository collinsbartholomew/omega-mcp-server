//go:build integration

package integration

import (
	"context"
	"net/http"
	"net/http/httptest"
	"testing"
	"time"

	"omega/internal/config"
	"omega/internal/database"
	"omega/internal/jobs"
	"omega/internal/mcp"
	"omega/internal/providers/adapters"
	"omega/internal/providers/nvidia"
	"omega/internal/providers/registry"
)

// mockNVIDIAServer returns an httptest server that mimics NVIDIA NIM API responses.
func mockNVIDIAServer(t *testing.T) *httptest.Server {
	t.Helper()
	return httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		switch r.URL.Path {
		case "/v1/models":
			w.WriteHeader(http.StatusOK)
			_, _ = w.Write([]byte(`{"data":[{"id":"nvidia/nemotron-3.5-super-vl-120b-a12b"},{"id":"meta/llama-3.2-90b-vision-instruct"}]}`))
		case "/v1/chat/completions":
			w.WriteHeader(http.StatusOK)
			_, _ = w.Write([]byte(`{"id":"chatcmpl_test","object":"chat.completion","created":1,"model":"test","choices":[{"index":0,"message":{"role":"assistant","content":"hello"},"finish_reason":"stop"}],"usage":{"prompt_tokens":5,"completion_tokens":5}}`))
		case "/v1/genai/black-forest-labs/flux.1-schnell":
			w.WriteHeader(http.StatusOK)
			w.Header().Set("Content-Type", "image/png")
			_, _ = w.Write([]byte("\x89PNG\r\n\x1a\n")) // minimal PNG header
		default:
			w.WriteHeader(http.StatusNotFound)
			_, _ = w.Write([]byte(`{"error":"not found"}`))
		}
	}))
}

func TestRegistryLoadsModels(t *testing.T) {
	if err := registry.GlobalRegistry.LoadFromFile("../configs/models.yaml"); err != nil {
		t.Fatalf("failed to load model registry: %v", err)
	}
	if len(registry.GlobalRegistry.Models) == 0 {
		t.Error("expected models to be loaded from registry")
	}
	for id, m := range registry.GlobalRegistry.Models {
		if id == "" {
			t.Error("model with empty ID found")
		}
		if m.ID == "" {
			t.Errorf("model entry with empty ID field: %v", id)
		}
	}
}

func TestNVIDIAAdapterCreate(t *testing.T) {
	adapter := nvidia.New("test-key", "https://ai.api.nvidia.com", registry.CategoryImage, nvidia.ModelFlux1Schnell, 3, 30*time.Second)
	if adapter == nil {
		t.Fatal("expected non-nil adapter")
	}
	if adapter.Category() != registry.CategoryImage {
		t.Errorf("expected category image, got %s", adapter.Category())
	}
	if adapter.Name() != string(nvidia.ModelFlux1Schnell) {
		t.Errorf("expected name flux.1-schnell, got %s", adapter.Name())
	}
}

func TestJobOrchestratorSubmit(t *testing.T) {
	orch := jobs.NewInMemoryOrchestrator(2)
	ctx := context.Background()

	job, err := orch.Submit(ctx, &adapters.GenerationRequest{
		ModelID: "nvidia.flux.1-schnell",
		Prompt:  "a red square",
	})
	if err != nil {
		t.Fatalf("failed to submit job: %v", err)
	}
	if job.ID == "" {
		t.Error("expected non-empty job ID")
	}
	if job.Status != jobs.JobStatusPending {
		t.Errorf("expected status pending, got %s", job.Status)
	}

	// Test idempotency key is stored
	job2, err := orch.Submit(ctx, &adapters.GenerationRequest{
		ModelID:        "nvidia.flux.1-schnell",
		Prompt:         "a red square",
		IdempotencyKey: "test-key-123",
	})
	if err != nil {
		t.Fatalf("failed to submit idempotent job: %v", err)
	}
	if job2.IdempotencyKey != "test-key-123" {
		t.Errorf("expected idempotency key test-key-123, got %s", job2.IdempotencyKey)
	}
	if job2.ID == job.ID {
		t.Error("in-memory orchestrator creates new job each submit (no dedup)")
	}
}

func TestMCPListModels(t *testing.T) {
	if err := registry.GlobalRegistry.LoadFromFile("../configs/models.yaml"); err != nil {
		t.Fatalf("failed to load model registry: %v", err)
	}

	orch := jobs.NewInMemoryOrchestrator(2)
	ts := mcp.NewToolServer(orch, registry.GlobalRegistry)

	ctx := context.Background()
	_, output, err := ts.ListModels(ctx, nil, mcp.ListModelsInput{})
	if err != nil {
		t.Fatalf("ListModels failed: %v", err)
	}
	if len(output.Models) == 0 {
		t.Error("expected at least one model from registry")
	}

	// Test category filter
	_, output, err = ts.ListModels(ctx, nil, mcp.ListModelsInput{Category: "image"})
	if err != nil {
		t.Fatalf("ListModels with category filter failed: %v", err)
	}
	for _, m := range output.Models {
		if m.Category != "image" {
			t.Errorf("expected image category, got %s", m.Category)
		}
	}
}

func TestConfigLoad(t *testing.T) {
	cfg, err := config.Load()
	if err != nil {
		t.Fatalf("config.Load failed: %v", err)
	}
	if cfg.Server.Port == 0 {
		t.Error("expected non-zero server port")
	}
	if cfg.Job.WorkerCount == 0 {
		t.Error("expected non-zero worker count")
	}
	_ = cfg.NVIDIA.APIKeys // ensure field is accessible
}

func TestDatabasePoolMigrate(t *testing.T) {
	// Skip if no database available
	dsn := "host=localhost port=5432 user=omega dbname=omega_production sslmode=disable"
	pool, err := databaseNewPoolForTest(dsn)
	if err != nil {
		t.Skipf("skipping database migration test: %v", err)
	}
	defer pool.Close()

	if err := pool.Migrate(context.Background(), "../migrations"); err != nil {
		t.Fatalf("migration failed: %v", err)
	}
}

func databaseNewPoolForTest(dsn string) (*database.Pool, error) {
	return database.NewPool(database.Config{
		Host:    "localhost",
		Port:    5432,
		User:    "omega",
		DBName:  "omega_production",
		SSLMode: "disable",
	}, nil)
}
