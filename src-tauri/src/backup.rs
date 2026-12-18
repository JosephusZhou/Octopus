//! Backup management: probe sources, pack curated configs into zip (optional passphrase
//! encryption), upload to one or more WebDAV targets.
//!
//! Spec: project root `BACKUP_MANAGE_PLAN.md`.

use crate::agents::{self, AgentSpec};
use crate::config::{self, BackupSettings};
use crate::crypto;
use crate::db;
use crate::mcp_config;
use crate::platform;
use crate::sniff;
use crate::webdav;
use chrono::Local;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;
use zip::ZipWriter;

const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// 多 WebDAV 目标并发上传时的最大并发数。
const UPLOAD_CONCURRENCY: usize = 3;

/// 进度事件来源：手动备份 / 自动备份。
pub(crate) const TRIGGER_MANUAL: &str = "manual";
pub(crate) const TRIGGER_AUTO: &str = "auto";

/// 手动与自动备份共用的运行互斥锁：同一时刻只允许一轮备份
///（打包 / 上传 / 远端清理），避免 zip 临时目录与滚动清理互相踩踏。
static BACKUP_RUN_LOCK: Mutex<()> = Mutex::new(());

/// 尝试获取备份运行锁；`None` 表示已有备份在进行中。
/// 锁中毒（上一轮备份 panic）时仍返回锁，允许后续备份继续执行。
pub(crate) fn try_acquire_run_lock() -> Option<MutexGuard<'static, ()>> {
    match BACKUP_RUN_LOCK.try_lock() {
        Ok(guard) => Some(guard),
        Err(TryLockError::WouldBlock) => None,
        Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
    }
}

