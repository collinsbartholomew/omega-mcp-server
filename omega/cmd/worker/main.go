package main

import (
	"context"
	"log"
	"log/slog"
	"os"
	"os/signal"
	"syscall"

	"omega/internal/config"
	"omega/internal/database"
	"omega/internal/jobs"
	"omega/internal/providers/adapters"
	nvidiaadapter "omega/internal/providers/nvidia"
	"omega/internal/providers/registry"
)

func main() {
	cfg, err := config.Load()
	if err != nil {
		log.Fatalf("invalid configuration: %v", err)
	}
	ctx := context.Background()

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
	log.Printf("Omega worker started with %d workers", cfg.Job.WorkerCount)

	// Wait for shutdown signal
	sigCh := make(chan struct{})
	signalChan := make(chan os.Signal, 1)
	signal.Notify(signalChan, syscall.SIGINT, syscall.SIGTERM)
	go func() {
		<-signalChan
		close(sigCh)
	}()

	<-sigCh
	log.Printf("Omega worker shutting down")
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
