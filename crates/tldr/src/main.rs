mod config;
mod logging;
mod prompt;
mod provider;
mod spinner;
mod text;

use chrono::Utc;
use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use serde::Serialize;
use std::io::{self, IsTerminal, Read};
use std::process;
use std::time::Instant;
use uuid::Uuid;

const DEFAULT_QUESTION: &str = "Summarize the command output in the most concise, useful way possible.";

#[derive(Parser)]
#[command(name = "tldr", version, about = "Pipe command output through a local LLM to compress/summarize it.")]
struct Cli {
    /// The question to ask about stdin (optional; defaults to a concise summary request)
    question: Option<String>,

    /// Output format: text, json, or yaml
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    output_format: OutputFormat,

    /// LLM provider
    #[arg(long, value_name = "NAME")]
    provider: Option<String>,

    /// Model name
    #[arg(long, value_name = "NAME")]
    model: Option<String>,

    /// Provider host URL
    #[arg(long, value_name = "URL")]
    host: Option<String>,

    /// API key
    #[arg(long, value_name = "KEY")]
    api_key: Option<String>,

    /// Timeout in milliseconds
    #[arg(long, value_name = "MS")]
    timeout_ms: Option<u64>,

    /// Enable thinking mode
    #[arg(long, value_name = "BOOL")]
    thinking: Option<bool>,

    /// Bypass summarization and return raw stdin with a note.
    #[arg(long, value_name = "BOOL")]
    bypass: Option<bool>,

