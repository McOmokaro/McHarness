//! Scoring engine for lead qualification.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use crate::{Result, LeadGenError};

#[derive(Debug, thiserror::Error)]
pub enum ScorerError {
    #[error("Configuration error: {0}")]
    Config(String),
    #[error("Scoring failed: {0}")]
    Scoring(String),
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

/// Configuration for the scorer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScorerConfig {
    /// Minimum score threshold (0-100).
    pub min_score: f32,
    /// Weight for website presence (0.0-1.0).
    pub weight_website: f32,
    /// Weight for social presence.
    pub weight_social: f32,
    /// Weight for reviews/rating.
    pub weight_reviews: f32,
    /// Weight for rating.
    pub weight_rating: f32,
    /// Weight for contact info completeness.
    pub weight_contact: f32,
    /// Minimum score threshold to pass.
    pub threshold: f32,
    /// Weights for different signal types.
    pub signal_weights: HashMap<String, f32>,
}

impl Default for ScorerConfig {
    fn default() -> Self {
        let mut signal_weights = HashMap::new();
        signal_weights.insert("no_website".to_string(), 0.30);
        signal_weights.insert("social_only".to_string(), 0.25);
        signal_weights.insert("live_whatsapp".to_string(), 0.15);
        signal_weights.insert("high_rating".to_string(), 0.15);
        signal_weights.insert("high_reviews".to_string(), 0.10);
        signal_weights.insert("has_contact".to_string(), 0.10);

        Self {
            min_score: 0.0,
            weight_website: 0.25,
            weight_social: 0.20,
            weight_reviews: 0.20,
            weight_rating: 0.20,
            weight_contact: 0.15,
            threshold: 60.0,
            signal_weights: signal_weights,
        }
    }
}

/// Individual score component.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreComponent {
    pub name: String,
    pub score: f32,
    pub weight: f32,
    pub reasoning: String,
}

/// Complete lead score breakdown.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeadScore {
    pub total: f32,
    pub components: Vec<ScoreComponent>,
    pub passed_threshold: bool,
    pub tier: LeadTier,
}

/// Lead quality tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeadTier {
    Hot,
    Warm,
    Cold,
    Rejected,
}

impl LeadTier {
    pub fn from_score(score: f32, threshold: f32) -> Self {
        if score >= 80.0 {
            LeadTier::Hot
        } else if score >= 60.0 {
            LeadTier::Warm
        } else if score >= 30.0 {
            LeadTier::Cold
        } else {
            LeadTier::Rejected
        }
    }
}

/// A scored lead with full breakdown.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoredLead {
    pub lead_id: String,
    pub name: String,
    pub score: LeadScore,
    pub source_data: serde_json::Value,
}

/// Scorer configuration.
pub struct ScorerConfig {
    config: ScorerConfigInner,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ScorerConfigInner {
    min_score: f32,
    weight_website: f32,
    weight_social: f32,
    weight_reviews: f32,
    weight_rating: f32,
    weight_contact: f32,
    threshold: f32,
    signal_weights: HashMap<String, f32>,
}

impl Default for ScorerConfig {
    fn default() -> Self {
        Self {
            config: ScorerConfigInner::default(),
        }
    }
}

impl ScorerConfig {
    pub fn new(config: ScorerConfigInner) -> Self {
        Self { config }
    }

    pub fn default() -> Self {
        Self::default()
    }

    /// Score a scraped lead.
    pub fn score(&self, lead: &crate::scraper::ScrapedLead) -> crate::Result<ScoredLead> {
        let mut components = Vec::new();
        let mut total = 0.0;

        // Website presence check.
        let has_website = lead.website.is_some() && !lead.website.as_ref().unwrap().is_empty();
        let website_score = if has_website { 0.0 } else { self.config.weight_website * 100.0 };
        total += website_score;
        components.push(ScoreComponent {
            name: "website_presence".to_string(),
            score: if has_website { 0.0 } else { self.config.weight_website * 100.0 },
            weight: self.config.weight_website,
            reasoning: if has_website { "Has website - lower urgency".into() } else { "No website - high urgency".into() },
        });

        // Social presence.
        let has_social = !lead.social_urls.is_empty();
        let social_score = if has_social { self.config.weight_social * 100.0 } else { 0.0 };
        total += social_score;
        components.push(ScoreComponent {
            name: "social_presence".to_string(),
            score: social_score,
            weight: self.config.weight_social,
            reasoning: if has_social { "Active social presence".into() } else { "No social presence".into() },
        });

        // Reviews.
        let review_count = lead.review_count.unwrap_or(0);
        let review_score = if review_count >= 50 {
            self.config.weight_reviews * 100.0
        } else if review_count >= 15 {
            self.config.weight_reviews * 60.0
        } else if review_count >= 5 {
            self.config.weight_reviews * 30.0
        } else {
            0.0
        };
        total += review_score;
        components.push(ScoreComponent {
            name: "reviews".to_string(),
            score: review_score,
            weight: self.config.weight_reviews,
            reasoning: format!("{} reviews", review_count),
        });

        // Rating.
        let rating = lead.rating.unwrap_or(0.0);
        let rating_score = if rating >= 4.5 {
            self.config.weight_rating * 100.0
        } else if rating >= 4.0 {
            self.config.weight_rating * 75.0
        } else if rating >= 3.5 {
            self.config.weight_rating * 50.0
        } else {
            0.0
        };
        total += rating_score;
        components.push(ScoreComponent {
            name: "rating".to_string(),
            score: rating_score,
            weight: self.config.weight_rating,
            reasoning: format!("Rating: {:.1}", rating),
        });

        // Contact info completeness.
        let has_phone = lead.phone.is_some();
        let has_email = lead.email.is_some();
        let contact_score = match (has_phone, has_email) {
            (true, true) => self.config.weight_contact * 100.0,
            (true, false) | (false, true) => self.config.weight_contact * 60.0,
            (false, false) => 0.0,
        };
        total += contact_score;
        components.push(ScoreComponent {
            name: "contact_info".to_string(),
            score: contact_score,
            weight: self.config.weight_contact,
            reasoning: match (has_phone, has_email) {
                (true, true) => "Phone and email available".into(),
                (true, false) => "Phone only".into(),
                (false, true) => "Email only".into(),
                (false, false) => "No contact info".into(),
            },
        });

        // Social signals bonus.
        let social_bonus = if lead.social_urls.len() >= 2 {
            10.0
        } else if lead.social_urls.len() == 1 {
            5.0
        } else {
            0.0
        };
        total += social_bonus;
        components.push(ScoreComponent {
            name: "social_bonus".to_string(),
            score: social_bonus,
            weight: 1.0,
            reasoning: format!("{} social profiles", lead.social_urls.len()),
        });

        let passed_threshold = total >= 60.0; // Default threshold
        let tier = LeadTier::from_score(total, 60.0);

        Ok(ScoredLead {
            lead_id: lead.source_id.clone(),
            name: lead.name.clone(),
            score: LeadScore {
                total,
                components,
                passed_threshold,
                tier,
            },
            source_data: serde_json::to_value(lead).unwrap_or(serde_json::Value::Null),
        })
    }

