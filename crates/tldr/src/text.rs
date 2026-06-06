use regex::Regex;
use std::sync::LazyLock;

// Improved ANSI regex that also handles OSC sequences with ST (ESC \) terminators.
// Matches: CSI sequences, OSC sequences (BEL or ST terminated), and other 2-byte escapes.
static ANSI_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\x1b\[[0-9;]*[A-Za-z]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[^\[\]].?").unwrap()
});

static COLLAPSE_NEWLINES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n{3,}").unwrap());

static INTERACTIVE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i:password|passphrase):\s*$|(?:\[[Yy]/[Nn]\]|\[[Nn]/[Yy]\]|\([Yy]/[Nn]\)|\([Nn]/[Yy]\)|continue\?|proceed\?)\s*$",
    )
    .unwrap()
});

/// Normalize text: CRLF->LF, strip ANSI, trailing whitespace, collapse newlines, trim.
pub fn normalize(input: &str) -> String {
    // CRLF -> LF, CR -> LF
    let s = input.replace("\r\n", "\n").replace('\r', "\n");

    // Strip ANSI escape codes
    let s = ANSI_RE.replace_all(&s, "");

    // Remove trailing whitespace on each line
    let s: String = s
        .lines()
        .map(|line| line.trim_end())
        .collect::<Vec<_>>()
        .join("\n");

    // Collapse 3+ consecutive newlines to 2
    let s = COLLAPSE_NEWLINES.replace_all(&s, "\n\n");

    s.trim().to_string()
}

/// Check if the last 256 bytes of text contain an interactive prompt pattern.
pub fn is_interactive_prompt(text: &str) -> bool {
    let tail = if text.len() > 256 {
        // Snap to a char boundary so we never slice inside a multi-byte UTF-8 char.
        let mut start = text.len() - 256;
        while start < text.len() && !text.is_char_boundary(start) {
            start += 1;
        }
        &text[start..]
    } else {
        text
    };
    INTERACTIVE_RE.is_match(tail)
}

static BAD_PHRASES: &[&str] = &["please provide", "wish summarized", "provided command output"];

