//! MiniMax Code 供应商与模型配置读写（通用模型配置框架的 MiniMax Code 后端）。
//!
//! - 配置：`~/.minimax/config.yaml`（单文件同时放供应商、模型与默认模型）
//!   - 第三方供应商：`custom_provider.<id>`（`name` / `kind` / `enabled` / `api` /
//!     `options.baseURL` / `options.apiKey`）
//!   - 模型：`custom_provider.<id>.models.<modelId>`（**按模型 ID 做 key 的 map**，
//!     ID 里的 `/` 原样保留）
//!   - 默认模型：顶层 `defaultModel`（`provider-id/model-id`）
//!   - 官方 `minimax_api` 与托管树 `provider` 只读不动；不建模 `MINIMAX_DATA_DIR` /
//!     `--profile`，只读写默认数据根。
//! - 密钥：明文存在 `options.apiKey`；列表 DTO 只回传存在性标志，明文走
//!   `get_provider_secret` 按需读取。
//! - 写入：先检查 mcode 的 `config.yaml.lock`，锁新鲜时有限重试后拒绝写入；
//!   临时文件 + rename 原子替换，POSIX 上收紧为 0600。
//! - 值树用 `serde_yaml::Value`：保留键顺序、键类型与 tag（注释与原始排版不保留）。

use crate::opencode_config::{
    api_key_source, atomic_write_secret, display_path, AgentActionResult, AgentModelConfigView,
    AgentModelView, AgentProviderView, SetDefaultsPayload, UpsertModelPayload,
    UpsertProviderPayload,
};
use crate::platform;
use serde_json::Map as JsonMap;
use serde_yaml::{Mapping, Number, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const AGENT_ID: &str = "minimax-code";
/// 第三方供应商容器；官方 `minimax_api` 与托管树 `provider` 不碰。
const PROVIDERS_KEY: &str = "custom_provider";
const DEFAULT_MODEL_KEY: &str = "defaultModel";
/// 官方默认协议：供应商缺 `api` 时按它处理。
const DEFAULT_API: &str = "anthropic-messages";
/// 官方文档要求避开的保留键，写到这些键下会被 MiniMax Code 忽略或异常。
const RESERVED_IDS: &[&str] = &[
    "minimax",
    "minimax_api",
    "openai-codex",
    "provider",
    "custom_provider",
];
/// 模型条目中已映射到 DTO 的顶层键；其余（`enabled` / `thinking` / `capabilities` /
/// `compat` / 模型级 `headers` 等）进 `extra_options` 原样往返。
const MODEL_KNOWN_KEYS: &[&str] = &["name", "limit", "modalities", "reasoning", "tool_call"];
/// mcode 自身用 proper-lockfile 写配置；锁存在时短暂等待后拒写，不抢锁。
const LOCK_RETRIES: u32 = 20;
const LOCK_RETRY_INTERVAL: Duration = Duration::from_millis(25);
/// proper-lockfile 默认 10s 视为陈旧；超过即认为持有者已崩溃，锁可忽略。
const LOCK_STALE: Duration = Duration::from_secs(10);

/* ===== Paths ===== */

fn config_path() -> Result<PathBuf, String> {
    dirs::home_dir()
        .ok_or_else(|| "无法解析用户主目录".to_string())
        .map(|home| home.join(".minimax/config.yaml"))
}

fn lock_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".lock");
    path.with_file_name(name)
}

/* ===== IO ===== */

/// 读出根节点；文件不存在或为空时返回空对象，**不创建文件**。
fn load_root(path: &Path) -> Result<(Value, bool), String> {
    crate::config_sync_io::observe(path)?;
    if !path.exists() {
        return Ok((Value::Mapping(Mapping::new()), false));
    }
    let raw = crate::config_sync_io::read_to_string(path)
        .map_err(|e| format!("读取 {} 失败: {e}", path.display()))?;
    if raw.trim().is_empty() {
        return Ok((Value::Mapping(Mapping::new()), true));
    }
    let root: Value =
        serde_yaml::from_str(&raw).map_err(|e| format!("解析 {} 失败: {e}", path.display()))?;
    if !root.is_mapping() {
        return Err(format!("{} 根节点必须是对象", path.display()));
    }
    Ok((root, true))
}

/// 锁是否仍被活跃持有：proper-lockfile 靠 mtime 心跳，超过 stale 阈值即视为崩溃残留。
fn lock_is_fresh(lock: &Path) -> bool {
    match fs::metadata(lock).and_then(|meta| meta.modified()) {
        // mtime 在未来（时钟回拨）时按新鲜处理，宁可多等一次也不误判。
        Ok(modified) => modified
            .elapsed()
            .map(|age| age < LOCK_STALE)
            .unwrap_or(true),
        Err(_) => false,
    }
}

/// 锁新鲜时有限重试；仍被占用则拒绝写入，绝不覆盖 mcode 正在保存的配置。
/// 陈旧锁（持有者已崩溃）不阻塞写入，否则用户只能手工删锁目录。
fn wait_for_lock_release(path: &Path) -> Result<(), String> {
    let lock = lock_path(path);
    for _ in 0..LOCK_RETRIES {
        if !lock.exists() || !lock_is_fresh(&lock) {
            return Ok(());
        }
        std::thread::sleep(LOCK_RETRY_INTERVAL);
    }
    if lock.exists() && lock_is_fresh(&lock) {
        return Err(format!(
            "MiniMax Code 正在写入配置，请稍后重试；若 mcode 已退出，可删除锁 {}",
            lock.display()
        ));
    }
    Ok(())
}

fn write_root(path: &Path, root: &Value) -> Result<(), String> {
    wait_for_lock_release(path)?;
    let mut text = serde_yaml::to_string(root).map_err(|e| format!("序列化失败: {e}"))?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    atomic_write_secret(path, &text)
}

/* ===== Value helpers ===== */

fn ystr(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.is_empty())
}

fn ybool(v: &Value, key: &str) -> Option<bool> {
    v.get(key).and_then(Value::as_bool)
}

fn yf64(v: &Value, key: &str) -> Option<f64> {
    v.get(key)
        .and_then(|x| x.as_f64().or_else(|| x.as_i64().map(|n| n as f64)))
}

