mod config;
mod logging;
mod prompt;
mod provider;
mod spinner;
mod text;

use chrono::Utc;
use clap::{Parser, Subcommand};
use std::io::{self, IsTerminal, Read};
use std::process;
use std::time::Instant;
use uuid::Uuid;


#[derive(Parser)]
#[command(name = "tldr", version, about = "Pipe command output through a local LLM to compress/summarize it.")]
struct Cli {
    /// The question to ask about stdin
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
        value: Option<String>,
    },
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

    // Must have a question for tldr mode
    let question = match &cli.question {
        Some(q) => q.clone(),
        None => {
            eprintln!("tldr: missing question argument");
            eprintln!("Usage: command | tldr \"question\"");
            eprintln!("       tldr config [key] [value]");
            eprintln!("       tldr --help");
            process::exit(2);
        }
    };

    // Check if stdin is a TTY (no pipe)
    if io::stdin().is_terminal() {
        eprintln!("tldr: no input on stdin (pipe a command into tldr)");
        process::exit(2);
    }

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

    // Interactive prompt detection
    if text::is_interactive_prompt(&normalized) {
        print!("{raw_input}");
        return;
    }

    // Resolve and validate config
    let file_cfg = config::load_config_file();
    let resolved = match config::resolve(
        &file_cfg,
        cli.provider.as_deref(),
        cli.model.as_deref(),
        cli.host.as_deref(),
        cli.api_key.as_deref(),
        cli.timeout_ms,
        cli.thinking,
    ) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("tldr: {e}");
            process::exit(2);
        }
    };

    if let Err(e) = config::validate_provider(&resolved.provider) {
        eprintln!("tldr: {e}");
        process::exit(2);
    }

    let cwd = std::env::current_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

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
            // Log failure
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

            eprintln!("tldr: {e}");
            process::exit(1);
        }
    }
}
