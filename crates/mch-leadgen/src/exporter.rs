//! Export functionality for leads.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use crate::{Result, LeadGenError};

#[derive(Debug, thiserror::Error)]
pub enum ExporterError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("Google Sheets API error: {0}")]
    GoogleSheets(String),
    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),
    #[error("Configuration error: {0}")]
    Config(String),
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Json,
    JsonLines,
    Csv,
    GoogleSheets,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExporterConfig {
    pub format: ExportFormat,
    pub output_path: Option<String>,
    pub google_sheets: Option<GoogleSheetsConfig>,
    pub include_headers: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleSheetsConfig {
    pub spreadsheet_id: String,
    pub sheet_name: String,
    pub credentials_path: Option<String>,
    pub service_account_key: Option<String>,
}

impl Default for ExporterConfig {
    fn default() -> Self {
        Self {
            format: ExportFormat::Json,
            output_path: None,
            google_sheets: None,
            include_headers: true,
        }
    }
}

/// Result of an export operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportResult {
    pub format: ExportFormat,
    pub records_exported: usize,
    pub output_path: Option<String>,
    pub spreadsheet_url: Option<String>,
    pub timestamp: chrono::DateTime<chrono::Utc>,
}

/// Trait for exporting leads.
pub trait Exporter: Send + Sync {
    fn export(&self, leads: &[crate::scorer::ScoredLead]) -> impl std::future::Future<Output = crate::Result<ExportResult>> + Send;
}

/// JSON exporter.
pub struct JsonExporter {
    config: ExporterConfig,
}

impl JsonExporter {
    pub fn new(config: ExporterConfig) -> Self {
        Self { config }
    }
}

impl Exporter for JsonExporter {
    async fn export(&self, leads: &[crate::scorer::ScoredLead]) -> crate::Result<ExportResult> {
        let json = serde_json::to_string_pretty(leads)?;
        let path = self.config.output_path.as_deref().unwrap_or("leads.json");
        tokio::fs::write(path, json).await?;

        Ok(ExportResult {
            format: ExportFormat::Json,
            records_exported: leads.len(),
            output_path: Some(path.to_string()),
            spreadsheet_url: None,
            timestamp: chrono::Utc::now(),
        })
    }
}

/// JSON Lines exporter.
pub struct JsonLinesExporter {
    config: ExporterConfig,
}

impl JsonLinesExporter {
    pub fn new(config: ExporterConfig) -> Self {
        Self { config }
    }
}

impl Exporter for JsonLinesExporter {
    async fn export(&self, leads: &[crate::scorer::ScoredLead]) -> crate::Result<ExportResult> {
        let mut writer = Vec::new();
        for lead in leads {
            let line = serde_json::to_string(lead)?;
            writer.extend_from_slice(line.as_bytes());
            writer.push(b'\n');
        }
        let path = self.config.output_path.as_deref().unwrap_or("leads.jsonl");
        tokio::fs::write(path, writer).await?;

        Ok(ExportResult {
            format: ExportFormat::JsonLines,
            records_exported: leads.len(),
            output_path: Some(path.to_string()),
            spreadsheet_url: None,
            timestamp: chrono::Utc::now(),
        })
    }
}

/// CSV exporter.
pub struct CsvExporter {
    config: ExporterConfig,
}

impl CsvExporter {
    pub fn new(config: ExporterConfig) -> Self {
        Self { config }
    }
}

