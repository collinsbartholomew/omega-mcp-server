package feed

import (
	"fmt"
	"log/slog"
	"net/http"
	"sync"
	"time"
)

type KeyHealth string

const (
	KeyHealthy     KeyHealth = "healthy"
	KeyDegraded    KeyHealth = "degraded"
	KeyRateLimited KeyHealth = "rate_limited"
	KeyAuthFailed  KeyHealth = "auth_failed"
	KeyDead        KeyHealth = "dead"
)

type KeyEntry struct {
	ID               string               `json:"id"`
	Key              string               `json:"-"`
	Health           KeyHealth            `json:"health"`
	BaseURL          string               `json:"base_url"`
	FailureCount     int                  `json:"failure_count"`
	SuccessCount     int                  `json:"success_count"`
	RateLimitUntil   time.Time            `json:"rate_limit_until"`
	LastUsedAt       time.Time            `json:"last_used_at"`
	LastError        string               `json:"last_error,omitempty"`
	AgentAssignments map[string]time.Time `json:"agent_assignments"`
	mu               sync.RWMutex         `json:"-"`
}

type KeyPool struct {
	keys             map[string]*KeyEntry
	order            []string
	mu               sync.RWMutex
	logger           *slog.Logger
	roundRobinIndex  int
	cooldownDuration time.Duration
	maxFailures      int
}

type KeyConfig struct {
	ID      string
	Key     string
	BaseURL string
}

func NewKeyPool(logger *slog.Logger, keys []KeyConfig) *KeyPool {
	kp := &KeyPool{
		keys:             make(map[string]*KeyEntry),
		order:            make([]string, 0, len(keys)),
		logger:           logger,
		roundRobinIndex:  0,
		cooldownDuration: 5 * time.Minute,
		maxFailures:      3,
	}

	for _, kc := range keys {
		entry := &KeyEntry{
			ID:               kc.ID,
			Key:              kc.Key,
			Health:           KeyHealthy,
			BaseURL:          kc.BaseURL,
			FailureCount:     0,
			SuccessCount:     0,
			AgentAssignments: make(map[string]time.Time),
		}
		kp.keys[kc.ID] = entry
		kp.order = append(kp.order, kc.ID)
	}

	return kp
}

func (kp *KeyPool) GetHealthyKey(agentID string) *KeyEntry {
	kp.mu.Lock()
	defer kp.mu.Unlock()

	now := time.Now()

	for _, keyID := range kp.order {
		entry := kp.keys[keyID]
		entry.mu.Lock()
		if entry.Health == KeyRateLimited && !entry.RateLimitUntil.IsZero() && now.After(entry.RateLimitUntil) {
			entry.Health = KeyHealthy
			entry.FailureCount = 0
			kp.logger.Info("key recovered from rate limit", "key", entry.ID)
		}
		entry.mu.Unlock()
	}

	healthyKeys := make([]string, 0, len(kp.order))
	for _, keyID := range kp.order {
		entry := kp.keys[keyID]
		entry.mu.RLock()
		healthy := entry.Health == KeyHealthy || entry.Health == KeyDegraded
		entry.mu.RUnlock()
		if healthy {
			healthyKeys = append(healthyKeys, keyID)
		}
	}

	if len(healthyKeys) == 0 {
		kp.logger.Warn("no healthy keys available in pool")
		return nil
	}

	startIndex := kp.roundRobinIndex % len(healthyKeys)
	selectedKeyID := healthyKeys[startIndex]
	kp.roundRobinIndex = (kp.roundRobinIndex + 1) % len(healthyKeys)

	entry := kp.keys[selectedKeyID]
	entry.mu.Lock()
	entry.LastUsedAt = now
	if agentID != "" {
		entry.AgentAssignments[agentID] = now
	}
	entry.mu.Unlock()

	kp.logger.Debug("key assigned", "key", entry.ID, "agent", agentID, "health", entry.Health)
	return entry
}

