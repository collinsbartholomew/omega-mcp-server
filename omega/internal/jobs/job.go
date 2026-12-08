package jobs

import (
	"context"
	"database/sql"
	"encoding/json"
	"fmt"
	"log/slog"
	"sync"
	"time"

	"github.com/google/uuid"
	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"
	"omega/internal/circuit"
	"omega/internal/providers/adapters"
	"omega/internal/providers/registry"
)

type JobStatus string

const (
	JobStatusPending   JobStatus = "pending"
	JobStatusQueued    JobStatus = "queued"
	JobStatusRunning   JobStatus = "running"
	JobStatusCompleted JobStatus = "completed"
	JobStatusFailed    JobStatus = "failed"
	JobStatusCancelled JobStatus = "cancelled"
)

type Job struct {
	mu             sync.Mutex                  // protects Status, UpdatedAt, Error, Result fields
	ID             string                      `json:"id"`
	ModelID        string                      `json:"model_id"`
	Category       registry.ModelCategory      `json:"category"`
	Status         JobStatus                   `json:"status"`
	Request        *adapters.GenerationRequest `json:"request"`
	Result         *adapters.GenerationResult  `json:"result,omitempty"`
	Error          string                      `json:"error,omitempty"`
	CreatedAt      time.Time                   `json:"created_at"`
	UpdatedAt      time.Time                   `json:"updated_at"`
	StartedAt      *time.Time                  `json:"started_at,omitempty"`
	CompletedAt    *time.Time                  `json:"completed_at,omitempty"`
	RetryCount     int                         `json:"retry_count"`
	MaxRetries     int                         `json:"max_retries"`
	Priority       int                         `json:"priority"`
	IdempotencyKey string                      `json:"idempotency_key,omitempty"`
}

// JobManager is the interface for job orchestrators (DB-backed or in-memory).
type JobManager interface {
	Submit(ctx context.Context, req *adapters.GenerationRequest) (*Job, error)
	GetStatus(ctx context.Context, jobID string) (*Job, error)
	Cancel(ctx context.Context, jobID string) error
	Retry(ctx context.Context, jobID string) (*Job, error)
	GetResult(ctx context.Context, jobID string) (*adapters.GenerationResult, error)
	RegisterProvider(name string, p adapters.Provider)
	Start(ctx context.Context)
}

// Verify both implement the interface
var (
	_ JobManager = (*Orchestrator)(nil)
	_ JobManager = (*InMemoryOrchestrator)(nil)
)

type Orchestrator struct {
	db        *pgxpool.Pool
	workers   int
	queue     chan *Job
	mu        sync.Mutex
	jobs      map[string]*Job
	providers map[string]adapters.Provider
	breakers  map[string]*circuit.Breaker
	logger    *slog.Logger
}

func NewOrchestrator(db *pgxpool.Pool, workerCount int, logger *slog.Logger) *Orchestrator {
	return &Orchestrator{
		db:        db,
		workers:   workerCount,
		queue:     make(chan *Job, 100),
		jobs:      make(map[string]*Job),
		providers: make(map[string]adapters.Provider),
		breakers:  make(map[string]*circuit.Breaker),
		logger:    logger,
	}
}

func (o *Orchestrator) RegisterProvider(name string, p adapters.Provider) {
	o.mu.Lock()
	o.providers[name] = p
	o.breakers[name] = circuit.NewBreaker(circuit.DefaultConfig(name), o.logger)
	o.mu.Unlock()
}

