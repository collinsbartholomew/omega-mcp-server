//! Rust port of Go package `omega/internal/production`.
//!
//! This module provides media production capabilities:
//! - timeline assembly (concatenating video clips with ffmpeg),
//! - audio mixing (amix, loudnorm, sidechain ducking),
//! - video/audio extraction,
//! - ffprobe metadata reading,
//! - the production store (database access through a trait for testability).
//!
//! Every external tool runs under a deadline that kills it, see
//! [`run_ffmpeg`] and [`run_capture`].

mod assembly;
mod ffprobe;
mod mediaspec;
mod store;

// Re-export from the ffprobe module: the deadlines, the process runner and the
// filter-argument helpers.
pub use ffprobe::{
    AUDIO_TIMEOUT, Capture, ClipInfo, ClipProberFn, Context, DEFAULT_FRAME_RATE, Error,
    FFMPEG_TIMEOUT, FFPROBE_TIMEOUT, FRAMES_TIMEOUT, TimeoutGuard, WAIT_DELAY, ffmpeg_available,
    format_rate, format_seconds, parse_frame_rate, probe_clip_with_ffprobe, probe_document,
    run_capture, run_ffmpeg,
};

pub use assembly::{
    Assembler, Clip, ExportConfig, MixOptions, Timeline, generated_path, get_asset_path,
    media_spec, validate_asset_ref,
};
pub use mediaspec::media_spec_from_probe;
pub use store::{Asset, Export, InMemoryStore, StoreBackend, StoreError};

use std::path::Path;

/// Makes a generated directory private to the running user, the way Go's
/// `os.MkdirAll(dir, 0o700)` does.
pub(crate) fn private_directory(dir: &Path) -> Result<(), Error> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|err| Error::new(format!("securing {}: {}", dir.display(), err)))?;
    }
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}
