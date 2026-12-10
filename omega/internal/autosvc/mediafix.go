package autosvc

import (
	"bytes"
	"context"
	"database/sql"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	_ "modernc.org/sqlite"
)

// sqliteDSN builds the DSN for the pure-Go SQLite driver (modernc.org/sqlite):
// WAL journaling plus a busy timeout so a concurrent Crush write makes the
// fixer wait instead of failing. The driver is CGO-free on purpose, so the
// binary cross-compiles and runs on Linux, macOS and Windows without a C
// toolchain.
func sqliteDSN(path string, busyTimeoutMs int) string {
	// A URI contains the path, so ?, # and % inside a file name would truncate
	// or corrupt it; escape them before building the DSN.
	escaped := strings.NewReplacer("%", "%25", "?", "%3F", "#", "%23").Replace(path)
	return "file:" + escaped + "?_pragma=busy_timeout(" + strconv.Itoa(busyTimeoutMs) + ")&_pragma=journal_mode(WAL)"
}

// MediaFixConfig controls the session media-fixer that prevents 422
// "content safety screening" errors from NVIDIA NIM by stripping base64
// images from Crush session history before they accumulate past the threshold.
type MediaFixConfig struct {
	Enabled    bool
	Keep       int           // images to keep per session (most recent)
	Threshold  int           // strip when a session has this many images
	Interval   time.Duration // poll interval for the daemon ticker
	DBRoots    []string      // extra directories to search for crush.db
	MaxDBBytes int64         // skip databases larger than this (0 = no limit)
	// MaxControlRowsPerSweep caps how many messages one control-byte sweep
	// cleans per database. A cleaned message stops matching the scan
	// predicate, so the backlog drains over successive sweeps while memory
	// stays flat (0 = the built-in default).
	MaxControlRowsPerSweep int
	// SanitizeControls strips NUL and other C0 control bytes from message
	// parts: one such byte makes the provider reject the entire request with
	// 422 "input rejected by content safety screening", which kills every
	// later turn of the session.
	SanitizeControls bool
}

func defaultMediaFixConfig() MediaFixConfig {
	return MediaFixConfig{
		Enabled:   true,
		Keep:      1,
		Threshold: 2, // strip when a session has 2+ images in history (422 triggers ~10-15)
		Interval:  60 * time.Second,
		// Skip databases larger than this (0 = no limit). Set to 256 MiB to
		// bound sweep cost while still allowing normal-sized databases.
		MaxDBBytes: 268435456,
		// The control-byte scan holds one message in memory at a time; the cap
		// is what stops a database with tens of thousands of poisoned messages
		// from being scanned (and rewritten) inside a single sweep.
		MaxControlRowsPerSweep: defaultControlRowsPerSweep,
	}
}

// imageRef identifies one base64 media blob inside a message parts array.
type imageRef struct {
	partIndex int
	kind      string // "tool_result" | "tool_result_nested" | "binary"
	size      int
}

func mediaTypePrefix(mime string) bool {
	return strings.HasPrefix(mime, "image/") || strings.HasPrefix(mime, "audio/") || strings.HasPrefix(mime, "video/")
}

// stripMediaFromParts removes base64 media from a JSON parts array, keeping
// only the most recent `keep` images per message. Returns the modified JSON,
// bytes removed, and whether any media was present.
func stripMediaFromParts(partsJSON string, keep int) (string, int, bool) {
	var parts []map[string]any
	if err := json.Unmarshal([]byte(partsJSON), &parts); err != nil {
		return partsJSON, 0, false
	}

	var refs []imageRef
	for idx, part := range parts {
		ptype, _ := part["type"].(string)
		data, _ := part["data"].(map[string]any)
		if data == nil {
			continue
		}

		switch ptype {
		case "tool_result":
			if inner, ok := data["data"].(string); ok && len(inner) > 500 && isBase64Media(inner) {
				refs = append(refs, imageRef{partIndex: idx, kind: "tool_result", size: len(inner)})
			} else if innerMap, ok := data["data"].(map[string]any); ok {
				if b64, ok := innerMap["Data"].(string); ok && len(b64) > 500 && isBase64Media(b64) {
					refs = append(refs, imageRef{partIndex: idx, kind: "tool_result_nested", size: len(b64)})
				}
			}
		case "binary":
			mime, _ := data["MIMEType"].(string)
			b64, _ := data["Data"].(string)
			if mediaTypePrefix(mime) && len(b64) > 500 {
				refs = append(refs, imageRef{partIndex: idx, kind: "binary", size: len(b64)})
			}
		}
	}

	hadMedia := len(refs) > 0
	var toStrip []imageRef
	if keep >= 0 && len(refs) > keep {
		toStrip = refs[:len(refs)-keep]
	} else {
		return partsJSON, 0, hadMedia
	}

	removed := 0
	for _, ref := range toStrip {
		data, _ := parts[ref.partIndex]["data"].(map[string]any)
		if data == nil {
			continue
		}
		switch ref.kind {
		case "tool_result":
			data["data"] = ""
		case "tool_result_nested":
			if inner, ok := data["data"].(map[string]any); ok {
				inner["Data"] = ""
			}
		case "binary":
			data["Data"] = ""
		}
		removed += ref.size
	}

	out, err := json.Marshal(parts)
	if err != nil {
		return partsJSON, 0, hadMedia
	}
	return string(out), removed, hadMedia
}

