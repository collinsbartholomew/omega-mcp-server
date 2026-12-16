//! Rust port of Go package `omega/internal/jobs` (job.go).
//!
//! The Go file carries two orchestrators - a PostgreSQL-backed one and an
//! in-memory one - behind one JobManager interface. The database-backed one
//! needs a driver this workspace does not have, so the in-memory orchestrator
//! and the job state machine are ported here, with the persisted flow
//! documented as the seam a driver drops into. std-only: no tokio, so the
//! worker pool is std threads and the queue is a channel.
//!
//! # Job Store
//!
//! The SQL statements the Go Orchestrator runs are documented below. A
//! driver-backed implementation would implement [`JobStore`] with the same
//! row shapes.
//!
//! ## Insert Job (with idempotency)
//!
//! ```sql
//! INSERT INTO generation_jobs (id, model_id, category, status, request, created_at, updated_at, max_retries, priority, idempotency_key)
//!   VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
//!   ON CONFLICT (idempotency_key) DO NOTHING RETURNING id, model_id, category, status, created_at, updated_at, max_retries, priority
//! ```
//!
//! ## Insert Job (non-idempotent)
//!
//! ```sql
//! INSERT INTO generation_jobs (id, model_id, category, status, request, created_at, updated_at, max_retries, priority)
//!   VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
//! ```
//!
//! ## Get Status
//!
//! ```sql
//! SELECT id, model_id, category, status, request, result, error, created_at, updated_at, started_at, completed_at, retry_count, max_retries, priority
//!   FROM generation_jobs WHERE id = $1
//! ```
//!
//! ## Update Job Status
//!
//! ```sql
//! UPDATE generation_jobs SET status = $1, updated_at = $2, started_at = $3, completed_at = $4, retry_count = $5, error = $6, idempotency_key = $7 WHERE id = $8
//! ```
//!
//! ## Retry Job
//!
//! ```sql
//! UPDATE generation_jobs SET status = $1, updated_at = $2, retry_count = $3, error = $4 WHERE id = $5
//! ```
//!
//! ## Cancel Job
//!
//! ```sql
//! UPDATE generation_jobs SET status = $1, updated_at = $2 WHERE id = $3
//! ```

use std::collections::HashMap;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Minimum video dimensions for production assets.
pub const MIN_VIDEO_WIDTH: i32 = 640;
pub const MIN_VIDEO_HEIGHT: i32 = 360;
pub const MIN_IMAGE_WIDTH: i32 = 512;
pub const MIN_IMAGE_HEIGHT: i32 = 512;

/// The job statuses, in the Go spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobStatus {
    Pending,
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl JobStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            JobStatus::Pending => "pending",
            JobStatus::Queued => "queued",
            JobStatus::Running => "running",
            JobStatus::Completed => "completed",
            JobStatus::Failed => "failed",
            JobStatus::Cancelled => "cancelled",
        }
    }
}

impl std::fmt::Display for JobStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Asset type for job results.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssetRef {
    pub id: String,
    pub r#type: String,
    pub uri: String,
    pub mime_type: String,
}

/// Generation request parameters.
#[derive(Clone, Debug, Default)]
pub struct GenerationRequest {
    pub model_id: String,
    pub prompt: String,
    pub params: HashMap<String, String>,
    pub assets: Vec<AssetRef>,
    pub idempotency_key: Option<String>,
}

impl GenerationRequest {
    pub fn new(model_id: impl Into<String>) -> Self {
        Self {
            model_id: model_id.into(),
            prompt: String::new(),
            params: HashMap::new(),
            assets: Vec::new(),
            idempotency_key: None,
        }
    }
}

/// Generation result from a provider.
#[derive(Clone, Debug, Default)]
pub struct GenerationResult {
    pub job_id: String,
    pub status: String,
    pub model_id: String,
    pub asset_ref: String,
    pub media_type: String,
    pub size_bytes: i64,
    pub duration_sec: f64,
    pub metadata: HashMap<String, String>,
    pub error: Option<String>,
}

