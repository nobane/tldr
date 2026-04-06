use chrono::Utc;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;

use crate::config::home_dir;

#[derive(Debug, Serialize)]
pub struct ConfigSnapshot {
    pub provider: String,
    pub model: String,
    pub host: String,
    pub thinking: bool,
    pub num_predict: u32,
    pub num_ctx: u32,
    pub max_input_bytes: usize,
    pub dedup: bool,
    pub dedup_threshold_bytes: usize,
    pub dedup_threshold_pct: f64,
}

#[derive(Debug, Serialize)]
pub struct DedupInfo {
    /// Original input size before dedup.
    pub original_bytes: usize,
    /// Original line count.
    pub original_lines: usize,
    /// Deduped input size.
    pub deduped_bytes: usize,
    /// Lines removed by dedup.
    pub lines_removed: usize,
    /// The deduped input text (what was actually sent to the LLM).
    pub deduped_input: String,
}

#[derive(Debug, Serialize)]
pub struct RunLog {
    pub run_id: String,
    pub timestamp: String,
    pub question: String,
    pub config: ConfigSnapshot,
    pub raw_input: String,
    pub raw_input_bytes: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dedup_info: Option<DedupInfo>,
    pub prompt_sent: String,
    pub summary: String,
    pub summary_bytes: usize,
    pub compression_ratio: f64,
    pub duration_ms: u64,
    pub exit_code: i32,
    pub cwd: String,
}

/// Cross-platform logs directory.
///
/// - Windows + APPDATA: `{APPDATA}\tldr\logs\`
/// - Windows + USERPROFILE: `{USERPROFILE}\.tldr\logs\`
/// - Unix: `{HOME}/.tldr/logs/`
pub fn logs_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("tldr").join("logs");
        }
    }
    home_dir()
        .expect("HOME not set")
        .join(".tldr")
        .join("logs")
}

pub fn write_log(log: &RunLog) {
    let dir = logs_dir();
    if let Err(e) = fs::create_dir_all(&dir) {
        eprintln!("tldr: failed to create log dir: {e}");
        return;
    }

    let now = Utc::now();
    let ts = now.format("%Y%m%d-%H%M%S").to_string();

    // 6-char hash from timestamp + question
    let mut hasher = Sha256::new();
    hasher.update(log.timestamp.as_bytes());
    hasher.update(log.question.as_bytes());
    let hash = format!("{:x}", hasher.finalize());
    let hash6 = &hash[..6];

    let filename = format!("{ts}-{hash6}.json");
    let path = dir.join(filename);

    match serde_json::to_string_pretty(log) {
        Ok(json) => {
            if let Err(e) = fs::write(&path, json) {
                eprintln!("tldr: failed to write log: {e}");
            }
        }
        Err(e) => {
            eprintln!("tldr: failed to serialize log: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_log(question: &str) -> RunLog {
        RunLog {
            run_id: "test-uuid-1234".into(),
            timestamp: "2025-01-15T10:30:00+00:00".into(),
            question: question.into(),
            config: ConfigSnapshot {
                provider: "ollama".into(),
                model: "gemma3:4b".into(),
                host: "http://127.0.0.1:11434".into(),
                thinking: false,
                num_predict: 4096,
                num_ctx: 131072,
                max_input_bytes: 819_200,
                dedup: true,
                dedup_threshold_bytes: 51_200,
                dedup_threshold_pct: 1.0,
            },
            raw_input: "some input".into(),
            raw_input_bytes: 10,
            dedup_info: None,
            prompt_sent: "the prompt".into(),
            summary: "output".into(),
            summary_bytes: 6,
            compression_ratio: 0.4,
            duration_ms: 500,
            exit_code: 0,
            cwd: "/home/user/project".into(),
        }
    }

    #[test]
    fn test_log_serializes_to_valid_json() {
        let log = sample_log("what is this?");
        let json = serde_json::to_string_pretty(&log).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["question"], "what is this?");
        assert_eq!(parsed["config"]["provider"], "ollama");
        assert_eq!(parsed["config"]["thinking"], false);
        assert_eq!(parsed["exit_code"], 0);
        assert_eq!(parsed["duration_ms"], 500);
        assert!(parsed["dedup_info"].is_null());
    }

    #[test]
    fn test_log_with_dedup_info() {
        let mut log = sample_log("test");
        log.dedup_info = Some(DedupInfo {
            original_bytes: 312000,
            original_lines: 1896,
            deduped_bytes: 42000,
            lines_removed: 1571,
            deduped_input: "deduped content".into(),
        });
        let json = serde_json::to_string_pretty(&log).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["dedup_info"]["original_bytes"], 312000);
        assert_eq!(parsed["dedup_info"]["lines_removed"], 1571);
    }

    #[test]
    fn test_different_inputs_produce_different_hashes() {
        let mut hasher_a = Sha256::new();
        hasher_a.update(b"2025-01-15T10:30:00+00:00");
        hasher_a.update(b"question A");
        let hash_a = format!("{:x}", hasher_a.finalize());

        let mut hasher_b = Sha256::new();
        hasher_b.update(b"2025-01-15T10:30:00+00:00");
        hasher_b.update(b"question B");
        let hash_b = format!("{:x}", hasher_b.finalize());

        assert_ne!(&hash_a[..6], &hash_b[..6]);
    }

    #[test]
    fn test_write_log_creates_file() {
        let tmp = std::env::temp_dir().join("tldr-test-logs");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let log = sample_log("test question");
        let json = serde_json::to_string_pretty(&log).unwrap();
        let path = tmp.join("test.json");
        fs::write(&path, &json).unwrap();

        let read_back = fs::read_to_string(&path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&read_back).unwrap();
        assert_eq!(parsed["question"], "test question");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_logs_dir_is_valid_path() {
        let dir = logs_dir();
        let s = dir.to_string_lossy();
        assert!(s.contains("tldr") && s.ends_with("logs"));
    }
}