// isBase64Media reports whether a string is a base64-encoded image, audio or
// video payload. The first bytes must decode to a known container signature, so
// a long non-media blob (a text tool result, a generic "AAAA..." string, a log
// dump) is never mistaken for media and blanked.
func isBase64Media(s string) bool {
	head := s
	if len(head) > 8192 {
		head = head[:8192]
	}
	var compact strings.Builder
	compact.Grow(len(head))
	for _, r := range head {
		if r == '\n' || r == '\r' || r == ' ' || r == '\t' {
			continue
		}
		compact.WriteRune(r)
	}
	trimmed := strings.TrimRight(compact.String(), "=")
	decoded, err := base64.RawStdEncoding.DecodeString(trimmed)
	if err != nil || len(decoded) < 12 {
		return false
	}
	switch {
	case bytes.HasPrefix(decoded, []byte{0x89, 'P', 'N', 'G'}): // PNG
		return true
	case bytes.HasPrefix(decoded, []byte{0xFF, 0xD8, 0xFF}): // JPEG
		return true
	case bytes.HasPrefix(decoded, []byte("GIF8")): // GIF
		return true
	case bytes.HasPrefix(decoded, []byte("RIFF")) && (string(decoded[8:12]) == "WAVE" || string(decoded[8:12]) == "WEBP"):
		return true
	case string(decoded[4:8]) == "ftyp": // MP4/MOV
		return true
	case bytes.HasPrefix(decoded, []byte{0x1A, 0x45, 0xDF, 0xA3}): // WebM
		return true
	}
	return false
}

// mediaSlot locates one base64 media blob inside a message parts array.
type mediaSlot struct {
	partIndex int
	kind      string // "tool_result" | "tool_result_nested" | "binary"
	size      int
}

// plannedImage ties a media blob to the message that contains it.
type plannedImage struct {
	msgID string
	slot  mediaSlot
}

// sessionPlan describes every media blob of one session, in message order. It
// stores locations only, never payloads, so its memory cost does not depend on
// the size of the images.
type sessionPlan struct {
	images        []plannedImage
	mediaMessages int
	// sessionID is the session the plan covers, used by the post-write
	// verification pass.
	sessionID string
}

// mediaCandidatePredicate matches messages that may carry base64 media. It
// follows the same structure the detection uses, so ordinary text that
// happens to mention a base64 prefix is not pulled into the scan.
// MP4/MOV begin with a four-byte box size (0x00000018...), so their base64
// starts "AAAA"; WebM starts with the EBML magic (0x1A45DFA3 -> "GkXf").
// These prefixes are deliberately loose pre-filters: every row they match is
// checked by isBase64Media before anything is blanked.
const mediaCandidatePredicate = `(parts LIKE '%"MIMEType":"image/%' OR parts LIKE '%"MIMEType":"audio/%' OR parts LIKE '%"MIMEType":"video/%' OR parts LIKE '%"data":"iVBOR%' OR parts LIKE '%"data":"/9j/%' OR parts LIKE '%"data":"R0lGOD%' OR parts LIKE '%"data":"UklGR%' OR parts LIKE '%"data":"AAAA%' OR parts LIKE '%"data":"GkXf%' OR parts LIKE '%"Data":"iVBOR%' OR parts LIKE '%"Data":"/9j/%' OR parts LIKE '%"Data":"R0lGOD%' OR parts LIKE '%"Data":"UklGR%' OR parts LIKE '%"Data":"AAAA%' OR parts LIKE '%"Data":"GkXf%')`

// findMediaSlots returns the media blobs inside one message parts array.
func findMediaSlots(partsJSON string) []mediaSlot {
	var parts []map[string]any
	if err := json.Unmarshal([]byte(partsJSON), &parts); err != nil {
		return nil
	}
	var slots []mediaSlot
	for idx, part := range parts {
		ptype, _ := part["type"].(string)
		data, _ := part["data"].(map[string]any)
		if data == nil {
			continue
		}
		switch ptype {
		case "tool_result":
			if inner, ok := data["data"].(string); ok && len(inner) > 500 && isBase64Media(inner) {
				slots = append(slots, mediaSlot{partIndex: idx, kind: "tool_result", size: len(inner)})
			} else if innerMap, ok := data["data"].(map[string]any); ok {
				// The nested payload must prove it is media before it is
				// blanked: a long text tool result (a log dump, a stack trace)
				// is payload the operator wants kept, and a size check alone
				// would destroy it.
				if b64, ok := innerMap["Data"].(string); ok && len(b64) > 500 && isBase64Media(b64) {
					slots = append(slots, mediaSlot{partIndex: idx, kind: "tool_result_nested", size: len(b64)})
				}
			}
		case "binary":
			mime, _ := data["MIMEType"].(string)
			b64, _ := data["Data"].(string)
			if mediaTypePrefix(mime) && len(b64) > 500 {
				slots = append(slots, mediaSlot{partIndex: idx, kind: "binary", size: len(b64)})
			}
		}
	}
	return slots
}

