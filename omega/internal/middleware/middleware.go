package middleware

import (
	"context"
	"encoding/json"
	"fmt"
	"log/slog"
	"net"
	"net/http"
	"os"
	"strings"
	"sync"
	"time"

	"omega/internal/logging"
)

// RequestIDMiddleware adds a unique request ID to each request.
func RequestIDMiddleware(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		requestID := r.Header.Get("X-Request-ID")
		if requestID == "" {
			requestID = logging.GenerateRequestID()
		}

		w.Header().Set("X-Request-ID", requestID)

		logger := logging.NewDefaultLogger().WithRequestID(requestID)
		ctx := logging.ToContext(r.Context(), logger)

		next.ServeHTTP(w, r.WithContext(ctx))
	})
}

// LoggerMiddleware logs each request with structured fields.
func LoggerMiddleware(logger *slog.Logger, next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		start := time.Now()

		wrapped := &responseWriter{ResponseWriter: w, statusCode: http.StatusOK}

		next.ServeHTTP(wrapped, r)

		duration := time.Since(start)
		l := logging.FromContext(r.Context())

		l.Info("request completed",
			"method", r.Method,
			"path", r.URL.Path,
			"status", wrapped.statusCode,
			"duration_ms", duration.Milliseconds(),
			"remote_ip", clientIP(r),
			"user_agent", r.UserAgent(),
		)
	})
}

type responseWriter struct {
	http.ResponseWriter
	statusCode  int
	wroteHeader bool
}

func (rw *responseWriter) WriteHeader(code int) {
	rw.statusCode = code
	rw.wroteHeader = true
	rw.ResponseWriter.WriteHeader(code)
}

func (rw *responseWriter) Write(b []byte) (int, error) {
	if !rw.wroteHeader {
		rw.WriteHeader(http.StatusOK)
	}
	return rw.ResponseWriter.Write(b)
}

// trustedProxies contains CIDRs allowed to set forwarding headers.
// Defaults to loopback; extend via OMEGA_TRUSTED_PROXIES env var (comma-separated CIDRs).
var trustedProxies = func() []*net.IPNet {
	nets := []*net.IPNet{}
	if _, n, err := net.ParseCIDR("127.0.0.0/8"); err == nil {
		nets = append(nets, n)
	}
	if _, n, err := net.ParseCIDR("::1/128"); err == nil {
		nets = append(nets, n)
	}
	if env := os.Getenv("OMEGA_TRUSTED_PROXIES"); env != "" {
		for _, cidr := range strings.Split(env, ",") {
			if _, n, err := net.ParseCIDR(strings.TrimSpace(cidr)); err == nil {
				nets = append(nets, n)
			}
		}
	}
	return nets
}()

func isTrustedProxy(ip string) bool {
	parsed := net.ParseIP(ip)
	if parsed == nil {
		return false
	}
	for _, n := range trustedProxies {
		if n.Contains(parsed) {
			return true
		}
	}
	return false
}

func clientIP(r *http.Request) string {
	host, _, err := net.SplitHostPort(r.RemoteAddr)
	if err != nil {
		host = r.RemoteAddr
	}
	// Only trust forwarding headers from trusted proxies (loopback by default)
	if isTrustedProxy(host) {
		if xff := r.Header.Get("X-Forwarded-For"); xff != "" {
			ips := strings.Split(xff, ",")
			return strings.TrimSpace(ips[0])
		}
		if xri := r.Header.Get("X-Real-IP"); xri != "" {
			return strings.TrimSpace(xri)
		}
	}
	return host
}

// CORSMiddleware adds CORS headers with configurable allowed origins.
type CORSMiddleware struct {
	allowedOrigins   map[string]struct{}
	allowAll         bool
	allowedMethods   []string
	allowedHeaders   []string
	exposeHeaders    []string
	allowCredentials bool
	maxAge           int
}

// NewCORSMiddleware creates a CORS middleware.
func NewCORSMiddleware(origins []string, allowAll bool, methods, headers, expose []string, allowCredentials bool, maxAge int) *CORSMiddleware {
	m := &CORSMiddleware{
		allowedOrigins:   make(map[string]struct{}),
		allowAll:         allowAll,
		allowedMethods:   methods,
		allowedHeaders:   headers,
		exposeHeaders:    expose,
		allowCredentials: allowCredentials,
		maxAge:           maxAge,
	}
	for _, o := range origins {
		m.allowedOrigins[o] = struct{}{}
	}
	return m
}

