# tldr — Agent Usage Guide

tldr pipes command output through a local LLM to compress it. Instead of sending thousands of tokens of raw build logs to a paid LLM, you get a short, targeted answer.

```bash
cargo test 2>&1 | tldr "Did tests pass? Return PASS or FAIL with failing test names."
# → FAIL: test_auth_timeout, test_db_migration
```

## The Golden Rule

**Your question determines the quality of the output.** Vague questions get vague summaries. Specific questions get precise, actionable answers.

Bad: `"What happened?"` → generic summary
Good: `"List errors with error code, file:line, and the suggested fix."` → complete, actionable

## When to Use

Pipe any non-interactive command through tldr when the output will be read by an LLM:

- Build output, test results, linting
- Git operations (diff, log, status, blame)
- System checks (processes, disk, services)
- Log analysis, monitoring alerts
- Dependency audits, security scans
- API responses, database queries

## When NOT to Use

- **Judgment calls** — don't ask "is this safe?" or "should I deploy?" Those decisions belong to you (the agent), not the compression model. Instead, ask tldr to extract the facts ("what resources are being destroyed?") and make the judgment yourself.
- **Security assessments** — don't ask "are there security issues?" Ask "what changed in auth.rs?" and evaluate the diff yourself.
- Interactive commands (tldr detects `[Y/n]`, `password:` prompts)
- When you need exact raw output for piping into another tool
- Editing files (use dedicated editor tools)
- Very short output (<50 bytes) — tldr passes it through unchanged

**Rule of thumb**: tldr extracts facts. You make decisions. Ask "what" not "should."

## Question Patterns

### Binary checks (fastest, cheapest)
```bash
cargo build 2>&1 | tldr "Did it compile? Return YES or NO."
cargo test 2>&1 | tldr "All tests passing?"
git status 2>&1 | tldr "Are there uncommitted changes?"
systemctl --user status myapp 2>&1 | tldr "Is it running?"
```

### Build & compilation
```bash
cargo build 2>&1 | tldr "List errors with error code, file:line, and the suggested fix if one exists."
cargo build 2>&1 | tldr "Did it compile successfully? Any warnings?"
npx tsc --noEmit 2>&1 | tldr "List all errors with TS error code and what needs to change."
cargo clippy 2>&1 | tldr "List each warning with file:line, lint name, and fix."
```

### Test results
```bash
cargo test 2>&1 | tldr "Did tests pass? Return PASS or FAIL with failing test names."
cargo test 2>&1 | tldr "Which tests failed? For each, include assertion details (expected vs actual)."
python -m pytest -v 2>&1 | tldr "Which tests failed? Return test name and one-line reason."
```

### Git operations
```bash
git diff 2>&1 | tldr "What files changed? Return only filenames, one per line."
git diff 2>&1 | tldr "What changed? One-line summary per file."
git diff 2>&1 | tldr "Are there any security concerns? Be specific."
git log --oneline -10 2>&1 | tldr "What was the latest commit about?"
git blame src/main.rs 2>&1 | tldr "Who last modified line 42? When?"
```

### System diagnostics
```bash
systemctl --user status myapp 2>&1 | tldr "Is it running? PID and uptime?"
df -h 2>&1 | tldr "Any filesystems above 90%? Return filesystem and available space."
ps aux --sort=-%cpu 2>&1 | tldr "Which processes use more than 50% CPU? Return PID and command."
free -h 2>&1 | tldr "How much RAM is used vs total? Is swap being used?"
ss -tlnp 2>&1 | tldr "What services are listening on ports below 10000?"
```

### Security & auditing
```bash
cargo audit 2>&1 | tldr "List advisories with crate name, RUSTSEC ID, and fix version."
npm audit 2>&1 | tldr "List vulnerabilities with severity, package name, and fixed version."
git diff 2>&1 | tldr "What functions and files were changed? Summarize each change."
```

### Infrastructure
```bash
terraform plan 2>&1 | tldr "What resources are being created, modified, and destroyed? List each."
kubectl get pods 2>&1 | tldr "List pods with their ready count, status, and restart count."
docker compose logs 2>&1 | tldr "List any ERROR or FATAL lines with timestamp and service name."
```

### Dependency management
```bash
cargo update --dry-run 2>&1 | tldr "Which crates would be updated? Any breaking changes?"
cargo tree --depth 1 2>&1 | tldr "What are the direct dependencies?"
```