// planSessionImages streams the messages of one session and records where the
// media blobs live. Only one message is held in memory at a time, so the peak
// memory is bound by the largest single message, not by the session size.
func planSessionImages(ctx context.Context, db *sql.DB, sessionID string) (sessionPlan, error) {
	plan := sessionPlan{sessionID: sessionID}
	rows, err := db.QueryContext(ctx,
		"SELECT id, parts FROM messages WHERE session_id = ? AND "+mediaCandidatePredicate+
			" ORDER BY created_at ASC, id ASC", sessionID)
	if err != nil {
		return plan, err
	}
	defer rows.Close()
	for rows.Next() {
		var id string
		var parts string
		if err := rows.Scan(&id, &parts); err != nil {
			continue
		}
		slots := findMediaSlots(parts)
		parts = ""
		if len(slots) == 0 {
			continue
		}
		plan.mediaMessages++
		for _, slot := range slots {
			plan.images = append(plan.images, plannedImage{msgID: id, slot: slot})
		}
	}
	return plan, rows.Err()
}

// applySessionPlan blanks every media blob except the most recent `keep` ones.
// Messages are read and rewritten one at a time.
func applySessionPlan(ctx context.Context, db *sql.DB, plan sessionPlan, keep int) (int, int, error) {
	if len(plan.images) == 0 {
		return 0, 0, nil
	}
	toStrip := plan.images
	switch {
	case keep == 0:
	case len(plan.images) > keep:
		toStrip = plan.images[:len(plan.images)-keep]
	default:
		return 0, 0, nil // keep >= len(plan.images): nothing to strip
	}

	type messageWork struct {
		id    string
		slots []mediaSlot
		// rawParts is the exact JSON the row held when it was read; the UPDATE
		// uses it as a compare-and-swap guard so a live session that writes between
		// the read and the write is never reverted.
		rawParts string
	}
	work := make([]messageWork, 0, len(toStrip))
	index := make(map[string]int, len(toStrip))
	for _, image := range toStrip {
		if at, ok := index[image.msgID]; ok {
			work[at].slots = append(work[at].slots, image.slot)
			continue
		}
		index[image.msgID] = len(work)
		work = append(work, messageWork{id: image.msgID, slots: []mediaSlot{image.slot}})
	}

	updated, removed := 0, 0
	skipped := 0
	for _, item := range work {
		var partsJSON string
		if err := db.QueryRowContext(ctx, "SELECT parts FROM messages WHERE id = ?", item.id).Scan(&partsJSON); err != nil {
			return updated, removed, err
		}
		item.rawParts = partsJSON
		var parts []map[string]any
		if err := json.Unmarshal([]byte(partsJSON), &parts); err != nil {
			continue
		}
		changed := false
		for _, slot := range item.slots {
			if slot.partIndex >= len(parts) {
				continue
			}
			data, _ := parts[slot.partIndex]["data"].(map[string]any)
			if data == nil {
				continue
			}
			switch slot.kind {
			case "tool_result":
				if value, ok := data["data"].(string); ok && value != "" {
					data["data"] = ""
					changed = true
					removed += len(value)
				}
			case "tool_result_nested":
				if inner, ok := data["data"].(map[string]any); ok {
					if value, ok := inner["Data"].(string); ok && value != "" {
						inner["Data"] = ""
						changed = true
						removed += len(value)
					}
				}
			case "binary":
				if value, ok := data["Data"].(string); ok && value != "" {
					data["Data"] = ""
					changed = true
					removed += len(value)
				}
			}
		}
		if !changed {
			continue
		}
		out, err := json.Marshal(parts)
		if err != nil {
			continue
		}
		// Compare-and-swap: only the process that last wrote the message may
		// rewrite it. A session streaming an assistant message between the
		// SELECT above and this UPDATE keeps its content instead of being
		// silently reverted.
		result, err := db.ExecContext(ctx, "UPDATE messages SET parts = ? WHERE id = ? AND parts = ?",
			string(out), item.id, item.rawParts)
		if err != nil {
			return updated, removed, err
		}
		rows, _ := result.RowsAffected()
		if rows == 0 {
			// The message changed underneath us (the session is live); leave it
			// to the next sweep instead of losing the newer content.
			skipped++
			continue
		}
		updated++
	}
	if updated > 0 || skipped > 0 {
		// Verify the strip actually landed: a sweep that claims success while
		// the blobs are still on disk is the failure mode that made the
		// earlier tool look healthy.
		left, err := countMediaBlobs(ctx, db, plan.sessionID)
		if err != nil {
			return updated, removed, err
		}
		if left > thresholdKept {
			return updated, removed, fmt.Errorf("session %s still carries %d media blobs after the fix", plan.sessionID, left)
		}
	}
	return updated, removed, nil
}

// thresholdKept is how many blobs a swept session may still keep (the most
// recent ones), matching the fixer's keep policy.
const thresholdKept = 1

