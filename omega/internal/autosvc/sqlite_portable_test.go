package autosvc

import (
	"database/sql"
	"path/filepath"
	"testing"
)

// TestSQLiteDriverPortable proves the CGO-free SQLite driver registers and the
// DSN pragmas take effect. It protects the cross-platform property: if the
// driver ever regresses to a cgo-only implementation, this test fails on the
// CGO_ENABLED=0 builds instead of the media fix silently doing nothing.
func TestSQLiteDriverPortable(t *testing.T) {
	path := filepath.Join(t.TempDir(), "smoke.db")
	db, err := sql.Open("sqlite", sqliteDSN(path, 1000))
	if err != nil {
		t.Fatalf("open: %v", err)
	}
	defer db.Close()

	if _, err := db.Exec("CREATE TABLE t (v TEXT)"); err != nil {
		t.Fatalf("create: %v", err)
	}
	if _, err := db.Exec("INSERT INTO t VALUES ('x')"); err != nil {
		t.Fatalf("insert: %v", err)
	}
	var got string
	if err := db.QueryRow("SELECT v FROM t").Scan(&got); err != nil {
		t.Fatalf("select: %v", err)
	}
	if got != "x" {
		t.Errorf("roundtrip = %q", got)
	}
	var journal string
	if err := db.QueryRow("PRAGMA journal_mode").Scan(&journal); err != nil {
		t.Fatalf("journal_mode: %v", err)
	}
	if journal != "wal" {
		t.Errorf("journal_mode = %q, want wal", journal)
	}
	var busy int
	if err := db.QueryRow("PRAGMA busy_timeout").Scan(&busy); err != nil {
		t.Fatalf("busy_timeout: %v", err)
	}
	if busy != 1000 {
		t.Errorf("busy_timeout = %d, want 1000", busy)
	}
}
