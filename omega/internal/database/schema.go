package database

import (
	"context"
	"fmt"
	"path/filepath"
)

type Schema struct {
	pool *Pool
}

func NewSchema(pool *Pool) *Schema {
	return &Schema{pool: pool}
}

func (s *Schema) Migrate(ctx context.Context) error {
	// Apply migration files from the migrations directory
	migrationsDir := filepath.Join("migrations")
	if err := s.pool.Migrate(ctx, migrationsDir); err != nil {
		return fmt.Errorf("applying migrations: %w", err)
	}

	// Validate that required tables exist after migrations
	requiredTables := []string{
		"generation_jobs",
		"assets",
		"character_references",
		"environment_references",
		"scene_specs",
		"continuity_checks",
		"timelines",
		"timeline_clips",
		"exports",
	}

	for _, table := range requiredTables {
		var exists bool
		query := `SELECT EXISTS (SELECT FROM information_schema.tables WHERE table_name = $1)`
		err := s.pool.QueryRow(ctx, query, table).Scan(&exists)
		if err != nil {
			return fmt.Errorf("checking table %s: %w", table, err)
		}
		if !exists {
			return fmt.Errorf("required table %s does not exist after migrations", table)
		}
	}
	return nil
}
