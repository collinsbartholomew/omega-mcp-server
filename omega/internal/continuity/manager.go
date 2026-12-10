package continuity

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"sync/atomic"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgconn"
)

// Querier is the slice of the database API this manager uses. Both *pgx.Conn
// and *pgxpool.Pool satisfy it, and a pool must be used for anything serving
// concurrent requests (a pgx.Conn is not safe to share across goroutines).
type Querier interface {
	QueryRow(ctx context.Context, sql string, args ...any) pgx.Row
	Exec(ctx context.Context, sql string, args ...any) (pgconn.CommandTag, error)
}

type Manager struct {
	db Querier
}

// NewManager builds a continuity manager over the given database handle. A nil
// handle yields a manager whose methods report that no database is configured
// instead of panicking.
func NewManager(db Querier) *Manager {
	return &Manager{db: db}
}

func (m *Manager) ready() error {
	if m == nil || m.db == nil {
		return fmt.Errorf("continuity manager has no database configured")
	}
	return nil
}

// notFound reports whether an error means "no such row". pgx reports
// pgx.ErrNoRows, which is not the database/sql sentinel of the same name, so the
// comparison has to go through errors.Is.
func notFound(err error) bool {
	return errors.Is(err, pgx.ErrNoRows)
}

type CharacterRef struct {
	ID              string `json:"id"`
	Name            string `json:"name"`
	Description     string `json:"description"`
	FaceDescription string `json:"face_description"`
	HairDescription string `json:"hair_description"`
	BodyProportions string `json:"body_proportions"`
	AgeAppearance   string `json:"age_appearance"`
	Clothing        string `json:"clothing"`
	Locked          bool   `json:"locked"`
	Version         int    `json:"version"`
}

func (m *Manager) GetCharacterReference(ctx context.Context, characterID string) (*CharacterRef, error) {
	if err := m.ready(); err != nil {
		return nil, err
	}
	query := `SELECT id, name, description, face_description, hair_description, body_proportions, age_appearance, clothing, locked, version
			  FROM character_references WHERE id = $1`
	row := m.db.QueryRow(ctx, query, characterID)

	var ref CharacterRef
	var locked bool
	err := row.Scan(&ref.ID, &ref.Name, &ref.Description, &ref.FaceDescription, &ref.HairDescription,
		&ref.BodyProportions, &ref.AgeAppearance, &ref.Clothing, &locked, &ref.Version)
	if err != nil {
		if notFound(err) {
			return nil, fmt.Errorf("character reference %s not found", characterID)
		}
		return nil, err
	}
	ref.Locked = locked
	return &ref, nil
}

func (m *Manager) CreateCharacterReference(ctx context.Context, ref *CharacterRef) error {
	if err := m.ready(); err != nil {
		return err
	}
	query := `INSERT INTO character_references (id, name, description, face_description, hair_description, body_proportions, age_appearance, clothing, locked, version)
			  VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)`
	_, err := m.db.Exec(ctx, query, ref.ID, ref.Name, ref.Description, ref.FaceDescription, ref.HairDescription,
		ref.BodyProportions, ref.AgeAppearance, ref.Clothing, ref.Locked, ref.Version)
	return err
}

func (m *Manager) LockCharacter(ctx context.Context, characterID string) error {
	if err := m.ready(); err != nil {
		return err
	}
	query := `UPDATE character_references SET locked = TRUE, updated_at = NOW() WHERE id = $1`
	_, err := m.db.Exec(ctx, query, characterID)
	return err
}

type ContinuityCheckResult struct {
	ShotID     string   `json:"shot_id"`
	NextShotID string   `json:"next_shot_id"`
	Consistent bool     `json:"consistent"`
	Issues     []string `json:"issues"`
}

