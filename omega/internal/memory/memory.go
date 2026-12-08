// Package memory implements the Omega context-management store: a hidden,
// per-session PROGRESS.md ledger plus compacted checkpoints that the agent can
// re-read after its live context is compressed.
//
// The MCP server cannot rewrite a client's conversation window. What it can do
// (and what this package provides) is the durable side of compaction: the agent
// hands over a structured summary, the store appends it to the ledger, writes a
// checkpoint, verifies that nothing it was given was lost, and returns a small
// digest to continue with.
package memory

import (
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"

	"omega/internal/fslock"
)

// Config is the memory policy (mirrors settings.memory).
type Config struct {
	Enabled    bool
	Dir        string // override; empty means <workspace>/.omega
	AfterTurns int
	TokenPct   int
	TokenLimit int
	KeepTurns  int
	ToolCap    int64
	Strategy   string
	Model      string
	Redact     bool
}

// DefaultConfig returns the documented defaults.
func DefaultConfig() Config {
	return Config{
		Enabled: true, AfterTurns: 20, TokenPct: 70, TokenLimit: 90000,
		KeepTurns: 5, ToolCap: 8192, Strategy: "model", Redact: true,
	}
}

// Sections of the ledger.
const (
	SectionGoal       = "goal"
	SectionPlan       = "plan"
	SectionDecisions  = "decisions"
	SectionFacts      = "facts"
	SectionQuestions  = "questions"
	SectionFiles      = "files"
	SectionCommands   = "commands"
	SectionErrors     = "errors"
	SectionCheckpoint = "checkpoints"
)

var sectionTitles = map[string]string{
	SectionGoal: "Goal", SectionPlan: "Plan", SectionDecisions: "Decisions",
	SectionFacts: "Facts / Verified", SectionQuestions: "Open questions",
	SectionFiles: "Files touched", SectionCommands: "Commands run",
	SectionErrors: "Errors / dead ends", SectionCheckpoint: "Checkpoints",
}

var sectionPrefixes = map[string]string{
	SectionPlan: "P", SectionDecisions: "D", SectionFacts: "F",
	SectionQuestions: "Q", SectionCommands: "C", SectionErrors: "E",
	SectionCheckpoint: "CP",
}

var sectionOrder = []string{
	SectionGoal, SectionPlan, SectionDecisions, SectionFacts,
	SectionQuestions, SectionFiles, SectionCommands, SectionErrors, SectionCheckpoint,
}

var secretPatterns = []*regexp.Regexp{
	regexp.MustCompile(`nvapi-[A-Za-z0-9_\-]+`),
	regexp.MustCompile(`thk_live_[A-Za-z0-9_\-]+`),
	regexp.MustCompile(`sk-[A-Za-z0-9]{16,}`),
	regexp.MustCompile(`(?i)bearer\s+[A-Za-z0-9._\-]+`),
	regexp.MustCompile(`(?i)(password|secret|api[_-]?key)\s*[=:]\s*\S+`),
}

// Store is one session's ledger rooted at a workspace.
type Store struct {
	mu      sync.Mutex
	root    string
	base    string
	session string
	cfg     Config
}

// Open prepares the store for a workspace root and session id.
func Open(root, session string, cfg Config) (*Store, error) {
	if root == "" {
		return nil, errors.New("memory: workspace root is required")
	}
	if session == "" {
		session = "default"
	}
	session = sanitizeSession(session)
	base := cfg.Dir
	if base == "" {
		base = filepath.Join(root, ".omega")
	}
	if !filepath.IsAbs(base) {
		base = filepath.Join(root, base)
	}
	for _, dir := range []string{base, filepath.Join(base, "progress"), filepath.Join(base, "summaries")} {
		if err := os.MkdirAll(dir, 0o700); err != nil {
			return nil, err
		}
		if err := os.Chmod(dir, 0o700); err != nil {
			return nil, err
		}
	}
	// Self-ignoring directory so the ledger is never committed.
	gitignore := filepath.Join(base, ".gitignore")
	if _, err := os.Stat(gitignore); errors.Is(err, os.ErrNotExist) {
		if err := os.WriteFile(gitignore, []byte("*\n"), 0o600); err != nil {
			return nil, err
		}
	}
	return &Store{root: root, base: base, session: session, cfg: cfg}, nil
}

