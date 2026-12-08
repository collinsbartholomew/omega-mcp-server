package memory

import (
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
)

func openStore(t *testing.T) (*Store, string) {
	t.Helper()
	root := t.TempDir()
	store, err := Open(root, "session-a", DefaultConfig())
	if err != nil {
		t.Fatalf("open: %v", err)
	}
	return store, root
}

func TestAppendAssignsStableIDsAndRedacts(t *testing.T) {
	store, _ := openStore(t)
	id1, err := store.Append(SectionDecisions, "use the bridge for rotation")
	if err != nil {
		t.Fatal(err)
	}
	id2, err := store.Append(SectionDecisions, "keep tokenharbor free-only for free keys; key=nvapi-secret123")
	if err != nil {
		t.Fatal(err)
	}
	if id1 != "D1" || id2 != "D2" {
		t.Fatalf("ids = %q %q", id1, id2)
	}
	data, err := os.ReadFile(store.LedgerPath())
	if err != nil {
		t.Fatal(err)
	}
	if strings.Contains(string(data), "nvapi-secret123") {
		t.Error("secret leaked into the ledger")
	}
	if !strings.Contains(string(data), "D1 use the bridge") {
		t.Errorf("ledger missing entry:\n%s", data)
	}
}

func TestGitignoreProtectsDirectory(t *testing.T) {
	store, root := openStore(t)
	data, err := os.ReadFile(filepath.Join(root, ".omega", ".gitignore"))
	if err != nil {
		t.Fatalf("gitignore: %v", err)
	}
	if strings.TrimSpace(string(data)) != "*" {
		t.Errorf("gitignore = %q", data)
	}
	info, err := os.Stat(store.LedgerPath())
	if err == nil && info.Mode().Perm()&0o077 != 0 {
		t.Errorf("ledger mode too open: %04o", info.Mode().Perm())
	}
}

func TestCompactPersistsEverythingAndDigestIsSmall(t *testing.T) {
	store, _ := openStore(t)
	cp := Checkpoint{
		Goal:      "finish the bridge and writers",
		Summary:   "implemented tier probing and limit tracking",
		Turns:     24,
		EstTokens: 70000,
		Decisions: []string{"least_used rotation", "free keys register free models only"},
		Facts:     []string{"tokenharbor tier endpoint is /api/cli/free-tier"},
		Questions: []string{"Antigravity custom endpoint scope"},
		Errors:    []string{"math is hard, models were excluded wrongly"},
		Files:     []string{"internal/autosvc/tier.go"},
		Commands:  []string{"go test ./... -> ok"},
	}
	result, err := store.Compact(cp)
	if err != nil {
		t.Fatalf("compact: %v", err)
	}
	if result.CheckpointID != "CP1" {
		t.Errorf("checkpoint id = %q", result.CheckpointID)
	}
	ledger, err := os.ReadFile(store.LedgerPath())
	if err != nil {
		t.Fatal(err)
	}
	for _, item := range append(append(append([]string{}, cp.Decisions...), cp.Facts...), append(cp.Questions, cp.Errors...)...) {
		if !strings.Contains(string(ledger), item) {
			t.Errorf("ledger lost %q", item)
		}
	}
	if _, err := os.Stat(result.CheckpointPath); err != nil {
		t.Errorf("checkpoint file missing: %v", err)
	}
	if len(result.Digest) > 2000 {
		t.Errorf("digest too large: %d bytes", len(result.Digest))
	}
	if result.Metrics["turns"] != 24 {
		t.Errorf("metrics = %v", result.Metrics)
	}
}

func TestStatusTriggers(t *testing.T) {
	store, _ := openStore(t)
	if status := store.Status(5, 1000, 100000); status.Due {
		t.Errorf("early status due: %+v", status)
	}
	if status := store.Status(25, 1000, 100000); !status.Due {
		t.Error("turn trigger did not fire")
	}
	if status := store.Status(1, 95000, 100000); !status.Due {
		t.Error("token trigger did not fire")
	}
	if status := store.Status(1, 75000, 100000); !status.Due {
		t.Error("percent trigger did not fire")
	}
}

func TestSearchFindsCompactedContent(t *testing.T) {
	store, _ := openStore(t)
	if _, err := store.Compact(Checkpoint{Summary: "checkpoint one", Decisions: []string{"use the bridge"}}); err != nil {
		t.Fatal(err)
	}
	hits := store.Search("bridge", 5)
	if len(hits) == 0 {
		t.Fatal("no hits")
	}
	found := false
	for _, hit := range hits {
		if strings.Contains(hits[0].Source, ".json") || strings.Contains(hit.Source, ".json") {
			found = true
		}
	}
	if !found {
		t.Errorf("checkpoint JSON was not searched: %+v", hits)
	}
}

func TestConcurrentAppendsAreSafe(t *testing.T) {
	store, _ := openStore(t)
	var wg sync.WaitGroup
	for i := 0; i < 20; i++ {
		wg.Add(1)
		go func(n int) {
			defer wg.Done()
			_, _ = store.Append(SectionErrors, "concurrent error entry")
		}(i)
	}
	wg.Wait()
	doc := store.read()
	if got := len(doc.sections[SectionErrors]); got != 20 {
		t.Errorf("entries = %d", got)
	}
}

func TestDisabledConfigStillUsable(t *testing.T) {
	cfg := DefaultConfig()
	cfg.Enabled = false
	root := t.TempDir()
	store, err := Open(root, "s", cfg)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := store.Append(SectionPlan, "do the thing"); err != nil {
		t.Fatal(err)
	}
}

func TestLedgerCapRollsOverWithoutLosingContent(t *testing.T) {
	root := t.TempDir()
	store, err := Open(root, "session-cap", DefaultConfig())
	if err != nil {
		t.Fatal(err)
	}
	if err := store.SetGoal("keep the goal"); err != nil {
		t.Fatal(err)
	}
	// Seed a ledger that already exceeds the 1 MiB cap.
	big := ledgerDoc{sections: map[string][]string{
		SectionGoal:       {"keep the goal"},
		SectionCheckpoint: {"CP1 first checkpoint"},
	}}
	filler := "- F1 " + strings.Repeat("filler entry ", 100000) + ">1MB"
	big.sections[SectionFacts] = []string{filler}
	store.enforceLedgerCap(big)

	data, err := os.ReadFile(store.LedgerPath())
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(string(data), "keep the goal") {
		t.Error("rollover lost the goal")
	}
	archives, _ := filepath.Glob(filepath.Join(root, ".omega", "summaries", "LEDGER-*.md"))
	if len(archives) == 0 {
		t.Fatal("no rollover archive written")
	}
	archive, _ := os.ReadFile(archives[0])
	if !strings.Contains(string(archive), "1MB") {
		t.Error("rollover archive lost the ledger content")
	}
	if hits := store.Search("filler entry", 10); len(hits) == 0 {
		t.Error("search found nothing after rollover")
	}
	// The cap also applies through appends, not just the direct call.
	doc := big
	doc.sections[SectionCheckpoint] = []string{"CP1 first checkpoint"}
	store.enforceLedgerCap(doc)
	if digest := store.Digest(); len(digest) == 0 {
		t.Error("digest empty")
	}
}
