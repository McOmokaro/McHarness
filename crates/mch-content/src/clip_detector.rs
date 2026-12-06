//! Viral clip detection from transcripts.

use serde::{Deserialize, Serialize};
use crate::{Result, ContentError};

/// Configuration for clip detection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipConfig {
    /// Minimum clip duration (seconds).
    pub min_duration: f64,
    /// Maximum clip duration (seconds).
    pub max_duration: f64,
    /// Minimum viral score threshold.
    pub min_viral_score: f64,
    /// Keywords that indicate viral potential.
    pub viral_keywords: Vec<String>,
    /// Keywords that reduce viral potential.
    pub negative_keywords: Vec<String>,
    /// Minimum engagement rate (0.0-1.0).
    pub min_engagement_rate: f32,
}

impl Default for ClipConfig {
    fn default() -> Self {
        Self {
            min_duration: 15.0,
            max_duration: 60.0,
            min_viral_score: 0.6,
            viral_keywords: vec![
                "secret".to_string(),
                "shocking".to_string(),
                "unbelievable".to_string(),
                "amazing".to_string(),
                "incredible".to_string(),
                "mind-blowing".to_string(),
                "life-changing".to_string(),
                "must watch".to_string(),
                "you won't believe".to_string(),
                "game changer".to_string(),
                "revealed".to_string(),
                "exposed".to_string(),
                "secret".to_string(),
                "hidden".to_string(),
                "truth".to_string(),
                "mistake".to_string(),
                "warning".to_string(),
                "urgent".to_string(),
                "breaking".to_string(),
                "exclusive".to_string(),
            ],
            negative_keywords: vec![
                "boring".to_string(),
                "skip".to_string(),
                "advertisement".to_string(),
                "sponsored".to_string(),
                "advertisement".to_string(),
            ],
            min_engagement_rate: 0.05,
        }
    }
}

/// A detected viral clip candidate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViralClip {
    pub start_time: f64,
    pub end_time: f64,
    pub duration: f64,
    pub text: String,
    pub score: f64,
    pub score_components: Vec<ClipScoreComponent>,
    pub suggested_title: String,
    pub hashtags: Vec<String>,
}

/// Score component breakdown.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipScoreComponent {
    pub factor: String,
    pub score: f64,
    pub weight: f32,
    pub reasoning: String,
}

/// Aggregate clip score.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipScore {
    pub total: f64,
    pub components: Vec<ClipScoreComponent>,
    pub viral_potential: ViralPotential,
}

/// Viral potential tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViralPotential {
    Viral,
    High,
    Medium,
    Low,
    None,
}

impl ClipScore {
    pub fn from_components(components: Vec<ClipScoreComponent>) -> Self {
        let total = components.iter().map(|c| c.score * c.weight as f64).sum::<f64>();
        let viral_potential = if total >= 0.8 {
            ViralPotential::Viral
        } else if total >= 0.6 {
            ViralPotential::High
        } else if total >= 0.4 {
            ViralPotential::Medium
        } else if total >= 0.2 {
            ViralPotential::Low
        } else {
            ViralPotential::None
        };
        Self {
            total,
            components,
            viral_potential,
        }
    }
}

/// Clip detector using NLP heuristics on transcript segments.
pub struct ClipDetector {
    config: ClipConfig,
}

impl ClipDetector {
    pub fn new(config: ClipConfig) -> Self {
        Self { config }
    }

    /// Analyze transcript segments and detect potential viral clips.
    pub fn detect_clips(&self, segments: &[crate::transcript::TranscriptSegment]) -> Vec<ViralClip> {
        let mut clips = Vec::new();
        let mut window = Vec::new();
        let mut window_duration = 0.0;

        for segment in segments {
            window.push(segment);
            window_duration += segment.duration;

            // Check if window exceeds max duration
            while window_duration > self.config.max_duration {
                window.remove(0);
                window_duration = window.iter().map(|s| s.duration).sum();
            }

            // Check if window meets minimum duration
            if window_duration >= self.config.min_duration {
                let combined_text = window.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
                let score = self.score_text(&combined_text);

                if score.total >= self.config.min_viral_score {
                    let start_time = window.first().map(|s| s.start).unwrap_or(0.0);
                    let end_time = window.last().map(|s| s.start + s.duration).unwrap_or(0.0);

                    let clip = ViralClip {
                        start_time,
                        end_time,
                        duration: end_time - start_time,
                        text: combined_text,
                        score: score.total,
                        score_components: score.components,
                        suggested_title: self.generate_title(&window),
                        hashtags: self.generate_hashtags(&window),
                    };
                    clips.push(clip);
                }
            }
        }

        // Sort by score descending
        // Sort by score descending
        clips.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        clips
    }

