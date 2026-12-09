package bridge

import (
	"bytes"
	"context"
	"encoding/json"
	"io"
	"net/http"
	"strings"
	"sync"
	"time"
)

// warmup.go establishes the upstream connection before a client's turn needs
// it. A slow model (a reasoning model that thinks before its first byte, a
// provider queue that holds the request) can spend longer than a cold
// connection's patience on the very first request, and that failure reaches
// the client as "timeout awaiting response headers" on a model that works
// fine on every later turn. One cheap request per account, sent in parallel
// across the accounts that can serve the model, absorbs that cost once instead
// of once per client turn.

const (
	// warmupHeader marks a connection-establishment request.
	warmupHeader = "X-Omega-Warmup"
	// warmupTTL is how long a successful warmup keeps an account's connection
	// considered established. Long enough that a burst of turns reuses it,
	// short enough that a rotated key is discovered quickly.
	warmupTTL = 10 * time.Minute
	// unwarmableTTL is how long a family whose warmup route does not answer
	// (a Responses-only gateway has no /chat/completions) is left alone, so a
	// connection that cannot be established is not waited for on every turn.
	unwarmableTTL = 5 * time.Minute
	// warmupBudget bounds one warmup request. It exists to make a connection,
	// not to complete a turn, so a model that cannot answer quickly is not
	// waited for: the real request carries its own, longer deadline.
	warmupBudget = 45 * time.Second
	// warmupWait bounds the whole warmup pass. The client's turn starts as soon
	// as the first account is warm; the rest finish in the background.
	warmupWait = 20 * time.Second
)

// warmups records, per account and model, the time its connection was last
// established. A model with no fresh entry is warmed before it is used.
var warmups sync.Map // "account|model" -> time.Time

func warmupKey(accountID, model string) string { return accountID + "|" + model }

// markWarm records an account/model pair as warmed just now.
func markWarm(accountID, model string) {
	warmups.Store(warmupKey(accountID, model), time.Now())
}

// warmAt reports when an account/model pair was last warmed.
func warmAt(accountID, model string) (time.Time, bool) {
	value, ok := warmups.Load(warmupKey(accountID, model))
	if !ok {
		return time.Time{}, false
	}
	at, ok := value.(time.Time)
	return at, ok
}

// isWarm reports whether an account/model pair has a fresh connection, or a
// fresh "no warmup route" marker that keeps the pass from repeating.
func isWarm(accountID, model string, now time.Time) bool {
	at, ok := warmAt(accountID, model)
	if !ok {
		return false
	}
	age := now.Sub(at)
	if age < 0 {
		// A marker stored in the future is the unwarmable kind: its own,
		// shorter TTL applies.
		return age > -unwarmableTTL
	}
	return age < warmupTTL
}

// warmAccounts sends one minimal request to every account in parallel and
// returns as soon as the first connection is established. Each request uses
// the account's chat-completions route, which is the connection the real turn
// will reuse regardless of the surface the client speaks. A request that fails
// (a 404 from a family without a chat route, an overloaded endpoint) simply
// does not mark that account warm; nothing is benched for it.
func (s *Server) warmAccounts(ctx context.Context, accounts []*accountState, model string) {
	if len(accounts) == 0 {
		return
	}
	// The warmup outlives the caller: a client that cancels (its own deadline,
	// a hung turn) must not take the connection warming for the next turn with
	// it, so the pass runs on its own budget detached from that context.
	warmCtx, cancel := context.WithTimeout(context.WithoutCancel(ctx), warmupWait+warmupBudget)
	defer cancel()
	ctx = warmCtx
	now := time.Now()
	var pending []*accountState
	for _, account := range accounts {
		if isWarm(account.account.ID, model, now) {
			continue
		}
		pending = append(pending, account)
	}
	if len(pending) == 0 {
		return
	}
	body, err := json.Marshal(map[string]any{
		"model":      model,
		"max_tokens": 1,
		"messages":   []map[string]string{{"role": "user", "content": "hi"}},
	})
	if err != nil {
		return
	}
	var (
		firstWarm sync.Once
		warmed    = make(chan struct{})
		group     sync.WaitGroup
	)
	for _, account := range pending {
		group.Add(1)
		go func(account *accountState) {
			defer group.Done()
			defer func() {
				// A panicking warmup must never take the daemon down: it is an
				// optimisation, not a requirement.
				_ = recover()
			}()
			if !s.warmOne(ctx, account, model, body) {
				return
			}
			firstWarm.Do(func() { close(warmed) })
		}(account)
	}
	// The turn proceeds as soon as one account is warm, or after the wait
	// bound, or when every pending account has answered — whichever is first.
	done := make(chan struct{})
	go func() {
		group.Wait()
		close(done)
	}()
	select {
	case <-warmed:
	case <-done:
	case <-time.After(warmupWait):
	case <-ctx.Done():
	}
	// Nothing warmed and nothing is still in flight: this family's warmup route
	// does not answer, so remember that instead of waiting again on every turn.
	select {
	case <-done:
	default:
		return
	}
	warmedAny := false
	for _, account := range pending {
		if at, ok := warmAt(account.account.ID, model); ok && time.Since(at) < warmupTTL {
			warmedAny = true
		}
	}
	if !warmedAny {
		for _, account := range pending {
			warmups.Store(warmupKey(account.account.ID, model), time.Now().Add(-unwarmableTTL))
		}
	}
}

// warmOne sends the minimal request and reports whether the connection was
// established. The response body is drained and closed so the connection
// returns to the pool instead of being torn down.
func (s *Server) warmOne(ctx context.Context, account *accountState, model string, body []byte) bool {
	ctx, cancel := context.WithTimeout(ctx, warmupBudget)
	defer cancel()
	request, err := http.NewRequestWithContext(ctx, http.MethodPost,
		strings.TrimRight(account.account.BaseURL, "/")+"/chat/completions", bytes.NewReader(body))
	if err != nil {
		return false
	}
	request.Header.Set("Authorization", "Bearer "+account.account.Key)
	request.Header.Set("Content-Type", "application/json")
	// The marker makes a warmup request unambiguous: a client or a test that
	// records upstream traffic can tell it apart from a real turn, and the
	// provider can see this is a connection check.
	request.Header.Set(warmupHeader, "1")
	resp, err := s.client.Do(request)
	if err != nil {
		return false
	}
	defer func() {
		_, _ = io.Copy(io.Discard, resp.Body)
		_ = resp.Body.Close()
	}()
	if resp.StatusCode < 200 || resp.StatusCode >= 300 {
		return false
	}
	markWarm(account.account.ID, model)
	s.logger.Debug("bridge connection warmed", "provider", account.account.ID, "model", model)
	return true
}

// readAndClose drains a body so the underlying connection is reusable.
func readAndClose(body interface{ Read([]byte) (int, error) }) error {
	buf := make([]byte, 4096)
	for {
		if _, err := body.Read(buf); err != nil {
			return err
		}
	}
}
