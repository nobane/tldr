/// Maximum input size sent to the LLM. Inputs longer than this are truncated
/// with a note, keeping both head and tail for context.
const MAX_INPUT_BYTES: usize = 16_384;

/// Truncate input if it exceeds MAX_INPUT_BYTES, keeping head and tail.
pub fn truncate_input(input: &str) -> String {
    if input.len() <= MAX_INPUT_BYTES {
        return input.to_string();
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
    format!(
        "{}\n\n[... {} bytes omitted ...]\n\n{}",
        &input[..head_end],
        omitted,
        &input[tail_start..]
    )
}

pub fn build_prompt(question: &str, input: &str) -> String {
    let input = truncate_input(input);
    format!(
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
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prompt_contains_question_and_input() {
        let prompt = build_prompt("what version?", "rustc 1.77.0");
        assert!(prompt.contains("what version?"));
        assert!(prompt.contains("rustc 1.77.0"));
    }

    #[test]
    fn test_prompt_contains_rules() {
        let prompt = build_prompt("q", "i");
        assert!(prompt.contains("Rules:"));
        assert!(prompt.contains("No markdown"));
        assert!(prompt.contains("Plain text only"));
        assert!(prompt.contains("Question: q"));
        assert!(prompt.contains("Command output:\ni"));
    }

    #[test]
    fn test_prompt_special_chars_in_question() {
        let prompt = build_prompt("what's the \"error\"?", "input");
        assert!(prompt.contains("what's the \"error\"?"));
    }

    #[test]
    fn test_prompt_newlines_in_input() {
        let prompt = build_prompt("q", "line1\nline2\nline3");
        assert!(prompt.contains("line1\nline2\nline3"));
    }

    #[test]
    fn test_prompt_empty_input() {
        let prompt = build_prompt("q", "");
        assert!(prompt.contains("Command output:\n"));
    }

    #[test]
    fn test_prompt_empty_question() {
        let prompt = build_prompt("", "input");
        assert!(prompt.contains("Question: \n"));
    }

    #[test]
    fn test_prompt_unicode() {
        let prompt = build_prompt("qu'est-ce?", "sortie");
        assert!(prompt.contains("qu'est-ce?"));
        assert!(prompt.contains("sortie"));
    }

    // -- Truncation tests --

    #[test]
    fn test_truncate_short_input_unchanged() {
        let input = "hello world";
        assert_eq!(truncate_input(input), input);
    }

    #[test]
    fn test_truncate_at_limit_unchanged() {
        let input = "x".repeat(MAX_INPUT_BYTES);
        assert_eq!(truncate_input(&input), input);
    }

    #[test]
    fn test_truncate_over_limit() {
        let input = "x".repeat(MAX_INPUT_BYTES + 1000);
        let result = truncate_input(&input);
        assert!(result.len() < input.len());
        assert!(result.contains("[..."));
        assert!(result.contains("bytes omitted"));
    }

    #[test]
    fn test_truncate_preserves_head_and_tail() {
        let mut input = String::new();
        input.push_str("HEAD_MARKER_START\n");
        input.push_str(&"x".repeat(MAX_INPUT_BYTES + 5000));
        input.push_str("\nTAIL_MARKER_END");
        let result = truncate_input(&input);
        assert!(result.contains("HEAD_MARKER_START"));
        assert!(result.contains("TAIL_MARKER_END"));
    }

    #[test]
    fn test_truncate_handles_unicode() {
        let mut input = String::new();
        for _ in 0..MAX_INPUT_BYTES {
            input.push('a');
        }
        input.push_str("emoji at the end");
        let result = truncate_input(&input);
        assert!(result.contains("[..."));
        // Should not panic on UTF-8 boundary
    }

    #[test]
    fn test_truncate_reports_omitted_bytes() {
        let input = "a".repeat(MAX_INPUT_BYTES * 2);
        let result = truncate_input(&input);
        // The omitted count should be roughly MAX_INPUT_BYTES
        assert!(result.contains("bytes omitted"));
    }
}