func (kp *KeyPool) GetKeyByID(keyID string) *KeyEntry {
	kp.mu.RLock()
	defer kp.mu.RUnlock()
	return kp.keys[keyID]
}

func (kp *KeyPool) ReportSuccess(keyID string) {
	kp.mu.RLock()
	entry, ok := kp.keys[keyID]
	kp.mu.RUnlock()
	if !ok {
		return
	}

	entry.mu.Lock()
	entry.FailureCount = 0
	if entry.Health == KeyDegraded {
		entry.Health = KeyHealthy
		kp.logger.Info("key recovered to healthy", "key", entry.ID)
	}
	entry.SuccessCount++
	entry.mu.Unlock()
}

func (kp *KeyPool) ReportFailure(keyID string, statusCode int, err error) {
	kp.mu.RLock()
	entry, ok := kp.keys[keyID]
	kp.mu.RUnlock()
	if !ok {
		return
	}

	entry.mu.Lock()
	entry.FailureCount++
	entry.LastError = fmt.Sprintf("HTTP %d: %v", statusCode, err)

	switch {
	case statusCode == http.StatusUnauthorized || statusCode == http.StatusForbidden:
		entry.Health = KeyAuthFailed
		kp.logger.Warn("key auth failed", "key", entry.ID, "status", statusCode)
	case statusCode == http.StatusTooManyRequests:
		entry.Health = KeyRateLimited
		entry.RateLimitUntil = time.Now().Add(kp.cooldownDuration)
		kp.logger.Warn("key rate limited", "key", entry.ID, "cooldown", kp.cooldownDuration)
	case statusCode == 0:
		// A transport error (timeout, connection reset) says nothing about the
		// key itself, so it may degrade the entry but must never take it out
		// of rotation permanently.
		if entry.Health != KeyDegraded {
			entry.Health = KeyDegraded
		}
	case statusCode >= 500:
		if entry.FailureCount >= kp.maxFailures {
			entry.Health = KeyDead
			kp.logger.Warn("key marked dead after repeated server errors", "key", entry.ID, "failures", entry.FailureCount)
		} else {
			entry.Health = KeyDegraded
			kp.logger.Warn("key degraded", "key", entry.ID, "failures", entry.FailureCount)
		}
	default:
		if entry.FailureCount >= kp.maxFailures {
			entry.Health = KeyDead
			kp.logger.Warn("key marked dead after repeated failures", "key", entry.ID, "failures", entry.FailureCount)
		} else {
			entry.Health = KeyDegraded
		}
	}
	entry.mu.Unlock()
}

func (kp *KeyPool) ReportRateLimited(keyID string, retryAfter time.Duration) {
	kp.mu.RLock()
	entry, ok := kp.keys[keyID]
	kp.mu.RUnlock()
	if !ok {
		return
	}

	entry.mu.Lock()
	entry.Health = KeyRateLimited
	entry.RateLimitUntil = time.Now().Add(retryAfter)
	entry.FailureCount++
	entry.mu.Unlock()

	kp.logger.Warn("key rate limited (retry-after)", "key", entry.ID, "retry_after", retryAfter)
}

type KeyStats struct {
	ID             string    `json:"id"`
	Health         KeyHealth `json:"health"`
	FailureCount   int       `json:"failure_count"`
	SuccessCount   int       `json:"success_count"`
	LastUsedAt     time.Time `json:"last_used_at"`
	LastError      string    `json:"last_error,omitempty"`
	RateLimitUntil time.Time `json:"rate_limit_until"`
	AgentCount     int       `json:"agent_count"`
}

