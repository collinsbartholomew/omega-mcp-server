package settings

import (
	"bytes"
	"crypto/sha256"
	"context"
	"log/slog"
	"os"
	"time"
)

// Watcher polls the settings file and hands the daemon a fresh Settings value
// when it changes. Invalid edits never take the running configuration down:
// the error is logged and the previous settings stay in effect until the file
// is fixed.
type Watcher struct {
	path     string
	interval time.Duration
	lookup   func(string) string
	logger   *slog.Logger
}

func NewWatcher(path string, interval time.Duration, lookup func(string) string, logger *slog.Logger) *Watcher {
	return &Watcher{path: path, interval: interval, lookup: lookup, logger: logger}
}

// Run polls until ctx is cancelled. onChange is called once for every detected
// change (never for the initial state).
func (w *Watcher) Run(ctx context.Context, onChange func(Settings)) {
	if w == nil || w.interval <= 0 || onChange == nil {
		return
	}
	var lastMod time.Time
	var lastSize int64
	var lastHash []byte
	var seen bool
	if info, err := os.Stat(w.path); err == nil {
		lastMod, lastSize, seen = info.ModTime(), info.Size(), true
		lastHash, _ = hashFile(w.path)
	}

	ticker := time.NewTicker(w.interval)
	defer ticker.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-ticker.C:
		}
		info, err := os.Stat(w.path)
		if err != nil {
			continue // file temporarily missing: keep the running settings
		}
		if seen && info.ModTime().Equal(lastMod) && info.Size() == lastSize {
			if h, err := hashFile(w.path); err == nil && bytes.Equal(h, lastHash) {
				continue // same size, same mtime, same content: nothing changed
			}
		}
		lastMod, lastSize, seen = info.ModTime(), info.Size(), true
		loaded, loadErr := Load(w.path, w.lookup)
		if loadErr != nil {
			w.logger.Warn("settings reload rejected; keeping the running configuration", "path", w.path, "error", loadErr)
			continue
		}
		lastHash, _ = hashFile(w.path)
		w.logger.Info("settings reloaded", "path", w.path,
			"interval", time.Duration(loaded.AutoServices.Interval).String(),
			"probing", loaded.AutoServices.ProbingEnabled,
			"media_fix", loaded.MediaFix.Enabled)
		onChange(loaded)
	}
}

// hashFile returns the SHA-256 digest of the file's contents. Settings files
// are small (a few KB), so hashing is cheap: it is the only way to notice a
// same-size rewrite that lands within the filesystem's mtime granularity,
// where size and mtime are identical before and after the edit.
func hashFile(path string) ([]byte, error) {
	data, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	sum := sha256.Sum256(data)
	return sum[:], nil
}