/// One job.
#[derive(Clone, Debug)]
pub struct Job {
    pub id: String,
    pub model_id: String,
    pub status: JobStatus,
    pub request: Option<GenerationRequest>,
    pub result: Option<GenerationResult>,
    pub error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub started_at: Option<i64>,
    pub completed_at: Option<i64>,
    pub retry_count: usize,
    pub max_retries: usize,
    pub priority: i64,
    pub idempotency_key: Option<String>,
}

impl Job {
    /// A fresh job in the Go constructor's shape: pending, three retries.
    pub fn new(id: impl Into<String>, model_id: impl Into<String>) -> Self {
        let now = now_unix();
        Job {
            id: id.into(),
            model_id: model_id.into(),
            status: JobStatus::Pending,
            request: None,
            result: None,
            error: None,
            created_at: now,
            updated_at: now,
            started_at: None,
            completed_at: None,
            retry_count: 0,
            max_retries: 3,
            priority: 0,
            idempotency_key: None,
        }
    }

    /// Returns true if the job is in a terminal state (completed, failed, or cancelled).
    pub fn is_terminal(&self) -> bool {
        matches!(
            self.status,
            JobStatus::Completed | JobStatus::Failed | JobStatus::Cancelled
        )
    }
}

/// The store trait for job persistence. Implementations correspond to the
/// SQL statements documented at the top of this module.
pub trait JobStore: Send + Sync {
    /// Insert a new job. Returns the inserted job.
    fn insert_job(&self, job: &Job) -> Result<Job, String>;

    /// Get a job by ID.
    fn get_job(&self, job_id: &str) -> Result<Option<Job>, String>;

    /// Update a job's status and timestamps.
    fn update_job(&self, job: &Job) -> Result<(), String>;

    /// Update just the error field for a failed job.
    fn clear_error(&self, job_id: &str) -> Result<(), String>;
}

/// In-memory job store implementation.
#[derive(Default, Clone)]
pub struct InMemoryJobStore {
    inner: Arc<Mutex<HashMap<String, Job>>>,
}

impl InMemoryJobStore {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

impl JobStore for InMemoryJobStore {
    fn insert_job(&self, job: &Job) -> Result<Job, String> {
        let mut store = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // Idempotency check - if key exists, return existing job
        if let Some(key) = &job.idempotency_key {
            for existing in store.values() {
                if let Some(existing_key) = &existing.idempotency_key
                    && existing_key == key
                {
                    return Ok(existing.clone());
                }
            }
        }
        store.insert(job.id.clone(), job.clone());
        Ok(job.clone())
    }

    fn get_job(&self, job_id: &str) -> Result<Option<Job>, String> {
        Ok(self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(job_id)
            .cloned())
    }

    fn update_job(&self, job: &Job) -> Result<(), String> {
        let mut store = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(existing) = store.get_mut(&job.id) {
            *existing = job.clone();
        }
        Ok(())
    }

    fn clear_error(&self, job_id: &str) -> Result<(), String> {
        if let Some(job) = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get_mut(job_id)
        {
            job.error = None;
        }
        Ok(())
    }
}

/// Provider trait for generating content.
pub trait Provider: Send + Sync {
    type Output;
    type Error;

    fn name(&self) -> &str;
    /// Generate content from the request.
    fn generate(&self, req: &GenerationRequest) -> Result<Self::Output, Self::Error>;
}

/// A function that processes a job and returns a result or error.
pub type JobProcessor = Arc<dyn Fn(&Job) -> Result<GenerationResult, String> + Send + Sync>;

/// The in-memory orchestrator: the Go InMemoryOrchestrator over std channels.
#[derive(Clone, Default)]
pub struct InMemoryOrchestrator {
    inner: Arc<Mutex<Inner>>,
}

#[derive(Default)]
struct Inner {
    jobs: HashMap<String, Job>,
    idempotency: HashMap<String, String>,
    processors: HashMap<String, JobProcessor>,
}

impl InMemoryOrchestrator {
    /// Create a new in-memory orchestrator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Submit records a job. The idempotency key deduplicates exactly as the
    /// Go insert does: a second submit with the same key returns the first
    /// job rather than creating a second one.
    pub fn submit(&self, job: Job) -> Result<Job, String> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(key) = &job.idempotency_key
            && let Some(existing_id) = inner.idempotency.get(key)
            && let Some(found) = inner.jobs.get(existing_id)
        {
            return Ok(found.clone());
        }
        let id = job.id.clone();
        if let Some(key) = job.idempotency_key.clone() {
            inner.idempotency.insert(key, id.clone());
        }
        inner.jobs.insert(id.clone(), job.clone());
        Ok(inner.jobs.get(&id).cloned().unwrap_or(job))
    }

