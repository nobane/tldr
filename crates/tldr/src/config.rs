use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;

/// Cross-platform home directory detection.
///
/// - Unix: `$HOME`
/// - Windows: `$USERPROFILE` (fallback to `$HOME`)
pub fn home_dir() -> Option<PathBuf> {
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

/// On-disk config (camelCase keys to match TypeScript version).
#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_predict: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_ctx: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_input_bytes: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dedup: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dedup_threshold_bytes: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dedup_threshold_pct: Option<f64>,
}

/// Resolved config with all defaults applied.
#[derive(Debug, Clone)]
pub struct ResolvedConfig {
    pub provider: String,
    pub model: String,
    pub host: String,
    pub api_key: Option<String>,
    pub timeout_ms: u64,
    pub thinking: bool,
    pub num_predict: u32,
    pub num_ctx: u32,
    pub max_input_bytes: usize,
    pub dedup: bool,
    pub dedup_threshold_bytes: usize,
    pub dedup_threshold_pct: f64,
}

/// Cross-platform config file path.
///
/// - Windows + APPDATA: `{APPDATA}\tldr\config.json`
/// - Windows + LOCALAPPDATA: `{LOCALAPPDATA}\tldr\config.json`
/// - Windows + USERPROFILE: `{USERPROFILE}\AppData\Roaming\tldr\config.json`
/// - Unix + XDG: `{XDG_CONFIG_HOME}/tldr/config.json`
/// - Unix: `{HOME}/.config/tldr/config.json`
pub fn config_path() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("tldr").join("config.json");
        }
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("tldr").join("config.json");
        }
        if let Some(profile) = env::var_os("USERPROFILE") {
            return PathBuf::from(profile)
                .join("AppData")
                .join("Roaming")
                .join("tldr")
                .join("config.json");
        }
        // Last resort
        PathBuf::from(".tldr").join("config.json")
    }
    #[cfg(not(windows))]
    {
        let base = env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                home_dir()
                    .expect("neither HOME nor XDG_CONFIG_HOME is set")
                    .join(".config")
            });
        base.join("tldr").join("config.json")
    }
}

pub fn load_config_file() -> ConfigFile {
    let path = config_path();
    if path.exists() {
        let data = fs::read_to_string(&path).unwrap_or_default();
        serde_json::from_str(&data).unwrap_or_default()
    } else {
        ConfigFile::default()
    }
}

pub fn save_config_file(cfg: &ConfigFile) -> std::io::Result<()> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let data = serde_json::to_string_pretty(cfg)?;
    fs::write(&path, data)
}

/// All supported provider names.
pub const PROVIDERS: &[&str] = &[
    "ollama",
    "openai",
    "openai-compatible",
    "lmstudio",
    "jan",
    "localai",
    "vllm",
    "sglang",
    "llama.cpp",
    "mlx-lm",
    "docker-model-runner",
];

/// Normalize provider name aliases to canonical form.
///
/// Strips dots, hyphens, and underscores, lowercases, then maps to the
/// canonical provider name. Returns the input unchanged if no alias matches.
pub fn normalize_provider(input: &str) -> String {
    let key: String = input
        .to_lowercase()
        .chars()
        .filter(|c| *c != '.' && *c != '-' && *c != '_' && *c != ' ')
        .collect();

    match key.as_str() {
        "ollama" => "ollama",
        "openai" => "openai",
        "openaicompatible" => "openai-compatible",
        "lmstudio" => "lmstudio",
        "jan" => "jan",
        "localai" => "localai",
        "vllm" => "vllm",
        "sglang" => "sglang",
        "llamacpp" => "llama.cpp",
        "mlxlm" => "mlx-lm",
        "dockermodelrunner" | "dmr" | "modelrunner" => "docker-model-runner",
        _ => return input.to_string(),
    }
    .to_string()
}

