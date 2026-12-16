//! Open an agent's config directory / config files in the system file manager
//! or default app.
//!
//! Commands only accept agent `name` + file kind — never an arbitrary path from the UI —
//! so the frontend cannot coerce the shell into opening untrusted locations.

use crate::platform;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// What the Agent 页 card can open for a given agent.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentOpenTargets {
    /// Primary config root (may be absent for agents with no known dir).
    pub config_dir: Option<String>,
    /// MCP config file resolved via `mcp_config` (registry agents only).
    pub mcp_file: Option<String>,
    /// Main settings file when it is distinct from the MCP file (today: claude-code).
    pub settings_file: Option<String>,
    /// Global prompt file (CLAUDE.md / AGENTS.md / GEMINI.md) inside the config dir.
    /// None for agents that don't support global prompt editing.
    pub prompt_file: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentOpenResult {
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigFileKind {
    Mcp,
    Settings,
}

impl ConfigFileKind {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "mcp" => Ok(Self::Mcp),
            "settings" => Ok(Self::Settings),
            other => Err(format!("未知配置文件类型: {other}（期望 mcp 或 settings）")),
        }
    }
}

fn home_dir() -> Result<PathBuf, String> {
    platform::home_dir()
}

fn expand_tilde(path: &str) -> String {
    platform::expand_tilde_lossy(path)
}

fn path_key(path: &Path) -> String {
    // Best-effort normalize for equality: expand + canonicalize when possible.
    let s = path.to_string_lossy().to_string();
    if let Ok(c) = path.canonicalize() {
        return c.to_string_lossy().to_string();
    }
    s
}

/// Resolve the preferred config directory for `name`.
///
/// Priority:
/// 1. Cached sniff `config_dirs[0]` (covers Claude Desktop scan + manual agents)
/// 2. Registry `config_paths[0]` expanded (even if the dir does not exist yet — open will fail later)
/// 3. Parent of the resolved MCP file (Claude Desktop when cache is empty)
fn resolve_config_dir(name: &str) -> Option<PathBuf> {
    if let Ok(agents) = crate::db::load_agents() {
        if let Some(row) = agents.iter().find(|a| a.name == name) {
            if let Some(dir) = row.config_dirs.first() {
                let expanded = expand_tilde(dir);
                if !expanded.is_empty() {
                    return Some(PathBuf::from(expanded));
                }
            }
        }
    }

    if let Some(spec) = crate::agents::find(name) {
        if let Some(p) = spec.config_paths.first() {
            return Some(PathBuf::from(expand_tilde(p)));
        }
        // Claude Desktop has empty config_paths and relies on Application Support scan.
        if spec.scan_app_support {
            if let Ok(mcp) = crate::mcp_config::resolve_mcp_path(name) {
                if let Some(parent) = mcp.parent() {
                    return Some(parent.to_path_buf());
                }
            }
        }
    }

    None
}

/// Main settings path when it is intentionally separate from the MCP file.
/// Claude Code: MCP at `~/.claude.json`, settings at `~/.claude/settings.json`.
/// OmO: MCP at `~/.omo/agent/mcp.json`, user config at `~/.omo/omo.jsonc`
/// (`omo.json` when only that file exists).
fn resolve_settings_file(name: &str) -> Option<PathBuf> {
    if name == "claude-code" {
        return home_dir()
            .ok()
            .map(|h| h.join(".claude").join("settings.json"));
    }
    if name == "omo" {
        // Native user config: omo.jsonc preferred, omo.json fallback.
        let dir = home_dir().ok()?.join(".omo");
        let jsonc = dir.join("omo.jsonc");
        if jsonc.exists() {
            return Some(jsonc);
        }
        let json = dir.join("omo.json");
        if json.exists() {
            return Some(json);
        }
        return Some(jsonc);
    }
    if name == "minimax-code" {
        // MCP 在 `~/.minimax/mcp.json`，主配置单独落在 `~/.minimax/config.yaml`。
        return home_dir()
            .ok()
            .map(|h| h.join(".minimax").join("config.yaml"));
    }
    if name == "antigravity" {
        // MCP 在 `~/.gemini/config/mcp_config.json`，主配置单独落在配置根下的 `config.json`。
        // 与 prompt_file 同源（都走 resolve_config_dir），避免缓存目录与另两个入口指向不同目录。
        return resolve_config_dir(name).map(|dir| dir.join("config.json"));
    }
    None
}