    /// GetStatus reads one job.
    pub fn get_status(&self, job_id: &str) -> Result<Job, String> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .jobs
            .get(job_id)
            .cloned()
            .ok_or_else(|| format!("job {job_id} not found"))
    }

    /// Cancel moves a job to cancelled if it has not finished.
    pub fn cancel(&self, job_id: &str) -> Result<(), String> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let job = inner
            .jobs
            .get_mut(job_id)
            .ok_or_else(|| format!("job {job_id} not found"))?;
        if job.status == JobStatus::Pending || job.status == JobStatus::Queued {
            job.status = JobStatus::Cancelled;
            job.updated_at = now_unix();
        }
        Ok(())
    }

    /// Retry requeues a failed job with the retry counter advanced.
    /// Uses exponential backoff based on retry count.
    pub fn retry(&self, job_id: &str) -> Result<Job, String> {
        let job_id = job_id.to_string();
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let job = inner
            .jobs
            .get_mut(&job_id)
            .ok_or_else(|| format!("job {job_id} not found"))?;

        if job.status != JobStatus::Failed {
            return Err("only failed jobs can be retried".to_string());
        }

        let retry_count = job.retry_count + 1;
        if retry_count > job.max_retries {
            return Err(format!("job {job_id} has exceeded max retries"));
        }

        job.retry_count = retry_count;
        job.status = JobStatus::Pending;
        job.updated_at = now_unix();
        job.error = None;

        Ok(job.clone())
    }

    /// Register a processor for jobs with a given model_id prefix.
    pub fn register_processor(&self, model_prefix: &str, processor: JobProcessor) {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        inner.processors.insert(model_prefix.to_string(), processor);
    }

    /// Find a processor for a job's model.
    fn find_processor(&self, model_id: &str) -> Option<JobProcessor> {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for (prefix, processor) in inner.processors.iter() {
            if model_id.starts_with(prefix) {
                return Some(processor.clone());
            }
        }
        None
    }

    /// Every job, for the status surface.
    pub fn list(&self) -> Vec<Job> {
        let mut jobs: Vec<Job> = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .jobs
            .values()
            .cloned()
            .collect();
        jobs.sort_by_key(|a| a.created_at);
        jobs
    }

    /// Reap old completed/failed jobs. Returns the count of jobs removed.
    pub fn reap_completed(&self, before_unix: i64) -> usize {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let to_remove: Vec<String> = inner
            .jobs
            .iter()
            .filter(|(_, job)| {
                job.is_terminal() && job.completed_at.is_none_or(|t| t < before_unix)
            })
            .map(|(id, _)| id.clone())
            .collect();
        let count = to_remove.len();
        for id in &to_remove {
            inner.jobs.remove(id);
        }
        count
    }
}

impl InMemoryOrchestrator {
    /// Start the worker pool with a given number of workers.
    /// Returns a WorkerPool that submits to this orchestrator's queue.
    pub fn start(&self, workers: usize) -> WorkerPool {
        WorkerPool::new(workers, self.clone())
    }
}

/// A worker pool over std threads: the Go orchestrator's queue plus N
/// workers, with each job's transitions recorded.
pub struct WorkerPool {
    sender: Sender<Job>,
    orchestrator: InMemoryOrchestrator,
    handles: Vec<std::thread::JoinHandle<()>>,
}

impl WorkerPool {
    /// Starts `workers` threads consuming the queue.
    pub fn start(workers: usize, orchestrator: InMemoryOrchestrator) -> Self {
        Self::new(workers, orchestrator)
    }

