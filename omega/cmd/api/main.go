package main

import (
	"context"
	"fmt"
	"log"
	"log/slog"
	"net/http"
	"os"
	"os/signal"
	"strings"
	"syscall"
	"time"

	"omega/internal/auth"
	"omega/internal/config"
	"omega/internal/database"
	"omega/internal/jobs"
	"omega/internal/middleware"
	"omega/internal/providers/adapters"
	nvidiaadapter "omega/internal/providers/nvidia"
	"omega/internal/providers/registry"
)

func main() {
	cfg, err := config.Load()
	if err != nil {
		log.Fatalf("invalid configuration: %v", err)
	}
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()

	// Connect to database
	dbConn, err := database.NewPool(database.Config{
		Host:         cfg.Database.Host,
		Port:         cfg.Database.Port,
		User:         cfg.Database.User,
		Password:     cfg.Database.Password,
		DBName:       cfg.Database.DBName,
		SSLMode:      cfg.Database.SSLMode,
		MaxConns:     cfg.Database.MaxConns,
		MaxIdleConns: cfg.Database.MaxIdleConns,
	}, slog.New(slog.NewTextHandler(os.Stderr, nil)))
	if err != nil {
		log.Printf("Warning: database unavailable, running without persistence: %v", err)
		dbConn = nil
	}
	if dbConn != nil {
		defer dbConn.Close()
	}

	// Run schema migration
	if dbConn != nil {
		schema := database.NewSchema(dbConn)
		if err := schema.Migrate(ctx); err != nil {
			log.Fatalf("Schema migration failed: %v", err)
		}
	}

	// Load model registry
	if err := registry.GlobalRegistry.LoadFromFile("configs/models.yaml"); err != nil {
		log.Fatalf("Failed to load model registry: %v", err)
	}

	// Create job orchestrator
	var orchestrator jobs.JobManager
	if dbConn != nil {
		orchestrator = jobs.NewOrchestrator(dbConn.Pool, cfg.Job.WorkerCount, slog.New(slog.NewTextHandler(os.Stderr, nil)))
	} else {
		log.Printf("Running without database")
		orchestrator = jobs.NewInMemoryOrchestrator(cfg.Job.WorkerCount)
	}

	// Register providers
	if cfg.NVIDIA.APIKey != "" {
		registerNVIDIAProviders(orchestrator, cfg.NVIDIA.APIKey, cfg.NVIDIA.BaseURL, cfg)
	}

	// Start workers
	orchestrator.Start(ctx)

	// Setup HTTP routes with auth middleware
	// /health is public; all other routes require a valid API key
	store := auth.NewMemoryStore()
	if envKeys := os.Getenv("OMEGA_API_KEYS"); envKeys != "" {
		for _, k := range strings.Split(envKeys, ",") {
			if k = strings.TrimSpace(k); k != "" {
				store.Add(&auth.APIKey{Key: k, Name: "env", Scopes: []string{"read", "write"}})
			}
		}
	}
	authMw := auth.NewMiddleware(store)

	mux := http.NewServeMux()
	mux.HandleFunc("/health", healthHandler)

	// Protected routes
	protected := http.NewServeMux()
	protected.HandleFunc("/models", modelsHandler(registry.GlobalRegistry))
	protected.HandleFunc("/jobs", jobsHandler(orchestrator))
	protected.HandleFunc("/jobs/", jobDetailHandler(orchestrator))
	mux.Handle("/", authMw.RequireAPIKey(protected))

	// Wrap with middleware: request ID → logger → rate limit → timeout
	handler := middleware.RequestIDMiddleware(mux)
	handler = middleware.LoggerMiddleware(slog.Default(), handler)
	rateLimiter := middleware.NewRateLimiter(100, 200, 5*time.Minute)
	defer rateLimiter.Stop()
	handler = rateLimiter.Middleware(handler)
	handler = middleware.TimeoutMiddleware(30*time.Second, handler)

	addr := fmt.Sprintf("%s:%d", cfg.Server.Host, cfg.Server.Port)
	server := &http.Server{
		Addr:              addr,
		Handler:           handler,
		ReadTimeout:       cfg.Server.ReadTimeout,
		WriteTimeout:      cfg.Server.WriteTimeout,
		ReadHeaderTimeout: 10 * time.Second,
		IdleTimeout:       120 * time.Second,
	}
	log.Printf("Omega Production API listening on %s", addr)
	go func() {
		if err := server.ListenAndServe(); err != nil && err != http.ErrServerClosed {
			log.Fatal(err)
		}
	}()
	<-ctx.Done()
	log.Println("Shutting down...")
	shutdownCtx, cancel := context.WithTimeout(context.Background(), 15*time.Second)
	defer cancel()
	server.Shutdown(shutdownCtx)
}

func healthHandler(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	w.Write([]byte(`{"status":"healthy","service":"omega-production"}`))
}

func modelsHandler(reg *registry.Registry) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		w.Write([]byte(`{"models":"available"}`))
	}
}

func jobsHandler(orch jobs.JobManager) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		w.Write([]byte(`{"jobs":[]}`))
	}
}

func jobDetailHandler(orch jobs.JobManager) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		w.Write([]byte(`{"job":null}`))
	}
}

func registerNVIDIAProviders(orch jobs.JobManager, apiKey, baseURL string, cfg *config.Config) {
	modelDefs := []struct {
		id       string
		category registry.ModelCategory
		name     nvidiaadapter.ModelName
	}{
		{"nvidia.flux.1-dev", registry.CategoryImage, nvidiaadapter.ModelFlux1Dev},
		{"nvidia.flux.1-schnell", registry.CategoryImage, nvidiaadapter.ModelFlux1Schnell},
		{"nvidia.flux.2-klein-4b", registry.CategoryImage, nvidiaadapter.ModelFlux2Klein4B},
		{"nvidia.flux-3-image-klein", registry.CategoryImage, nvidiaadapter.ModelFlux3ImageKlein},
		{"nvidia.stable-diffusion-3-medium", registry.CategoryImage, nvidiaadapter.ModelSD3Medium},
		{"nvidia.stable-diffusion-xl", registry.CategoryImage, nvidiaadapter.ModelSDXL},
		{"nvidia.microsoft-trellis", registry.Category3D, nvidiaadapter.ModelTRELLIS},
		{"nvidia.cosmos3-nano", registry.CategoryVideo, nvidiaadapter.ModelCosmos3Nano},
		{"nvidia.stable-video-diffusion", registry.CategoryVideo, nvidiaadapter.ModelSVD},
		{"nvidia.magpie-tts-zeroshot", registry.CategoryAudio, nvidiaadapter.ModelMagpieTTSZeroShot},
		{"nvidia.nemotron-voicechat", registry.CategoryAudio, nvidiaadapter.ModelNemotronVoicechat},
	}

	for _, m := range modelDefs {
		adapter := nvidiaadapter.New(apiKey, baseURL, m.category, m.name, cfg.NVIDIA.MaxRetries, cfg.NVIDIA.Timeout)
		orch.RegisterProvider(m.id, adapter)
		adapters.RegisterProvider(m.id, func(cfg map[string]interface{}) (adapters.Provider, error) {
			return adapter, nil
		})
		log.Printf("Registered NVIDIA provider: %s (%s)", m.id, m.category)
	}
}