fn ylist(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(Value::as_sequence)
        .map(|items| {
            items
                .iter()
                .filter_map(|i| i.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn ykey(key: &str) -> Value {
    Value::String(key.to_string())
}

/// YAML 键转成 DTO 用的字符串键；非字符串键按 YAML 字面量转写（仅用于展示与比对，
/// 写回时仍以原 YAML 值为准）。
fn key_string(key: &Value) -> String {
    match key {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Null => "null".to_string(),
        other => serde_yaml::to_string(other)
            .unwrap_or_default()
            .trim_end()
            .to_string(),
    }
}

/// YAML 值投影成 JSON（DTO 的 `extra_options` 是 serde_json 对象）。
fn to_json(value: &Value) -> serde_json::Value {
    match value {
        Value::Null => serde_json::Value::Null,
        Value::Bool(b) => serde_json::Value::Bool(*b),
        Value::Number(n) => n
            .as_i64()
            .map(serde_json::Value::from)
            .or_else(|| n.as_u64().map(serde_json::Value::from))
            .or_else(|| {
                n.as_f64()
                    .and_then(serde_json::Number::from_f64)
                    .map(serde_json::Value::Number)
            })
            .unwrap_or(serde_json::Value::Null),
        Value::String(s) => serde_json::Value::String(s.clone()),
        Value::Sequence(items) => serde_json::Value::Array(items.iter().map(to_json).collect()),
        Value::Mapping(map) => {
            let mut out = JsonMap::new();
            for (k, v) in map {
                out.insert(key_string(k), to_json(v));
            }
            serde_json::Value::Object(out)
        }
        Value::Tagged(tagged) => to_json(&tagged.value),
    }
}

fn from_json(value: &serde_json::Value) -> Value {
    match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Bool(*b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Number(Number::from(i))
            } else if let Some(u) = n.as_u64() {
                Value::Number(Number::from(u))
            } else {
                Value::Number(Number::from(n.as_f64().unwrap_or_default()))
            }
        }
        serde_json::Value::String(s) => Value::String(s.clone()),
        serde_json::Value::Array(items) => Value::Sequence(items.iter().map(from_json).collect()),
        serde_json::Value::Object(map) => {
            let mut out = Mapping::new();
            for (k, v) in map {
                out.insert(ykey(k), from_json(v));
            }
            Value::Mapping(out)
        }
    }
}

fn set_or_remove_str(map: &mut Mapping, key: &str, value: &Option<String>) {
    if let Some(v) = value {
        if v.is_empty() {
            map.shift_remove(key);
        } else {
            map.insert(ykey(key), Value::String(v.clone()));
        }
    }
}

fn providers_map_mut(root: &mut Value) -> Result<&mut Mapping, String> {
    let obj = root
        .as_mapping_mut()
        .ok_or_else(|| "配置根节点无效".to_string())?;
    let providers = obj
        .entry(ykey(PROVIDERS_KEY))
        .or_insert_with(|| Value::Mapping(Mapping::new()));
    if !providers.is_mapping() {
        return Err("custom_provider 必须是对象".into());
    }
    Ok(providers.as_mapping_mut().unwrap())
}

/// 内部协议名与 MiniMax `api` 名互转；已是 MiniMax 名字（含 `google-generative-ai`）原样返回。
fn normalize_api(api: &str) -> String {
    match api.trim() {
        "anthropic" | "anthropic-messages" => "anthropic-messages".into(),
        "openai" | "openai_chat" | "openai-completions" | "openai-chat-completions" => {
            "openai-completions".into()
        }
        "openai_responses" | "openai-responses" => "openai-responses".into(),
        other => other.to_string(),
    }
}

fn validate_provider_id(raw: &str) -> Result<String, String> {
    let id = raw.trim().to_string();
    if id.is_empty() {
        return Err("供应商 ID 不能为空".into());
    }
    // 默认模型按 `provider-id/model-id` 拼接，ID 里带 `/` 会写出歧义引用。
    if id.contains('/') || id.contains(' ') {
        return Err("供应商 ID 不能包含空格或 /".into());
    }
    if RESERVED_IDS.contains(&id.as_str()) {
        return Err(format!(
            "`{id}` 是 MiniMax Code 的保留键，不能用作自定义供应商 ID"
        ));
    }
    Ok(id)
}

/// token 上限按 MiniMax schema 写正整数，不写 `"128K"` 这类字符串。
fn token_count(value: f64) -> Value {
    if value.fract() == 0.0 && value >= 0.0 {
        Value::Number(Number::from(value as i64))
    } else {
        Value::Number(Number::from(value))
    }
}

/* ===== Parse view ===== */

fn parse_model(id: &str, raw: &Value) -> AgentModelView {
    let mut extra = JsonMap::new();
    if let Some(obj) = raw.as_mapping() {
        for (k, v) in obj {
            let key = key_string(k);
            if !MODEL_KNOWN_KEYS.contains(&key.as_str()) {
                extra.insert(key, to_json(v));
            }
        }
    }
    let limit = raw.get("limit");
    let modalities = raw.get("modalities");
    AgentModelView {
        id: id.to_string(),
        name: ystr(raw, "name"),
        limit_context: limit.and_then(|l| yf64(l, "context")),
        // MiniMax schema 没有输入 token 上限键，恒为 None、写入忽略。
        limit_input: None,
        limit_output: limit.and_then(|l| yf64(l, "output")),
        modalities_input: modalities.map(|m| ylist(m, "input")).unwrap_or_default(),
        modalities_output: modalities.map(|m| ylist(m, "output")).unwrap_or_default(),
        reasoning: ybool(raw, "reasoning"),
        tool_call: ybool(raw, "tool_call"),
        attachment: None,
        status: None,
        thinking_type: None,
        thinking_budget_tokens: None,
        reasoning_effort: None,
        text_verbosity: None,
        variants: Vec::new(),
        extra_options: extra,
    }
}

fn parse_provider(id: &str, raw: &Value) -> AgentProviderView {
    let options = raw.get("options");
    let has_key = options
        .and_then(|o| o.get("apiKey"))
        .and_then(Value::as_str)
        .map(|s| !s.is_empty())
        .unwrap_or(false);
    let models = raw
        .get("models")
        .and_then(Value::as_mapping)
        .map(|map| {
            let mut list: Vec<_> = map
                .iter()
                .map(|(id, raw)| parse_model(&key_string(id), raw))
                .collect();
            list.sort_by(|a, b| a.id.cmp(&b.id));
            list
        })
        .unwrap_or_default();

    AgentProviderView {
        source_id: None,
        id: id.to_string(),
        name: ystr(raw, "name"),
        package: None,
        api: Some(normalize_api(
            ystr(raw, "api").as_deref().unwrap_or(DEFAULT_API),
        )),
        has_api_key: has_key,
        api_key_source: api_key_source(false, has_key),
        base_url: options.and_then(|o| ystr(o, "baseURL")),
        set_cache_key: None,
        timeout: None,
        chunk_timeout: None,
        whitelist: Vec::new(),
        blacklist: Vec::new(),
        models,
    }
}

/* ===== Public API ===== */

pub fn get_config() -> Result<AgentModelConfigView, String> {
    get_config_inner(true)
}

pub(crate) fn get_config_for_sync() -> Result<AgentModelConfigView, String> {
    get_config_inner(false)
}

fn get_config_inner(check_installation: bool) -> Result<AgentModelConfigView, String> {
    let path = config_path()?;
    let installed = crate::sniff::is_agent_installed(AGENT_ID);
    let exists = path.exists();
    let mut warnings = Vec::new();
    if exists {
        warnings.push("当前配置为 YAML；保存后文件内注释会丢失。".to_string());
    }
    let view = |installed: bool, model: Option<String>, providers: Vec<AgentProviderView>| {
        AgentModelConfigView {
            agent: AGENT_ID.into(),
            config_path: display_path(&path),
            // 凭据与配置同文件；前端展示须脱敏。
            credential_path: path.to_string_lossy().into_owned(),
            config_exists: exists,
            is_jsonc: false,
            installed,
            defaults_supported: true,
            // MiniMax Code 没有第二模型槽位对应的配置键。
            small_model_supported: false,
            model,
            small_model: None,
            small_model_key: None,
            omo_model_profile: None,
            omo_profile_path: None,
            enabled_providers: None,
            disabled_providers: None,
            providers,
            warnings: warnings.clone(),
            legacy_migration: None,
        }
    };
    if check_installation && !installed {
        return Ok(view(false, None, Vec::new()));
    }

    let (root, _) = load_root(&path)?;
    if !check_installation && root.get(PROVIDERS_KEY).is_some_and(|p| !p.is_mapping()) {
        return Err("custom_provider 必须是对象".into());
    }
    let providers = root
        .get(PROVIDERS_KEY)
        .and_then(Value::as_mapping)
        .map(|map| {
            let mut list: Vec<_> = map
                .iter()
                .map(|(id, raw)| parse_provider(&key_string(id), raw))
                .collect();
            list.sort_by(|a, b| a.id.cmp(&b.id));
            list
        })
        .unwrap_or_default();
    let model = ystr(&root, DEFAULT_MODEL_KEY);
    Ok(view(true, model, providers))
}

pub fn upsert_provider(payload: UpsertProviderPayload) -> Result<AgentActionResult, String> {
    let id = validate_provider_id(&payload.id)?;
    let path = config_path()?;
    let (mut root, _) = load_root(&path)?;

    // 重命名：previous_id → id（密钥与模型随条目一起移动）
    if let Some(prev) = payload
        .previous_id
        .as_ref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && *s != id)
    {
        let map = providers_map_mut(&mut root)?;
        if let Some(old) = map.shift_remove(prev.as_str()) {
            if map.contains_key(id.as_str()) {
                return Err(format!("供应商 `{id}` 已存在，无法重命名"));
            }
            map.insert(ykey(&id), old);
        }
    }

    {
        let map = providers_map_mut(&mut root)?;
        let entry = map.entry(ykey(&id)).or_insert_with(|| {
            let mut template = Mapping::new();
            template.insert(ykey("kind"), Value::String("custom".into()));
            template.insert(ykey("enabled"), Value::Bool(true));
            template.insert(ykey("api"), Value::String(DEFAULT_API.into()));
            template.insert(ykey("options"), Value::Mapping(Mapping::new()));
            template.insert(ykey("models"), Value::Mapping(Mapping::new()));
            Value::Mapping(template)
        });
        let provider = entry
            .as_mapping_mut()
            .ok_or_else(|| format!("custom_provider.{id} 必须是对象"))?;
        if !provider.contains_key("kind") {
            provider.insert(ykey("kind"), Value::String("custom".into()));
        }
        set_or_remove_str(provider, "name", &payload.name);
        if let Some(api) = payload
            .api
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            provider.insert(ykey("api"), Value::String(normalize_api(api)));
        }
        let options = provider
            .entry(ykey("options"))
            .or_insert_with(|| Value::Mapping(Mapping::new()));
        if !options.is_mapping() {
            return Err(format!("custom_provider.{id}.options 必须是对象"));
        }
        let options = options.as_mapping_mut().unwrap();
        if let Some(base_url) = payload.base_url.as_deref() {
            if base_url.is_empty() {
                options.shift_remove("baseURL");
            } else {
                options.insert(ykey("baseURL"), Value::String(base_url.to_string()));
            }
        }
        // 三态：None=不改动，Some("")=清除，Some(v)=写入明文密钥。
        if let Some(key) = payload.api_key.as_deref() {
            if key.is_empty() {
                options.shift_remove("apiKey");
            } else {
                options.insert(ykey("apiKey"), Value::String(key.to_string()));
            }
        }
    }

    write_root(&path, &root)?;
    Ok(AgentActionResult {
        ok: true,
        message: format!("供应商 `{id}` 已保存"),
        view: Some(get_config()?),
    })
}

