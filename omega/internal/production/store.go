package production

import (
	"context"
	"crypto/rand"
	"encoding/hex"
	"errors"
	"fmt"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"
)

// Store is the database side of the production pipeline: the assets a timeline
// is built from, the timelines themselves and the exports taken from them. It
// is what lets the MCP tools answer with real data instead of placeholders.
type Store struct {
	pool *pgxpool.Pool
}

// NewStore builds a production store over a connection pool. A pool (never a
// shared pgx.Conn) is required because tool calls arrive concurrently.
func NewStore(pool *pgxpool.Pool) *Store {
	return &Store{pool: pool}
}

// Asset is a row of the assets table.
type Asset struct {
	ID          string
	Type        string
	MimeType    string
	URI         string
	SizeBytes   int64
	DurationSec float64
	Metadata    map[string]any
}

// Export is a row of the exports table.
type Export struct {
	ID          string
	TimelineID  string
	Format      string
	Status      string
	DownloadURL string
}

func newID(prefix string) string {
	b := make([]byte, 8)
	if _, err := rand.Read(b); err != nil {
		// crypto/rand does not fail on a healthy host; a counter-free fallback
		// keeps ids distinct enough within a process.
		return fmt.Sprintf("%s_%d", prefix, len(b))
	}
	return prefix + "_" + hex.EncodeToString(b)
}

// RegisterAsset records an asset and returns its id, which the store generates
// when the caller does not supply one.
func (s *Store) RegisterAsset(ctx context.Context, asset Asset) (string, error) {
	if s == nil || s.pool == nil {
		return "", fmt.Errorf("production store has no database configured")
	}
	if asset.ID == "" {
		asset.ID = newID("asset")
	}
	metadata := asset.Metadata
	if metadata == nil {
		metadata = map[string]any{}
	}
	_, err := s.pool.Exec(ctx, `
		INSERT INTO assets (id, type, mime_type, uri, size_bytes, duration_sec, metadata, approved)
		VALUES ($1, $2, $3, $4, $5, $6, $7, FALSE)`,
		asset.ID, asset.Type, asset.MimeType, asset.URI, asset.SizeBytes, asset.DurationSec, metadata)
	if err != nil {
		return "", fmt.Errorf("registering asset: %w", err)
	}
	return asset.ID, nil
}

// SetAssetApproved approves or revokes an asset. A missing asset is an error so
// callers cannot believe they approved something that does not exist.
func (s *Store) SetAssetApproved(ctx context.Context, assetID string, approved bool) error {
	if s == nil || s.pool == nil {
		return fmt.Errorf("production store has no database configured")
	}
	tag, err := s.pool.Exec(ctx, `
		UPDATE assets
		SET approved = $2,
		    approved_at = CASE WHEN $2 THEN NOW() ELSE NULL END,
		    updated_at = NOW()
		WHERE id = $1`, assetID, approved)
	if err != nil {
		return fmt.Errorf("updating asset approval: %w", err)
	}
	if tag.RowsAffected() == 0 {
		return fmt.Errorf("asset %s not found", assetID)
	}
	return nil
}

// VideoClips resolves asset ids to timeline clips, preserving the requested
// order. Every id must be a registered video asset.
func (s *Store) VideoClips(ctx context.Context, assetIDs []string) ([]Clip, error) {
	if s == nil || s.pool == nil {
		return nil, fmt.Errorf("production store has no database configured")
	}
	if len(assetIDs) == 0 {
		return nil, fmt.Errorf("no clips requested")
	}

	rows, err := s.pool.Query(ctx, `
		SELECT id, type, uri, duration_sec FROM assets WHERE id = ANY($1)`, assetIDs)
	if err != nil {
		return nil, fmt.Errorf("loading clips: %w", err)
	}
	defer rows.Close()

	type row struct {
		id       string
		assetTyp string
		uri      string
		duration *float64
	}
	found := make(map[string]row, len(assetIDs))
	for rows.Next() {
		var r row
		if err := rows.Scan(&r.id, &r.assetTyp, &r.uri, &r.duration); err != nil {
			return nil, fmt.Errorf("reading clip %s: %w", r.id, err)
		}
		found[r.id] = r
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("loading clips: %w", err)
	}

	clips := make([]Clip, 0, len(assetIDs))
	for i, id := range assetIDs {
		r, ok := found[id]
		if !ok {
			return nil, fmt.Errorf("clip %s not found: no registered asset with that id", id)
		}
		if r.assetTyp != "video" {
			return nil, fmt.Errorf("clip %s is a %s asset, expected a video", id, r.assetTyp)
		}
		clip := Clip{ID: r.id, AssetRef: r.uri, OrderIndex: i}
		if r.duration != nil {
			clip.DurationSec = *r.duration
		}
		clips = append(clips, clip)
	}
	return clips, nil
}