// fixSession strips base64 media from messages in one session. It keeps only
// the most recent `keep` images ACROSS THE ENTIRE SESSION (by message order),
// stripping all older images. Messages are streamed one at a time, so memory
// stays bounded by the largest single message. Returns messages updated and
// bytes removed.
func fixSession(ctx context.Context, dbPath, sessionID string, keep int) (int, int) {
	db, err := sql.Open("sqlite", sqliteDSN(dbPath, 10000))
	if err != nil {
		return 0, 0
	}
	defer db.Close()

	plan, err := planSessionImages(ctx, db, sessionID)
	if err != nil {
		return 0, 0
	}
	updated, removed, err := applySessionPlan(ctx, db, plan, keep)
	if err != nil {
		return updated, removed
	}
	return updated, removed
}

// findCrushDBs returns all crush.db files: the well-known locations (the
// daemon's own data directory and every client's project tree), any explicitly
// configured roots, and — under a hard time budget — the home directory itself.
//
// The home walk rotates one top-level entry per call instead of always starting
// at the same place: a full-home directory is far too many stat calls for a
// 60-second ticker, and always starting at the same entry would leave the tail
// of the tree permanently unvisited. Rotating covers everything over a few
// sweeps while any single sweep stays bounded.
func findCrushDBs(extraRoots []string) ([]string, error) {
	seen := make(map[string]struct{})
	var dbs []string
	var firstErr error

	add := func(p string) {
		if _, ok := seen[p]; ok {
			return
		}
		st, err := os.Stat(p)
		if err != nil {
			if firstErr == nil {
				firstErr = err
			}
			return
		}
		if st.IsDir() || !strings.HasSuffix(p, "crush.db") {
			return
		}
		seen[p] = struct{}{}
		dbs = append(dbs, p)
	}

	home, _ := os.UserHomeDir()
	if home == "" {
		home = os.Getenv("HOME")
	}

	// Well-known locations cost a handful of stats, so they are always checked.
	addWellKnownDBs(add, home, extraRoots)

	budget := time.Now().Add(crushDBWalkBudget)
	for _, root := range extraRoots {
		if root == "" || root == home {
			continue
		}
		walkForDBs(root, home, budget, add)
	}
	if home != "" {
		walkHomeRotating(home, budget, add)
	}

	sort.Strings(dbs)
	return dbs, firstErr
}

// crushDBWalkBudget bounds one discovery walk. A walk that runs out of budget
// returns what it has found; the rotation advances the starting point so the
// unvisited part is covered by a later sweep.
const crushDBWalkBudget = 10 * time.Second

// crushDBWalkDepth caps how deep below home the discovery walk descends.
const crushDBWalkDepth = 6

// crushDBWalkRotation advances the home walk's starting entry by one per call.
var crushDBWalkRotation atomic.Int64

// skipDirs are directories the discovery walk never enters: version control,
// dependency, build and cache trees hold no session databases.
var skipDirs = map[string]bool{
	".git": true, "node_modules": true, ".cache": true,
	"__pycache__": true, ".npm": true, ".cargo": true,
	".rustup": true, ".volta": true, "target": true,
	"build": true, "dist": true, ".next": true,
}

// addWellKnownDBs checks the crush database locations that need no walk: the
// daemon's own data directory, the XDG data and state directories, and the
// .crush directory directly under each configured root.
func addWellKnownDBs(add func(string), home string, extraRoots []string) {
	if home != "" {
		add(filepath.Join(home, ".crush", "crush.db"))
	}
	for _, base := range []string{os.Getenv("XDG_DATA_HOME"), os.Getenv("XDG_STATE_HOME")} {
		if base != "" {
			add(filepath.Join(base, "crush", "crush.db"))
		}
	}
	for _, root := range extraRoots {
		if root == "" {
			continue
		}
		add(filepath.Join(root, "crush.db"))
		add(filepath.Join(root, ".crush", "crush.db"))
	}
}

// walkHomeRotating walks the home directory starting from a rotating top-level
// entry, so consecutive sweeps together cover the whole tree.
func walkHomeRotating(home string, deadline time.Time, add func(string)) {
	entries, err := os.ReadDir(home)
	if err != nil {
		return
	}
	if len(entries) == 0 {
		return
	}
	start := int(crushDBWalkRotation.Add(1)-1) % len(entries)
	for i := range len(entries) {
		if time.Now().After(deadline) {
			return
		}
		entry := entries[(start+i)%len(entries)]
		if skipDirs[entry.Name()] {
			continue
		}
		walkForDBs(filepath.Join(home, entry.Name()), home, deadline, add)
	}
}

// walkForDBs descends one directory tree collecting crush.db files. The depth
// limit is counted relative to home (an extra root is walked in full, so a
// configured root is trusted the way the operator wrote it).
func walkForDBs(root, home string, deadline time.Time, add func(string)) {
	base := root
	if home != "" && strings.HasPrefix(root, home) {
		base = home
	}
	_ = filepath.WalkDir(root, func(path string, d fs.DirEntry, err error) error {
		if err != nil {
			return nil
		}
		if d.IsDir() {
			if skipDirs[d.Name()] {
				return filepath.SkipDir
			}
			if strings.Count(strings.TrimPrefix(path, base), string(os.PathSeparator)) > crushDBWalkDepth {
				return filepath.SkipDir
			}
			return nil
		}
		if time.Now().After(deadline) {
			return filepath.SkipAll
		}
		if d.Name() == "crush.db" {
			add(path)
		}
		return nil
	})
}