func (o *Orchestrator) Submit(ctx context.Context, req *adapters.GenerationRequest) (*Job, error) {
	model, ok := registry.GlobalRegistry.Get(req.ModelID)
	if !ok {
		return nil, fmt.Errorf("model %s not found in registry", req.ModelID)
	}

	job := &Job{
		ID:             uuid.NewString(),
		ModelID:        req.ModelID,
		Category:       model.Category,
		Status:         JobStatusPending,
		Request:        req,
		CreatedAt:      time.Now(),
		UpdatedAt:      time.Now(),
		MaxRetries:     3,
		Priority:       0,
		IdempotencyKey: req.IdempotencyKey,
	}

	// Persist to database with idempotency dedup
	reqJSON, _ := json.Marshal(req)
	if job.IdempotencyKey != "" {
		// Idempotent insert: if same key exists, return the original job
		query := `INSERT INTO generation_jobs (id, model_id, category, status, request, created_at, updated_at, max_retries, priority, idempotency_key)
			  VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
			  ON CONFLICT (idempotency_key) DO NOTHING RETURNING id, model_id, category, status, created_at, updated_at, max_retries, priority`
		var existingID, existingModelID, existingCategory, existingStatus string
		var existingCreatedAt, existingUpdatedAt time.Time
		var existingMaxRetries, existingPriority int
		err := o.db.QueryRow(ctx, query, job.ID, job.ModelID, string(job.Category), string(job.Status),
			reqJSON, job.CreatedAt, job.UpdatedAt, job.MaxRetries, job.Priority, job.IdempotencyKey).
			Scan(&existingID, &existingModelID, &existingCategory, &existingStatus,
				&existingCreatedAt, &existingUpdatedAt, &existingMaxRetries, &existingPriority)
		if err == nil {
			// Duplicate idempotency key - return existing job
			return &Job{
				ID:             existingID,
				ModelID:        existingModelID,
				Category:       registry.ModelCategory(existingCategory),
				Status:         JobStatus(existingStatus),
				CreatedAt:      existingCreatedAt,
				UpdatedAt:      existingUpdatedAt,
				MaxRetries:     existingMaxRetries,
				Priority:       existingPriority,
				IdempotencyKey: job.IdempotencyKey,
			}, nil
		}
		// If not a duplicate (no rows returned or other error), fall through to regular insert
	} else {
		query := `INSERT INTO generation_jobs (id, model_id, category, status, request, created_at, updated_at, max_retries, priority)
			  VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)`
		_, err := o.db.Exec(ctx, query, job.ID, job.ModelID, string(job.Category), string(job.Status),
			reqJSON, job.CreatedAt, job.UpdatedAt, job.MaxRetries, job.Priority)
		if err != nil {
			return nil, fmt.Errorf("persisting job: %w", err)
		}
	}

	o.mu.Lock()
	o.jobs[job.ID] = job
	o.mu.Unlock()

	select {
	case o.queue <- job:
		return job, nil
	case <-ctx.Done():
		return nil, ctx.Err()
	}
}

func (o *Orchestrator) GetStatus(ctx context.Context, jobID string) (*Job, error) {
	o.mu.Lock()
	job, ok := o.jobs[jobID]
	o.mu.Unlock()
	if ok {
		return job, nil
	}

	// Fall back to database
	query := `SELECT id, model_id, category, status, request, result, error, created_at, updated_at, started_at, completed_at, retry_count, max_retries, priority
			  FROM generation_jobs WHERE id = $1`
	row := o.db.QueryRow(ctx, query, jobID)
	return o.scanJob(row)
}

func (o *Orchestrator) Cancel(ctx context.Context, jobID string) error {
	o.mu.Lock()
	job, ok := o.jobs[jobID]
	o.mu.Unlock()
	if !ok {
		return fmt.Errorf("job %s not found", jobID)
	}

	if job.Status == JobStatusCompleted || job.Status == JobStatusFailed || job.Status == JobStatusCancelled {
		return fmt.Errorf("cannot cancel job with status %s", job.Status)
	}

	job.mu.Lock()
	job.Status = JobStatusCancelled
	job.UpdatedAt = time.Now()
	job.mu.Unlock()

	query := `UPDATE generation_jobs SET status = $1, updated_at = $2 WHERE id = $3`
	_, err := o.db.Exec(ctx, query, string(job.Status), job.UpdatedAt, jobID)
	if err != nil {
		return fmt.Errorf("updating job status: %w", err)
	}

	return nil
}

