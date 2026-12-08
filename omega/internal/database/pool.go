package database

import (
	"context"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"time"

	"github.com/jackc/pgx/v5/pgxpool"
)

// Pool wraps pgxpool.Pool with migration support and health checks.
type Pool struct {
	*pgxpool.Pool
	logger Logger
}

// Logger interface for database operations.
type Logger interface {
	Info(msg string, args ...any)
	Error(msg string, args ...any)
	Warn(msg string, args ...any)
}

// Config holds database connection configuration.
type Config struct {
	Host            string
	Port            int
	User            string
	Password        string
	DBName          string
	SSLMode         string
	MaxConns        int32
	MaxIdleConns    int32
	ConnMaxLifetime time.Duration
	ConnMaxIdleTime time.Duration
}

// NewPool creates a new database connection pool with migration support.
func NewPool(cfg Config, logger Logger) (*Pool, error) {
	dsn := fmt.Sprintf("host=%s port=%d user=%s password=%s dbname=%s sslmode=%s",
		cfg.Host, cfg.Port, cfg.User, cfg.Password, cfg.DBName, cfg.SSLMode)

	poolConfig, err := pgxpool.ParseConfig(dsn)
	if err != nil {
		return nil, fmt.Errorf("parsing database config: %w", err)
	}

	poolConfig.MaxConns = cfg.MaxConns
	poolConfig.MinConns = cfg.MaxIdleConns
	if cfg.ConnMaxLifetime > 0 {
		poolConfig.MaxConnLifetime = cfg.ConnMaxLifetime
	} else {
		poolConfig.MaxConnLifetime = time.Hour
	}
	if cfg.ConnMaxIdleTime > 0 {
		poolConfig.MaxConnIdleTime = cfg.ConnMaxIdleTime
	} else {
		poolConfig.MaxConnIdleTime = 30 * time.Minute
	}

	pool, err := pgxpool.NewWithConfig(context.Background(), poolConfig)
	if err != nil {
		return nil, fmt.Errorf("creating database pool: %w", err)
	}

	// Verify connection
	if err := pool.Ping(context.Background()); err != nil {
		pool.Close()
		return nil, fmt.Errorf("pinging database: %w", err)
	}

	return &Pool{Pool: pool, logger: logger}, nil
}

// Migrate runs all SQL migration files from the given directory in order.
func (p *Pool) Migrate(ctx context.Context, migrationsDir string) error {
	// Create migrations table if not exists
	createTable := `
	CREATE TABLE IF NOT EXISTS schema_migrations (
		version VARCHAR(255) PRIMARY KEY,
		applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
	)`
	if _, err := p.Exec(ctx, createTable); err != nil {
		return fmt.Errorf("creating migrations table: %w", err)
	}

	// Get already applied migrations
	applied := make(map[string]bool)
	rows, err := p.Query(ctx, "SELECT version FROM schema_migrations")
	if err != nil {
		return fmt.Errorf("querying applied migrations: %w", err)
	}
	defer rows.Close()
	for rows.Next() {
		var version string
		if err := rows.Scan(&version); err != nil {
			return fmt.Errorf("scanning migration version: %w", err)
		}
		applied[version] = true
	}

	// Read migration files
	migrationFiles, err := readMigrationFiles(migrationsDir)
	if err != nil {
		return fmt.Errorf("reading migration files: %w", err)
	}

	// Apply pending migrations
	for _, mf := range migrationFiles {
		if applied[mf.version] {
			p.logger.Info("skipping already applied migration", "version", mf.version)
			continue
		}

		p.logger.Info("applying migration", "version", mf.version, "file", mf.filename)

		tx, err := p.Begin(ctx)
		if err != nil {
			return fmt.Errorf("beginning migration transaction: %w", err)
		}

		if _, err := tx.Exec(ctx, mf.content); err != nil {
			tx.Rollback(ctx)
			return fmt.Errorf("applying migration %s: %w", mf.version, err)
		}

		if _, err := tx.Exec(ctx, "INSERT INTO schema_migrations (version) VALUES ($1)", mf.version); err != nil {
			tx.Rollback(ctx)
			return fmt.Errorf("recording migration %s: %w", mf.version, err)
		}

		if err := tx.Commit(ctx); err != nil {
			return fmt.Errorf("committing migration %s: %w", mf.version, err)
		}

		p.logger.Info("migration applied successfully", "version", mf.version)
	}

	return nil
}

// migrationFile represents a single migration file.
type migrationFile struct {
	version  string
	filename string
	content  string
}

func readMigrationFiles(dir string) ([]migrationFile, error) {
	entries, err := os.ReadDir(dir)
	if err != nil {
		if os.IsNotExist(err) {
			return nil, nil
		}
		return nil, err
	}

	var files []migrationFile
	for _, entry := range entries {
		if entry.IsDir() || !strings.HasSuffix(entry.Name(), ".sql") {
			continue
		}

		content, err := os.ReadFile(filepath.Join(dir, entry.Name()))
		if err != nil {
			return nil, err
		}

		// Extract version from filename (e.g., 001_initial_schema.sql -> 001)
		version := strings.TrimSuffix(entry.Name(), ".sql")
		if underscoreIdx := strings.Index(version, "_"); underscoreIdx > 0 {
			version = version[:underscoreIdx]
		}

		files = append(files, migrationFile{
			version:  version,
			filename: entry.Name(),
			content:  string(content),
		})
	}

	// Sort by version
	sort.Slice(files, func(i, j int) bool {
		return files[i].version < files[j].version
	})

	return files, nil
}

// Health checks database connectivity.
func (p *Pool) Health(ctx context.Context) error {
	return p.Ping(ctx)
}

// Close closes the connection pool.
func (p *Pool) Close() {
	p.Pool.Close()
}

// Ensure Pool implements required interfaces
var _ interface {
	Ping(context.Context) error
	Close()
} = (*Pool)(nil)

// var _ fs.ValidPath = migrationFile{} // Ensure fs package is used
var _ = fs.ValidPath
