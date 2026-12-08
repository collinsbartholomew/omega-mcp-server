package model_feed_client

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"strings"
	"time"
)

// Client is an HTTP client for the Omega Auto-Services Model Feed server.
// It allows the Omega Production MCP server to discover available models
// and API keys with automatic failover support.
type Client struct {
	baseURL    string
	httpClient *http.Client
	agentID    string
}

// NewClient creates a new model feed client.
func NewClient(baseURL, agentID string) *Client {
	return &Client{
		baseURL:    strings.TrimRight(baseURL, "/"),
		httpClient: &http.Client{Timeout: 30 * time.Second},
		agentID:    agentID,
	}
}

// ModelInfo represents a model available from the feed.
type ModelInfo struct {
	ID           string   `json:"id"`
	Name         string   `json:"name"`
	Category     string   `json:"category"`
	Capabilities []string `json:"capabilities"`
	KeyID        string   `json:"key_id"`
	BaseURL      string   `json:"base_url"`
	Healthy      bool     `json:"healthy"`
}

// KeyInfo represents an API key assigned to an agent.
type KeyInfo struct {
	KeyID   string `json:"key_id"`
	Key     string `json:"key"`
	BaseURL string `json:"base_url"`
	Health  string `json:"health"`
}

// ModelsResponse is the response from the /v1/feed/models endpoint.
type ModelsResponse struct {
	AgentID string      `json:"agent_id"`
	Models  []ModelInfo `json:"models"`
	Count   int         `json:"count"`
}

// KeyStatsResponse is the response from the /v1/feed/keys endpoint.
type KeyStatsResponse struct {
	Keys    []KeyStat `json:"keys"`
	Healthy int       `json:"healthy"`
	Total   int       `json:"total"`
}

type KeyStat struct {
	ID             string    `json:"id"`
	Health         string    `json:"health"`
	FailureCount   int       `json:"failure_count"`
	SuccessCount   int       `json:"success_count"`
	LastUsedAt     time.Time `json:"last_used_at"`
	LastError      string    `json:"last_error,omitempty"`
	RateLimitUntil time.Time `json:"rate_limit_until"`
	AgentCount     int       `json:"agent_count"`
}

// StatsResponse is the response from the /v1/feed/stats endpoint.
type StatsResponse struct {
	RegisteredAgents int       `json:"registered_agents"`
	HealthyKeys      int       `json:"healthy_keys"`
	TotalKeys        int       `json:"total_keys"`
	KeyStats         []KeyStat `json:"key_stats"`
}

// GetModels fetches available models for the client's agent.
func (c *Client) GetModels() ([]ModelInfo, error) {
	reqURL := c.baseURL + "/v1/feed/models?agent_id=" + url.QueryEscape(c.agentID)
	resp, err := c.httpClient.Get(reqURL)
	if err != nil {
		return nil, fmt.Errorf("fetching models: %w", err)
	}
	defer resp.Body.Close()

	if resp.StatusCode != http.StatusOK {
		body, _ := io.ReadAll(io.LimitReader(resp.Body, 1<<20))
		return nil, fmt.Errorf("feed server returned %d: %s", resp.StatusCode, string(body))
	}

	var result ModelsResponse
	if err := json.NewDecoder(resp.Body).Decode(&result); err != nil {
		return nil, fmt.Errorf("decoding models response: %w", err)
	}
	return result.Models, nil
}

// GetKey fetches an API key for the client's agent.
func (c *Client) GetKey() (*KeyInfo, error) {
	reqURL := c.baseURL + "/v1/feed/key?agent_id=" + url.QueryEscape(c.agentID)
	resp, err := c.httpClient.Get(reqURL)
	if err != nil {
		return nil, fmt.Errorf("fetching key: %w", err)
	}
	defer resp.Body.Close()

	if resp.StatusCode != http.StatusOK {
		body, _ := io.ReadAll(io.LimitReader(resp.Body, 1<<20))
		return nil, fmt.Errorf("feed server returned %d: %s", resp.StatusCode, string(body))
	}

	var keyInfo KeyInfo
	if err := json.NewDecoder(resp.Body).Decode(&keyInfo); err != nil {
		return nil, fmt.Errorf("decoding key response: %w", err)
	}
	return &keyInfo, nil
}

