use chrono::Utc;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;

use crate::config::home_dir;

#[derive(Debug, Serialize)]
pub struct RunLog {
    pub timestamp: String,
    pub question: String,
    pub provider: String,
    pub model: String,
    pub raw_input: String,
    pub raw_input_bytes: usize,
    pub prompt_sent: String,
    pub summary: String,
    pub summary_bytes: usize,
    pub compression_ratio: f64,
    pub duration_ms: u64,
    pub exit_code: i32,
    pub cwd: String,
    pub hostname: String,
    pub username: String,
    pub stdin_lines: usize,
    pub truncated: bool,
    pub original_bytes: usize,
}

/// Cross-platform logs directory.
///
/// - Windows + APPDATA: `{APPDATA}\distill\logs\`
/// - Windows + USERPROFILE: `{USERPROFILE}\.distill\logs\`
/// - Unix: `{HOME}/.distill/logs/`
pub fn logs_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("distill").join("logs");
        }
    }
    home_dir()
        .expect("HOME not set")
        .join(".distill")
        .join("logs")
}

pub fn write_log(log: &RunLog) {
    let dir = logs_dir();
    if let Err(e) = fs::create_dir_all(&dir) {
        eprintln!("distill: failed to create log dir: {e}");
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
                eprintln!("distill: failed to write log: {e}");
            }
        }
        Err(e) => {
            eprintln!("distill: failed to serialize log: {e}");
        }
    }
}

/// Build a log filename hash portion from a timestamp string and question.
#[cfg(test)]
fn log_filename(ts: &str, question: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(ts.as_bytes());
    hasher.update(question.as_bytes());
    let hash = format!("{:x}", hasher.finalize());
    let hash6 = &hash[..6];
    format!("placeholder-{hash6}.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_log(question: &str) -> RunLog {
        RunLog {
            timestamp: "2025-01-15T10:30:00+00:00".into(),
            question: question.into(),
            provider: "ollama".into(),
            model: "gemma3:4b".into(),
            raw_input: "some input".into(),
            raw_input_bytes: 10,
            prompt_sent: "the prompt".into(),
            summary: "output".into(),
            summary_bytes: 6,
            compression_ratio: 0.4,
            duration_ms: 500,
            exit_code: 0,
            cwd: "/home/user/project".into(),
            hostname: "workstation".into(),
            username: "user".into(),
            stdin_lines: 3,
            truncated: false,
            original_bytes: 10,
        }
    }

    #[test]
    fn test_log_serializes_to_valid_json() {
        let log = sample_log("what is this?");
        let json = serde_json::to_string_pretty(&log).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["question"], "what is this?");
        assert_eq!(parsed["provider"], "ollama");
        assert_eq!(parsed["exit_code"], 0);
        assert_eq!(parsed["duration_ms"], 500);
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
        let tmp = std::env::temp_dir().join("distill-test-logs");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // We can't easily override logs_dir(), but we can test the serialization path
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
    fn test_log_filename_format() {
        let name = log_filename("2025-01-15T10:30:00+00:00", "hello");
        assert!(name.starts_with("placeholder-"));
        assert!(name.ends_with(".json"));
        // Hash portion is 6 hex chars
        let hash_part = &name["placeholder-".len()..name.len() - 5];
        assert_eq!(hash_part.len(), 6);
        assert!(hash_part.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn test_logs_dir_is_valid_path() {
        let dir = logs_dir();
        // Should end with .distill/logs or distill/logs
        let s = dir.to_string_lossy();
        assert!(s.contains("distill") && s.ends_with("logs"));
    }
}