func (o *Orchestrator) Retry(ctx context.Context, jobID string) (*Job, error) {
	job, err := o.GetStatus(ctx, jobID)
	if err != nil {
		return nil, err
	}

	if job.Status != JobStatusFailed {
		return nil, fmt.Errorf("only failed jobs can be retried")
	}

	job.RetryCount++
	if job.RetryCount > job.MaxRetries {
		return nil, fmt.Errorf("job %s has exceeded max retries", jobID)
	}

	job.Status = JobStatusPending
	job.UpdatedAt = time.Now()
	job.Error = ""

	query := `UPDATE generation_jobs SET status = $1, updated_at = $2, retry_count = $3, error = $4 WHERE id = $5`
	_, err = o.db.Exec(ctx, query, string(job.Status), job.UpdatedAt, job.RetryCount, job.Error, jobID)
	if err != nil {
		return nil, fmt.Errorf("updating job for retry: %w", err)
	}

	o.mu.Lock()
	o.jobs[jobID] = job
	o.mu.Unlock()

	select {
	case o.queue <- job:
		return job, nil
	case <-ctx.Done():
		return nil, ctx.Err()
	}
}

func (o *Orchestrator) GetResult(ctx context.Context, jobID string) (*adapters.GenerationResult, error) {
	job, err := o.GetStatus(ctx, jobID)
	if err != nil {
		return nil, err
	}
	if job.Result == nil {
		return nil, fmt.Errorf("no result available for job %s", jobID)
	}
	return job.Result, nil
}

func (o *Orchestrator) Start(ctx context.Context) {
	for i := 0; i < o.workers; i++ {
		go o.worker(ctx, i)
	}
}

func (o *Orchestrator) worker(ctx context.Context, id int) {
	for {
		select {
		case <-ctx.Done():
			return
		case job := <-o.queue:
			o.processJob(ctx, job)
		}
	}
}

func (o *Orchestrator) processJob(ctx context.Context, job *Job) {
	job.Status = JobStatusRunning
	now := time.Now()
	job.StartedAt = &now
	job.UpdatedAt = now

	o.updateJobStatus(ctx, job)

	// Find provider for this model
	model, ok := registry.GlobalRegistry.Get(job.ModelID)
	if !ok {
		o.failJob(ctx, job, fmt.Errorf("model %s not found in registry", job.ModelID))
		return
	}

	providerName := model.Provider
	provider, ok := o.providers[providerName]
	if !ok {
		o.failJob(ctx, job, fmt.Errorf("provider %s not registered", providerName))
		return
	}

	var err error
	err = o.breakers[providerName].Execute(func() error {
		result, genErr := provider.Generate(ctx, job.Request)
		if genErr != nil {
			return genErr
		}
		job.Result = result
		return nil
	})
	if err != nil {
		o.failJob(ctx, job, err)
		return
	}

	job.Status = JobStatusCompleted
	completedAt := time.Now()
	job.CompletedAt = &completedAt
	job.UpdatedAt = completedAt

	o.updateJobStatus(ctx, job)
}

func (o *Orchestrator) failJob(ctx context.Context, job *Job, err error) {
	job.Status = JobStatusFailed
	job.Error = err.Error()
	now := time.Now()
	job.UpdatedAt = now
	if job.CompletedAt == nil {
		job.CompletedAt = &now
	}

	o.updateJobStatus(ctx, job)
}

func (o *Orchestrator) updateJobStatus(ctx context.Context, job *Job) {
	o.mu.Lock()
	o.jobs[job.ID] = job
	o.mu.Unlock()

	query := `UPDATE generation_jobs SET status = $1, updated_at = $2, started_at = $3, completed_at = $4, retry_count = $5, error = $6, idempotency_key = $7 WHERE id = $8`
	resultJSON, _ := json.Marshal(job.Result)
	_, err := o.db.Exec(ctx, query, string(job.Status), job.UpdatedAt, job.StartedAt, job.CompletedAt, job.RetryCount, job.Error, job.IdempotencyKey, job.ID)
	if err != nil {
		// Log but don't fail - in-memory state is primary
		_ = resultJSON
		_ = err
	}
}

