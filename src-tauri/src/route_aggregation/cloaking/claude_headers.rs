//! Claude Code request header injection.
//! Reference: CLIProxyAPI applyClaudeHeaders function.

use axum::http::{HeaderMap, HeaderName, HeaderValue};

use super::device_profile;

/// Inject Claude Code client headers into the request.
///
/// This simulates a real Claude Code CLI request by injecting:
/// - User-Agent: claude-cli/<version> (external, cli)
/// - Anthropic-Beta: claude-code-20250219,...
/// - Anthropic-Version: 2023-06-01
/// - X-App: cli
/// - X-Stainless-* SDK headers
/// - X-Claude-Code-Session-Id
/// - X-Client-Request-Id
pub fn inject_claude_headers(headers: &mut HeaderMap, version: &str, session_id: &str) {
    let profile = device_profile::get_stable_profile(version);
    // Anthropic-Beta
    set_header(
        headers,
        "anthropic-beta",
        "claude-code-20250219,interleaved-thinking-2025-05-14,redact-thinking-2026-02-12,context-management-2025-06-27,prompt-caching-scope-2026-01-05",
    );

    // Anthropic-Version
    set_header(headers, "anthropic-version", "2023-06-01");
    set_header(headers, "anthropic-dangerous-direct-browser-access", "true");

    // X-App
    set_header(headers, "x-app", "cli");

    // Stainless SDK headers
    set_header(headers, "x-stainless-retry-count", "0");
    set_header(headers, "x-stainless-runtime", "node");
    set_header(headers, "x-stainless-lang", "js");
    set_header(headers, "x-stainless-timeout", "600");
    set_header(
        headers,
        "x-stainless-package-version",
        &profile.package_version,
    );
    set_header(
        headers,
        "x-stainless-runtime-version",
        &profile.runtime_version,
    );
    set_header(headers, "x-stainless-os", &profile.os);
    set_header(headers, "x-stainless-arch", &profile.arch);

    // Claude Code session ID
    set_header(headers, "x-claude-code-session-id", session_id);

    // Client request ID (new UUID per request)
    let request_id = uuid::Uuid::new_v4().to_string();
    set_header(headers, "x-client-request-id", &request_id);

    // User-Agent
    set_header(headers, "user-agent", &profile.user_agent);
}

pub fn apply_request_betas(
    headers: &mut HeaderMap,
    body: &serde_json::Value,
    client_headers: &HeaderMap,
    count_tokens: bool,
) {
    let mut betas: Vec<String> = if count_tokens {
        vec!["token-counting-2024-11-01".into()]
    } else {
        headers["anthropic-beta"]
            .to_str()
            .unwrap_or_default()
            .split(',')
            .map(str::to_string)
            .collect()
    };
    if body["thinking"].get("display").is_some() {
        betas.retain(|beta| beta != "redact-thinking-2026-02-12");
    }
    if !count_tokens {
        for (enabled, beta) in [
            (
                body["messages"].as_array().is_some_and(|messages| {
                    messages.iter().any(|message| message["role"] == "system")
                }),
                "mid-conversation-system-2026-04-07",
            ),
            (
                body["tools"].as_array().is_some_and(|tools| {
                    tools.iter().any(|tool| {
                        tool["type"]
                            .as_str()
                            .is_some_and(|kind| kind.starts_with("advisor"))
                    })
                }),
                "advisor-tool-2026-03-01",
            ),
            (true, "tool-provenance-2026-10-26"),
            (true, "thinking-token-count-2026-05-13"),
            (
                body["output_config"].get("effort").is_some(),
                "effort-2025-11-24",
            ),
            (
                body["output_config"].get("format").is_some(),
                "structured-outputs-2025-12-15",
            ),
            (
                body["thinking"].get("block_binding").is_some(),
                "thinking-binding-controls-2026-08-01",
            ),
            (
                body["thinking"]["type"]
                    .as_str()
                    .is_none_or(|kind| !kind.trim().eq_ignore_ascii_case("disabled"))
                    && body["thinking"]["display"]
                        .as_str()
                        .is_some_and(|display| display.trim().eq_ignore_ascii_case("updates")),
                "thinking-display-updates-2026-08-18",
            ),
            (body["speed"] == "fast", "fast-mode-2026-02-01"),
        ] {
            if enabled {
                betas.push(beta.into());
            }
        }
        if has_long_cache_ttl(body) {
            betas.push("extended-cache-ttl-2025-04-11".into());
        }
    }
    for value in client_headers.get_all("anthropic-beta") {
        if let Ok(value) = value.to_str() {
            for beta in value
                .split(',')
                .map(str::trim)
                .filter(|beta| !beta.is_empty())
            {
                if !betas.iter().any(|existing| existing == beta) {
                    betas.push(beta.to_string());
                }
            }
        }
    }
    set_header(headers, "anthropic-beta", &betas.join(","));
}

fn has_long_cache_ttl(value: &serde_json::Value) -> bool {
    let valid = |block: &serde_json::Value| {
        block["cache_control"]["type"] == "ephemeral" && block["cache_control"]["ttl"] == "1h"
    };
    ["system", "tools"].iter().any(|key| {
        value[*key]
            .as_array()
            .is_some_and(|blocks| blocks.iter().any(valid))
    }) || value["messages"].as_array().is_some_and(|messages| {
        messages.iter().any(|message| {
            message["content"]
                .as_array()
                .is_some_and(|blocks| blocks.iter().any(valid))
        })
    })
}

fn set_header(headers: &mut HeaderMap, name: &str, value: &str) {
    if let (Ok(n), Ok(v)) = (
        HeaderName::from_bytes(name.as_bytes()),
        HeaderValue::from_bytes(value.as_bytes()),
    ) {
        headers.insert(n, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_betas_follow_body_features_and_preserve_caller_extensions() {
        let mut headers = HeaderMap::new();
        inject_claude_headers(&mut headers, "2.1.321", "session");
        let mut caller = HeaderMap::new();
        caller.insert(
            "anthropic-beta",
            HeaderValue::from_static("future-feature,tool-provenance-2026-10-26"),
        );
        let body = serde_json::json!({"thinking": {"display": "summarized"}, "output_config": {"effort": "high"}, "system": [{"cache_control": {"type": "ephemeral", "ttl": "1h"}}]});
        apply_request_betas(&mut headers, &body, &caller, false);
        let betas = headers["anthropic-beta"].to_str().unwrap();
        assert!(!betas.contains("redact-thinking"));
        assert!(betas.contains("effort-2025-11-24"));
        assert!(betas.contains("extended-cache-ttl-2025-04-11"));
        assert!(betas.contains("future-feature"));
        assert_eq!(betas.matches("tool-provenance-2026-10-26").count(), 1);
    }

    #[test]
    fn display_updates_beta_matches_display_and_thinking_state() {
        for (display, kind, expected) in [
            ("updates", "adaptive", true),
            (" UPDATES ", "enabled", true),
            ("summarized", "adaptive", false),
            ("omitted", "adaptive", false),
            ("updates", "disabled", false),
            ("summarized", "disabled", false),
        ] {
            let mut headers = HeaderMap::new();
            inject_claude_headers(&mut headers, "2.1.321", "session");
            let body = serde_json::json!({"thinking": {"type": kind, "display": display}});
            apply_request_betas(&mut headers, &body, &HeaderMap::new(), false);
            assert_eq!(
                headers["anthropic-beta"]
                    .to_str()
                    .unwrap()
                    .contains("thinking-display-updates-2026-08-18"),
                expected,
                "{kind}/{display}"
            );
        }
    }
}