/// Detect bad distillation. Returns true if the summary should be replaced with source.
pub fn is_bad_distillation(source: &str, summary: &str) -> bool {
    // Empty summary from non-empty source is a failed distillation.
    if !source.is_empty() && summary.is_empty() {
        return true;
    }

    let summary_lower = summary.to_lowercase();

    // Contains bad phrases
    for phrase in BAD_PHRASES {
        if summary_lower.contains(phrase) {
            return true;
        }
    }

    // Source >=512 chars and summary >=60% of source length — model is echoing
    if source.len() >= 512 && summary.len() as f64 >= source.len() as f64 * 0.6 {
        return true;
    }

    // Source >0 and summary equals source
    if !source.is_empty() && summary == source {
        return true;
    }

    // Summary is much longer than source — model is expanding, not summarizing.
    // Only apply when source is long enough that compression is expected (>=200 chars).
    // For short inputs the model is explaining/analyzing, so longer output is normal.
    if source.len() >= 200 && summary.len() > source.len() + 40 {
        return true;
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- normalize tests ---

    #[test]
    fn test_normalize_crlf() {
        assert_eq!(normalize("a\r\nb\rc"), "a\nb\nc");
    }

    #[test]
    fn test_normalize_ansi_csi() {
        assert_eq!(normalize("\x1b[31mred\x1b[0m"), "red");
    }

    #[test]
    fn test_normalize_ansi_osc_bel() {
        // OSC terminated by BEL
        assert_eq!(normalize("\x1b]0;window title\x07text"), "text");
    }

    #[test]
    fn test_normalize_ansi_osc_st() {
        // OSC terminated by ST (ESC \)
        assert_eq!(normalize("\x1b]0;window title\x1b\\text"), "text");
    }

    #[test]
    fn test_normalize_trailing_ws() {
        assert_eq!(normalize("hello   \nworld  "), "hello\nworld");
    }

    #[test]
    fn test_normalize_collapse_newlines() {
        assert_eq!(normalize("a\n\n\n\nb"), "a\n\nb");
    }

    #[test]
    fn test_normalize_empty_string() {
        assert_eq!(normalize(""), "");
    }

    #[test]
    fn test_normalize_only_whitespace() {
        assert_eq!(normalize("   \n  \n   "), "");
    }

    #[test]
    fn test_normalize_only_ansi() {
        assert_eq!(normalize("\x1b[31m\x1b[0m"), "");
    }

    #[test]
    fn test_normalize_mixed_crlf_lf() {
        assert_eq!(normalize("a\r\nb\nc\rd"), "a\nb\nc\nd");
    }

    #[test]
    fn test_normalize_unicode() {
        assert_eq!(normalize("hello\n\n\n\n"), "hello");
    }

    #[test]
    fn test_normalize_preserves_internal_whitespace() {
        assert_eq!(normalize("  hello  world  "), "hello  world");
    }

    // --- is_interactive_prompt tests ---

    #[test]
    fn test_interactive_yn_brackets() {
        assert!(is_interactive_prompt("Continue? [Y/n] "));
        assert!(is_interactive_prompt("Continue? [y/N] "));
        assert!(is_interactive_prompt("Continue? [N/y] "));
        assert!(is_interactive_prompt("Continue? [n/Y] "));
    }

    #[test]
    fn test_interactive_yn_parens() {
        assert!(is_interactive_prompt("Do it? (y/N) "));
        assert!(is_interactive_prompt("Do it? (Y/n) "));
        assert!(is_interactive_prompt("Do it? (N/y) "));
        assert!(is_interactive_prompt("Do it? (n/Y) "));
    }

    #[test]
    fn test_interactive_password() {
        assert!(is_interactive_prompt("Enter password: "));
        assert!(is_interactive_prompt("password: "));
        assert!(is_interactive_prompt("Password:"));
    }

    #[test]
    fn test_interactive_passphrase() {
        assert!(is_interactive_prompt("Enter passphrase: "));
        assert!(is_interactive_prompt("passphrase:"));
    }

    #[test]
    fn test_interactive_continue_proceed() {
        assert!(is_interactive_prompt("continue? "));
        assert!(is_interactive_prompt("proceed? "));
    }

    #[test]
    fn test_interactive_pattern_in_middle_does_not_match() {
        // Pattern must be at end of text (within last 256 chars, near end of line)
        assert!(!is_interactive_prompt("[Y/n] some more text after"));
        assert!(!is_interactive_prompt("password: then other stuff"));
    }

    #[test]
    fn test_interactive_not_triggered_on_normal_text() {
        assert!(!is_interactive_prompt("hello world"));
        assert!(!is_interactive_prompt("this is a test"));
        assert!(!is_interactive_prompt(""));
    }

    #[test]
    fn test_interactive_multibyte_at_tail_boundary_no_panic() {
        // Regression: the 256-byte tail window must snap to a char boundary.
        // A multi-byte char ('â' is 3 bytes) straddling the cutoff used to panic
        // with "byte index ... is not a char boundary".
        // Place 'â' characters across the entire window so one lands on the cut.
        for pad in 250..262 {
            let mut s = "â".repeat(pad);
            s.push_str(" Continue? [Y/n] ");
            // Must not panic, and should still detect the trailing prompt.
            assert!(is_interactive_prompt(&s), "failed at pad={pad}");
        }
    }

    #[test]
    fn test_interactive_multibyte_tail_without_prompt() {
        // Long multi-byte input with no prompt must not panic and must be false.
        let s = "日本語テスト".repeat(100);
        assert!(!is_interactive_prompt(&s));
    }

    #[test]
    fn test_interactive_exactly_256_bytes() {
        // Boundary: text.len() == 256 takes the else branch (no slicing).
        let s = "a".repeat(256);
        assert!(!is_interactive_prompt(&s));
    }

    #[test]
    fn test_normalize_does_not_panic_on_multibyte() {
        // The reported crash came from normalized multi-byte changelog text.
        let s = format!("{}\nproceed? ", "â".repeat(500));
        let normalized = normalize(&s);
        assert!(is_interactive_prompt(&normalized));
    }

    // --- is_bad_distillation tests ---

    #[test]
    fn test_bad_distillation_bad_phrases() {
        assert!(is_bad_distillation("source", "Please provide more context"));
        assert!(is_bad_distillation("source", "I wish summarized the input"));
        assert!(is_bad_distillation("source", "The provided command output shows"));
    }

    #[test]
    fn test_bad_distillation_summary_equals_source() {
        assert!(is_bad_distillation("source text", "source text"));
    }

    #[test]
    fn test_bad_distillation_long_source_high_ratio() {
        let long_source = "x".repeat(512);
        let long_summary = "x".repeat(400); // 400/512 = 78% >= 60%
        assert!(is_bad_distillation(&long_source, &long_summary));
    }

    #[test]
    fn test_bad_distillation_exactly_512_source_exactly_60pct() {
        let source = "a".repeat(512);
        // 60% of 512 = 307.2, so 308 chars should trigger
        let summary = "b".repeat(308);
        assert!(is_bad_distillation(&source, &summary));
    }

    #[test]
    fn test_bad_distillation_below_512_threshold() {
        let source = "x".repeat(511);
        let summary = "x".repeat(300);
        // Source < 512, so the 60% rule doesn't apply.
        // 300 < 511, not equal, not > source + 40. Should be false.
        assert!(!is_bad_distillation(&source, &summary));
    }

    #[test]
    fn test_bad_distillation_summary_much_longer_short_source() {
        // Short source (<200 chars) — longer summary is fine (explaining, not compressing)
        assert!(!is_bad_distillation(
            "short",
            "this summary is way longer than the source text by more than forty characters easily"
        ));
    }

    #[test]
    fn test_bad_distillation_summary_much_longer_long_source() {
        // Long source (>=200 chars) — summary much longer means model is expanding
        let source = "x".repeat(200);
        let summary = "y".repeat(250); // 250 > 200 + 40
        assert!(is_bad_distillation(&source, &summary));
    }

    #[test]
    fn test_bad_distillation_empty_summary() {
        // Empty summary from non-empty source should trigger fallback.
        assert!(is_bad_distillation("source", ""));
    }

    #[test]
    fn test_bad_distillation_empty_source() {
        // Empty source with non-empty summary — doesn't trigger any check
        // (in practice main.rs exits on empty input, so this path is unreachable)
        assert!(!is_bad_distillation("", "some summary"));
    }

    #[test]
    fn test_bad_distillation_empty_source_empty_summary() {
        // Both empty: source is empty so "summary == source" check is guarded by !source.is_empty()
        assert!(!is_bad_distillation("", ""));
    }

    #[test]
    fn test_bad_distillation_good_summary() {
        assert!(!is_bad_distillation(
            "This is a normal source text with some content.",
            "Normal summary."
        ));
    }
}