/// Compute open targets. Paths are absolute strings; missing files still appear so the UI
/// can show the button and let open return a clear "does not exist" error.
pub fn open_targets(name: &str) -> AgentOpenTargets {
    let config_dir = resolve_config_dir(name).map(|p| p.to_string_lossy().to_string());

    let mcp_file = if crate::agents::find(name).is_some() {
        crate::mcp_config::resolve_mcp_path(name)
            .ok()
            .map(|p| p.to_string_lossy().to_string())
    } else {
        None
    };

    let settings_file = resolve_settings_file(name).and_then(|settings| {
        // Collapse when settings and MCP resolve to the same physical path.
        if let Some(ref mcp) = mcp_file {
            if path_key(Path::new(mcp)) == path_key(&settings) {
                return None;
            }
        }
        Some(settings.to_string_lossy().to_string())
    });

    // Global prompt file: config_dir + prompt_file name from registry.
    let prompt_file = config_dir.as_ref().and_then(|dir| {
        crate::agents::find(name).and_then(|spec| {
            spec.prompt_file
                .map(|fname| Path::new(dir).join(fname).to_string_lossy().to_string())
        })
    });

    AgentOpenTargets {
        config_dir,
        mcp_file,
        settings_file,
        prompt_file,
    }
}

fn open_existing_path(path: &Path, kind_label: &str) -> Result<AgentOpenResult, String> {
    if !path.exists() {
        return Err(format!("{kind_label}不存在: {}", path.to_string_lossy()));
    }

    platform::open_path(path).map_err(|e| format!("打开{kind_label}失败: {e}"))?;

    Ok(AgentOpenResult {
        ok: true,
        message: format!("已打开 {}: {}", kind_label, path.to_string_lossy()),
    })
}

pub fn reveal_config_dir(name: String) -> Result<AgentOpenResult, String> {
    let dir =
        resolve_config_dir(&name).ok_or_else(|| format!("Agent「{name}」没有可打开的配置目录"))?;
    open_existing_path(&dir, "配置目录")
}

pub fn open_config_file(name: String, kind: String) -> Result<AgentOpenResult, String> {
    let kind = ConfigFileKind::parse(&kind)?;
    let targets = open_targets(&name);
    let (path, label) = match kind {
        ConfigFileKind::Mcp => {
            let p = targets
                .mcp_file
                .ok_or_else(|| format!("Agent「{name}」没有 MCP 配置文件"))?;
            (PathBuf::from(p), "MCP 配置文件")
        }
        ConfigFileKind::Settings => {
            let p = targets
                .settings_file
                .ok_or_else(|| format!("Agent「{name}」没有独立的主配置文件"))?;
            (PathBuf::from(p), "主配置文件")
        }
    };
    open_existing_path(&path, label)
}

/// Resolve the global prompt file path for `name`.
/// Returns Err when the agent has no known prompt file.
fn resolve_prompt_path(name: &str) -> Result<PathBuf, String> {
    let targets = open_targets(name);
    let path = targets
        .prompt_file
        .ok_or_else(|| format!("Agent「{name}」不支持全局提示词编辑"))?;
    Ok(PathBuf::from(path))
}

/// Read the global prompt file content for `name`.
/// Returns empty string when the file does not exist yet.
pub fn read_agent_prompt(name: &str) -> Result<String, String> {
    let path = resolve_prompt_path(name)?;
    if !path.exists() {
        return Ok(String::new());
    }
    std::fs::read_to_string(&path).map_err(|e| format!("读取全局提示词失败: {e}"))
}

