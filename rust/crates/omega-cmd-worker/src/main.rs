//! Rust port of the `worker` binary (Go: `omega/cmd/worker/main.go`).
//!
//! This is a minimal representative implementation using std only.
//! The full Go version includes database integration and signal handling.

use omega_jobs::{GenerationResult, InMemoryOrchestrator, Job, WorkerPool};
use std::sync::Arc;
use std::time::Duration;

fn main() {
    eprintln!("omega-worker (rust): minimal std-only implementation");

    // Create orchestrator
    let orchestrator = InMemoryOrchestrator::new();

    // Register a mock processor
    orchestrator.register_processor(
        "test",
        Arc::new(|job: &Job| {
            Ok(GenerationResult {
                job_id: job.id.clone(),
                status: "completed".to_string(),
                model_id: job.model_id.clone(),
                asset_ref: format!("s3://bucket/{}.png", job.id),
                ..Default::default()
            })
        }),
    );

    // Start the pool with default workers
    let pool = WorkerPool::start(4, orchestrator.clone());

    println!("Omega worker started with 4 workers");
    println!("Workers are ready to process jobs");

    // In a real implementation, this would wait for shutdown signals
    // For this demo, we'll process a few test jobs then exit
    println!("Submitting test jobs...");

    for i in 0..3 {
        match pool.submit(Job::new(format!("job-{}", i), "test-model")) {
            Ok(()) => println!("Submitted job-{}", i),
            Err(e) => eprintln!("Failed to submit job-{}: {}", i, e),
        }
    }

    // Give workers time to process
    std::thread::sleep(Duration::from_millis(500));

    // Show results
    println!("\nJob statuses:");
    for job in orchestrator.list() {
        println!("  {} -> {:?}", job.id, job.status);
    }

    // Shutdown the pool
    pool.join();
    println!("Omega worker shutting down");
}