// sessionInfo describes one Crush session.
type sessionInfo struct {
	ID    string
	Title string
	Count int
}

func listSessions(ctx context.Context, db *sql.DB) ([]sessionInfo, error) {
	// Include subagent sessions ($$) too — they also accumulate images.
	rows, err := db.QueryContext(ctx, "SELECT id, title, message_count FROM sessions ORDER BY created_at DESC")
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	var sessions []sessionInfo
	for rows.Next() {
		var s sessionInfo
		if err := rows.Scan(&s.ID, &s.Title, &s.Count); err == nil {
			sessions = append(sessions, s)
		}
	}
	return sessions, rows.Err()
}

// sessionScanState records the size of a session the last time it was
// scanned, so sessions without new messages are skipped on later cycles.
type sessionScanState struct {
	messages int64
	maxRowID int64
}

// sessionScanCache remembers the last scan state of every session. The
// insertion order of the keys lets the oldest entry be evicted on its own;
// dropping the whole map instead forced every session of every database to be
// re-planned in one sweep.
type sessionScanCache struct {
	mu      sync.Mutex
	entries map[string]sessionScanState
	order   []string
}

const maxSessionScanEntries = 20000

// sessionScanEvictBatch is how many of the oldest entries leave the cache when
// it is full, so the eviction cost stays proportional to the eviction need.
const sessionScanEvictBatch = maxSessionScanEntries / 8

var sessionScans = &sessionScanCache{entries: map[string]sessionScanState{}}

func (c *sessionScanCache) get(key string) (sessionScanState, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	state, ok := c.entries[key]
	return state, ok
}

func (c *sessionScanCache) set(key string, state sessionScanState) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if _, seen := c.entries[key]; seen {
		c.entries[key] = state
		return
	}
	if len(c.entries) >= maxSessionScanEntries {
		// Evict a small batch of the oldest entries instead of clearing the
		// cache: a full reset re-plans every session in the same sweep.
		for i := 0; i < sessionScanEvictBatch && len(c.order) > 0; i++ {
			oldest := c.order[0]
			c.order = c.order[1:]
			delete(c.entries, oldest)
		}
	}
	c.entries[key] = state
	c.order = append(c.order, key)
}

// sessionState returns the message count and the highest row id of a session.
// Both come from the session index, so no message payload is read.
func sessionState(ctx context.Context, db *sql.DB, sessionID string) (sessionScanState, error) {
	var state sessionScanState
	err := db.QueryRowContext(ctx, "SELECT COUNT(*), COALESCE(MAX(rowid), 0) FROM messages WHERE session_id = ?", sessionID).
		Scan(&state.messages, &state.maxRowID)
	return state, err
}

// sessionLabel shortens a session id for log output.
func sessionLabel(id string) string {
	if len(id) <= 8 {
		return id
	}
	return id[:8]
}

// discoveryCache caches the list of crush.db files so we don't walk the
// entire home directory on every fix cycle. Refreshed on the ticker interval.
// Results merge across refreshes: the home walk is budgeted and rotating, so
// one sweep may not reach every directory, and a database that was found once
// stays found until it disappears from disk.
type discoveryCache struct {
	mu      sync.RWMutex
	dbs     []string
	roots   string
	expires time.Time
}

var crushDBCache = &discoveryCache{}

func (c *discoveryCache) get(extraRoots []string) ([]string, error) {
	rootsKey := strings.Join(extraRoots, "\x00")
	c.mu.RLock()
	if time.Now().Before(c.expires) && len(c.dbs) > 0 && c.roots == rootsKey {
		dbs := append([]string{}, c.dbs...)
		c.mu.RUnlock()
		return dbs, nil
	}
	c.mu.RUnlock()

	c.mu.Lock()
	defer c.mu.Unlock()
	// Double-check after acquiring write lock
	if time.Now().Before(c.expires) && len(c.dbs) > 0 && c.roots == rootsKey {
		dbs := append([]string{}, c.dbs...)
		return dbs, nil
	}
	found, err := findCrushDBs(extraRoots)
	if err != nil {
		return nil, err
	}
	c.dbs = mergeKnownDBs(c.dbs, found)
	c.roots = rootsKey
	c.expires = time.Now().Add(60 * time.Second) // refresh every 60s
	dbs := append([]string{}, c.dbs...)
	return dbs, nil
}

// mergeKnownDBs unions the previous list with the freshly found one, dropping
// entries that no longer exist on disk. The stat is one call per known path,
// far cheaper than re-walking the home directory every cycle.
func mergeKnownDBs(previous, found []string) []string {
	seen := make(map[string]struct{}, len(previous)+len(found))
	merged := make([]string, 0, len(previous)+len(found))
	for _, list := range [][]string{previous, found} {
		for _, path := range list {
			if _, ok := seen[path]; ok {
				continue
			}
			seen[path] = struct{}{}
			if _, err := os.Stat(path); err != nil {
				continue // deleted since the last sweep
			}
			merged = append(merged, path)
		}
	}
	sort.Strings(merged)
	return merged
}

