//! Claude prompt-cache breakpoint placement and normalization.

use serde_json::Value;

/// 有效 cache_control：存在、非 null、是对象且 `type == "ephemeral"`。
/// 对齐上游 CLIProxyAPI `isValidClaudeCacheControl`（be8c35f：忽略无效与 null 条目）。
fn is_valid_cache_control(block: &Value) -> bool {
    matches!(
        block.get("cache_control"),
        Some(Value::Object(obj))
            if obj.get("type").and_then(Value::as_str) == Some("ephemeral")
    )
}
fn set_ephemeral(block: &mut Value) {
    if block.is_object() && !is_valid_cache_control(block) {
        block["cache_control"] = serde_json::json!({"type": "ephemeral"});
    }
}

fn visit_blocks_mut(body: &mut Value, mut visit: impl FnMut(&mut Value)) {
    if let Some(blocks) = body.get_mut("tools").and_then(Value::as_array_mut) {
        for block in blocks {
            visit(block);
        }
    }
    if let Some(blocks) = body.get_mut("system").and_then(Value::as_array_mut) {
        for block in blocks {
            visit(block);
        }
    }
    if let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut) {
        for message in messages {
            if let Some(blocks) = message.get_mut("content").and_then(Value::as_array_mut) {
                for block in blocks {
                    visit(block);
                }
            }
        }
    }
}

pub fn count_cache_controls(body: &Value) -> usize {
    let mut copy = body.clone();
    let mut count = 0;
    visit_blocks_mut(&mut copy, |block| {
        if is_valid_cache_control(block) {
            count += 1
        }
    });
    count
}

pub fn ensure_cache_control(body: &mut Value) {
    let materialized_in_messages = materialize_top_level(body);
    let has_system = content_target(body.get_mut("system"), true).is_some();
    if !has_system {
        if let Some(tools) = body.get_mut("tools").and_then(Value::as_array_mut) {
            if !tools.iter().any(is_valid_cache_control) {
                if let Some(tool) = tools.iter_mut().rev().find(|tool| {
                    tool.is_object()
                        && tool.get("defer_loading").and_then(Value::as_bool) != Some(true)
                }) {
                    set_ephemeral(tool);
                }
            }
        }
    }
    if let Some(system) = body.get_mut("system") {
        let has_cache = system
            .as_array()
            .is_some_and(|blocks| blocks.iter().any(is_valid_cache_control));
        if !has_cache {
            if let Some(target) = content_target(Some(system), true) {
                set_ephemeral(target);
            }
        }
    }
    if !materialized_in_messages {
        if let Some(target) = message_target(body) {
            set_ephemeral(target);
        }
    }
}

fn content_target(content: Option<&mut Value>, system: bool) -> Option<&mut Value> {
    let content = content?;
    if let Value::String(text) = content {
        if text.trim().is_empty() {
            return None;
        }
        *content = serde_json::json!([{"type": "text", "text": text}]);
    }
    content.as_array_mut()?.iter_mut().rev().find(|block| {
        let kind = block.get("type").and_then(Value::as_str).unwrap_or("");
        if kind == "text" || (system && kind.is_empty()) {
            block
                .get("text")
                .and_then(Value::as_str)
                .is_some_and(|text| !text.trim().is_empty())
        } else {
            !system && !matches!(kind, "" | "thinking" | "redacted_thinking") && block.is_object()
        }
    })
}

fn message_content_is_cacheable(content: &Value) -> bool {
    match content {
        Value::String(text) => !text.trim().is_empty(),
        Value::Array(blocks) => {
            blocks
                .iter()
                .any(|block| match block.get("type").and_then(Value::as_str) {
                    Some("text") => block
                        .get("text")
                        .and_then(Value::as_str)
                        .is_some_and(|text| !text.trim().is_empty()),
                    Some("thinking" | "redacted_thinking") | None => false,
                    Some(_) => block.is_object(),
                })
        }
        _ => false,
    }
}

