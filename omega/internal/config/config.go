package config

import (
	"fmt"
	"os"
	"strconv"
	"time"

	"omega/internal/settings"
)

var errInvalidConfig = fmt.Errorf("invalid configuration")

// ValidationError describes a single invalid config field.
type ValidationError struct {
	Field  string
	Reason string
	Got    any
}

func (e *ValidationError) Error() string {
	return fmt.Sprintf("config.%s: %s (got %v)", e.Field, e.Reason, e.Got)
}

func (e *ValidationError) Unwrap() error { return errInvalidConfig }

type Config struct {
	Server   ServerConfig
	Database DatabaseConfig
	Storage  StorageConfig
	NVIDIA   NVIDIAConfig
	MCP      MCPConfig
	Job      JobConfig
	Memory   MemoryConfig
}

// MemoryConfig mirrors the shared settings memory section for the MCP server.
type MemoryConfig struct {
	Enabled    bool
	Dir        string
	Redact     bool
	AfterTurns int
	TokenPct   int
	TokenLimit int
	KeepTurns  int
	ToolCap    int64
	Strategy   string
	Model      string
}

type ServerConfig struct {
	Host         string
	Port         int
	ReadTimeout  time.Duration
	WriteTimeout time.Duration
}

type DatabaseConfig struct {
	Host         string
	Port         int
	User         string
	Password     string
	DBName       string
	SSLMode      string
	MaxConns     int32
	MaxIdleConns int32
}

type StorageConfig struct {
	Endpoint        string
	AccessKeyID     string
	SecretAccessKey string
	Bucket          string
	Region          string
	UseSSL          bool
}

type NVIDIAConfig struct {
	APIKey     string
	APIKeys    []string // Multiple keys from NVIDIA_API_KEY_1/2/3, falls back to NVIDIA_API_KEY
	BaseURL    string
	Timeout    time.Duration
	MaxRetries int
}

type MCPConfig struct {
	Enabled       bool
	Models        []string
	Name          string
	Version       string
	Transport     string // "stdio" or "http"
	ToolOutputCap int
}

type JobConfig struct {
	WorkerCount      int
	QueueSize        int
	MaxRetries       int
	RetryDelay       time.Duration
	JobTimeout       time.Duration
	ConcurrencyLimit int
}

func Load() (*Config, error) {
	// When a shared settings file exists it is the source of truth: it already
	// carries defaults plus file plus environment overrides. Deployments with
	// no file keep working exactly as before (env only).
	if path := settings.Path(os.Getenv); path != "" {
		if _, err := os.Stat(path); err == nil {
			loaded, loadErr := settings.Load(path, os.Getenv)
			if loadErr != nil {
				return nil, loadErr
			}
			return FromSettings(loaded), nil
		}
	}

	cfg := &Config{
		Server: ServerConfig{
			Host:         getEnv("SERVER_HOST", "0.0.0.0"),
			Port:         getEnvInt("SERVER_PORT", 8080),
			ReadTimeout:  getEnvDuration("SERVER_READ_TIMEOUT", 30*time.Second),
			WriteTimeout: getEnvDuration("SERVER_WRITE_TIMEOUT", 30*time.Second),
		},
		Database: DatabaseConfig{
			Host:         getEnv("DB_HOST", "localhost"),
			Port:         getEnvInt("DB_PORT", 5432),
			User:         getEnv("DB_USER", "omega"),
			Password:     getEnv("DB_PASSWORD", ""),
			DBName:       getEnv("DB_NAME", "omega_production"),
			SSLMode:      getEnv("DB_SSL_MODE", "disable"),
			MaxConns:     getEnvInt32("DB_MAX_CONNS", 25),
			MaxIdleConns: getEnvInt32("DB_MAX_IDLE_CONNS", 5),
		},
		Storage: StorageConfig{
			Endpoint:        getEnv("STORAGE_ENDPOINT", "localhost:9000"),
			AccessKeyID:     getEnv("STORAGE_ACCESS_KEY", ""),
			SecretAccessKey: getEnv("STORAGE_SECRET_KEY", ""),
			Bucket:          getEnv("STORAGE_BUCKET", "omega-assets"),
			Region:          getEnv("STORAGE_REGION", "us-east-1"),
			UseSSL:          getEnvBool("STORAGE_USE_SSL", false),
		},
		NVIDIA: NVIDIAConfig{
			APIKey:     getEnv("NVIDIA_API_KEY", ""),
			APIKeys:    loadNVIDIAKeyPool(),
			BaseURL:    getEnv("NVIDIA_BASE_URL", "https://ai.api.nvidia.com"),
			Timeout:    getEnvDuration("NVIDIA_TIMEOUT", 120*time.Second),
			MaxRetries: getEnvInt("NVIDIA_MAX_RETRIES", 3),
		},
		MCP: MCPConfig{
			Name:          getEnv("MCP_SERVER_NAME", "omega-media-mcp"),
			Version:       getEnv("MCP_SERVER_VERSION", "1.0.0"),
			Transport:     getEnv("MCP_TRANSPORT", "stdio"),
			ToolOutputCap: getEnvInt("OMEGA_MCP_TOOL_OUTPUT_CAP", 30000),
			Enabled:       getEnvBool("OMEGA_MCP_ENABLED", true),
		},
		Memory: func() MemoryConfig {
			defaults := settings.Defaults("").Memory
			cfg := memoryConfigFromSettings(defaults)
			if v := os.Getenv("OMEGA_MEMORY_ENABLED"); v != "" {
				if parsed, err := strconv.ParseBool(v); err == nil {
					cfg.Enabled = parsed
				}
			}
			if v := os.Getenv("OMEGA_MEMORY_DIR"); v != "" {
				cfg.Dir = v
			}
			return cfg
		}(),
		Job: JobConfig{
			WorkerCount:      getEnvInt("JOB_WORKER_COUNT", 4),
			QueueSize:        getEnvInt("JOB_QUEUE_SIZE", 100),
			MaxRetries:       getEnvInt("JOB_MAX_RETRIES", 3),
			RetryDelay:       getEnvDuration("JOB_RETRY_DELAY", 5*time.Second),
			JobTimeout:       getEnvDuration("JOB_TIMEOUT", 3600*time.Second),
			ConcurrencyLimit: getEnvInt("JOB_CONCURRENCY_LIMIT", 10),
		},
	}

	if err := cfg.Validate(); err != nil {
		return nil, err
	}
	return cfg, nil
}

