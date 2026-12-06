//! mch-leadgen — Autonomous Lead Generation Agent
//!
//! Implements a structured pipeline for autonomous lead discovery,
//! scoring, and export. Built on the "social-only" buying signal:
//! active social presence + no website = high-intent prospect.

pub mod scraper;
pub mod scorer;
pub mod exporter;
pub mod pipeline;

pub use scraper::{Scraper, ScraperConfig, ScrapedLead, SourceType};
pub use scorer::{Scorer, ScorerConfig, ScoredLead, LeadScore, ScoreComponent, LeadTier};
pub use exporter::{Exporter, ExporterConfig, ExportFormat, ExportResult, ExporterFactory};
pub use pipeline::{LeadGenPipeline, PipelineConfig, PipelineResult};

#[derive(Debug, thiserror::Error)]
pub enum LeadGenError {
    #[error("Scraper error: {0}")]
    Scraper(#[from] scraper::ScraperError),
    #[error("Scorer error: {0}")]
    Scorer(#[from] scorer::ScorerError),
    #[error("Exporter error: {0}")]
    Exporter(#[from] exporter::ExporterError),
    #[error("Pipeline error: {0}")]
    Pipeline(String),
    #[error("Configuration error: {0}")]
    Config(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, LeadGenError>;