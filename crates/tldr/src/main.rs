mod config;
mod logging;
mod prompt;
mod provider;
mod spinner;
mod text;

use chrono::Utc;
use clap::{CommandFactory, Parser, Subcommand};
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

fn resolve_question(question: Option<String>) -> String {
    question.unwrap_or_else(|| DEFAULT_QUESTION.to_string())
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

    // Read stdin
    let mut raw_input = String::new();
    if let Err(e) = io::stdin().read_to_string(&mut raw_input) {
        eprintln!("tldr: failed to read stdin: {e}");
        process::exit(1);
    }

    // Run the core pipeline. If anything inside panics, fall back to passthrough
    // rather than crashing the caller's command (exit 101). tldr must never lose
    // the input it was handed.
    install_quiet_panic_hook();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&cli, &raw_input)));
    if outcome.is_err() {
        print!("{raw_input}");
        if !raw_input.ends_with('\n') {
            println!();
        }
        eprintln!("tldr: internal error; returning raw input.");
        process::exit(1);
    }
}

/// Suppress the default panic backtrace on stderr (it would corrupt the
/// passthrough output and alarm callers). The full backtrace is still available
/// by setting RUST_BACKTRACE, which restores the default hook.
fn install_quiet_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if std::env::var("RUST_BACKTRACE").is_ok() {
            default_hook(info);
        }
    }));
}

/// The core summarization pipeline. Separated from `main` so it can run inside
/// `catch_unwind`; panics here degrade to a raw passthrough.
fn run(cli: &Cli, raw_input: &str) {
    let question = resolve_question(cli.question.clone());

    // Normalize
    let normalized = text::normalize(raw_input);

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

    if resolved.bypass {
        print!("{raw_input}");
        if !raw_input.ends_with('\n') {
            println!();
        }
        println!("tldr is bypassed. Summarization is disabled. To turn it back on, run: tldr config bypass false");
        return;
    }

    // Interactive prompt detection
    if text::is_interactive_prompt(&normalized) {
        print!("{raw_input}");
        return;
    }

    if let Some(ka) = cli.keep_alive.clone() {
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
    // Conservative: ~2.6 bytes per token for gemma on mixed content.
    let estimated_tokens = ((normalized.len() as f64) / 2.6) as u32;

    if estimated_tokens > usable_tokens {
        // Save to temp file and print structured error for the calling agent
        let hash = &Uuid::new_v4().to_string()[..8];
        let tmp_path = format!("/tmp/tldr-{hash}.txt");
        if let Err(e) = std::fs::write(&tmp_path, &normalized) {
            eprintln!("tldr: failed to write temp file: {e}");
            process::exit(1);
        }

        let input_kb = normalized.len() / 1024;
        let ctx_k = usable_tokens / 1024;
        println!(
            "tldr: input too large for context window ({input_kb}KB input \u{2248} {estimated_tokens} tokens, context window {ctx_k}K tokens).\n\
             Output saved to {tmp_path}\n\
             Try: pre-filter with grep, use head/tail, or read the file in chunks. Be token-efficient."
        );
        process::exit(0);
    }

    // Build prompt
    let llm_prompt = prompt::build_prompt(&question, &normalized, resolved.max_input_bytes);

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

            println!("{output}");
        }
        Err(e) => {
            // Log failure, but preserve raw input for the caller.
            logging::write_log(&logging::RunLog {
                run_id,
                timestamp: Utc::now().to_rfc3339(),
                question,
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

            print!("{raw_input}");
            if !raw_input.ends_with('\n') {
                println!();
            }
            eprintln!("tldr: API request failed ({e}); returning raw input.");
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