// sessionTotalBytes returns the total size of all message parts in a session.
// Kept for potential future use; not called in the current fix cycle.
func sessionTotalBytes(dbPath, sessionID string) int64 {
	db, err := sql.Open("sqlite", sqliteDSN(dbPath, 5000))
	if err != nil {
		return 0
	}
	defer db.Close()
	var total int64
	err = db.QueryRow("SELECT COALESCE(SUM(LENGTH(parts)),0) FROM messages WHERE session_id = ?", sessionID).Scan(&total)
	if err != nil {
		return 0
	}
	return total
}

// trimSessionToSize deletes oldest messages (oldest created_at first) until
// the session's total parts size is under maxBytes. Kept for potential future
// use; not called in the current fix cycle because compaction (Summarize)
// handles large text history once --context-window is set on all models.
func trimSessionToSize(dbPath, sessionID string, maxBytes int64) (int, int64) {
	total := sessionTotalBytes(dbPath, sessionID)
	if total <= maxBytes {
		return 0, 0
	}

	db, err := sql.Open("sqlite", sqliteDSN(dbPath, 10000))
	if err != nil {
		return 0, 0
	}
	defer db.Close()

	// Delete oldest messages in batches of 50 until under the limit.
	const batchSize = 50
	deleted, freed := 0, int64(0)
	for total > maxBytes {
		rows, err := db.Query("SELECT id, LENGTH(parts) FROM messages WHERE session_id = ? ORDER BY created_at ASC LIMIT ?", sessionID, batchSize)
		if err != nil {
			return deleted, freed
		}
		var ids []string
		var sizes []int64
		for rows.Next() {
			var id string
			var sz int64
			if err := rows.Scan(&id, &sz); err == nil {
				ids = append(ids, id)
				sizes = append(sizes, sz)
			}
		}
		rows.Close()
		if len(ids) == 0 {
			break
		}
		for i, id := range ids {
			if total <= maxBytes {
				break
			}
			if _, err := db.Exec("DELETE FROM messages WHERE id = ?", id); err == nil {
				deleted++
				freed += sizes[i]
				total -= sizes[i]
			}
		}
		if len(ids) < batchSize {
			break
		}
	}
	return deleted, freed
}

// RunMediaFix scans all crush DBs and strips base64 media from sessions that
// have at least cfg.Threshold images in history, keeping the most recent
// cfg.Keep images per session. It logs and returns the number of sessions fixed.
// A sweep that finds another one already running returns immediately: one
// sweep at a time is all a session database can take.
func (s *Service) RunMediaFix(ctx context.Context, cfg MediaFixConfig) (int, error) {
	if !cfg.Enabled {
		return 0, nil
	}
	if !s.AcquireMediaFix() {
		return 0, nil
	}
	defer s.ReleaseMediaFix()
	return s.runMediaFix(ctx, cfg)
}

// AcquireMediaFix claims the single-sweep slot and reports whether the caller
// now owns it. The owner releases it with ReleaseMediaFix when its sweep ends.
// A caller that did not get the slot must leave both the slot and any lock it
// never released alone: unlocking a lock another holder took, or unlocking it
// twice, is how a daemon ends up running without its lock.
func (s *Service) AcquireMediaFix() bool {
	return s.mediaFixMu.TryLock()
}

// ReleaseMediaFix frees the single-sweep slot.
func (s *Service) ReleaseMediaFix() {
	s.mediaFixMu.Unlock()
}

// runMediaFix performs one sweep. The caller owns the sweep slot for the whole
// call.
func (s *Service) runMediaFix(ctx context.Context, cfg MediaFixConfig) (int, error) {
	dbs, err := crushDBCache.get(cfg.DBRoots)
	if err != nil {
		return 0, fmt.Errorf("discover crush DBs: %w", err)
	}

	fixed := 0
	for _, dbPath := range dbs {
		select {
		case <-ctx.Done():
			return fixed, ctx.Err()
		default:
		}
		if cfg.MaxDBBytes > 0 {
			info, statErr := os.Stat(dbPath)
			if statErr == nil && info.Size() > cfg.MaxDBBytes {
				s.logger.Warn("media-fix skipped oversized database",
					"db", dbPath,
					"size_bytes", info.Size(),
					"max_bytes", cfg.MaxDBBytes,
				)
				continue
			}
		}
		db, err := sql.Open("sqlite", sqliteDSN(dbPath, 10000))
		if err != nil {
			continue
		}
		sessions, err := listSessions(ctx, db)
		if err != nil {
			db.Close()
			continue
		}
		for _, sess := range sessions {
			select {
			case <-ctx.Done():
				db.Close()
				return fixed, ctx.Err()
			default:
			}
			state, stateErr := sessionState(ctx, db, sess.ID)
			if stateErr != nil {
				continue
			}
			key := dbPath + "\x00" + sess.ID
			if cached, ok := sessionScans.get(key); ok && cached == state {
				continue
			}
			plan, planErr := planSessionImages(ctx, db, sess.ID)
			if planErr != nil {
				continue
			}
			if len(plan.images) < cfg.Threshold {
				sessionScans.set(key, state)
				continue
			}
			updated, removed, applyErr := applySessionPlan(ctx, db, plan, cfg.Keep)
			if applyErr != nil {
				s.logger.Warn("media-fix update failed",
					"db", filepath.Base(filepath.Dir(dbPath)),
					"session", sessionLabel(sess.ID),
					"error", applyErr,
				)
				continue
			}
			sessionScans.set(key, state)
			if updated > 0 {
				s.logger.Info("media-fix stripped images",
					"db", filepath.Base(filepath.Dir(dbPath)),
					"session", sessionLabel(sess.ID),
					"images_before", plan.mediaMessages,
					"messages_updated", updated,
					"bytes_removed", removed,
					"kept", cfg.Keep,
				)
				fixed++
			}
		}
		if cfg.SanitizeControls {
			cleaned := s.sanitizeSessionControls(ctx, db, dbPath, cfg.MaxControlRowsPerSweep)
			fixed += cleaned
		}
		db.Close()
	}
	return fixed, nil
}