/// Write the global prompt file content for `name`.
/// Creates parent dirs and the file itself if missing.
/// Uses temp-file + rename for atomic write.
pub fn write_agent_prompt(name: &str, content: &str) -> Result<AgentOpenResult, String> {
    let path = resolve_prompt_path(name)?;

    atomic_write_text(&path, content)?;

    Ok(AgentOpenResult {
        ok: true,
        message: format!("已保存全局提示词: {}", path.to_string_lossy()),
    })
}

/// 临时文件 + rename 原子写入；父目录不存在时先创建。
fn atomic_write_text(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {e}"))?;
    }
    let file_name = path
        .file_name()
        .ok_or_else(|| String::from("提示词路径缺少文件名"))?;
    let mut tmp_name = std::ffi::OsString::from(file_name);
    tmp_name.push(".octopus-tmp");
    let tmp = path.with_file_name(tmp_name);
    std::fs::write(&tmp, content).map_err(|e| format!("写入临时文件失败: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("替换提示词文件失败: {e}"))?;
    Ok(())
}

/// Antigravity 旧位置 `~/.gemini/AGENTS.md` 与共享配置目录 `~/.gemini/config/AGENTS.md`。
fn antigravity_prompt_paths() -> Result<(PathBuf, PathBuf), String> {
    let home = home_dir()?;
    let root = home.join(".gemini");
    Ok((
        root.join("AGENTS.md"),
        root.join("config").join("AGENTS.md"),
    ))
}

/// 把 Antigravity 旧位置 `~/.gemini/AGENTS.md` 的内容合并进 `~/.gemini/config/AGENTS.md`，
/// 成功后删除旧文件。
///
/// 顺序固定：读旧/新 → 空白与「已包含」判定 → 原子写新文件 → 删除旧文件。
/// 先写后删保证任何中断都不丢内容；「已包含」判定保证重复执行不重复追加。
/// 只处理 antigravity 的 `AGENTS.md`，不读不动 `GEMINI.md` 与其他 Agent 的提示词。
/// 返回 `Ok(true)` 表示本次处理过旧文件，`Ok(false)` 表示旧文件不存在；
/// 失败时旧文件保持原样，错误信息回传调用方（启动升级 / 扫描）。
pub fn migrate_antigravity_legacy_prompt() -> Result<bool, String> {
    let (old, new) = antigravity_prompt_paths()?;
    if !old.is_file() {
        return Ok(false);
    }

    let old_content =
        std::fs::read_to_string(&old).map_err(|e| format!("读取旧提示词失败: {e}"))?;
    let new_content = match std::fs::read_to_string(&new) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("读取提示词失败: {e}")),
    };

    // 旧内容为空白、或已完整出现在新内容里：不追加，只删旧文件（覆盖「写成功但删失败」的重试窗口）。
    let merged = if old_content.trim().is_empty() || new_content.contains(old_content.trim()) {
        None
    } else if new_content.trim().is_empty() {
        Some(old_content)
    } else {
        Some(format!(
            "{}\n\n{}",
            old_content.trim_end_matches('\n'),
            new_content
        ))
    };

    if let Some(content) = merged {
        atomic_write_text(&new, &content)?;
    }
    std::fs::remove_file(&old).map_err(|e| format!("删除旧提示词失败: {e}"))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_file_kind_parse() {
        assert_eq!(ConfigFileKind::parse("mcp").unwrap(), ConfigFileKind::Mcp);
        assert_eq!(
            ConfigFileKind::parse("Settings").unwrap(),
            ConfigFileKind::Settings
        );
        assert!(ConfigFileKind::parse("other").is_err());
    }

    #[test]
    fn claude_code_has_distinct_settings() {
        // 持 HOME 测试锁：home_dir 与 open_targets 都依赖 HOME 派生路径，
        // 两次读取之间不能被其它换 HOME 的测试穿插（约定见 config.rs TEST_HOME_LOCK）。
        let _home_guard = crate::config::lock_home_for_test();
        let home = dirs::home_dir().expect("home");
        let targets = open_targets("claude-code");
        assert_eq!(
            targets.mcp_file.as_deref(),
            Some(home.join(".claude.json").to_string_lossy().as_ref())
        );
        assert_eq!(
            targets.settings_file.as_deref(),
            Some(
                home.join(".claude")
                    .join("settings.json")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert_eq!(
            targets.config_dir.as_deref(),
            Some(home.join(".claude").to_string_lossy().as_ref())
        );
    }

    #[test]
    fn codex_settings_collapsed_into_mcp() {
        // 持 HOME 测试锁：home_dir 与 open_targets 都依赖 HOME 派生路径。
        let _home_guard = crate::config::lock_home_for_test();
        let home = dirs::home_dir().expect("home");
        let targets = open_targets("codex");
        assert_eq!(
            targets.mcp_file.as_deref(),
            Some(
                home.join(".codex")
                    .join("config.toml")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert!(targets.settings_file.is_none());
        assert_eq!(
            targets.config_dir.as_deref(),
            Some(home.join(".codex").to_string_lossy().as_ref())
        );
    }

    #[test]
    fn pi_prompt_lives_in_agent_subdir() {
        // 持 HOME 测试锁：home_dir 与 open_targets 都依赖 HOME 派生路径。
        let _home_guard = crate::config::lock_home_for_test();
        let home = dirs::home_dir().expect("home");
        let targets = open_targets("pi");
        assert_eq!(
            targets.mcp_file.as_deref(),
            Some(
                home.join(".pi")
                    .join("agent")
                    .join("mcp.json")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        // Pi 只读取 agent 子目录下的提示词；`~/.pi/AGENTS.md` 不在任何发现路径上。
        assert_eq!(
            targets.prompt_file.as_deref(),
            Some(
                home.join(".pi")
                    .join("agent")
                    .join("AGENTS.md")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert_eq!(
            targets.config_dir.as_deref(),
            Some(home.join(".pi").to_string_lossy().as_ref())
        );
    }

    #[test]
    fn oh_my_pi_prompt_lives_in_agent_subdir() {
        // 持 HOME 测试锁：home_dir 与 open_targets 都依赖 HOME 派生路径。
        let _home_guard = crate::config::lock_home_for_test();
        let home = dirs::home_dir().expect("home");
        let targets = open_targets("oh-my-pi");
        assert_eq!(
            targets.mcp_file.as_deref(),
            Some(
                home.join(".omp/agent")
                    .join("mcp.json")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert_eq!(
            targets.prompt_file.as_deref(),
            Some(
                home.join(".omp/agent")
                    .join("AGENTS.md")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert_eq!(
            targets.config_dir.as_deref(),
            Some(home.join(".omp").to_string_lossy().as_ref())
        );
    }

    #[test]
    fn omo_prompt_lives_in_agent_subdir() {
        // 持 HOME 测试锁：home_dir 与 open_targets 都依赖 HOME 派生路径。
        let _home_guard = crate::config::lock_home_for_test();
        let home = dirs::home_dir().expect("home");
        let targets = open_targets("omo");
        assert_eq!(
            targets.mcp_file.as_deref(),
            Some(
                home.join(".omo/agent")
                    .join("mcp.json")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert_eq!(
            targets.prompt_file.as_deref(),
            Some(
                home.join(".omo/agent")
                    .join("AGENTS.md")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert_eq!(
            targets.config_dir.as_deref(),
            Some(home.join(".omo").to_string_lossy().as_ref())
        );
    }

    #[test]
    fn qoder_cn_prompt_and_mcp_live_in_config_root() {
        // 持 HOME 测试锁：home_dir 与 open_targets 都依赖 HOME 派生路径。
        let _home_guard = crate::config::lock_home_for_test();
        let home = dirs::home_dir().expect("home");
        let targets = open_targets("qoder-cn");
        assert_eq!(
            targets.mcp_file.as_deref(),
            Some(
                home.join(".qoder-cn")
                    .join("settings.json")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert_eq!(
            targets.prompt_file.as_deref(),
            Some(
                home.join(".qoder-cn")
                    .join("AGENTS.md")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert_eq!(
            targets.config_dir.as_deref(),
            Some(home.join(".qoder-cn").to_string_lossy().as_ref())
        );
    }

    #[test]
    fn trae_cn_has_no_global_prompt_and_mcp_in_app_data() {
        // 持 HOME 测试锁：config_dir 依赖 HOME；MCP 路径依赖平台配置根。
        let _home_guard = crate::config::lock_home_for_test();
        let home = dirs::home_dir().expect("home");
        let targets = open_targets("trae-cn");
        assert_eq!(
            targets.mcp_file.as_deref(),
            Some(
                crate::platform::os_config_dir()
                    .unwrap()
                    .join("Trae CN")
                    .join("User/mcp.json")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert!(targets.prompt_file.is_none());
        assert_eq!(
            targets.config_dir.as_deref(),
            Some(home.join(".trae-cn").to_string_lossy().as_ref())
        );
    }

    #[test]
    fn minimax_code_opens_config_yaml_mcp_and_prompt() {
        // 持 HOME 测试锁：home_dir 与 open_targets 都依赖 HOME 派生路径。
        let _home_guard = crate::config::lock_home_for_test();
        let home = dirs::home_dir().expect("home");
        let targets = open_targets("minimax-code");
        assert_eq!(
            targets.mcp_file.as_deref(),
            Some(
                home.join(".minimax")
                    .join("mcp.json")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert_eq!(
            targets.settings_file.as_deref(),
            Some(
                home.join(".minimax")
                    .join("config.yaml")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert_eq!(
            targets.prompt_file.as_deref(),
            Some(
                home.join(".minimax")
                    .join("AGENTS.md")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert_eq!(
            targets.config_dir.as_deref(),
            Some(home.join(".minimax").to_string_lossy().as_ref())
        );
    }

    /// Antigravity 的配置目录、提示词与主配置全部落在共享配置目录 `~/.gemini/config`。
    /// 用临时 HOME 隔离数据库缓存：`resolve_config_dir` 优先读缓存行。
    #[cfg(not(windows))]
    #[test]
    fn antigravity_opens_shared_config_dir_prompt_and_settings() {
        let home = TempHome::new();
        let targets = open_targets("antigravity");
        assert_eq!(
            targets.config_dir.map(PathBuf::from),
            Some(home.path.join(".gemini/config"))
        );
        assert_eq!(
            targets.prompt_file.map(PathBuf::from),
            Some(home.path.join(".gemini/config/AGENTS.md"))
        );
        assert_eq!(
            targets.settings_file.map(PathBuf::from),
            Some(home.path.join(".gemini/config/config.json"))
        );
        assert_eq!(
            targets.mcp_file.map(PathBuf::from),
            Some(home.path.join(".gemini/config/mcp_config.json"))
        );
    }

    /// 旧有新无：新文件内容等于旧内容，旧文件删除，原子写临时文件不残留。
    #[cfg(not(windows))]
    #[test]
    fn antigravity_migration_copies_old_prompt_when_new_missing() {
        let home = TempHome::new();
        let root = home.path.join(".gemini");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("AGENTS.md"), "# 旧提示词\n").unwrap();

        assert!(migrate_antigravity_legacy_prompt().unwrap());

        assert!(!root.join("AGENTS.md").exists());
        assert_eq!(
            std::fs::read_to_string(root.join("config/AGENTS.md")).unwrap(),
            "# 旧提示词\n"
        );
        assert!(!root.join("config/AGENTS.md.octopus-tmp").exists());
    }

    /// 新旧都有：旧内容在前、空行分隔、原新内容在后，旧文件删除。
    #[cfg(not(windows))]
    #[test]
    fn antigravity_migration_merges_old_before_new() {
        let home = TempHome::new();
        let root = home.path.join(".gemini");
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::write(root.join("AGENTS.md"), "旧规则\n").unwrap();
        std::fs::write(root.join("config/AGENTS.md"), "新规则\n").unwrap();

        assert!(migrate_antigravity_legacy_prompt().unwrap());

        assert!(!root.join("AGENTS.md").exists());
        assert_eq!(
            std::fs::read_to_string(root.join("config/AGENTS.md")).unwrap(),
            "旧规则\n\n新规则\n"
        );
    }

    /// 旧文件为空白：不向新文件追加任何内容，只删旧文件。
    #[cfg(not(windows))]
    #[test]
    fn antigravity_migration_drops_blank_old_prompt() {
        let home = TempHome::new();
        let root = home.path.join(".gemini");
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::write(root.join("AGENTS.md"), "  \n\n").unwrap();
        std::fs::write(root.join("config/AGENTS.md"), "新规则\n").unwrap();

        assert!(migrate_antigravity_legacy_prompt().unwrap());

        assert!(!root.join("AGENTS.md").exists());
        assert_eq!(
            std::fs::read_to_string(root.join("config/AGENTS.md")).unwrap(),
            "新规则\n"
        );
    }

    /// 旧内容已完整出现在新内容里：不重复追加，只删旧文件（幂等）。
    #[cfg(not(windows))]
    #[test]
    fn antigravity_migration_is_idempotent_when_old_already_in_new() {
        let home = TempHome::new();
        let root = home.path.join(".gemini");
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::write(root.join("AGENTS.md"), "旧规则\n").unwrap();
        std::fs::write(root.join("config/AGENTS.md"), "旧规则\n\n新规则\n").unwrap();

        assert!(migrate_antigravity_legacy_prompt().unwrap());

        assert!(!root.join("AGENTS.md").exists());
        assert_eq!(
            std::fs::read_to_string(root.join("config/AGENTS.md")).unwrap(),
            "旧规则\n\n新规则\n"
        );
    }

    /// 删除旧文件失败：返回错误，旧文件保留原样，新文件已写入（先写后删）。
    #[cfg(unix)]
    #[test]
    fn antigravity_migration_keeps_old_prompt_when_delete_fails() {
        use std::os::unix::fs::PermissionsExt;
        let home = TempHome::new();
        let root = home.path.join(".gemini");
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::write(root.join("AGENTS.md"), "旧规则\n").unwrap();
        std::fs::write(root.join("config/AGENTS.md"), "新规则\n").unwrap();
        // 旧文件所在目录只读：写入 config/ 子目录仍允许，删除旧文件被拒。
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o555)).unwrap();

        let err = migrate_antigravity_legacy_prompt().unwrap_err();

        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(err.contains("删除旧提示词失败"), "{err}");
        assert_eq!(
            std::fs::read_to_string(root.join("AGENTS.md")).unwrap(),
            "旧规则\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("config/AGENTS.md")).unwrap(),
            "旧规则\n\n新规则\n"
        );
    }

    /// 范围限定：只动 antigravity 的旧 AGENTS.md，`GEMINI.md` 与其他 Agent 提示词不变。
    #[cfg(not(windows))]
    #[test]
    fn antigravity_migration_touches_only_antigravity_agents_md() {
        let home = TempHome::new();
        let root = home.path.join(".gemini");
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::create_dir_all(home.path.join(".codex")).unwrap();
        std::fs::create_dir_all(home.path.join(".claude")).unwrap();
        std::fs::write(root.join("AGENTS.md"), "旧规则\n").unwrap();
        std::fs::write(root.join("GEMINI.md"), "# GEMINI\n").unwrap();
        std::fs::write(root.join("config/AGENTS.md"), "新规则\n").unwrap();
        std::fs::write(home.path.join(".codex/AGENTS.md"), "codex 规则\n").unwrap();
        std::fs::write(home.path.join(".claude/CLAUDE.md"), "claude 规则\n").unwrap();

        assert!(migrate_antigravity_legacy_prompt().unwrap());

        assert!(!root.join("AGENTS.md").exists());
        assert_eq!(
            std::fs::read_to_string(root.join("GEMINI.md")).unwrap(),
            "# GEMINI\n"
        );
        assert_eq!(
            std::fs::read_to_string(home.path.join(".codex/AGENTS.md")).unwrap(),
            "codex 规则\n"
        );
        assert_eq!(
            std::fs::read_to_string(home.path.join(".claude/CLAUDE.md")).unwrap(),
            "claude 规则\n"
        );
    }

    /// 没有旧文件：不做任何事，不创建共享配置目录，不碰 `GEMINI.md`。
    #[cfg(not(windows))]
    #[test]
    fn antigravity_migration_is_noop_without_old_prompt() {
        let home = TempHome::new();
        let root = home.path.join(".gemini");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("GEMINI.md"), "# GEMINI\n").unwrap();

        assert!(!migrate_antigravity_legacy_prompt().unwrap());

        assert!(!root.join("config").exists());
        assert_eq!(
            std::fs::read_to_string(root.join("GEMINI.md")).unwrap(),
            "# GEMINI\n"
        );
    }

    #[test]
    fn unknown_manual_agent_has_no_mcp() {
        let targets = open_targets("my-custom-agent-xyz");
        assert!(targets.mcp_file.is_none());
        assert!(targets.settings_file.is_none());
        assert!(targets.prompt_file.is_none());
    }

    /// 与其它模块同款：临时 HOME + 测试锁，隔离真实 HOME，Drop 时恢复并清理。
    /// `dirs::home_dir()` 在 Windows 不走 HOME 环境变量，写入型用例只在非 Windows 跑。
    #[cfg(not(windows))]
    struct TempHome {
        path: std::path::PathBuf,
        prev_home: Option<std::ffi::OsString>,
        _guard: std::sync::MutexGuard<'static, ()>,
    }

    #[cfg(not(windows))]
    impl TempHome {
        fn new() -> Self {
            let guard = crate::config::lock_home_for_test();
            let path = std::env::temp_dir().join(format!(
                "octopus-open-test-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&path).unwrap();
            let prev_home = std::env::var_os("HOME");
            std::env::set_var("HOME", &path);
            Self {
                path,
                prev_home,
                _guard: guard,
            }
        }
    }

    #[cfg(not(windows))]
    impl Drop for TempHome {
        fn drop(&mut self) {
            match self.prev_home.take() {
                Some(h) => std::env::set_var("HOME", h),
                None => std::env::remove_var("HOME"),
            }
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    /// 文件缺失可读为空、首次保存自动创建 `~/.omo/agent/AGENTS.md`，
    /// 且不触碰同目录外的 `~/.omo/omo.jsonc`。
    #[cfg(not(windows))]
    #[test]
    fn omo_prompt_read_empty_then_write_creates_file() {
        let home = TempHome::new();
        assert_eq!(read_agent_prompt("omo").unwrap(), "");

        write_agent_prompt("omo", "# OmO 全局提示词\n").unwrap();
        let prompt = home.path.join(".omo/agent/AGENTS.md");
        assert!(prompt.exists());
        assert_eq!(read_agent_prompt("omo").unwrap(), "# OmO 全局提示词\n");
        // 原子写的临时文件不残留。
        assert!(!home.path.join(".omo/agent/AGENTS.md.octopus-tmp").exists());
        assert!(!home.path.join(".omo/omo.jsonc").exists());
    }

    /// `~/.minimax` 不存在时：读取为空，首次保存自动创建目录与 `AGENTS.md`。
    #[cfg(not(windows))]
    #[test]
    fn minimax_code_prompt_read_empty_then_write_creates_file() {
        let home = TempHome::new();
        assert!(!home.path.join(".minimax").exists());
        assert_eq!(read_agent_prompt("minimax-code").unwrap(), "");

        write_agent_prompt("minimax-code", "# MiniMax Code 全局提示词\n").unwrap();
        let prompt = home.path.join(".minimax/AGENTS.md");
        assert!(prompt.is_file());
        assert_eq!(
            read_agent_prompt("minimax-code").unwrap(),
            "# MiniMax Code 全局提示词\n"
        );
        assert!(!home.path.join(".minimax/AGENTS.md.octopus-tmp").exists());
    }
}
