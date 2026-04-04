pub fn build_prompt(question: &str, input: &str) -> String {
    format!(
        "You compress command output for another paid language model.\n\
Rules:\n\
- Answer only what the question asks.\n\
- Use the same language as the question.\n\
- No markdown.\n\
- Keep the answer extremely short (but complete) unless explicitly asked to elaborate or not summarize.\n\
- Prefer one sentence. Never exceed three short lines.\n\
- Never ask for more input.\n\
- If the command output is insufficient, reply only with \"distill: Insufficient information to output anything.\" in the same language as the question.\n\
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
}