pub fn delete_provider(
    provider_id: String,
    _delete_auth: bool,
) -> Result<AgentActionResult, String> {
    let id = provider_id.trim().to_string();
    if id.is_empty() {
        return Err("供应商 ID 不能为空".into());
    }
    let path = config_path()?;
    let (mut root, exists) = load_root(&path)?;
    if !exists && !crate::config_sync_io::active() {
        return Err("配置文件不存在".into());
    }
    // 只删 custom_provider.<id>：顶层 defaultModel、provider 树与 minimax_api 都不动。
    let removed = root
        .as_mapping_mut()
        .and_then(|o| o.get_mut(PROVIDERS_KEY))
        .and_then(Value::as_mapping_mut)
        .and_then(|m| m.shift_remove(id.as_str()))
        .is_some();
    if !removed && !crate::config_sync_io::active() {
        return Err(format!("未找到供应商 `{id}`"));
    }
    if exists && removed {
        write_root(&path, &root)?;
    }
    Ok(AgentActionResult {
        ok: true,
        message: format!("已删除供应商 `{id}`"),
        view: Some(get_config()?),
    })
}

/// 三态：None=不改动，Some(>0)=写入正整数，Some(<=0)=移除该键。
fn set_limit(model: &mut Mapping, key: &str, value: Option<f64>) -> Result<(), String> {
    let Some(value) = value else {
        return Ok(());
    };
    if value > 0.0 {
        let limit = model
            .entry(ykey("limit"))
            .or_insert_with(|| Value::Mapping(Mapping::new()));
        let limit = limit
            .as_mapping_mut()
            .ok_or_else(|| "模型的 limit 必须是对象".to_string())?;
        limit.insert(ykey(key), token_count(value));
        return Ok(());
    }
    let Some(limit) = model.get_mut("limit") else {
        return Ok(());
    };
    let limit = limit
        .as_mapping_mut()
        .ok_or_else(|| "模型的 limit 必须是对象".to_string())?;
    limit.shift_remove(key);
    if limit.is_empty() {
        model.shift_remove("limit");
    }
    Ok(())
}