// ===== Public DTOs =====

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupUnitNode {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub available: bool,
    pub selected_by_default: bool,
    pub contains_secrets: bool,
    pub estimated_bytes: u64,
    pub path_summary: String,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub children: Vec<BackupUnitNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRunPayload {
    pub unit_ids: Vec<String>,
    pub webdav_connection_ids: Vec<String>,
    pub passphrase: Option<String>,
    pub remote_prefix: Option<String>,
    #[serde(default)]
    pub acknowledge_plaintext_secrets: bool,
    /// 手动备份选择「使用已存口令加密」时置位：前端无法回读口令，由后端解密共享口令。
    #[serde(default)]
    pub use_stored_passphrase: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupUploadTargetResult {
    pub connection_id: String,
    pub name: String,
    pub ok: bool,
    pub message: String,
    pub remote_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRunResult {
    pub ok: bool,
    pub archive_file_name: String,
    pub archive_bytes: u64,
    pub encrypted: bool,
    pub targets: Vec<BackupUploadTargetResult>,
    pub warnings: Vec<String>,
    pub message: String,
}

/// Remote archive entry for restore UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteBackupItem {
    pub name: String,
    pub bytes: u64,
    pub last_modified: String,
    pub encrypted: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListRemoteBackupsPayload {
    pub connection_id: String,
    pub remote_prefix: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreBackupPayload {
    pub connection_id: String,
    pub file_name: String,
    pub remote_prefix: Option<String>,
    /// Required when archive is `.abenc`.
    pub passphrase: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreBackupResult {
    pub ok: bool,
    pub message: String,
    pub restored_files: u32,
    pub skipped_files: u32,
    pub warnings: Vec<String>,
    /// 恢复后公共目录与技能库不一致、需要重建的全局技能 id。
    ///
    /// 备份不收集 `~/.agents/skills`（可由技能库重建），所以恢复后那边可能留着
    /// 指向已不存在技能库目录的悬空软链；界面据此给出「清理并重建」入口。
    #[serde(default)]
    pub stale_global_skills: Vec<String>,
}

/// Progress event emitted on channel `backup-progress` during `run_backup_upload`.
///
/// `phase`: collect | zip | encrypt | upload | finalize
/// `current` / `total`: overall step counters (1-based current when phase starts).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupProgressEvent {
    pub phase: String,
    pub current: u32,
    pub total: u32,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection_id: Option<String>,
    /// manual | auto；旧事件无该字段，前端按缺省处理。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<String>,
    /// 仅 finalize 汇总事件携带：本轮是否成功（备份=任一目标上传成功，恢复=还原了文件）；
    /// 其余进度事件不带，前端按缺省处理。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
}

fn emit_backup_progress(app: &AppHandle, event: BackupProgressEvent) {
    // Best-effort: UI may have no listener; never fail the backup for emit errors.
    let _ = app.emit("backup-progress", &event);
}

fn order_upload_results(
    mut completed: Vec<(usize, BackupUploadTargetResult)>,
) -> Vec<BackupUploadTargetResult> {
    completed.sort_by_key(|(index, _)| *index);
    completed.into_iter().map(|(_, target)| target).collect()
}

// ===== Manifest (internal + serialized into zip) =====

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format_version: u32,
    app_version: String,
    created_at: String,
    platform: String,
    encrypted: bool,
    unit_ids: Vec<String>,
    contains_secrets: bool,
    sources: Vec<ManifestSource>,
    exclusions: Vec<String>,
    warnings: Vec<String>,
    checksums: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestSource {
    id: String,
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    env_id: Option<String>,
    items: Vec<ManifestItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestItem {
    path: String,
    origin: String,
    bytes: u64,
}

#[derive(Debug, Clone)]
struct FileEntry {
    /// Absolute path on disk
    source: PathBuf,
    /// Path inside the zip (and manifest)
    archive_path: String,
    /// Display origin (tilde-expanded style)
    origin: String,
    unit_id: String,
    bytes: u64,
    secrets: bool,
}

// ===== Settings passthrough =====

pub fn get_backup_settings() -> Result<BackupSettings, String> {
    config::load_backup_settings()
}

pub fn update_backup_settings(settings: BackupSettings) -> Result<BackupSettings, String> {
    // 前端手动路径 DTO 不含 auto 段（serde 缺省为关闭）：在配置锁内读出现状、
    // 保留磁盘上的自动备份段（口令密文 + 运行状态）后整体写回，避免保存路径
    // 设置时把自动备份覆盖掉，也避免与调度线程的状态回写互相踩踏。
    config::update_backup_settings_atomic(|current| {
        Ok(BackupSettings {
            auto: current.auto,
            ..settings
        })
    })
}

// ===== List units =====

pub fn list_backup_units() -> Result<Vec<BackupUnitNode>, String> {
    let mut roots = Vec::new();

    roots.push(build_app_unit());
    roots.push(build_agents_group());

    Ok(roots)
}

fn build_app_unit() -> BackupUnitNode {
    let dir = match config::app_dir() {
        Ok(d) => d,
        Err(e) => {
            return BackupUnitNode {
                id: "app:octopus".into(),
                label: "Octopus 应用数据".into(),
                kind: "app".into(),
                available: false,
                selected_by_default: false,
                contains_secrets: true,
                estimated_bytes: 0,
                path_summary: String::new(),
                warnings: vec![e],
                children: vec![],
            };
        }
    };

    let config_p = dir.join("config.json");
    let db_p = dir.join("agents.db");
    let skills_p = dir.join("skills");

    let mut children = vec![
        leaf_unit(
            "app:octopus:config",
            "config.json（含 secretsKey）",
            "app",
            config_p.exists(),
            true,
            true,
            file_size(&config_p),
            display_path(&config_p),
            if config_p.exists() {
                vec!["包含加密主密钥 secretsKey".into()]
            } else {
                vec![]
            },
        ),
        leaf_unit(
            "app:octopus:db",
            "agents.db（MCP / 环境 / WebDAV 元数据）",
            "app",
            db_p.exists(),
            true,
            true,
            file_size(&db_p),
            display_path(&db_p),
            vec![],
        ),
        leaf_unit(
            "app:octopus:skills",
            "Skills 库",
            "app",
            skills_p.is_dir(),
            true,
            false,
            dir_size_capped(&skills_p),
            display_path(&skills_p),
            vec![],
        ),
    ];

    let available = children.iter().any(|c| c.available);
    let estimated_bytes: u64 = children.iter().map(|c| c.estimated_bytes).sum();
    let contains_secrets = children.iter().any(|c| c.contains_secrets);
    // Parent selected_by_default if any child is
    for c in &mut children {
        if !c.available {
            c.selected_by_default = false;
        }
    }

    BackupUnitNode {
        id: "app:octopus".into(),
        label: "Octopus 应用数据".into(),
        kind: "app".into(),
        available,
        selected_by_default: available,
        contains_secrets,
        estimated_bytes,
        path_summary: display_path(&dir),
        warnings: if available {
            vec!["备份 config.json 会导出 secretsKey，请优先使用口令加密".into()]
        } else {
            vec![]
        },
        children,
    }
}

fn build_agents_group() -> BackupUnitNode {
    let agents_list = db::load_agents().unwrap_or_else(|_| sniff::sniff_agents());
    let found: HashMap<String, sniff::SniffResult> = agents_list
        .into_iter()
        .map(|a| (a.name.clone(), a))
        .collect();

    let claude_envs = db::load_claude_environment_rows().unwrap_or_default();
    let codex_envs = db::load_codex_environment_rows().unwrap_or_default();

    let mut children = Vec::new();
    let mut seen_shared: HashSet<String> = HashSet::new();

    for spec in agents::agents() {
        // 共享物理根的 agent 只建一个单元（shared_root 相同者跳过后续）
        if let Some(shared) = spec.shared_root {
            if !seen_shared.insert(shared.to_string()) {
                continue;
            }
        }

        let sniff = found.get(spec.name);
        let is_found = sniff.map(|s| s.found).unwrap_or(false)
            || sniff.map(|s| !s.config_dirs.is_empty()).unwrap_or(false);

        match spec.name {
            "claude-code" => {
                children.push(build_claude_agent_unit(spec, is_found, &claude_envs));
            }
            "codex" => {
                children.push(build_codex_agent_unit(spec, is_found, &codex_envs));
            }
            _ => {
                children.push(build_generic_agent_unit(
                    spec.name,
                    spec.display_name,
                    spec,
                    is_found,
                    sniff,
                ));
            }
        }
    }

    let available = children.iter().any(|c| c.available);
    let estimated_bytes: u64 = children.iter().map(|c| c.estimated_bytes).sum();

    BackupUnitNode {
        id: "agents".into(),
        label: "Agent 配置".into(),
        kind: "group".into(),
        available,
        selected_by_default: available,
        contains_secrets: children.iter().any(|c| c.contains_secrets),
        estimated_bytes,
        path_summary: format!(
            "{} 个可备份",
            children.iter().filter(|c| c.available).count()
        ),
        warnings: vec![],
        children,
    }
}

fn build_claude_agent_unit(
    spec: &AgentSpec,
    is_found: bool,
    envs: &[crate::claude_env::ClaudeEnvironmentRow],
) -> BackupUnitNode {
    let mut children = Vec::new();
    let home = dirs::home_dir();

    // default env
    let default_dir = home.as_ref().map(|h| h.join(".claude"));
    let global_mcp = home.as_ref().map(|h| h.join(".claude.json"));
    let def_bytes = estimate_claude_env_bytes(default_dir.as_deref(), global_mcp.as_deref(), true);
    let default_label = match (&default_dir, &global_mcp) {
        (Some(dir), Some(mcp)) => {
            format!("默认环境 ({} + {})", display_path(dir), display_path(mcp))
        }
        _ => "默认环境".to_string(),
    };
    children.push(leaf_unit(
        "agent:claude-code:env:default",
        &default_label,
        "agent-env",
        is_found || default_dir.as_ref().map(|p| p.exists()).unwrap_or(false),
        true,
        true,
        def_bytes,
        default_dir
            .as_ref()
            .map(|p| display_path(p))
            .unwrap_or_default(),
        vec![],
    ));

    for env in envs {
        if env.id == "default" || env.is_default {
            continue;
        }
        let dir = PathBuf::from(&env.config_dir);
        let exists = dir.is_dir();
        let bytes = estimate_claude_env_bytes(Some(&dir), Some(&dir.join(".claude.json")), false);
        children.push(leaf_unit(
            &format!("agent:claude-code:env:{}", env.id),
            &format!("{} ({})", env.name, display_path(&dir)),
            "agent-env",
            exists,
            exists,
            true,
            bytes,
            display_path(&dir),
            if exists {
                vec![]
            } else {
                vec!["环境目录不存在".into()]
            },
        ));
    }

    let available = children.iter().any(|c| c.available);
    BackupUnitNode {
        id: "agent:claude-code".into(),
        label: spec.display_name.to_string(),
        kind: "agent".into(),
        available,
        selected_by_default: available,
        contains_secrets: true,
        estimated_bytes: children.iter().map(|c| c.estimated_bytes).sum(),
        path_summary: match (&default_dir, &global_mcp) {
            (Some(dir), Some(mcp)) => format!("{} · {}", display_path(dir), display_path(mcp)),
            _ => String::new(),
        },
        warnings: if is_found {
            vec![]
        } else {
            vec!["未扫描到安装路径，仍可备份已存在的配置目录".into()]
        },
        children,
    }
}

fn build_codex_agent_unit(
    spec: &AgentSpec,
    is_found: bool,
    envs: &[crate::codex_env::CodexEnvironmentRow],
) -> BackupUnitNode {
    let mut children = Vec::new();
    let home = dirs::home_dir();
    let default_dir = home.as_ref().map(|h| h.join(".codex"));
    let default_label = default_dir
        .as_ref()
        .map(|p| format!("默认环境 ({})", display_path(p)))
        .unwrap_or_else(|| "默认环境".to_string());

    children.push(leaf_unit(
        "agent:codex:env:default",
        &default_label,
        "agent-env",
        is_found || default_dir.as_ref().map(|p| p.exists()).unwrap_or(false),
        true,
        true,
        estimate_codex_env_bytes(default_dir.as_deref()),
        default_dir
            .as_ref()
            .map(|p| display_path(p))
            .unwrap_or_default(),
        vec![],
    ));

    for env in envs {
        if env.id == "default" || env.is_default {
            continue;
        }
        let dir = PathBuf::from(&env.config_dir);
        let exists = dir.is_dir();
        children.push(leaf_unit(
            &format!("agent:codex:env:{}", env.id),
            &format!("{} ({})", env.name, display_path(&dir)),
            "agent-env",
            exists,
            exists,
            true,
            estimate_codex_env_bytes(Some(&dir)),
            display_path(&dir),
            if exists {
                vec![]
            } else {
                vec!["环境目录不存在".into()]
            },
        ));
    }

    let available = children.iter().any(|c| c.available);
    BackupUnitNode {
        id: "agent:codex".into(),
        label: spec.display_name.to_string(),
        kind: "agent".into(),
        available,
        selected_by_default: available,
        contains_secrets: true,
        estimated_bytes: children.iter().map(|c| c.estimated_bytes).sum(),
        path_summary: default_dir
            .as_ref()
            .map(|p| display_path(p))
            .unwrap_or_default(),
        warnings: vec![],
        children,
    }
}

fn build_generic_agent_unit(
    id_name: &str,
    label: &str,
    spec: &AgentSpec,
    is_found: bool,
    sniff: Option<&sniff::SniffResult>,
) -> BackupUnitNode {
    let mut paths = Vec::new();
    let mut bytes = 0u64;
    let mut secrets = false;

    // MCP file
    if let Ok(mcp) = mcp_config::resolve_mcp_path(spec.name) {
        if mcp.is_file() {
            bytes = bytes.saturating_add(file_size(&mcp));
            paths.push(display_path(&mcp));
            secrets = true;
        }
    }

    // config dirs + skills
    let config_dirs: Vec<PathBuf> = if let Some(s) = sniff {
        s.config_dirs.iter().map(PathBuf::from).collect()
    } else {
        spec.config_paths
            .iter()
            .filter_map(|p| expand_home(p))
            .collect()
    };

    for root in &config_dirs {
        if !root.exists() {
            continue;
        }
        paths.push(display_path(root));
        for skill_rel in spec.skills_roots {
            if let Some(sk) = expand_home(skill_rel) {
                if sk.is_dir() {
                    bytes = bytes.saturating_add(dir_size_capped(&sk));
                }
            }
        }
        // OpenCode auth（配置目录外）与 Pi 家族 / MiniMax Code 的 auth、模型文件
        if matches!(
            spec.name,
            "opencode" | "pi" | "oh-my-pi" | "omo" | "minimax-code"
        ) {
            if let Some(auth) = agent_auth_path(spec.name) {
                if auth.is_file() {
                    bytes = bytes.saturating_add(file_size(&auth));
                    paths.push(display_path(&auth));
                    secrets = true;
                }
            }
            for f in agent_model_files(spec.name) {
                if f.is_file() {
                    bytes = bytes.saturating_add(file_size(&f));
                    paths.push(display_path(&f));
                }
            }
        }
    }

    // antigravity：配置目录收窄到 `~/.gemini/config` 后，注册表没登记的本地主配置、
    // 全局提示词、hooks 与项目授信仍需在备份内；CLI 数据目录（会话/记忆/二进制）不收。
    if spec.name == "antigravity" {
        for item in antigravity_config_backup_items() {
            let exists = if item.dir {
                item.source.is_dir()
            } else {
                item.source.is_file()
            };
            if !exists {
                continue;
            }
            bytes = bytes.saturating_add(if item.dir {
                dir_size_capped(&item.source)
            } else {
                file_size(&item.source)
            });
            // 配置目录本身已经进摘要，目录内的文件不再重复列一遍。
            if !config_dirs.iter().any(|dir| item.source.starts_with(dir)) {
                paths.push(display_path(&item.source));
            }
            if item.secrets {
                secrets = true;
            }
        }
    }

    // claude-desktop special
    if spec.name == "claude-desktop" {
        if let Ok(mcp) = mcp_config::resolve_mcp_path("claude-desktop") {
            if mcp.is_file() {
                bytes = bytes.saturating_add(file_size(&mcp));
                paths.push(display_path(&mcp));
                secrets = true;
            }
        }
    }

    let path_exists = mcp_config::resolve_mcp_path(spec.name)
        .map(|p| p.exists())
        .unwrap_or(false)
        || config_dirs.iter().any(|d| d.exists())
        || !paths.is_empty();
    let available = path_exists;
    BackupUnitNode {
        id: format!("agent:{}", id_name),
        label: label.to_string(),
        kind: "agent".into(),
        available,
        selected_by_default: is_found && available,
        contains_secrets: secrets
            || matches!(
                spec.name,
                "opencode" | "codex" | "pi" | "oh-my-pi" | "omo" | "minimax-code"
            ),
        estimated_bytes: bytes,
        path_summary: paths.into_iter().take(3).collect::<Vec<_>>().join(" · "),
        warnings: if is_found {
            vec![]
        } else if available {
            vec!["未在 Agent 页中标记为已安装，但检测到配置文件".into()]
        } else {
            vec!["未检测到配置".into()]
        },
        children: vec![],
    }
}

fn leaf_unit(
    id: &str,
    label: &str,
    kind: &str,
    available: bool,
    selected: bool,
    secrets: bool,
    bytes: u64,
    path_summary: String,
    warnings: Vec<String>,
) -> BackupUnitNode {
    BackupUnitNode {
        id: id.to_string(),
        label: label.to_string(),
        kind: kind.to_string(),
        available,
        selected_by_default: selected && available,
        contains_secrets: secrets,
        estimated_bytes: bytes,
        path_summary,
        warnings,
        children: vec![],
    }
}

// ===== Path resolvers =====

fn expand_home(path: &str) -> Option<PathBuf> {
    if path.starts_with("~/") {
        let home = dirs::home_dir()?;
        return Some(home.join(&path[2..]));
    }
    if path == "~" {
        return dirs::home_dir();
    }
    Some(PathBuf::from(path))
}

fn display_path(path: &Path) -> String {
    platform::display_path(&path.to_string_lossy())
}

/// 注册表管不到的单个备份项：源路径 + 归档相对路径（相对 `files/agent/<name>/`）。
struct AgentBackupItem {
    source: PathBuf,
    archive: &'static str,
    /// `true` 表示按目录递归收集，`false` 表示只收单个文件。
    dir: bool,
    /// 是否含密钥：为真时未设口令且未勾选风险确认会拒绝明文上传。
    secrets: bool,
}

/// Antigravity 备份白名单：只收官方共享配置目录 `~/.gemini/config` 下的配置文件与
/// 尚未迁移的根目录旧提示词。
///
/// MCP 文件与 Skills 根不在此表内 —— 它们由注册表解析
/// （`mcp_config::resolve_mcp_path` / `spec.skills_roots`），避免路径写死两处。
///
/// **不收 `~/.gemini/antigravity-cli`**：会话（`conversations`）、Agent 记忆（`brain`）、
/// CLI 二进制（`bin`/`builtin`）与活着的 SQLite（`conversation_summaries.db`，其 WAL 已被
/// `is_excluded` 排除，拷出来也是缺最新提交的旧快照）都不进备份。这与本项目「不备份 Agent
/// 会话/历史」的既有口径一致（参见 `is_excluded` 对 Codex `sessions`/`history.jsonl` 的处理）。
fn antigravity_config_backup_items() -> Vec<AgentBackupItem> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let config = home.join(".gemini/config");
    vec![
        // 本地主配置（本机 0600）：含登录态与首选项，按敏感文件登记。
        AgentBackupItem {
            source: config.join("config.json"),
            archive: "config.json",
            dir: false,
            secrets: true,
        },
        // 全局提示词：用户手写内容，丢了最不可恢复。
        AgentBackupItem {
            source: config.join("AGENTS.md"),
            archive: "AGENTS.md",
            dir: false,
            secrets: false,
        },
        // 自定义 hooks（`hooks.json.bak` 是备份残留，不收）。
        AgentBackupItem {
            source: config.join("hooks.json"),
            archive: "hooks.json",
            dir: false,
            secrets: false,
        },
        // 项目授权/授信记录：收了恢复后不必逐项目重新授信。
        AgentBackupItem {
            source: config.join("projects"),
            archive: "projects",
            dir: true,
            secrets: false,
        },
        // 尚未迁移的旧全局提示词：迁移失败时它是唯一副本，几十字节，照收。
        // 归档名加 legacy- 前缀，避开与新位置 `AGENTS.md` 的路径冲突。
        AgentBackupItem {
            source: home.join(".gemini/AGENTS.md"),
            archive: "legacy-AGENTS.md",
            dir: false,
            secrets: false,
        },
    ]
}

/// 配置目录之外的 auth.json：OpenCode 存于 `~/.local/share/opencode`；
/// Pi / Oh-My-Pi / OmO 的 auth 在 agent 目录内，但仍统一登记以便清单与打包。
fn agent_auth_path(agent_name: &str) -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    Some(match agent_name {
        "opencode" => home.join(".local/share/opencode/auth.json"),
        "pi" => home.join(".pi/agent/auth.json"),
        "oh-my-pi" => home.join(".omp/agent/auth.json"),
        "omo" => home.join(".omo/agent/auth.json"),
        _ => return None,
    })
}

/// Pi 家族的供应商/默认模型文件（不随 MCP 文件打包，需单独纳入备份）。
fn agent_model_files(agent_name: &str) -> Vec<PathBuf> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    match agent_name {
        "pi" => vec![
            home.join(".pi/agent/models.json"),
            home.join(".pi/agent/settings.json"),
        ],
        // Oh-My-Pi：模型文件可能为 models.yml / models.yaml / 旧版 models.json，
        // 默认模型与其它配置在 config.yml / config.yaml；只纳入实际存在的文件。
        "oh-my-pi" => vec![
            home.join(".omp/agent/models.yml"),
            home.join(".omp/agent/models.yaml"),
            home.join(".omp/agent/models.json"),
            home.join(".omp/agent/config.yml"),
            home.join(".omp/agent/config.yaml"),
        ],
        // MiniMax Code：供应商、模型、默认模型与明文 API Key 都在同一个文件里。
        "minimax-code" => vec![home.join(".minimax/config.yaml")],
        // OmO Native 与 Pi 同一 senpi 引擎 schema；另含主配置 omo.jsonc（旧版 omo.json 兜底）。
        "omo" => vec![
            home.join(".omo/agent/models.json"),
            home.join(".omo/agent/settings.jsonc"),
            home.join(".omo/agent/settings.json"),
            home.join(".omo/omo.jsonc"),
            home.join(".omo/omo.json"),
        ],
        _ => Vec::new(),
    }
}

// ===== Size helpers =====

fn file_size(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn dir_size_capped(path: &Path) -> u64 {
    if !path.is_dir() {
        return 0;
    }
    let mut total = 0u64;
    for entry in WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if entry.file_type().is_file() {
            if is_excluded(entry.path()) {
                continue;
            }
            let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if len > MAX_FILE_BYTES {
                continue;
            }
            total = total.saturating_add(len);
        }
    }
    total
}

fn estimate_claude_env_bytes(
    config_dir: Option<&Path>,
    mcp_json: Option<&Path>,
    include_global_mcp: bool,
) -> u64 {
    let mut n = 0u64;
    if let Some(d) = config_dir {
        n = n.saturating_add(file_size(&d.join("settings.json")));
        n = n.saturating_add(dir_size_capped(&d.join("skills")));
        if !include_global_mcp {
            n = n.saturating_add(file_size(&d.join(".claude.json")));
        }
    }
    if include_global_mcp {
        if let Some(m) = mcp_json {
            n = n.saturating_add(file_size(m));
        }
    }
    n
}

fn estimate_codex_env_bytes(config_dir: Option<&Path>) -> u64 {
    let Some(d) = config_dir else { return 0 };
    let mut n = 0u64;
    for name in ["config.toml", "AGENTS.md", "auth.json"] {
        n = n.saturating_add(file_size(&d.join(name)));
    }
    n = n.saturating_add(dir_size_capped(&d.join("skills")));
    n
}

// ===== Exclusion =====

fn is_excluded(path: &Path) -> bool {
    let s = path.to_string_lossy();
    let lower = s.to_ascii_lowercase();
    if lower.ends_with(".ds_store") {
        return true;
    }
    if lower.ends_with(".log") {
        return true;
    }
    if lower.contains("/logs/") || lower.ends_with("/logs") {
        return true;
    }
    if lower.contains("/cache/") || lower.ends_with("/cache") {
        return true;
    }
    if lower.contains("/sessions/") || lower.ends_with("/sessions") {
        return true;
    }
    if lower.contains("/ipc/") || lower.ends_with("/ipc") {
        return true;
    }
    if lower.contains("/.tmp/")
        || lower.contains("/tmp/")
            && (lower.contains("octopus-backup") || lower.contains("agentbuddy-backup"))
    {
        // don't exclude our own staging via generic tmp
    }
    if lower.ends_with(".sqlite")
        || lower.ends_with(".sqlite3")
        || lower.contains(".sqlite-")
        || lower.ends_with(".db-wal")
        || lower.ends_with(".db-shm")
    {
        // agents.db under app is explicit include — only exclude when path has sessions etc.
        // For agent trees we exclude sqlite; app db is added as a single file not via walk.
        // App SQLite is added as a single explicit file, not via agent-tree walk.
        // Match both legacy ~/.octopus and platform app-data locations.
        let is_app_db = s.contains(".octopus/agents.db")
            || s.contains(".octopus\\agents.db")
            || s.ends_with("Octopus/agents.db")
            || s.ends_with("Octopus\\agents.db")
            || path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n == "agents.db")
                .unwrap_or(false)
                && (s.to_ascii_lowercase().contains("octopus")
                    || s.to_ascii_lowercase().contains("agentbuddy"));
        if !is_app_db {
            // walking agent dirs: exclude
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.ends_with(".sqlite")
                || name.ends_with(".sqlite3")
                || name.contains(".sqlite")
                || name == "history.jsonl"
            {
                return true;
            }
        }
    }
    if path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n == "history.jsonl")
        .unwrap_or(false)
    {
        return true;
    }
    // exclude logs directory name components
    for comp in path.components() {
        if let std::path::Component::Normal(os) = comp {
            let n = os.to_string_lossy().to_ascii_lowercase();
            if matches!(
                n.as_str(),
                "logs" | "cache" | "sessions" | "ipc" | ".tmp" | "node_modules"
            ) {
                return true;
            }
        }
    }
    false
}

