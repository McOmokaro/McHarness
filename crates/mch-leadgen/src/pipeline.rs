//! Lead generation pipeline orchestrating scraper, scorer, and exporter.

use crate::{Result, LeadGenError};
use crate::scraper::{Scraper, ScraperConfig, ScrapedLead, SourceType};
use crate::scorer::{ScorerConfig, ScoredLead};
use crate::exporter::{Exporter, ExporterConfig, ExportFormat, ExportResult, ExporterFactory};
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::Arc;

/// Pipeline configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineConfig {
    pub scrapers: Vec<ScraperConfig>,
    pub scorer_config: ScorerConfig,
    pub exporter_config: ExporterConfig,
    pub max_concurrent_scrapers: usize,
    pub max_leads_per_source: usize,
    pub min_score_threshold: f32,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            scrapers: vec![],
            scorer_config: ScorerConfig::default(),
            exporter_config: ExporterConfig::default(),
            max_concurrent_scrapers: 3,
            max_leads_per_source: 100,
            min_score_threshold: 60.0,
        }
    }
}

/// Result of a pipeline run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineResult {
    pub total_scraped: usize,
    pub total_scored: usize,
    pub total_exported: usize,
    pub high_quality_leads: usize,
    pub export_results: Vec<crate::exporter::ExportResult>,
    pub errors: Vec<String>,
    pub duration_ms: u64,
}

impl Default for PipelineResult {
    fn default() -> Self {
        Self {
            total_scraped: 0,
            total_scored: 0,
            total_exported: 0,
            high_quality_leads: 0,
            export_results: vec![],
            errors: vec![],
            duration_ms: 0,
        }
    }
}

/// Trait for a pipeline stage.
#[async_trait::async_trait]
pub trait PipelineStage: Send + Sync {
    fn name(&self) -> &'static str;
    async fn execute(&self, input: StageInput) -> anyhow::Result<StageOutput>;
}

#[derive(Debug, Clone)]
pub struct StageInput {
    pub data: serde_json::Value,
    pub config: serde_json::Value,
}

#[derive(Debug, Clone)]
pub struct StageOutput {
    pub data: serde_json::Value,
    pub metadata: std::collections::HashMap<String, serde_json::Value>,
}

/// Pipeline orchestrator.
pub struct LeadGenPipeline {
    config: PipelineConfig,
    scrapers: Vec<Box<dyn crate::scraper::Scraper>>,
    scorer: crate::scorer::ScorerConfig,
    exporters: Vec<Box<dyn crate::exporter::Exporter>>,
}

impl LeadGenPipeline {
    pub fn new(config: PipelineConfig) -> Result<Self> {
        let scrapers = Self::build_scrapers(&config.scrapers)?;
        let scorer = ScorerConfig::new(config.scorer_config);
        let exporters = ExporterFactory::create(config.exporter_config.clone())?;

        Ok(Self {
            config,
            scrapers,
            scorer,
            exporters,
        })
    }

    fn build_scrapers(configs: &[crate::scraper::ScraperConfig]) -> Result<Vec<Box<dyn crate::scraper::Scraper>>> {
        let mut scrapers: Vec<Box<dyn crate::scraper::Scraper>> = Vec::new();
        for config in configs {
            // For now, only Google Places is implemented
            if config.base_url.contains("places.googleapis.com") || config.base_url.contains("places.googleapis.com") {
                scrapers.push(Box::new(crate::scraper::GooglePlacesScraper::new(config.clone())?));
            }
        }
        Ok(scrapers)
    }

    /// Run the full pipeline: scrape -> score -> export.
    pub async fn run(&self, queries: &[String]) -> anyhow::Result<PipelineResult> {
        let start = std::time::Instant::now();
        let mut result = PipelineResult::default();
        let mut all_leads = Vec::new();
        let mut errors = Vec::new();

        // Phase 1: Scrape
        for query in queries {
            for scraper in &self.scrapers {
                match scraper.scrape(query, &self.config.scrapers[0]).await {
                    Ok(leads) => {
                        all_leads.extend(leads);
                    }
                    Err(e) => {
                        errors.push(format!("Scraper error: {}", e));
                    }
                }
            }
        }

        result.total_scraped = all_leads.len();

        // Phase 2: Score
        let mut scored_leads = Vec::new();
        for lead in all_leads {
            match self.scorer.score(&lead) {
                Ok(scored) => {
                    if scored.score.total >= self.config.min_score_threshold {
                        scored_leads.push(scored);
                    }
                }
                Err(e) => {
                    errors.push(format!("Scoring error: {}", e));
                }
            }
        }

        result.total_scored = scored_leads.len();
        result.high_quality_leads = scored_leads.iter().filter(|l| l.score.tier == crate::scorer::LeadTier::Hot).count();

        // Phase 3: Export
        for exporter in &self.exporters {
            match exporter.export(&scored_leads).await {
                Ok(result) => result.export_results.push(result),
                Err(e) => errors.push(format!("Export error: {}", e)),
            }
        }

        result.total_exported = scored_leads.len();
        result.duration_ms = start.elapsed().as_millis() as u64;

        Ok(PipelineResult {
            total_scraped: result.total_scraped,
            total_scored: result.total_scored,
            total_exported: result.total_exported,
            high_quality_leads: result.high_quality_leads,
            export_results: result.export_results,
            errors,
            duration_ms: result.duration_ms,
        })
    }

    /// Run with a single query and return scored leads.
    pub async fn run_single(&self, query: &str) -> anyhow::Result<Vec<crate::scorer::ScoredLead>> {
        let mut all_leads = Vec::new();
        for scraper in &self.scrapers {
            let leads = scraper.scrape(query, &self.config.scrapers[0]).await?;
            all_leads.extend(leads);
        }

        let mut scored = Vec::new();
        for lead in all_leads {
            if let Ok(scored) = self.scorer.score(&lead) {
                if scored.score.total >= self.config.min_score_threshold {
                    scored.push(scored);
                }
            }
        }

        // Sort by score descending
        scored.sort_by(|a, b| b.score.total.partial_cmp(&a.score.total).unwrap());
        Ok(scored_leads)
    }
}

impl Default for LeadGenPipeline {
    fn default() -> Self {
        let config = PipelineConfig::default();
        Self::new(config).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_pipeline_creation() {
        let pipeline = LeadGenPipeline::default();
        assert!(pipeline.scrapers.is_empty());
    }

    #[tokio::test]
    async fn test_pipeline_single_query() {
        let pipeline = LeadGenPipeline::default();
        // This would need a mock scraper to work
        // let results = pipeline.run_single("test query").await;
        // assert!(results.is_ok());
    }
}