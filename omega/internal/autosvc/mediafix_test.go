package autosvc

import (
	"bytes"
	"context"
	"database/sql"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func createSessionDB(t *testing.T) string {
	t.Helper()
	path := filepath.Join(t.TempDir(), "crush.db")
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatalf("open db: %v", err)
	}
	defer db.Close()
	schema := []string{
		`CREATE TABLE sessions (id TEXT PRIMARY KEY, title TEXT, message_count INTEGER, created_at INTEGER)`,
		`CREATE TABLE messages (id TEXT PRIMARY KEY, session_id TEXT, role TEXT, parts TEXT, created_at INTEGER, updated_at INTEGER)`,
	}
	for _, stmt := range schema {
		if _, err := db.Exec(stmt); err != nil {
			t.Fatalf("create schema: %v", err)
		}
	}
	return path
}

func addSession(t *testing.T, db *sql.DB, id string) {
	t.Helper()
	if _, err := db.Exec("INSERT INTO sessions (id, title, message_count, created_at) VALUES (?, ?, 0, ?)", id, id, time.Now().Unix()); err != nil {
		t.Fatalf("insert session: %v", err)
	}
}

// mediaPayload builds a realistic base64 media blob: a genuine PNG signature
// followed by padding. The fixer validates the decoded signature, so tests must
// use payloads a real client would produce.
func mediaPayload(seed string) string {
	raw := append([]byte{0x89, 'P', 'N', 'G', 0x0D, 0x0A, 0x1A, 0x0A}, bytes.Repeat([]byte(seed), 400)...)
	return base64.StdEncoding.EncodeToString(raw)
}

func binaryParts(payload string) string {
	parts := []map[string]any{
		{"type": "text", "data": map[string]any{"text": "hello"}},
		{"type": "binary", "data": map[string]any{"MIMEType": "image/png", "Data": payload}},
	}
	raw, err := json.Marshal(parts)
	if err != nil {
		panic(err)
	}
	return string(raw)
}

func toolResultParts(payload string) string {
	parts := []map[string]any{
		{"type": "tool_result", "data": map[string]any{"data": payload}},
	}
	raw, err := json.Marshal(parts)
	if err != nil {
		panic(err)
	}
	return string(raw)
}

func addMessage(t *testing.T, db *sql.DB, id, sessionID, parts string, createdAt int64) {
	t.Helper()
	if _, err := db.Exec(
		"INSERT INTO messages (id, session_id, role, parts, created_at, updated_at) VALUES (?, ?, 'assistant', ?, ?, ?)",
		id, sessionID, parts, createdAt, createdAt,
	); err != nil {
		t.Fatalf("insert message: %v", err)
	}
}

func messageParts(t *testing.T, db *sql.DB, id string) string {
	t.Helper()
	var parts string
	if err := db.QueryRow("SELECT parts FROM messages WHERE id = ?", id).Scan(&parts); err != nil {
		t.Fatalf("read message: %v", err)
	}
	return parts
}

func TestFixSessionKeepsMostRecentImage(t *testing.T) {
	path := createSessionDB(t)
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatalf("open db: %v", err)
	}
	defer db.Close()

	addSession(t, db, "session-a")
	first := mediaPayload("A")
	second := mediaPayload("B")
	third := mediaPayload("C")
	addMessage(t, db, "m1", "session-a", binaryParts(first), 100)
	addMessage(t, db, "m2", "session-a", toolResultParts(second), 200)
	addMessage(t, db, "m3", "session-a", binaryParts(third), 300)

	updated, removed := fixSession(context.Background(), path, "session-a", 1)
	if updated != 2 {
		t.Errorf("updated = %d, want 2", updated)
	}
	if want := len(first) + len(second); removed != want {
		t.Errorf("removed = %d, want %d", removed, want)
	}

	if strings.Contains(messageParts(t, db, "m1"), first) {
		t.Error("m1 still carries its image")
	}
	if strings.Contains(messageParts(t, db, "m2"), second) {
		t.Error("m2 still carries its image")
	}
	if !strings.Contains(messageParts(t, db, "m3"), third) {
		t.Error("m3 lost the image that should be kept")
	}
}