// defaultControlRowsPerSweep is how many messages one control-byte sweep
// cleans per database when the setting is unset.
const defaultControlRowsPerSweep = 2000

// controlCandidateIDs lists the message ids worth inspecting, bounded by one
// sweep's cap. Only the ids are held, so the memory cost does not grow with
// the size of the messages.
func controlCandidateIDs(ctx context.Context, db *sql.DB, maxRows int) ([]string, error) {
	rows, err := db.QueryContext(ctx, "SELECT id FROM messages WHERE "+controlEscapePredicate+" LIMIT ?", maxRows)
	if err != nil {
		return nil, err
	}
	defer func() { _ = rows.Close() }()
	ids := make([]string, 0, maxRows)
	for rows.Next() {
		var id string
		if err := rows.Scan(&id); err != nil {
			return nil, err
		}
		ids = append(ids, id)
	}
	return ids, rows.Err()
}

// sanitizeSessionControls strips NUL and other C0 control bytes from message
// parts. A provider screens the request body and answers 422 "input rejected by
// content safety screening" for the WHOLE payload when one message carries a
// control byte (a sparse NUL hole in a log file dumped into the session is
// enough), so this sweep keeps the session usable. It runs per database, not
// per session: control bytes are rare and tiny, and the SQL predicate only
// matches messages that actually contain an escape.
//
// The scan streams: one message is held at a time, at most maxRows per sweep,
// and the updates of a sweep share one transaction. A cleaned message no
// longer matches the predicate, so successive sweeps walk forward through the
// backlog. Reading the whole backlog into a slice first is what used to blow
// the daemon past its memory cap on a large database.
func (s *Service) sanitizeSessionControls(ctx context.Context, db *sql.DB, dbPath string, maxRows int) int {
	if maxRows <= 0 {
		maxRows = defaultControlRowsPerSweep
	}
	// The candidate ids are read first and the cursor closed, then the writes
	// happen: a live read cursor held open across the write transaction on
	// the same pool is what turns a checkpoint or a second writer into
	// "database is locked" mid-sweep, and a per-row error that is only
	// skipped leaves the transaction partially committed.
	ids, err := controlCandidateIDs(ctx, db, maxRows)
	if err != nil {
		s.logger.Warn("control-byte scan failed", "db", filepath.Base(filepath.Dir(dbPath)), "error", err)
		return 0
	}
	tx, err := db.BeginTx(ctx, nil)
	if err != nil {
		s.logger.Warn("control-byte scan failed", "db", filepath.Base(filepath.Dir(dbPath)), "error", err)
		return 0
	}
	updated := 0
	for _, id := range ids {
		select {
		case <-ctx.Done():
			_ = tx.Rollback()
			return updated
		default:
		}
		var raw string
		if err := tx.QueryRow("SELECT parts FROM messages WHERE id = ?", id).Scan(&raw); err != nil {
			continue
		}
		cleaned, ok := stripControlEscapes(raw)
		if !ok {
			continue
		}
		result, err := tx.Exec("UPDATE messages SET parts = ? WHERE id = ? AND parts = ?",
			cleaned, id, raw)
		if err != nil {
			continue
		}
		if affected, _ := result.RowsAffected(); affected > 0 {
			updated++
		}
	}
	if err := tx.Commit(); err != nil {
		s.logger.Warn("control-byte cleanup could not be committed", "db", filepath.Base(filepath.Dir(dbPath)), "error", err)
		return 0
	}
	if updated > 0 {
		s.logger.Info("control bytes stripped from session",
			"db", filepath.Base(filepath.Dir(dbPath)),
			"messages_updated", updated,
		)
	}
	if updated >= maxRows {
		// The backlog is deeper than one sweep; the next sweep picks up where
		// the cleaned rows stopped matching the predicate.
		s.logger.Info("control-byte sweep reached its per-sweep cap; the backlog continues next sweep",
			"db", filepath.Base(filepath.Dir(dbPath)),
			"rows", maxRows,
		)
	}
	return updated
}

