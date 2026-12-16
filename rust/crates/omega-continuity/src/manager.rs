//! Rust port of Go file `internal/continuity/manager.go`.
//!
//! The Go package talks to PostgreSQL through the `Querier` interface
//! (QueryRow + Exec). This crate is std-only and no Postgres driver exists
//! here, so the SQL statements are preserved verbatim in doc comments and the
//! persistence sits behind [`StoreBackend`]; [`InMemoryStore`] is the model
//! the tests run against, and a driver-backed implementation drops in without
//! touching [`Manager`]'s logic.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::store::{CharacterRef, ContinuityCheck, SceneSpec, StoreBackend, StoreError};

/// The continuity manager: the Go `Manager` minus the database handle.
#[derive(Default)]
pub struct Manager {
    store: Mutex<Option<Box<dyn StoreBackend + Send>>>,
}

impl Manager {
    /// A manager with no store: every method reports that no database is
    /// configured, which is what the Go nil-handle case did instead of
    /// panicking.
    pub fn new() -> Self {
        Manager::default()
    }

    /// A manager over a store.
    pub fn with_store(store: Box<dyn StoreBackend + Send>) -> Self {
        Manager {
            store: Mutex::new(Some(store)),
        }
    }

    fn ready(&self) -> Result<(), StoreError> {
        let guard = self
            .store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.is_none() {
            return Err(StoreError::new(
                "continuity manager has no database configured",
            ));
        }
        Ok(())
    }

    /// GetCharacterReference reads one character reference.
    ///
    /// ```sql
    /// SELECT id, name, description, face_description, hair_description, body_proportions, age_appearance, clothing, locked, version
    ///   FROM character_references WHERE id = $1
    /// ```
    pub fn get_character_reference(&self, character_id: &str) -> Result<CharacterRef, StoreError> {
        self.ready()?;
        let mut guard = self
            .store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let store = guard.as_mut().expect("ready checked the store");
        store
            .character(character_id)?
            .ok_or_else(|| StoreError::new(format!("character reference {character_id} not found")))
    }

    /// CreateCharacterReference inserts one.
    ///
    /// ```sql
    /// INSERT INTO character_references (id, name, description, face_description, hair_description, body_proportions, age_appearance, clothing, locked, version)
    /// VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
    /// ```
    pub fn create_character_reference(&self, reference: &CharacterRef) -> Result<(), StoreError> {
        self.ready()?;
        let mut guard = self
            .store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard
            .as_mut()
            .expect("ready checked the store")
            .put_character(reference)
    }

    /// LockCharacter marks a character locked.
    ///
    /// ```sql
    /// UPDATE character_references SET locked = TRUE, updated_at = NOW() WHERE id = $1
    /// ```
    pub fn lock_character(&self, character_id: &str) -> Result<(), StoreError> {
        self.ready()?;
        let mut guard = self
            .store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let store = guard.as_mut().expect("ready checked the store");
        let mut reference = store.character(character_id)?.ok_or_else(|| {
            StoreError::new(format!("character reference {character_id} not found"))
        })?;
        reference.locked = true;
        store.put_character(&reference)
    }

    /// CheckContinuity compares the two shots' scene specs and records the
    /// check. The Go method never failed the check itself: a missing spec
    /// became an issue, and only a database failure was an error.
    pub fn check_continuity(
        &self,
        shot_id: &str,
        next_shot_id: &str,
    ) -> Result<ContinuityCheckResult, StoreError> {
        self.ready()?;
        let mut guard = self
            .store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let store = guard.as_mut().expect("ready checked the store");
        let mut result = ContinuityCheckResult {
            shot_id: shot_id.to_string(),
            next_shot_id: next_shot_id.to_string(),
            consistent: true,
            issues: Vec::new(),
        };
        // A shot with no row is the same as the Go pgx.ErrNoRows: an issue,
        // not an error.
        let current = match store.scene(shot_id) {
            Ok(Some(spec)) => Some(spec),
            Ok(None) => {
                result.consistent = false;
                result.issues.push(format!(
                    "shot {shot_id}: scene specification for shot {shot_id} not found"
                ));
                None
            }
            Err(err) => {
                result.consistent = false;
                result.issues.push(format!("shot {shot_id}: {err}"));
                None
            }
        };
        let next = match store.scene(next_shot_id) {
            Ok(Some(spec)) => Some(spec),
            Ok(None) => {
                result.consistent = false;
                result.issues.push(format!(
                    "shot {next_shot_id}: scene specification for shot {next_shot_id} not found"
                ));
                None
            }
            Err(err) => {
                result.consistent = false;
                result.issues.push(format!("shot {next_shot_id}: {err}"));
                None
            }
        };
        if let (Some(current), Some(next)) = (current, next)
            && current.end_state != next.start_state
        {
            result.consistent = false;
            result.issues.push(format!(
                "continuity mismatch: shot {} end state ({}) != shot {} start state ({})",
                shot_id, current.end_state, next_shot_id, next.start_state
            ));
        }
        store.put_check(&ContinuityCheck {
            id: next_check_id(),
            shot_id: shot_id.to_string(),
            next_shot_id: next_shot_id.to_string(),
            consistent: result.consistent,
            issues: result.issues.clone(),
        })?;
        Ok(result)
    }

    /// GetSceneSpec reads the persisted scene specification for a shot.
    ///
    /// ```sql
    /// SELECT id, shot_id, start_state, end_state, camera_position, motion, continuity_req
    ///   FROM scene_specs WHERE shot_id = $1
    /// ```
    pub fn get_scene_spec(&self, shot_id: &str) -> Result<SceneSpec, StoreError> {
        self.ready()?;
        let mut guard = self
            .store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let store = guard.as_mut().expect("ready checked the store");
        store.scene(shot_id)?.ok_or_else(|| {
            StoreError::new(format!("scene specification for shot {shot_id} not found"))
        })
    }