func TestFixSessionLeavesNonMediaToolResultsAlone(t *testing.T) {
	path := createSessionDB(t)
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatalf("open db: %v", err)
	}
	defer db.Close()

	addSession(t, db, "session-text")
	// Looks like base64 ("AAAA..."), is long, and used to be mistaken for MP4
	// media; it is plain text and must never be blanked.
	text := "AAAA" + strings.Repeat("not an image ", 80)
	addMessage(t, db, "t1", "session-text", toolResultParts(text), 100)

	updated, removed := fixSession(context.Background(), path, "session-text", 0)
	if updated != 0 || removed != 0 {
		t.Errorf("non-media tool result was modified: updated=%d removed=%d", updated, removed)
	}
	if !strings.Contains(messageParts(t, db, "t1"), "not an image") {
		t.Error("tool result text was destroyed")
	}
}

func TestFixSessionKeepZeroStripsEveryImage(t *testing.T) {
	path := createSessionDB(t)
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatalf("open db: %v", err)
	}
	defer db.Close()

	addSession(t, db, "session-b")
	payload := mediaPayload("D")
	addMessage(t, db, "m1", "session-b", binaryParts(payload), 100)
	addMessage(t, db, "m2", "session-b", binaryParts(payload), 200)

	updated, removed := fixSession(context.Background(), path, "session-b", 0)
	if updated != 2 {
		t.Errorf("updated = %d, want 2", updated)
	}
	if removed != 2*len(payload) {
		t.Errorf("removed = %d, want %d", removed, 2*len(payload))
	}
	if strings.Contains(messageParts(t, db, "m2"), payload) {
		t.Error("m2 still carries its image")
	}
}

func TestPlanSessionImagesCountsMediaMessages(t *testing.T) {
	path := createSessionDB(t)
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatalf("open db: %v", err)
	}
	defer db.Close()

	addSession(t, db, "session-c")
	addMessage(t, db, "m1", "session-c", binaryParts(mediaPayload("E")), 100)
	addMessage(t, db, "m2", "session-c", binaryParts(mediaPayload("F")), 200)
	addMessage(t, db, "m3", "session-c", `[{"type":"text","data":{"text":"plain"}}]`, 300)

	plan, err := planSessionImages(context.Background(), db, "session-c")
	if err != nil {
		t.Fatalf("plan: %v", err)
	}
	if plan.mediaMessages != 2 {
		t.Errorf("mediaMessages = %d, want 2", plan.mediaMessages)
	}
	if len(plan.images) != 2 {
		t.Errorf("images = %d, want 2", len(plan.images))
	}
}

func TestPlanSessionImagesKeepsNonMediaBinaries(t *testing.T) {
	path := createSessionDB(t)
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatalf("open db: %v", err)
	}
	defer db.Close()

	addSession(t, db, "session-f")
	attachment := []map[string]any{
		{"type": "binary", "data": map[string]any{"Path": "notes.txt", "MIMEType": "text/plain", "Data": strings.Repeat("z", 800)}},
	}
	raw, err := json.Marshal(attachment)
	if err != nil {
		t.Fatalf("marshal: %v", err)
	}
	addMessage(t, db, "m1", "session-f", string(raw), 100)

	plan, err := planSessionImages(context.Background(), db, "session-f")
	if err != nil {
		t.Fatalf("plan: %v", err)
	}
	if len(plan.images) != 0 {
		t.Errorf("images = %d, want 0 for a text attachment", len(plan.images))
	}
}