// FromSettings maps the shared settings file onto the API/worker/media-mcp
// configuration.
func FromSettings(s settings.Settings) *Config {
	return &Config{
		Server: ServerConfig{
			Host:         s.Server.Host,
			Port:         s.Server.Port,
			ReadTimeout:  time.Duration(s.Server.ReadTimeout),
			WriteTimeout: time.Duration(s.Server.WriteTimeout),
		},
		Database: DatabaseConfig{
			Host:         s.Database.Host,
			Port:         s.Database.Port,
			User:         s.Database.User,
			Password:     s.Database.Password,
			DBName:       s.Database.Name,
			SSLMode:      s.Database.SSLMode,
			MaxConns:     s.Database.MaxConns,
			MaxIdleConns: s.Database.MaxIdleConns,
		},
		Storage: StorageConfig{
			Endpoint:        s.Storage.Endpoint,
			AccessKeyID:     s.Storage.AccessKey,
			SecretAccessKey: s.Storage.SecretKey,
			Bucket:          s.Storage.Bucket,
			Region:          s.Storage.Region,
			UseSSL:          s.Storage.UseSSL,
		},
		NVIDIA: NVIDIAConfig{
			APIKey:     s.NVIDIA.APIKey,
			APIKeys:    loadNVIDIAKeyPool(),
			BaseURL:    s.NVIDIA.BaseURL,
			Timeout:    time.Duration(s.NVIDIA.Timeout),
			MaxRetries: s.NVIDIA.MaxRetries,
		},
		MCP: MCPConfig{
			Name:          s.MCP.Name,
			Version:       s.MCP.Version,
			Transport:     s.MCP.Transport,
			ToolOutputCap: s.MCP.ToolOutputCap,
			Enabled:       s.MCP.Enabled,
			Models:        append([]string(nil), s.MCP.Models...),
		},
		Memory: memoryConfigFromSettings(s.Memory),
		Job: JobConfig{
			WorkerCount:      s.Job.WorkerCount,
			QueueSize:        s.Job.QueueSize,
			MaxRetries:       s.Job.MaxRetries,
			RetryDelay:       time.Duration(s.Job.RetryDelay),
			JobTimeout:       time.Duration(s.Job.Timeout),
			ConcurrencyLimit: s.Job.ConcurrencyLimit,
		},
	}
}

