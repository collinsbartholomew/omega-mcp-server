package health

import (
	"context"
	"encoding/json"
	"log/slog"
	"net/http"
	"sync"
	"time"
)

// Status represents the health status of a dependency.
type Status string

const (
	StatusHealthy   Status = "healthy"
	StatusDegraded  Status = "degraded"
	StatusUnhealthy Status = "unhealthy"
)

// Dependency represents a single dependency health check.
type Dependency struct {
	Name      string    `json:"name"`
	Status    Status    `json:"status"`
	LatencyMs int64     `json:"latency_ms"`
	Error     string    `json:"error,omitempty"`
	CheckedAt time.Time `json:"checked_at"`
}

// Checker is a function that checks the health of a dependency.
type Checker func(ctx context.Context) Dependency

// Registry holds health checkers for all dependencies.
type Registry struct {
	checkers map[string]Checker
	mu       sync.RWMutex
	logger   *slog.Logger
}

// NewRegistry creates a new health check registry.
func NewRegistry(logger *slog.Logger) *Registry {
	return &Registry{
		checkers: make(map[string]Checker),
		logger:   logger,
	}
}

// Register adds a health checker for a dependency.
func (r *Registry) Register(name string, checker Checker) {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.checkers[name] = checker
}

// CheckAll runs all health checkers and returns the aggregated result.
func (r *Registry) CheckAll(ctx context.Context) HealthResult {
	r.mu.RLock()
	checkers := make(map[string]Checker, len(r.checkers))
	for k, v := range r.checkers {
		checkers[k] = v
	}
	r.mu.RUnlock()

	dependencies := make([]Dependency, 0, len(checkers))
	overall := StatusHealthy

	for name, check := range checkers {
		start := time.Now()
		dep := check(ctx)
		dep.LatencyMs = time.Since(start).Milliseconds()
		dep.CheckedAt = time.Now()
		if dep.Name == "" {
			dep.Name = name
		}
		dependencies = append(dependencies, dep)

		if dep.Status == StatusUnhealthy {
			overall = StatusUnhealthy
		} else if dep.Status == StatusDegraded && overall == StatusHealthy {
			overall = StatusDegraded
		}
	}

	return HealthResult{
		Status:       overall,
		Timestamp:    time.Now(),
		Dependencies: dependencies,
	}
}

// HealthResult represents the aggregated health check result.
type HealthResult struct {
	Status       Status       `json:"status"`
	Timestamp    time.Time    `json:"timestamp"`
	Dependencies []Dependency `json:"dependencies"`
}

// Handler returns an HTTP handler for health checks.
func (r *Registry) Handler() http.HandlerFunc {
	return func(w http.ResponseWriter, req *http.Request) {
		result := r.CheckAll(req.Context())

		w.Header().Set("Content-Type", "application/json")
		switch result.Status {
		case StatusHealthy:
			w.WriteHeader(http.StatusOK)
		case StatusDegraded:
			w.WriteHeader(http.StatusOK) // Still serving, but degraded
		case StatusUnhealthy:
			w.WriteHeader(http.StatusServiceUnavailable)
		}

		if err := json.NewEncoder(w).Encode(result); err != nil {
			r.logger.Error("failed to encode health response", "error", err)
		}
	}
}
