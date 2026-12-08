//! RouteAggregationConfig — stored in config.json under the `routeAggregation` key.

use serde::{Deserialize, Serialize};

/// Route aggregation configuration (persisted in config.json).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteAggregationConfig {
    #[serde(default = "default_listen_address")]
    pub listen_address: String,
    #[serde(default = "default_listen_port")]
    pub listen_port: u16,
    #[serde(default = "default_true")]
    pub auto_failover: bool,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    #[serde(default = "default_stream_first_byte_timeout")]
    pub stream_first_byte_timeout: u64,
    #[serde(default = "default_stream_idle_timeout")]
    pub stream_idle_timeout: u64,
    #[serde(default = "default_non_stream_total_timeout")]
    pub non_stream_total_timeout: u64,
    #[serde(default)]
    pub cloaking_mode: super::CloakingMode,
    #[serde(
        default = "default_claude_code_version",
        deserialize_with = "deserialize_claude_code_version"
    )]
    pub claude_code_version: String,
    #[serde(default = "default_codex_version")]
    pub codex_version: String,
    /// Drop caller-provided system instructions instead of relocating them.
    #[serde(default)]
    pub claude_strict_mode: bool,
    /// Sensitive words to obfuscate in Claude system/message text.
    #[serde(default = "default_claude_sensitive_words")]
    pub claude_sensitive_words: Vec<String>,
    #[serde(default = "default_claude_cache_max_blocks")]
    pub claude_cache_max_blocks: u8,
    #[serde(default)]
    pub claude_context_management: bool,
    /// Endpoint API keys. The first key (index 0) is the primary key and can
    /// only be regenerated, never deleted; additional keys can be deleted.
    /// Empty list = no authentication required.
    #[serde(default)]
    pub api_keys: Vec<String>,
    /// Whether the proxy server should auto-start when the app launches.
    /// Kept in sync with the server's start/stop actions.
    #[serde(default)]
    pub auto_start: bool,
    /// 是否记录流式（SSE）响应的完整内容。默认关闭：流式响应体不会读入日志
    /// （读流会破坏背压与 SSE 事件边界）。开启后采用分流（tee）方式在转发
    /// 的同时后台收集，流结束后写入本地日志文件；详情弹窗按需读取。
    #[serde(default)]
    pub record_stream_bodies: bool,
}

fn default_listen_address() -> String {
    "127.0.0.1".to_string()
}

fn default_listen_port() -> u16 {
    16888
}

fn default_true() -> bool {
    true
}

fn default_max_retries() -> u32 {
    3
}

fn default_stream_first_byte_timeout() -> u64 {
    60
}

fn default_stream_idle_timeout() -> u64 {
    120
}

fn default_non_stream_total_timeout() -> u64 {
    600
}

fn default_claude_code_version() -> String {
    "2.1.321".to_string()
}

fn deserialize_claude_code_version<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let version = String::deserialize(deserializer)?;
    // 默认值曾随配置一起落盘，单改 serde default 不会更新存量配置。
    Ok(match version.as_str() {
        "2.1.63" | "2.1.258" => default_claude_code_version(),
        _ => version,
    })
}

fn default_codex_version() -> String {
    "0.154.0".to_string()
}

fn default_claude_sensitive_words() -> Vec<String> {
    [
        "proxy", "relay", "forward", "upstream", "octopus", "route", "aggregat",
    ]
    .into_iter()
    .map(str::to_string)
    .collect()
}

fn default_claude_cache_max_blocks() -> u8 {
    4
}

impl Default for RouteAggregationConfig {
    fn default() -> Self {
        Self {
            listen_address: default_listen_address(),
            listen_port: default_listen_port(),
            auto_failover: true,
            max_retries: 3,
            stream_first_byte_timeout: 60,
            stream_idle_timeout: 120,
            non_stream_total_timeout: 600,
            cloaking_mode: super::CloakingMode::Auto,
            claude_code_version: default_claude_code_version(),
            codex_version: default_codex_version(),
            claude_strict_mode: false,
            claude_sensitive_words: default_claude_sensitive_words(),
            claude_cache_max_blocks: default_claude_cache_max_blocks(),
            claude_context_management: true,
            api_keys: Vec::new(),
            auto_start: false,
            record_stream_bodies: false,
        }
    }
}

/// Generate a random endpoint API key: `sk-` + 48 hex chars.
pub fn generate_api_key() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 24]; // 24 bytes → 48 hex chars
    rand::thread_rng().fill_bytes(&mut bytes);
    let hex: String = bytes.iter().map(|b| format!("{:02x}", b)).collect();
    format!("sk-{}", hex)
}

/// Load route aggregation config from config.json.
pub fn load_config() -> Result<super::RouteAggregationConfig, String> {
    let app_config = crate::config::load_app_config()?;
    Ok(app_config.route_aggregation)
}

/// Save route aggregation config to config.json.
pub fn save_config(config: &super::RouteAggregationConfig) -> Result<(), String> {
    let _guard = crate::provider_sync::lock()?;
    crate::db::mark_provider_sync(crate::provider_sync::ROUTE_ID, false)?;
    crate::config::save_route_aggregation_config(config)
}

/// Normalize + validate config before write.
pub fn normalize_config(
    mut config: super::RouteAggregationConfig,
) -> Result<super::RouteAggregationConfig, String> {
    config.listen_address = config.listen_address.trim().to_string();
    if config.listen_address.is_empty() {
        config.listen_address = default_listen_address();
    }
    if config.listen_port == 0 {
        config.listen_port = default_listen_port();
    }
    if config.max_retries > 10 {
        config.max_retries = 10;
    }
    Ok(config)
}

#[cfg(test)]
mod fingerprint_tests {
    use super::RouteAggregationConfig;
    use crate::route_aggregation::cloaking::{claude_billing, claude_headers};
    use axum::http::HeaderMap;

    #[test]
    fn saved_defaults_upgrade_to_one_consistent_fingerprint() {
        for saved in ["2.1.63", "2.1.258", "2.1.321"] {
            let config: RouteAggregationConfig =
                serde_json::from_value(serde_json::json!({"claudeCodeVersion": saved})).unwrap();
            assert_eq!(config.claude_code_version, "2.1.321");
            let mut headers = HeaderMap::new();
            claude_headers::inject_claude_headers(
                &mut headers,
                &config.claude_code_version,
                "session",
            );
            assert_eq!(headers["user-agent"], "claude-cli/2.1.321 (external, cli)");
            assert_eq!(headers["x-stainless-package-version"], "0.128.0");
            assert_eq!(headers["x-stainless-runtime-version"], "v26.12.1");
            assert!(
                claude_billing::generate_billing_header(&config.claude_code_version, "hello")
                    .starts_with("cc_version=2.1.321.")
            );
        }
    }

    #[test]
    fn custom_version_survives_saved_config_round_trip() {
        for version in ["2.1.237", "2.1.353"] {
            let config: RouteAggregationConfig =
                serde_json::from_value(serde_json::json!({"claudeCodeVersion": version})).unwrap();
            assert_eq!(config.claude_code_version, version);
            let saved = serde_json::to_value(config).unwrap();
            assert_eq!(saved["claudeCodeVersion"], version);
        }
    }
}
