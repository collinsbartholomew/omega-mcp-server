//! Rust port of the store behind `internal/continuity`.
//!
//! The Go package talks to PostgreSQL. This crate is std-only with no driver,
//! so the store model is an in-memory map with the same row shapes, and the
//! SQL the Go side runs is preserved in the manager's doc comments. A
//! driver-backed implementation replaces this file without touching the
//! manager.

use std::collections::HashMap;

/// A character reference row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CharacterRef {
    pub id: String,
    pub name: String,
    pub description: String,
    pub face_description: String,
    pub hair_description: String,
    pub body_proportions: String,
    pub age_appearance: String,
    pub clothing: String,
    pub locked: bool,
    pub version: i64,
}

/// A scene specification row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SceneSpec {
    pub id: String,
    pub shot_id: String,
    pub start_state: String,
    pub end_state: String,
    pub camera_position: String,
    pub motion: String,
    pub continuity_req: String,
}

/// A recorded continuity check row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContinuityCheck {
    pub id: String,
    pub shot_id: String,
    pub next_shot_id: String,
    pub consistent: bool,
    pub issues: Vec<String>,
}

/// The store error. The Go package used bare errors whose text callers match,
/// so the message is byte-for-byte and the type is a thin wrapper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreError(String);

impl StoreError {
    pub fn new(message: impl Into<String>) -> Self {
        StoreError(message.into())
    }

    pub fn message(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StoreError {}

/// The persistence seam. A pgx-backed implementation implements these three
/// methods with the SQL the manager documents.
pub trait StoreBackend {
    fn character(&mut self, id: &str) -> Result<Option<CharacterRef>, StoreError>;
    fn put_character(&mut self, reference: &CharacterRef) -> Result<(), StoreError>;
    fn scene(&mut self, shot_id: &str) -> Result<Option<SceneSpec>, StoreError>;
    fn put_scene(&mut self, spec: &SceneSpec) -> Result<(), StoreError>;
    fn put_check(&mut self, check: &ContinuityCheck) -> Result<(), StoreError>;
}

/// The in-memory model the tests run against.
#[derive(Default)]
pub struct InMemoryStore {
    characters: HashMap<String, CharacterRef>,
    scenes: HashMap<String, SceneSpec>,
    checks: Vec<ContinuityCheck>,
}

impl InMemoryStore {
    /// The recorded checks, newest last.
    pub fn checks(&self) -> &[ContinuityCheck] {
        &self.checks
    }
}

impl StoreBackend for InMemoryStore {
    fn character(&mut self, id: &str) -> Result<Option<CharacterRef>, StoreError> {
        Ok(self.characters.get(id).cloned())
    }

    fn put_character(&mut self, reference: &CharacterRef) -> Result<(), StoreError> {
        self.characters
            .insert(reference.id.clone(), reference.clone());
        Ok(())
    }

    fn scene(&mut self, shot_id: &str) -> Result<Option<SceneSpec>, StoreError> {
        Ok(self.scenes.get(shot_id).cloned())
    }

    fn put_scene(&mut self, spec: &SceneSpec) -> Result<(), StoreError> {
        self.scenes.insert(spec.shot_id.clone(), spec.clone());
        Ok(())
    }

    fn put_check(&mut self, check: &ContinuityCheck) -> Result<(), StoreError> {
        self.checks.push(check.clone());
        Ok(())
    }
}
