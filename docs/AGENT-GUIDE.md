# Distill — Agent Usage Guide

Distill pipes command output through a local LLM to compress it. Instead of sending thousands of tokens of raw build logs to a paid LLM, you get a short, targeted answer.

```bash
cargo test 2>&1 | distill "Did tests pass? Return PASS or FAIL with failing test names."
# → FAIL: test_auth_timeout, test_db_migration
```

## The Golden Rule

**Your question determines the quality of the output.** Vague questions get vague summaries. Specific questions get precise, actionable answers.

Bad: `"What happened?"` → generic summary
Good: `"List errors with error code, file:line, and the suggested fix."` → complete, actionable

## When to Use

Pipe any non-interactive command through distill when the output will be read by an LLM:

- Build output, test results, linting
- Git operations (diff, log, status, blame)
- System checks (processes, disk, services)
- Log analysis, monitoring alerts
- Dependency audits, security scans
- API responses, database queries

## When NOT to Use

- Interactive commands (distill detects `[Y/n]`, `password:` prompts)
- When you need exact raw output for piping into another tool
- Editing files (use dedicated editor tools)
- Very short output (<50 bytes) — distill passes it through unchanged

## Question Patterns

### Binary checks (fastest, cheapest)
```bash
cargo build 2>&1 | distill "Did it compile? Return YES or NO."
cargo test 2>&1 | distill "All tests passing?"
git status 2>&1 | distill "Are there uncommitted changes?"
systemctl --user status myapp 2>&1 | distill "Is it running?"
```

### Build & compilation
```bash
cargo build 2>&1 | distill "List errors with error code, file:line, and the suggested fix if one exists."
cargo build 2>&1 | distill "Did it compile successfully? Any warnings?"
npx tsc --noEmit 2>&1 | distill "List all errors with TS error code and what needs to change."
cargo clippy 2>&1 | distill "List each warning with file:line, lint name, and fix."
```

### Test results
```bash
cargo test 2>&1 | distill "Did tests pass? Return PASS or FAIL with failing test names."
cargo test 2>&1 | distill "Which tests failed? For each, include assertion details (expected vs actual)."
python -m pytest -v 2>&1 | distill "Which tests failed? Return test name and one-line reason."
```

### Git operations
```bash
git diff 2>&1 | distill "What files changed? Return only filenames, one per line."
git diff 2>&1 | distill "What changed? One-line summary per file."
git diff 2>&1 | distill "Are there any security concerns? Be specific."
git log --oneline -10 2>&1 | distill "What was the latest commit about?"
git blame src/main.rs 2>&1 | distill "Who last modified line 42? When?"
```

### System diagnostics
```bash
systemctl --user status myapp 2>&1 | distill "Is it running? PID and uptime?"
df -h 2>&1 | distill "Any filesystems above 90%? Return filesystem and available space."
ps aux --sort=-%cpu 2>&1 | distill "Which processes use more than 50% CPU? Return PID and command."
free -h 2>&1 | distill "How much RAM is used vs total? Is swap being used?"
ss -tlnp 2>&1 | distill "What services are listening on ports below 10000?"
```

### Security & auditing
```bash
cargo audit 2>&1 | distill "Any security advisories? Return crate name and required version."
npm audit 2>&1 | distill "How many critical vulnerabilities? List package names."
git diff 2>&1 | distill "Are there any security concerns in this diff? Be specific."
```

### Infrastructure
```bash
terraform plan 2>&1 | distill "Is this safe? Return SAFE, REVIEW, or UNSAFE with reasons."
kubectl get pods 2>&1 | distill "Which pods are not fully ready? Return name, status, and restart count."
docker compose logs 2>&1 | distill "Which services have errors? What's the root cause?"
```

### Dependency management
```bash
cargo update --dry-run 2>&1 | distill "Which crates would be updated? Any breaking changes?"
cargo tree --depth 1 2>&1 | distill "What are the direct dependencies?"
```

