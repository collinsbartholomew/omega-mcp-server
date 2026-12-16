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
    /// Whether the asset has been approved for production use.
    pub approved: bool,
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
            approved: false,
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
        self.assets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(id.clone(), asset);
        Ok(id)
    }

    fn set_asset_approved(&self, asset_id: &str, approved: bool) -> Result<(), StoreError> {
        let mut assets = self
            .assets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(asset) = assets.get_mut(asset_id) else {
            return Err(StoreError::new(format!("asset {} not found", asset_id)));
        };
        asset.approved = approved;
        Ok(())
    }

    fn video_clips(&self, asset_ids: &[String]) -> Result<Vec<Clip>, StoreError> {
        if asset_ids.is_empty() {
            return Err(StoreError::new("no clips requested"));
        }

        let assets = self
            .assets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(timeline.id.clone(), timeline.clone());
        Ok(())
    }

    fn set_timeline_status(&self, timeline_id: &str, _status: &str) -> Result<(), StoreError> {
        let timelines = self
            .timelines
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !timelines.contains_key(timeline_id) {
            return Err(StoreError::new(format!(
                "timeline {} not found",
                timeline_id
            )));
        }
        Ok(())
    }

    fn get_timeline(&self, timeline_id: &str) -> Result<Timeline, StoreError> {
        let timelines = self
            .timelines
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        timelines
            .get(timeline_id)
            .cloned()
            .ok_or_else(|| StoreError::new(format!("timeline {} not found", timeline_id)))
    }

    fn record_export(&self, export: &Export) -> Result<(), StoreError> {
        let mut exports = self
            .exports
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Clip, InMemoryStore, StoreBackend, Timeline};

    fn asset(id: &str, uri: &str) -> Asset {
        Asset {
            id: id.to_string(),
            r#type: "video".to_string(),
            mime_type: "video/mp4".to_string(),
            uri: uri.to_string(),
            size_bytes: 100,
            duration_sec: 1.0,
            metadata: Default::default(),
            approved: false,
        }
    }

    #[test]
    fn register_asset_assigns_an_id_and_starts_unapproved() {
        let store = InMemoryStore::new();
        let asset = asset("clip-1", "storage/assets/video/clip-1.mp4");
        let id = store
            .register_asset(asset.clone())
            .expect("the asset registers");
        assert!(!id.is_empty());
        assert_eq!(id, asset.id);
        let guard = store.assets.lock().unwrap();
        let approved = guard
            .get(&id)
            .expect("the stored asset is readable")
            .approved;
        drop(guard);
        assert!(!approved, "a new asset is not approved");
    }

    #[test]
    fn set_asset_approved_flips_the_flag_and_reports_missing_assets() {
        let store = InMemoryStore::new();
        let id = store
            .register_asset(asset("clip-1", "storage/assets/video/clip-1.mp4"))
            .unwrap();
        store
            .set_asset_approved(&id, true)
            .expect("approving an existing asset succeeds");
        let guard = store.assets.lock().unwrap();
        let approved = guard
            .get(&id)
            .expect("the stored asset is readable")
            .approved;
        drop(guard);
        assert!(approved, "the asset is now approved");
        let err = store
            .set_asset_approved("no-such-asset", true)
            .expect_err("approving a missing asset fails");
        assert!(err.to_string().contains("not found"), "{}", err);
    }

    #[test]
    fn video_clips_builds_ordered_clips_from_registered_assets() {
        let store = InMemoryStore::new();
        let ids: Vec<String> = [
            asset("clip-a", "storage/assets/video/a.mp4"),
            asset("clip-b", "storage/assets/video/b.mp4"),
        ]
        .into_iter()
        .map(|a| store.register_asset(a).unwrap())
        .collect();
        let clips = store.video_clips(&ids).expect("the clips resolve");
        assert_eq!(clips.len(), 2);
        assert_eq!(clips[0].asset_ref, "storage/assets/video/a.mp4");
        assert_eq!(clips[0].order_index, 0);
        assert_eq!(clips[1].order_index, 1);
        let err = store
            .video_clips(&["no-such-asset".to_string()])
            .expect_err("a missing clip is an error");
        assert!(err.to_string().contains("not found"), "{}", err);
    }

    #[test]
    fn timeline_round_trips_through_the_store() {
        let store = InMemoryStore::new();
        let mut timeline = Timeline::new("a timeline");
        timeline.clips.push(Clip {
            id: "c1".into(),
            asset_ref: "storage/assets/video/a.mp4".into(),
            start_time: 0.0,
            duration_sec: 1.0,
            order_index: 0,
        });
        store
            .create_timeline(&mut timeline)
            .expect("the timeline is created");
        assert!(!timeline.id.is_empty(), "the timeline gets an id");
        let loaded = store
            .get_timeline(&timeline.id)
            .expect("the timeline loads");
        assert_eq!(loaded.clips.len(), 1);
        store
            .set_timeline_status(&timeline.id, "done")
            .expect("the status is set");
        let err = store
            .set_timeline_status("no-such-timeline", "done")
            .expect_err("setting a missing timeline's status fails");
        assert!(err.to_string().contains("not found"), "{}", err);
    }

    #[test]
    fn record_export_stores_the_export() {
        let store = InMemoryStore::new();
        let export = Export {
            id: "export-1".into(),
            timeline_id: "tl-1".into(),
            format: "mp4".into(),
            status: "done".into(),
            download_url: "storage/assets/export/export-1.mp4".into(),
        };
        store
            .record_export(&export)
            .expect("the export is recorded");
        // Re-registering the same id overwrites, which is what record_export is
        // for: an insert or an update.
        let updated = Export {
            id: "export-1".into(),
            timeline_id: "tl-1".into(),
            format: "mp4".into(),
            status: "ready".into(),
            download_url: "storage/assets/export/export-1.mp4".into(),
        };
        store
            .record_export(&updated)
            .expect("the export is updated");
    }
}
