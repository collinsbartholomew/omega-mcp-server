package feed

import (
	"bytes"
	"context"
	"fmt"
	"io"
	"log/slog"
	"net/http"
	"net/url"
	"strings"
	"sync"
	"time"
)

type ReverseProxy struct {
	keyPool   *KeyPool
	client    *http.Client
	logger    *slog.Logger
	baseURL   string
	mu        sync.RWMutex
	agentKeys map[string]string
}

func NewReverseProxy(keyPool *KeyPool, logger *slog.Logger, baseURL string) *ReverseProxy {
	return &ReverseProxy{
		keyPool:   keyPool,
		client:    &http.Client{Timeout: 120 * time.Second, Transport: &http.Transport{MaxIdleConns: 100, MaxIdleConnsPerHost: 50, IdleConnTimeout: 90 * time.Second}},
		logger:    logger,
		baseURL:   strings.TrimRight(baseURL, "/"),
		agentKeys: make(map[string]string),
	}
}

func (rp *ReverseProxy) ProxyRequest(ctx context.Context, agentID, method, path string, body []byte, headers http.Header) (*http.Response, error) {
	var keyEntry *KeyEntry
	if assignedKeyID, ok := rp.getAgentKey(agentID); ok {
		keyEntry = rp.keyPool.GetKeyByID(assignedKeyID)
		if keyEntry != nil && (keyEntry.Health == KeyHealthy || keyEntry.Health == KeyDegraded) {
		} else {
			keyEntry = rp.keyPool.GetHealthyKey(agentID)
			if keyEntry != nil {
				rp.setAgentKey(agentID, keyEntry.ID)
			}
		}
	}

	if keyEntry == nil {
		keyEntry = rp.keyPool.GetHealthyKey(agentID)
		if keyEntry == nil {
			return nil, fmt.Errorf("no healthy API keys available for agent %s", agentID)
		}
		rp.setAgentKey(agentID, keyEntry.ID)
	}

	targetURL := rp.baseURL + path
	var bodyReader io.Reader
	if len(body) > 0 {
		bodyReader = bytes.NewReader(body)
	}
	req, err := http.NewRequestWithContext(ctx, method, targetURL, bodyReader)
	if err != nil {
		return nil, fmt.Errorf("creating request: %w", err)
	}

	rp.setProxyHeaders(req, keyEntry.Key, headers)

	maxAttempts := rp.keyPool.GetTotalCount()
	if maxAttempts < 1 {
		maxAttempts = 1
	}

	var lastErr error
	for attempt := 0; attempt < maxAttempts; attempt++ {
		if attempt > 0 {
			newKey := rp.keyPool.GetHealthyKey(agentID)
			if newKey == nil || newKey.ID == keyEntry.ID {
				break
			}
			keyEntry = newKey
			rp.setAgentKey(agentID, keyEntry.ID)
			req.Header.Set("Authorization", "Bearer "+keyEntry.Key)
		}
		// A consumed request body cannot be replayed; reset it for every
		// attempt or the failover sends an empty body and kills a good key.
		if len(body) > 0 {
			req.Body = io.NopCloser(bytes.NewReader(body))
			req.ContentLength = int64(len(body))
		}

		resp, err := rp.client.Do(req)
		if err != nil {
			lastErr = fmt.Errorf("request failed: %w", err)
			rp.keyPool.ReportFailure(keyEntry.ID, 0, err)
			continue
		}

		if resp.StatusCode >= 200 && resp.StatusCode < 300 {
			rp.keyPool.ReportSuccess(keyEntry.ID)
			return resp, nil
		}

		resp.Body.Close()

		if resp.StatusCode == http.StatusTooManyRequests {
			rp.keyPool.ReportRateLimited(keyEntry.ID, 10*time.Second)
		} else {
			rp.keyPool.ReportFailure(keyEntry.ID, resp.StatusCode, fmt.Errorf("HTTP %d", resp.StatusCode))
		}

		lastErr = fmt.Errorf("HTTP %d from %s", resp.StatusCode, keyEntry.ID)

		if resp.StatusCode == http.StatusUnauthorized || resp.StatusCode == http.StatusForbidden {
			break
		}

		if attempt >= maxAttempts-1 {
			break
		}
	}

	return nil, fmt.Errorf("all keys exhausted for agent %s: %w", agentID, lastErr)
}

func (rp *ReverseProxy) setProxyHeaders(req *http.Request, apiKey string, originalHeaders http.Header) {
	req.Header.Set("Authorization", "Bearer "+apiKey)
	req.Header.Set("Accept", "application/json")
	req.Header.Set("User-Agent", "omega-auto-services-proxy/1.0")
	req.Header.Set("X-Forwarded-For", "omega-auto-services")
	for key, values := range originalHeaders {
		if key == "Authorization" || key == "Host" || key == "Content-Length" {
			continue
		}
		for _, v := range values {
			req.Header.Add(key, v)
		}
	}
}

func (rp *ReverseProxy) getAgentKey(agentID string) (string, bool) {
	rp.mu.RLock()
	defer rp.mu.RUnlock()
	keyID, ok := rp.agentKeys[agentID]
	return keyID, ok
}

func (rp *ReverseProxy) setAgentKey(agentID, keyID string) {
	rp.mu.Lock()
	defer rp.mu.Unlock()
	rp.agentKeys[agentID] = keyID
}

func (rp *ReverseProxy) ReleaseAgent(agentID string) {
	rp.mu.Lock()
	delete(rp.agentKeys, agentID)
	rp.mu.Unlock()
	rp.keyPool.ReleaseKeyFromAgent(agentID)
	rp.logger.Info("agent released", "agent", agentID)
}

func (rp *ReverseProxy) GetStats() ProxyStats {
	rp.mu.RLock()
	agentCount := len(rp.agentKeys)
	rp.mu.RUnlock()
	return ProxyStats{
		HealthyKeys: rp.keyPool.GetHealthyCount(),
		TotalKeys:   rp.keyPool.GetTotalCount(),
		AgentCount:  agentCount,
		KeyStats:    rp.keyPool.GetStats(),
	}
}

type ProxyStats struct {
	HealthyKeys int        `json:"healthy_keys"`
	TotalKeys   int        `json:"total_keys"`
	AgentCount  int        `json:"agent_count"`
	KeyStats    []KeyStats `json:"key_stats"`
}

func URLQueryParams(rawURL string) (url.Values, error) {
	u, err := url.Parse(rawURL)
	if err != nil {
		return nil, err
	}
	return u.Query(), nil
}
