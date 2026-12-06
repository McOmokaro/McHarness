//! Scraper trait and implementations for lead discovery.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use crate::{Result, LeadGenError};

#[derive(Debug, thiserror::Error)]
pub enum ScraperError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Parse error: {0}")]
    Parse(String),
    #[error("Rate limited: {0}")]
    RateLimited(String),
    #[error("Authentication failed: {0}")]
    Auth(String),
    #[error("Configuration error: {0}")]
    Config(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

/// Configuration for a scraper.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScraperConfig {
    /// API key for the service (if required)
    pub api_key: Option<String>,
    /// Base URL for the API
    pub base_url: String,
    /// Request timeout in seconds
    pub timeout_secs: u64,
    /// Maximum results per request
    pub max_results: usize,
    /// Rate limit: requests per second
    pub rate_limit_rps: f64,
    /// Custom headers
    pub headers: HashMap<String, String>,
}

impl Default for ScraperConfig {
    fn default() -> Self {
        Self {
            api_key: None,
            base_url: String::new(),
            timeout_secs: 30,
            max_results: 100,
            rate_limit_rps: 10.0,
            headers: HashMap::new(),
        }
    }
}

/// Source of the lead data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceType {
    GooglePlaces,
    GoogleMaps,
    SocialMedia,
    Website,
    Referral,
    Manual,
}

/// A scraped lead before scoring.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapedLead {
    /// Unique identifier from the source.
    pub source_id: String,
    /// Source type.
    pub source_type: SourceType,
    /// Business name.
    pub name: String,
    /// Business category/type.
    pub category: Option<String>,
    /// Full address.
    pub address: Option<String>,
    /// Phone number.
    pub phone: Option<String>,
    /// Website URL (if any).
    pub website: Option<String>,
    /// Phone number.
    pub phone: Option<String>,
    /// Email address.
    pub email: Option<String>,
    /// Social media URLs.
    pub social_urls: Vec<String>,
    /// Rating (e.g., Google rating).
    pub rating: Option<f32>,
    /// Number of reviews.
    pub review_count: Option<u32>,
    /// Address components.
    pub address_components: HashMap<String, String>,
    /// Raw data from source.
    pub raw_data: serde_json::Value,
    /// Timestamp when scraped.
    pub scraped_at: chrono::DateTime<chrono::Utc>,
}

/// Configuration for a specific scraper source.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceConfig {
    /// Source type.
    pub source_type: SourceType,
    /// Scraper-specific configuration.
    pub config: ScraperConfig,
    /// Whether this source is enabled.
    pub enabled: bool,
    /// Priority (higher = tried first).
    pub priority: i32,
}

/// Trait for scraping leads from a source.
#[async_trait]
pub trait Scraper: Send + Sync {
    /// Unique identifier for this scraper.
    fn source_type(&self) -> SourceType;

    /// Scrape leads matching the query.
    async fn scrape(&self, query: &str, config: &ScraperConfig) -> Result<Vec<ScrapedLead>>;

    /// Check if the scraper is available/healthy.
    async fn health_check(&self) -> Result<bool>;

    /// Get rate limit info.
    fn rate_limit(&self) -> (u32, std::time::Duration);
}

/// Google Places scraper implementation.
pub struct GooglePlacesScraper {
    config: ScraperConfig,
    client: reqwest::Client,
}

impl GooglePlacesScraper {
    pub fn new(config: ScraperConfig) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(config.timeout_secs))
            .build()?;
        Ok(Self { config, client })
    }

    fn build_request(&self, query: &str, config: &ScraperConfig) -> Result<reqwest::Request> {
        let url = format!("{}/places:searchText", self.config.base_url.trim_end_matches('/'));
        let mut request = self.client.post(&url)
            .header("Content-Type", "application/json")
            .json(&serde_json::json!({
                "textQuery": query,
                "maxResultCount": config.max_results,
            }));

        if let Some(key) = &config.api_key {
            request = request.header("X-Goog-Api-Key", key);
        }

        for (k, v) in &config.headers {
            request = request.header(k, v);
        }

        request.build().map_err(Into::into)
    }
}

#[async_trait]
impl Scraper for GooglePlacesScraper {
    fn source_type(&self) -> SourceType {
        SourceType::GooglePlaces
    }

