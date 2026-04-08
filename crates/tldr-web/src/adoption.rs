use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

/// A single tool call extracted from a session.
#[derive(Debug, Clone, Serialize)]
pub struct ToolCall {
    pub session_id: String,
    pub project: String,
    pub tool_name: String,
    pub command: String,
    pub timestamp: String,
    pub output_bytes: usize,
    pub uses_tldr: bool,
}

/// Per-project adoption stats.
#[derive(Debug, Clone, Serialize)]
pub struct ProjectAdoption {
    pub project: String,
    pub sessions: usize,
    pub tool_calls: usize,
    pub bash_calls: usize,
    pub tldr_calls: usize,
    pub tldr_pct: f64,
    pub total_output_bytes: u64,
    pub bash_output_bytes: u64,
}

/// A command pattern not using tldr, ranked by output.
#[derive(Debug, Clone, Serialize)]
pub struct OpportunityCommand {
    pub command: String,
    pub count: usize,
    pub total_output_bytes: u64,
    pub avg_output_bytes: u64,
    pub uses_tldr: bool,
}

/// Full adoption response for one agent source.
#[derive(Debug, Clone, Serialize)]
pub struct AgentAdoption {
    pub source: String,
    pub calls: Vec<ToolCall>,
    pub projects: Vec<ProjectAdoption>,
    pub top_commands: Vec<OpportunityCommand>,
}

/// Scan all agent sources.
pub fn scan_all_agents(home: &Path) -> Vec<AgentAdoption> {
    let mut agents = Vec::new();

    let claude_dir = home.join(".claude");
    if claude_dir.exists() {
        agents.push(scan_claude_code(&claude_dir));
    }

    // Future: scan_codex(), scan_gemini(), etc.

    agents
}

fn scan_claude_code(claude_dir: &Path) -> AgentAdoption {
    let files = find_session_files(claude_dir);
    let mut all_calls: Vec<ToolCall> = Vec::new();

    for file in &files {
        let calls = parse_session(file);
        all_calls.extend(calls);
    }

    // Sort by timestamp descending
    all_calls.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));

    // Build project stats
    let mut by_project: HashMap<String, Vec<&ToolCall>> = HashMap::new();
    let mut sessions_by_project: HashMap<String, std::collections::HashSet<&str>> = HashMap::new();
    for call in &all_calls {
        by_project.entry(call.project.clone()).or_default().push(call);
        sessions_by_project
            .entry(call.project.clone())
            .or_default()
            .insert(&call.session_id);
    }

    let mut projects: Vec<ProjectAdoption> = by_project
        .iter()
        .map(|(project, calls)| {
            let bash: Vec<&&ToolCall> = calls.iter().filter(|c| c.tool_name == "Bash").collect();
            let tldr_calls = bash.iter().filter(|c| c.uses_tldr).count();
            let total_output: u64 = calls.iter().map(|c| c.output_bytes as u64).sum();
            let bash_output: u64 = bash.iter().map(|c| c.output_bytes as u64).sum();
            let sessions = sessions_by_project
                .get(project)
                .map(|s| s.len())
                .unwrap_or(0);
            ProjectAdoption {
                project: project.clone(),
                sessions,
                tool_calls: calls.len(),
                bash_calls: bash.len(),
                tldr_calls,
                tldr_pct: if bash.is_empty() {
                    0.0
                } else {
                    tldr_calls as f64 / bash.len() as f64 * 100.0
                },
                total_output_bytes: total_output,
                bash_output_bytes: bash_output,
            }
        })
        .collect();
    projects.sort_by(|a, b| b.total_output_bytes.cmp(&a.total_output_bytes));

    // Top commands by total output
    let bash_calls: Vec<&ToolCall> = all_calls.iter().filter(|c| c.tool_name == "Bash").collect();
    let mut cmd_map: HashMap<String, (usize, u64, bool)> = HashMap::new();
    for c in &bash_calls {
        let key = normalize_command(&c.command);
        let entry = cmd_map.entry(key).or_insert((0, 0, c.uses_tldr));
        entry.0 += 1;
        entry.1 += c.output_bytes as u64;
    }
    let mut top_commands: Vec<OpportunityCommand> = cmd_map
        .into_iter()
        .map(|(cmd, (count, total, tldr))| OpportunityCommand {
            command: cmd,
            count,
            total_output_bytes: total,
            avg_output_bytes: if count > 0 { total / count as u64 } else { 0 },
            uses_tldr: tldr,
        })
        .collect();
    top_commands.sort_by(|a, b| b.total_output_bytes.cmp(&a.total_output_bytes));
    top_commands.truncate(50);

    // Truncate command strings in calls for the response
    let calls: Vec<ToolCall> = all_calls
        .into_iter()
        .map(|mut c| {
            c.command = truncate_str(&c.command, 200);
            c
        })
        .collect();

    AgentAdoption {
        source: "claude-code".to_string(),
        calls,
        projects,
        top_commands,
    }
}

fn normalize_command(cmd: &str) -> String {
    let first_line = cmd.lines().next().unwrap_or(cmd);
    let trimmed = first_line.trim();
    if trimmed.len() <= 80 {
        return trimmed.to_string();
    }
    let mut end = 80;
    while end > 0 && !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &trimmed[..end])
}

fn truncate_str(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &s[..end])
}

// ── Session scanning ──

fn find_session_files(claude_dir: &Path) -> Vec<PathBuf> {
    let projects_dir = claude_dir.join("projects");
    if !projects_dir.exists() {
        return Vec::new();
    }

    let mut files = Vec::new();
    let Ok(projects) = fs::read_dir(&projects_dir) else {
        return files;
    };

    for project in projects.flatten() {
        if !project.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let Ok(entries) = fs::read_dir(project.path()) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "jsonl") {
                files.push(path);
            }
        }
    }

    files
}