func memoryConfigFromSettings(m settings.Memory) MemoryConfig {
	return MemoryConfig{
		Enabled: m.Enabled, Dir: m.Dir, Redact: m.Redact,
		AfterTurns: m.Compaction.AfterTurns, TokenPct: m.Compaction.TokenBudgetPct,
		TokenLimit: m.Compaction.TokenBudget, KeepTurns: m.Compaction.KeepTurns,
		ToolCap: m.Compaction.ToolOutputCap, Strategy: m.Compaction.Strategy, Model: m.Compaction.Model,
	}
}

// Validate checks required fields and sane ranges. Returns the first error found.
func (c *Config) Validate() error {
	if c.Server.Port < 1 || c.Server.Port > 65535 {
		return &ValidationError{Field: "Server.Port", Reason: "must be between 1 and 65535", Got: c.Server.Port}
	}
	if c.Database.Host == "" {
		return &ValidationError{Field: "Database.Host", Reason: "must not be empty", Got: c.Database.Host}
	}
	if c.Database.User == "" {
		return &ValidationError{Field: "Database.User", Reason: "must not be empty", Got: c.Database.User}
	}
	if c.Database.DBName == "" {
		return &ValidationError{Field: "Database.DBName", Reason: "must not be empty", Got: c.Database.DBName}
	}
	if c.Job.WorkerCount < 1 {
		return &ValidationError{Field: "Job.WorkerCount", Reason: "must be >= 1", Got: c.Job.WorkerCount}
	}
	if c.Job.QueueSize < 1 {
		return &ValidationError{Field: "Job.QueueSize", Reason: "must be >= 1", Got: c.Job.QueueSize}
	}
	if c.Job.JobTimeout <= 0 {
		return &ValidationError{Field: "Job.JobTimeout", Reason: "must be positive", Got: c.Job.JobTimeout}
	}
	switch c.MCP.Transport {
	case "stdio", "http":
	default:
		return &ValidationError{Field: "MCP.Transport", Reason: `must be "stdio" or "http"`, Got: c.MCP.Transport}
	}
	// In production mode require the NVIDIA key; dev may run without it (mock provider).
	if os.Getenv("OMEGA_ENV") == "production" && c.NVIDIA.APIKey == "" {
		return &ValidationError{Field: "NVIDIA.APIKey", Reason: "required in production", Got: "<redacted>"}
	}
	if c.NVIDIA.Timeout <= 0 {
		return &ValidationError{Field: "NVIDIA.Timeout", Reason: "must be positive", Got: c.NVIDIA.Timeout}
	}
	if c.Storage.Endpoint == "" {
		return &ValidationError{Field: "Storage.Endpoint", Reason: "must not be empty", Got: c.Storage.Endpoint}
	}
	if c.Storage.Bucket == "" {
		return &ValidationError{Field: "Storage.Bucket", Reason: "must not be empty", Got: c.Storage.Bucket}
	}
	return nil
}

func getEnv(key, defaultVal string) string {
	if v := os.Getenv(key); v != "" {
		return v
	}
	return defaultVal
}

func getEnvInt(key string, defaultVal int) int {
	if v := os.Getenv(key); v != "" {
		if n, err := strconv.Atoi(v); err == nil {
			return n
		}
	}
	return defaultVal
}

func getEnvInt32(key string, defaultVal int32) int32 {
	return int32(getEnvInt(key, int(defaultVal)))
}

func getEnvBool(key string, defaultVal bool) bool {
	if v := os.Getenv(key); v != "" {
		if b, err := strconv.ParseBool(v); err == nil {
			return b
		}
	}
	return defaultVal
}

// loadNVIDIAKeyPool reads NVIDIA_API_KEY_1/2/3 env vars, falling back to
// NVIDIA_API_KEY if no numbered keys are set.
func loadNVIDIAKeyPool() []string {
	var keys []string
	for i := 1; i <= 3; i++ {
		if k := os.Getenv(fmt.Sprintf("NVIDIA_API_KEY_%d", i)); k != "" {
			keys = append(keys, k)
		}
	}
	if len(keys) == 0 {
		if k := os.Getenv("NVIDIA_API_KEY"); k != "" {
			keys = append(keys, k)
		}
	}
	return keys
}

func getEnvDuration(key string, defaultVal time.Duration) time.Duration {
	if v := os.Getenv(key); v != "" {
		if d, err := time.ParseDuration(v); err == nil {
			return d
		}
	}
	return defaultVal
}
