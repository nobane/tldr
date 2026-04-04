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
}

/// Cross-platform config file path.
///
/// - Windows + APPDATA: `{APPDATA}\distill\config.json`
/// - Windows + LOCALAPPDATA: `{LOCALAPPDATA}\distill\config.json`
/// - Windows + USERPROFILE: `{USERPROFILE}\AppData\Roaming\distill\config.json`
/// - Unix + XDG: `{XDG_CONFIG_HOME}/distill/config.json`
/// - Unix: `{HOME}/.config/distill/config.json`
pub fn config_path() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("distill").join("config.json");
        }
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("distill").join("config.json");
        }
        if let Some(profile) = env::var_os("USERPROFILE") {
            return PathBuf::from(profile)
                .join("AppData")
                .join("Roaming")
                .join("distill")
                .join("config.json");
        }
        // Last resort
        PathBuf::from(".distill").join("config.json")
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
        base.join("distill").join("config.json")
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
pub fn resolve(
    file: &ConfigFile,
    cli_provider: Option<&str>,
    cli_model: Option<&str>,
    cli_host: Option<&str>,
    cli_api_key: Option<&str>,
    cli_timeout_ms: Option<u64>,
    cli_thinking: Option<bool>,
) -> ResolvedConfig {
    let provider = cli_provider
        .map(String::from)
        .or_else(|| env::var("DISTILL_PROVIDER").ok())
        .or_else(|| file.provider.clone())
        .unwrap_or_else(|| "ollama".into());

    let model = cli_model
        .map(String::from)
        .or_else(|| env::var("DISTILL_MODEL").ok())
        .or_else(|| file.model.clone())
        .unwrap_or_else(|| "gemma4:31b".into());

    let host = cli_host
        .map(String::from)
        .or_else(|| env::var("DISTILL_HOST").ok())
        .or_else(|| file.host.clone())
        .or_else(|| default_host(&provider).map(String::from))
        .unwrap_or_default();

    let api_key = cli_api_key
        .map(String::from)
        .or_else(|| env::var("DISTILL_API_KEY").ok())
        .or_else(|| file.api_key.clone());

    let timeout_ms = cli_timeout_ms
        .or_else(|| {
            env::var("DISTILL_TIMEOUT_MS")
                .ok()
                .and_then(|v| v.parse().ok())
        })
        .or(file.timeout_ms)
        .unwrap_or(90000);

    let thinking = cli_thinking
        .or_else(|| {
            env::var("DISTILL_THINKING")
                .ok()
                .and_then(|v| v.parse().ok())
        })
        .or(file.thinking)
        .unwrap_or(false);

    ResolvedConfig {
        provider,
        model,
        host,
        api_key,
        timeout_ms,
        thinking,
    }
}

/// CLI key names mapped to config file field access.
const KEYS: &[&str] = &[
    "provider",
    "model",
    "host",
    "api-key",
    "timeout-ms",
    "thinking",
];

pub fn show_all(cfg: &ConfigFile) {
    let resolved = resolve(cfg, None, None, None, None, None, None);
    println!("provider = {}", resolved.provider);
    println!("model = {}", resolved.model);
    println!("host = {}", resolved.host);
    println!(
        "api-key = {}",
        resolved.api_key.as_deref().unwrap_or("(not set)")
    );
    println!("timeout-ms = {}", resolved.timeout_ms);
    println!("thinking = {}", resolved.thinking);
    println!("\nConfig file: {}", config_path().display());
}

pub fn get_value(cfg: &ConfigFile, key: &str) -> Result<(), String> {
    let resolved = resolve(cfg, None, None, None, None, None, None);
    match key {
        "provider" => println!("{}", resolved.provider),
        "model" => println!("{}", resolved.model),
        "host" => println!("{}", resolved.host),
        "api-key" => println!("{}", resolved.api_key.as_deref().unwrap_or("")),
        "timeout-ms" => println!("{}", resolved.timeout_ms),
        "thinking" => println!("{}", resolved.thinking),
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
        let cfg = ConfigFile::default();
        let resolved = resolve(&cfg, None, None, None, None, None, None);
        assert_eq!(resolved.provider, "ollama");
        assert_eq!(resolved.model, "gemma4:31b");
        assert_eq!(resolved.host, "http://127.0.0.1:11434");
        assert!(resolved.api_key.is_none());
        assert_eq!(resolved.timeout_ms, 90000);
        assert!(!resolved.thinking);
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
        );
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
        };
        let resolved = resolve(&cfg, None, None, None, None, None, None);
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
}
