package auth

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"net/http"
	"strings"
	"sync"
	"time"
)

type APIKey struct {
	Key       string    `json:"key"`
	Name      string    `json:"name"`
	CreatedAt time.Time `json:"created_at"`
	Active    bool      `json:"active"`
	Scopes    []string  `json:"scopes"`
}

type Store interface {
	GetAPIKey(ctx context.Context, key string) (*APIKey, error)
}

type MemoryStore struct {
	mu         sync.RWMutex
	keysByHash map[string]*APIKey
}

func hashKey(key string) string {
	h := sha256.Sum256([]byte(key))
	return hex.EncodeToString(h[:])
}

func NewMemoryStore() *MemoryStore {
	return &MemoryStore{
		keysByHash: make(map[string]*APIKey),
	}
}

func (s *MemoryStore) Add(key *APIKey) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.keysByHash[hashKey(key.Key)] = key
}

func (s *MemoryStore) GetAPIKey(ctx context.Context, key string) (*APIKey, error) {
	s.mu.RLock()
	defer s.mu.RUnlock()

	k, ok := s.keysByHash[hashKey(key)]
	if !ok {
		return nil, ErrInvalidKey
	}
	if !k.Active {
		return nil, ErrInactiveKey
	}
	return k, nil
}

var (
	ErrInvalidKey  = errors.New("invalid API key")
	ErrInactiveKey = errors.New("inactive API key")
	ErrMissingKey  = errors.New("missing API key")
)

type Middleware struct {
	store Store
}

func NewMiddleware(store Store) *Middleware {
	return &Middleware{store: store}
}

func (m *Middleware) RequireAPIKey(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		key := extractAPIKey(r)
		if key == "" {
			http.Error(w, `{"error":"missing API key"}`, http.StatusUnauthorized)
			return
		}

		apiKey, err := m.store.GetAPIKey(r.Context(), key)
		if err != nil {
			http.Error(w, `{"error":"invalid API key"}`, http.StatusUnauthorized)
			return
		}

		// Store API key in context for downstream handlers
		ctx := context.WithValue(r.Context(), apiKeyCtxKey{}, apiKey)
		next.ServeHTTP(w, r.WithContext(ctx))
	})
}

func extractAPIKey(r *http.Request) string {
	// Check Authorization header (Bearer token)
	auth := r.Header.Get("Authorization")
	if strings.HasPrefix(auth, "Bearer ") {
		return strings.TrimPrefix(auth, "Bearer ")
	}

	// Check X-API-Key header
	if key := r.Header.Get("X-API-Key"); key != "" {
		return key
	}

	// Check query parameter
	if key := r.URL.Query().Get("api_key"); key != "" {
		return key
	}

	return ""
}

type apiKeyCtxKey struct{}

func APIKeyFromContext(ctx context.Context) (*APIKey, bool) {
	k, ok := ctx.Value(apiKeyCtxKey{}).(*APIKey)
	return k, ok
}

func RequireScope(scope string) func(http.Handler) http.Handler {
	return func(next http.Handler) http.Handler {
		return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			apiKey, ok := APIKeyFromContext(r.Context())
			if !ok {
				http.Error(w, `{"error":"authentication required"}`, http.StatusUnauthorized)
				return
			}

			for _, s := range apiKey.Scopes {
				if s == scope {
					next.ServeHTTP(w, r)
					return
				}
			}

			http.Error(w, `{"error":"insufficient scope"}`, http.StatusForbidden)
		})
	}
}