func sanitizeSession(s string) string {
	var b strings.Builder
	for _, r := range s {
		switch {
		case r >= 'a' && r <= 'z', r >= 'A' && r <= 'Z', r >= '0' && r <= '9', r == '-', r == '_':
			b.WriteRune(r)
		default:
			b.WriteByte('-')
		}
	}
	if b.Len() == 0 {
		return "default"
	}
	return b.String()
}

// LedgerPath returns the PROGRESS.md path.
func (s *Store) LedgerPath() string {
	return filepath.Join(s.base, "progress", "PROGRESS-"+s.session+".md")
}

func (s *Store) indexPath() string { return filepath.Join(s.base, "progress", "index.json") }

func (s *Store) redact(text string) string {
	if !s.cfg.Redact {
		return text
	}
	for _, re := range secretPatterns {
		text = re.ReplaceAllString(text, "[redacted]")
	}
	return text
}

type ledgerDoc struct {
	sections map[string][]string
}

func (s *Store) read() ledgerDoc {
	doc := ledgerDoc{sections: map[string][]string{}}
	data, err := os.ReadFile(s.LedgerPath())
	if err != nil {
		return doc
	}
	current := ""
	for _, line := range strings.Split(string(data), "\n") {
		trimmed := strings.TrimSpace(line)
		if strings.HasPrefix(trimmed, "## ") {
			title := strings.TrimSpace(strings.TrimPrefix(trimmed, "## "))
			current = ""
			for key := range sectionTitles {
				if strings.EqualFold(sectionTitles[key], title) {
					current = key
					break
				}
			}
			continue
		}
		if current == "" || trimmed == "" {
			continue
		}
		doc.sections[current] = append(doc.sections[current], line)
	}
	return doc
}

// renderLedger serializes a ledger document exactly as it is written to disk.
func (s *Store) renderLedger(doc ledgerDoc) string {
	var b strings.Builder
	fmt.Fprintf(&b, "# Progress — session %s\n", s.session)
	fmt.Fprintf(&b, "<!-- omega:meta {\"updated\":%q,\"session\":%q} -->\n", time.Now().UTC().Format(time.RFC3339), s.session)
	for _, key := range sectionOrder {
		fmt.Fprintf(&b, "\n## %s\n", sectionTitles[key])
		for _, line := range doc.sections[key] {
			b.WriteString(strings.TrimRight(line, "\n"))
			b.WriteString("\n")
		}
	}
	return b.String()
}

func (s *Store) write(doc ledgerDoc) error {
	return atomicWrite(s.LedgerPath(), []byte(s.redact(s.renderLedger(doc))), 0o600)
}

// withLedgerLock serializes writers of one session across processes as well as
// goroutines: two MCP clients can open the same session file concurrently.
func (s *Store) withLedgerLock(fn func() error) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	lock, err := fslock.Acquire(s.LedgerPath() + ".lock")
	if err != nil {
		return err
	}
	defer lock.Unlock()
	return fn()
}

func atomicWrite(path string, data []byte, perm os.FileMode) error {
	tmp, err := os.CreateTemp(filepath.Dir(path), ".omega-mem-*")
	if err != nil {
		return err
	}
	name := tmp.Name()
	defer func() { _ = os.Remove(name) }()
	if err := tmp.Chmod(perm); err != nil {
		_ = tmp.Close()
		return err
	}
	if _, err := tmp.Write(data); err != nil {
		_ = tmp.Close()
		return err
	}
	if err := tmp.Sync(); err != nil {
		_ = tmp.Close()
		return err
	}
	if err := tmp.Close(); err != nil {
		return err
	}
	return os.Rename(name, path)
}