func (m *CORSMiddleware) Handler(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		origin := r.Header.Get("Origin")

		allowOrigin := ""
		if m.allowAll {
			allowOrigin = "*"
		} else if origin != "" {
			if _, ok := m.allowedOrigins[origin]; ok {
				allowOrigin = origin
			}
		}

		if allowOrigin != "" {
			w.Header().Set("Access-Control-Allow-Origin", allowOrigin)
		}

		if m.allowCredentials {
			w.Header().Set("Access-Control-Allow-Credentials", "true")
		}

		if len(m.allowedMethods) > 0 {
			w.Header().Set("Access-Control-Allow-Methods", strings.Join(m.allowedMethods, ", "))
		}

		if len(m.allowedHeaders) > 0 {
			w.Header().Set("Access-Control-Allow-Headers", strings.Join(m.allowedHeaders, ", "))
		}

		if len(m.exposeHeaders) > 0 {
			w.Header().Set("Access-Control-Expose-Headers", strings.Join(m.exposeHeaders, ", "))
		}

		if m.maxAge > 0 {
			w.Header().Set("Access-Control-Max-Age", fmt.Sprintf("%d", m.maxAge))
		}

		if r.Method == http.MethodOptions && origin != "" {
			w.WriteHeader(http.StatusNoContent)
			return
		}

		next.ServeHTTP(w, r)
	})
}

// RateLimiter implements a simple token bucket rate limiter per client IP.
type RateLimiter struct {
	clients         map[string]*tokenBucket
	mu              sync.Mutex
	rate            int
	burst           int
	cleanupInterval time.Duration
	stopChan        chan struct{}
	doneChan        chan struct{}
}

// NewRateLimiter creates a rate limiter.
func NewRateLimiter(rate, burst int, cleanupInterval time.Duration) *RateLimiter {
	rl := &RateLimiter{
		clients:         make(map[string]*tokenBucket),
		rate:            rate,
		burst:           burst,
		cleanupInterval: cleanupInterval,
		stopChan:        make(chan struct{}),
		doneChan:        make(chan struct{}),
	}
	go rl.cleanupLoop()
	return rl
}

// Stop terminates the cleanup goroutine.
func (rl *RateLimiter) Stop() {
	select {
	case <-rl.doneChan:
		return // already stopped
	default:
	}
	close(rl.stopChan)
	<-rl.doneChan
}

func (rl *RateLimiter) Middleware(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		ip := clientIP(r)

		rl.mu.Lock()
		tb, ok := rl.clients[ip]
		if !ok {
			if len(rl.clients) >= 10000 { // cap to prevent unbounded memory growth
				rl.mu.Unlock()
				w.Header().Set("Content-Type", "application/json")
				w.WriteHeader(http.StatusServiceUnavailable)
				json.NewEncoder(w).Encode(map[string]interface{}{"error": "too many clients"})
				return
			}
			tb = newTokenBucket(rl.rate, rl.burst)
			rl.clients[ip] = tb
		}
		rl.mu.Unlock()

		if !tb.allow() {
			w.Header().Set("Content-Type", "application/json")
			w.Header().Set("Retry-After", "1")
			w.WriteHeader(http.StatusTooManyRequests)
			json.NewEncoder(w).Encode(map[string]interface{}{
				"error":       "rate limit exceeded",
				"retry_after": 1,
			})
			return
		}

		next.ServeHTTP(w, r)
	})
}

type tokenBucket struct {
	tokens     float64
	lastAccess time.Time
	mu         sync.Mutex
	rate       float64
	burst      float64
}

func newTokenBucket(rate int, burst int) *tokenBucket {
	return &tokenBucket{
		tokens:     float64(burst),
		lastAccess: time.Now(),
		rate:       float64(rate),
		burst:      float64(burst),
	}
}

func (tb *tokenBucket) allow() bool {
	tb.mu.Lock()
	defer tb.mu.Unlock()

	now := time.Now()
	elapsed := now.Sub(tb.lastAccess).Seconds()
	tb.lastAccess = now

	tb.tokens += elapsed * tb.rate
	if tb.tokens > tb.burst {
		tb.tokens = tb.burst
	}

	if tb.tokens >= 1.0 {
		tb.tokens--
		return true
	}
	return false
}

func (tb *tokenBucket) isStale(now time.Time) bool {
	tb.mu.Lock()
	defer tb.mu.Unlock()
	return now.Sub(tb.lastAccess) > 10*time.Minute
}

func (rl *RateLimiter) cleanupLoop() {
	defer close(rl.doneChan)
	ticker := time.NewTicker(rl.cleanupInterval)
	defer ticker.Stop()
	for {
		select {
		case <-rl.stopChan:
			return
		case <-ticker.C:
			rl.mu.Lock()
			now := time.Now()
			for ip, tb := range rl.clients {
				if tb.isStale(now) {
					delete(rl.clients, ip)
				}
			}
			rl.mu.Unlock()
		}
	}
}

// TimeoutMiddleware wraps handlers with a timeout.
func TimeoutMiddleware(timeout time.Duration, next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		ctx, cancel := context.WithTimeout(r.Context(), timeout)
		defer cancel()

		done := make(chan struct{})
		go func() {
			next.ServeHTTP(w, r.WithContext(ctx))
			close(done)
		}()

		select {
		case <-done:
			return
		case <-ctx.Done():
			w.Header().Set("Content-Type", "application/json")
			w.WriteHeader(http.StatusGatewayTimeout)
			json.NewEncoder(w).Encode(map[string]interface{}{
				"error": "request timeout",
			})
		}
	})
}
