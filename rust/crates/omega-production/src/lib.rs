//! Rust port of Go package `omega/internal/production`.
//!
//! This module provides media production capabilities including:
//! - Timeline assembly (concatenating video clips with ffmpeg)
//! - Audio mixing (amix, loudnorm, sidechain ducking)
//! - Video/audio extraction
//! - FFprobe metadata reading
//! - Production store (database access via trait for testability)

mod assembly;
mod ffprobe;
mod store;

pub use assembly::{
    Assembler, Clip, DownloadableExport, ExportConfig, MixOptions, Timeline,
    ValidateAssetResult,
};
pub use ffprobe::{ClipInfo, ClipProberFn, Context, Error, FFMPEG_TIMEOUT, AUDIO_TIMEOUT, FRAMES_TIMEOUT, FFPROBE_TIMEOUT, DEFAULT_FRAME_RATE, run_ffmpeg, run_capture, probe_clip_with_ffprobe, format_rate, format_seconds};
pub use store::{Asset, Export, StoreBackend, StoreError, InMemoryStore, ProvenanceStore};