func (o *Orchestrator) scanJob(row pgx.Row) (*Job, error) {
	var job Job
	var category, status string
	var requestJSON, resultJSON []byte
	var errorStr sql.NullString
	var startedAt, completedAt *time.Time

	err := row.Scan(
		&job.ID, &job.ModelID, &category, &status, &requestJSON,
		&resultJSON, &errorStr, &job.CreatedAt, &job.UpdatedAt,
		&startedAt, &completedAt, &job.RetryCount, &job.MaxRetries, &job.Priority,
		&job.IdempotencyKey,
	)
	if err != nil {
		return nil, err
	}

	job.Category = registry.ModelCategory(category)
	job.Status = JobStatus(status)
	job.StartedAt = startedAt
	job.CompletedAt = completedAt
	if errorStr.Valid {
		job.Error = errorStr.String
	}

	if len(requestJSON) > 0 {
		json.Unmarshal(requestJSON, &job.Request)
	}
	if len(resultJSON) > 0 {
		json.Unmarshal(resultJSON, &job.Result)
	}

	return &job, nil
}

// InMemoryOrchestrator is a job orchestrator that uses in-memory storage
// instead of PostgreSQL. It is useful for development and testing without a DB.
type InMemoryOrchestrator struct {
	workers   int
	queue     chan *Job
	mu        sync.Mutex
	jobs      map[string]*Job
	providers map[string]adapters.Provider
}

func NewInMemoryOrchestrator(workerCount int) *InMemoryOrchestrator {
	return &InMemoryOrchestrator{
		workers:   workerCount,
		queue:     make(chan *Job, 100),
		jobs:      make(map[string]*Job),
		providers: make(map[string]adapters.Provider),
	}
}

// Name returns the orchestrator name
func (o *InMemoryOrchestrator) Name() string {
	return "in-memory"
}

// RegisterProvider registers a provider for job dispatch
func (o *InMemoryOrchestrator) RegisterProvider(name string, p adapters.Provider) {
	o.mu.Lock()
	defer o.mu.Unlock()
	o.providers[name] = p
}

// Submit submits a generation job to the in-memory queue
func (o *InMemoryOrchestrator) Submit(ctx context.Context, req *adapters.GenerationRequest) (*Job, error) {
	model, ok := registry.GlobalRegistry.Get(req.ModelID)
	if !ok {
		return nil, fmt.Errorf("model %s not found in registry", req.ModelID)
	}

	job := &Job{
		ID:             uuid.NewString(),
		ModelID:        req.ModelID,
		Category:       model.Category,
		Status:         JobStatusPending,
		Request:        req,
		CreatedAt:      time.Now(),
		UpdatedAt:      time.Now(),
		MaxRetries:     3,
		Priority:       0,
		IdempotencyKey: req.IdempotencyKey,
	}

	o.mu.Lock()
	o.jobs[job.ID] = job
	o.mu.Unlock()

	select {
	case o.queue <- job:
		return job, nil
	case <-ctx.Done():
		return nil, ctx.Err()
	}
}

// GetStatus retrieves a job status from the in-memory store
func (o *InMemoryOrchestrator) GetStatus(ctx context.Context, jobID string) (*Job, error) {
	o.mu.Lock()
	job, ok := o.jobs[jobID]
	o.mu.Unlock()
	if ok {
		return job, nil
	}

	// Not found in memory - return not found error
	return nil, fmt.Errorf("job %s not found", jobID)
}