fn set_modalities(model: &mut Mapping, key: &str, list: Option<Vec<String>>) -> Result<(), String> {
    let Some(list) = list else {
        return Ok(());
    };
    if !list.is_empty() {
        let modalities = model
            .entry(ykey("modalities"))
            .or_insert_with(|| Value::Mapping(Mapping::new()));
        let modalities = modalities
            .as_mapping_mut()
            .ok_or_else(|| "模型的 modalities 必须是对象".to_string())?;
        modalities.insert(
            ykey(key),
            Value::Sequence(list.into_iter().map(Value::String).collect()),
        );
        return Ok(());
    }
    let Some(modalities) = model.get_mut("modalities") else {
        return Ok(());
    };
    let modalities = modalities
        .as_mapping_mut()
        .ok_or_else(|| "模型的 modalities 必须是对象".to_string())?;
    modalities.shift_remove(key);
    if modalities.is_empty() {
        model.shift_remove("modalities");
    }
    Ok(())
}

pub fn upsert_model(payload: UpsertModelPayload) -> Result<AgentActionResult, String> {
    let pid = payload.provider_id.trim().to_string();
    let mid = payload.id.trim().to_string();
    if pid.is_empty() || mid.is_empty() {
        return Err("供应商 ID 与模型 ID 均不能为空".into());
    }
    let path = config_path()?;
    let (mut root, _) = load_root(&path)?;

    {
        let map = providers_map_mut(&mut root)?;
        let provider = map
            .get_mut(pid.as_str())
            .ok_or_else(|| format!("未找到供应商 `{pid}`"))?;
        let provider = provider
            .as_mapping_mut()
            .ok_or_else(|| format!("custom_provider.{pid} 必须是对象"))?;
        let models = provider
            .entry(ykey("models"))
            .or_insert_with(|| Value::Mapping(Mapping::new()));
        if !models.is_mapping() {
            return Err(format!("custom_provider.{pid}.models 必须是对象"));
        }
        let models = models.as_mapping_mut().unwrap();

        // 重命名：模型 ID 是 map key，含 `/` 也原样保留。
        if let Some(prev) = payload
            .previous_id
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && *s != mid)
        {
            if let Some(old) = models.shift_remove(prev.as_str()) {
                if models.contains_key(mid.as_str()) {
                    return Err(format!("模型 `{mid}` 已存在"));
                }
                models.insert(ykey(&mid), old);
            }
        }

        let entry = models.entry(ykey(&mid)).or_insert_with(|| {
            let mut template = Mapping::new();
            template.insert(ykey("enabled"), Value::Bool(true));
            Value::Mapping(template)
        });
        let model = entry
            .as_mapping_mut()
            .ok_or_else(|| format!("模型 `{mid}` 必须是对象"))?;
        set_or_remove_str(model, "name", &payload.name);
        set_limit(model, "context", payload.limit_context)?;
        set_limit(model, "output", payload.limit_output)?;
        set_modalities(model, "input", payload.modalities_input)?;
        set_modalities(model, "output", payload.modalities_output)?;
        if let Some(reasoning) = payload.reasoning {
            model.insert(ykey("reasoning"), Value::Bool(reasoning));
        }
        if let Some(tool_call) = payload.tool_call {
            model.insert(ykey("tool_call"), Value::Bool(tool_call));
        }
        if let Some(extra) = payload.extra_options.as_ref() {
            if payload.replace_extra_options.unwrap_or(false) {
                // 只删用户从高级 options 里删掉的键；仍保留的未知键留原 YAML 值。
                model.retain(|k, _| {
                    let key = key_string(k);
                    MODEL_KNOWN_KEYS.contains(&key.as_str()) || extra.contains_key(&key)
                });
            }
            for (k, v) in extra {
                // 值没变就保留原 YAML 值（非字符串键、tag 不会被 JSON 往返抹掉）。
                if model.get(k.as_str()).map(to_json).as_ref() == Some(v) {
                    continue;
                }
                model.insert(ykey(k), from_json(v));
            }
        }
    }

    write_root(&path, &root)?;
    Ok(AgentActionResult {
        ok: true,
        message: format!("模型 `{pid}/{mid}` 已保存"),
        view: Some(get_config()?),
    })
}

pub fn delete_model(provider_id: String, model_id: String) -> Result<AgentActionResult, String> {
    let pid = provider_id.trim().to_string();
    let mid = model_id.trim().to_string();
    let path = config_path()?;
    let (mut root, exists) = load_root(&path)?;
    if !exists {
        return Err("配置文件不存在".into());
    }
    let removed = root
        .as_mapping_mut()
        .and_then(|o| o.get_mut(PROVIDERS_KEY))
        .and_then(Value::as_mapping_mut)
        .and_then(|m| m.get_mut(pid.as_str()))
        .and_then(Value::as_mapping_mut)
        .and_then(|p| p.get_mut("models"))
        .and_then(Value::as_mapping_mut)
        .and_then(|m| m.shift_remove(mid.as_str()))
        .is_some();
    if !removed {
        return Err(format!("未找到模型 `{pid}/{mid}`"));
    }
    write_root(&path, &root)?;
    Ok(AgentActionResult {
        ok: true,
        message: format!("已删除模型 `{pid}/{mid}`"),
        view: Some(get_config()?),
    })
}