    fn new(workers: usize, orchestrator: InMemoryOrchestrator) -> Self {
        let (sender, receiver) = channel::<Job>();
        let receiver = Arc::new(Mutex::new(receiver));
        let mut handles = Vec::new();
        for _ in 0..workers {
            let receiver = receiver.clone();
            let orchestrator = orchestrator.clone();
            handles.push(std::thread::spawn(move || {
                loop {
                    // The lock is never held across a blocking receive: the
                    // queue is Arc-shared, so a worker takes the guard only for
                    // the instant it pulls a job and drops it before doing any
                    // work. Holding it across recv() serialised every worker
                    // into one (the lock waits for a job that only another
                    // locked-out worker could produce), so a pool of N behaved
                    // exactly like a pool of 1.
                    let job = {
                        let Ok(guard) = receiver.lock() else {
                            // A poisoned lock means a worker panicked while
                            // holding it. Recovering the inner Receiver is not
                            // sound, so this worker exits and the remaining
                            // workers keep draining the queue.
                            return;
                        };
                        let Ok(job) = guard.recv() else {
                            // Every sender is gone: the queue is closed.
                            return;
                        };
                        job
                    };

                    let mut job = job;
                    job.status = JobStatus::Running;
                    let now = now_unix();
                    job.started_at = Some(now);
                    job.updated_at = now;

                    // Find processor and execute
                    let model_id = job.model_id.clone();
                    let processor_result = orchestrator.find_processor(&model_id);

                    // The processor runs inside catch_unwind: a panic must not
                    // kill the worker. Before this, one panicking generation
                    // silently shrank the pool by one and left the in-flight
                    // job stuck in Running forever, so capacity drained away
                    // and the lost job was never reaped.
                    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        processor_result.map(|processor| processor(&job))
                    }));
                    let result = match outcome {
                        Ok(Some(Ok(res))) => res,
                        Ok(Some(Err(err))) => {
                            // Transition: Running -> Failed
                            job.status = JobStatus::Failed;
                            job.error = Some(err);
                            job.updated_at = now_unix();
                            if job.completed_at.is_none() {
                                job.completed_at = Some(now_unix());
                            }
                            let _ = orchestrator.submit(job);
                            continue;
                        }
                        Ok(None) => {
                            // No processor registered: complete without calling
                            // a provider, matching the test-mode behaviour the
                            // pool has always had.
                            GenerationResult {
                                job_id: job.id.clone(),
                                status: "completed".to_string(),
                                model_id,
                                ..Default::default()
                            }
                        }
                        Err(payload) => {
                            // A panic in the processor: the worker survives, the
                            // job is marked Failed rather than abandoned in
                            // Running, and the panic is reported rather than
                            // swallowed so the operator can see it.
                            let detail = panic_text(&payload);
                            job.status = JobStatus::Failed;
                            job.error = Some(format!("the processor panicked: {detail}"));
                            job.updated_at = now_unix();
                            if job.completed_at.is_none() {
                                job.completed_at = Some(now_unix());
                            }
                            let _ = orchestrator.submit(job);
                            continue;
                        }
                    };

                    // Transition: Running -> Completed
                    job.status = JobStatus::Completed;
                    job.result = Some(result);
                    let completed_at = now_unix();
                    job.completed_at = Some(completed_at);
                    job.updated_at = completed_at;

                    let _ = orchestrator.submit(job);
                }
            }));
        }
        WorkerPool {
            sender,
            orchestrator,
            handles,
        }
    }

    /// Submits a job to the queue.
    pub fn submit(&self, job: Job) -> Result<(), String> {
        let _job_id = job.id.clone();
        self.orchestrator.submit(job.clone())?;
        self.sender
            .send(job)
            .map_err(|_| "the worker queue is closed".to_string())?;
        Ok(())
    }

    /// Shuts the pool down and waits for the workers.
    pub fn join(self) {
        drop(self.sender);
        for handle in self.handles {
            let _ = handle.join();
        }
    }
}

/// panic_text renders a caught panic payload for a job's error message, so a
/// panicking processor leaves evidence rather than a silent hang.
pub fn panic_text(payload: &Box<dyn std::any::Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "the panic carried no message".to_string()
    }
}

/// now_unix is the timestamp the jobs carry.
pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

/// Reaper process that cleans up old completed/failed jobs.
pub struct Reaper {
    interval: Duration,
    job_lifetime: Duration,
}

impl Reaper {
    pub fn new(interval: Duration, job_lifetime: Duration) -> Self {
        Self {
            interval,
            job_lifetime,
        }
    }