// nextID computes the next stable id for a section (D1, D2, ...).
func nextID(doc ledgerDoc, section string) string {
	prefix := sectionPrefixes[section]
	max := 0
	for _, line := range doc.sections[section] {
		fields := strings.Fields(strings.TrimSpace(line))
		for _, f := range fields {
			f = strings.TrimPrefix(f, "- ")
			if strings.HasPrefix(f, prefix) {
				n, err := strconv.Atoi(strings.TrimPrefix(f, prefix))
				if err == nil && n > max {
					max = n
				}
				break
			}
		}
	}
	return prefix + strconv.Itoa(max+1)
}

// enforceLedgerCap keeps the append-only ledger bounded. Existing lines are
// never edited or dropped: the rollover moves the current ledger to
// summaries/LEDGER-<session>-<n>.md and starts a fresh ledger that references
// the archive, so memory_search still finds old content.
func (s *Store) enforceLedgerCap(doc ledgerDoc) ledgerDoc {
	const maxLedgerBytes = 1 << 20
	if estimateDocSize(doc) < maxLedgerBytes {
		return doc
	}
	entries := doc.sections[SectionCheckpoint]
	keepRecent := len(entries)
	if keepRecent > 3 {
		keepRecent = 3
	}
	name := fmt.Sprintf("LEDGER-%s-%d.md", s.session, len(entries)+1)
	archivePath := filepath.Join(s.base, "summaries", name)
	_ = atomicWrite(archivePath, []byte(s.redact(s.renderLedger(doc))), 0o600)

	rolled := ledgerDoc{sections: map[string][]string{
		SectionGoal:       doc.sections[SectionGoal],
		SectionPlan:       doc.sections[SectionPlan],
		SectionCheckpoint: {},
	}}
	for _, key := range sectionOrder {
		switch key {
		case SectionGoal, SectionPlan, SectionCheckpoint:
			continue
		}
		if lines := doc.sections[key]; len(lines) > 0 {
			rolled.sections[key] = []string{lines[len(lines)-1]}
		}
	}
	rolled.sections[SectionCheckpoint] = append(rolled.sections[SectionCheckpoint],
		fmt.Sprintf("- see summaries/%s (older ledger archived)", name))
	if keepRecent > 0 {
		rolled.sections[SectionCheckpoint] = append(rolled.sections[SectionCheckpoint], entries[len(entries)-keepRecent:]...)
	}
	return rolled
}

func estimateDocSize(doc ledgerDoc) int {
	total := 96
	for _, lines := range doc.sections {
		for _, line := range lines {
			total += len(line) + 16
		}
	}
	return total
}

// Append adds one entry to a section and returns its id (empty for sections
// that use plain lines such as files/commands when no prefix is defined).
func (s *Store) Append(section, entry string) (string, error) {
	section = strings.ToLower(strings.TrimSpace(section))
	if _, ok := sectionTitles[section]; !ok {
		return "", fmt.Errorf("unknown section %q", section)
	}
	entry = strings.TrimSpace(entry)
	if entry == "" {
		return "", errors.New("empty entry")
	}
	var id string
	err := s.withLedgerLock(func() error {
		doc := s.read()
		line := "- " + entry
		id = ""
		if prefix := sectionPrefixes[section]; prefix != "" {
			id = nextID(doc, section)
			line = "- " + id + " " + entry
		}
		doc.sections[section] = append(doc.sections[section], line)
		doc = s.enforceLedgerCap(doc)
		if err := s.write(doc); err != nil {
			return err
		}
		s.remember(doc)
		return nil
	})
	if err != nil {
		return "", err
	}
	return id, nil
}

// SetGoal replaces the goal paragraph.
func (s *Store) SetGoal(goal string) error {
	return s.withLedgerLock(func() error {
		doc := s.read()
		doc.sections[SectionGoal] = []string{strings.TrimSpace(s.redact(goal))}
		if err := s.write(doc); err != nil {
			return err
		}
		s.remember(doc)
		return nil
	})
}