// Cancel cancels a job in the in-memory store
func (o *InMemoryOrchestrator) Cancel(ctx context.Context, jobID string) error {
	o.mu.Lock()
	job, ok := o.jobs[jobID]
	o.mu.Unlock()
	if !ok {
		return fmt.Errorf("job %s not found", jobID)
	}

	if job.Status == JobStatusCompleted || job.Status == JobStatusFailed || job.Status == JobStatusCancelled {
		return fmt.Errorf("cannot cancel job with status %s", job.Status)
	}

	job.mu.Lock()
	job.Status = JobStatusCancelled
	job.UpdatedAt = time.Now()
	job.mu.Unlock()
	return nil
}

// Retry retries a failed job in the in-memory store
func (o *InMemoryOrchestrator) Retry(ctx context.Context, jobID string) (*Job, error) {
	job, err := o.GetStatus(ctx, jobID)
	if err != nil {
		return nil, err
	}

	if job.Status != JobStatusFailed {
		return nil, fmt.Errorf("only failed jobs can be retried")
	}

	job.RetryCount++
	if job.RetryCount > job.MaxRetries {
		return nil, fmt.Errorf("job %s has exceeded max retries", jobID)
	}

	job.Status = JobStatusPending
	job.UpdatedAt = time.Now()
	job.Error = ""

	o.mu.Lock()
	o.jobs[job.ID] = job
	o.mu.Unlock()

	select {
	case o.queue <- job:
		return job, nil
	case <-ctx.Done():
		return nil, ctx.Err()
	}
}

// GetResult gets the result of a completed job
func (o *InMemoryOrchestrator) GetResult(ctx context.Context, jobID string) (*adapters.GenerationResult, error) {
	job, err := o.GetStatus(ctx, jobID)
	if err != nil {
		return nil, err
	}
	if job.Result == nil {
		return nil, fmt.Errorf("no result available for job %s", jobID)
	}
	return job.Result, nil
}

// Start launches the worker goroutines
func (o *InMemoryOrchestrator) Start(ctx context.Context) {
	for i := 0; i < o.workers; i++ {
		go o.worker(ctx, i)
	}
}

// worker processes jobs from the queue
func (o *InMemoryOrchestrator) worker(ctx context.Context, id int) {
	for {
		select {
		case <-ctx.Done():
			return
		case job := <-o.queue:
			o.processJob(ctx, job)
		}
	}
}

// processJob processes a single job
func (o *InMemoryOrchestrator) processJob(ctx context.Context, job *Job) {
	job.Status = JobStatusRunning
	now := time.Now()
	job.StartedAt = &now
	job.UpdatedAt = now

	// Find provider for this model
	model, ok := registry.GlobalRegistry.Get(job.ModelID)
	if !ok {
		o.failJob(ctx, job, fmt.Errorf("model %s not found in registry", job.ModelID))
		return
	}

	providerName := model.Provider
	provider, ok := o.providers[providerName]
	if !ok {
		o.failJob(ctx, job, fmt.Errorf("provider %s not registered", providerName))
		return
	}

	result, err := provider.Generate(ctx, job.Request)
	if err != nil {
		o.failJob(ctx, job, err)
		return
	}

	job.Status = JobStatusCompleted
	job.Result = result
	completedAt := time.Now()
	job.CompletedAt = &completedAt
	job.UpdatedAt = completedAt

	o.updateJobStatus(ctx, job)
}

// failJob marks a job as failed
func (o *InMemoryOrchestrator) failJob(ctx context.Context, job *Job, err error) {
	job.Status = JobStatusFailed
	job.Error = err.Error()
	now := time.Now()
	job.UpdatedAt = now
	if job.CompletedAt == nil {
		job.CompletedAt = &now
	}

	o.updateJobStatus(ctx, job)
}

// updateJobStatus updates the job in the in-memory store
func (o *InMemoryOrchestrator) updateJobStatus(ctx context.Context, job *Job) {
	o.mu.Lock()
	o.jobs[job.ID] = job
	o.mu.Unlock()
}

// scanJob is not needed for in-memory, but we keep the interface method
func (o *InMemoryOrchestrator) scanJob(_ pgx.Row) (*Job, error) {
	return nil, nil
}
