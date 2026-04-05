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
        &text[text.len() - 256..]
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

    // Source >=1024 chars and summary >=80% of source length
    if source.len() >= 1024 && summary.len() as f64 >= source.len() as f64 * 0.8 {
        return true;
    }

    // Source >0 and summary equals source
    if !source.is_empty() && summary == source {
        return true;
    }

    // Summary is >40 chars longer than source
    if summary.len() > source.len() + 40 {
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
        let long_source = "x".repeat(1024);
        let long_summary = "x".repeat(900); // 900/1024 = 87.9% >= 80%
        assert!(is_bad_distillation(&long_source, &long_summary));
    }

    #[test]
    fn test_bad_distillation_exactly_1024_source_exactly_80pct() {
        let source = "a".repeat(1024);
        // 80% of 1024 = 819.2, so 820 chars should trigger
        let summary = "b".repeat(820);
        assert!(is_bad_distillation(&source, &summary));
    }

    #[test]
    fn test_bad_distillation_below_1024_threshold() {
        let source = "x".repeat(1023);
        let summary = "x".repeat(900);
        // Source < 1024, so the 80% rule doesn't apply. But summary > source + 40? No.
        // summary == source? Different chars but... wait, same char.
        // 900 < 1023, not equal, not > source + 40. No bad phrases. Should be false.
        assert!(!is_bad_distillation(&source, &summary));
    }

    #[test]
    fn test_bad_distillation_summary_much_longer() {
        assert!(is_bad_distillation(
            "short",
            "this summary is way longer than the source text by more than forty characters easily"
        ));
    }

    #[test]
    fn test_bad_distillation_empty_summary() {
        // Empty summary from non-empty source should trigger fallback to source.
        assert!(is_bad_distillation("source", ""));
    }

    #[test]
    fn test_bad_distillation_empty_source() {
        // Empty source, non-empty summary > 40 chars longer
        assert!(is_bad_distillation(
            "",
            "this is a summary that is way too long for an empty source obviously"
        ));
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
