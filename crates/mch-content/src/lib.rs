//! mch-content — Content Engine for McHarness.
//!
//! Extracts transcripts from videos, detects high-viral-potential clips,
//! and exports them for distribution.

pub mod transcript;
pub mod clip_detector;
pub mod exporter;

pub use transcript::{TranscriptExtractor, TranscriptConfig, TranscriptSegment, TranscriptResult};
pub use clip_detector::{ClipDetector, ClipConfig, ViralClip, ClipScore, ClipScoreComponent};
pub use exporter::{ContentExporter, ExportConfig, ExportFormat, ExportResult};

#[derive(Debug, thiserror::Error)]
pub enum ContentError {
    #[error("Transcript extraction failed: {0}")]
    Transcript(String),
    #[error("Clip detection failed: {0}")]
    ClipDetection(String),
    #[error("Export failed: {0}")]
    Export(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, ContentError>;