// Read renders the ledger (or one section) for the agent.
func (s *Store) Read(section string) (string, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	doc := s.read()
	section = strings.ToLower(strings.TrimSpace(section))
	if section != "" {
		if _, known := sectionTitles[section]; !known {
			return "", fmt.Errorf("unknown section %q", section)
		}
		return "## " + sectionTitles[section] + "\n" + strings.Join(doc.sections[section], "\n") + "\n", nil
	}
	data, err := os.ReadFile(s.LedgerPath())
	if errors.Is(err, os.ErrNotExist) {
		return "", nil
	}
	return string(data), err
}

// Digest renders the compact continuation block (kept under a token budget:
// roughly 4 characters per token).
func (s *Store) Digest() string {
	s.mu.Lock()
	defer s.mu.Unlock()
	doc := s.read()
	var b strings.Builder
	fmt.Fprintf(&b, "PROGRESS %s (session %s)\n", filepath.Base(s.root), s.session)
	if goal := doc.sections[SectionGoal]; len(goal) > 0 {
		fmt.Fprintf(&b, "Goal: %s\n", strings.Join(goal, " "))
	}
	for _, key := range []string{SectionDecisions, SectionFacts, SectionQuestions, SectionErrors} {
		if lines := doc.sections[key]; len(lines) > 0 {
			fmt.Fprintf(&b, "%s:\n", sectionTitles[key])
			for _, line := range lastN(lines, 12) {
				b.WriteString(line + "\n")
			}
		}
	}
	if cps := doc.sections[SectionCheckpoint]; len(cps) > 0 {
		fmt.Fprintf(&b, "Latest checkpoint: %s\n", strings.TrimPrefix(strings.TrimSpace(cps[len(cps)-1]), "- "))
	}
	text := s.redact(b.String())
	if limit := s.cfg.TokenLimit; limit > 0 {
		maxChars := limit * 4
		if len(text) > maxChars {
			text = text[:maxChars] + "\n…"
		}
	}
	return text
}

func lastN(lines []string, n int) []string {
	if len(lines) <= n {
		return lines
	}
	return lines[len(lines)-n:]
}

// Status reports whether compaction is due.
type Status struct {
	Turns       int      `json:"turns"`
	EstTokens   int      `json:"estimated_tokens"`
	Due         bool     `json:"due"`
	Reasons     []string `json:"reasons,omitempty"`
	Checkpoints int      `json:"checkpoints"`
}

// Status evaluates the triggers against the reported turn count/token estimate.
func (s *Store) Status(turns, estTokens, window int) Status {
	s.mu.Lock()
	defer s.mu.Unlock()
	doc := s.read()
	status := Status{Turns: turns, EstTokens: estTokens, Checkpoints: len(doc.sections[SectionCheckpoint])}
	if s.cfg.AfterTurns > 0 && turns >= s.cfg.AfterTurns {
		status.Due = true
		status.Reasons = append(status.Reasons, fmt.Sprintf("%d turns >= %d", turns, s.cfg.AfterTurns))
	}
	if s.cfg.TokenLimit > 0 && estTokens >= s.cfg.TokenLimit {
		status.Due = true
		status.Reasons = append(status.Reasons, fmt.Sprintf("%d est. tokens >= %d", estTokens, s.cfg.TokenLimit))
	}
	if window > 0 && s.cfg.TokenPct > 0 && estTokens*100 >= window*s.cfg.TokenPct {
		status.Due = true
		status.Reasons = append(status.Reasons, fmt.Sprintf("%d%% of the %d-token window used", s.cfg.TokenPct, window))
	}
	return status
}

// Checkpoint is the structured summary the agent provides at compaction time.
type Checkpoint struct {
	Summary      string   `json:"summary"`
	Goal         string   `json:"goal,omitempty"`
	Decisions    []string `json:"decisions,omitempty"`
	Facts        []string `json:"facts,omitempty"`
	Questions    []string `json:"questions,omitempty"`
	Errors       []string `json:"errors,omitempty"`
	Files        []string `json:"files,omitempty"`
	Commands     []string `json:"commands,omitempty"`
	Turns        int      `json:"turns"`
	EstTokens    int      `json:"estimated_tokens"`
	DroppedBytes int64    `json:"dropped_bytes,omitempty"`
}