### Log analysis
```bash
journalctl -u myapp --since "1h ago" 2>&1 | distill "Any errors? Return each with timestamp and message."
```

### Performance
```bash
cargo bench 2>&1 | distill "Which benchmark is slowest? How much slower than the fastest?"
```

## Tips for Best Results

1. **Name the fields you need**: "Return file:line and error message" not just "what's wrong"
2. **Specify output format**: "Return only filenames" or "one per line" or "as JSON"
3. **For binary checks, use binary format**: "Return only YES or NO"
4. **When values matter, ask for all values**: "What are the old and new values?" not "what changed"
5. **When order matters, say so**: "Return them in order"
6. **For counts, ask explicitly**: "How many errors? List each."
7. **For filtering, state the filter**: "Return only critical severity" or "only show failures"
8. **One command per distill call**: Don't pipe multiple commands together
9. **Ask for severity when it matters**: "List all critical and high findings with file:line and description"
10. **For diffs, ask what you actually need**: "What files changed" vs "what the changes do" vs "are there security issues"

## Known Limitations

- **Counting**: On large lists (>100 items), the LLM may miscount by 1-2. If exact counts matter, ask for the list and count it yourself.
- **Very large inputs**: Inputs over 16KB are truncated (head + tail preserved, middle omitted). The LLM sees the beginning and end but not the full middle.
- **OS-specific questions**: Distill can't know your OS unless the command output contains that info. Ask about what's in the output, not about your system.
- **Multiple commands**: Piping multiple commands into one distill call can cause some to be missed. Pipe one at a time.

## Configuration

```bash
distill config                    # show all settings
distill config model gemma3:4b    # change model
distill config provider ollama    # change provider
distill config host http://...    # set provider URL
```

Supported providers: ollama, openai, openai-compatible, lmstudio, jan, localai, vllm, sglang, llama.cpp, mlx-lm, docker-model-runner

Provider aliases work: `llamacpp` → `llama.cpp`, `dmr` → `docker-model-runner`, case-insensitive.

## Run Logging

Every invocation is logged to `~/.distill/logs/` as JSON. View history at `http://127.0.0.1:3141` (distill-web service).

## Additional Patterns (from 330-round testing)

### Code understanding
```bash
grep -rn "pub fn" src/*.rs 2>&1 | distill "What public functions exist? Return name and line number."
cat src/config.rs 2>&1 | distill "What functions are defined? Return each name and return type."
wc -l src/*.rs 2>&1 | distill "Which file is largest? Which smallest?"
```

### Production operations
```bash
kubectl describe pod mypod 2>&1 | distill "Is the pod healthy? What's the restart pattern?"
docker compose ps 2>&1 | distill "Which services are not running normally?"
```

### Decision support
```bash
cargo clippy -- -W clippy::cognitive_complexity 2>&1 | distill "Which functions exceed complexity threshold? Return name, file:line, and score vs limit."
cargo deny check 2>&1 | distill "Which advisories require action? Return RUSTSEC ID, crate, and fix version."
```

### Debugging
```bash
# After a segfault
gdb -batch -ex bt ./myapp core 2>&1 | distill "Where did it crash? What's suspicious about the arguments?"
# After OOM
dmesg | tail -20 2>&1 | distill "Was anything OOM killed? What process and how much memory?"
```

## Tested & Verified (330 rounds)

98.8% accuracy across 30+ categories: Rust/TS/Python/Go/Java/Swift/PHP compiler errors, test failures with assertion values, borrow checker and lifetime errors, git operations (diff/log/blame/bisect/rebase conflicts), security scanning and CVE detection, stack trace analysis, CI/CD pipelines (GitHub Actions matrix), Kubernetes/Docker/Helm diagnostics, SQL query analysis and EXPLAIN plans, load test results, production incident cascades and postmortems, A/B test analysis, cost optimization, dependency conflicts and audit, monitoring alerts (Prometheus/Grafana), code coverage, prompt injection resistance, false positive/negative detection, multi-language output, and container resource analysis.