fn path_allowed_for_custom(path: &Path) -> bool {
    let Ok(canon) = path.canonicalize() else {
        // may not exist yet for conf path display; allow absolute / home-relative forms
        let s = path.to_string_lossy();
        if s.starts_with('~') {
            return true;
        }
        #[cfg(windows)]
        {
            // Drive-letter absolute path, e.g. C:\...
            let bytes = s.as_bytes();
            if bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && (bytes[2] == b'\\' || bytes[2] == b'/')
            {
                // Still block obvious system roots even before canonicalize
                let lower = s.to_ascii_lowercase().replace('/', "\\");
                if lower.starts_with("c:\\windows")
                    || lower.starts_with("c:\\program files")
                    || lower.starts_with("c:\\programdata")
                {
                    return false;
                }
                return true;
            }
            return false;
        }
        #[cfg(not(windows))]
        {
            return s.starts_with('/');
        }
    };
    if let Some(home) = dirs::home_dir() {
        if canon.starts_with(&home) {
            return true;
        }
    }
    // Octopus app data (may sit outside home on Windows LOCALAPPDATA)
    if let Ok(app) = crate::config::app_dir() {
        if canon.starts_with(&app) {
            return true;
        }
    }
    #[cfg(windows)]
    {
        // Default deny system directories; allow nothing outside home/appdata unless
        // it is clearly under the user profile via env-expanded forms already covered.
        let s = canon
            .to_string_lossy()
            .to_ascii_lowercase()
            .replace('/', "\\");
        if s.starts_with("c:\\windows")
            || s.contains("\\windows\\")
            || s.starts_with("c:\\program files")
            || s.starts_with("c:\\programdata")
        {
            return false;
        }
        // Allow LocalAppData / AppData trees for agent configs that live there.
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if canon.starts_with(Path::new(&local)) {
                return true;
            }
        }
        if let Ok(roam) = std::env::var("APPDATA") {
            if canon.starts_with(Path::new(&roam)) {
                return true;
            }
        }
        return false;
    }
    #[cfg(not(windows))]
    {
        let allowed_prefixes = ["/opt/", "/usr/local/", "/etc/", "/private/etc/"];
        let s = canon.to_string_lossy();
        return allowed_prefixes.iter().any(|p| s.starts_with(p));
    }
}

// ===== Collect + run =====

pub fn run_backup_upload(
    app: AppHandle,
    payload: BackupRunPayload,
) -> Result<BackupRunResult, String> {
    let _run_guard =
        try_acquire_run_lock().ok_or_else(|| "已有备份正在进行，请稍后再试".to_string())?;
    execute_backup(app, payload, Some(TRIGGER_MANUAL.to_string()))
}

