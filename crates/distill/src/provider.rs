use crate::config::ResolvedConfig;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Serialize)]
struct OllamaRequest {
    model: String,
    prompt: String,
    stream: bool,
    // The `think` field is always serialized. Non-thinking models ignore it.
    think: bool,
    options: OllamaOptions,
}

#[derive(Debug, Serialize)]
struct OllamaOptions {
    temperature: f64,
    num_predict: u32,
}

#[derive(Debug, Deserialize)]
struct OllamaResponse {
    response: String,
}

#[derive(Debug, Serialize)]
struct OpenAIRequest {
    model: String,
    messages: Vec<OpenAIMessage>,
    temperature: f64,
    max_tokens: u32,
    stream: bool,
}

#[derive(Debug, Serialize)]
struct OpenAIMessage {
    role: String,
    content: String,
}

#[derive(Debug, Deserialize)]
struct OpenAIResponse {
    choices: Vec<OpenAIChoice>,
}

#[derive(Debug, Deserialize)]
struct OpenAIChoice {
    message: OpenAIChoiceMessage,
}

#[derive(Debug, Deserialize)]
struct OpenAIChoiceMessage {
    // Some reasoning-model servers return `content: null` when the response
    // is empty (e.g. when thinking tokens exhaust the budget). Tolerate that.
    #[serde(default)]
    content: Option<String>,
}

pub fn query_llm(config: &ResolvedConfig, prompt: &str) -> Result<String, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(config.timeout_ms))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let transport = crate::config::transport_type(&config.provider);

    match transport {
        "ollama" => query_ollama(&client, config, prompt),
        _ => query_openai(&client, config, prompt),
    }
}