// CompactResult is returned to the agent: a small digest plus the ids written.
type CompactResult struct {
	CheckpointID   string            `json:"checkpoint_id"`
	ItemIDs        map[string]string `json:"item_ids"`
	Digest         string            `json:"digest"`
	LedgerPath     string            `json:"ledger_path"`
	LedgerBytes    int               `json:"ledger_bytes"`
	CheckpointPath string            `json:"checkpoint_path"`
	Metrics        map[string]int64  `json:"metrics"`
}

// Compact persists a checkpoint: it appends every supplied item to the ledger,
// writes the structured JSON checkpoint, verifies that nothing was lost, and
// returns the compact digest to continue with.
func (s *Store) Compact(cp Checkpoint) (CompactResult, error) {
	var result CompactResult
	err := s.withLedgerLock(func() error {
		var err error
		result, err = s.compactLocked(cp)
		return err
	})
	if err != nil {
		return CompactResult{}, err
	}
	return result, nil
}

func (s *Store) compactLocked(cp Checkpoint) (CompactResult, error) {
	doc := s.read()

	if strings.TrimSpace(cp.Goal) != "" {
		doc.sections[SectionGoal] = []string{strings.TrimSpace(s.redact(cp.Goal))}
	}
	ids := map[string]string{}
	appendAll := func(section string, items []string) []string {
		var recorded []string
		for _, item := range items {
			item = strings.TrimSpace(s.redact(item))
			if item == "" {
				continue
			}
			line := "- " + item
			id := ""
			if prefix := sectionPrefixes[section]; prefix != "" {
				id = nextID(doc, section)
				line = "- " + id + " " + item
				ids[section+":"+item] = id
			}
			doc.sections[section] = append(doc.sections[section], line)
			recorded = append(recorded, item)
		}
		return recorded
	}
	doc = s.enforceLedgerCap(doc)
	recorded := map[string][]string{
		SectionDecisions: appendAll(SectionDecisions, cp.Decisions),
		SectionFacts:     appendAll(SectionFacts, cp.Facts),
		SectionQuestions: appendAll(SectionQuestions, cp.Questions),
		SectionErrors:    appendAll(SectionErrors, cp.Errors),
		SectionFiles:     appendAll(SectionFiles, cp.Files),
		SectionCommands:  appendAll(SectionCommands, cp.Commands),
	}

	cpID := nextID(doc, SectionCheckpoint)
	summary := strings.TrimSpace(s.redact(cp.Summary))
	doc.sections[SectionCheckpoint] = append(doc.sections[SectionCheckpoint],
		fmt.Sprintf("- %s %s turns=%d est_tokens=%d dropped_bytes=%d", cpID, firstLine(summary), cp.Turns, cp.EstTokens, cp.DroppedBytes))

	// Serialize the structured checkpoint next to the ledger.
	store := map[string]any{
		"id": cpID, "session": s.session, "created": time.Now().UTC().Format(time.RFC3339),
		"summary": summary, "goal": strings.TrimSpace(s.redact(cp.Goal)),
		"decisions": recorded[SectionDecisions], "facts": recorded[SectionFacts],
		"questions": recorded[SectionQuestions], "errors": recorded[SectionErrors],
		"files": recorded[SectionFiles], "commands": recorded[SectionCommands],
		"turns": cp.Turns, "estimated_tokens": cp.EstTokens, "dropped_bytes": cp.DroppedBytes,
	}
	raw, err := json.MarshalIndent(store, "", "  ")
	if err != nil {
		return CompactResult{}, err
	}
	if len(raw) > 256<<10 {
		return CompactResult{}, errors.New("checkpoint exceeds the 256 KiB cap; summarize further")
	}
	cpPath := filepath.Join(s.base, "summaries", cpID+"-"+s.session+".json")
	if err := atomicWrite(cpPath, append(raw, '\n'), 0o600); err != nil {
		return CompactResult{}, err
	}
	if err := s.write(doc); err != nil {
		return CompactResult{}, err
	}
	s.remember(doc)

	// Invariant: every supplied item must be present in the persisted ledger.
	ledger, err := os.ReadFile(s.LedgerPath())
	if err != nil {
		return CompactResult{}, err
	}
	for _, group := range recorded {
		for _, item := range group {
			if !strings.Contains(string(ledger), item) {
				return CompactResult{}, fmt.Errorf("compaction lost an item: %q", item)
			}
		}
	}
	if summary != "" && !strings.Contains(string(ledger), firstLine(summary)) {
		return CompactResult{}, errors.New("compaction lost the checkpoint summary")
	}

	return CompactResult{
		CheckpointID:   cpID,
		ItemIDs:        ids,
		Digest:         s.DigestLocked(doc),
		LedgerPath:     s.LedgerPath(),
		LedgerBytes:    len(ledger),
		CheckpointPath: cpPath,
		Metrics: map[string]int64{
			"turns": int64(cp.Turns), "estimated_tokens": int64(cp.EstTokens),
			"dropped_bytes": cp.DroppedBytes, "ledger_bytes": int64(len(ledger)),
		},
	}, nil
}