/// 备份执行内核：收集 → 打包 → 加密 → 多目标并发上传 → 远端清理。
/// 手动 command 与自动备份调度共用；调用方需先持有
/// [`try_acquire_run_lock`]。`trigger` 写入进度事件供前端区分手动/自动。
pub(crate) fn execute_backup(
    app: AppHandle,
    payload: BackupRunPayload,
    trigger: Option<String>,
) -> Result<BackupRunResult, String> {
    let settings = config::load_backup_settings()?;
    let unit_ids: HashSet<String> = payload
        .unit_ids
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    if unit_ids.is_empty() {
        return Err("请先选择备份范围".to_string());
    }
    if payload.webdav_connection_ids.is_empty() {
        return Err("请至少选择一个 WebDAV 目标".to_string());
    }

    let upload_ids: Vec<String> = payload
        .webdav_connection_ids
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if upload_ids.is_empty() {
        return Err("请至少选择一个 WebDAV 目标".to_string());
    }

    // 显式口令优先；未传显式口令但选择「用已存口令加密」时，由后端解密共享口令
    // （前端口令不可回读，无法直接传递）。
    let explicit_passphrase = payload
        .passphrase
        .as_ref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let passphrase_preview = match explicit_passphrase {
        Some(p) => Some(p),
        None => {
            if payload.use_stored_passphrase {
                Some(crate::backup_schedule::load_stored_passphrase()?)
            } else {
                None
            }
        }
    };
    // Overall steps: collect + zip + [encrypt] + each upload + finalize
    let total_steps: u32 =
        2 + if passphrase_preview.is_some() { 1 } else { 0 } + upload_ids.len() as u32 + 1;
    let mut step: u32 = 0;
    let mut advance =
        |app: &AppHandle, phase: &str, message: String, connection_id: Option<String>| {
            step = step.saturating_add(1);
            emit_backup_progress(
                app,
                BackupProgressEvent {
                    phase: phase.to_string(),
                    current: step.min(total_steps),
                    total: total_steps,
                    message,
                    connection_id,
                    trigger: trigger.clone(),
                    ok: None,
                },
            );
        };

    advance(&app, "collect", "正在收集备份文件…".into(), None);

    let mut warnings = Vec::new();
    let sync_guard = crate::provider_sync::lock()?;
    let entries = collect_entries(&unit_ids, &mut warnings)?;
    if entries.is_empty() {
        return Err("所选范围内没有可备份的文件".to_string());
    }

    let contains_secrets = entries.iter().any(|e| e.secrets)
        || unit_ids.iter().any(|id| {
            id.starts_with("app:octopus") || id.starts_with("tool:") || id.starts_with("agent:")
        });

    let passphrase = passphrase_preview;

    if passphrase.is_none() && contains_secrets && !payload.acknowledge_plaintext_secrets {
        return Err(
            "备份包可能包含密钥（API Key / OAuth / secretsKey）。请设置口令加密，或勾选「我已知晓风险」后继续"
                .to_string(),
        );
    }

    // 文件名时间戳：yyyyMMddHHmmss（无分隔符，便于排序与去重）。
    // 自动备份用独立前缀 octopus-auto-backup-*，落在远端 auto/ 子目录，
    // 与手动备份互不影响保留窗口。
    let stamp = Local::now().format("%Y%m%d%H%M%S").to_string();
    let base_name = if trigger.as_deref() == Some(TRIGGER_AUTO) {
        format!("octopus-auto-backup-{}", stamp)
    } else {
        format!("octopus-backup-{}", stamp)
    };
    let encrypted = passphrase.is_some();
    let archive_file_name = if encrypted {
        format!("{}.abenc", base_name)
    } else {
        format!("{}.zip", base_name)
    };

    advance(
        &app,
        "zip",
        format!("正在打包 {} 个文件…", entries.len()),
        None,
    );

    // staging
    let staging = std::env::temp_dir().join(format!(
        "octopus-backup-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&staging).map_err(|e| format!("创建临时目录失败: {}", e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&staging, fs::Permissions::from_mode(0o700));
    }

    let zip_path = staging.join(format!("{}.zip", base_name));
    let unit_list: Vec<String> = unit_ids.iter().cloned().collect();
    build_zip(
        &zip_path,
        &entries,
        &unit_list,
        contains_secrets,
        encrypted,
        &warnings,
    )?;

    drop(sync_guard);
    let final_path = if let Some(ref pass) = passphrase {
        advance(&app, "encrypt", "正在加密备份包…".into(), None);
        let zip_bytes = fs::read(&zip_path).map_err(|e| format!("读取 zip 失败: {}", e))?;
        let enc = crypto::encrypt_backup_blob(pass, &zip_bytes)?;
        let out = staging.join(&archive_file_name);
        fs::write(&out, &enc).map_err(|e| format!("写入加密备份失败: {}", e))?;
        let _ = fs::remove_file(&zip_path);
        out
    } else {
        zip_path
    };

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&final_path, fs::Permissions::from_mode(0o600));
    }

    let archive_bytes = file_size(&final_path);

    // remote dir: 用户指定的上传目录（默认 Octopus）；不存在时由 WebDAV MKCOL 逐级创建。
    // 备份文件直接落在该目录下，不再分子目录。
    let prefix = payload
        .remote_prefix
        .as_ref()
        .map(|s| s.trim().trim_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let s = settings
                .default_remote_dir
                .trim()
                .trim_matches('/')
                .to_string();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        })
        .unwrap_or_else(|| "Octopus".to_string());
    // 拒绝路径穿越
    if prefix.split('/').any(|p| p == "..") {
        return Err("上传目录不允许包含 ..".to_string());
    }
    let rel_dir = prefix;

    // 多目标并发上传（最多 UPLOAD_CONCURRENCY 路），各目标独立上传 + 清理旧备份。
    let display_names: Vec<String> = upload_ids
        .iter()
        .map(|cid| {
            db::get_webdav_connection_row(cid)
                .ok()
                .flatten()
                .map(|r| r.name)
                .unwrap_or_else(|| cid.clone())
        })
        .collect();
    advance(
        &app,
        "upload",
        if upload_ids.len() > 1 {
            format!(
                "正在并发上传到 {} 个 WebDAV（最多 {} 路并发）…",
                upload_ids.len(),
                UPLOAD_CONCURRENCY.min(upload_ids.len())
            )
        } else {
            format!("正在上传到 {}…", display_names[0])
        },
        None,
    );

    // 并发段需要直接读写 step，先结束 advance 闭包对 step 的可变借用。
    drop(advance);

    let base_step = step;
    let total_targets = upload_ids.len() as u32;
    let (tx, rx) = mpsc::channel::<(usize, BackupUploadTargetResult, Vec<String>)>();
    let next = std::sync::Mutex::new(0usize);
    let mut completed_targets = Vec::with_capacity(upload_ids.len());
    std::thread::scope(|s| {
        let worker_n = UPLOAD_CONCURRENCY.min(upload_ids.len());
        for _ in 0..worker_n {
            s.spawn(|| loop {
                let idx = {
                    let mut g = next.lock().expect("上传任务队列锁异常");
                    let i = *g;
                    *g += 1;
                    i
                };
                if idx >= upload_ids.len() {
                    break;
                }
                let cid = &upload_ids[idx];
                let name = &display_names[idx];
                let res = match webdav::upload_file_for_connection(
                    cid,
                    &rel_dir,
                    &archive_file_name,
                    &final_path,
                ) {
                    Ok((up_name, remote)) => {
                        // Keep only the newest N archives in this remote dir.
                        let mut warns = Vec::new();
                        match webdav::prune_old_backups_for_connection(
                            cid,
                            &rel_dir,
                            webdav::BACKUP_REMOTE_KEEP,
                        ) {
                            Ok(prune_warns) => {
                                for w in prune_warns {
                                    warns.push(format!("[{}] {}", up_name, w));
                                }
                            }
                            Err(e) => {
                                warns.push(format!("[{}] 清理旧备份失败: {}", up_name, e));
                            }
                        }
                        (
                            BackupUploadTargetResult {
                                connection_id: cid.to_string(),
                                name: up_name,
                                ok: true,
                                message: format!(
                                    "上传成功（远程仅保留最新 {} 份）",
                                    webdav::BACKUP_REMOTE_KEEP
                                ),
                                remote_path: remote,
                            },
                            warns,
                        )
                    }
                    Err(e) => (
                        BackupUploadTargetResult {
                            connection_id: cid.to_string(),
                            name: name.clone(),
                            ok: false,
                            message: e,
                            remote_path: String::new(),
                        },
                        Vec::new(),
                    ),
                };
                let _ = tx.send((idx, res.0, res.1));
            });
        }
        // 主线程接收结果并按完成进度推进 UI
        for finished in 1..=upload_ids.len() {
            let (idx, target, prune_warns) = rx.recv().expect("上传线程异常退出");
            warnings.extend(prune_warns);
            let finished = finished as u32;
            step = base_step + finished;
            emit_backup_progress(
                &app,
                BackupProgressEvent {
                    phase: "upload".to_string(),
                    ok: None,
                    current: step.min(total_steps),
                    total: total_steps,
                    message: if target.ok {
                        format!("已上传到 {}（{}/{}）", target.name, finished, total_targets)
                    } else {
                        format!(
                            "上传到 {} 失败（{}/{}）：{}",
                            target.name, finished, total_targets, target.message
                        )
                    },
                    connection_id: Some(upload_ids[idx].clone()),
                    trigger: trigger.clone(),
                },
            );
            completed_targets.push((idx, target));
        }
    });

    // 接收进度时通道中的结果已被消费；直接使用当时保存的结果生成最终汇总。
    let targets = order_upload_results(completed_targets);
    debug_assert_eq!(targets.len(), upload_ids.len());

    let any_ok = targets.iter().any(|t| t.ok);

    step = step.saturating_add(1);
    emit_backup_progress(
        &app,
        BackupProgressEvent {
            phase: "finalize".into(),
            current: step.min(total_steps),
            total: total_steps,
            message: "正在清理临时文件…".into(),
            connection_id: None,
            trigger: trigger.clone(),
            ok: None,
        },
    );

    // Always drop staging — never keep a local copy of the archive.
    let _ = fs::remove_dir_all(&staging);

    let success_n = targets.iter().filter(|t| t.ok).count();
    let fail_n = targets.len() - success_n;
    let message = if any_ok && fail_n == 0 {
        format!(
            "备份完成：已上传到 {} 个 WebDAV（{}，{}；每目标最多保留 {} 份）",
            success_n,
            archive_file_name,
            format_bytes(archive_bytes),
            webdav::BACKUP_REMOTE_KEEP
        )
    } else if any_ok {
        format!(
            "备份部分成功：{}/{} 个目标上传成功（{}）",
            success_n,
            targets.len(),
            archive_file_name
        )
    } else {
        format!("备份已打包但全部上传失败（{}）", archive_file_name)
    };

    // Final tick: ensure bar reaches 100% with summary text
    emit_backup_progress(
        &app,
        BackupProgressEvent {
            phase: "finalize".into(),
            current: total_steps,
            total: total_steps,
            message: message.clone(),
            connection_id: None,
            trigger,
            ok: Some(any_ok),
        },
    );

    Ok(BackupRunResult {
        ok: any_ok,
        archive_file_name,
        archive_bytes,
        encrypted,
        targets,
        warnings,
        message,
    })
}

// ===== Remote list + restore =====