func (kp *KeyPool) GetStats() []KeyStats {
	kp.mu.RLock()
	defer kp.mu.RUnlock()

	stats := make([]KeyStats, 0, len(kp.order))
	for _, keyID := range kp.order {
		entry := kp.keys[keyID]
		entry.mu.RLock()
		stats = append(stats, KeyStats{
			ID:             entry.ID,
			Health:         entry.Health,
			FailureCount:   entry.FailureCount,
			SuccessCount:   entry.SuccessCount,
			LastUsedAt:     entry.LastUsedAt,
			LastError:      entry.LastError,
			RateLimitUntil: entry.RateLimitUntil,
			AgentCount:     len(entry.AgentAssignments),
		})
		entry.mu.RUnlock()
	}
	return stats
}

func (kp *KeyPool) GetHealthyCount() int {
	kp.mu.RLock()
	defer kp.mu.RUnlock()

	count := 0
	for _, keyID := range kp.order {
		entry := kp.keys[keyID]
		entry.mu.RLock()
		healthy := entry.Health == KeyHealthy || entry.Health == KeyDegraded
		entry.mu.RUnlock()
		if healthy {
			count++
		}
	}
	return count
}

func (kp *KeyPool) GetTotalCount() int {
	kp.mu.RLock()
	defer kp.mu.RUnlock()
	return len(kp.order)
}

func (kp *KeyPool) ForceRecoverKey(keyID string) bool {
	kp.mu.RLock()
	entry, ok := kp.keys[keyID]
	kp.mu.RUnlock()
	if !ok {
		return false
	}

	entry.mu.Lock()
	entry.Health = KeyHealthy
	entry.FailureCount = 0
	entry.RateLimitUntil = time.Time{}
	entry.LastError = ""
	entry.mu.Unlock()

	kp.logger.Info("key force-recovered", "key", entry.ID)
	return true
}

func (kp *KeyPool) AssignKeyToAgent(keyID, agentID string) error {
	kp.mu.RLock()
	entry, ok := kp.keys[keyID]
	kp.mu.RUnlock()
	if !ok {
		return fmt.Errorf("key %s not found in pool", keyID)
	}

	entry.mu.Lock()
	entry.LastUsedAt = time.Now()
	entry.AgentAssignments[agentID] = time.Now()
	entry.mu.Unlock()

	kp.logger.Info("key assigned to agent", "key", keyID, "agent", agentID)
	return nil
}

func (kp *KeyPool) ReleaseKeyFromAgent(agentID string) {
	kp.mu.RLock()
	defer kp.mu.RUnlock()

	for _, keyID := range kp.order {
		entry := kp.keys[keyID]
		entry.mu.Lock()
		delete(entry.AgentAssignments, agentID)
		entry.mu.Unlock()
	}
}

func (kp *KeyPool) GetKeysForAgent(agentID string) []*KeyEntry {
	kp.mu.RLock()
	defer kp.mu.RUnlock()

	var assigned []*KeyEntry
	for _, keyID := range kp.order {
		entry := kp.keys[keyID]
		entry.mu.RLock()
		if _, assignedToAgent := entry.AgentAssignments[agentID]; assignedToAgent {
			assigned = append(assigned, entry)
		}
		entry.mu.RUnlock()
	}
	return assigned
}

func (kp *KeyPool) CleanupOldAssignments(maxAge time.Duration) {
	kp.mu.Lock()
	defer kp.mu.Unlock()

	cutoff := time.Now().Add(-maxAge)
	for _, keyID := range kp.order {
		entry := kp.keys[keyID]
		entry.mu.Lock()
		for agentID, assignedAt := range entry.AgentAssignments {
			if assignedAt.Before(cutoff) {
				delete(entry.AgentAssignments, agentID)
			}
		}
		entry.mu.Unlock()
	}
}

// SetCooldownDuration sets the cooldown duration for rate-limited keys.
func (kp *KeyPool) SetCooldownDuration(d time.Duration) {
	kp.mu.Lock()
	defer kp.mu.Unlock()
	kp.cooldownDuration = d
}

// SetMaxFailures sets the maximum failure count before a key is marked dead.
func (kp *KeyPool) SetMaxFailures(n int) {
	kp.mu.Lock()
	defer kp.mu.Unlock()
	kp.maxFailures = n
}
