package auth

import (
	"context"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestMemoryStore(t *testing.T) {
	store := NewMemoryStore()

	store.Add(&APIKey{
		Key:    "test-key-1",
		Name:   "test",
		Active: true,
		Scopes: []string{"read", "write"},
	})

	key, err := store.GetAPIKey(context.Background(), "test-key-1")
	if err != nil {
		t.Fatalf("GetAPIKey failed: %v", err)
	}
	if key.Key != "test-key-1" {
		t.Errorf("expected key test-key-1, got %s", key.Key)
	}
	if !key.Active {
		t.Error("expected key to be active")
	}

	_, err = store.GetAPIKey(context.Background(), "nonexistent")
	if err != ErrInvalidKey {
		t.Errorf("expected ErrInvalidKey, got %v", err)
	}

	store.Add(&APIKey{
		Key:    "inactive-key",
		Name:   "inactive",
		Active: false,
	})
	_, err = store.GetAPIKey(context.Background(), "inactive-key")
	if err != ErrInactiveKey {
		t.Errorf("expected ErrInactiveKey, got %v", err)
	}
}

func TestExtractAPIKey(t *testing.T) {
	// Bearer token
	req := httptest.NewRequest("GET", "/", nil)
	req.Header.Set("Authorization", "Bearer test-key-1")
	if key := extractAPIKey(req); key != "test-key-1" {
		t.Errorf("expected test-key-1 from Bearer, got %s", key)
	}

	// X-API-Key header
	req = httptest.NewRequest("GET", "/", nil)
	req.Header.Set("X-API-Key", "test-key-2")
	if key := extractAPIKey(req); key != "test-key-2" {
		t.Errorf("expected test-key-2 from X-API-Key, got %s", key)
	}

	// Query parameter
	req = httptest.NewRequest("GET", "/?api_key=test-key-3", nil)
	if key := extractAPIKey(req); key != "test-key-3" {
		t.Errorf("expected test-key-3 from query, got %s", key)
	}

	// No key
	req = httptest.NewRequest("GET", "/", nil)
	if key := extractAPIKey(req); key != "" {
		t.Errorf("expected empty string, got %s", key)
	}
}

func TestMiddleware(t *testing.T) {
	store := NewMemoryStore()
	store.Add(&APIKey{
		Key:    "valid-key",
		Name:   "test",
		Active: true,
		Scopes: []string{"read"},
	})

	middleware := NewMiddleware(store)
	handler := middleware.RequireAPIKey(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusOK)
		w.Write([]byte("ok"))
	}))

	// Valid key
	req := httptest.NewRequest("GET", "/", nil)
	req.Header.Set("Authorization", "Bearer valid-key")
	w := httptest.NewRecorder()
	handler.ServeHTTP(w, req)
	if w.Code != http.StatusOK {
		t.Errorf("expected 200, got %d", w.Code)
	}

	// Invalid key
	req = httptest.NewRequest("GET", "/", nil)
	req.Header.Set("Authorization", "Bearer invalid-key")
	w = httptest.NewRecorder()
	handler.ServeHTTP(w, req)
	if w.Code != http.StatusUnauthorized {
		t.Errorf("expected 401, got %d", w.Code)
	}

	// Missing key
	req = httptest.NewRequest("GET", "/", nil)
	w = httptest.NewRecorder()
	handler.ServeHTTP(w, req)
	if w.Code != http.StatusUnauthorized {
		t.Errorf("expected 401, got %d", w.Code)
	}
}

func TestRequireScope(t *testing.T) {
	store := NewMemoryStore()
	store.Add(&APIKey{
		Key:    "read-only-key",
		Name:   "reader",
		Active: true,
		Scopes: []string{"read"},
	})

	middleware := NewMiddleware(store)
	handler := middleware.RequireAPIKey(RequireScope("write")(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusOK)
	})))

	req := httptest.NewRequest("GET", "/", nil)
	req.Header.Set("Authorization", "Bearer read-only-key")
	w := httptest.NewRecorder()
	handler.ServeHTTP(w, req)
	if w.Code != http.StatusForbidden {
		t.Errorf("expected 403 for insufficient scope, got %d", w.Code)
	}
}