fn message_target_index(body: &Value) -> Option<usize> {
    let messages = body.get("messages")?.as_array()?;
    let eligible = messages.iter().rposition(|message| {
        if !matches!(
            message.get("role").and_then(Value::as_str),
            Some("user" | "assistant")
        ) {
            return false;
        }
        let content = &message["content"];
        if message["role"] == "assistant" {
            if let Some(last) = content.as_array().and_then(|blocks| {
                blocks.iter().rev().find(|block| {
                    !(block["type"] == "text"
                        && block["text"].as_str().unwrap_or("").trim().is_empty())
                })
            }) {
                if matches!(
                    last["type"].as_str(),
                    Some("thinking" | "redacted_thinking")
                ) {
                    return false;
                }
            }
        }
        message_content_is_cacheable(content)
    })?;
    let final_system = messages.last().is_some_and(|message| {
        message["role"] == "system"
            && message["content"]
                .as_str()
                .is_some_and(|text| !text.trim().is_empty())
    });
    Some(if final_system {
        messages.len() - 1
    } else {
        eligible
    })
}

fn message_target(body: &mut Value) -> Option<&mut Value> {
    let index = message_target_index(body)?;
    content_target(
        body.get_mut("messages")?.get_mut(index)?.get_mut("content"),
        false,
    )
}

fn materialize_top_level(body: &mut Value) -> bool {
    if !is_valid_cache_control(body) {
        return false;
    }
    let cache = body["cache_control"].clone();
    let in_messages = message_target_index(body).is_some();
    let target = if in_messages {
        message_target(body)
    } else if content_target(body.get_mut("system"), true).is_some() {
        content_target(body.get_mut("system"), true)
    } else {
        body.get_mut("tools")
            .and_then(Value::as_array_mut)
            .and_then(|tools| {
                tools
                    .iter_mut()
                    .rev()
                    .find(|tool| tool.is_object() && tool["defer_loading"] != true)
            })
    };
    if let Some(target) = target {
        if !is_valid_cache_control(target)
            || target["cache_control"]
                .as_object()
                .is_some_and(|cache| cache.len() == 1)
        {
            target["cache_control"] = cache;
        }
        body.as_object_mut().unwrap().remove("cache_control");
        return in_messages;
    }
    false
}

pub fn upgrade_ttl(body: &mut Value, ttl: &str) {
    if ttl.is_empty() {
        return;
    }
    visit_blocks_mut(body, |block| {
        if is_valid_cache_control(block) {
            if let Some(cache) = block.get_mut("cache_control") {
                if cache.get("ttl").is_none() {
                    cache["ttl"] = Value::String(ttl.to_string());
                }
            }
        }
    });
}

pub fn normalize_ttl_order(body: &mut Value) {
    let mut seen_short = false;
    visit_blocks_mut(body, |block| {
        if !is_valid_cache_control(block) {
            return;
        }
        let Some(cache) = block.get_mut("cache_control") else {
            return;
        };
        match cache.get("ttl").and_then(Value::as_str) {
            Some("1h") if seen_short => {
                cache.as_object_mut().unwrap().remove("ttl");
            }
            Some("1h") => {}
            _ => seen_short = true,
        }
    });
}

fn remove_cache_control(block: &mut Value) -> bool {
    block
        .as_object_mut()
        .and_then(|object| object.remove("cache_control"))
        .is_some()
}