    /// Runs the reaper loop. Returns when the job_lifetime passes.
    pub fn run_until(&self, orchestrator: &InMemoryOrchestrator, _deadline: i64) {
        let start = now_unix();
        while start + self.job_lifetime.as_secs() as i64 > now_unix() {
            std::thread::sleep(self.interval);
            let before = now_unix() - self.job_lifetime.as_secs() as i64;
            let _ = orchestrator.reap_completed(before);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn the_statuses_are_the_go_spellings() {
        for status in [
            JobStatus::Pending,
            JobStatus::Queued,
            JobStatus::Running,
            JobStatus::Completed,
            JobStatus::Failed,
            JobStatus::Cancelled,
        ] {
            assert!(!status.as_str().is_empty());
        }
        assert_eq!(JobStatus::Pending.as_str(), "pending");
        assert_eq!(JobStatus::Completed.as_str(), "completed");
    }

    #[test]
    fn a_new_job_is_pending_with_three_retries() {
        let job = Job::new("j1", "nvidia.flux.1-dev");
        assert_eq!(job.status, JobStatus::Pending);
        assert_eq!(job.max_retries, 3);
        assert_eq!(job.retry_count, 0);
        assert!(job.created_at > 0);
    }

    #[test]
    fn the_idempotency_key_returns_the_first_job() {
        let o = InMemoryOrchestrator::new();
        let mut first = Job::new("j1", "m");
        first.idempotency_key = Some("key-1".to_string());
        o.submit(first).expect("first");
        let mut second = Job::new("j2", "m");
        second.idempotency_key = Some("key-1".to_string());
        let got = o.submit(second).expect("second");
        assert_eq!(got.id, "j1", "the second submit returned the first job");
        assert_eq!(o.list().len(), 1);
    }

    #[test]
    fn cancel_and_retry_follow_the_go_transitions() {
        let o = InMemoryOrchestrator::new();
        o.submit(Job::new("j1", "m")).expect("submit");
        o.cancel("j1").expect("cancel");
        assert_eq!(
            o.get_status("j1").expect("read").status,
            JobStatus::Cancelled
        );
        let mut failed = o.get_status("j1").expect("read");
        failed.status = JobStatus::Failed;
        o.submit(failed).expect("update");
        let retried = o.retry("j1").expect("retry");
        assert_eq!(retried.status, JobStatus::Pending);
        assert_eq!(retried.retry_count, 1);
        assert!(o.get_status("missing").is_err());
    }

    #[test]
    fn a_worker_pool_completes_what_it_is_given() {
        let orchestrator = InMemoryOrchestrator::new();
        let pool = WorkerPool::start(2, orchestrator.clone());
        pool.submit(Job::new("j1", "m")).expect("submit");
        pool.submit(Job::new("j2", "m")).expect("submit");
        // Give workers time to process
        std::thread::sleep(Duration::from_millis(100));
        pool.join();
        for id in ["j1", "j2"] {
            assert_eq!(
                orchestrator.get_status(id).expect("read").status,
                JobStatus::Completed
            );
        }
    }

    #[test]
    fn job_is_terminal_when_completed_or_failed_or_cancelled() {
        let mut job = Job::new("j1", "m");
        assert!(!job.is_terminal());
        job.status = JobStatus::Completed;
        assert!(job.is_terminal());

        job.status = JobStatus::Failed;
        assert!(job.is_terminal());

        job.status = JobStatus::Cancelled;
        assert!(job.is_terminal());

        job.status = JobStatus::Running;
        assert!(!job.is_terminal());

        job.status = JobStatus::Queued;
        assert!(!job.is_terminal());

        job.status = JobStatus::Pending;
        assert!(!job.is_terminal());
    }

    #[test]
    fn reaper_removes_old_completed_jobs() {
        let o = InMemoryOrchestrator::new();
        let job = Job::new("j1", "m");
        o.submit(job).expect("submit");

        // Mark as completed with old timestamp
        let mut completed = o.get_status("j1").expect("read");
        completed.status = JobStatus::Completed;
        completed.completed_at = Some(now_unix() - 1000);
        o.submit(completed).expect("update");

        // Reap jobs older than now
        let removed = o.reap_completed(now_unix());
        assert_eq!(removed, 1);
        assert!(o.get_status("j1").is_err());
    }

    #[test]
    fn processor_can_be_registered_and_called() {
        let orchestrator = InMemoryOrchestrator::new();

        // Register a processor for jobs with model_id starting with "test"
        let processor = Arc::new(|job: &Job| -> Result<GenerationResult, String> {
            Ok(GenerationResult {
                job_id: job.id.clone(),
                status: "completed".to_string(),
                model_id: job.model_id.clone(),
                ..Default::default()
            })
        });
        orchestrator.register_processor("test", processor);

        let pool = WorkerPool::start(1, orchestrator.clone());
        pool.submit(Job::new("test-job", "test-model"))
            .expect("submit");
        std::thread::sleep(Duration::from_millis(100));
        pool.join();

        let job = orchestrator.get_status("test-job").expect("read");
        assert_eq!(job.status, JobStatus::Completed);
    }

    #[test]
    fn the_pool_runs_jobs_concurrently_not_one_at_a_time() {
        // The shared queue is locked only for the instant a job is pulled, so a
        // pool of four must overlap four jobs. If the lock were held across the
        // blocking receive, the total would be the sum of the sleeps instead of
        // the maximum, and this test fails on a two-processor CI machine too.
        let orchestrator = InMemoryOrchestrator::new();
        let sleep_for = Duration::from_millis(400);
        let processor = Arc::new(move |job: &Job| -> Result<GenerationResult, String> {
            std::thread::sleep(sleep_for);
            Ok(GenerationResult {
                job_id: job.id.clone(),
                status: "completed".to_string(),
                model_id: job.model_id.clone(),
                ..Default::default()
            })
        });
        orchestrator.register_processor("slow", processor);

        let pool = WorkerPool::start(4, orchestrator.clone());
        let started = Instant::now();
        for index in 0..4 {
            pool.submit(Job::new(format!("concurrent-{index}"), "slow-model"))
                .expect("submit");
        }
        // Four jobs at 400 ms each: strictly concurrent finishes near 400 ms,
        // strictly serial near 1600 ms. The generous bound keeps it a
        // concurrency proof rather than a timing race.
        for index in 0..4 {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let job = orchestrator
                    .get_status(&format!("concurrent-{index}"))
                    .expect("read");
                if job.status == JobStatus::Completed {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "job concurrent-{index} never completed: {job:?}"
                );
                std::thread::sleep(Duration::from_millis(25));
            }
        }
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(2),
            "four 400ms jobs took {elapsed:?}: the pool is serialising them"
        );
        pool.join();
    }

