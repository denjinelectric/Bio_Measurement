//! Error types for `cat_ears_core`.

use std::path::PathBuf;

use thiserror::Error;

/// Unified error type returned by `cat_ears_core` operations.
#[derive(Debug, Error)]
pub enum CatEarsError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serial port error: {0}")]
    Serial(#[from] serialport::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),

    #[error("Invalid command: {0}")]
    InvalidCommand(String),

    #[error("Device is not connected")]
    NotConnected,

    #[error("High-speed capture timed out (verify firmware version)")]
    CaptureTimeout,

    #[error("Another high-speed capture is already in progress")]
    CaptureInProgress,

    #[error("No high-speed capture data available")]
    NoCaptureData,

    #[error("Recording is not currently active")]
    RecorderInactive,

    #[error("Session not found: {0}")]
    SessionNotFound(String),

    #[error("Invalid UF2 image: {0}")]
    InvalidUf2(String),

    #[error("Firmware flashing failed: {0}")]
    FlashError(String),

    #[error("PNG encoding error: {0}")]
    PngError(String),

    #[error("Invalid path: {0}")]
    InvalidPath(PathBuf),

    #[error("{0}")]
    Other(String),
}

impl From<png::EncodingError> for CatEarsError {
    fn from(err: png::EncodingError) -> Self {
        Self::PngError(err.to_string())
    }
}

/// Convenient crate-wide `Result` alias.
pub type Result<T> = std::result::Result<T, CatEarsError>;