func (s *Store) DigestLocked(doc ledgerDoc) string {
	var b strings.Builder
	fmt.Fprintf(&b, "PROGRESS %s (session %s)\n", filepath.Base(s.root), s.session)
	if goal := doc.sections[SectionGoal]; len(goal) > 0 {
		fmt.Fprintf(&b, "Goal: %s\n", strings.Join(goal, " "))
	}
	for _, key := range []string{SectionDecisions, SectionFacts, SectionQuestions, SectionErrors} {
		if lines := doc.sections[key]; len(lines) > 0 {
			fmt.Fprintf(&b, "%s:\n", sectionTitles[key])
			for _, line := range lastN(lines, 12) {
				b.WriteString(line + "\n")
			}
		}
	}
	if cps := doc.sections[SectionCheckpoint]; len(cps) > 0 {
		fmt.Fprintf(&b, "Latest checkpoint: %s\n", strings.TrimPrefix(strings.TrimSpace(cps[len(cps)-1]), "- "))
	}
	text := s.redact(b.String())
	if limit := s.cfg.TokenLimit; limit > 0 {
		maxChars := limit * 4
		if len(text) > maxChars {
			text = text[:maxChars] + "\n…"
		}
	}
	return text
}

func firstLine(s string) string {
	if idx := strings.IndexByte(s, '\n'); idx >= 0 {
		return strings.TrimSpace(s[:idx])
	}
	return strings.TrimSpace(s)
}

// Hit is one search result.
type Hit struct {
	Source  string `json:"source"`
	Line    string `json:"line"`
	Section string `json:"section,omitempty"`
}

// Search looks through this session's ledger and checkpoints. Results are
// scoped to the session on purpose: .omega/summaries is shared by every session
// in the workspace, and leaking another session's notes would be a privacy bug.
func (s *Store) Search(query string, limit int) []Hit {
	query = strings.TrimSpace(query)
	if query == "" {
		return nil
	}
	if limit <= 0 || limit > 100 {
		limit = 20
	}
	const maxResultBytes = 8 << 10
	needle := strings.ToLower(query)
	var hits []Hit
	total := 0
	collect := func(source, text string) bool {
		for _, line := range strings.Split(text, "\n") {
			if len(hits) >= limit || total >= maxResultBytes {
				return false
			}
			if !strings.Contains(strings.ToLower(line), needle) {
				continue
			}
			clean := strings.TrimSpace(s.redact(line))
			// Ledger lines can be very long (a whole compacted item); keep a
			// readable snippet so one hit cannot consume the result budget.
			if idx := strings.Index(strings.ToLower(clean), needle); idx > 120 {
				clean = "…" + clean[idx-80:]
			}
			if len(clean) > 400 {
				clean = clean[:400] + "…"
			}
			if total+len(clean) > maxResultBytes {
				return false
			}
			total += len(clean)
			hits = append(hits, Hit{Source: source, Line: clean})
		}
		return true
	}
	if data, err := os.ReadFile(s.LedgerPath()); err == nil {
		collect("PROGRESS.md", string(data))
	}
	if archives, err := filepath.Glob(filepath.Join(s.base, "summaries", "LEDGER-"+s.session+"-*.md")); err == nil {
		sort.Strings(archives)
		for _, path := range archives {
			if len(hits) >= limit || total >= maxResultBytes {
				break
			}
			if data, err := os.ReadFile(path); err == nil {
				if !collect(filepath.Base(path), string(data)) {
					break
				}
			}
		}
	}
	matches, _ := filepath.Glob(filepath.Join(s.base, "summaries", "*-"+s.session+".json"))
	sort.Sort(sort.Reverse(sort.StringSlice(matches)))
	for _, path := range matches {
		if len(hits) >= limit || total >= maxResultBytes {
			break
		}
		data, err := os.ReadFile(path)
		if err != nil {
			continue
		}
		if !collect(filepath.Base(path), string(data)) {
			break
		}
	}
	return hits
}