func (m *Manager) CheckContinuity(ctx context.Context, shotID, nextShotID string) (*ContinuityCheckResult, error) {
	if err := m.ready(); err != nil {
		return nil, err
	}
	result := &ContinuityCheckResult{
		ShotID:     shotID,
		NextShotID: nextShotID,
		Consistent: true,
		Issues:     []string{},
	}

	// Load scene specs for both shots
	currentSpec, err := m.getSceneSpec(ctx, shotID)
	if err != nil {
		result.Consistent = false
		result.Issues = append(result.Issues, fmt.Sprintf("shot %s: %v", shotID, err))
	}

	nextSpec, err := m.getSceneSpec(ctx, nextShotID)
	if err != nil {
		result.Consistent = false
		result.Issues = append(result.Issues, fmt.Sprintf("shot %s: %v", nextShotID, err))
	}

	if currentSpec != nil && nextSpec != nil {
		// Compare end state of current with start state of next
		if currentSpec.EndState != nextSpec.StartState {
			result.Consistent = false
			result.Issues = append(result.Issues,
				fmt.Sprintf("continuity mismatch: shot %s end state (%s) != shot %s start state (%s)",
					shotID, currentSpec.EndState, nextShotID, nextSpec.StartState))
		}
	}

	// Persist the check
	issuesJSON, _ := json.Marshal(result.Issues)
	checkID := genID()
	query := `INSERT INTO continuity_checks (id, shot_id, next_shot_id, consistent, issues, checked_at)
			  VALUES ($1, $2, $3, $4, $5, NOW())`
	_, err = m.db.Exec(ctx, query, checkID, shotID, nextShotID, result.Consistent, issuesJSON)
	if err != nil {
		return nil, err
	}

	return result, nil
}

func (m *Manager) getSceneSpec(ctx context.Context, shotID string) (*SceneSpec, error) {
	query := `SELECT id, shot_id, start_state, end_state, camera_position, motion, continuity_req
			  FROM scene_specs WHERE shot_id = $1`
	row := m.db.QueryRow(ctx, query, shotID)

	var spec SceneSpec
	err := row.Scan(&spec.ID, &spec.ShotID, &spec.StartState, &spec.EndState, &spec.CameraPosition,
		&spec.Motion, &spec.ContinuityReq)
	if err != nil {
		return nil, err
	}
	return &spec, nil
}

// GetSceneSpec returns the persisted scene specification for a shot.
func (m *Manager) GetSceneSpec(ctx context.Context, shotID string) (*SceneSpec, error) {
	if err := m.ready(); err != nil {
		return nil, err
	}
	spec, err := m.getSceneSpec(ctx, shotID)
	if err != nil {
		if notFound(err) {
			return nil, fmt.Errorf("scene specification for shot %s not found", shotID)
		}
		return nil, err
	}
	return spec, nil
}

type SceneSpec struct {
	ID             string `json:"id"`
	ShotID         string `json:"shot_id"`
	StartState     string `json:"start_state"`
	EndState       string `json:"end_state"`
	CameraPosition string `json:"camera_position"`
	Motion         string `json:"motion"`
	ContinuityReq  string `json:"continuity_req"`
}

func (m *Manager) CreateSceneSpec(ctx context.Context, spec *SceneSpec) error {
	if err := m.ready(); err != nil {
		return err
	}
	query := `INSERT INTO scene_specs (id, shot_id, start_state, end_state, camera_position, motion, continuity_req)
			  VALUES ($1, $2, $3, $4, $5, $6, $7)`
	_, err := m.db.Exec(ctx, query, spec.ID, spec.ShotID, spec.StartState, spec.EndState,
		spec.CameraPosition, spec.Motion, spec.ContinuityReq)
	return err
}

func genID() string {
	// Simple ID generation - in production use uuid
	return fmt.Sprintf("cc_%s", hashStr(shotIDCounter()))
}

var counter atomic.Uint64

func shotIDCounter() int {
	return int(counter.Add(1))
}

func hashStr(n int) string {
	return fmt.Sprintf("%06d", n)
}