    async fn scrape(&self, query: &str, config: &ScraperConfig) -> Result<Vec<ScrapedLead>> {
        let request = self.build_request(query, config)?;
        let response = self.client.execute(request).await?;

        if !response.status().is_success() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(crate::LeadGenError::Scraper(crate::scraper::ScraperError::Http(
                reqwest::Error::from(response.error_for_status().unwrap_err())
            )));
        }

        let json: serde_json::Value = response.json().await?;
        let mut leads = Vec::new();

        if let Some(places) = json.get("places").and_then(|v| v.as_array()) {
            for place in places {
                let lead = ScrapedLead {
                    source_id: place.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
                    source_type: SourceType::GooglePlaces,
                    name: place.get("displayName").and_then(|v| v.get("text")).and_then(|v| v.as_str()).unwrap_or_default().to_string(),
                    category: place.get("types").and_then(|v| v.as_array()).and_then(|a| a.first()).and_then(|v| v.as_str()).map(|s| s.to_string()),
                    address: place.get("formattedAddress").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    phone: None,
                    website: place.get("websiteUri").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    phone: place.get("nationalPhoneNumber").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    email: None,
                    social_urls: vec![],
                    rating: place.get("rating").and_then(|v| v.as_f64()).map(|f| f as f32),
                    review_count: place.get("userRatingCount").and_then(|v| v.as_u64()).map(|n| n as u32),
                    address_components: HashMap::new(),
                    raw_data: place.clone(),
                    scraped_at: chrono::Utc::now(),
                };
                leads.push(lead);
            }
        }

        Ok(leads)
    }

    async fn health_check(&self) -> Result<bool> {
        let url = format!("{}/places:searchText", self.config.base_url.trim_end_matches('/'));
        let response = self.client
            .post(&format!("{}?key={}", self.config.base_url.trim_end_matches('/'), self.config.api_key.as_deref().unwrap_or("")))
            .json(&serde_json::json!({ "textQuery": "test", "maxResultCount": 1 }))
            .send()
            .await?;

        Ok(response.status().is_success())
    }

    fn rate_limit(&self) -> (u32, std::time::Duration) {
        (10, std::time::Duration::from_secs(1))
    }
}

/// Mock scraper for testing.
pub struct MockScraper {
    leads: Vec<ScrapedLead>,
    should_fail: bool,
}

impl MockScraper {
    pub fn new(leads: Vec<ScrapedLead>) -> Self {
        Self { leads, should_fail: false }
    }

    pub fn with_failure(mut self) -> Self {
        self.should_fail = true;
        self
    }
}

#[async_trait]
impl Scraper for MockScraper {
    fn source_type(&self) -> SourceType {
        SourceType::Manual
    }

    async fn scrape(&self, _query: &str, _config: &ScraperConfig) -> Result<Vec<ScrapedLead>> {
        if self.should_fail {
            Err(crate::LeadGenError::Scraper(crate::scraper::ScraperError::Config("Mock failure".into())))
        } else {
            Ok(self.leads.clone())
        }
    }

    async fn health_check(&self) -> Result<bool> {
        Ok(!self.should_fail)
    }

    fn rate_limit(&self) -> (u32, std::time::Duration) {
        (100, std::time::Duration::from_secs(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mock_scraper_works() {
        let leads = vec![
            crate::scraper::ScrapedLead {
                source_id: "test-1".into(),
                source_type: SourceType::Manual,
                name: "Test Business".into(),
                category: Some("restaurant".into()),
                address: Some("123 Main St".into()),
                website: None,
                phone: Some("555-1234".into()),
                email: None,
                social_urls: vec![],
                rating: Some(4.5),
                review_count: Some(100),
                address_components: std::collections::HashMap::new(),
                raw_data: serde_json::json!({}),
                scraped_at: chrono::Utc::now(),
            }
        ];

        let scraper = MockScraper::new(leads);
        let config = ScraperConfig::default();
        let results = scraper.scrape("test query", &config).await.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "Test Business");
    }

    #[tokio::test]
    async fn mock_scraper_fails() {
        let scraper = MockScraper::new(vec![]).with_failure();
        let config = ScraperConfig::default();
        let result = scraper.scrape("test", &config).await;
        assert!(result.is_err());
    }
}