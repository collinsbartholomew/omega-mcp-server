package circuit

import (
	"fmt"
	"log/slog"
	"sync"
	"time"
)

// State represents the circuit breaker state.
type State string

const (
	StateClosed   State = "closed"    // Normal operation, requests pass through
	StateOpen     State = "open"      // Circuit is open, requests fail fast
	StateHalfOpen State = "half_open" // Testing if service recovered
)

// Config configures the circuit breaker behavior.
type Config struct {
	Name             string
	MaxFailures      int           // Number of failures before opening
	ResetTimeout     time.Duration // Time to wait before trying half-open
	MaxRequests      int           // Max requests to allow in half-open state
	FailureThreshold float64       // Failure ratio threshold (0.0 to 1.0)
	MinRequests      int           // Min requests before evaluating failure ratio
}

// Breaker implements a circuit breaker pattern.
type Breaker struct {
	mu              sync.RWMutex
	state           State
	failures        int
	successes       int
	totalRequests   int
	lastFailureTime time.Time
	nextAttempt     time.Time
	config          Config
	logger          *slog.Logger
}

// NewBreaker creates a new circuit breaker.
func NewBreaker(config Config, logger *slog.Logger) *Breaker {
	return &Breaker{
		state:       StateClosed,
		config:      config,
		logger:      logger,
		nextAttempt: time.Now(),
	}
}

// Execute runs a function through the circuit breaker.
func (b *Breaker) Execute(fn func() error) error {
	b.mu.Lock()

	// Check if circuit should transition from open to half-open
	if b.state == StateOpen && time.Now().After(b.nextAttempt) {
		b.state = StateHalfOpen
		b.totalRequests = 0
		b.successes = 0
		b.failures = 0
		b.logger.Info("circuit breaker half-open", "circuit", b.config.Name)
	}

	// Reject requests if circuit is open
	if b.state == StateOpen {
		b.mu.Unlock()
		return fmt.Errorf("circuit breaker %s is open", b.config.Name)
	}

	// Limit requests in half-open state
	if b.state == StateHalfOpen && b.totalRequests >= b.config.MaxRequests {
		b.mu.Unlock()
		return fmt.Errorf("circuit breaker %s is half-open (max requests reached)", b.config.Name)
	}

	b.totalRequests++
	b.mu.Unlock()

	// Execute the function
	err := fn()

	b.mu.Lock()
	defer b.mu.Unlock()

	if err != nil {
		b.failures++
		b.lastFailureTime = time.Now()

		// Check if we should open the circuit
		if b.state == StateHalfOpen {
			// Any failure in half-open opens the circuit again
			b.open()
			b.logger.Warn("circuit breaker opened (half-open failure)", "circuit", b.config.Name, "error", err)
			return err
		}

		// Check failure ratio in closed state
		if b.totalRequests >= b.config.MinRequests {
			ratio := float64(b.failures) / float64(b.totalRequests)
			if ratio >= b.config.FailureThreshold {
				b.open()
				b.logger.Warn("circuit breaker opened (failure ratio)", "circuit", b.config.Name,
					"failures", b.failures, "total", b.totalRequests, "ratio", ratio)
			}
		}

		return err
	}

	// Success
	b.successes++

	// If in half-open state and we have enough successes, close the circuit
	if b.state == StateHalfOpen && b.successes >= b.config.MaxRequests/2 {
		b.close()
		b.logger.Info("circuit breaker closed (recovered)", "circuit", b.config.Name)
	}

	return nil
}

// State returns the current circuit state.
func (b *Breaker) State() State {
	b.mu.RLock()
	defer b.mu.RUnlock()
	return b.state
}

// Stats returns circuit breaker statistics.
func (b *Breaker) Stats() BreakerStats {
	b.mu.RLock()
	defer b.mu.RUnlock()
	return BreakerStats{
		Name:          b.config.Name,
		State:         b.state,
		Failures:      b.failures,
		Successes:     b.successes,
		TotalRequests: b.totalRequests,
		LastFailure:   b.lastFailureTime,
		NextAttempt:   b.nextAttempt,
	}
}

func (b *Breaker) open() {
	b.state = StateOpen
	b.nextAttempt = time.Now().Add(b.config.ResetTimeout)
	b.failures = 0
	b.successes = 0
	b.totalRequests = 0
}

func (b *Breaker) close() {
	b.state = StateClosed
	b.failures = 0
	b.successes = 0
	b.totalRequests = 0
	b.nextAttempt = time.Now()
}

// BreakerStats provides read-only circuit breaker statistics.
type BreakerStats struct {
	Name          string    `json:"name"`
	State         State     `json:"state"`
	Failures      int       `json:"failures"`
	Successes     int       `json:"successes"`
	TotalRequests int       `json:"total_requests"`
	LastFailure   time.Time `json:"last_failure"`
	NextAttempt   time.Time `json:"next_attempt"`
}

// DefaultConfig returns a production-ready default config.
func DefaultConfig(name string) Config {
	return Config{
		Name:             name,
		MaxFailures:      5,
		ResetTimeout:     30 * time.Second,
		MaxRequests:      3,
		FailureThreshold: 0.5,
		MinRequests:      10,
	}
}

// Global breakers registry
var (
	breakers   = make(map[string]*Breaker)
	breakersMu sync.RWMutex
)

// GetOrCreateBreaker returns an existing breaker or creates a new one.
func GetOrCreateBreaker(name string, logger *slog.Logger) *Breaker {
	breakersMu.RLock()
	b, ok := breakers[name]
	breakersMu.RUnlock()

	if ok {
		return b
	}

	breakersMu.Lock()
	defer breakersMu.Unlock()
	// Double-check after acquiring write lock
	if b, ok := breakers[name]; ok {
		return b
	}
	b = NewBreaker(DefaultConfig(name), logger)
	breakers[name] = b
	return b
}

// GetAllStats returns stats for all registered breakers.
func GetAllStats() []BreakerStats {
	breakersMu.RLock()
	defer breakersMu.RUnlock()

	stats := make([]BreakerStats, 0, len(breakers))
	for _, b := range breakers {
		stats = append(stats, b.Stats())
	}
	return stats
}