### Log analysis
```bash
journalctl -u myapp --since "1h ago" 2>&1 | tldr "Any errors? Return each with timestamp and message."
```

### Performance
```bash
cargo bench 2>&1 | tldr "Which benchmark is slowest? How much slower than the fastest?"
```

## Tips for Best Results

1. **Name the fields you need**: "Return file:line and error message" not just "what's wrong"
2. **Specify output format**: "Return only filenames" or "one per line" or "as JSON"
3. **For binary checks, use binary format**: "Return only YES or NO"
4. **When values matter, ask for all values**: "What are the old and new values?" not "what changed"
5. **When order matters, say so**: "Return them in order"
6. **For counts, ask explicitly**: "How many errors? List each."
7. **For filtering, state the filter**: "Return only critical severity" or "only show failures"
8. **One command per tldr call**: Don't pipe multiple commands together
9. **Ask for severity when it matters**: "List all critical and high findings with file:line and description"
10. **For diffs, ask what you actually need**: "What files changed" vs "what the changes do" vs "are there security issues"

## Known Limitations

- **Counting**: On large lists (>100 items), the LLM may miscount by 1-2. If exact counts matter, ask for the list and count it yourself.
- **Very large inputs**: Inputs over 16KB are truncated (head + tail preserved, middle omitted). The LLM sees the beginning and end but not the full middle.
- **OS-specific questions**: tldr can't know your OS unless the command output contains that info. Ask about what's in the output, not about your system.
- **Multiple commands**: Piping multiple commands into one tldr call can cause some to be missed. Pipe one at a time.

## Configuration

```bash
tldr config                    # show all settings
tldr config model gemma3:4b    # change model
tldr config provider ollama    # change provider
tldr config host http://...    # set provider URL
tldr config thinking false     # disable thinking when summarizing
```

Configuration is resolved in this order:
1. CLI flags
2. Environment variables
3. Config file

Environment variables:
`TLDR_PROVIDER`, `TLDR_MODEL`, `TLDR_HOST`, `TLDR_API_KEY`, `TLDR_TIMEOUT_MS`, `TLDR_THINKING`

Supported providers: ollama, openai, openai-compatible, lmstudio, jan, localai, vllm, sglang, llama.cpp, mlx-lm, docker-model-runner

Provider aliases work: `llamacpp` → `llama.cpp`, `dmr` → `docker-model-runner`, case-insensitive.

## Run Logging

Every invocation is logged to `~/.tldr/logs/` as JSON. View history at `http://127.0.0.1:3141` (tldr-web service).

## Additional Patterns (from 330-round testing)

### Code understanding
```bash
grep -rn "pub fn" src/*.rs 2>&1 | tldr "What public functions exist? Return name and line number."
cat src/config.rs 2>&1 | tldr "What functions are defined? Return each name and return type."
wc -l src/*.rs 2>&1 | tldr "Which file is largest? Which smallest?"
```

### Production operations
```bash
kubectl describe pod mypod 2>&1 | tldr "Is the pod healthy? What's the restart pattern?"
docker compose ps 2>&1 | tldr "Which services are not running normally?"
```

### Decision support
```bash
cargo clippy -- -W clippy::cognitive_complexity 2>&1 | tldr "Which functions exceed complexity threshold? Return name, file:line, and score vs limit."
cargo deny check 2>&1 | tldr "Which advisories require action? Return RUSTSEC ID, crate, and fix version."
```

### Debugging
```bash
# After a segfault
gdb -batch -ex bt ./myapp core 2>&1 | tldr "Where did it crash? What's suspicious about the arguments?"
# After OOM
dmesg | tail -20 2>&1 | tldr "Was anything OOM killed? What process and how much memory?"
```

## Recommended Setup

```json
{
  "provider": "ollama",
  "model": "gemma4:26b",
  "thinking": false
}
```

gemma4:26b without thinking: ~450ms average, 198 tok/s generation. The 26b is large enough to not need thinking for factual extraction, and skipping it avoids 2000+ wasted thinking tokens per query.

## Tested & Verified (475+ rounds)

99.5% accuracy across 30+ categories with gemma4:26b (no thinking): compiler errors, test failures, git operations, stack traces, CI/CD output, Kubernetes/Docker diagnostics, SQL analysis, load tests, dependency audits, CVE scanning, monitoring alerts, performance benchmarks, infrastructure planning, log analysis, and prompt injection resistance.