fn extract_project(path: &Path) -> String {
    let parent = path.parent().unwrap_or(Path::new(""));
    let dir_name = parent
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();

    if dir_name.starts_with('-') {
        let reconstructed = dir_name.replacen('-', "/", dir_name.len());
        if let Some(rest) = reconstructed.strip_prefix("/home/") {
            if let Some(pos) = rest.find('/') {
                return format!("~{}", &rest[pos..]);
            }
        }
        reconstructed
    } else {
        dir_name
    }
}

fn extract_session_id(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// Parse a session JSONL and extract all tool calls.
fn parse_session(path: &Path) -> Vec<ToolCall> {
    let project = extract_project(path);
    let session_id = extract_session_id(path);

    let Ok(file) = fs::File::open(path) else {
        return Vec::new();
    };
    let reader = BufReader::new(file);

    let mut calls = Vec::new();
    let mut pending: HashMap<String, PendingCall> = HashMap::new();

    for line in reader.lines() {
        let Ok(line) = line else { continue };
        if line.is_empty() {
            continue;
        }

        let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };

        let msg_type = val["type"].as_str().unwrap_or("");
        let timestamp = val["timestamp"].as_str().unwrap_or("").to_string();

        if msg_type == "assistant" {
            if let Some(content) = val["message"]["content"].as_array() {
                for item in content {
                    if item["type"].as_str() == Some("tool_use") {
                        let tool_name = item["name"].as_str().unwrap_or("").to_string();
                        let tool_use_id = item["id"].as_str().unwrap_or("").to_string();
                        let input = &item["input"];

                        let command = match tool_name.as_str() {
                            "Bash" => input["command"].as_str().unwrap_or("").to_string(),
                            "Read" => input["file_path"].as_str().unwrap_or("").to_string(),
                            "Edit" | "Write" => {
                                input["file_path"].as_str().unwrap_or("").to_string()
                            }
                            "Grep" | "Glob" => {
                                input["pattern"].as_str().unwrap_or("").to_string()
                            }
                            _ => serde_json::to_string(input)
                                .unwrap_or_default()
                                .chars()
                                .take(200)
                                .collect(),
                        };

                        let uses_tldr = tool_name == "Bash"
                            && (command.contains("| tldr ") || command.contains("|tldr "));

                        if !tool_use_id.is_empty() {
                            pending.insert(
                                tool_use_id,
                                PendingCall {
                                    tool_name,
                                    command,
                                    timestamp: timestamp.clone(),
                                    uses_tldr,
                                },
                            );
                        }
                    }
                }
            }
        } else if msg_type == "user" {
            if let Some(content) = val["message"]["content"].as_array() {
                for item in content {
                    if item["type"].as_str() == Some("tool_result") {
                        let tool_use_id = item["tool_use_id"].as_str().unwrap_or("");
                        if let Some(pc) = pending.remove(tool_use_id) {
                            let output_bytes = measure_tool_result(item);
                            calls.push(ToolCall {
                                session_id: session_id.clone(),
                                project: project.clone(),
                                tool_name: pc.tool_name,
                                command: pc.command,
                                timestamp: pc.timestamp,
                                output_bytes,
                                uses_tldr: pc.uses_tldr,
                            });
                        }
                    }
                }
            }
        }
    }

    calls
}

struct PendingCall {
    tool_name: String,
    command: String,
    timestamp: String,
    uses_tldr: bool,
}

fn measure_tool_result(item: &serde_json::Value) -> usize {
    if let Some(content) = item["content"].as_str() {
        return measure_text_or_persisted(content);
    }
    if let Some(content) = item["content"].as_array() {
        let mut total = 0;
        for block in content {
            if let Some(text) = block["text"].as_str() {
                total += measure_text_or_persisted(text);
            }
            if block["type"].as_str() == Some("image") {
                if let Some(data) = block["source"]["data"].as_str() {
                    total += data.len() * 3 / 4;
                }
            }
        }
        return total;
    }
    0
}

fn measure_text_or_persisted(text: &str) -> usize {
    if text.starts_with("<persisted-output>") {
        if let Some(path) = extract_persisted_path(text) {
            if let Ok(meta) = fs::metadata(&path) {
                return meta.len() as usize;
            }
        }
    }
    text.len()
}

fn extract_persisted_path(text: &str) -> Option<String> {
    let marker = "saved to: ";
    let start = text.find(marker)? + marker.len();
    let rest = &text[start..];
    let end = rest.find('\n').unwrap_or(rest.len());
    let path = rest[..end].trim();
    if path.is_empty() {
        None
    } else {
        Some(path.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_project() {
        let path = Path::new("/home/g/.claude/projects/-home-g-dev-tools-tldr/abc.jsonl");
        assert_eq!(extract_project(path), "~/dev/tools/tldr");
    }

    #[test]
    fn test_normalize_command_short() {
        assert_eq!(normalize_command("ls -la"), "ls -la");
    }

    #[test]
    fn test_normalize_command_long() {
        let long = "a".repeat(100);
        let result = normalize_command(&long);
        assert!(result.ends_with("..."));
        assert!(result.len() <= 84);
    }

    #[test]
    fn test_normalize_command_unicode_boundary() {
        let cmd = format!(
            "echo '{}' something more text here to make it long enough",
            "—".repeat(30)
        );
        let result = normalize_command(&cmd);
        assert!(result.len() <= 84);
    }

    #[test]
    fn test_tldr_detection() {
        assert!("cargo build 2>&1 | tldr \"compile?\"".contains("| tldr "));
        assert!("cargo build 2>&1 |tldr \"compile?\"".contains("|tldr "));
        assert!(!"cargo build 2>&1".contains("| tldr "));
    }
}