fn resolve_remote_prefix(
    payload_prefix: &Option<String>,
    settings: &BackupSettings,
) -> Result<String, String> {
    let prefix = payload_prefix
        .as_ref()
        .map(|s| s.trim().trim_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let s = settings
                .default_remote_dir
                .trim()
                .trim_matches('/')
                .to_string();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        })
        .unwrap_or_else(|| "Octopus".to_string());
    if prefix.split('/').any(|p| p == "..") {
        return Err("上传目录不允许包含 ..".to_string());
    }
    Ok(prefix)
}

pub fn list_remote_backups(
    payload: ListRemoteBackupsPayload,
) -> Result<Vec<RemoteBackupItem>, String> {
    let settings = config::load_backup_settings()?;
    let rel_dir = resolve_remote_prefix(&payload.remote_prefix, &settings)?;
    let cid = payload.connection_id.trim();
    if cid.is_empty() {
        return Err("请选择 WebDAV 连接".to_string());
    }
    let entries = webdav::list_remote_dir_for_connection(cid, &rel_dir)?;
    let mut items: Vec<RemoteBackupItem> = entries
        .into_iter()
        .filter(|e| !e.is_collection && webdav::is_backup_archive_name(&e.name))
        .map(|e| RemoteBackupItem {
            encrypted: e.name.ends_with(".abenc"),
            name: e.name,
            bytes: e.bytes,
            last_modified: e.last_modified,
        })
        .collect();
    // Newest first (filename stamp yyyyMMddHHmmss)
    items.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(items)
}

/// Expand display placeholders (`~/…`、Windows `%USERPROFILE%` / `%APPDATA%` / …)
/// back into real paths; absolute paths pass through.
fn expand_origin_path(origin: &str) -> Result<PathBuf, String> {
    let o = origin.trim();
    if o.is_empty() {
        return Err("manifest 条目 origin 为空".to_string());
    }
    platform::expand_home(o)
}

/// Safety: restored absolute paths must stay under $HOME / /opt / /usr/local / /etc.
fn restore_path_allowed(path: &Path) -> bool {
    // Prefer checking the would-be absolute path; if parent does not exist yet,
    // walk up to an existing ancestor and re-join the relative tail.
    let candidate = match path.parent() {
        None => path.to_path_buf(),
        Some(parent) if parent.as_os_str().is_empty() => path.to_path_buf(),
        Some(parent) if parent.exists() => path.to_path_buf(),
        Some(parent) => {
            let mut cur = parent.to_path_buf();
            let mut tail = Vec::new();
            while !cur.exists() {
                if let Some(name) = cur.file_name().map(|s| s.to_os_string()) {
                    tail.push(name);
                    cur.pop();
                } else {
                    break;
                }
            }
            if let Ok(base) = cur.canonicalize() {
                let mut out = base;
                for part in tail.into_iter().rev() {
                    out.push(part);
                }
                if let Some(name) = path.file_name() {
                    out.push(name);
                }
                out
            } else {
                path.to_path_buf()
            }
        }
    };
    path_allowed_for_custom(&candidate)
}

