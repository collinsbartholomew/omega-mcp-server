//! Integration tests for the port's client-config writers, driven by the
//! vendored upstream fixtures under `rust/configs/fixtures/`.
//!
//! Every client the daemon writes a config for has a fixture directory holding
//! the schema (or struct) that defines the client's config structure, a minimal
//! valid example and a minimal invalid one, each traced to an upstream file and
//! commit in that directory's `README.md`. These tests read those fixtures and
//! prove the port's behaviour against them:
//!
//! * a valid config still parses after the port's writer has owned the file,
//! * an invalid config is refused (or falls back the way the client itself
//!   does), and
//! * the path the port resolves is the one `rust/configs/software.40.md`
//!   records for Linux.
//!
//! The clients without a writer yet are covered too: their tests read the same
//! fixtures, assert what the config must contain, and name the writer as the
//! missing piece instead of skipping.
//!
//! Everything here is hermetic: temp dirs through [`tempfile`], no network, no
//! operator `HOME`. The one writer that reaches for `HOME` (goose's bridge
//! credential export) runs under an environment guard that points `HOME` at a
//! scratch directory and restores it afterwards, serialised by a mutex.
//!
//! `continue` is spelled `continuedev` because `continue` is a Rust keyword.

#[path = "client_config_fixtures/support.rs"]
mod support;

#[path = "client_config_fixtures/cross_checks.rs"]
mod cross_checks;

// --- The eight clients the port ships a writer for ---
#[path = "client_config_fixtures/antigravity.rs"]
mod antigravity;
#[path = "client_config_fixtures/claude.rs"]
mod claude;
#[path = "client_config_fixtures/codex.rs"]
mod codex;
#[path = "client_config_fixtures/crush.rs"]
mod crush;
#[path = "client_config_fixtures/deepai.rs"]
mod deepai;
#[path = "client_config_fixtures/goose.rs"]
mod goose;
#[path = "client_config_fixtures/hermes.rs"]
mod hermes;
#[path = "client_config_fixtures/zed.rs"]
mod zed;

// --- The clients whose fixtures name a missing writer ---
#[path = "client_config_fixtures/avante.rs"]
mod avante;
#[path = "client_config_fixtures/chatbox.rs"]
mod chatbox;
#[path = "client_config_fixtures/cherry_studio.rs"]
mod cherry_studio;
#[path = "client_config_fixtures/cline.rs"]
mod cline;
#[path = "client_config_fixtures/codecompanion.rs"]
mod codecompanion;
#[path = "client_config_fixtures/continuedev.rs"]
mod continuedev;
#[path = "client_config_fixtures/jan.rs"]
mod jan;
#[path = "client_config_fixtures/kilo_code.rs"]
mod kilo_code;
#[path = "client_config_fixtures/librechat.rs"]
mod librechat;
#[path = "client_config_fixtures/roo_code.rs"]
mod roo_code;
#[path = "client_config_fixtures/wave.rs"]
mod wave;

// --- Cross-cutting write-path scenarios (PRODUCTION-SCENARIOS.md Group 4) ---
#[path = "client_config_fixtures/write_path_scenarios.rs"]
mod write_path_scenarios;