fn query_ollama(
    client: &reqwest::blocking::Client,
    config: &ResolvedConfig,
    prompt: &str,
) -> Result<String, String> {
    let url = format!("{}/api/generate", config.host.trim_end_matches('/'));

    let body = OllamaRequest {
        model: config.model.clone(),
        prompt: prompt.to_string(),
        stream: false,
        think: config.thinking,
        options: OllamaOptions {
            temperature: 0.1,
            num_predict: 4096,
        },
    };

    let mut req = client.post(&url).json(&body);

    if let Some(ref key) = config.api_key {
        req = req.header("Authorization", format!("Bearer {key}"));
    }

    let resp = req
        .send()
        .map_err(|e| format!("Ollama request failed: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        return Err(format!("Ollama error {status}: {body}"));
    }

    let parsed: OllamaResponse = resp
        .json()
        .map_err(|e| format!("Failed to parse Ollama response: {e}"))?;

    Ok(parsed.response.trim().to_string())
}

fn query_openai(
    client: &reqwest::blocking::Client,
    config: &ResolvedConfig,
    prompt: &str,
) -> Result<String, String> {
    let url = format!(
        "{}/chat/completions",
        config.host.trim_end_matches('/')
    );

    let body = OpenAIRequest {
        model: config.model.clone(),
        messages: vec![OpenAIMessage {
            role: "user".to_string(),
            content: prompt.to_string(),
        }],
        temperature: 0.1,
        max_tokens: 4096,
        stream: false,
    };

    let mut req = client.post(&url).json(&body);

    if let Some(ref key) = config.api_key {
        req = req.header("Authorization", format!("Bearer {key}"));
    }

    let resp = req
        .send()
        .map_err(|e| format!("OpenAI request failed: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().unwrap_or_default();
        return Err(format!("OpenAI error {status}: {body}"));
    }

    let parsed: OpenAIResponse = resp
        .json()
        .map_err(|e| format!("Failed to parse OpenAI response: {e}"))?;

    parsed
        .choices
        .first()
        .map(|c| {
            let raw = c.message.content.as_deref().unwrap_or("");
            strip_think_tags(raw).trim().to_string()
        })
        .ok_or_else(|| "No choices in OpenAI response".to_string())
}

/// Remove `<think>...</think>` blocks that reasoning models (DeepSeek-R1,
/// Qwen3, etc.) emit inline inside the assistant content. Also handles an
/// unterminated `<think>` at the start (truncated output).
fn strip_think_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    loop {
        match rest.find("<think>") {
            Some(start) => {
                out.push_str(&rest[..start]);
                let after = &rest[start + "<think>".len()..];
                match after.find("</think>") {
                    Some(end) => {
                        rest = &after[end + "</think>".len()..];
                    }
                    None => {
                        // Unterminated — drop everything after and stop.
                        rest = "";
                        break;
                    }
                }
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ollama_request_serialization() {
        let req = OllamaRequest {
            model: "gemma3:4b".into(),
            prompt: "test prompt".into(),
            stream: false,
            think: true,
            options: OllamaOptions {
                temperature: 0.1,
                num_predict: 1024,
            },
        };
        let json: serde_json::Value = serde_json::to_value(&req).unwrap();
        assert_eq!(json["model"], "gemma3:4b");
        assert_eq!(json["prompt"], "test prompt");
        assert_eq!(json["stream"], false);
        assert_eq!(json["think"], true);
        assert_eq!(json["options"]["temperature"], 0.1);
        assert_eq!(json["options"]["num_predict"], 1024);
    }

    #[test]
    fn test_ollama_request_think_false() {
        let req = OllamaRequest {
            model: "test".into(),
            prompt: "p".into(),
            stream: false,
            think: false,
            options: OllamaOptions {
                temperature: 0.1,
                num_predict: 1024,
            },
        };
        let json: serde_json::Value = serde_json::to_value(&req).unwrap();
        assert_eq!(json["think"], false);
    }

    #[test]
    fn test_openai_request_serialization() {
        let req = OpenAIRequest {
            model: "gpt-4".into(),
            messages: vec![OpenAIMessage {
                role: "user".into(),
                content: "hello".into(),
            }],
            temperature: 0.1,
            max_tokens: 4096,
            stream: false,
        };
        let json: serde_json::Value = serde_json::to_value(&req).unwrap();
        assert_eq!(json["model"], "gpt-4");
        assert_eq!(json["temperature"], 0.1);
        assert_eq!(json["max_tokens"], 4096);
        assert_eq!(json["stream"], false);
        assert_eq!(json["messages"][0]["role"], "user");
        assert_eq!(json["messages"][0]["content"], "hello");
    }

    #[test]
    fn test_ollama_response_deserialization() {
        let json = r#"{"response": "  hello world  "}"#;
        let resp: OllamaResponse = serde_json::from_str(json).unwrap();
        assert_eq!(resp.response.trim(), "hello world");
    }

    #[test]
    fn test_openai_response_deserialization() {
        let json = r#"{"choices": [{"message": {"content": "  result  "}}]}"#;
        let resp: OpenAIResponse = serde_json::from_str(json).unwrap();
        assert_eq!(resp.choices[0].message.content.as_deref().unwrap().trim(), "result");
    }

    #[test]
    fn test_openai_response_null_content() {
        // Some reasoning-model servers send content: null when thinking ate all tokens.
        let json = r#"{"choices": [{"message": {"content": null}}]}"#;
        let resp: OpenAIResponse = serde_json::from_str(json).unwrap();
        assert!(resp.choices[0].message.content.is_none());
    }

    #[test]
    fn test_openai_response_missing_content() {
        // Field entirely absent — must not fail to parse.
        let json = r#"{"choices": [{"message": {}}]}"#;
        let resp: OpenAIResponse = serde_json::from_str(json).unwrap();
        assert!(resp.choices[0].message.content.is_none());
    }

    #[test]
    fn test_strip_think_tags_basic() {
        assert_eq!(
            strip_think_tags("<think>reasoning here</think>answer"),
            "answer"
        );
    }

    #[test]
    fn test_strip_think_tags_no_tags() {
        assert_eq!(strip_think_tags("just an answer"), "just an answer");
    }

    #[test]
    fn test_strip_think_tags_multiple_blocks() {
        assert_eq!(
            strip_think_tags("a<think>x</think>b<think>y</think>c"),
            "abc"
        );
    }

    #[test]
    fn test_strip_think_tags_unterminated() {
        // Truncated mid-thinking — discard the orphan tail.
        assert_eq!(strip_think_tags("prefix<think>still thinking"), "prefix");
    }

    #[test]
    fn test_strip_think_tags_multiline() {
        assert_eq!(
            strip_think_tags("<think>line1\nline2\nline3</think>final"),
            "final"
        );
    }

    #[test]
    fn test_strip_think_tags_empty() {
        assert_eq!(strip_think_tags(""), "");
    }
}