    /// CreateSceneSpec inserts one.
    ///
    /// ```sql
    /// INSERT INTO scene_specs (id, shot_id, start_state, end_state, camera_position, motion, continuity_req)
    /// VALUES ($1, $2, $3, $4, $5, $6, $7)
    /// ```
    pub fn create_scene_spec(&self, spec: &SceneSpec) -> Result<(), StoreError> {
        self.ready()?;
        let mut guard = self
            .store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard
            .as_mut()
            .expect("ready checked the store")
            .put_scene(spec)
    }
}

/// The outcome of one continuity check.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContinuityCheckResult {
    pub shot_id: String,
    pub next_shot_id: String,
    pub consistent: bool,
    pub issues: Vec<String>,
}

/// The check ids in the Go spelling: `cc_%06d` from a counter.
fn next_check_id() -> String {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let next = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    format!("cc_{next:06}")
}

/// A test-only map type alias so the doc lines above read simply.
type _Map = HashMap<String, String>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::InMemoryStore;

    fn manager() -> Manager {
        Manager::with_store(Box::new(InMemoryStore::default()))
    }

    #[test]
    fn a_manager_without_a_store_reports_it_rather_than_panicking() {
        let m = Manager::new();
        let err = m.get_character_reference("nope").unwrap_err();
        assert!(err.to_string().contains("no database configured"), "{err}");
    }

    #[test]
    fn a_character_reference_round_trips() {
        let m = manager();
        let reference = CharacterRef {
            id: "hero".to_string(),
            name: "The Hero".to_string(),
            description: "Tall, plain".to_string(),
            face_description: "Square jaw".to_string(),
            hair_description: "Black".to_string(),
            body_proportions: "Athletic".to_string(),
            age_appearance: "30s".to_string(),
            clothing: "Coat".to_string(),
            locked: false,
            version: 1,
        };
        m.create_character_reference(&reference).expect("create");
        let got = m.get_character_reference("hero").expect("read");
        assert_eq!(got.name, "The Hero");
        assert!(!got.locked);
        m.lock_character("hero").expect("lock");
        assert!(m.get_character_reference("hero").expect("read").locked);
        let err = m.get_character_reference("absent").unwrap_err();
        assert!(err.to_string().contains("not found"), "{err}");
    }

    #[test]
    fn a_matching_continuity_check_passes() {
        let m = manager();
        m.create_scene_spec(&SceneSpec {
            id: "s1".to_string(),
            shot_id: "a".to_string(),
            start_state: "door closed".to_string(),
            end_state: "door open".to_string(),
            ..Default::default()
        })
        .expect("create");
        m.create_scene_spec(&SceneSpec {
            id: "s2".to_string(),
            shot_id: "b".to_string(),
            start_state: "door open".to_string(),
            end_state: "hall".to_string(),
            ..Default::default()
        })
        .expect("create");
        let result = m.check_continuity("a", "b").expect("check");
        assert!(result.consistent, "{:?}", result.issues);
        assert!(result.issues.is_empty());
    }

    #[test]
    fn a_mismatched_continuity_check_lists_the_mismatch() {
        let m = manager();
        m.create_scene_spec(&SceneSpec {
            id: "s1".to_string(),
            shot_id: "a".to_string(),
            start_state: "door closed".to_string(),
            end_state: "door open".to_string(),
            ..Default::default()
        })
        .expect("create");
        m.create_scene_spec(&SceneSpec {
            id: "s2".to_string(),
            shot_id: "b".to_string(),
            start_state: "window open".to_string(),
            end_state: "hall".to_string(),
            ..Default::default()
        })
        .expect("create");
        let result = m.check_continuity("a", "b").expect("check");
        assert!(!result.consistent);
        assert_eq!(result.issues.len(), 1);
        assert!(
            result.issues[0].contains("door open"),
            "{:?}",
            result.issues
        );
    }

    #[test]
    fn a_missing_shot_becomes_an_issue_not_an_error() {
        let m = manager();
        let result = m.check_continuity("absent", "absent").expect("check");
        assert!(!result.consistent);
        assert_eq!(result.issues.len(), 2);
    }

    /// Go: `TestContinuityCheckResult` in `internal/continuity/manager_test.go`
    /// — the check result carries the shot identity and the consistency bit.
    #[test]
    fn a_continuity_check_result_carries_the_check_identity() {
        let result = ContinuityCheckResult {
            shot_id: "SHOT-01".to_string(),
            next_shot_id: "SHOT-02".to_string(),
            consistent: true,
            issues: Vec::new(),
        };
        assert_eq!(result.shot_id, "SHOT-01");
        assert!(result.consistent);
    }

    /// Go: `TestSceneSpec` in `internal/continuity/manager_test.go` — the
    /// scene specification carries the shot identity and its end state.
    #[test]
    fn a_scene_spec_carries_its_fields() {
        let spec = SceneSpec {
            id: "spec_01".to_string(),
            shot_id: "SHOT-01".to_string(),
            start_state: "boy standing".to_string(),
            end_state: "boy running".to_string(),
            camera_position: "wide shot".to_string(),
            motion: "pan right".to_string(),
            continuity_req: "match lighting".to_string(),
        };
        assert_eq!(spec.shot_id, "SHOT-01");
        assert_eq!(spec.end_state, "boy running");
    }
}
