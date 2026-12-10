package mcp

import (
	"context"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"strings"

	"omega/internal/continuity"
	"omega/internal/production"
)

// ProductionStore is the persistence the production tools need: the asset
// library, the timelines built from it and the exports taken from them. The
// production package implements it over Postgres; without it the tools report
// that the data is unavailable instead of inventing it.
type ProductionStore interface {
	RegisterAsset(ctx context.Context, asset production.Asset) (string, error)
	SetAssetApproved(ctx context.Context, assetID string, approved bool) error
	VideoClips(ctx context.Context, assetIDs []string) ([]production.Clip, error)
	CreateTimeline(ctx context.Context, timeline *production.Timeline) error
	SetTimelineStatus(ctx context.Context, timelineID, status string) error
	GetTimeline(ctx context.Context, timelineID string) (*production.Timeline, error)
	RecordExport(ctx context.Context, export *production.Export) error
}

// ContinuityStore is the character/scene side of the pipeline. The continuity
// package's Manager implements it over Postgres.
type ContinuityStore interface {
	GetCharacterReference(ctx context.Context, characterID string) (*continuity.CharacterRef, error)
	GetSceneSpec(ctx context.Context, shotID string) (*continuity.SceneSpec, error)
	CheckContinuity(ctx context.Context, shotID, nextShotID string) (*continuity.ContinuityCheckResult, error)
}

// MediaEngine is the ffmpeg side of the pipeline: assembling and exporting
// timelines and reading what a file actually is.
type MediaEngine interface {
	AssembleTimeline(ctx context.Context, timeline *production.Timeline, outputPath string) error
	ExportVideo(ctx context.Context, timeline *production.Timeline, config production.ExportConfig, outputPath string) error
	GetMediaInfo(ctx context.Context, path string) (map[string]any, error)
}

// errUnavailable explains that a tool cannot run because the API it needs is not
// configured. The service runs without a database, so this is a normal state
// for it, not a crash.
func errUnavailable(tool, dependency string) error {
	return fmt.Errorf("%s needs %s, which is not configured: this server is running without persistence", tool, dependency)
}

// knownAssetTypes are the asset types the production library records.
var knownAssetTypes = map[string]bool{
	"image": true,
	"video": true,
	"audio": true,
	"3d":    true,
}

// newID returns a random, unguessable identifier for a generated artefact.
func newID(prefix string) string {
	b := make([]byte, 8)
	if _, err := rand.Read(b); err != nil {
		return fmt.Sprintf("%s_unknown", prefix)
	}
	return prefix + "_" + hex.EncodeToString(b)
}

// parseMetadata accepts the metadata string the tool was given. A JSON object
// is stored as-is; anything else is kept verbatim so nothing the caller sent is
// silently dropped.
func parseMetadata(raw string) (map[string]any, error) {
	if strings.TrimSpace(raw) == "" {
		return map[string]any{}, nil
	}
	var decoded map[string]any
	if err := json.Unmarshal([]byte(raw), &decoded); err != nil {
		return map[string]any{"raw": raw}, nil
	}
	return decoded, nil
}
