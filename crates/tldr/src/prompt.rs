/// Truncate input if it exceeds max_bytes, keeping head and tail.
/// If max_bytes is 0, no truncation is applied.
fn truncate_input(input: &str, max_bytes: usize) -> String {
    if max_bytes == 0 || input.len() <= max_bytes {
        return input.to_string();
    }
    let keep = max_bytes / 2;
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

pub fn build_chunk_prompt(input: &str) -> String {
    format!(
        "You are a text compression utility. Your task is to shorten the following command output while preserving all critical information (errors, file paths, versions, status codes).\n\
Rules:\n\
- Keep only the essential facts.\n\
- Maintain the chronological order of events.\n\
- Do not add comments or explanations.\n\
- If a section is purely progress bars or repetitive status messages, collapse it (e.g., \"[... 50 lines of progress ...]\").\n\
\n\
Command output chunk:\n\
{input}"
    )
}

pub fn build_prompt(question: &str, input: &str, max_input_bytes: usize) -> String {
    let input = truncate_input(input, max_input_bytes);
    format!(
        "You compress command output for another paid language model.\n\
Rules:\n\
- Answer ONLY what the question asks. Nothing else.\n\
- Use the same language as the question.\n\
- No markdown. No headers. No bullet points.\n\
- Plain text only.\n\
- Match the format the question asks for. If it asks for a list, return a list (one item per line). If it asks for yes/no, return yes/no. If it asks for a summary, be extremely brief.\n\
- When not asked for a specific format, prefer the shortest complete answer.\n\
- Never explain, never elaborate, never add context unless asked.\n\
- Never ask for more input.\n\
- If the command output is insufficient, reply only with \"tldr: Insufficient information to output anything.\"\n\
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
        let r = build_prompt("what version?", "rustc 1.77.0", 0);
        assert!(r.contains("what version?"));
        assert!(r.contains("rustc 1.77.0"));
    }

    #[test]
    fn test_prompt_contains_rules() {
        let r = build_prompt("q", "i", 0);
        assert!(r.contains("Rules:"));
        assert!(r.contains("No markdown"));
        assert!(r.contains("Plain text only"));
        assert!(r.contains("Match the format"));
        assert!(r.contains("Question: q"));
        assert!(r.contains("Command output:\ni"));
    }

    #[test]
    fn test_prompt_special_chars_in_question() {
        let r = build_prompt("what's the \"error\"?", "input", 0);
        assert!(r.contains("what's the \"error\"?"));
    }

    #[test]
    fn test_prompt_newlines_in_input() {
        let r = build_prompt("q", "line1\nline2\nline3", 0);
        assert!(r.contains("line1\nline2\nline3"));
    }

    #[test]
    fn test_prompt_empty_input() {
        let r = build_prompt("q", "", 0);
        assert!(r.contains("Command output:\n"));
    }

    #[test]
    fn test_prompt_empty_question() {
        let r = build_prompt("", "input", 0);
        assert!(r.contains("Question: \n"));
    }

    #[test]
    fn test_prompt_unicode() {
        let r = build_prompt("qu'est-ce?", "sortie", 0);
        assert!(r.contains("qu'est-ce?"));
        assert!(r.contains("sortie"));
    }

    // -- Truncation tests --

    const TEST_LIMIT: usize = 1024;

    #[test]
    fn test_truncate_short_input_unchanged() {
        let r = truncate_input("hello world", TEST_LIMIT);
        assert_eq!(r, "hello world");
    }

    #[test]
    fn test_truncate_zero_means_unlimited() {
        let input = "x".repeat(100_000);
        let r = truncate_input(&input, 0);
        assert_eq!(r, input);
    }

    #[test]
    fn test_truncate_at_limit_unchanged() {
        let input = "x".repeat(TEST_LIMIT);
        let r = truncate_input(&input, TEST_LIMIT);
        assert_eq!(r, input);
    }

    #[test]
    fn test_truncate_over_limit() {
        let input = "x".repeat(TEST_LIMIT + 1000);
        let r = truncate_input(&input, TEST_LIMIT);
        assert!(r.len() < input.len());
        assert!(r.contains("[..."));
        assert!(r.contains("bytes omitted"));
    }

    #[test]
    fn test_truncate_preserves_head_and_tail() {
        let mut input = String::new();
        input.push_str("HEAD_MARKER_START\n");
        input.push_str(&"x".repeat(TEST_LIMIT + 5000));
        input.push_str("\nTAIL_MARKER_END");
        let r = truncate_input(&input, TEST_LIMIT);
        assert!(r.contains("HEAD_MARKER_START"));
        assert!(r.contains("TAIL_MARKER_END"));
    }

    #[test]
    fn test_truncate_handles_unicode() {
        let mut input = "a".repeat(TEST_LIMIT);
        input.push_str("emoji at the end");
        let r = truncate_input(&input, TEST_LIMIT);
        assert!(r.contains("[..."));
    }

    #[test]
    fn test_truncate_reports_omitted_bytes() {
        let input = "a".repeat(TEST_LIMIT * 2);
        let r = truncate_input(&input, TEST_LIMIT);
        assert!(r.contains("bytes omitted"));
    }

    #[test]
    fn test_prompt_truncation_for_large_input() {
        let large = "x".repeat(TEST_LIMIT + 100);
        let r = build_prompt("q", &large, TEST_LIMIT);
        assert!(r.contains("[..."));
        assert!(r.contains("bytes omitted"));
    }
}
