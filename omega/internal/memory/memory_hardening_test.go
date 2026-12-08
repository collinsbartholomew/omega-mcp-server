package memory

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestSearchIsSessionScoped(t *testing.T) {
	root := t.TempDir()
	alpha, err := Open(root, "alpha", DefaultConfig())
	if err != nil {
		t.Fatal(err)
	}
	beta, err := Open(root, "beta", DefaultConfig())
	if err != nil {
		t.Fatal(err)
	}
	if _, err := alpha.Compact(Checkpoint{Summary: "alpha only", Facts: []string{"shared fact alpha"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := beta.Compact(Checkpoint{Summary: "beta only", Facts: []string{"shared fact beta"}}); err != nil {
		t.Fatal(err)
	}
	for _, hit := range alpha.Search("shared fact", 10) {
		if strings.Contains(hit.Line, "beta") {
			t.Fatalf("alpha search leaked beta memory: %+v", hit)
		}
	}
	if hits := alpha.Search("beta", 10); len(hits) != 0 {
		t.Fatalf("cross-session query returned %d hits", len(hits))
	}
	if hits := beta.Search("alpha", 10); len(hits) != 0 {
		t.Fatalf("cross-session query returned %d hits", len(hits))
	}
}

func TestDigestAndIndexRedactSecrets(t *testing.T) {
	root := t.TempDir()
	store, err := Open(root, "redact", DefaultConfig())
	if err != nil {
		t.Fatal(err)
	}
	secret := "nvapi-abcdef0123456789"
	if err := store.SetGoal("use " + secret); err != nil {
		t.Fatal(err)
	}
	if _, err := store.Append(SectionFacts, "token thk_live_abc123 is live"); err != nil {
		t.Fatal(err)
	}
	if strings.Contains(store.Digest(), secret) || strings.Contains(store.Digest(), "thk_live_abc123") {
		t.Fatalf("digest leaked a secret: %q", store.Digest())
	}
	index, err := os.ReadFile(filepath.Join(root, ".omega", "progress", "index.json"))
	if err != nil {
		t.Fatal(err)
	}
	if strings.Contains(string(index), secret) {
		t.Fatalf("index leaked a secret: %s", index)
	}
}

func TestUpdateRewritesEntryInPlace(t *testing.T) {
	store, err := Open(t.TempDir(), "update", DefaultConfig())
	if err != nil {
		t.Fatal(err)
	}
	id, err := store.Append(SectionDecisions, "use SQLite")
	if err != nil {
		t.Fatal(err)
	}
	if id != "D1" {
		t.Fatalf("id = %q", id)
	}
	ok, err := store.Update(SectionDecisions, id, "use SQLite WAL mode")
	if err != nil || !ok {
		t.Fatalf("update: ok=%v err=%v", ok, err)
	}
	content, err := store.Read(SectionDecisions)
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(content, "use SQLite WAL mode") || strings.Contains(content, "use SQLite\n") {
		t.Fatalf("unexpected ledger: %q", content)
	}
	if ok, _ := store.Update(SectionDecisions, "D9", "nope"); ok {
		t.Fatal("update of a missing id reported success")
	}
}

func TestReadEmptySectionDoesNotError(t *testing.T) {
	store, err := Open(t.TempDir(), "empty", DefaultConfig())
	if err != nil {
		t.Fatal(err)
	}
	content, err := store.Read(SectionPlan)
	if err != nil {
		t.Fatalf("empty section: %v", err)
	}
	if !strings.HasPrefix(content, "## Plan") {
		t.Fatalf("unexpected section header: %q", content)
	}
}