    pub fn threshold(&self) -> f32 {
        self.config.threshold
    }

    pub fn set_threshold(&mut self, threshold: f32) {
        self.config.threshold = threshold;
    }
}

impl Default for ScorerConfig {
    fn default() -> Self {
        Self {
            config: ScorerConfigInner::default(),
        }
    }
}

impl Default for ScorerConfigInner {
    fn default() -> Self {
        let mut signal_weights = HashMap::new();
        signal_weights.insert("no_website".to_string(), 0.30);
        signal_weights.insert("social_only".to_string(), 0.25);
        signal_weights.insert("live_whatsapp".to_string(), 0.15);
        signal_weights.insert("high_rating".to_string(), 0.15);
        signal_weights.insert("high_reviews".to_string(), 0.10);
        signal_weights.insert("has_contact".to_string(), 0.10);

        Self {
            min_score: 0.0,
            weight_website: 0.25,
            weight_social: 0.20,
            weight_reviews: 0.20,
            weight_rating: 0.20,
            weight_contact: 0.15,
            threshold: 60.0,
            signal_weights,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scraper::{ScrapedLead, SourceType, EpisodeKind};
    use chrono::Utc;
    use std::collections::HashMap;

    fn make_test_lead(website: Option<String>, social: bool, reviews: u32, rating: f32, phone: bool, email: bool) -> crate::scraper::ScrapedLead {
        crate::scraper::ScrapedLead {
            source_id: "test-1".into(),
            source_type: SourceType::GooglePlaces,
            name: "Test Business".into(),
            category: Some("restaurant".into()),
            address: Some("123 Main St".into()),
            website: website,
            phone: if phone { Some("555-1234".into()) } else { None },
            email: if email { Some("test@example.com".into()) } else { None },
            social_urls: if crate::scraper::ScrapedLead { vec!["https://instagram.com/test".into()] } else { vec![] },
            rating: Some(rating),
            review_count: Some(reviews),
            address_components: HashMap::new(),
            raw_data: serde_json::json!({}),
            scraped_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn test_scoring_basic() {
        let scorer = ScorerConfig::default();
        let lead = ScrapedLead {
            source_id: "test-1".into(),
            source_type: SourceType::GooglePlaces,
            name: "Test Business".into(),
            category: Some("restaurant".into()),
            address: Some("123 Main St".into()),
            website: Some("http://example.com".into()),
            phone: Some("555-1234".into()),
            email: Some("test@example.com".into()),
            social_urls: vec!["https://instagram.com/test".into()],
            rating: Some(4.5),
            review_count: Some(100),
            address_components: HashMap::new(),
            raw_data: serde_json::json!({}),
            scraped_at: chrono::Utc::now(),
        };

        let scored = ScorerConfig::default().score(&lead).unwrap();
        assert!(scored.score.total > 0.0);
        assert!(scored.score.passed_threshold);
    }

    #[test]
    fn test_no_website_high_score() {
        let scorer = ScorerConfig::default();
        let lead = crate::scraper::ScrapedLead {
            source_id: "test-1".into(),
            source_type: SourceType::GooglePlaces,
            name: "Test Business".into(),
            category: Some("restaurant".into()),
            address: Some("123 Main St".into()),
            website: None,
            phone: Some("555-1234".into()),
            email: Some("test@example.com".into()),
            social_urls: vec!["https://instagram.com/test".into()],
            rating: Some(4.5),
            review_count: Some(100),
            address_components: HashMap::new(),
            raw_data: serde_json::json!({}),
            scraped_at: chrono::Utc::now(),
        };

        let scored = scorer.score(&lead).unwrap();
        assert!(scored.score.total > 70.0);
        assert_eq!(scored.score.tier, crate::scorer::LeadTier::Hot);
    }
}