/// Validate that a provider name is supported. Returns an error message if not.
pub fn validate_provider(provider: &str) -> Result<(), String> {
    if PROVIDERS.contains(&provider) {
        Ok(())
    } else {
        Err(format!(
            "Unknown provider: {provider}. Supported: {}",
            PROVIDERS.join(", ")
        ))
    }
}

/// Default host for a given provider.
pub fn default_host(provider: &str) -> Option<&'static str> {
    match provider {
        "ollama" => Some("http://127.0.0.1:11434"),
        "openai" => Some("https://api.openai.com/v1"),
        "lmstudio" => Some("http://127.0.0.1:1234/v1"),
        "jan" => Some("http://127.0.0.1:1337/v1"),
        "localai" => Some("http://127.0.0.1:8080/v1"),
        "vllm" => Some("http://127.0.0.1:8000/v1"),
        "docker-model-runner" => Some("http://127.0.0.1:12434/engines/v1"),
        // These providers have no default host — must be specified explicitly:
        // "llama.cpp", "sglang", "mlx-lm", "openai-compatible"
        _ => None,
    }
}

/// Transport type for a provider.
pub fn transport_type(provider: &str) -> &'static str {
    match provider {
        "ollama" => "ollama",
        _ => "openai",
    }
}

/// Resolve config from file + env + CLI overrides.
/// Returns Err with a message listing any missing required fields.
pub fn resolve(
    file: &ConfigFile,
    cli_provider: Option<&str>,
    cli_model: Option<&str>,
    cli_host: Option<&str>,
    cli_api_key: Option<&str>,
    cli_timeout_ms: Option<u64>,
    cli_thinking: Option<bool>,
) -> Result<ResolvedConfig, String> {
    let provider = cli_provider
        .map(String::from)
        .or_else(|| env::var("TLDR_PROVIDER").ok())
        .or_else(|| file.provider.clone())
        .unwrap_or_else(|| "ollama".into());
    let provider = normalize_provider(&provider);

    let model = cli_model
        .map(String::from)
        .or_else(|| env::var("TLDR_MODEL").ok())
        .or_else(|| file.model.clone());

    let host = cli_host
        .map(String::from)
        .or_else(|| env::var("TLDR_HOST").ok())
        .or_else(|| file.host.clone())
        .or_else(|| default_host(&provider).map(String::from));

    let api_key = cli_api_key
        .map(String::from)
        .or_else(|| env::var("TLDR_API_KEY").ok())
        .or_else(|| file.api_key.clone());

    let timeout_ms = cli_timeout_ms
        .or_else(|| {
            env::var("TLDR_TIMEOUT_MS")
                .ok()
                .and_then(|v| v.parse().ok())
        })
        .or(file.timeout_ms)
        .unwrap_or(90000);

    let thinking = cli_thinking
        .or_else(|| {
            env::var("TLDR_THINKING")
                .ok()
                .and_then(|v| v.parse().ok())
        })
        .or(file.thinking)
        .unwrap_or(true);

    let num_predict = env::var("TLDR_NUM_PREDICT")
        .ok()
        .and_then(|v| v.parse().ok())
        .or(file.num_predict)
        .unwrap_or(4096);

    let num_ctx = env::var("TLDR_NUM_CTX")
        .ok()
        .and_then(|v| v.parse().ok())
        .or(file.num_ctx)
        .unwrap_or(131072);

    let max_input_bytes = env::var("TLDR_MAX_INPUT_BYTES")
        .ok()
        .and_then(|v| v.parse().ok())
        .or(file.max_input_bytes)
        .unwrap_or(819_200);

    let dedup = env::var("TLDR_DEDUP")
        .ok()
        .and_then(|v| v.parse().ok())
        .or(file.dedup)
        .unwrap_or(true);

    let dedup_threshold_bytes = env::var("TLDR_DEDUP_THRESHOLD_BYTES")
        .ok()
        .and_then(|v| v.parse().ok())
        .or(file.dedup_threshold_bytes)
        .unwrap_or(51_200); // 50KB

    let dedup_threshold_pct = env::var("TLDR_DEDUP_THRESHOLD_PCT")
        .ok()
        .and_then(|v| v.parse().ok())
        .or(file.dedup_threshold_pct)
        .unwrap_or(1.0);

    // Validate required fields
    let mut missing = Vec::new();
    if model.is_none() {
        missing.push("model");
    }
    if host.is_none() {
        missing.push("host");
    }
    if !missing.is_empty() {
        let path = config_path();
        return Err(format!(
            "missing required config: {}. Set via:\n  tldr config {} <value>\nor edit {}",
            missing.join(", "),
            missing[0],
            path.display()
        ));
    }

    Ok(ResolvedConfig {
        provider,
        model: model.unwrap(),
        host: host.unwrap(),
        api_key,
        timeout_ms,
        thinking,
        num_predict,
        num_ctx,
        max_input_bytes,
        dedup,
        dedup_threshold_bytes,
        dedup_threshold_pct,
    })
}

