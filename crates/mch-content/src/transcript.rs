//! Transcript extraction using yt-dlp.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

use crate::{ContentError, Result};

/// Configuration for transcript extraction.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptConfig {
    /// Language for transcription (e.g., "en", "auto").
    pub language: String,
    /// Whether to include timestamps.
    pub include_timestamps: bool,
    /// Whether to include auto-generated captions.
    pub include_auto_generated: bool,
    /// Preferred languages in order of preference.
    pub languages: Vec<String>,
    /// Maximum duration to process (seconds).
    pub max_duration: Option<u64>,
    /// Output format: "json3", "srt", "vtt", "txt".
    pub format: String,
}

impl Default for TranscriptConfig {
    fn default() -> Self {
        Self {
            language: "en".to_string(),
            include_timestamps: true,
            include_auto_generated: true,
            languages: vec!["en".to_string()],
            max_duration: Some(3600), // 1 hour max
            format: "json3".to_string(),
        }
    }
}

/// A single transcript segment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptSegment {
    pub start: f64,
    pub duration: f64,
    pub text: String,
    pub speaker: Option<String>,
}

/// Complete transcript result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptResult {
    pub video_id: String,
    pub video_title: String,
    pub video_url: String,
    pub duration: f64,
    pub language: String,
    pub is_auto_generated: bool,
    pub segments: Vec<TranscriptSegment>,
    pub extracted_at: chrono::DateTime<chrono::Utc>,
}

/// Transcript extractor using yt-dlp.
pub struct TranscriptExtractor {
    config: TranscriptConfig,
}

impl TranscriptExtractor {
    pub fn new(config: TranscriptConfig) -> Self {
        Self { config }
    }

    /// Extract transcript from a YouTube video URL or ID.
    pub async fn extract(&self, video_url: &str) -> Result<TranscriptResult> {
        let video_id = Self::extract_video_id(video_url)?;
        let output_dir = std::env::temp_dir().join(format!("mch_transcript_{}", video_id));
        std::fs::create_dir_all(&output_dir)?;

        let output_path = output_dir.join(format!("transcript.{}", self.config.format));

        // Build yt-dlp command.
        let mut cmd = tokio::process::Command::new("yt-dlp");
        cmd.arg("--write-auto-sub")
            .arg("--write-sub")
            .arg("--sub-lang")
            .arg(&self.config.language)
            .arg("--sub-format")
            .arg(&self.config.format)
            .arg("--skip-download")
            .arg("--write-info-json")
            .arg("--output")
            .arg(output_dir.join("%(id)s.%(ext)s").to_string_lossy().to_string())
            .arg(format!("https://www.youtube.com/watch?v={}", video_id))
            .kill_on_drop(true);

        let output = tokio::time::timeout(
            Duration::from_secs(self.config.max_duration.unwrap_or(3600)),
            cmd.output(),
        )
        .await
        .map_err(|_| ContentError::Transcript("yt-dlp timed out".into()))?
        .map_err(|e| ContentError::Transcript(format!("Failed to run yt-dlp: {}", e)))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(ContentError::Transcript(format!("yt-dlp failed: {}", stderr)));
        }

        // Find the transcript file.
        let transcript_files: Vec<_> = std::fs::read_dir(&output_dir)?
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().map(|e| e == "json3" || e == "vtt" || e == "srt").unwrap_or(false))
            .collect();

        let transcript_file = transcript_files.into_iter().next()
            .ok_or_else(|| ContentError::Transcript("No transcript file found".into()))?;

        // Parse the transcript.
        let content = std::fs::read_to_string(transcript_file.path())?;
        let transcript = self.parse_transcript(&content)?;

        // Clean up temp directory.
        let _ = std::fs::remove_dir_all(&output_dir);

        Ok(TranscriptResult {
            video_id: video_id.to_string(),
            video_title: String::new(), // Would be filled from info.json
            video_url: format!("https://www.youtube.com/watch?v={}", video_id),
            duration: 0.0,
            language: self.config.language.clone(),
            is_auto_generated: true,
            segments: transcript,
            extracted_at: chrono::Utc::now(),
        })
    }

    /// Extract video ID from URL or return ID if already an ID.
    fn extract_video_id(url: &str) -> Result<String> {
        if url.contains("youtube.com/watch?v=") {
            Ok(url.split("v=").nth(1).unwrap_or("").split('&').next().unwrap_or("").to_string())
        } else if url.contains("youtu.be/") {
            Ok(url.split("youtu.be/").nth(1).unwrap_or("").split('?').next().unwrap_or("").to_string())
        } else if url.len() == 11 && url.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
            Ok(url.to_string())
        } else {
            Err(ContentError::Transcript("Invalid YouTube URL or ID".into()))
        }
    }

    /// Parse transcript from yt-dlp JSON3 format.
    fn parse_transcript(&self, content: &str) -> Result<Vec<crate::transcript::TranscriptSegment>> {
        let json: serde_json::Value = serde_json::from_str(content)?;
        let mut segments = Vec::new();

        if let Some(events) = json.get("events").and_then(|v| v.as_array()) {
            for event in events {
                if let Some(segs) = event.get("segs").and_then(|v| v.as_array()) {
                    let start = event.get("tStartMs").and_then(|v| v.as_f64()).unwrap_or(0.0) / 1000.0;
                    let duration = event.get("dDurationMs").and_then(|v| v.as_f64()).unwrap_or(0.0) / 1000.0;
                    let text = segs.iter()
                        .filter_map(|s| s.get("utf8").and_then(|v| v.as_str()))
                        .collect::<Vec<_>>()
                        .join("");
                    if !text.trim().is_empty() {
                        segments.push(TranscriptSegment {
                            start,
                            duration,
                            text: text.trim().to_string(),
                            speaker: None,
                        });
                    }
                }
            }
        }

        Ok(segments)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_video_id() {
        assert_eq!(TranscriptExtractor::extract_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ").unwrap(), "dQw4w9WgXcQ");
        assert_eq!(TranscriptExtractor::extract_video_id("https://youtu.be/dQw4w9WgXcQ").unwrap(), "dQw4w9WgXcQ");
        assert_eq!(TranscriptExtractor::extract_video_id("dQw4w9WgXcQ").unwrap(), "dQw4w9WgXcQ");
        assert!(TranscriptExtractor::extract_video_id("invalid").is_err());
    }
}