pub fn get_provider_secret(provider_id: String) -> Result<String, String> {
    let id = provider_id.trim().to_string();
    let path = config_path()?;
    let (root, _) = load_root(&path)?;
    Ok(root
        .get(PROVIDERS_KEY)
        .and_then(|p| p.get(id.as_str()))
        .and_then(|p| p.get("options"))
        .and_then(|o| o.get("apiKey"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string())
}

pub fn set_provider_secret(
    provider_id: String,
    api_key: String,
) -> Result<AgentActionResult, String> {
    let id = provider_id.trim().to_string();
    let path = config_path()?;
    let (mut root, _) = load_root(&path)?;
    {
        let map = providers_map_mut(&mut root)?;
        let provider = map
            .get_mut(id.as_str())
            .ok_or_else(|| format!("未找到供应商 `{id}`"))?;
        let provider = provider
            .as_mapping_mut()
            .ok_or_else(|| format!("custom_provider.{id} 必须是对象"))?;
        let options = provider
            .entry(ykey("options"))
            .or_insert_with(|| Value::Mapping(Mapping::new()));
        if !options.is_mapping() {
            return Err(format!("custom_provider.{id}.options 必须是对象"));
        }
        let options = options.as_mapping_mut().unwrap();
        if api_key.is_empty() {
            options.shift_remove("apiKey");
        } else {
            options.insert(ykey("apiKey"), Value::String(api_key));
        }
    }
    write_root(&path, &root)?;
    Ok(AgentActionResult {
        ok: true,
        message: format!("供应商 `{id}` 密钥已更新"),
        view: Some(get_config()?),
    })
}

pub fn set_defaults(payload: SetDefaultsPayload) -> Result<AgentActionResult, String> {
    let path = config_path()?;
    let (mut root, _) = load_root(&path)?;
    // payload.model: None=不改动；Some("")=移除键；其它=原样写入（可带 `#variant`）。
    // 顶层其它键（defaultModelVariant 等）与 small_model 一律不动。
    if let Some(model) = payload.model.as_deref() {
        let obj = root
            .as_mapping_mut()
            .ok_or_else(|| "配置根节点无效".to_string())?;
        if model.is_empty() {
            obj.shift_remove(DEFAULT_MODEL_KEY);
        } else {
            obj.insert(ykey(DEFAULT_MODEL_KEY), Value::String(model.to_string()));
        }
    }
    write_root(&path, &root)?;
    Ok(AgentActionResult {
        ok: true,
        message: "默认模型已更新".into(),
        view: Some(get_config()?),
    })
}

pub fn reveal_config() -> Result<AgentActionResult, String> {
    let path = config_path()?;
    if !path.exists() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).ok();
            platform::open_path(parent).map_err(|e| format!("打开目录失败: {e}"))?;
            return Ok(AgentActionResult {
                ok: true,
                message: format!("已打开目录 {}", parent.to_string_lossy()),
                view: None,
            });
        }
        return Err("配置文件尚不存在".into());
    }
    platform::reveal_path(&path).map_err(|e| format!("打开文件管理器失败: {e}"))?;
    Ok(AgentActionResult {
        ok: true,
        message: format!("已在文件管理器中显示 {}", path.to_string_lossy()),
        view: None,
    })
}

/// 一次性同步整个模型集合（绑定供应商时用）：保留已有条目的未知字段。
pub(crate) fn sync_model_set(
    provider: &str,
    models: &[crate::provider_sync::SourceModel],
) -> Result<(), String> {
    let path = config_path()?;
    let (mut root, _) = load_root(&path)?;
    let map = providers_map_mut(&mut root)?;
    let entry = map
        .get_mut(provider)
        .ok_or_else(|| format!("未找到供应商 `{provider}`"))?;
    let provider_obj = entry
        .as_mapping_mut()
        .ok_or_else(|| format!("custom_provider.{provider} 必须是对象"))?;
    let models_val = provider_obj
        .entry(ykey("models"))
        .or_insert_with(|| Value::Mapping(Mapping::new()));
    if !models_val.is_mapping() {
        return Err("models 必须是对象，未覆盖原配置".into());
    }
    let previous = models_val.as_mapping().unwrap().clone();
    let mut next = Mapping::new();
    for model in models {
        let value = previous
            .get(model.id.as_str())
            .cloned()
            .unwrap_or_else(|| new_model_entry(provider, &model.id, &model.original));
        next.insert(ykey(&model.id), value);
    }
    provider_obj.insert(ykey("models"), Value::Mapping(next));
    write_root(&path, &root)
}

fn new_model_entry(provider: &str, id: &str, original: &str) -> Value {
    let mut entry = Mapping::new();
    entry.insert(ykey("name"), Value::String(id.to_string()));
    entry.insert(ykey("enabled"), Value::Bool(true));
    let mut value = Value::Mapping(entry);
    let Some(hit) = crate::provider_sync::catalog_model(provider, original) else {
        return value;
    };
    let Some(map) = value.as_mapping_mut() else {
        return value;
    };
    map.insert(ykey("name"), Value::String(hit.name));
    let mut limit = Mapping::new();
    if let Some(n) = hit.limit_context {
        limit.insert(ykey("context"), token_count(n));
    }
    if let Some(n) = hit.limit_output {
        limit.insert(ykey("output"), token_count(n));
    }
    if !limit.is_empty() {
        map.insert(ykey("limit"), Value::Mapping(limit));
    }
    let mut modalities = Mapping::new();
    modalities.insert(
        ykey("input"),
        Value::Sequence(
            hit.modalities_input
                .into_iter()
                .map(Value::String)
                .collect(),
        ),
    );
    modalities.insert(
        ykey("output"),
        Value::Sequence(
            hit.modalities_output
                .into_iter()
                .map(Value::String)
                .collect(),
        ),
    );
    map.insert(ykey("modalities"), Value::Mapping(modalities));
    value
}

/* ===== Tests ===== */

#[cfg(test)]
mod tests {
    use super::*;

    // 触碰 HOME 环境的测试串行化：使用跨模块共享锁（见 config::TEST_HOME_LOCK）。
    struct TempHome {
        path: PathBuf,
        prev_home: Option<std::ffi::OsString>,
        _guard: std::sync::MutexGuard<'static, ()>,
    }