/// CLI key names mapped to config file field access.
const KEYS: &[&str] = &[
    "provider",
    "model",
    "host",
    "api-key",
    "timeout-ms",
    "thinking",
    "num-predict",
    "num-ctx",
    "max-input-bytes",
    "dedup",
    "dedup-threshold-bytes",
    "dedup-threshold-pct",
];

pub fn show_all(cfg: &ConfigFile) {
    let provider = cfg.provider.as_deref().unwrap_or("ollama");
    let provider = normalize_provider(provider);
    let host = cfg
        .host
        .as_deref()
        .or_else(|| default_host(&provider))
        .unwrap_or("(not set)");
    println!("provider = {}", provider);
    println!("model = {}", cfg.model.as_deref().unwrap_or("(not set)"));
    println!("host = {}", host);
    println!(
        "api-key = {}",
        cfg.api_key.as_deref().unwrap_or("(not set)")
    );
    println!("timeout-ms = {}", cfg.timeout_ms.unwrap_or(90000));
    println!("thinking = {}", cfg.thinking.unwrap_or(true));
    println!("num-predict = {}", cfg.num_predict.unwrap_or(4096));
    println!("num-ctx = {}", cfg.num_ctx.unwrap_or(131072));
    println!("max-input-bytes = {}", cfg.max_input_bytes.unwrap_or(819_200));
    println!("dedup = {}", cfg.dedup.unwrap_or(true));
    println!("dedup-threshold-bytes = {}", cfg.dedup_threshold_bytes.unwrap_or(51_200));
    println!("dedup-threshold-pct = {}", cfg.dedup_threshold_pct.unwrap_or(1.0));
    println!("\nConfig file: {}", config_path().display());
}

pub fn get_value(cfg: &ConfigFile, key: &str) -> Result<(), String> {
    let provider = cfg.provider.as_deref().unwrap_or("ollama");
    let provider = normalize_provider(provider);
    let host = cfg
        .host
        .as_deref()
        .or_else(|| default_host(&provider))
        .unwrap_or("");
    match key {
        "provider" => println!("{}", provider),
        "model" => println!("{}", cfg.model.as_deref().unwrap_or("")),
        "host" => println!("{}", host),
        "api-key" => println!("{}", cfg.api_key.as_deref().unwrap_or("")),
        "timeout-ms" => println!("{}", cfg.timeout_ms.unwrap_or(90000)),
        "thinking" => println!("{}", cfg.thinking.unwrap_or(true)),
        "num-predict" => println!("{}", cfg.num_predict.unwrap_or(4096)),
        "num-ctx" => println!("{}", cfg.num_ctx.unwrap_or(131072)),
        "max-input-bytes" => println!("{}", cfg.max_input_bytes.unwrap_or(819_200)),
        "dedup" => println!("{}", cfg.dedup.unwrap_or(true)),
        "dedup-threshold-bytes" => println!("{}", cfg.dedup_threshold_bytes.unwrap_or(51_200)),
        "dedup-threshold-pct" => println!("{}", cfg.dedup_threshold_pct.unwrap_or(1.0)),
        _ => return Err(format!("Unknown key: {key}. Valid keys: {}", KEYS.join(", "))),
    }
    Ok(())
}