// CreateTimeline persists a timeline with its clips. The timeline keeps the
// order of the clips it was given.
func (s *Store) CreateTimeline(ctx context.Context, timeline *Timeline) error {
	if s == nil || s.pool == nil {
		return fmt.Errorf("production store has no database configured")
	}
	if timeline == nil || len(timeline.Clips) == 0 {
		return fmt.Errorf("timeline has no clips")
	}
	if timeline.ID == "" {
		timeline.ID = newID("tl")
	}

	tx, err := s.pool.Begin(ctx)
	if err != nil {
		return fmt.Errorf("starting transaction: %w", err)
	}
	defer func() { _ = tx.Rollback(ctx) }()

	if _, err := tx.Exec(ctx, `
		INSERT INTO timelines (id, name, status) VALUES ($1, $2, 'draft')`,
		timeline.ID, timeline.Name); err != nil {
		return fmt.Errorf("inserting timeline: %w", err)
	}
	for _, clip := range timeline.Clips {
		if _, err := tx.Exec(ctx, `
			INSERT INTO timeline_clips (id, timeline_id, asset_id, start_time, duration_sec, order_index)
			VALUES ($1, $2, $3, $4, $5, $6)`,
			newID("clip"), timeline.ID, clip.ID, clip.StartTime, clip.DurationSec, clip.OrderIndex); err != nil {
			return fmt.Errorf("inserting timeline clip %s: %w", clip.ID, err)
		}
	}
	if err := tx.Commit(ctx); err != nil {
		return fmt.Errorf("committing timeline: %w", err)
	}
	return nil
}

// SetTimelineStatus updates a timeline's lifecycle status.
func (s *Store) SetTimelineStatus(ctx context.Context, timelineID, status string) error {
	if s == nil || s.pool == nil {
		return fmt.Errorf("production store has no database configured")
	}
	tag, err := s.pool.Exec(ctx, `
		UPDATE timelines SET status = $2, updated_at = NOW() WHERE id = $1`, timelineID, status)
	if err != nil {
		return fmt.Errorf("updating timeline status: %w", err)
	}
	if tag.RowsAffected() == 0 {
		return fmt.Errorf("timeline %s not found", timelineID)
	}
	return nil
}

// GetTimeline loads a timeline with its clips in timeline order. A clip whose
// asset row is gone is reported instead of silently dropping the clip.
func (s *Store) GetTimeline(ctx context.Context, timelineID string) (*Timeline, error) {
	if s == nil || s.pool == nil {
		return nil, fmt.Errorf("production store has no database configured")
	}

	timeline := &Timeline{Clips: []Clip{}}
	err := s.pool.QueryRow(ctx, `SELECT id, name FROM timelines WHERE id = $1`, timelineID).
		Scan(&timeline.ID, &timeline.Name)
	if err != nil {
		if errors.Is(err, pgx.ErrNoRows) {
			return nil, fmt.Errorf("timeline %s not found", timelineID)
		}
		return nil, fmt.Errorf("loading timeline: %w", err)
	}

	rows, err := s.pool.Query(ctx, `
		SELECT c.id, a.uri, a.type, c.start_time, c.duration_sec, c.order_index
		FROM timeline_clips c
		LEFT JOIN assets a ON a.id = c.asset_id
		WHERE c.timeline_id = $1
		ORDER BY c.order_index ASC, c.id ASC`, timelineID)
	if err != nil {
		return nil, fmt.Errorf("loading timeline clips: %w", err)
	}
	defer rows.Close()

	for rows.Next() {
		var (
			clip     Clip
			assetURI *string
			assetTyp *string
			duration *float64
		)
		if err := rows.Scan(&clip.ID, &assetURI, &assetTyp, &clip.StartTime, &duration, &clip.OrderIndex); err != nil {
			return nil, fmt.Errorf("reading timeline clip: %w", err)
		}
		if assetURI == nil || assetTyp == nil {
			return nil, fmt.Errorf("timeline clip %s references an asset that no longer exists", clip.ID)
		}
		clip.AssetRef = *assetURI
		if duration != nil {
			clip.DurationSec = *duration
		}
		timeline.Clips = append(timeline.Clips, clip)
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("loading timeline clips: %w", err)
	}
	return timeline, nil
}

// RecordExport inserts or updates an export row. It is called once when the
// export is queued and again with the outcome.
func (s *Store) RecordExport(ctx context.Context, export *Export) error {
	if s == nil || s.pool == nil {
		return fmt.Errorf("production store has no database configured")
	}
	if export == nil || export.ID == "" {
		return fmt.Errorf("export needs an id")
	}
	if export.Status == "" {
		export.Status = "pending"
	}
	_, err := s.pool.Exec(ctx, `
		INSERT INTO exports (id, timeline_id, format, status, download_url)
		VALUES ($1, $2, $3, $4, $5)
		ON CONFLICT (id) DO UPDATE SET
			status = EXCLUDED.status,
			download_url = EXCLUDED.download_url,
			completed_at = CASE WHEN EXCLUDED.status = 'completed' THEN NOW() ELSE exports.completed_at END`,
		export.ID, export.TimelineID, export.Format, export.Status, export.DownloadURL)
	if err != nil {
		return fmt.Errorf("recording export: %w", err)
	}
	return nil
}
