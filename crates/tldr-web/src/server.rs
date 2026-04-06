use axum::{
    Router,
    extract::Path,
    http::{StatusCode, header},
    response::{Html, IntoResponse, Json},
    routing::get,
};
use serde::Serialize;
use std::env;
use std::fs;
use std::path::PathBuf;

/// Cross-platform home directory detection.
fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        env::var_os("USERPROFILE")
            .or_else(|| env::var_os("HOME"))
            .map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        env::var_os("HOME").map(PathBuf::from)
    }
}

/// Cross-platform logs directory (matches tldr CLI's layout).
pub fn logs_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("tldr").join("logs");
        }
    }
    home_dir()
        .expect("HOME not set")
        .join(".tldr")
        .join("logs")
}

/// Lightweight run summary for list endpoints (no large text fields).
#[derive(Serialize)]
struct RunSummary {
    id: String,
    run_id: String,
    timestamp: String,
    question: String,
    raw_input_bytes: u64,
    summary_bytes: u64,
    compression_ratio: f64,
    duration_ms: u64,
    exit_code: i64,
    cwd: String,
    // Config fields (new format) or top-level (old format)
    provider: String,
    model: String,
    thinking: Option<bool>,
    // Dedup summary (not the full deduped text)
    dedup_original_bytes: Option<u64>,
    dedup_deduped_bytes: Option<u64>,
    dedup_lines_removed: Option<u64>,
}

fn read_all_summaries() -> Vec<RunSummary> {
    let dir = logs_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };

    let mut logs: Vec<RunSummary> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "json"))
        .filter_map(|e| {
            let data = fs::read_to_string(e.path()).ok()?;
            let val: serde_json::Value = serde_json::from_str(&data).ok()?;
            let id = e.path().file_stem()?.to_string_lossy().to_string();

            // Extract config (new format) or top-level (old format)
            let config = &val["config"];
            let provider = config["provider"]
                .as_str()
                .or_else(|| val["provider"].as_str())
                .unwrap_or("")
                .to_string();
            let model = config["model"]
                .as_str()
                .or_else(|| val["model"].as_str())
                .unwrap_or("")
                .to_string();
            let thinking = config["thinking"].as_bool();

            // Dedup summary
            let dedup = &val["dedup_info"];
            let (dedup_original_bytes, dedup_deduped_bytes, dedup_lines_removed) =
                if dedup.is_object() {
                    (
                        dedup["original_bytes"].as_u64(),
                        dedup["deduped_bytes"].as_u64(),
                        dedup["lines_removed"].as_u64(),
                    )
                } else {
                    (None, None, None)
                };

            let run_id = val["run_id"]
                .as_str()
                .unwrap_or(&id)
                .to_string();

            Some(RunSummary {
                id,
                run_id,
                timestamp: val["timestamp"].as_str().unwrap_or("").to_string(),
                question: val["question"].as_str().unwrap_or("").to_string(),
                raw_input_bytes: val["raw_input_bytes"].as_u64().unwrap_or(0),
                summary_bytes: val["summary_bytes"].as_u64().unwrap_or(0),
                compression_ratio: val["compression_ratio"].as_f64().unwrap_or(0.0),
                duration_ms: val["duration_ms"].as_u64().unwrap_or(0),
                exit_code: val["exit_code"].as_i64().unwrap_or(0),
                cwd: val["cwd"].as_str().unwrap_or("").to_string(),
                provider,
                model,
                thinking,
                dedup_original_bytes,
                dedup_deduped_bytes,
                dedup_lines_removed,
            })
        })
        .collect();

    // Sort newest first by id (which embeds timestamp)
    logs.sort_by(|a, b| b.id.cmp(&a.id));
    logs
}

/// GET /api/runs — lightweight summaries only
async fn api_runs() -> Json<Vec<RunSummary>> {
    Json(read_all_summaries())
}

/// GET /api/runs/:id — full log with all text fields
async fn api_run(Path(id): Path<String>) -> impl IntoResponse {
    let dir = logs_dir();
    let path = dir.join(format!("{id}.json"));
    match fs::read_to_string(&path) {
        Ok(data) => match serde_json::from_str::<serde_json::Value>(&data) {
            Ok(mut val) => {
                val.as_object_mut()
                    .map(|obj| obj.insert("id".to_string(), serde_json::Value::String(id)));
                (StatusCode::OK, Json(val)).into_response()
            }
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        },
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Serialize)]
struct Stats {
    total_runs: usize,
    avg_compression_ratio: f64,
    total_input_bytes: u64,
    total_output_bytes: u64,
    avg_duration_ms: f64,
    total_duration_ms: u64,
    dedup_count: usize,
}

async fn api_stats() -> Json<Stats> {
    let logs = read_all_summaries();
    let total = logs.len();

    if total == 0 {
        return Json(Stats {
            total_runs: 0,
            avg_compression_ratio: 0.0,
            total_input_bytes: 0,
            total_output_bytes: 0,
            avg_duration_ms: 0.0,
            total_duration_ms: 0,
            dedup_count: 0,
        });
    }

    let mut sum_ratio = 0.0;
    let mut total_input: u64 = 0;
    let mut total_output: u64 = 0;
    let mut total_dur: u64 = 0;
    let mut dedup_count: usize = 0;

    for run in &logs {
        sum_ratio += run.compression_ratio;
        total_input += run.raw_input_bytes;
        total_output += run.summary_bytes;
        total_dur += run.duration_ms;
        if run.dedup_original_bytes.is_some() {
            dedup_count += 1;
        }
    }

    Json(Stats {
        total_runs: total,
        avg_compression_ratio: sum_ratio / total as f64,
        total_input_bytes: total_input,
        total_output_bytes: total_output,
        avg_duration_ms: total_dur as f64 / total as f64,
        total_duration_ms: total_dur,
        dedup_count,
    })
}

async fn index() -> Html<&'static str> {
    Html(include_str!("web/index.html"))
}

async fn style() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css")],
        include_str!("web/style.css"),
    )
}

async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/javascript")],
        include_str!("web/app.js"),
    )
}

pub fn build_router() -> Router {
    Router::new()
        .route("/", get(index))
        .route("/style.css", get(style))
        .route("/app.js", get(script))
        .route("/api/runs", get(api_runs))
        .route("/api/runs/{id}", get(api_run))
        .route("/api/stats", get(api_stats))
}

pub async fn run(addrs: &[String]) {
    let app = build_router();

    let mut listeners = Vec::new();
    for addr in addrs {
        match tokio::net::TcpListener::bind(addr).await {
            Ok(l) => {
                eprintln!("tldr-web: serving at http://{addr}");
                listeners.push(l);
            }
            Err(e) => {
                eprintln!("tldr-web: failed to bind to {addr}: {e}");
            }
        }
    }

    if listeners.is_empty() {
        eprintln!("tldr-web: no addresses bound successfully");
        std::process::exit(1);
    }

    let first = listeners.remove(0);
    for listener in listeners {
        let app = app.clone();
        tokio::spawn(async move {
            axum::serve(listener, app).await.ok();
        });
    }

    axum::serve(first, app).await.unwrap_or_else(|e| {
        eprintln!("tldr-web: server error: {e}");
        std::process::exit(1);
    });
}