impl Exporter for CsvExporter {
    async fn export(&self, leads: &[crate::scorer::ScoredLead]) -> crate::Result<ExportResult> {
        let path = self.config.output_path.as_deref().unwrap_or("leads.csv");
        let mut writer = csv::Writer::from_path(path)?;

        // Write headers if enabled
        if self.config.include_headers {
            writer.write_record(&[
                "lead_id", "name", "total_score", "tier", "passed_threshold",
                "components"
            ])?;
        }

        for lead in leads {
            let components = serde_json::to_string(&lead.score.components)?;
            writer.write_record(&[
                &lead.lead_id,
                &lead.name,
                &lead.score.total.to_string(),
                &format!("{:?}", lead.score.tier),
                &lead.score.passed_threshold.to_string(),
                &serde_json::to_string(&lead.score.components).unwrap_or_default(),
            ])?;
        }

        writer.flush()?;

        Ok(ExportResult {
            format: ExportFormat::Csv,
            records_exported: leads.len(),
            output_path: Some(path.to_string()),
            spreadsheet_url: None,
            timestamp: chrono::Utc::now(),
        })
    }
}

/// Google Sheets exporter.
pub struct GoogleSheetsExporter {
    config: ExporterConfig,
    client: reqwest::Client,
}

impl GoogleSheetsExporter {
    pub fn new(config: ExporterConfig) -> Result<Self> {
        let client = reqwest::Client::new();
        Ok(Self { config, client })
    }
}

impl Exporter for GoogleSheetsExporter {
    async fn export(&self, leads: &[crate::scorer::ScoredLead]) -> crate::Result<ExportResult> {
        let config = self.config.google_sheets.as_ref()
            .ok_or_else(|| crate::LeadGenError::Exporter(crate::exporter::ExporterError::Config(
                "Google Sheets config required".into()
            )))?;

        // This would use the Google Sheets API v4
        // For now, return a placeholder
        Ok(ExportResult {
            format: ExportFormat::GoogleSheets,
            records_exported: leads.len(),
            output_path: None,
            spreadsheet_url: Some(format!("https://docs.google.com/spreadsheets/d/{}", config.google_sheets.as_ref().unwrap().spreadsheet_id)),
            timestamp: chrono::Utc::now(),
        })
    }
}

/// Factory for creating exporters.
pub struct ExporterFactory;

impl ExporterFactory {
    pub fn create(config: ExporterConfig) -> Result<Box<dyn Exporter>> {
        match config.format {
            ExportFormat::Json => Ok(Box::new(JsonExporter::new(config))),
            ExportFormat::JsonLines => Ok(Box::new(JsonLinesExporter::new(config))),
            ExportFormat::Csv => Ok(Box::new(CsvExporter::new(config))),
            ExportFormat::GoogleSheets => Ok(Box::new(GoogleSheetsExporter::new(config)?)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_json_exporter() {
        let config = ExporterConfig {
            format: ExportFormat::Json,
            output_path: Some("/tmp/test_leads.json".into()),
            ..Default::default()
        };
        let exporter = JsonExporter::new(config);
        
        let lead = crate::scorer::ScoredLead {
            lead_id: "test-1".into(),
            name: "Test Business".into(),
            score: crate::scorer::LeadScore {
                total: 85.0,
                components: vec![],
                passed_threshold: true,
                tier: crate::scorer::LeadTier::Hot,
            },
            source_data: serde_json::json!({}),
        };

        let exporter = JsonExporter::new(config);
        let result = exporter.export(&[lead]).await.unwrap();
        assert_eq!(result.format, ExportFormat::Json);
        assert_eq!(result.records_exported, 1);
    }

    #[tokio::test]
    async fn test_csv_exporter() {
        let config = ExporterConfig {
            format: ExportFormat::Csv,
            output_path: Some("/tmp/test_leads.csv".into()),
            include_headers: true,
            ..Default::default()
        };
        let exporter = CsvExporter::new(config);
        
        let lead = crate::scorer::ScoredLead {
            lead_id: "test-1".into(),
            name: "Test Business".into(),
            score: crate::scorer::LeadScore {
                total: 85.0,
                components: vec![],
                passed_threshold: true,
                tier: crate::scorer::LeadTier::Hot,
            },
            source_data: serde_json::json!({}),
        };

        let result = exporter.export(&[lead]).await.unwrap();
        assert_eq!(result.format, ExportFormat::Csv);
        assert_eq!(result.records_exported, 1);
    }
}