    /// Ollama keep_alive duration (e.g. "-1", "5m", "24h")
    #[arg(long, value_name = "DURATION", allow_hyphen_values = true)]
    keep_alive: Option<String>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Show or set configuration
    Config {
        /// Config key
        key: Option<String>,
        /// Config value to set
        #[arg(allow_hyphen_values = true)]
        value: Option<String>,
    },
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum OutputFormat {
    Text,
    Json,
    Yaml,
}

#[derive(Serialize)]
struct OutputRecord {
    status: &'static str,
    run_id: String,
    question: String,
    summary: Option<String>,
    error: Option<String>,
    compression_ratio: Option<f64>,
    raw_input_bytes: usize,
    summary_bytes: Option<usize>,
    duration_ms: u64,
    cwd: String,
    provider: String,
    model: String,
    input_truncated: bool,
    truncated_to_bytes: usize,
}

fn resolve_question(question: Option<String>) -> String {
    question.unwrap_or_else(|| DEFAULT_QUESTION.to_string())
}

fn effective_max_input_bytes(resolved: &config::ResolvedConfig, usable_tokens: u32) -> usize {
    let token_budget_bytes = ((usable_tokens as f64) * 2.6).ceil() as usize;
    if resolved.max_input_bytes == 0 {
        token_budget_bytes
    } else {
        std::cmp::min(resolved.max_input_bytes, token_budget_bytes)
    }
}

fn print_record(record: &OutputRecord, format: OutputFormat) -> Result<(), String> {
    match format {
        OutputFormat::Text => {
            if let Some(summary) = &record.summary {
                println!("{summary}");
                Ok(())
            } else if let Some(error) = &record.error {
                eprintln!("tldr: {error}");
                Err(error.clone())
            } else {
                Ok(())
            }
        }
        OutputFormat::Json => serde_json::to_string_pretty(record)
            .map_err(|e| format!("Failed to serialize JSON output: {e}"))
            .map(|json| println!("{json}")),
        OutputFormat::Yaml => serde_yaml::to_string(record)
            .map_err(|e| format!("Failed to serialize YAML output: {e}"))
            .map(|yaml| println!("{yaml}")),
    }
}

fn main() {
    let cli = Cli::parse();

    if let Some(Commands::Config { key, value }) = &cli.command {
        let mut cfg = config::load_config_file();
        match (key, value) {
            (None, _) => config::show_all(&cfg),
            (Some(k), None) => {
                if let Err(e) = config::get_value(&cfg, k) {
                    eprintln!("tldr: {e}");
                    process::exit(2);
                }
            }
            (Some(k), Some(v)) => {
                if let Err(e) = config::set_value(&mut cfg, k, v) {
                    eprintln!("tldr: {e}");
                    process::exit(2);
                }
            }
        }
        return;
    }

    let stdin_is_terminal = io::stdin().is_terminal();
    let has_stdin = !stdin_is_terminal;

    if !has_stdin {
        if cli.question.is_none() {
            let mut cmd = Cli::command();
            cmd.print_help().unwrap();
            println!();
            process::exit(2);
        }

        eprintln!("tldr: no input on stdin (pipe a command into tldr)");
        process::exit(2);
    }

    let question = resolve_question(cli.question.clone());

    // Read stdin
    let mut raw_input = String::new();
    if let Err(e) = io::stdin().read_to_string(&mut raw_input) {
        eprintln!("tldr: failed to read stdin: {e}");
        process::exit(1);
    }

    // Normalize
    let normalized = text::normalize(&raw_input);

    if normalized.is_empty() {
        eprintln!("tldr: empty input");
        process::exit(1);
    }

    // Resolve and validate config
    let file_cfg = config::load_config_file();
    let mut resolved = match config::resolve(
        &file_cfg,
        cli.provider.as_deref(),
        cli.model.as_deref(),
        cli.host.as_deref(),
        cli.api_key.as_deref(),
        cli.timeout_ms,
        cli.thinking,
        cli.bypass,
    ) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("tldr: {e}");
            process::exit(2);
        }
    };

    let cwd = std::env::current_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    if resolved.bypass {
        if cli.output_format == OutputFormat::Text {
            print!("{raw_input}");
            if !raw_input.ends_with('\n') {
                println!();
            }
            println!("tldr is bypassed. Summarization is disabled. To turn it back on, run: tldr config bypass false");
        } else {
            let record = OutputRecord {
                status: "bypassed",
                run_id: Uuid::new_v4().to_string(),
                question: question.clone(),
                summary: Some(raw_input.clone()),
                error: None,
                compression_ratio: None,
                raw_input_bytes: raw_input.len(),
                summary_bytes: Some(raw_input.len()),
                duration_ms: 0,
                cwd: cwd.clone(),
                provider: resolved.provider.clone(),
                model: resolved.model.clone(),
                input_truncated: false,
                truncated_to_bytes: 0,
            };
            if let Err(e) = print_record(&record, cli.output_format) {
                eprintln!("tldr: {e}");
                process::exit(1);
            }
        }
        return;
    }

    // Interactive prompt detection
    if text::is_interactive_prompt(&normalized) {
        print!("{raw_input}");
        return;
    }

    if let Some(ka) = cli.keep_alive {
        resolved.keep_alive = Some(ka);
    }

    if let Err(e) = config::validate_provider(&resolved.provider) {
        eprintln!("tldr: {e}");
        process::exit(2);
    }

    let cwd = std::env::current_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let usable_tokens = (resolved.num_ctx as f64 * 0.80) as u32;
    // Chunking parameters
    // We want each chunk to fit comfortably in the context with room for thinking and the compression prompt.
    // 2.6 bytes/token estimate.
    let chunk_size_bytes = (usable_tokens as f64 * 0.4 * 2.6) as usize;
    let overlap_bytes = chunk_size_bytes / 8;

    let mut current_input = normalized.clone();
    let mut total_chunks_processed = 0;

    // Multi-pass recursive summarization if the input is too large
    while current_input.len() > effective_max_input_bytes(&resolved, usable_tokens) {
        let spinner = spinner::Spinner::start(&format!(
            "compressing large input ({} bytes remaining)...",
            current_input.len()
        ));

        let mut chunks = Vec::new();
        let mut pos = 0;
        while pos < current_input.len() {
            let end = std::cmp::min(pos + chunk_size_bytes, current_input.len());
            // Adjust end to a safe UTF-8 boundary if needed
            let mut safe_end = end;
            while !current_input.is_char_boundary(safe_end) {
                safe_end -= 1;
            }
            chunks.push(&current_input[pos..safe_end]);
            if safe_end == current_input.len() {
                break;
            }
            pos = safe_end - overlap_bytes;
            // Ensure we at least move forward
            if pos < chunks.last().unwrap().len() / 2 {
                pos = safe_end;
            }
        }

        let mut compressed_chunks = Vec::new();
        for chunk in &chunks {
            let chunk_prompt = prompt::build_chunk_prompt(chunk);
            match provider::query_llm(&resolved, &chunk_prompt) {
                Ok(compressed) => compressed_chunks.push(compressed),
                Err(e) => {
                    spinner.stop();
                    eprintln!("tldr: chunk compression failed: {e}");
                    process::exit(1);
                }
            }
            total_chunks_processed += 1;
        }

        current_input = compressed_chunks.join("\n---\n");
        spinner.stop();

        // Safety break if we aren't actually reducing the size (infinite recursion protection)
        if current_input.len() >= normalized.len() && chunks.len() > 1 {
            break;
        }
    }

    let max_input_bytes = effective_max_input_bytes(&resolved, usable_tokens);
    let input_truncated = current_input.len() > max_input_bytes;
    if input_truncated {
        eprintln!(
            "tldr: input still exceeds budget after compression; truncating to {max_input_bytes} bytes."
        );
    }

    // Build final prompt
    let llm_prompt = prompt::build_prompt(&question, &current_input, max_input_bytes);

    // Query LLM with spinner
    let spinner = spinner::Spinner::start("summarizing...");
    let start = Instant::now();
    let result = provider::query_llm(&resolved, &llm_prompt);
    let duration_ms = start.elapsed().as_millis() as u64;
    spinner.stop();

    let run_id = Uuid::new_v4().to_string();

    let config_snapshot = logging::ConfigSnapshot {
        provider: resolved.provider.clone(),
        model: resolved.model.clone(),
        host: resolved.host.clone(),
        thinking: resolved.thinking,
        num_predict: resolved.num_predict,
        num_ctx: resolved.num_ctx,
        max_input_bytes: resolved.max_input_bytes,
    };

    match result {
        Ok(summary) => {
            let output = if text::is_bad_distillation(&normalized, &summary) {
                normalized.clone()
            } else {
                summary.clone()
            };

            let compression_ratio = if normalized.is_empty() {
                0.0
            } else {
                1.0 - (output.len() as f64 / normalized.len() as f64)
            };

            // Log
            logging::write_log(&logging::RunLog {
                run_id: run_id.clone(),
                timestamp: Utc::now().to_rfc3339(),
                question: question.clone(),
                config: config_snapshot,
                raw_input: normalized.clone(),
                raw_input_bytes: normalized.len(),
                prompt_sent: llm_prompt.clone(),
                summary: output.clone(),
                summary_bytes: output.len(),
                compression_ratio,
                duration_ms,
                exit_code: 0,
                cwd: cwd.clone(),
            });

            let record = OutputRecord {
                status: "ok",
                run_id: run_id.clone(),
                question: question.clone(),
                summary: Some(output.clone()),
                error: None,
                compression_ratio: Some(compression_ratio),
                raw_input_bytes: normalized.len(),
                summary_bytes: Some(output.len()),
                duration_ms,
                cwd: cwd.clone(),
                provider: resolved.provider.clone(),
                model: resolved.model.clone(),
                input_truncated,
                truncated_to_bytes: if input_truncated { max_input_bytes } else { 0 },
            };

            if cli.output_format == OutputFormat::Text {
                println!("{output}");
            } else if let Err(e) = print_record(&record, cli.output_format) {
                eprintln!("tldr: {e}");
                process::exit(1);
            }
        }
        Err(e) => {
            // Log failure, but preserve raw input for the caller.
            logging::write_log(&logging::RunLog {
                run_id: run_id.clone(),
                timestamp: Utc::now().to_rfc3339(),
                question: question.clone(),
                config: config_snapshot,
                raw_input: normalized.clone(),
                raw_input_bytes: normalized.len(),
                prompt_sent: llm_prompt.clone(),
                summary: String::new(),
                summary_bytes: 0,
                compression_ratio: 0.0,
                duration_ms,
                exit_code: 1,
                cwd: cwd.clone(),
            });

            let record = OutputRecord {
                status: "error",
                run_id: run_id.clone(),
                question: question.clone(),
                summary: None,
                error: Some(e.clone()),
                compression_ratio: None,
                raw_input_bytes: normalized.len(),
                summary_bytes: None,
                duration_ms,
                cwd: cwd.clone(),
                provider: resolved.provider.clone(),
                model: resolved.model.clone(),
                input_truncated,
                truncated_to_bytes: if input_truncated { max_input_bytes } else { 0 },
            };

            if cli.output_format == OutputFormat::Text {
                print!("{raw_input}");
                if !raw_input.ends_with('\n') {
                    println!();
                }
                eprintln!("tldr: API request failed ({e}); returning raw input.");
            } else if let Err(err) = print_record(&record, cli.output_format) {
                eprintln!("tldr: {err}");
                process::exit(1);
            }
            process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_question_uses_default_when_none() {
        assert_eq!(resolve_question(None), DEFAULT_QUESTION);
    }

    #[test]
    fn resolve_question_preserves_explicit_question() {
        let question = "What is the version?".to_string();
        assert_eq!(resolve_question(Some(question.clone())), question);
    }
}
