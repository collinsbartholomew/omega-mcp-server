package bridge

import (
	"context"
	"io"
	"net/http"
	"net/http/httptest"
	"testing"
	"time"
)

// TestWarmupSpendRecordsCallsAndPromptTokens proves the package-level warmup
// counter accounts for every call per account and model, including the prompt
// tokens when the response includes usage, and that the getter returns a
// snapshot rather than the live structure.
func TestWarmupSpendRecordsCallsAndPromptTokens(t *testing.T) {
	// Isolate the package-global counters from the other tests.
	warmups.Range(func(key, _ any) bool {
		warmups.Delete(key)
		return true
	})
	warmupSpend.Range(func(key, _ any) bool {
		warmupSpend.Delete(key)
		return true
	})

	recordWarmupSpend("acme", "model-a", 123)
	recordWarmupSpend("acme", "model-a", 7)
	recordWarmupSpend("acme", "model-b", 0)
	recordWarmupSpend("other", "model-a", 50)

	got := WarmupSpend()
	if got["acme|model-a"].Calls != 2 {
		t.Errorf("acme|model-a calls = %d, want 2", got["acme|model-a"].Calls)
	}
	if got["acme|model-a"].PromptTokens != 130 {
		t.Errorf("acme|model-a prompt_tokens = %d, want 130", got["acme|model-a"].PromptTokens)
	}
	if got["acme|model-b"] != (WarmupSpendEntry{Calls: 1, PromptTokens: 0}) {
		t.Errorf("acme|model-b = %+v", got["acme|model-b"])
	}
	if got["other|model-a"] != (WarmupSpendEntry{Calls: 1, PromptTokens: 50}) {
		t.Errorf("other|model-a = %+v", got["other|model-a"])
	}
}

// TestWarmupRecordsUsageFromResponse proves a warmup sweep records prompt
// tokens from a response that includes usage while leaving warmup behaviour
// itself unchanged: the account is still marked warm.
func TestWarmupRecordsUsageFromResponse(t *testing.T) {
	resetWarms()
	resetCooldowns()
	upstream := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get(warmupHeader) != "" {
			w.Header().Set("Content-Type", "application/json")
			_, _ = io.WriteString(w, `{"id":"warmup","model":"m","usage":{"prompt_tokens":9}}`)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"ok"}}]}`)
	}))
	t.Cleanup(upstream.Close)

	stateDir := t.TempDir()
	s := newBridge(t, stateDir, Account{ID: "acct", Family: "fam", BaseURL: upstream.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "fam/m", Family: "fam", Model: "m", Free: true}})

	accounts := s.eligible("fam", "m", true)
	if len(accounts) != 1 {
		t.Fatalf("eligible accounts = %d, want 1", len(accounts))
	}
	s.warmAccounts(context.Background(), accounts, "m")

	for tries := 0; tries < 100; tries++ {
		if got := WarmupSpend()["acct|m"]; got.Calls > 0 {
			if got.PromptTokens != 9 {
				t.Errorf("acct|m prompt_tokens = %d, want 9", got.PromptTokens)
			}
			if _, ok := warmAt("acct", "m"); !ok {
				t.Error("account was not marked warm")
			}
			return
		}
		time.Sleep(10 * time.Millisecond)
	}
	t.Error("no warmup spend was recorded")
}