// Update replaces the text of an existing entry addressed by its stable id
// (D3, F7, CP2, ...). It reports false when no entry matches.
func (s *Store) Update(section, id, text string) (bool, error) {
	section = strings.ToLower(strings.TrimSpace(section))
	if _, ok := sectionTitles[section]; !ok {
		return false, fmt.Errorf("unknown section %q", section)
	}
	id = strings.TrimSpace(id)
	text = strings.TrimSpace(text)
	if id == "" || text == "" {
		return false, errors.New("id and text are required")
	}
	found := false
	err := s.withLedgerLock(func() error {
		doc := s.read()
		for i, line := range doc.sections[section] {
			trimmed := strings.TrimSpace(line)
			if !strings.HasPrefix(trimmed, "- ") {
				continue
			}
			fields := strings.Fields(strings.TrimPrefix(trimmed, "- "))
			if len(fields) >= 1 && fields[0] == id {
				doc.sections[section][i] = "- " + id + " " + s.redact(text)
				found = true
				break
			}
		}
		if !found {
			return nil
		}
		doc = s.enforceLedgerCap(doc)
		if err := s.write(doc); err != nil {
			return err
		}
		s.remember(doc)
		return nil
	})
	return found, err
}

// remember updates the session index (best effort).
func (s *Store) remember(doc ledgerDoc) {
	lock, err := fslock.Acquire(filepath.Join(s.base, "progress", "index.json.lock"))
	if err != nil {
		return
	}
	defer lock.Unlock()
	type sessionEntry struct {
		File        string `json:"file"`
		Goal        string `json:"goal,omitempty"`
		UpdatedAt   string `json:"updated_at"`
		Checkpoints int    `json:"checkpoints"`
	}
	index := map[string]sessionEntry{}
	if data, err := os.ReadFile(s.indexPath()); err == nil {
		_ = json.Unmarshal(data, &index)
	}
	goal := ""
	if lines := doc.sections[SectionGoal]; len(lines) > 0 {
		goal = strings.TrimSpace(strings.Join(lines, " "))
	}
	index[s.session] = sessionEntry{
		File: filepath.Base(s.LedgerPath()), Goal: goal,
		UpdatedAt: time.Now().UTC().Format(time.RFC3339), Checkpoints: len(doc.sections[SectionCheckpoint]),
	}
	if raw, err := json.MarshalIndent(index, "", "  "); err == nil {
		_ = atomicWrite(s.indexPath(), append(raw, '\n'), 0o600)
	}
}

// Instructions is the compact system-prompt block steering the memory tools.
const Instructions = `Memory discipline (Omega MCP):
- At session start read PROGRESS via progress_read; update it as you work.
- After a milestone, decision, verified fact, failed approach or command result, append one line (progress_append) with the section it belongs to.
- When context_status says compaction is due (or you are running long), call context_compact with a structured summary: decisions, facts, open questions, errors, files. Never drop decisions, open questions, goal changes or errors.
- Use memory_search to retrieve anything that was compacted away; do not re-read large files to recover it.
- Keep entries one line; never store secrets.`