    impl TempHome {
        fn new() -> Self {
            let guard = crate::config::lock_home_for_test();
            let path = std::env::temp_dir().join(format!(
                "octopus-minimax-test-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir_all(path.join(".minimax")).unwrap();
            let prev_home = std::env::var_os("HOME");
            std::env::set_var("HOME", &path);
            Self {
                path,
                prev_home,
                _guard: guard,
            }
        }

        fn config(&self) -> PathBuf {
            self.path.join(".minimax/config.yaml")
        }

        fn read_yaml(&self) -> Value {
            serde_yaml::from_str(&fs::read_to_string(self.config()).unwrap()).unwrap()
        }
    }

    impl Drop for TempHome {
        fn drop(&mut self) {
            match self.prev_home.take() {
                Some(h) => std::env::set_var("HOME", h),
                None => std::env::remove_var("HOME"),
            }
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    /// 按键路径取值（`serde_yaml::Value` 没有 JSON pointer）。
    fn at<'a>(root: &'a Value, path: &[&str]) -> Option<&'a Value> {
        path.iter().try_fold(root, |value, key| value.get(*key))
    }

    fn text_at<'a>(root: &'a Value, path: &[&str]) -> Option<&'a str> {
        at(root, path).and_then(Value::as_str)
    }

    fn int_at(root: &Value, path: &[&str]) -> Option<i64> {
        at(root, path).and_then(Value::as_i64)
    }

    fn bool_at(root: &Value, path: &[&str]) -> Option<bool> {
        at(root, path).and_then(Value::as_bool)
    }

    fn provider_payload(id: &str) -> UpsertProviderPayload {
        UpsertProviderPayload {
            id: id.into(),
            previous_id: None,
            name: None,
            package: None,
            api: None,
            base_url: None,
            timeout: None,
            chunk_timeout: None,
            api_key: None,
        }
    }

    fn model_payload(provider: &str, id: &str) -> UpsertModelPayload {
        UpsertModelPayload {
            provider_id: provider.into(),
            id: id.into(),
            previous_id: None,
            name: None,
            limit_context: None,
            limit_input: None,
            limit_output: None,
            modalities_input: None,
            modalities_output: None,
            reasoning: None,
            tool_call: None,
            thinking_budget_tokens: None,
            reasoning_effort: None,
            text_verbosity: None,
            variants: None,
            extra_options: None,
            replace_extra_options: None,
        }
    }

    fn defaults(model: Option<&str>) -> SetDefaultsPayload {
        SetDefaultsPayload {
            model: model.map(str::to_string),
            small_model: None,
            enabled_providers: None,
            disabled_providers: None,
            sync_omo_model_profile: None,
        }
    }

    const SAMPLE: &str = r#"
# 用户注释
defaultModel: my-gateway/vendor/MiniMax-M3
defaultModelVariant: high
minimax_api:
  baseURL: https://api.minimax.example
provider:
  managed:
    models: {}
custom_provider:
  my-gateway:
    name: My Gateway
    kind: custom
    enabled: true
    api: openai-completions
    model_order: [MiniMax-M3]
    options:
      baseURL: https://example.invalid/v1
      apiKey: sk-plaintext
      headers:
        X-Trace: "1"
    models:
      "vendor/MiniMax-M3":
        name: MiniMax M3
        enabled: true
        limit:
          context: 32000
          output: 2048
        modalities:
          input: [text, image, pdf]
          output: [text]
        reasoning: true
        tool_call: true
        thinking:
          effortOptions: [low, high]
        compat:
          someFlag: true
  no-api:
    name: No Api
    models:
      plain:
        name: Plain
  other:
    name: Other
    api: google-generative-ai
    options:
      baseURL: https://generative.example
    models:
      gemini-2:
        name: Gemini 2
"#;

    #[test]
    fn read_maps_providers_models_and_hides_secret() {
        let h = TempHome::new();
        fs::write(h.config(), SAMPLE).unwrap();

        let view = get_config_for_sync().unwrap();
        assert_eq!(view.agent, "minimax-code");
        assert!(!view.small_model_supported);
        assert!(view.defaults_supported);
        assert_eq!(view.model.as_deref(), Some("my-gateway/vendor/MiniMax-M3"));
        assert!(view.warnings.iter().any(|w| w.contains("YAML")));

        let ids: Vec<_> = view.providers.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["my-gateway", "no-api", "other"]);

        let gateway = &view.providers[0];
        assert_eq!(gateway.api.as_deref(), Some("openai-completions"));
        assert_eq!(
            gateway.base_url.as_deref(),
            Some("https://example.invalid/v1")
        );
        assert!(gateway.has_api_key);
        assert_eq!(gateway.api_key_source, "config");
        // 列表 DTO 永不回传明文密钥。
        let serialized = serde_json::to_string(&view).unwrap();
        assert!(!serialized.contains("sk-plaintext"));

        // 模型 ID 含 `/` 原样保留，未知字段进 extra_options。
        let model = &gateway.models[0];
        assert_eq!(model.id, "vendor/MiniMax-M3");
        assert_eq!(model.limit_context, Some(32000.0));
        assert_eq!(model.limit_output, Some(2048.0));
        // 输入模态是自由列表，读取不做 Pi 家族收窄。
        assert_eq!(model.modalities_input, vec!["text", "image", "pdf"]);
        assert_eq!(model.modalities_output, vec!["text"]);
        assert_eq!(model.reasoning, Some(true));
        assert_eq!(model.tool_call, Some(true));
        assert!(model.extra_options.contains_key("enabled"));
        assert!(model.extra_options.contains_key("thinking"));
        assert!(model.extra_options.contains_key("compat"));

        // 缺失 api 的供应商按官方默认协议处理。
        assert_eq!(view.providers[1].api.as_deref(), Some("anthropic-messages"));
        assert_eq!(
            view.providers[2].api.as_deref(),
            Some("google-generative-ai")
        );