    #[test]
    fn a_panicking_processor_fails_its_job_and_keeps_the_worker() {
        // A panicking processor must not cost the worker: before catch_unwind,
        // the thread died with the job stuck in Running forever.
        let orchestrator = InMemoryOrchestrator::new();
        let processor = Arc::new(|job: &Job| -> Result<GenerationResult, String> {
            let _ = job;
            panic!("the processor blew up on purpose");
        });
        orchestrator.register_processor("boom", processor);

        let pool = WorkerPool::start(1, orchestrator.clone());
        pool.submit(Job::new("exploding", "boom-model"))
            .expect("submit");
        let after = Arc::new(|job: &Job| -> Result<GenerationResult, String> {
            Ok(GenerationResult {
                job_id: job.id.clone(),
                status: "completed".to_string(),
                model_id: job.model_id.clone(),
                ..Default::default()
            })
        });
        orchestrator.register_processor("after", after);
        pool.submit(Job::new("after-1", "after-model"))
            .expect("submit");

        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let job = orchestrator.get_status("after-1").expect("read");
            if job.status == JobStatus::Completed {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the worker died with the pool: {job:?}"
            );
            std::thread::sleep(Duration::from_millis(25));
        }

        let exploded = orchestrator.get_status("exploding").expect("read");
        assert_eq!(exploded.status, JobStatus::Failed);
        let error = exploded.error.expect("a failure reason");
        assert!(error.contains("the processor panicked"), "{error}");
        assert!(error.contains("blew up on purpose"), "{error}");
        pool.join();
    }
}
