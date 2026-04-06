use std::collections::HashMap;

/// Result of deduplication.
pub struct DedupResult {
    /// The deduplicated text.
    pub text: String,
    /// Number of lines removed.
    pub lines_removed: usize,
    /// Original line count.
    pub original_lines: usize,
}

/// Fingerprint a line by masking any whitespace-delimited token that contains
/// a digit with "_". This normalizes timestamps, PIDs, counters, UUIDs, etc.
/// without any format-specific knowledge.
fn fingerprint(line: &str) -> String {
    line.split_whitespace()
        .map(|t| {
            if t.chars().any(|c| c.is_ascii_digit()) {
                "_"
            } else {
                t
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Deduplicate repetitive lines in the input.
///
/// Two-pass algorithm:
/// 1. Fingerprint every line and count global frequencies.
/// 2. Lines whose fingerprint appears in >= `threshold_pct`% of total lines
///    (minimum 10 occurrences) are considered "noisy." Contiguous runs of noisy
///    lines are collapsed to a single `[... N repetitive lines omitted ...]` marker.
///
/// All rare/unique lines are preserved verbatim.
pub fn dedup(input: &str, threshold_pct: f64) -> DedupResult {
    let lines: Vec<&str> = input.lines().collect();
    let n = lines.len();

    if n == 0 {
        return DedupResult {
            text: String::new(),
            lines_removed: 0,
            original_lines: 0,
        };
    }

    // Pass 1: fingerprint and count
    let fps: Vec<String> = lines.iter().map(|l| fingerprint(l)).collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for fp in &fps {
        *counts.entry(fp.as_str()).or_insert(0) += 1;
    }

    let threshold = (n as f64 * threshold_pct / 100.0).ceil() as usize;
    let threshold = threshold.max(10);

    // Pass 2: emit, collapsing noisy runs
    let mut out = String::with_capacity(input.len());
    let mut lines_removed = 0;
    let mut i = 0;

    while i < n {
        let freq = counts.get(fps[i].as_str()).copied().unwrap_or(0);

        if freq < threshold {
            out.push_str(lines[i]);
            out.push('\n');
            i += 1;
        } else {
            let start = i;
            while i < n {
                let f = counts.get(fps[i].as_str()).copied().unwrap_or(0);
                if f < threshold {
                    break;
                }
                i += 1;
            }
            let collapsed = i - start;
            lines_removed += collapsed;
            out.push_str(&format!(
                "  [... {} repetitive lines omitted ...]\n",
                collapsed
            ));
        }
    }

    // Trim trailing newline
    if out.ends_with('\n') {
        out.pop();
    }

    DedupResult {
        text: out,
        lines_removed,
        original_lines: n,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fingerprint_masks_digits() {
        assert_eq!(
            fingerprint("Apr 05 21:44:27 beast ramble[4065980]: INFO hello"),
            "Apr _ _ beast _ INFO hello"
        );
    }

    #[test]
    fn test_fingerprint_no_digits() {
        assert_eq!(fingerprint("hello world foo"), "hello world foo");
    }

    #[test]
    fn test_dedup_empty() {
        let r = dedup("", 1.0);
        assert_eq!(r.text, "");
        assert_eq!(r.lines_removed, 0);
        assert_eq!(r.original_lines, 0);
    }

    #[test]
    fn test_dedup_no_repetition() {
        let input = "line one\nline two\nline three";
        let r = dedup(input, 1.0);
        assert_eq!(r.text, input);
        assert_eq!(r.lines_removed, 0);
    }

    #[test]
    fn test_dedup_collapses_noisy_lines() {
        // 20 identical lines + 2 unique = 22 lines
        // threshold at 1% = min 10. 20 >= 10, so collapsed.
        let mut lines = Vec::new();
        lines.push("unique start");
        for _ in 0..20 {
            lines.push("2025-01-01T00:00:00Z INFO repeated message");
        }
        lines.push("unique end");
        let input = lines.join("\n");

        let r = dedup(&input, 1.0);
        assert!(r.text.contains("unique start"));
        assert!(r.text.contains("unique end"));
        assert!(r.text.contains("20 repetitive lines omitted"));
        assert_eq!(r.lines_removed, 20);
        assert_eq!(r.original_lines, 22);
    }

    #[test]
    fn test_dedup_preserves_rare_lines() {
        let mut lines = Vec::new();
        for _ in 0..50 {
            lines.push("2025-01-01T00:00:00Z INFO noise");
        }
        // These appear only 3 times — below any reasonable threshold
        lines.push("PANIC at line 42");
        lines.push("PANIC at line 42");
        lines.push("PANIC at line 42");
        for _ in 0..50 {
            lines.push("2025-01-01T00:00:00Z INFO noise");
        }
        let input = lines.join("\n");

        let r = dedup(&input, 1.0);
        assert!(r.text.contains("PANIC at line 42"));
        assert!(r.lines_removed > 0);
    }

    #[test]
    fn test_dedup_varying_timestamps() {
        // Lines that differ only in timestamp should have same fingerprint
        let mut lines = Vec::new();
        lines.push("unique line here");
        for _ in 0..15 {
            lines.push(&"Apr 05 21:44:27 beast INFO ping missed=480");
        }
        // Reuse with different "timestamp" — same fingerprint
        for _ in 0..15 {
            lines.push(&"Apr 05 22:00:00 beast INFO ping missed=999");
        }
        lines.push("another unique line");
        let input = lines.join("\n");

        let r = dedup(&input, 1.0);
        assert!(r.text.contains("unique line here"));
        assert!(r.text.contains("another unique line"));
        assert!(r.text.contains("repetitive lines omitted"));
    }

    #[test]
    fn test_fingerprint_uuids_masked() {
        let fp = fingerprint("device_id=\"0432a89f-14da-4b95-b398-478453e94f27\"");
        assert_eq!(fp, "_");
    }

    #[test]
    fn test_dedup_threshold_respected() {
        // 5 identical noise lines among unique text lines.
        // Each unique line has no digits, so each gets its own fingerprint.
        let mut lines: Vec<String> = vec![
            "alpha bravo charlie".into(),
            "delta echo foxtrot".into(),
            "golf hotel india".into(),
            "juliet kilo lima".into(),
            "mike november oscar".into(),
        ];
        for _ in 0..5 {
            lines.push("repeated noise line 123".to_string());
        }
        let input = lines.join("\n");

        // 10 total lines. 5 noise = 50%. But min threshold is 10, and 5 < 10.
        let r = dedup(&input, 10.0);
        assert_eq!(r.lines_removed, 0);
    }
}