        // 明文密钥只在按需读取时返回。
        assert_eq!(
            get_provider_secret("my-gateway".into()).unwrap(),
            "sk-plaintext"
        );
    }

    #[test]
    fn missing_config_is_not_created_by_reading() {
        let h = TempHome::new();
        let view = get_config_for_sync().unwrap();
        assert!(!view.config_exists);
        assert!(view.providers.is_empty());
        assert!(!h.config().exists());
    }

    #[test]
    fn upsert_provider_merges_and_keeps_unknown_fields() {
        let h = TempHome::new();
        fs::write(h.config(), SAMPLE).unwrap();

        let mut payload = provider_payload("my-gateway");
        payload.base_url = Some("https://changed.invalid/v1".into());
        upsert_provider(payload).unwrap();

        let root = h.read_yaml();
        let entry = at(&root, &["custom_provider", "my-gateway"]).unwrap();
        assert_eq!(
            text_at(entry, &["options", "baseURL"]),
            Some("https://changed.invalid/v1")
        );
        // 未知字段、密钥、模型与其它顶层键原样保留。
        assert_eq!(
            text_at(entry, &["options", "headers", "X-Trace"]),
            Some("1")
        );
        let model_order = at(entry, &["model_order"])
            .and_then(Value::as_sequence)
            .unwrap();
        assert_eq!(
            model_order.first().and_then(Value::as_str),
            Some("MiniMax-M3")
        );
        assert!(at(entry, &["models", "vendor/MiniMax-M3"]).is_some());
        assert_eq!(
            text_at(&root, &["minimax_api", "baseURL"]),
            Some("https://api.minimax.example")
        );
        assert!(at(&root, &["provider", "managed"]).is_some());
        assert!(at(&root, &["custom_provider", "other"]).is_some());

        // 清空密钥只移除 options.apiKey。
        let mut payload = provider_payload("my-gateway");
        payload.api_key = Some(String::new());
        upsert_provider(payload).unwrap();
        let root = h.read_yaml();
        assert!(at(
            &root,
            &["custom_provider", "my-gateway", "options", "apiKey"]
        )
        .is_none());
        assert!(at(
            &root,
            &[
                "custom_provider",
                "my-gateway",
                "models",
                "vendor/MiniMax-M3"
            ]
        )
        .is_some());
        let view = get_config_for_sync().unwrap();
        assert!(!view.providers[0].has_api_key);
    }

    #[test]
    fn new_provider_uses_official_template_and_reserved_ids_are_rejected() {
        let h = TempHome::new();
        let mut payload = provider_payload("fresh");
        payload.name = Some("Fresh".into());
        payload.api = Some("openai_chat".into());
        payload.base_url = Some("https://fresh.invalid/v1".into());
        payload.api_key = Some("sk-fresh".into());
        upsert_provider(payload).unwrap();

        let root = h.read_yaml();
        let entry = at(&root, &["custom_provider", "fresh"]).unwrap();
        assert_eq!(text_at(entry, &["kind"]), Some("custom"));
        assert_eq!(bool_at(entry, &["enabled"]), Some(true));
        // 内部协议名映射成 MiniMax 的 api 名。
        assert_eq!(text_at(entry, &["api"]), Some("openai-completions"));
        assert_eq!(text_at(entry, &["options", "apiKey"]), Some("sk-fresh"));

        for reserved in RESERVED_IDS {
            let before = fs::read_to_string(h.config()).unwrap();
            let err = upsert_provider(provider_payload(reserved)).unwrap_err();
            assert!(err.contains("保留键"), "{reserved}: {err}");
            assert_eq!(fs::read_to_string(h.config()).unwrap(), before);
        }
    }

    #[test]
    fn delete_provider_only_removes_own_entry() {
        let h = TempHome::new();
        fs::write(h.config(), SAMPLE).unwrap();
        delete_provider("my-gateway".into(), true).unwrap();

        let root = h.read_yaml();
        assert!(at(&root, &["custom_provider", "my-gateway"]).is_none());
        assert!(at(&root, &["custom_provider", "other"]).is_some());
        assert_eq!(
            text_at(&root, &["defaultModel"]),
            Some("my-gateway/vendor/MiniMax-M3")
        );
        assert!(at(&root, &["provider", "managed"]).is_some());
        assert!(at(&root, &["minimax_api"]).is_some());
        assert!(delete_provider("my-gateway".into(), true).is_err());
    }

    #[test]
    fn upsert_model_writes_integers_and_keeps_unknown_fields() {
        let h = TempHome::new();
        fs::write(h.config(), SAMPLE).unwrap();

        let mut payload = model_payload("my-gateway", "vendor/MiniMax-M3");
        payload.limit_output = Some(4096.0);
        upsert_model(payload).unwrap();

        let root = h.read_yaml();
        let model = at(
            &root,
            &[
                "custom_provider",
                "my-gateway",
                "models",
                "vendor/MiniMax-M3",
            ],
        )
        .unwrap();
        assert_eq!(int_at(model, &["limit", "output"]), Some(4096));
        assert_eq!(int_at(model, &["limit", "context"]), Some(32000));
        assert_eq!(bool_at(model, &["reasoning"]), Some(true));
        assert_eq!(bool_at(model, &["tool_call"]), Some(true));
        let efforts = at(model, &["thinking", "effortOptions"])
            .and_then(Value::as_sequence)
            .unwrap();
        assert_eq!(efforts.len(), 2);
        assert!(at(model, &["compat", "someFlag"]).is_some());

        // 新增模型：正整数 token 上限 + enabled。
        let mut payload = model_payload("my-gateway", "MiniMax-M3");
        payload.name = Some("MiniMax M3".into());
        payload.limit_context = Some(32000.0);
        payload.limit_output = Some(2048.0);
        upsert_model(payload).unwrap();
        let root = h.read_yaml();
        let model = at(
            &root,
            &["custom_provider", "my-gateway", "models", "MiniMax-M3"],
        )
        .unwrap();
        assert_eq!(int_at(model, &["limit", "context"]), Some(32000));
        assert_eq!(int_at(model, &["limit", "output"]), Some(2048));
        assert_eq!(bool_at(model, &["enabled"]), Some(true));
        assert_eq!(text_at(model, &["name"]), Some("MiniMax M3"));

        delete_model("my-gateway".into(), "MiniMax-M3".into()).unwrap();
        let root = h.read_yaml();
        assert!(at(
            &root,
            &["custom_provider", "my-gateway", "models", "MiniMax-M3"]
        )
        .is_none());
        assert!(at(
            &root,
            &[
                "custom_provider",
                "my-gateway",
                "models",
                "vendor/MiniMax-M3"
            ]
        )
        .is_some());
        assert!(delete_model("my-gateway".into(), "gone".into()).is_err());
    }

    #[test]
    fn saving_model_keeps_free_form_modalities_and_tool_call() {
        let h = TempHome::new();
        fs::write(h.config(), SAMPLE).unwrap();

        // 前端原样回传读取到的模态与 tool_call 时，文件内容不能被收窄或丢失。
        let mut payload = model_payload("my-gateway", "vendor/MiniMax-M3");
        payload.modalities_input = Some(vec!["text".into(), "image".into(), "pdf".into()]);
        payload.modalities_output = Some(vec!["text".into()]);
        payload.tool_call = Some(false);
        upsert_model(payload).unwrap();

        let root = h.read_yaml();
        let model = at(
            &root,
            &[
                "custom_provider",
                "my-gateway",
                "models",
                "vendor/MiniMax-M3",
            ],
        )
        .unwrap();
        let input = at(model, &["modalities", "input"])
            .and_then(Value::as_sequence)
            .unwrap();
        let input: Vec<_> = input.iter().filter_map(Value::as_str).collect();
        assert_eq!(input, vec!["text", "image", "pdf"]);
        assert_eq!(bool_at(model, &["tool_call"]), Some(false));
    }

    #[test]
    fn set_defaults_writes_and_clears_top_level_key() {
        let h = TempHome::new();
        fs::write(h.config(), SAMPLE).unwrap();

        set_defaults(defaults(Some("other/gemini-2"))).unwrap();
        let root = h.read_yaml();
        assert_eq!(text_at(&root, &["defaultModel"]), Some("other/gemini-2"));
        assert_eq!(text_at(&root, &["defaultModelVariant"]), Some("high"));

        set_defaults(defaults(Some(""))).unwrap();
        let root = h.read_yaml();
        assert!(at(&root, &["defaultModel"]).is_none());
        assert!(at(&root, &["defaultModelVariant"]).is_some());
        assert!(at(&root, &["custom_provider", "my-gateway"]).is_some());
    }

    #[test]
    fn set_provider_secret_updates_and_clears_key() {
        let h = TempHome::new();
        fs::write(h.config(), SAMPLE).unwrap();

        set_provider_secret("my-gateway".into(), "sk-next".into()).unwrap();
        assert_eq!(get_provider_secret("my-gateway".into()).unwrap(), "sk-next");
        set_provider_secret("my-gateway".into(), String::new()).unwrap();
        assert_eq!(get_provider_secret("my-gateway".into()).unwrap(), "");
        assert!(set_provider_secret("nope".into(), "sk".into()).is_err());
    }

    #[test]
    fn write_is_owner_only_and_refuses_while_locked() {
        let h = TempHome::new();
        fs::write(h.config(), SAMPLE).unwrap();

        let lock = lock_path(&h.config());
        fs::create_dir_all(&lock).unwrap();
        let before = fs::read_to_string(h.config()).unwrap();
        let err = set_defaults(defaults(Some("other/gemini-2"))).unwrap_err();
        assert!(err.contains("正在写入配置"), "{err}");
        assert!(err.contains("config.yaml.lock"), "{err}");
        assert_eq!(fs::read_to_string(h.config()).unwrap(), before);
        fs::remove_dir_all(&lock).unwrap();

        set_defaults(defaults(Some("other/gemini-2"))).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(h.config()).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[test]
    fn stale_lock_does_not_block_writes() {
        let h = TempHome::new();
        fs::write(h.config(), SAMPLE).unwrap();

        // mcode 崩溃残留的锁：mtime 早已超过 stale 阈值，不该让 Octopus 永久拒写。
        let lock = lock_path(&h.config());
        fs::write(&lock, "").unwrap();
        let stale = std::time::SystemTime::now() - Duration::from_secs(60);
        fs::File::options()
            .write(true)
            .open(&lock)
            .unwrap()
            .set_modified(stale)
            .unwrap();

        set_defaults(defaults(Some("other/gemini-2"))).unwrap();
        let root = h.read_yaml();
        assert_eq!(text_at(&root, &["defaultModel"]), Some("other/gemini-2"));
    }

    #[test]
    fn write_preserves_key_order_and_non_string_keys() {
        let h = TempHome::new();
        fs::write(
            h.config(),
            "zzz: 1\naaa: 2\ncustom_provider:\n  my-gateway:\n    name: My Gateway\n    options:\n      1: numeric-key\n      baseURL: https://example.invalid/v1\n    models: {}\n",
        )
        .unwrap();

        let mut payload = provider_payload("my-gateway");
        payload.base_url = Some("https://changed.invalid/v1".into());
        upsert_provider(payload).unwrap();

        let text = fs::read_to_string(h.config()).unwrap();
        // 键顺序按原文件保留（serde_json 的 BTreeMap 会把它按字母重排）。
        assert!(
            text.find("zzz:").unwrap() < text.find("aaa:").unwrap(),
            "{text}"
        );
        let root = h.read_yaml();
        let options = at(&root, &["custom_provider", "my-gateway", "options"])
            .and_then(Value::as_mapping)
            .unwrap();
        // 非字符串键仍是数字键，没有被字符串化成 `'1'`。
        assert!(options.contains_key(Value::Number(Number::from(1i64))));
        assert_eq!(
            text_at(
                &root,
                &["custom_provider", "my-gateway", "options", "baseURL"]
            ),
            Some("https://changed.invalid/v1")
        );
    }

    #[test]
    fn sync_model_set_replaces_set_and_keeps_existing_entries() {
        let h = TempHome::new();
        fs::write(h.config(), SAMPLE).unwrap();
        let source_models = vec![
            crate::provider_sync::SourceModel {
                id: "vendor/MiniMax-M3".into(),
                original: "vendor/MiniMax-M3".into(),
            },
            crate::provider_sync::SourceModel {
                id: "added".into(),
                original: "added".into(),
            },
        ];
        sync_model_set("my-gateway", &source_models).unwrap();

        let root = h.read_yaml();
        let models = at(&root, &["custom_provider", "my-gateway", "models"])
            .and_then(Value::as_mapping)
            .unwrap();
        assert_eq!(models.len(), 2);
        assert!(at(
            &root,
            &[
                "custom_provider",
                "my-gateway",
                "models",
                "vendor/MiniMax-M3",
                "thinking",
                "effortOptions"
            ]
        )
        .is_some());
        assert_eq!(
            bool_at(
                &root,
                &[
                    "custom_provider",
                    "my-gateway",
                    "models",
                    "added",
                    "enabled"
                ]
            ),
            Some(true)
        );
        assert!(sync_model_set("missing", &source_models).is_err());
    }
}