    fn score_text(&self, text: &str) -> ClipScore {
        let text_lower = text.to_lowercase();
        let mut components = Vec::new();
        let mut total: f64 = 0.0;

        // Check viral keywords
        let mut viral_score = 0.0;
        for keyword in &self.config.viral_keywords {
            if text_lower.contains(&keyword.to_lowercase()) {
                viral_score += 1.0;
            }
        }
        viral_score = (viral_score / self.config.viral_keywords.len() as f64).min(1.0);
        components.push(ClipScoreComponent {
            factor: "viral_keywords".to_string(),
            score: viral_score,
            weight: 0.3,
            reasoning: format!("Found {} viral keywords", viral_score as usize),
        });
        total += viral_score * 0.3;

        // Check negative keywords
        let mut penalty = 0.0;
        for keyword in &self.config.negative_keywords {
            if text_lower.contains(&keyword.to_lowercase()) {
                penalty += 1.0;
            }
        }
        penalty = (penalty / self.config.negative_keywords.len() as f64).min(1.0);
        components.push(ClipScoreComponent {
            factor: "negative_keywords".to_string(),
            score: -penalty,
            weight: 0.2,
            reasoning: format!("Found {} negative keywords", penalty as usize),
        });
        total -= penalty * 0.2;

        // Length scoring (prefer 15-60 seconds)
        // This would need duration info from segments
        let length_score = 0.5; // placeholder
        components.push(ClipScoreComponent {
            factor: "duration".to_string(),
            score: length_score,
            weight: 0.1,
            reasoning: "Optimal duration for viral clips".to_string(),
        });
        total += length_score * 0.1;

        // Engagement signals (questions, exclamations, etc.)
        let text_lower = text.to_lowercase();
        let engagement_score = self.score_engagement(&text_lower);
        components.push(ClipScoreComponent {
            factor: "engagement".to_string(),
            score: engagement_score,
            weight: 0.2,
            reasoning: "Engagement signals detected".to_string(),
        });
        total += engagement_score * 0.2;

        // Normalize to 0-1
        let total = total.max(0.0).min(1.0);
        ClipScore::from_components(components)
    }

    fn score_engagement(&self, text: &str) -> f64 {
        let mut score = 0.0;
        let exclamation_count = text.matches('!').count() as f64;
        let question_count = text.matches('?').count() as f64;
        let caps_words = text.split_whitespace().filter(|w| w.chars().all(|c| c.is_uppercase()) && w.len() > 2).count() as f64;

        score += (exclamation_count * 0.1).min(1.0);
        score += (question_count * 0.1).min(1.0);
        score += (caps_words * 0.05).min(1.0);
        score.min(1.0)
    }

    fn generate_title(&self, segments: &[&crate::transcript::TranscriptSegment]) -> String {
        let text = segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
        let words: Vec<&str> = text.split_whitespace().take(10).collect();
        if words.is_empty() {
            "Viral Clip".to_string()
        } else {
            format!("{}...", words.join(" "))
        }
    }

    fn generate_hashtags(&self, segments: &[&crate::transcript::TranscriptSegment]) -> Vec<String> {
        let text = segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ").to_lowercase();
        let mut hashtags = Vec::new();

        let hashtag_keywords = ["viral", "trending", "fyp", "shorts", "reels", "tiktok", "youtube"];
        for kw in hashtag_keywords {
            if segments.iter().any(|s| s.text.to_lowercase().contains(kw)) {
                hashtags.push(format!("#{}", kw));
            }
        }

        // Add domain-specific tags
        let full_text = segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ").to_lowercase();
        if full_text.contains("ai") || full_text.contains("artificial intelligence") {
            hashtags.push("#AI".to_string());
        }
        if full_text.contains("crypto") || full_text.contains("bitcoin") {
            hashtags.push("#crypto".to_string());
        }
        if full_text.contains("tech") || full_text.contains("programming") {
            hashtags.push("#tech".to_string());
        }

        hashtags.truncate(10);
        hashtags
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clip_detection() {
        let config = ClipConfig::default();
        let detector = ClipDetector::new(config);

        let segments = vec![
            crate::transcript::TranscriptSegment {
                start: 0.0,
                duration: 5.0,
                text: "This is UNBELIEVABLE! You won't believe what happens next!".to_string(),
                speaker: None,
            },
            crate::transcript::TranscriptSegment {
                start: 5.0,
                duration: 5.0,
                text: "This secret will change everything!".to_string(),
                speaker: None,
            },
        ];

        let clips = detector.detect_clips(&segments);
        assert!(!clips.is_empty());
        assert!(clips[0].score > 0.5);
    }

    #[test]
    fn test_viral_keywords() {
        let config = ClipConfig::default();
        let detector = ClipDetector::new(config);

        let text = "This is UNBELIEVABLE! You won't believe this secret!";
        let score = detector.score_text(text);
        assert!(score.total > 0.5);
    }

    #[test]
    fn test_negative_keywords() {
        let config = ClipConfig::default();
        let detector = ClipDetector::new(config);

        let text = "This is a boring advertisement for our sponsor";
        let score = detector.score_text(text);
        assert!(score.total < 0.5); // Should be penalized
    }
}