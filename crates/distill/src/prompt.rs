/// Maximum input size sent to the LLM. Inputs longer than this are truncated
/// with a note, keeping both head and tail for context.
const MAX_INPUT_BYTES: usize = 16_384;

/// Result of truncation: the (possibly truncated) text and whether truncation occurred.
pub struct TruncateResult {
    pub text: String,
    pub truncated: bool,
    pub original_bytes: usize,
}

/// Truncate input if it exceeds MAX_INPUT_BYTES, keeping head and tail.
pub fn truncate_input(input: &str) -> TruncateResult {
    let original_bytes = input.len();
    if input.len() <= MAX_INPUT_BYTES {
        return TruncateResult {
            text: input.to_string(),
            truncated: false,
            original_bytes,
        };
    }
    let keep = MAX_INPUT_BYTES / 2;
    // Find safe UTF-8 boundaries
    let head_end = input
        .char_indices()
        .take_while(|(i, _)| *i < keep)
        .last()
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(keep);
    let tail_start = input
        .char_indices()
        .rev()
        .take_while(|(i, _)| input.len() - *i < keep)
        .last()
        .map(|(i, _)| i)
        .unwrap_or(input.len() - keep);
    let omitted = input.len() - head_end - (input.len() - tail_start);
    TruncateResult {
        text: format!(
            "{}\n\n[... {} bytes omitted ...]\n\n{}",
            &input[..head_end],
            omitted,
            &input[tail_start..]
        ),
        truncated: true,
        original_bytes,
    }
}

pub struct PromptResult {
    pub prompt: String,
    pub truncated: bool,
    pub original_bytes: usize,
}

pub fn build_prompt(question: &str, input: &str) -> PromptResult {
    let tr = truncate_input(input);
    let input = tr.text;
    let prompt = format!(
        "You compress command output for another paid language model.\n\
Rules:\n\
- Answer ONLY what the question asks. Nothing else.\n\
- Use the same language as the question.\n\
- No markdown. No headers. No bullet points. No formatting.\n\
- Plain text only. Extremely short. One to three lines max.\n\
- Never explain, never elaborate, never add context unless asked.\n\
- Never ask for more input.\n\
- If the command output is insufficient, reply only with \"distill: Insufficient information to output anything.\"\n\
- If the source is already shorter than your answer would be, prefer a minimal answer or reuse the source wording.\n\
\n\
Question: {question}\n\
\n\
Command output:\n\
{input}"
    );
    PromptResult {
        prompt,
        truncated: tr.truncated,
        original_bytes: tr.original_bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prompt_contains_question_and_input() {
        let r = build_prompt("what version?", "rustc 1.77.0");
        assert!(r.prompt.contains("what version?"));
        assert!(r.prompt.contains("rustc 1.77.0"));
        assert!(!r.truncated);
    }

    #[test]
    fn test_prompt_contains_rules() {
        let r = build_prompt("q", "i");
        assert!(r.prompt.contains("Rules:"));
        assert!(r.prompt.contains("No markdown"));
        assert!(r.prompt.contains("Plain text only"));
        assert!(r.prompt.contains("Question: q"));
        assert!(r.prompt.contains("Command output:\ni"));
    }

    #[test]
    fn test_prompt_special_chars_in_question() {
        let r = build_prompt("what's the \"error\"?", "input");
        assert!(r.prompt.contains("what's the \"error\"?"));
    }

    #[test]
    fn test_prompt_newlines_in_input() {
        let r = build_prompt("q", "line1\nline2\nline3");
        assert!(r.prompt.contains("line1\nline2\nline3"));
    }

    #[test]
    fn test_prompt_empty_input() {
        let r = build_prompt("q", "");
        assert!(r.prompt.contains("Command output:\n"));
    }

    #[test]
    fn test_prompt_empty_question() {
        let r = build_prompt("", "input");
        assert!(r.prompt.contains("Question: \n"));
    }

    #[test]
    fn test_prompt_unicode() {
        let r = build_prompt("qu'est-ce?", "sortie");
        assert!(r.prompt.contains("qu'est-ce?"));
        assert!(r.prompt.contains("sortie"));
    }

    // -- Truncation tests --

    #[test]
    fn test_truncate_short_input_unchanged() {
        let r = truncate_input("hello world");
        assert_eq!(r.text, "hello world");
        assert!(!r.truncated);
        assert_eq!(r.original_bytes, 11);
    }

    #[test]
    fn test_truncate_at_limit_unchanged() {
        let input = "x".repeat(MAX_INPUT_BYTES);
        let r = truncate_input(&input);
        assert_eq!(r.text, input);
        assert!(!r.truncated);
    }

    #[test]
    fn test_truncate_over_limit() {
        let input = "x".repeat(MAX_INPUT_BYTES + 1000);
        let r = truncate_input(&input);
        assert!(r.text.len() < input.len());
        assert!(r.text.contains("[..."));
        assert!(r.text.contains("bytes omitted"));
        assert!(r.truncated);
        assert_eq!(r.original_bytes, MAX_INPUT_BYTES + 1000);
    }

    #[test]
    fn test_truncate_preserves_head_and_tail() {
        let mut input = String::new();
        input.push_str("HEAD_MARKER_START\n");
        input.push_str(&"x".repeat(MAX_INPUT_BYTES + 5000));
        input.push_str("\nTAIL_MARKER_END");
        let r = truncate_input(&input);
        assert!(r.text.contains("HEAD_MARKER_START"));
        assert!(r.text.contains("TAIL_MARKER_END"));
        assert!(r.truncated);
    }

    #[test]
    fn test_truncate_handles_unicode() {
        let mut input = String::new();
        for _ in 0..MAX_INPUT_BYTES {
            input.push('a');
        }
        input.push_str("emoji at the end");
        let r = truncate_input(&input);
        assert!(r.text.contains("[..."));
        assert!(r.truncated);
    }

    #[test]
    fn test_truncate_reports_omitted_bytes() {
        let input = "a".repeat(MAX_INPUT_BYTES * 2);
        let r = truncate_input(&input);
        assert!(r.text.contains("bytes omitted"));
        assert!(r.truncated);
        assert_eq!(r.original_bytes, MAX_INPUT_BYTES * 2);
    }

    #[test]
    fn test_prompt_truncation_flag_propagated() {
        let large = "x".repeat(MAX_INPUT_BYTES + 100);
        let r = build_prompt("q", &large);
        assert!(r.truncated);
        assert_eq!(r.original_bytes, MAX_INPUT_BYTES + 100);
    }
}