pub fn set_value(cfg: &mut ConfigFile, key: &str, value: &str) -> Result<(), String> {
    match key {
        "provider" => cfg.provider = Some(value.to_string()),
        "model" => cfg.model = Some(value.to_string()),
        "host" => cfg.host = Some(value.to_string()),
        "api-key" => cfg.api_key = Some(value.to_string()),
        "timeout-ms" => {
            cfg.timeout_ms = Some(
                value
                    .parse()
                    .map_err(|_| format!("Invalid number: {value}"))?,
            );
        }
        "thinking" => {
            cfg.thinking = Some(
                value
                    .parse()
                    .map_err(|_| format!("Invalid bool: {value}"))?,
            );
        }
        "num-predict" => {
            cfg.num_predict = Some(
                value
                    .parse()
                    .map_err(|_| format!("Invalid number: {value}"))?,
            );
        }
        "num-ctx" => {
            cfg.num_ctx = Some(
                value
                    .parse()
                    .map_err(|_| format!("Invalid number: {value}"))?,
            );
        }
        "max-input-bytes" => {
            cfg.max_input_bytes = Some(
                value
                    .parse()
                    .map_err(|_| format!("Invalid number: {value}"))?,
            );
        }
        "dedup" => {
            cfg.dedup = Some(
                value
                    .parse()
                    .map_err(|_| format!("Invalid bool: {value}"))?,
            );
        }
        "dedup-threshold-bytes" => {
            cfg.dedup_threshold_bytes = Some(
                value
                    .parse()
                    .map_err(|_| format!("Invalid number: {value}"))?,
            );
        }
        "dedup-threshold-pct" => {
            cfg.dedup_threshold_pct = Some(
                value
                    .parse()
                    .map_err(|_| format!("Invalid number: {value}"))?,
            );
        }
        _ => return Err(format!("Unknown key: {key}. Valid keys: {}", KEYS.join(", "))),
    }
    save_config_file(cfg).map_err(|e| format!("Failed to save config: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_roundtrip() {
        let cfg = ConfigFile {
            provider: Some("openai".into()),
            model: Some("gpt-4".into()),
            host: Some("http://localhost:1234".into()),
            api_key: Some("sk-test".into()),
            timeout_ms: Some(30000),
            thinking: Some(true),
            num_predict: Some(8192),
            num_ctx: Some(131072),
            max_input_bytes: Some(819_200),
            dedup: Some(true),
            dedup_threshold_bytes: Some(51_200),
            dedup_threshold_pct: Some(1.0),
        };
        let json = serde_json::to_string(&cfg).unwrap();
        let parsed: ConfigFile = serde_json::from_str(&json).unwrap();
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn test_config_roundtrip_empty() {
        let cfg = ConfigFile::default();
        let json = serde_json::to_string(&cfg).unwrap();
        assert_eq!(json, "{}");
        let parsed: ConfigFile = serde_json::from_str(&json).unwrap();
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn test_config_camel_case_keys() {
        let cfg = ConfigFile {
            api_key: Some("test".into()),
            timeout_ms: Some(5000),
            ..Default::default()
        };
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(json.contains("apiKey"));
        assert!(json.contains("timeoutMs"));
        assert!(!json.contains("api_key"));
        assert!(!json.contains("timeout_ms"));
    }

    #[test]
    fn test_resolve_defaults() {
        // Empty config has no model set, so resolve should error
        let cfg = ConfigFile::default();
        let err = resolve(&cfg, None, None, None, None, None, None).unwrap_err();
        assert!(err.contains("model"), "error should mention missing model: {err}");
    }

    #[test]
    fn test_resolve_cli_overrides_file() {
        let cfg = ConfigFile {
            provider: Some("ollama".into()),
            model: Some("llama3".into()),
            ..Default::default()
        };
        let resolved = resolve(
            &cfg,
            Some("openai"),
            Some("gpt-4"),
            Some("http://example.com"),
            Some("key123"),
            Some(5000),
            Some(true),
        )
        .unwrap();
        assert_eq!(resolved.provider, "openai");
        assert_eq!(resolved.model, "gpt-4");
        assert_eq!(resolved.host, "http://example.com");
        assert_eq!(resolved.api_key.as_deref(), Some("key123"));
        assert_eq!(resolved.timeout_ms, 5000);
        assert!(resolved.thinking);
    }

    #[test]
    fn test_resolve_file_values_used() {
        let cfg = ConfigFile {
            provider: Some("lmstudio".into()),
            model: Some("custom-model".into()),
            host: Some("http://myhost:9999".into()),
            api_key: Some("filekey".into()),
            timeout_ms: Some(15000),
            thinking: Some(true),
            num_predict: Some(16384),
            num_ctx: Some(65536),
            max_input_bytes: Some(400_000),
            dedup: Some(false),
            dedup_threshold_bytes: Some(100_000),
            dedup_threshold_pct: Some(2.0),
        };
        let resolved = resolve(&cfg, None, None, None, None, None, None).unwrap();
        assert_eq!(resolved.provider, "lmstudio");
        assert_eq!(resolved.model, "custom-model");
        assert_eq!(resolved.host, "http://myhost:9999");
        assert_eq!(resolved.api_key.as_deref(), Some("filekey"));
        assert_eq!(resolved.timeout_ms, 15000);
        assert!(resolved.thinking);
    }

    #[test]
    fn test_default_hosts() {
        assert_eq!(default_host("ollama"), Some("http://127.0.0.1:11434"));
        assert_eq!(default_host("openai"), Some("https://api.openai.com/v1"));
        assert_eq!(default_host("lmstudio"), Some("http://127.0.0.1:1234/v1"));
        assert_eq!(default_host("jan"), Some("http://127.0.0.1:1337/v1"));
        assert_eq!(default_host("localai"), Some("http://127.0.0.1:8080/v1"));
        assert_eq!(default_host("vllm"), Some("http://127.0.0.1:8000/v1"));
        assert_eq!(
            default_host("docker-model-runner"),
            Some("http://127.0.0.1:12434/engines/v1")
        );
        assert_eq!(default_host("unknown"), None);
    }

    #[test]
    fn test_transport_type() {
        assert_eq!(transport_type("ollama"), "ollama");
        assert_eq!(transport_type("openai"), "openai");
        assert_eq!(transport_type("lmstudio"), "openai");
        assert_eq!(transport_type("jan"), "openai");
        assert_eq!(transport_type("anything"), "openai");
    }

    #[test]
    fn test_get_value_valid_keys() {
        let cfg = ConfigFile::default();
        assert!(get_value(&cfg, "provider").is_ok());
        assert!(get_value(&cfg, "model").is_ok());
        assert!(get_value(&cfg, "host").is_ok());
        assert!(get_value(&cfg, "api-key").is_ok());
        assert!(get_value(&cfg, "timeout-ms").is_ok());
        assert!(get_value(&cfg, "thinking").is_ok());
    }

    #[test]
    fn test_get_value_invalid_key() {
        let cfg = ConfigFile::default();
        let err = get_value(&cfg, "nonexistent").unwrap_err();
        assert!(err.contains("Unknown key"));
        assert!(err.contains("nonexistent"));
    }

    #[test]
    fn test_set_value_invalid_key() {
        let mut cfg = ConfigFile::default();
        let err = set_value(&mut cfg, "nonexistent", "value").unwrap_err();
        assert!(err.contains("Unknown key"));
    }

    #[test]
    fn test_set_value_invalid_number() {
        let mut cfg = ConfigFile::default();
        let err = set_value(&mut cfg, "timeout-ms", "abc").unwrap_err();
        assert!(err.contains("Invalid number"));
    }

    #[test]
    fn test_set_value_invalid_bool() {
        let mut cfg = ConfigFile::default();
        let err = set_value(&mut cfg, "thinking", "maybe").unwrap_err();
        assert!(err.contains("Invalid bool"));
    }

    #[test]
    fn test_home_dir_returns_some() {
        assert!(home_dir().is_some());
    }

    // -- Provider normalization tests --

    #[test]
    fn test_normalize_provider_canonical_names() {
        assert_eq!(normalize_provider("ollama"), "ollama");
        assert_eq!(normalize_provider("openai"), "openai");
        assert_eq!(normalize_provider("lmstudio"), "lmstudio");
        assert_eq!(normalize_provider("jan"), "jan");
        assert_eq!(normalize_provider("localai"), "localai");
        assert_eq!(normalize_provider("vllm"), "vllm");
        assert_eq!(normalize_provider("sglang"), "sglang");
        assert_eq!(normalize_provider("llama.cpp"), "llama.cpp");
        assert_eq!(normalize_provider("mlx-lm"), "mlx-lm");
        assert_eq!(normalize_provider("docker-model-runner"), "docker-model-runner");
        assert_eq!(normalize_provider("openai-compatible"), "openai-compatible");
    }

    #[test]
    fn test_normalize_provider_aliases() {
        // llama.cpp aliases
        assert_eq!(normalize_provider("llamacpp"), "llama.cpp");
        assert_eq!(normalize_provider("llama_cpp"), "llama.cpp");
        assert_eq!(normalize_provider("LLAMA.CPP"), "llama.cpp");
        assert_eq!(normalize_provider("Llama.Cpp"), "llama.cpp");
        assert_eq!(normalize_provider("llama-cpp"), "llama.cpp");

        // docker-model-runner aliases
        assert_eq!(normalize_provider("dmr"), "docker-model-runner");
        assert_eq!(normalize_provider("DMR"), "docker-model-runner");
        assert_eq!(normalize_provider("modelrunner"), "docker-model-runner");
        assert_eq!(normalize_provider("model-runner"), "docker-model-runner");
        assert_eq!(normalize_provider("dockermodelrunner"), "docker-model-runner");

        // mlx-lm aliases
        assert_eq!(normalize_provider("mlxlm"), "mlx-lm");
        assert_eq!(normalize_provider("mlx_lm"), "mlx-lm");
        assert_eq!(normalize_provider("MLX-LM"), "mlx-lm");

        // openai-compatible aliases
        assert_eq!(normalize_provider("openaicompatible"), "openai-compatible");
        assert_eq!(normalize_provider("openai_compatible"), "openai-compatible");
        assert_eq!(normalize_provider("OpenAI-Compatible"), "openai-compatible");
    }

    #[test]
    fn test_normalize_provider_case_insensitive() {
        assert_eq!(normalize_provider("OLLAMA"), "ollama");
        assert_eq!(normalize_provider("Ollama"), "ollama");
        assert_eq!(normalize_provider("OPENAI"), "openai");
        assert_eq!(normalize_provider("LMStudio"), "lmstudio");
        assert_eq!(normalize_provider("VLLM"), "vllm");
    }

    #[test]
    fn test_normalize_provider_unknown_passthrough() {
        assert_eq!(normalize_provider("custom-thing"), "custom-thing");
        assert_eq!(normalize_provider("my_provider"), "my_provider");
    }

    // -- Provider validation tests --

    #[test]
    fn test_validate_provider_all_supported() {
        for p in PROVIDERS {
            assert!(validate_provider(p).is_ok(), "provider '{p}' should be valid");
        }
    }

    #[test]
    fn test_validate_provider_llamacpp() {
        assert!(validate_provider("llama.cpp").is_ok());
    }

    #[test]
    fn test_validate_provider_unknown() {
        let err = validate_provider("unknown-provider").unwrap_err();
        assert!(err.contains("Unknown provider"));
        assert!(err.contains("llama.cpp"));
    }

    // -- llama.cpp specific tests --

    #[test]
    fn test_llamacpp_no_default_host() {
        assert_eq!(default_host("llama.cpp"), None);
    }

    #[test]
    fn test_llamacpp_uses_openai_transport() {
        assert_eq!(transport_type("llama.cpp"), "openai");
    }

    #[test]
    fn test_resolve_llamacpp_alias() {
        let cfg = ConfigFile {
            provider: Some("llamacpp".into()),
            model: Some("my-model".into()),
            host: Some("http://127.0.0.1:8080/v1".into()),
            ..Default::default()
        };
        let resolved = resolve(&cfg, None, None, None, None, None, None).unwrap();
        assert_eq!(resolved.provider, "llama.cpp");
        assert_eq!(resolved.host, "http://127.0.0.1:8080/v1");
    }

    #[test]
    fn test_resolve_llamacpp_cli_override() {
        let cfg = ConfigFile::default();
        let resolved = resolve(
            &cfg,
            Some("llama.cpp"),
            Some("my-model"),
            Some("http://localhost:8080/v1"),
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(resolved.provider, "llama.cpp");
        assert_eq!(resolved.model, "my-model");
        assert_eq!(resolved.host, "http://localhost:8080/v1");
    }

    #[test]
    fn test_resolve_llamacpp_no_host_errors() {
        let cfg = ConfigFile {
            provider: Some("llama.cpp".into()),
            model: Some("my-model".into()),
            ..Default::default()
        };
        let err = resolve(&cfg, None, None, None, None, None, None).unwrap_err();
        // No default host for llama.cpp, so resolve should error about missing host
        assert!(err.contains("host"), "error should mention missing host: {err}");
    }

    #[test]
    fn test_resolve_normalizes_from_cli() {
        let cfg = ConfigFile::default();
        let resolved = resolve(
            &cfg,
            Some("LlamaCPP"),
            Some("my-model"),
            Some("http://localhost:8080"),
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(resolved.provider, "llama.cpp");
    }

    #[test]
    fn test_resolve_normalizes_from_file() {
        let cfg = ConfigFile {
            provider: Some("LLAMACPP".into()),
            model: Some("my-model".into()),
            host: Some("http://localhost:8080".into()),
            ..Default::default()
        };
        let resolved = resolve(&cfg, None, None, None, None, None, None).unwrap();
        assert_eq!(resolved.provider, "llama.cpp");
    }

    #[test]
    fn test_sglang_no_default_host() {
        assert_eq!(default_host("sglang"), None);
    }

    #[test]
    fn test_mlxlm_no_default_host() {
        assert_eq!(default_host("mlx-lm"), None);
    }

    #[test]
    fn test_openai_compatible_no_default_host() {
        assert_eq!(default_host("openai-compatible"), None);
    }

    #[test]
    fn test_resolve_missing_model_errors() {
        let cfg = ConfigFile::default();
        let err = resolve(&cfg, None, None, None, None, None, None).unwrap_err();
        assert!(err.contains("model"), "error should mention missing model: {err}");
    }

    #[test]
    fn test_resolve_missing_host_errors() {
        // llama.cpp has no default host, so with model but no host it should error
        let cfg = ConfigFile {
            provider: Some("llama.cpp".into()),
            model: Some("my-model".into()),
            ..Default::default()
        };
        let err = resolve(&cfg, None, None, None, None, None, None).unwrap_err();
        assert!(err.contains("host"), "error should mention missing host: {err}");
    }

    #[test]
    fn test_resolve_with_config_succeeds() {
        // ollama has a default host, so just setting model should be enough
        let cfg = ConfigFile {
            model: Some("gemma4:31b".into()),
            ..Default::default()
        };
        let resolved = resolve(&cfg, None, None, None, None, None, None).unwrap();
        assert_eq!(resolved.provider, "ollama");
        assert_eq!(resolved.model, "gemma4:31b");
        assert_eq!(resolved.host, "http://127.0.0.1:11434");
        assert!(resolved.api_key.is_none());
        assert_eq!(resolved.timeout_ms, 90000);
        assert!(resolved.thinking);
    }
}