func TestRunMediaFixStripsAndThenSkipsUnchangedSession(t *testing.T) {
	path := createSessionDB(t)
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatalf("open db: %v", err)
	}
	defer db.Close()

	addSession(t, db, "session-d")
	payload := mediaPayload("G")
	addMessage(t, db, "m1", "session-d", binaryParts(payload), 100)
	addMessage(t, db, "m2", "session-d", binaryParts(payload), 200)
	db.Close()

	crushDBCache.mu.Lock()
	crushDBCache.dbs = []string{path}
	crushDBCache.expires = time.Now().Add(time.Minute)
	crushDBCache.mu.Unlock()

	cfg := testConfig(t)
	cfg.MediaFix.Enabled = true
	cfg.MediaFix.Keep = 1
	cfg.MediaFix.Threshold = 2
	service := newTestService(t, cfg, discardLogger())

	fixed, err := service.RunMediaFix(context.Background(), cfg.MediaFix)
	if err != nil {
		t.Fatalf("media fix: %v", err)
	}
	if fixed != 1 {
		t.Fatalf("fixed = %d, want 1", fixed)
	}

	key := path + "\x00session-d"
	if _, ok := sessionScans.get(key); !ok {
		t.Error("session scan state was not recorded")
	}

	fixed, err = service.RunMediaFix(context.Background(), cfg.MediaFix)
	if err != nil {
		t.Fatalf("second media fix: %v", err)
	}
	if fixed != 0 {
		t.Errorf("second run fixed = %d, want 0", fixed)
	}
}

func TestRunMediaFixSkipsOversizedDatabase(t *testing.T) {
	path := createSessionDB(t)
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatalf("open db: %v", err)
	}
	defer db.Close()

	addSession(t, db, "session-e")
	payload := mediaPayload("H")
	addMessage(t, db, "m1", "session-e", binaryParts(payload), 100)
	addMessage(t, db, "m2", "session-e", binaryParts(payload), 200)
	db.Close()

	crushDBCache.mu.Lock()
	crushDBCache.dbs = []string{path}
	crushDBCache.expires = time.Now().Add(time.Minute)
	crushDBCache.mu.Unlock()

	cfg := testConfig(t)
	cfg.MediaFix.Enabled = true
	cfg.MediaFix.Keep = 1
	cfg.MediaFix.Threshold = 2
	cfg.MediaFix.MaxDBBytes = 1
	service := newTestService(t, cfg, discardLogger())

	fixed, err := service.RunMediaFix(context.Background(), cfg.MediaFix)
	if err != nil {
		t.Fatalf("media fix: %v", err)
	}
	if fixed != 0 {
		t.Fatalf("fixed = %d, want 0 for oversized database", fixed)
	}
}

// A sweep must prove the strip landed: if the blobs are still on disk the run
// reports failure instead of "ok".
func TestApplySessionPlanVerifiesStrip(t *testing.T) {
	path := createSessionDB(t)
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()

	addSession(t, db, "session-a")
	first := mediaPayload("A")
	second := mediaPayload("B")
	addMessage(t, db, "m1", "session-a", binaryParts(first), 100)
	addMessage(t, db, "m2", "session-a", binaryParts(second), 200)

	plan, err := planSessionImages(context.Background(), db, "session-a")
	if err != nil {
		t.Fatal(err)
	}
	if len(plan.images) != 2 {
		t.Fatalf("plan found %d images, want 2", len(plan.images))
	}
	updated, removed, err := applySessionPlan(context.Background(), db, plan, 1)
	if err != nil {
		t.Fatalf("apply: %v", err)
	}
	if updated != 1 || removed == 0 {
		t.Errorf("updated = %d removed = %d, want 1/>0", updated, removed)
	}
	left, err := countMediaBlobs(context.Background(), db, "session-a")
	if err != nil {
		t.Fatal(err)
	}
	if left != 1 {
		t.Errorf("kept blobs = %d, want 1", left)
	}
	if strings.Contains(messageParts(t, db, "m1"), first) {
		t.Error("m1 still carries its image")
	}
	if !strings.Contains(messageParts(t, db, "m2"), second) {
		t.Error("m2 lost the image that should be kept")
	}
}