// stripControlEscapes returns the message parts with every C0 control byte
// removed, and whether that changed anything. A blob that cannot be parsed is
// left untouched, and so is one whose cleaned form is byte-identical: rewriting
// it would only leave the message matching the scan predicate forever.
func stripControlEscapes(raw string) (string, bool) {
	var parts []map[string]any
	if err := json.Unmarshal([]byte(raw), &parts); err != nil {
		return "", false
	}
	changed := false
	// Every string of the message is cleaned, not a known key list: an
	// allowlist missed metadata/input payloads, which is exactly where a
	// 0x7f or NUL survives.
	for _, part := range parts {
		changed = stripControlsDeep(part) || changed
	}
	if !changed {
		return "", false
	}
	out, err := json.Marshal(parts)
	if err != nil {
		return "", false
	}
	cleaned := string(out)
	if cleaned == raw {
		return "", false
	}
	return cleaned, true
}

// controlEscapePredicate matches the JSON escapes Go's encoder writes for C0
// control bytes. \t (09), \n (0a) and \r (0d) are legal and never appear as
// \u escapes, so every escaped \u00xx in a parts blob is a poisoned byte.
const controlEscapePredicate = `parts LIKE '%\u00%' OR parts LIKE '%' || char(127) || '%' OR parts LIKE '%' || char(27) || '%'`

// stripControlCharacters removes every C0 control byte except tab, newline and
// carriage return; a NUL hole becomes nothing, so the surrounding text survives.
func stripControlCharacters(text string) string {
	if !strings.ContainsFunc(text, isControlByte) {
		return text
	}
	var b strings.Builder
	b.Grow(len(text))
	for _, r := range text {
		if isControlByte(r) {
			continue
		}
		b.WriteRune(r)
	}
	return b.String()
}

func isControlByte(r rune) bool {
	switch r {
	case '\t', '\n', '\r':
		return false
	}
	return r < 0x20 || r == 0x7f
}

// FixSessionByID strips base64 media from one session across all known crush
// DBs. It returns the number of sessions fixed (0 or 1).
func (s *Service) FixSessionByID(ctx context.Context, uuid string, keep int) (int, error) {
	dbs, err := crushDBCache.get(nil)
	if err != nil {
		return 0, err
	}
	for _, db := range dbs {
		updated, removed := fixSession(context.Background(), db, uuid, keep)
		if updated > 0 {
			s.logger.Info("media-fix session", "db", db, "session", sessionLabel(uuid), "bytes_removed", removed)
			return 1, nil
		}
	}
	return 0, nil
}

// countMediaBlobs counts the base64 media blobs still present in a session, so
// a sweep can prove it worked. It mirrors the planner's signature check instead
// of a substring count.
func countMediaBlobs(ctx context.Context, db *sql.DB, sessionID string) (int, error) {
	rows, err := db.QueryContext(ctx, "SELECT parts FROM messages WHERE session_id = ?", sessionID)
	if err != nil {
		return 0, err
	}
	defer rows.Close()
	count := 0
	for rows.Next() {
		var partsJSON string
		if err := rows.Scan(&partsJSON); err != nil {
			return 0, err
		}
		var parts []map[string]any
		if err := json.Unmarshal([]byte(partsJSON), &parts); err != nil {
			continue
		}
		for _, part := range parts {
			kind, _ := part["type"].(string)
			data, _ := part["data"].(map[string]any)
			if data == nil {
				continue
			}
			switch kind {
			case "binary":
				payload, _ := data["Data"].(string)
				if len(payload) > 500 && isBase64Media(payload) {
					count++
				}
			case "tool_result":
				// The detector reads the lowercase "data" key for a tool
				// result (a string) and the nested map's "Data" for the
				// nested form; the verification must look at exactly the same
				// places or it counts zero and reports success blindly.
				if payload, ok := data["data"].(string); ok && len(payload) > 500 && isBase64Media(payload) {
					count++
					continue
				}
				if inner, ok := data["data"].(map[string]any); ok {
					if payload, ok := inner["Data"].(string); ok && len(payload) > 500 && isBase64Media(payload) {
						count++
					}
				}
			case "tool_result_nested":
				inner, _ := data["data"].(map[string]any)
				if inner == nil {
					continue
				}
				payload, _ := inner["Data"].(string)
				if len(payload) > 500 && isBase64Media(payload) {
					count++
				}
			}
		}
	}
	return count, rows.Err()
}

// stripControlsDeep removes control bytes from every string inside value and
// reports whether anything changed.
func stripControlsDeep(value any) bool {
	switch typed := value.(type) {
	case string:
		clean := stripControlCharacters(typed)
		if clean != typed {
			_ = clean
			return true
		}
		return false
	case map[string]any:
		changedAny := false
		for key, inner := range typed {
			if stripControlsDeep(inner) {
				typed[key] = deepClean(inner)
				changedAny = true
			}
		}
		return changedAny
	case []any:
		changedAny := false
		for i, inner := range typed {
			if stripControlsDeep(inner) {
				typed[i] = deepClean(inner)
				changedAny = true
			}
		}
		return changedAny
	default:
		return false
	}
}

// deepClean returns value with control bytes stripped at every depth.
func deepClean(value any) any {
	switch typed := value.(type) {
	case string:
		return stripControlCharacters(typed)
	case map[string]any:
		for key, inner := range typed {
			typed[key] = deepClean(inner)
		}
		return typed
	case []any:
		for i, inner := range typed {
			typed[i] = deepClean(inner)
		}
		return typed
	default:
		return value
	}
}