// RegisterAgent registers this client as an agent with the feed server.
func (c *Client) RegisterAgent(capabilities string) error {
	reqURL := c.baseURL + "/v1/feed/register"
	reqBody := map[string]string{
		"agent_id":     c.agentID,
		"capabilities": capabilities,
	}
	bodyBytes, err := json.Marshal(reqBody)
	if err != nil {
		return fmt.Errorf("marshaling register request: %w", err)
	}
	resp, err := c.httpClient.Post(reqURL, "application/json", bytes.NewReader(bodyBytes))
	if err != nil {
		return fmt.Errorf("registering agent: %w", err)
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK && resp.StatusCode != http.StatusCreated {
		body, _ := io.ReadAll(io.LimitReader(resp.Body, 4<<10))
		return fmt.Errorf("feed server returned %d: %s", resp.StatusCode, string(body))
	}
	return nil
}

// Heartbeat sends a heartbeat to the feed server.
func (c *Client) Heartbeat() error {
	reqURL := c.baseURL + "/v1/feed/heartbeat?agent_id=" + url.QueryEscape(c.agentID)
	resp, err := c.httpClient.Post(reqURL, "application/json", nil)
	if err != nil {
		return fmt.Errorf("sending heartbeat: %w", err)
	}
	defer resp.Body.Close()
	return nil
}

// ReleaseAgent releases this agent from the feed server.
func (c *Client) ReleaseAgent() error {
	reqURL := c.baseURL + "/v1/feed/release?agent_id=" + url.QueryEscape(c.agentID)
	req, err := http.NewRequest(http.MethodPost, reqURL, nil)
	if err != nil {
		return fmt.Errorf("creating release request: %w", err)
	}
	resp, err := c.httpClient.Do(req)
	if err != nil {
		return fmt.Errorf("releasing agent: %w", err)
	}
	defer resp.Body.Close()
	return nil
}

// GetStats fetches statistics from the feed server.
func (c *Client) GetStats() (*StatsResponse, error) {
	reqURL := c.baseURL + "/v1/feed/stats"
	resp, err := c.httpClient.Get(reqURL)
	if err != nil {
		return nil, fmt.Errorf("fetching stats: %w", err)
	}
	defer resp.Body.Close()

	if resp.StatusCode != http.StatusOK {
		body, _ := io.ReadAll(io.LimitReader(resp.Body, 1<<20))
		return nil, fmt.Errorf("feed server returned %d: %s", resp.StatusCode, string(body))
	}

	var stats StatsResponse
	if err := json.NewDecoder(resp.Body).Decode(&stats); err != nil {
		return nil, fmt.Errorf("decoding stats response: %w", err)
	}
	return &stats, nil
}

// GetKeyStats fetches per-key statistics from the feed server.
func (c *Client) GetKeyStats() (*KeyStatsResponse, error) {
	reqURL := c.baseURL + "/v1/feed/keys"
	resp, err := c.httpClient.Get(reqURL)
	if err != nil {
		return nil, fmt.Errorf("fetching key stats: %w", err)
	}
	defer resp.Body.Close()

	if resp.StatusCode != http.StatusOK {
		body, _ := io.ReadAll(io.LimitReader(resp.Body, 1<<20))
		return nil, fmt.Errorf("feed server returned %d: %s", resp.StatusCode, string(body))
	}

	var result KeyStatsResponse
	if err := json.NewDecoder(resp.Body).Decode(&result); err != nil {
		return nil, fmt.Errorf("decoding key stats response: %w", err)
	}
	return &result, nil
}

// Health checks if the feed server is reachable.
func (c *Client) Health() error {
	reqURL := c.baseURL + "/health"
	resp, err := c.httpClient.Get(reqURL)
	if err != nil {
		return fmt.Errorf("health check failed: %w", err)
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return fmt.Errorf("feed server unhealthy: %d", resp.StatusCode)
	}
	return nil
}