pub fn restore_remote_backup(
    app: AppHandle,
    payload: RestoreBackupPayload,
) -> Result<RestoreBackupResult, String> {
    let _run_guard =
        try_acquire_run_lock().ok_or_else(|| "已有备份或恢复正在进行，请稍后再试".to_string())?;
    let settings = config::load_backup_settings()?;
    let rel_dir = resolve_remote_prefix(&payload.remote_prefix, &settings)?;
    let cid = payload.connection_id.trim().to_string();
    if cid.is_empty() {
        return Err("请选择 WebDAV 连接".to_string());
    }
    let file_name = payload.file_name.trim().to_string();
    if !webdav::is_backup_archive_name(&file_name) {
        return Err("不是有效的 Octopus 备份文件名".to_string());
    }
    let is_enc = file_name.ends_with(".abenc");
    let passphrase = payload
        .passphrase
        .as_ref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if is_enc && passphrase.is_none() {
        return Err("该备份已加密，请填写备份口令".to_string());
    }

    let total_steps = if is_enc { 4u32 } else { 3u32 };
    let mut step = 0u32;
    let mut advance = |phase: &str, message: String| {
        step = step.saturating_add(1);
        emit_backup_progress(
            &app,
            BackupProgressEvent {
                phase: phase.to_string(),
                current: step.min(total_steps),
                total: total_steps,
                message,
                connection_id: Some(cid.clone()),
                trigger: None,
                ok: None,
            },
        );
    };

    advance("download", format!("正在下载 {}…", file_name));

    let staging = std::env::temp_dir().join(format!(
        "octopus-restore-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&staging).map_err(|e| format!("创建临时目录失败: {}", e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&staging, fs::Permissions::from_mode(0o700));
    }

    let archive_path = staging.join(&file_name);
    let download_result = (|| {
        webdav::download_file_for_connection(&cid, &rel_dir, &file_name, &archive_path)?;
        let zip_path = if is_enc {
            advance("decrypt", "正在解密备份包…".into());
            let pass = passphrase.as_ref().unwrap();
            let blob = fs::read(&archive_path).map_err(|e| format!("读取加密备份失败: {}", e))?;
            let plain = crypto::decrypt_backup_blob(pass, &blob)
                .map_err(|e| format!("解密失败（口令可能不正确）: {}", e))?;
            let zp = staging.join("restored.zip");
            fs::write(&zp, &plain).map_err(|e| format!("写入解密 zip 失败: {}", e))?;
            zp
        } else {
            archive_path.clone()
        };

        advance("restore", "正在还原文件…".into());
        let (restored, skipped, mut warnings) = {
            let _sync_guard = crate::provider_sync::lock()?;
            let mut result = extract_backup_zip(&zip_path)?;
            if let Err(error) = crate::provider_sync::migrate_bindings() {
                result.2.push(format!("绑定迁移未完成：{error}"));
            }
            for row in db::load_ai_provider_rows()? {
                db::mark_provider_sync(&row.id, false)?;
            }
            db::mark_provider_sync(crate::provider_sync::ROUTE_ID, false)?;
            match crate::provider_sync::run_pending() {
                Ok(items) => {
                    for item in items.into_iter().filter(|r| !r.ok) {
                        result.2.push(format!("{}：{}", item.target, item.message));
                    }
                }
                Err(error) => result.2.push(format!("恢复后配置同步未完成：{error}")),
            }
            result
        };
        advance("finalize", "正在清理临时文件…".into());
        let _ = fs::remove_dir_all(&staging);

        let message = if restored == 0 {
            "未还原任何文件（包内可能无有效条目）".to_string()
        } else {
            format!(
                "恢复完成：已还原 {} 个文件{}",
                restored,
                if skipped > 0 {
                    format!("，跳过 {}", skipped)
                } else {
                    String::new()
                }
            )
        };
        if skipped > 0 {
            warnings.push(format!("有 {} 个文件因路径安全限制或写失败被跳过", skipped));
        }
        emit_backup_progress(
            &app,
            BackupProgressEvent {
                phase: "finalize".into(),
                current: total_steps,
                total: total_steps,
                message: message.clone(),
                connection_id: Some(cid.clone()),
                trigger: None,
                ok: Some(restored > 0),
            },
        );
        let stale_global_skills = if restored > 0 {
            crate::skills::shared_skills_needing_resync().unwrap_or_default()
        } else {
            Vec::new()
        };
        if !stale_global_skills.is_empty() {
            warnings.push(format!(
                "公共目录有 {} 个全局技能指向已不存在的技能库，需要重建",
                stale_global_skills.len()
            ));
        }
        Ok(RestoreBackupResult {
            ok: restored > 0,
            message,
            restored_files: restored,
            skipped_files: skipped,
            warnings,
            stale_global_skills,
        })
    })();

    if download_result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    download_result
}

fn extract_backup_zip(zip_path: &Path) -> Result<(u32, u32, Vec<String>), String> {
    let file = File::open(zip_path).map_err(|e| format!("打开备份 zip 失败: {}", e))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("解析 zip 失败: {}", e))?;

    // Prefer manifest origins when present.
    let mut origin_map: HashMap<String, String> = HashMap::new();
    if let Ok(mut mf) = archive.by_name("manifest.json") {
        let mut s = String::new();
        if mf.read_to_string(&mut s).is_ok() {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) {
                if let Some(sources) = v.get("sources").and_then(|x| x.as_array()) {
                    for src in sources {
                        if let Some(items) = src.get("items").and_then(|x| x.as_array()) {
                            for item in items {
                                let path = item.get("path").and_then(|p| p.as_str()).unwrap_or("");
                                let origin =
                                    item.get("origin").and_then(|p| p.as_str()).unwrap_or("");
                                if !path.is_empty() && !origin.is_empty() {
                                    origin_map.insert(path.to_string(), origin.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut restored = 0u32;
    let mut skipped = 0u32;
    let mut warnings = Vec::new();

    // Re-open archive after reading manifest (ZipFile borrows).
    let file = File::open(zip_path).map_err(|e| format!("打开备份 zip 失败: {}", e))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("解析 zip 失败: {}", e))?;

    for i in 0..archive.len() {
        let mut entry = match archive.by_index(i) {
            Ok(e) => e,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let name = entry.name().to_string();
        if name == "manifest.json" || name.ends_with('/') {
            continue;
        }
        // Only restore files/* layout
        if !name.starts_with("files/") && !origin_map.contains_key(&name) {
            // still try if origin_map has it
            if !origin_map.contains_key(&name) {
                continue;
            }
        }

        let dest = if let Some(origin) = origin_map.get(&name) {
            match expand_origin_path(origin) {
                Ok(p) => p,
                Err(e) => {
                    skipped += 1;
                    warnings.push(format!("跳过 {}: {}", name, e));
                    continue;
                }
            }
        } else {
            // Fallback: strip files/ prefix and place under home (should be rare)
            skipped += 1;
            warnings.push(format!("跳过 {}：manifest 中无 origin 映射", name));
            continue;
        };

        if !restore_path_allowed(&dest) {
            skipped += 1;
            warnings.push(format!(
                "跳过 {}：目标路径不在允许范围内（{}）",
                name,
                display_path(&dest)
            ));
            continue;
        }

        if let Some(parent) = dest.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                skipped += 1;
                warnings.push(format!("跳过 {}：创建目录失败 {}", name, e));
                continue;
            }
        }

        let mut out = match File::create(&dest) {
            Ok(f) => f,
            Err(e) => {
                skipped += 1;
                warnings.push(format!("跳过 {}：写入失败 {}", name, e));
                continue;
            }
        };
        if std::io::copy(&mut entry, &mut out).is_err() {
            skipped += 1;
            warnings.push(format!("跳过 {}：复制数据失败", name));
            let _ = fs::remove_file(&dest);
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // Prefer private mode for likely secret files
            let mode = if dest.ends_with("auth.json")
                || dest.ends_with("config.json")
                || dest.ends_with(".abenc")
            {
                0o600
            } else {
                0o644
            };
            let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(mode));
        }
        restored += 1;
    }

    Ok((restored, skipped, warnings))
}

fn collect_entries(
    unit_ids: &HashSet<String>,
    warnings: &mut Vec<String>,
) -> Result<Vec<FileEntry>, String> {
    let mut out = Vec::new();
    let expanded = expand_unit_ids(unit_ids);

    for id in &expanded {
        match id.as_str() {
            "app:octopus:config" | "app:octopus"
                if unit_ids.contains("app:octopus") || unit_ids.contains("app:octopus:config") =>
            {
                // handled below via flags
            }
            _ => {}
        }
    }

    // App
    if expanded.iter().any(|id| id.starts_with("app:octopus")) {
        let dir = config::app_dir()?;
        if unit_selected(&expanded, "app:octopus") || unit_selected(&expanded, "app:octopus:config")
        {
            push_file(
                &mut out,
                &dir.join("config.json"),
                "files/app/octopus/config.json",
                "app:octopus:config",
                true,
                warnings,
            );
        }
        if unit_selected(&expanded, "app:octopus") || unit_selected(&expanded, "app:octopus:db") {
            push_file(
                &mut out,
                &dir.join("agents.db"),
                "files/app/octopus/agents.db",
                "app:octopus:db",
                true,
                warnings,
            );
        }
        if unit_selected(&expanded, "app:octopus") || unit_selected(&expanded, "app:octopus:skills")
        {
            push_dir(
                &mut out,
                &dir.join("skills"),
                "files/app/octopus/skills",
                "app:octopus:skills",
                false,
                warnings,
            );
        }
    }

    // Agents
    collect_agent_entries(&expanded, &mut out, warnings)?;

    // Dedupe by archive_path
    let mut seen = HashSet::new();
    out.retain(|e| seen.insert(e.archive_path.clone()));
    Ok(out)
}

fn unit_selected(expanded: &HashSet<String>, id: &str) -> bool {
    expanded.contains(id)
}

fn expand_unit_ids(unit_ids: &HashSet<String>) -> HashSet<String> {
    let mut out = unit_ids.clone();
    // Parent selects all children semantics for collection
    if unit_ids.contains("app:octopus") {
        out.insert("app:octopus:config".into());
        out.insert("app:octopus:db".into());
        out.insert("app:octopus:skills".into());
    }
    if unit_ids.contains("agent:claude-code") {
        // mark all env ids that exist — collect will also check agent:claude-code:env:*
        out.insert("agent:claude-code:env:default".into());
        if let Ok(envs) = db::load_claude_environment_rows() {
            for e in envs {
                if e.id != "default" && !e.is_default {
                    out.insert(format!("agent:claude-code:env:{}", e.id));
                }
            }
        }
    }
    if unit_ids.contains("agent:codex") {
        out.insert("agent:codex:env:default".into());
        if let Ok(envs) = db::load_codex_environment_rows() {
            for e in envs {
                if e.id != "default" && !e.is_default {
                    out.insert(format!("agent:codex:env:{}", e.id));
                }
            }
        }
    }
    if unit_ids.contains("agents") {
        for spec in agents::agents() {
            out.insert(format!("agent:{}", spec.name));
        }
        // expand multi-env parents
        out.insert("agent:claude-code".into());
        out.insert("agent:codex".into());
        return expand_unit_ids(&out);
    }
    out
}

fn collect_agent_entries(
    expanded: &HashSet<String>,
    out: &mut Vec<FileEntry>,
    warnings: &mut Vec<String>,
) -> Result<(), String> {
    // Claude envs
    for id in expanded
        .iter()
        .filter(|id| id.starts_with("agent:claude-code:env:"))
    {
        let env_id = id
            .strip_prefix("agent:claude-code:env:")
            .unwrap_or("default");
        collect_claude_env(env_id, out, warnings);
    }

    // Codex envs
    for id in expanded
        .iter()
        .filter(|id| id.starts_with("agent:codex:env:"))
    {
        let env_id = id.strip_prefix("agent:codex:env:").unwrap_or("default");
        collect_codex_env(env_id, out, warnings);
    }

    // Generic agents (non multi-env parents without :env:)
    for id in expanded.iter().filter(|id| {
        id.starts_with("agent:")
            && !id.contains(":env:")
            && *id != "agent:claude-code"
            && *id != "agent:codex"
    }) {
        let name = id.strip_prefix("agent:").unwrap_or("");
        if name.is_empty() {
            continue;
        }
        collect_generic_agent(name, out, warnings);
    }

    Ok(())
}

fn collect_claude_env(env_id: &str, out: &mut Vec<FileEntry>, warnings: &mut Vec<String>) {
    let unit = format!("agent:claude-code:env:{}", env_id);
    let home = match dirs::home_dir() {
        Some(h) => h,
        None => return,
    };

    if env_id == "default" {
        let config_dir = home.join(".claude");
        push_file(
            out,
            &home.join(".claude.json"),
            "files/agent/claude-code/default/claude.json",
            &unit,
            true,
            warnings,
        );
        push_file(
            out,
            &config_dir.join("settings.json"),
            "files/agent/claude-code/default/settings.json",
            &unit,
            true,
            warnings,
        );
        push_dir(
            out,
            &config_dir.join("skills"),
            "files/agent/claude-code/default/skills",
            &unit,
            false,
            warnings,
        );
        return;
    }

    let row = db::get_claude_environment_row(env_id).ok().flatten();
    let config_dir = match row {
        Some(r) => PathBuf::from(r.config_dir),
        None => {
            warnings.push(format!("Claude 环境 {} 不存在", env_id));
            return;
        }
    };
    let slug = env_id;
    push_file(
        out,
        &config_dir.join(".claude.json"),
        &format!("files/agent/claude-code/{}/claude.json", slug),
        &unit,
        true,
        warnings,
    );
    push_file(
        out,
        &config_dir.join("settings.json"),
        &format!("files/agent/claude-code/{}/settings.json", slug),
        &unit,
        true,
        warnings,
    );
    push_dir(
        out,
        &config_dir.join("skills"),
        &format!("files/agent/claude-code/{}/skills", slug),
        &unit,
        false,
        warnings,
    );
}

fn collect_codex_env(env_id: &str, out: &mut Vec<FileEntry>, warnings: &mut Vec<String>) {
    let unit = format!("agent:codex:env:{}", env_id);
    let config_dir = if env_id == "default" {
        match dirs::home_dir() {
            Some(h) => h.join(".codex"),
            None => return,
        }
    } else {
        match db::get_codex_environment_row(env_id).ok().flatten() {
            Some(r) => PathBuf::from(r.config_dir),
            None => {
                warnings.push(format!("Codex 环境 {} 不存在", env_id));
                return;
            }
        }
    };
    let slug = env_id;
    for name in ["config.toml", "AGENTS.md", "auth.json"] {
        push_file(
            out,
            &config_dir.join(name),
            &format!("files/agent/codex/{}/{}", slug, name),
            &unit,
            name == "auth.json" || name == "config.toml",
            warnings,
        );
    }
    push_dir(
        out,
        &config_dir.join("skills"),
        &format!("files/agent/codex/{}/skills", slug),
        &unit,
        false,
        warnings,
    );
}

fn collect_generic_agent(name: &str, out: &mut Vec<FileEntry>, warnings: &mut Vec<String>) {
    let unit = format!("agent:{}", name);
    let Some(spec) = agents::find(name) else {
        warnings.push(format!("未知 Agent: {}", name));
        return;
    };

    let archive_root = format!("files/agent/{}", name);

    if let Ok(mcp) = mcp_config::resolve_mcp_path(spec.name) {
        let file_name = mcp
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("mcp.json");
        push_file(
            out,
            &mcp,
            &format!("{}/{}", archive_root, file_name),
            &unit,
            true,
            warnings,
        );
    }

    for skill_rel in spec.skills_roots {
        if let Some(sk) = expand_home(skill_rel) {
            if sk.is_dir() {
                push_dir(
                    out,
                    &sk,
                    &format!("{}/skills", archive_root),
                    &unit,
                    false,
                    warnings,
                );
                break; // first skills root only for write-shaped backup
            }
        }
    }

    // OpenCode / Pi 家族 / MiniMax Code 配置目录外的补充文件（auth、供应商模型配置）
    if matches!(
        spec.name,
        "opencode" | "pi" | "oh-my-pi" | "omo" | "minimax-code"
    ) {
        if let Some(auth) = agent_auth_path(spec.name) {
            push_file(
                out,
                &auth,
                &format!("{}/auth.json", archive_root),
                &unit,
                true,
                warnings,
            );
        }
        for f in agent_model_files(spec.name) {
            let fname = f.file_name().and_then(|n| n.to_str()).unwrap_or("models");
            // Oh-My-Pi / OmO / MiniMax Code 的模型配置可能含明文 apiKey 或 provider headers，按敏感文件登记。
            let secret = matches!(spec.name, "oh-my-pi" | "omo" | "minimax-code");
            push_file(
                out,
                &f,
                &format!("{}/{}", archive_root, fname),
                &unit,
                secret,
                warnings,
            );
        }
    }

    // antigravity：注册表没登记的配置文件按白名单收；CLI 数据目录（会话/记忆/二进制）不收。
    if spec.name == "antigravity" {
        for item in antigravity_config_backup_items() {
            let archive_path = format!("{}/{}", archive_root, item.archive);
            if item.dir {
                push_dir(
                    out,
                    &item.source,
                    &archive_path,
                    &unit,
                    item.secrets,
                    warnings,
                );
            } else {
                push_file(
                    out,
                    &item.source,
                    &archive_path,
                    &unit,
                    item.secrets,
                    warnings,
                );
            }
        }
    }
}

fn push_file(
    out: &mut Vec<FileEntry>,
    source: &Path,
    archive_path: &str,
    unit_id: &str,
    secrets: bool,
    warnings: &mut Vec<String>,
) {
    if !source.is_file() {
        return;
    }
    if is_excluded(source) {
        return;
    }
    let meta = match fs::metadata(source) {
        Ok(m) => m,
        Err(e) => {
            warnings.push(format!("无法读取 {}: {}", display_path(source), e));
            return;
        }
    };
    if meta.len() > MAX_FILE_BYTES {
        warnings.push(format!(
            "跳过过大文件（>{}）: {}",
            format_bytes(MAX_FILE_BYTES),
            display_path(source)
        ));
        return;
    }
    // skip symlink files (fs::metadata follows links; use symlink_metadata)
    if fs::symlink_metadata(source)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        warnings.push(format!("跳过符号链接: {}", display_path(source)));
        return;
    }
    out.push(FileEntry {
        source: source.to_path_buf(),
        archive_path: archive_path.to_string(),
        origin: display_path(source),
        unit_id: unit_id.to_string(),
        bytes: meta.len(),
        secrets,
    });
}

fn push_dir(
    out: &mut Vec<FileEntry>,
    source_dir: &Path,
    archive_prefix: &str,
    unit_id: &str,
    secrets: bool,
    warnings: &mut Vec<String>,
) {
    if !source_dir.is_dir() {
        return;
    }
    for entry in WalkDir::new(source_dir)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if is_excluded(path) {
            continue;
        }
        let rel = match path.strip_prefix(source_dir) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let rel_s = rel.to_string_lossy().replace('\\', "/");
        let archive_path = format!("{}/{}", archive_prefix.trim_end_matches('/'), rel_s);
        push_file(out, path, &archive_path, unit_id, secrets, warnings);
    }
}

fn build_zip(
    zip_path: &Path,
    entries: &[FileEntry],
    unit_ids: &[String],
    contains_secrets: bool,
    encrypted_flag: bool,
    warnings: &[String],
) -> Result<(), String> {
    let file = File::create(zip_path).map_err(|e| format!("创建 zip 失败: {}", e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(zip_path, fs::Permissions::from_mode(0o600));
    }

    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let mut checksums = HashMap::new();
    let mut sources_map: HashMap<String, ManifestSource> = HashMap::new();

    for entry in entries {
        let mut f = match File::open(&entry.source) {
            Ok(f) => f,
            Err(e) => {
                // skip unreadable
                let _ = e;
                continue;
            }
        };
        let mut data = Vec::new();
        if f.read_to_end(&mut data).is_err() {
            continue;
        }
        let hash = Sha256::digest(&data);
        checksums.insert(entry.archive_path.clone(), format!("sha256:{:x}", hash));

        zip.start_file(&entry.archive_path, opts)
            .map_err(|e| format!("写入 zip 条目失败: {}", e))?;
        zip.write_all(&data)
            .map_err(|e| format!("写入 zip 数据失败: {}", e))?;

        let src = sources_map
            .entry(entry.unit_id.clone())
            .or_insert_with(|| ManifestSource {
                id: entry.unit_id.clone(),
                label: entry.unit_id.clone(),
                agent_name: entry
                    .unit_id
                    .strip_prefix("agent:")
                    .map(|s| s.split(':').next().unwrap_or(s).to_string()),
                env_id: entry.unit_id.split(":env:").nth(1).map(|s| s.to_string()),
                items: vec![],
            });
        src.items.push(ManifestItem {
            path: entry.archive_path.clone(),
            origin: entry.origin.clone(),
            bytes: entry.bytes,
        });
    }

    let manifest = Manifest {
        format_version: 1,
        app_version: APP_VERSION.to_string(),
        created_at: Local::now().to_rfc3339(),
        platform: "macos".into(),
        encrypted: encrypted_flag,
        unit_ids: unit_ids.to_vec(),
        contains_secrets,
        sources: sources_map.into_values().collect(),
        exclusions: vec![
            "**/logs/**".into(),
            "**/cache/**".into(),
            "**/sessions/**".into(),
            "**/*.sqlite*".into(),
            "**/history.jsonl".into(),
        ],
        warnings: warnings.to_vec(),
        checksums,
    };

    let manifest_json =
        serde_json::to_vec_pretty(&manifest).map_err(|e| format!("序列化 manifest 失败: {}", e))?;
    zip.start_file("manifest.json", opts)
        .map_err(|e| format!("写入 manifest 失败: {}", e))?;
    zip.write_all(&manifest_json)
        .map_err(|e| format!("写入 manifest 失败: {}", e))?;

    zip.finish().map_err(|e| format!("完成 zip 失败: {}", e))?;
    Ok(())
}

fn format_bytes(n: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    let f = n as f64;
    if f >= MB {
        format!("{:.1} MB", f / MB)
    } else if f >= KB {
        format!("{:.1} KB", f / KB)
    } else {
        format!("{} B", n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 备份测试的 HOME / XDG 沙箱：构造时设置环境变量，Drop 时恢复并清理，
    /// 断言失败 panic 也不会把临时 HOME 留给后续测试。
    ///
    /// 仅限非 Windows：沙箱只改 `HOME`，而 `dirs` 5.x 在 Windows 上走
    /// `SHGetKnownFolderPath(FOLDERID_Profile)`，根本不看 `HOME`，
    /// 依赖它的用例在 Windows 上会去真实用户目录找文件而必挂。
    #[cfg(not(windows))]
    struct TempHomeEnv {
        base: PathBuf,
        prev_home: Option<std::ffi::OsString>,
        prev_xdg: Option<std::ffi::OsString>,
        _guard: MutexGuard<'static, ()>,
    }

    #[cfg(not(windows))]
    impl TempHomeEnv {
        fn new(name: &str) -> Self {
            let guard = crate::config::lock_home_for_test();
            let base = std::env::temp_dir().join(format!(
                "{name}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            let _ = fs::remove_dir_all(&base);
            fs::create_dir_all(&base).unwrap();
            let prev_home = std::env::var_os("HOME");
            let prev_xdg = std::env::var_os("XDG_CONFIG_HOME");
            std::env::set_var("HOME", &base);
            std::env::set_var("XDG_CONFIG_HOME", base.join("xdg-config"));
            Self {
                base,
                prev_home,
                prev_xdg,
                _guard: guard,
            }
        }
    }

    #[cfg(not(windows))]
    impl Drop for TempHomeEnv {
        fn drop(&mut self) {
            match self.prev_home.take() {
                Some(v) => std::env::set_var("HOME", v),
                None => std::env::remove_var("HOME"),
            }
            match self.prev_xdg.take() {
                Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
                None => std::env::remove_var("XDG_CONFIG_HOME"),
            }
            let _ = fs::remove_dir_all(&self.base);
        }
    }

    #[test]
    fn exclude_logs_and_sessions() {
        assert!(is_excluded(Path::new("/tmp/foo/logs/a.txt")));
        assert!(is_excluded(Path::new("/Users/x/.codex/sessions/1.jsonl")));
        assert!(is_excluded(Path::new("/Users/x/.codex/history.jsonl")));
        assert!(!is_excluded(Path::new("/Users/x/.codex/config.toml")));
    }

    #[test]
    fn expand_parent_app() {
        let mut s = HashSet::new();
        s.insert("app:octopus".into());
        let e = expand_unit_ids(&s);
        assert!(e.contains("app:octopus:config"));
        assert!(e.contains("app:octopus:db"));
        assert!(e.contains("app:octopus:skills"));
    }

    /// 6.5：`~/.agents/skills` 不进备份。
    ///
    /// 公共目录既不是任何 Agent 的 `skills_roots`，也不是任何 Agent 的配置目录，
    /// 所以它只是「结构上不会被收集」——这里用「体积不变 + 路径不出现」把这个隐式保证钉住，
    /// 免得哪天有人把公共目录塞进某个 Agent 的 roots 里。
    #[cfg(not(windows))]
    #[test]
    fn backup_units_never_collect_the_shared_skills_dir() {
        let env = TempHomeEnv::new("backup-shared-skills");
        let home = env.base.clone();

        fs::create_dir_all(home.join(".codex/skills/own")).unwrap();
        fs::write(home.join(".codex/skills/own/SKILL.md"), "own").unwrap();
        fs::create_dir_all(home.join(".agents/skills/outside")).unwrap();
        fs::write(
            home.join(".agents/skills/outside/SKILL.md"),
            "x".repeat(4096),
        )
        .unwrap();

        fn collect_paths(nodes: &[BackupUnitNode], out: &mut Vec<String>) {
            for n in nodes {
                out.push(n.path_summary.clone());
                collect_paths(&n.children, out);
            }
        }
        fn total_bytes(nodes: &[BackupUnitNode]) -> u64 {
            nodes
                .iter()
                .map(|n| n.estimated_bytes + total_bytes(&n.children))
                .sum()
        }

        let before = list_backup_units().unwrap();
        // 往公共目录塞 200KB：备份估算不应有任何变化
        fs::write(
            home.join(".agents/skills/outside/SKILL.md"),
            "x".repeat(200_000),
        )
        .unwrap();
        let after = list_backup_units().unwrap();

        let mut paths = Vec::new();
        collect_paths(&after, &mut paths);
        assert!(
            !paths.iter().any(|p| p.contains(".agents/skills")),
            "备份单元不得指向公共目录：{paths:?}"
        );
        // 只比「Agent 配置」组：app 单元里的 agents.db 会被本轮调用本身创建/增长，与公共目录无关
        fn agents_group(nodes: &[BackupUnitNode]) -> &BackupUnitNode {
            nodes
                .iter()
                .find(|n| n.id == "agents")
                .expect("应有 Agent 组")
        }
        assert_eq!(
            total_bytes(std::slice::from_ref(agents_group(&before))),
            total_bytes(std::slice::from_ref(agents_group(&after))),
            "公共目录体积不得计入备份估算"
        );

        // 反向确认这个用例不是空跑：codex 自己的 skills 确实被收集了
        let codex = after
            .iter()
            .flat_map(|n| n.children.iter())
            .find(|c| c.id.contains("codex"))
            .expect("应有 codex 单元");
        assert!(codex.estimated_bytes > 0, "codex 私有 skills 应计入估算");
    }

    #[test]
    fn agent_unit_path_summary_uses_display_path() {
        let _home_guard = crate::config::lock_home_for_test();
        let home = dirs::home_dir().expect("home dir");
        let claude_dir = display_path(&home.join(".claude"));
        let claude_mcp = display_path(&home.join(".claude.json"));
        let claude = crate::agents::find("claude-code").expect("claude spec");
        let unit = build_claude_agent_unit(claude, false, &[]);
        assert_eq!(unit.path_summary, format!("{claude_dir} · {claude_mcp}"));
        assert_eq!(
            unit.children[0].label,
            format!("默认环境 ({claude_dir} + {claude_mcp})")
        );
        assert!(!unit.path_summary.contains(home.to_string_lossy().as_ref()));

        let codex_dir = display_path(&home.join(".codex"));
        let codex = crate::agents::find("codex").expect("codex spec");
        let unit = build_codex_agent_unit(codex, false, &[]);
        assert_eq!(unit.path_summary, codex_dir);
        assert_eq!(unit.children[0].label, format!("默认环境 ({codex_dir})"));
        assert!(!unit.path_summary.contains(home.to_string_lossy().as_ref()));
    }

    #[test]
    fn expand_origin_path_restores_display_placeholders() {
        let _home_guard = crate::config::lock_home_for_test();
        let home = dirs::home_dir().expect("home dir");
        assert_eq!(
            expand_origin_path("~/Library/Application Support/Trae CN/User/mcp.json").unwrap(),
            home.join("Library/Application Support/Trae CN/User/mcp.json")
        );
        assert_eq!(
            expand_origin_path("/opt/homebrew/octopus.json").unwrap(),
            PathBuf::from("/opt/homebrew/octopus.json")
        );
        assert!(expand_origin_path("   ").is_err());
        #[cfg(windows)]
        {
            let appdata = std::env::var("APPDATA").expect("APPDATA");
            assert_eq!(
                expand_origin_path(r"%APPDATA%\Trae CN\User\mcp.json").unwrap(),
                PathBuf::from(appdata)
                    .join("Trae CN")
                    .join("User")
                    .join("mcp.json")
            );
            let profile = std::env::var("USERPROFILE").expect("USERPROFILE");
            assert_eq!(
                expand_origin_path(r"%USERPROFILE%\.qoder-cn\settings.json").unwrap(),
                PathBuf::from(profile)
                    .join(".qoder-cn")
                    .join("settings.json")
            );
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn trae_cn_app_data_mcp_is_collected() {
        // 持 HOME 测试锁：os_config_dir 与 display_path 都依赖 HOME 派生路径。
        let _env = TempHomeEnv::new("octopus-backup-trae-cn");

        let mcp = crate::platform::os_config_dir()
            .unwrap()
            .join("Trae CN")
            .join("User/mcp.json");
        fs::create_dir_all(mcp.parent().unwrap()).unwrap();
        fs::write(&mcp, "{\"mcpServers\":{}}").unwrap();

        let spec = crate::agents::find("trae-cn").expect("trae-cn spec");
        let unit = build_generic_agent_unit("trae-cn", "TRAE CN", spec, true, None);
        assert!(unit.available);
        assert!(unit.contains_secrets);
        assert_eq!(unit.path_summary, display_path(&mcp));
    }

    #[cfg(not(windows))]
    #[test]
    fn minimax_code_config_yaml_is_collected_as_secret() {
        let env = TempHomeEnv::new("octopus-backup-minimax");
        let config = env.base.join(".minimax/config.yaml");
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        fs::write(&config, "custom_provider: {}\n").unwrap();

        let spec = crate::agents::find("minimax-code").expect("minimax-code spec");
        let unit = build_generic_agent_unit("minimax-code", "MiniMax Code", spec, true, None);
        assert!(unit.available);
        assert!(unit.contains_secrets);
        assert!(unit.path_summary.contains(&display_path(&config)));
        assert!(unit.estimated_bytes >= fs::metadata(&config).unwrap().len());

        let mut out = Vec::new();
        let mut warnings = Vec::new();
        collect_generic_agent("minimax-code", &mut out, &mut warnings);
        let entry = out
            .iter()
            .find(|e| e.source == config)
            .expect("config.yaml 应被收集");
        assert!(entry.secrets);
        assert_eq!(entry.unit_id, "agent:minimax-code");
        assert_eq!(entry.archive_path, "files/agent/minimax-code/config.yaml");
        // 恢复时按 manifest 的 origin 写回，必须能还原成真实路径。
        assert_eq!(
            expand_origin_path(&entry.origin).unwrap(),
            env.base.join(".minimax/config.yaml")
        );
    }

    /// 配置目录收窄到 `~/.gemini/config` 后，备份范围按白名单走：配置文件与旧提示词都算体积，
    /// CLI 数据目录（会话/记忆/二进制）一律不计。
    #[cfg(not(windows))]
    #[test]
    fn antigravity_unit_covers_config_files_only() {
        let env = TempHomeEnv::new("octopus-backup-antigravity");
        let config_dir = env.base.join(".gemini/config");
        fs::create_dir_all(&config_dir).unwrap();
        fs::write(config_dir.join("config.json"), "{}\n").unwrap();
        fs::write(config_dir.join("hooks.json"), "{\"hooks\":[]}\n").unwrap();
        let legacy_prompt = env.base.join(".gemini/AGENTS.md");
        fs::write(&legacy_prompt, "旧规则\n").unwrap();
        // CLI 目录里放一个“会话”，既不该被统计也不该出现在摘要里。
        let cli_dir = env.base.join(".gemini/antigravity-cli");
        fs::create_dir_all(cli_dir.join("conversations")).unwrap();
        fs::write(cli_dir.join("conversations/big.json"), "x".repeat(4096)).unwrap();

        let spec = crate::agents::find("antigravity").expect("antigravity spec");
        let unit = build_generic_agent_unit("antigravity", "Antigravity", spec, true, None);
        assert!(unit.available);
        assert!(
            unit.path_summary.contains(&display_path(&legacy_prompt)),
            "{}",
            unit.path_summary
        );
        assert!(
            !unit.path_summary.contains(&display_path(&cli_dir)),
            "CLI 目录不该出现在摘要里: {}",
            unit.path_summary
        );
        // config.json 含登录态 → 单元必须标记为含密钥。
        assert!(unit.contains_secrets);
        // 体积只算白名单里真实存在的文件（不包含同目录下的 CLI 会话）。
        let expected: u64 = ["config.json", "hooks.json"]
            .iter()
            .map(|name| fs::metadata(config_dir.join(name)).unwrap().len())
            .sum::<u64>()
            + fs::metadata(&legacy_prompt).unwrap().len();
        assert_eq!(unit.estimated_bytes, expected);
    }

    /// 打包时只收白名单里的配置类文件，CLI 的会话/记忆/binary 一个都不进包。
    #[cfg(not(windows))]
    #[test]
    fn antigravity_collects_config_files_not_cli_data() {
        let env = TempHomeEnv::new("octopus-backup-antigravity-collect");
        let config_dir = env.base.join(".gemini/config");
        fs::create_dir_all(config_dir.join("projects")).unwrap();
        fs::write(config_dir.join("config.json"), "{}\n").unwrap();
        fs::write(config_dir.join("mcp_config.json"), "{\"mcpServers\":{}}\n").unwrap();
        fs::write(config_dir.join("AGENTS.md"), "# 全局\n").unwrap();
        fs::write(config_dir.join("hooks.json"), "{\"hooks\":[]}\n").unwrap();
        fs::write(config_dir.join("projects/p1.json"), "{}\n").unwrap();
        // 不该进包的垃圾：CLI 会话、Agent 记忆、活 SQLite、备份残留。
        let cli_dir = env.base.join(".gemini/antigravity-cli");
        fs::create_dir_all(cli_dir.join("conversations")).unwrap();
        fs::write(cli_dir.join("conversations/c1.json"), "{}").unwrap();
        fs::write(cli_dir.join("conversation_summaries.db"), "db").unwrap();
        fs::write(config_dir.join("hooks.json.bak"), "bak").unwrap();
        let legacy_prompt = env.base.join(".gemini/AGENTS.md");
        fs::write(&legacy_prompt, "旧规则\n").unwrap();

        let mut out = Vec::new();
        let mut warnings = Vec::new();
        collect_generic_agent("antigravity", &mut out, &mut warnings);

        let find = |archive: &str| {
            out.iter()
                .find(|e| e.archive_path == archive)
                .unwrap_or_else(|| {
                    panic!(
                        "缺少归档条目 {archive}，实际：{:?}",
                        out.iter()
                            .map(|e| e.archive_path.clone())
                            .collect::<Vec<_>>()
                    )
                })
        };

        // 主配置含登录态：必须按敏感文件登记，否则会被明文上传。
        let config_entry = find("files/agent/antigravity/config.json");
        assert!(config_entry.secrets);
        assert_eq!(config_entry.unit_id, "agent:antigravity");
        assert_eq!(config_entry.source, config_dir.join("config.json"));

        assert_eq!(
            find("files/agent/antigravity/mcp_config.json").source,
            config_dir.join("mcp_config.json")
        );
        assert!(!find("files/agent/antigravity/AGENTS.md").secrets);
        assert!(!find("files/agent/antigravity/hooks.json").secrets);
        assert_eq!(
            find("files/agent/antigravity/projects/p1.json").source,
            config_dir.join("projects/p1.json")
        );
        // 旧提示词归档名带 legacy- 前缀，避免与新位置的 AGENTS.md 撞路径。
        assert_eq!(
            find("files/agent/antigravity/legacy-AGENTS.md").source,
            legacy_prompt
        );

        // CLI 数据与 .bak 残留一个都不能进包。
        for entry in &out {
            assert!(
                !entry.archive_path.contains("antigravity-cli"),
                "CLI 数据不该被收集: {}",
                entry.archive_path
            );
            assert!(
                !entry.archive_path.ends_with(".bak"),
                "备份残留不该被收集: {}",
                entry.archive_path
            );
        }
        assert!(
            !out.iter()
                .any(|e| e.source == cli_dir.join("conversation_summaries.db")),
            "活 SQLite 不该被收集"
        );
        // 恢复按 manifest origin 写回，白名单条目也要能还原成真实路径。
        assert_eq!(
            expand_origin_path(&find("files/agent/antigravity/legacy-AGENTS.md").origin).unwrap(),
            legacy_prompt
        );
    }

    /// 白名单路径都不存在时不产生任何条目。
    #[cfg(not(windows))]
    #[test]
    fn antigravity_backup_items_absent_are_not_collected() {
        let _env = TempHomeEnv::new("octopus-backup-antigravity-absent");

        let mut out = Vec::new();
        let mut warnings = Vec::new();
        collect_generic_agent("antigravity", &mut out, &mut warnings);

        let spec = crate::agents::find("antigravity").expect("antigravity spec");
        let unit = build_generic_agent_unit("antigravity", "Antigravity", spec, false, None);
        assert_eq!(unit.estimated_bytes, 0);
        assert!(
            out.iter()
                .all(|e| !e.archive_path.starts_with("files/agent/antigravity/")),
            "{:?}",
            out.iter()
                .map(|e| e.archive_path.clone())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn upload_results_are_preserved_and_restored_to_request_order() {
        let target = |connection_id: &str, ok: bool| BackupUploadTargetResult {
            connection_id: connection_id.into(),
            name: connection_id.into(),
            ok,
            message: if ok { "上传成功" } else { "上传失败" }.into(),
            remote_path: String::new(),
        };

        // 并发上传可能乱序完成，最终结果仍应完整且与请求顺序一致。
        let results = order_upload_results(vec![
            (2, target("third", true)),
            (0, target("first", true)),
            (1, target("second", false)),
        ]);

        assert_eq!(results.len(), 3);
        assert_eq!(results[0].connection_id, "first");
        assert_eq!(results[1].connection_id, "second");
        assert_eq!(results[2].connection_id, "third");
        assert_eq!(results.iter().filter(|result| result.ok).count(), 2);
    }
}
