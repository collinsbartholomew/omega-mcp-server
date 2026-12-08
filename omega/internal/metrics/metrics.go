package metrics

import (
	"net/http"
	"sort"
	"strings"
	"sync"
	"time"
)

// Metrics collects application metrics for Prometheus exposition.
type Metrics struct {
	mu              sync.RWMutex
	requestsTotal   map[string]int64
	requestDuration map[string][]float64
	keySuccesses    map[string]int64
	keyFailures     map[string]int64
	keyRateLimited  map[string]int64
	jobsTotal       int64
	jobsFailed      int64
	jobsCompleted   int64
}

// NewMetrics creates a new metrics collector.
func NewMetrics() *Metrics {
	return &Metrics{
		requestsTotal:   make(map[string]int64),
		requestDuration: make(map[string][]float64),
		keySuccesses:    make(map[string]int64),
		keyFailures:     make(map[string]int64),
		keyRateLimited:  make(map[string]int64),
	}
}

// RecordRequest records an HTTP request metric.
func (m *Metrics) RecordRequest(method, path string, statusCode int, duration time.Duration) {
	m.mu.Lock()
	defer m.mu.Unlock()

	key := method + "|" + path + "|" + http.StatusText(statusCode)
	m.requestsTotal[key]++

	durKey := method + "|" + path
	durs := m.requestDuration[durKey]
	durs = append(durs, duration.Seconds())
	if len(durs) > 1000 {
		durs = durs[len(durs)-1000:]
	}
	m.requestDuration[durKey] = durs
}

// RecordKeySuccess records a successful key usage.
func (m *Metrics) RecordKeySuccess(keyID string) {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.keySuccesses[keyID]++
}

// RecordKeyFailure records a key failure.
func (m *Metrics) RecordKeyFailure(keyID string) {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.keyFailures[keyID]++
}

// RecordKeyRateLimited records a key rate limit event.
func (m *Metrics) RecordKeyRateLimited(keyID string) {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.keyRateLimited[keyID]++
}

// RecordJob records a job completion.
func (m *Metrics) RecordJob(success bool) {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.jobsTotal++
	if success {
		m.jobsCompleted++
	} else {
		m.jobsFailed++
	}
}

// PrometheusHandler returns an HTTP handler that exposes metrics in Prometheus format.
func (m *Metrics) PrometheusHandler() http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		m.mu.RLock()
		defer m.mu.RUnlock()

		w.Header().Set("Content-Type", "text/plain; version=0.0.4; charset=utf-8")

		// Request counters
		keys := make([]string, 0, len(m.requestsTotal))
		for k := range m.requestsTotal {
			keys = append(keys, k)
		}
		sort.Strings(keys)
		for _, key := range keys {
			parts := strings.Split(key, "|")
			writeMetric(w, "omega_requests_total", float64(m.requestsTotal[key]), map[string]string{
				"method": parts[0],
				"path":   parts[1],
				"status": parts[2],
			})
		}

		// Request duration averages
		durKeys := make([]string, 0, len(m.requestDuration))
		for k := range m.requestDuration {
			durKeys = append(durKeys, k)
		}
		sort.Strings(durKeys)
		for _, key := range durKeys {
			durs := m.requestDuration[key]
			if len(durs) == 0 {
				continue
			}
			var sum float64
			for _, d := range durs {
				sum += d
			}
			avg := sum / float64(len(durs))
			parts := strings.Split(key, "|")
			writeMetric(w, "omega_request_duration_seconds_avg", avg, map[string]string{
				"method": parts[0],
				"path":   parts[1],
			})
			writeMetric(w, "omega_request_duration_seconds_count", float64(len(durs)), map[string]string{
				"method": parts[0],
				"path":   parts[1],
			})
		}

		// Key metrics
		keyIDs := make([]string, 0, len(m.keySuccesses))
		for k := range m.keySuccesses {
			keyIDs = append(keyIDs, k)
		}
		sort.Strings(keyIDs)
		for _, keyID := range keyIDs {
			writeMetric(w, "omega_key_successes_total", float64(m.keySuccesses[keyID]), map[string]string{"key_id": keyID})
		}

		keyFailIDs := make([]string, 0, len(m.keyFailures))
		for k := range m.keyFailures {
			keyFailIDs = append(keyFailIDs, k)
		}
		sort.Strings(keyFailIDs)
		for _, keyID := range keyFailIDs {
			writeMetric(w, "omega_key_failures_total", float64(m.keyFailures[keyID]), map[string]string{"key_id": keyID})
		}

		keyRLIDs := make([]string, 0, len(m.keyRateLimited))
		for k := range m.keyRateLimited {
			keyRLIDs = append(keyRLIDs, k)
		}
		sort.Strings(keyRLIDs)
		for _, keyID := range keyRLIDs {
			writeMetric(w, "omega_key_rate_limited_total", float64(m.keyRateLimited[keyID]), map[string]string{"key_id": keyID})
		}

		// Job metrics
		writeMetric(w, "omega_jobs_total", float64(m.jobsTotal), nil)
		writeMetric(w, "omega_jobs_completed_total", float64(m.jobsCompleted), nil)
		writeMetric(w, "omega_jobs_failed_total", float64(m.jobsFailed), nil)
	}
}

func writeMetric(w http.ResponseWriter, name string, value float64, labels map[string]string) {
	w.Write([]byte(name))
	if len(labels) > 0 {
		w.Write([]byte("{"))
		first := true
		for k, v := range labels {
			if !first {
				w.Write([]byte(","))
			}
			w.Write([]byte(k + `="` + v + `"`))
			first = false
		}
		w.Write([]byte("}"))
	}
	w.Write([]byte(" "))
	w.Write([]byte(formatFloat(value)))
	w.Write([]byte("\n"))
}

func formatFloat(v float64) string {
	if v == float64(int64(v)) {
		return formatInt(int64(v)) + ".0"
	}
	return formatInt(int64(v*1000)) + "e-3"
}

func formatInt(n int64) string {
	if n == 0 {
		return "0"
	}
	neg := n < 0
	if neg {
		n = -n
	}
	var buf [20]byte
	i := len(buf)
	for n > 0 {
		i--
		buf[i] = byte('0' + n%10)
		n /= 10
	}
	if neg {
		i--
		buf[i] = '-'
	}
	return string(buf[i:])
}

var Global = NewMetrics()