func TestSanitizeSessionControlsStripsNUL(t *testing.T) {
	path := createSessionDB(t)
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()

	addSession(t, db, "session-a")
	// A NUL hole and a bell control byte, JSON-escaped exactly the way the
	// Go encoder writes them.
	poisoned := `[{"type":"text","data":{"text":"before\u0000after"}},{"type":"text","data":{"text":"bell\u0007here"}}]`
	addMessage(t, db, "m1", "session-a", poisoned, 100)
	addMessage(t, db, "m2", "session-a", `[{"type":"text","data":{"text":"clean\ttext\nwith\tlegal\tcontrols"}}]`, 200)

	service := &Service{logger: discardLogger()}
	updated := service.sanitizeSessionControls(context.Background(), db, path, 0)
	if updated != 1 {
		t.Fatalf("updated = %d, want 1", updated)
	}
	got := messageParts(t, db, "m1")
	if strings.Contains(got, `\u0000`) || strings.Contains(got, `\u0007`) {
		t.Errorf("control escapes survived: %s", got)
	}
	if !strings.Contains(got, "beforeafter") || !strings.Contains(got, "bellhere") {
		t.Errorf("surrounding text was lost: %s", got)
	}
	clean := messageParts(t, db, "m2")
	if clean != `[{"type":"text","data":{"text":"clean\ttext\nwith\tlegal\tcontrols"}}]` {
		t.Errorf("a clean message was rewritten: %s", clean)
	}
}

func TestStripControlCharacters(t *testing.T) {
	if got := stripControlCharacters("keep\ttab\nand\r\nnewlines"); got != "keep\ttab\nand\r\nnewlines" {
		t.Errorf("legal whitespace changed: %q", got)
	}
	if got := stripControlCharacters("abc"); got != "abc" {
		t.Errorf("NUL and DEL survived: %q", got)
	}
	if got := stripControlCharacters("plain text"); got != "plain text" {
		t.Errorf("clean text changed: %q", got)
	}
}

// The sweep must clean every string of a message part, not only a known key
// list: a DEL byte in metadata or an input payload is as poisonous as one in
// the text.
func TestSanitizeSessionControlsCleansEveryField(t *testing.T) {
	path := createSessionDB(t)
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()

	addSession(t, db, "session-a")
	poisoned := `[{"type":"tool_result","data":{"text":"clean","metadata":{"tool":"xy"},"input":"ab"}}]`
	addMessage(t, db, "m1", "session-a", poisoned, 100)

	service := &Service{logger: discardLogger()}
	if updated := service.sanitizeSessionControls(context.Background(), db, path, 0); updated != 1 {
		t.Fatalf("updated = %d, want 1", updated)
	}
	got := messageParts(t, db, "m1")
	if strings.Contains(got, ``) {
		t.Errorf("DEL bytes survived in a non-text field: %s", got)
	}
	if !strings.Contains(got, "clean") || !strings.Contains(got, `"tool":"xy"`) {
		t.Errorf("payloads were mangled: %s", got)
	}
}

// A deep control-byte backlog must drain over sweeps, not in one: the cap
// bounds how many messages a single sweep touches, and each sweep resumes
// because a cleaned message no longer matches the scan predicate. Reading the
// whole backlog at once is what pushed the daemon past its memory cap.
func TestSanitizeSessionControlsDrainsBacklogAcrossSweeps(t *testing.T) {
	path := createSessionDB(t)
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()

	addSession(t, db, "session-a")
	const backlog = 5
	for i := 0; i < backlog; i++ {
		addMessage(t, db, fmt.Sprintf("m%d", i), "session-a",
			`[{"type":"text","data":{"text":"before`+`\u0000`+`after"}}]`, int64(100+i))
	}

	service := &Service{logger: discardLogger()}
	cleaned := 0
	for sweep := 0; sweep < backlog+1 && cleaned < backlog; sweep++ {
		cleaned += service.sanitizeSessionControls(context.Background(), db, path, 2)
	}
	if cleaned != backlog {
		t.Fatalf("cleaned = %d, want the whole backlog of %d", cleaned, backlog)
	}
	for i := 0; i < backlog; i++ {
		if got := messageParts(t, db, fmt.Sprintf("m%d", i)); strings.Contains(got, `\u0000`) {
			t.Errorf("message m%d still poisoned: %s", i, got)
		}
	}
}
