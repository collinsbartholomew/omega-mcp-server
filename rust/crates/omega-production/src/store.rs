//! Rust port of Go package `omega/internal/production/store.go`.
//!
//! This module provides:
//! - Store trait (seam for testability, similar to omega-continuity's)
//! - Asset and Export record types
//! - Timeline and Clip types
//! - Database operations via the trait

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use crate::{Clip, Timeline};

/// Error type for production store operations.
#[derive(Debug)]
pub struct StoreError(String);

impl StoreError {
    pub fn new(message: impl Into<String>) -> Self {
        StoreError(message.into())
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StoreError {}

/// Asset is a row of the assets table.
#[derive(Clone, Debug)]
pub struct Asset {
    pub id: String,
    pub r#type: String,
    pub mime_type: String,
    pub uri: String,
    pub size_bytes: i64,
    pub duration_sec: f64,
    pub metadata: HashMap<String, String>,
}

impl Default for Asset {
    fn default() -> Self {
        Self {
            id: String::new(),
            r#type: "video".to_string(),
            mime_type: String::new(),
            uri: String::new(),
            size_bytes: 0,
            duration_sec: 0.0,
            metadata: HashMap::new(),
        }
    }
}

/// Export is a row of the exports table.
#[derive(Clone, Debug)]
pub struct Export {
    pub id: String,
    pub timeline_id: String,
    pub format: String,
    pub status: String,
    pub download_url: String,
}

impl Default for Export {
    fn default() -> Self {
        Self {
            id: String::new(),
            timeline_id: String::new(),
            format: String::new(),
            status: "pending".to_string(),
            download_url: String::new(),
        }
    }
}

/// The store trait - a seam like omega-continuity's StoreBackend.
/// Database-backed implementations replace this trait without touching callers.
pub trait StoreBackend: Send + Sync {
    /// Register an asset and return its id.
    fn register_asset(&self, asset: Asset) -> Result<String, StoreError>;

    /// Set asset approval status.
    fn set_asset_approved(&self, asset_id: &str, approved: bool) -> Result<(), StoreError>;

    /// Resolve asset ids to timeline clips in order.
    fn video_clips(&self, asset_ids: &[String]) -> Result<Vec<Clip>, StoreError>;

    /// Create a timeline with its clips (id is generated if empty).
    fn create_timeline(&self, timeline: &mut Timeline) -> Result<(), StoreError>;

    /// Update timeline status.
    fn set_timeline_status(&self, timeline_id: &str, status: &str) -> Result<(), StoreError>;

    /// Load a timeline with its clips.
    fn get_timeline(&self, timeline_id: &str) -> Result<Timeline, StoreError>;

    /// Record an export (insert or update).
    fn record_export(&self, export: &Export) -> Result<(), StoreError>;
}

/// In-memory store implementation for tests and when no database is available.
#[derive(Default)]
pub struct InMemoryStore {
    assets: Mutex<HashMap<String, Asset>>,
    exports: Mutex<HashMap<String, Export>>,
    timelines: Mutex<HashMap<String, Timeline>>,
}

impl InMemoryStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl StoreBackend for InMemoryStore {
    fn register_asset(&self, mut asset: Asset) -> Result<String, StoreError> {
        if asset.id.is_empty() {
            asset.id = new_id("asset");
        }
        let id = asset.id.clone();
        self.assets.lock().unwrap().insert(id.clone(), asset);
        Ok(id)
    }

    fn set_asset_approved(&self, asset_id: &str, _approved: bool) -> Result<(), StoreError> {
        let assets = self.assets.lock().unwrap();
        if !assets.contains_key(asset_id) {
            return Err(StoreError::new(format!("asset {} not found", asset_id)));
        }
        // In a real implementation, we'd update the asset
        Ok(())
    }

    fn video_clips(&self, asset_ids: &[String]) -> Result<Vec<Clip>, StoreError> {
        if asset_ids.is_empty() {
            return Err(StoreError::new("no clips requested"));
        }

        let assets = self.assets.lock().unwrap();
        let mut clips = Vec::with_capacity(asset_ids.len());

        for (i, id) in asset_ids.iter().enumerate() {
            let asset = assets.get(id).ok_or_else(|| {
                StoreError::new(format!(
                    "clip {} not found: no registered asset with that id",
                    id
                ))
            })?;

            if asset.r#type != "video" {
                return Err(StoreError::new(format!(
                    "clip {} is a {} asset, expected a video",
                    id, asset.r#type
                )));
            }

            clips.push(Clip {
                id: id.clone(),
                asset_ref: asset.uri.clone(),
                start_time: 0.0,
                duration_sec: asset.duration_sec,
                order_index: i as i32,
            });
        }

        Ok(clips)
    }

    fn create_timeline(&self, timeline: &mut Timeline) -> Result<(), StoreError> {
        if timeline.clips.is_empty() {
            return Err(StoreError::new("timeline has no clips"));
        }
        if timeline.id.is_empty() {
            timeline.id = new_id("tl");
        }
        self.timelines
            .lock()
            .unwrap()
            .insert(timeline.id.clone(), timeline.clone());
        Ok(())
    }

    fn set_timeline_status(&self, timeline_id: &str, _status: &str) -> Result<(), StoreError> {
        let timelines = self.timelines.lock().unwrap();
        if !timelines.contains_key(timeline_id) {
            return Err(StoreError::new(format!(
                "timeline {} not found",
                timeline_id
            )));
        }
        Ok(())
    }

    fn get_timeline(&self, timeline_id: &str) -> Result<Timeline, StoreError> {
        let timelines = self.timelines.lock().unwrap();
        timelines
            .get(timeline_id)
            .cloned()
            .ok_or_else(|| StoreError::new(format!("timeline {} not found", timeline_id)))
    }

    fn record_export(&self, export: &Export) -> Result<(), StoreError> {
        let mut exports = self.exports.lock().unwrap();
        exports.insert(export.id.clone(), export.clone());
        Ok(())
    }
}

/// Generate a unique ID with a prefix.
fn new_id(prefix: &str) -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}_{:016x}", prefix, nanos)
}