pub fn enforce_limit(body: &mut Value, max_blocks: usize) {
    while count_cache_controls(body) > max_blocks {
        let mut removed = false;
        if let Some(blocks) = body.get_mut("system").and_then(Value::as_array_mut) {
            if let Some(last) = blocks.iter().rposition(is_valid_cache_control) {
                for (index, block) in blocks.iter_mut().enumerate() {
                    if index != last && is_valid_cache_control(block) {
                        removed = remove_cache_control(block);
                        if removed {
                            break;
                        }
                    }
                }
            }
        }
        if removed {
            continue;
        }
        if let Some(blocks) = body.get_mut("tools").and_then(Value::as_array_mut) {
            if let Some(last) = blocks.iter().rposition(is_valid_cache_control) {
                for (index, block) in blocks.iter_mut().enumerate() {
                    if index != last && is_valid_cache_control(block) {
                        removed = remove_cache_control(block);
                        if removed {
                            break;
                        }
                    }
                }
            }
        }
        if removed {
            continue;
        }
        if let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut) {
            for message in messages {
                if let Some(blocks) = message.get_mut("content").and_then(Value::as_array_mut) {
                    if let Some(block) = blocks
                        .iter_mut()
                        .find(|block| is_valid_cache_control(block))
                    {
                        removed = remove_cache_control(block);
                    }
                }
                if removed {
                    break;
                }
            }
        }
        if !removed {
            visit_blocks_mut(body, |block| {
                if !removed && is_valid_cache_control(block) {
                    removed = remove_cache_control(block);
                }
            });
            if !removed {
                break;
            }
        }
    }
}

pub fn normalize(body: &mut Value, max_blocks: usize, ttl: Option<&str>) {
    ensure_cache_control(body);
    enforce_limit(body, max_blocks);
    let mut index = 0;
    let mut last_long = None;
    visit_blocks_mut(body, |block| {
        if is_valid_cache_control(block) {
            if block["cache_control"]["ttl"] == "1h" {
                last_long = Some(index);
            }
            index += 1;
        }
    });
    let mut index = 0;
    visit_blocks_mut(body, |block| {
        if is_valid_cache_control(block) {
            if last_long.is_some_and(|last| index < last)
                && block["cache_control"].get("ttl").is_none()
            {
                block["cache_control"]["ttl"] = Value::String("1h".into());
            }
            index += 1;
        }
    });
    if let Some(ttl) = ttl {
        upgrade_ttl(body, ttl);
    }
    normalize_ttl_order(body);
}

#[cfg(test)]
mod tests {
    use super::{count_cache_controls, normalize};

    #[test]
    fn places_and_limits_cache_breakpoints() {
        let mut body = serde_json::json!({"system": [{"type": "text", "text": "one", "cache_control": {"type": "ephemeral"}}, {"type": "text", "text": "two"}], "tools": [{"name": "a", "cache_control": {"type": "ephemeral"}}], "messages": [{"content": [{"type": "text", "text": "hello", "cache_control": {"type": "ephemeral"}}]}]});
        normalize(&mut body, 2, None);
        assert_eq!(count_cache_controls(&body), 2);
        assert!(body["system"][0].get("cache_control").is_some());
        assert!(body["system"][1].get("cache_control").is_none());
    }

    #[test]
    fn downgrades_invalid_ttl_order() {
        let mut body = serde_json::json!({"system": [{"type": "text", "cache_control": {"type": "ephemeral", "ttl": "5m"}}, {"type": "text", "cache_control": {"type": "ephemeral", "ttl": "1h"}}]});
        normalize(&mut body, 4, None);
        assert!(body["system"][1]["cache_control"].get("ttl").is_none());
    }

    #[test]
    fn ignores_invalid_and_null_cache_control_entries() {
        // 对齐上游 be8c35f：null、非对象、type 非 ephemeral 均不算有效 cache_control
        let body = serde_json::json!({
            "system": [
                {"type": "text", "text": "null-cc", "cache_control": null},
                {"type": "text", "text": "str-cc", "cache_control": "ephemeral"},
                {"type": "text", "text": "bad-type", "cache_control": {"type": "persistent"}},
                {"type": "text", "text": "valid", "cache_control": {"type": "ephemeral"}}
            ]
        });
        assert_eq!(count_cache_controls(&body), 1);
    }

    #[test]
    fn overwrites_invalid_cache_control_when_ensuring() {
        // ensure 注入只认有效 cache_control；无效（null）条目应被覆盖为 ephemeral
        let mut body =
            serde_json::json!({"system": [{"type": "text", "text": "x", "cache_control": null}]});
        normalize(&mut body, 4, None);
        assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
    }

