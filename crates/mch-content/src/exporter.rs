//! Export functionality for clips and transcripts.

use crate::{ContentError, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[cfg(feature = "csv")]
use csv::Writer;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Json,
    JsonLines,
    Csv,
    Markdown,
    Srt,
    Vtt,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportConfig {
    pub format: ExportFormat,
    pub output_dir: PathBuf,
    pub include_metadata: bool,
    pub include_timestamps: bool,
}

impl Default for ExportConfig {
    fn default() -> Self {
        Self {
            format: ExportFormat::Json,
            output_dir: std::env::temp_dir().join("mch-content-export"),
            include_metadata: true,
            include_timestamps: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportResult {
    pub format: ExportFormat,
    pub files_created: Vec<PathBuf>,
    pub clips_exported: usize,
    pub transcripts_exported: usize,
    pub total_size_bytes: u64,
    pub output_dir: PathBuf,
}

pub struct ContentExporter {
    config: ExportConfig,
}

impl ContentExporter {
    pub fn new(config: ExportConfig) -> Self {
        std::fs::create_dir_all(&config.output_dir).ok();
        Self { config }
    }

    pub async fn export_clips(&self, clips: &[crate::clip_detector::ViralClip]) -> Result<ExportResult> {
        std::fs::create_dir_all(&self.config.output_dir)?;

        let mut files_created = Vec::new();
        let mut total_size = 0u64;

        match self.config.format {
            ExportFormat::Json => {
                let path = self.config.output_dir.join("clips.json");
                let json = serde_json::to_string_pretty(&clips)?;
                std::fs::write(&path, json)?;
                let size = std::fs::metadata(&path)?.len();
                files_created.push(path);
                total_size += size;
            }
            ExportFormat::JsonLines => {
                let path = self.config.output_dir.join("clips.jsonl");
                let mut writer = std::fs::File::create(&path)?;
                for clip in clips {
                    let line = serde_json::to_string(clip)?;
                    std::io::Write::write_all(&mut writer, format!("{}\n", line).as_bytes())?;
                }
                let size = std::fs::metadata(&path)?.len();
                files_created.push(path);
                total_size += size;
            }
            ExportFormat::Csv => {
                #[cfg(feature = "csv")]
                {
                    let path = self.config.output_dir.join("clips.csv");
                    let mut writer = csv::Writer::from_path(&path)?;
                    writer.write_record(&["start_time", "end_time", "duration", "text", "score", "viral_potential", "title", "hashtags"])?;
                    for clip in clips {
                        writer.write_record(&[
                            clip.start_time.to_string(),
                            clip.end_time.to_string(),
                            clip.duration.to_string(),
                            clip.text.chars().take(100).collect::<String>(),
                            clip.score.to_string(),
                            format!("{:?}", clip.score_components.last().map(|c| c.factor.clone()).unwrap_or_default()),
                            clip.suggested_title,
                            clip.hashtags.join(","),
                        ])?;
                    }
                    writer.flush()?;
                    let size = std::fs::metadata(&path)?.len();
                    files_created.push(path);
                    total_size += size;
                }
                #[cfg(not(feature = "csv"))]
                {
                    return Err(ContentError::Export("CSV export requires 'csv' feature".into()));
                }
            }
            ExportFormat::Markdown => {
                let path = self.config.output_dir.join("clips.md");
                let mut content = String::from("# Viral Clips\n\n");
                for (i, clip) in clips.iter().enumerate() {
                    content.push_str(&format!("## Clip {}: {}\n\n", i + 1, clip.suggested_title));
                    content.push_str(&format!("**Score**: {:.2}/1.0  \n\n", clip.score));
                    content.push_str(&format!("**Potential**: {:?}  \n\n", clip.score_components.last().map(|c| c.factor.clone()).unwrap_or_else(String::new)));
                    content.push_str(&format!("**Duration**: {:.1}s ({:.1}s - {:.1}s)  \n\n", clip.duration, clip.start_time, clip.end_time));
                    content.push_str(&format!("**Text**: {}  \n\n", clip.text.chars().take(200).collect::<String>()));
                    content.push_str(&format!("**Hashtags**: {}  \n\n---\n\n", clip.hashtags.join(" ")));
                }
                std::fs::write(&path, content)?;
                let size = std::fs::metadata(&path)?.len();
                files_created.push(path);
                total_size += size;
            }
            ExportFormat::Srt => {
                let path = self.config.output_dir.join("clips.srt");
                let mut content = String::new();
                for (i, clip) in clips.iter().enumerate() {
                    content.push_str(&format!("{}\n", i + 1));
                    content.push_str(&format!("{} --> {}\n", format_time(clip.start_time), format_time(clip.end_time)));
                    content.push_str(&format!("{}\n\n", clip.text));
                }
                std::fs::write(&path, content)?;
                let size = std::fs::metadata(&path)?.len();
                files_created.push(path);
                total_size += size;
            }
            ExportFormat::Vtt => {
                let path = self.config.output_dir.join("clips.vtt");
                let mut content = String::from("WEBVTT\n\n");
                for clip in clips {
                    content.push_str(&format!("{} --> {}\n{}\n\n", format_time_vtt(clip.start_time), format_time_vtt(clip.end_time), clip.text));
                }
                std::fs::write(&path, content)?;
                let size = std::fs::metadata(&path)?.len();
                files_created.push(path);
                total_size += size;
            }
        }

        Ok(ExportResult {
            format: self.config.format,
            files_created,
            clips_exported: clips.len(),
            transcripts_exported: 0,
            total_size_bytes: total_size,
            output_dir: self.config.output_dir.clone(),
        })
    }

    pub async fn export_transcript(&self, transcript: &crate::transcript::TranscriptResult) -> Result<ExportResult> {
        std::fs::create_dir_all(&self.config.output_dir)?;

        let mut files_created = Vec::new();
        let mut total_size = 0u64;

        match self.config.format {
            ExportFormat::Json => {
                let path = self.config.output_dir.join(format!("{}.json", transcript.video_id));
                let json = serde_json::to_string_pretty(transcript)?;
                std::fs::write(&path, json)?;
                let size = std::fs::metadata(&path)?.len();
                files_created.push(path);
                total_size += size;
            }
            ExportFormat::Srt => {
                let path = self.config.output_dir.join(format!("{}.srt", transcript.video_id));
                let mut content = String::new();
                for (i, segment) in transcript.segments.iter().enumerate() {
                    content.push_str(&format!("{}\n", i + 1));
                    content.push_str(&format!("{} --> {}\n", format_time(segment.start), format_time(segment.start + segment.duration)));
                    content.push_str(&format!("{}\n\n", segment.text));
                }
                std::fs::write(&path, content)?;
                let size = std::fs::metadata(&path)?.len();
                files_created.push(path);
                total_size += size;
            }
            ExportFormat::Vtt => {
                let path = self.config.output_dir.join(format!("{}.vtt", transcript.video_id));
                let mut content = String::from("WEBVTT\n\n");
                for segment in &transcript.segments {
                    content.push_str(&format!("{} --> {}\n{}\n\n", format_time_vtt(segment.start), format_time_vtt(segment.start + segment.duration), segment.text));
                }
                std::fs::write(&path, content)?;
                let size = std::fs::metadata(&path)?.len();
                files_created.push(path);
                total_size += size;
            }
            ExportFormat::Markdown => {
                let path = self.config.output_dir.join(format!("{}.md", transcript.video_id));
                let mut content = format!("# {}\n\n", transcript.video_title);
                content.push_str(&format!("**Video ID**: {}  \n", transcript.video_id));
                content.push_str(&format!("**URL**: {}  \n", transcript.video_url));
                content.push_str(&format!("**Duration**: {:.1}s  \n", transcript.duration));
                content.push_str(&format!("**Language**: {}  \n", transcript.language));
                content.push_str(&format!("**Auto-generated**: {}  \n\n", transcript.is_auto_generated));
                content.push_str("## Transcript\n\n");
                for segment in &transcript.segments {
                    content.push_str(&format!("**[{:.1}s]** {}  \n", segment.start, segment.text));
                }
                std::fs::write(&path, content)?;
                let size = std::fs::metadata(&path)?.len();
                files_created.push(path);
                total_size += size;
            }
            _ => {}
        }

        Ok(ExportResult {
            format: self.config.format,
            files_created,
            clips_exported: 0,
            transcripts_exported: 1,
            total_size_bytes: total_size,
            output_dir: self.config.output_dir.clone(),
        })
    }
}

fn format_time(seconds: f64) -> String {
    let hours = (seconds / 3600.0).floor() as u64;
    let minutes = ((seconds % 3600.0) / 60.0).floor() as u64;
    let secs = (seconds % 60.0).floor() as u64;
    let millis = ((seconds.fract() * 1000.0).floor() as u64).min(999);
    format!("{:02}:{:02}:{:02},{:03}", hours, minutes, secs, millis)
}

fn format_time_vtt(seconds: f64) -> String {
    let hours = (seconds / 3600.0).floor() as u64;
    let minutes = ((seconds % 3600.0) / 60.0).floor() as u64;
    let secs = (seconds % 60.0).floor() as u64;
    let millis = ((seconds.fract() * 1000.0).floor() as u64).min(999);
    format!("{:02}:{:02}:{:02}.{:03}", hours, minutes, secs, millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_time() {
        assert_eq!(format_time(0.0), "00:00:00,000");
        assert_eq!(format_time(65.5), "00:01:05,500");
        assert_eq!(format_time(3661.123), "01:01:01,123");
    }

    #[test]
    fn test_format_time_vtt() {
        assert_eq!(format_time_vtt(0.0), "00:00:00.000");
        assert_eq!(format_time_vtt(65.5), "00:01:05.500");
    }
}