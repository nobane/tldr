# tldr

Compress command output before it reaches your LLM. Save up to 99% of tokens without losing the signal.

```
cargo test 2>&1 | tldr "Did tests pass? Return PASS or FAIL with failing test names."
```
```
FAIL: test_auth_timeout, test_db_migration
```

## Install

```bash
cargo install --path crates/distill
cargo install --path crates/distill-web
```

Requires [Ollama](https://ollama.com) running locally with a model pulled:

```bash
ollama pull gemma3:4b
```

## Usage

Pipe any command's output through `tldr` with a question:

```bash
cargo build 2>&1 | tldr "Did it compile? Any errors?"
git diff 2>&1 | tldr "What changed? One-line summary per file."
terraform plan 2>&1 | tldr "Is this safe? Return SAFE, REVIEW, or UNSAFE with reasons."
npm audit 2>&1 | tldr "How many critical vulnerabilities? List package names."
kubectl get pods 2>&1 | tldr "Any pods not running? Return only problem pods."
```

### How it works

1. Reads stdin (your command output)
2. Strips ANSI codes, normalizes whitespace
3. Sends it to a local LLM with your question as a compression prompt
4. Returns only the answer — short, direct, no markdown

### Configuration

```bash
tldr config                    # show all settings
tldr config model gemma3:4b    # change model
tldr config provider ollama    # change provider
```

Settings persist to `~/.config/tldr/config.json` (Linux/Mac) or `%APPDATA%\tldr\config.json` (Windows).

**CLI flags** override config:

```bash
echo "..." | tldr --model gemma3:4b --provider ollama "summarize"
```

**Environment variables** override config (overridden by CLI flags):

```
TLDR_PROVIDER, TLDR_MODEL, TLDR_HOST,
TLDR_API_KEY, TLDR_TIMEOUT_MS, TLDR_THINKING
```

### Providers

| Provider | Default Host | Transport |
|----------|-------------|-----------|
| `ollama` (default) | `http://127.0.0.1:11434` | Ollama API |
| `openai` | `https://api.openai.com/v1` | OpenAI |
| `lmstudio` | `http://127.0.0.1:1234/v1` | OpenAI-compatible |
| `jan` | `http://127.0.0.1:1337/v1` | OpenAI-compatible |
| `localai` | `http://127.0.0.1:8080/v1` | OpenAI-compatible |
| `vllm` | `http://127.0.0.1:8000/v1` | OpenAI-compatible |
| `openai-compatible` | — | OpenAI-compatible |
| `sglang` | — | OpenAI-compatible |
| `llama.cpp` | — | OpenAI-compatible |
| `mlx-lm` | — | OpenAI-compatible |
| `docker-model-runner` | `http://127.0.0.1:12434/engines/v1` | OpenAI-compatible |

## Run Logging

Every invocation is logged to `~/.tldr/logs/` as a JSON file:

```json
{
  "timestamp": "2026-04-04T21:09:32Z",
  "question": "Did tests pass?",
  "provider": "ollama",
  "model": "gemma3:4b",
  "raw_input": "running 8 tests\ntest test_add ... ok\n...",
  "raw_input_bytes": 1664,
  "summary": "FAIL: test_auth_timeout, test_db_migration",
  "summary_bytes": 42,
  "compression_ratio": 0.97,
  "duration_ms": 1500,
  "exit_code": 0
}
```

## Web UI

View your run history in the browser:

```bash
tldr-web              # serves on http://127.0.0.1:3141
tldr-web --port 8080  # custom port
```

Dark-themed dashboard with stats, searchable run table, and detail views showing raw input vs summary side-by-side.

## Project Structure

```
crates/
├── distill/          # CLI binary
│   └── src/
│       ├── main.rs       # CLI entry + pipeline
│       ├── config.rs     # Cross-platform config (XDG / APPDATA)
│       ├── provider.rs   # Ollama + OpenAI-compatible transports
│       ├── prompt.rs     # LLM prompt template
│       ├── text.rs       # Normalization, interactive detection
│       ├── logging.rs    # JSON run logging
│       └── spinner.rs    # Progress indicator
└── distill-web/      # Web UI binary
    └── src/
        ├── main.rs       # Web server entry
        ├── server.rs     # Axum API routes
        └── web/          # Embedded frontend (HTML/CSS/JS)
```

## Acknowledgments

Inspired by [distill](https://github.com/samuelfaj/distill) (TypeScript) by Samuel Faj.