    #[test]
    fn limit_ignores_invalid_entries() {
        // 无效条目不占 cache 额度；有效 1 个不超上限，不应被删除
        let mut body = serde_json::json!({
            "system": [
                {"type": "text", "text": "a", "cache_control": null},
                {"type": "text", "text": "b", "cache_control": {"type": "ephemeral"}}
            ]
        });
        normalize(&mut body, 1, None);
        assert_eq!(count_cache_controls(&body), 1);
        assert!(body["system"][1].get("cache_control").is_some());
    }

    #[test]
    fn materializes_automatic_cache_and_preserves_explicit_ttl() {
        let mut body = serde_json::json!({
            "cache_control": {"type": "ephemeral", "ttl": "5m", "scope": "global"},
            "system": "rules",
            "messages": [{"role": "user", "content": "hello"}]
        });
        normalize(&mut body, 4, Some("1h"));
        assert!(body.get("cache_control").is_none());
        assert_eq!(
            body["messages"][0]["content"][0]["cache_control"]["ttl"],
            "5m"
        );
        assert_eq!(
            body["messages"][0]["content"][0]["cache_control"]["scope"],
            "global"
        );
    }

    #[test]
    fn skips_blank_deferred_and_thinking_cache_hosts() {
        let mut body = serde_json::json!({
            "system": [{"type": "text", "text": " "}],
            "tools": [{"name": "a"}, {"name": "b", "defer_loading": true}],
            "messages": [
                {"role": "user", "content": [{"type": "text", "text": "hello"}, {"type": "text", "text": " "}]},
                {"role": "assistant", "content": [{"type": "text", "text": "answer"}, {"type": "thinking", "thinking": "hmm"}]}
            ]
        });
        normalize(&mut body, 4, None);
        assert_eq!(count_cache_controls(&body), 2);
        assert!(body["tools"][0].get("cache_control").is_some());
        assert!(body["messages"][0]["content"][0]
            .get("cache_control")
            .is_some());
        assert!(body["messages"][1]["content"][0]
            .get("cache_control")
            .is_none());
    }

    #[test]
    fn upgrades_bare_prefix_before_explicit_long_ttl() {
        let mut body = serde_json::json!({"system": [
            {"type": "text", "text": "prefix", "cache_control": {"type": "ephemeral"}},
            {"type": "text", "text": "rules", "cache_control": {"type": "ephemeral", "ttl": "1h"}}
        ]});
        normalize(&mut body, 4, None);
        assert_eq!(body["system"][0]["cache_control"]["ttl"], "1h");
        assert_eq!(body["system"][1]["cache_control"]["ttl"], "1h");
    }

    #[test]
    fn limit_can_evict_last_prefix_marker_when_limit_is_one() {
        let mut body = serde_json::json!({
            "system": [{"type": "text", "text": "rules", "cache_control": {"type": "ephemeral"}}],
            "tools": [{"name": "a", "cache_control": {"type": "ephemeral"}}]
        });
        normalize(&mut body, 1, None);
        assert_eq!(count_cache_controls(&body), 1);
    }

    #[test]
    fn automatic_cache_targets_trailing_system_without_mutating_lookup() {
        let mut body = serde_json::json!({
            "cache_control": {"type": "ephemeral", "ttl": "1h", "scope": "global"},
            "messages": [
                {"role": "user", "content": "hello"},
                {"role": "system", "content": "final rules"}
            ]
        });
        let before = body.clone();
        assert_eq!(super::message_target_index(&body), Some(1));
        assert_eq!(body, before);
        normalize(&mut body, 4, None);
        assert!(body.get("cache_control").is_none());
        assert_eq!(body["messages"][0]["content"], "hello");
        assert_eq!(body["messages"][1]["content"][0]["text"], "final rules");
        assert_eq!(
            body["messages"][1]["content"][0]["cache_control"],
            before["cache_control"]
        );
    }
}
