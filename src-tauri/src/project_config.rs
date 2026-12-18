//! Project-level AI agent config skeleton init (Full / Symlink modes).
//!
//! Spec tables live here as the backend source of truth. Keep
//! `src/components/pages/project-config/types.ts` (`AGENT_PROJECT_INFOS`) in sync
//! when adding/removing agents or changing root/config paths.
//!
//! Intentionally excluded (not typical repo-level skeletons):
//! - `claude-desktop` — desktop app config, not project tree
//!
//! See also `PROJECT_AI_CONFIG_IMPROVEMENTS.md`.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::agents::McpDialect;
use crate::mcp_config::McpDraft;
use crate::platform;
use crate::skills::SkillInstallMode;

/// 用户可见的操作结果/错误提示中的路径（真实路径，供用户确认具体目录）。
fn real_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum InitMode {
    Full,
    Symlink,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentConfigRequest {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExistingItem {
    pub path: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub existing: Vec<ExistingItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InitResult {
    pub created: Vec<String>,
    pub skipped: Vec<String>,
    pub errors: Vec<String>,
}

/// Project-level MCP config file spec for one agent (path relative to the repo root).
struct ProjectMcpSpec {
    file: &'static str,
    dialect: McpDialect,
    jsonc: bool,
}

struct AgentProjectSpec {
    name: &'static str,
    /// Root prompt file to write; `None` means the agent reads the shared `AGENTS.md`
    /// directly and no pointer file (CLAUDE.md / GEMINI.md) is generated.
    root_file: Option<&'static str>,
    config_dir: &'static str,
    /// sub-dirs for Full mode (officially supported / common skeleton)
    full_sub_dirs: &'static [&'static str],
    /// shared sub-dirs linked from `.agents` in Symlink mode
    shared_sub_dirs: &'static [&'static str],
    /// extra files to create inside config_dir in Full mode
    config_files: &'static [(&'static str, &'static str)], // (name, content)
    /// true: Full/Symlink 模式把 `<config_dir>/skills` 链到通用 `.agents/skills`；
    /// false: 直接依赖通用 `.agents/skills`（或原生兼容位），不建不链自己的 skills 目录。
    skills_own_dir: bool,
    /// project-level MCP config file (written as a merge, keyed by server title)
    mcp: Option<ProjectMcpSpec>,
}

static AGENT_SPECS: &[AgentProjectSpec] = &[
    AgentProjectSpec {
        name: "claude-code",
        root_file: None,
        config_dir: ".claude",
        // 当前仅聚焦 AGENTS.md / skills / MCP：不建 commands、agents 等骨架目录。
        full_sub_dirs: &[],
        shared_sub_dirs: &[],
        config_files: &[],
        skills_own_dir: true,
        mcp: Some(ProjectMcpSpec {
            file: ".mcp.json",
            dialect: McpDialect::JsonMcpServers,
            jsonc: false,
        }),
    },
    AgentProjectSpec {
        name: "codex",
        root_file: Some("AGENTS.md"),
        config_dir: ".codex",
        full_sub_dirs: &[],
        shared_sub_dirs: &[],
        config_files: &[],
        skills_own_dir: false,
        mcp: Some(ProjectMcpSpec {
            file: ".codex/config.toml",
            dialect: McpDialect::TomlMcpServers,
            jsonc: false,
        }),
    },
    AgentProjectSpec {
        name: "antigravity",
        root_file: None,
        config_dir: ".agents",
        full_sub_dirs: &[],
        shared_sub_dirs: &[],
        config_files: &[],
        skills_own_dir: false,
        mcp: Some(ProjectMcpSpec {
            file: ".agents/mcp_config.json",
            dialect: McpDialect::JsonAntigravity,
            jsonc: false,
        }),
    },
    AgentProjectSpec {
        name: "workbuddy",
        root_file: Some("AGENTS.md"),
        config_dir: ".workbuddy",
        // 当前仅聚焦 AGENTS.md / skills / MCP：不建 rules 等骨架目录；skills 由 skills_own_dir 处理。
        full_sub_dirs: &[],
        shared_sub_dirs: &[],
        config_files: &[],
        skills_own_dir: true,
        mcp: Some(ProjectMcpSpec {
            file: ".workbuddy/mcp.json",
            dialect: McpDialect::JsonMcpServers,
            jsonc: false,
        }),
    },
    AgentProjectSpec {
        name: "trae-cn",
        // TRAE 可导入项目根 AGENTS.md；原生 skills 位 `.trae/skills` 由本应用统一收敛到
        // `.agents/skills`。项目 MCP 需在客户端启用「项目级 MCP」后加载。
        root_file: Some("AGENTS.md"),
        config_dir: ".trae",
        full_sub_dirs: &[],
        shared_sub_dirs: &[],
        config_files: &[],
        skills_own_dir: false,
        mcp: Some(ProjectMcpSpec {
            file: ".trae/mcp.json",
            dialect: McpDialect::JsonMcpServers,
            jsonc: false,
        }),
    },
    AgentProjectSpec {
        name: "qoder-cn",
        // 项目 MCP 只写 `.qoder/settings.json`；Qoder 有效设置为 user → project → local
        // 浅合并，不读取项目根 `.mcp.json`，因此不会与其它 Agent 的 `.mcp.json` 冲突。
        root_file: Some("AGENTS.md"),
        config_dir: ".qoder",
        full_sub_dirs: &[],
        shared_sub_dirs: &[],
        config_files: &[],
        skills_own_dir: false,
        mcp: Some(ProjectMcpSpec {
            file: ".qoder/settings.json",
            dialect: McpDialect::JsonMcpServers,
            jsonc: false,
        }),
    },
    AgentProjectSpec {
        name: "opencode",
        root_file: Some("AGENTS.md"),
        config_dir: ".opencode",
        // 当前仅聚焦 AGENTS.md / skills / MCP：不建 agents、commands、plugins、tools 等骨架目录。
        full_sub_dirs: &[],
        shared_sub_dirs: &[],
        config_files: &[],
        skills_own_dir: false,
        mcp: Some(ProjectMcpSpec {
            file: "opencode.json",
            dialect: McpDialect::JsonMcp,
            jsonc: false,
        }),
    },
    AgentProjectSpec {
        name: "pi",
        root_file: Some("AGENTS.md"),
        config_dir: ".pi",
        full_sub_dirs: &[],
        shared_sub_dirs: &[],
        config_files: &[],
        skills_own_dir: false,
        mcp: Some(ProjectMcpSpec {
            file: ".pi/mcp.json",
            dialect: McpDialect::JsonMcpServers,
            jsonc: false,
        }),
    },
    AgentProjectSpec {
        name: "oh-my-pi",
        root_file: Some("AGENTS.md"),
        config_dir: ".omp",
        full_sub_dirs: &[],
        shared_sub_dirs: &[],
        config_files: &[],
        skills_own_dir: false,
        // OMP 支持 stdio / http / sse，不做 Pi 式 SSE 拦截。
        mcp: Some(ProjectMcpSpec {
            file: ".omp/mcp.json",
            dialect: McpDialect::JsonMcpServers,
            jsonc: false,
        }),
    },
    AgentProjectSpec {
        name: "omo",
        root_file: Some("AGENTS.md"),
        config_dir: ".omo",
        full_sub_dirs: &[],
        shared_sub_dirs: &[],
        config_files: &[],
        // OmO 原生项目 skills 位为 `.agents/skills`，与共享目录一致，无需自建/软链。
        skills_own_dir: false,
        // 项目级 MCP 落在 `.omo/mcp.json`（与全局 `~/.omo/agent/mcp.json` 同族方言）。
        mcp: Some(ProjectMcpSpec {
            file: ".omo/mcp.json",
            dialect: McpDialect::JsonMcpServers,
            jsonc: false,
        }),
    },
    AgentProjectSpec {
        name: "minimax-code",
        root_file: Some("AGENTS.md"),
        config_dir: ".minimax",
        full_sub_dirs: &[],
        shared_sub_dirs: &[],
        config_files: &[],
        // MiniMax Code 原生扫描 `.agents/skills`，不建也不链自己的 skills 目录。
        skills_own_dir: false,
        // 与 claude-code 共用仓库根 `.mcp.json`（同为标准 mcpServers），按标题合并。
        mcp: Some(ProjectMcpSpec {
            file: ".mcp.json",
            dialect: McpDialect::JsonMcpServers,
            jsonc: false,
        }),
    },
];

fn find_spec(name: &str) -> Option<&'static AgentProjectSpec> {
    AGENT_SPECS.iter().find(|s| s.name == name)
}

/// 项目级是否为该 Agent 建 `<config_dir>/skills` 链。
///
/// 两个条件：它自己维护 skills 目录（`skills_own_dir`），且**本机已安装**。
/// 本机没装的 Agent 不建链，避免仓库里多出用不上的目录；代价是同事 clone 后
/// 若装了那个 Agent，需要自己再执行一次项目初始化（design D13）。
fn should_link_agent_skills(spec: &AgentProjectSpec) -> bool {
    spec.skills_own_dir && project_agent_installed(spec.name)
}

/// 安装判定。`sniff::is_agent_installed` 看的是静态安装路径与 PATH，
/// 不受 HOME 影响——直接用会让测试结果依赖「跑测试的机器装了什么」。
/// 所以测试里可以覆盖它，让断言只针对逻辑本身。
fn project_agent_installed(name: &str) -> bool {
    #[cfg(test)]
    {
        if let Some(forced) = INSTALLED_OVERRIDE.with(|c| *c.borrow()) {
            return forced;
        }
    }
    crate::sniff::is_agent_installed(name)
}

#[cfg(test)]
thread_local! {
    static INSTALLED_OVERRIDE: std::cell::RefCell<Option<bool>> =
        const { std::cell::RefCell::new(None) };
}

/// 测试用：在一段作用域内强制「已安装 / 未安装」的判定结果。
#[cfg(test)]
struct InstalledOverride(Option<Option<bool>>);

#[cfg(test)]
impl InstalledOverride {
    fn set(value: bool) -> Self {
        let prev = INSTALLED_OVERRIDE.with(|c| c.replace(Some(value)));
        Self(Some(prev))
    }
}

#[cfg(test)]
impl Drop for InstalledOverride {
    fn drop(&mut self) {
        if let Some(prev) = self.0.take() {
            INSTALLED_OVERRIDE.with(|c| *c.borrow_mut() = prev);
        }
    }
}

fn resolve_target_dir(target_dir: &str) -> Result<PathBuf, String> {
    let trimmed = target_dir.trim();
    if trimmed.is_empty() {
        return Err("目标目录不能为空".into());
    }
    let base = PathBuf::from(trimmed);
    if !base.is_dir() {
        return Err(format!("目标目录不存在或不是目录: {}", real_path(&base)));
    }
    Ok(base)
}

fn agents_md_content() -> &'static str {
    "# AGENTS.md\n\nProject-specific guidance for AI coding agents working on this repository.\n"
}

/// True when path exists as any entry (including a dangling symlink).
fn entry_present(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Remove an existing entry only when safe for skeleton overwrite:
/// - symlink → remove the link itself (never follow into target)
/// - regular file → remove file
/// - empty directory → remove dir
/// - non-empty directory → refuse (returns Err)
fn remove_entry_for_overwrite(path: &Path) -> Result<(), String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(_) => return Ok(()), // already gone
    };
    let ft = meta.file_type();

    // Symlink first: on some platforms dir-symlinks also report is_dir().
    if ft.is_symlink() {
        // Unix: remove_file drops any symlink. Windows dir symlinks may need remove_dir.
        if let Err(e) = fs::remove_file(path) {
            fs::remove_dir(path)
                .map_err(|e2| format!("删除软链接 {} 失败: {} / {}", real_path(path), e, e2))?;
        }
        return Ok(());
    }

    if ft.is_file() {
        return fs::remove_file(path)
            .map_err(|e| format!("删除文件 {} 失败: {}", real_path(path), e));
    }

    if ft.is_dir() {
        let mut rd =
            fs::read_dir(path).map_err(|e| format!("读取目录 {} 失败: {}", real_path(path), e))?;
        if rd.next().is_some() {
            return Err(format!(
                "拒绝删除非空目录 {}（可能含用户数据）；请手动处理后重试或选择「跳过已存在」",
                real_path(path)
            ));
        }
        return fs::remove_dir(path)
            .map_err(|e| format!("删除空目录 {} 失败: {}", real_path(path), e));
    }

    Err(format!("无法处理的路径类型: {}", real_path(path)))
}

fn write_file(
    path: &Path,
    content: &str,
    overwrite: bool,
    created: &mut Vec<String>,
    skipped: &mut Vec<String>,
    errors: &mut Vec<String>,
) {
    if entry_present(path) {
        if !overwrite {
            skipped.push(real_path(path));
            return;
        }
        // Refuse to clobber a directory (empty or not) with a file write.
        if let Ok(meta) = fs::symlink_metadata(path) {
            let ft = meta.file_type();
            if ft.is_dir() && !ft.is_symlink() {
                errors.push(format!("路径 {} 是目录，无法覆盖为文件", real_path(path)));
                return;
            }
            if let Err(e) = remove_entry_for_overwrite(path) {
                errors.push(e);
                return;
            }
        }
    }
    if let Some(parent) = path.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            errors.push(format!("创建目录 {} 失败: {}", real_path(parent), e));
            return;
        }
    }
    match fs::write(path, content) {
        Ok(_) => created.push(real_path(path)),
        Err(e) => errors.push(format!("写入 {} 失败: {}", real_path(path), e)),
    }
}

fn create_dir(
    path: &Path,
    created: &mut Vec<String>,
    skipped: &mut Vec<String>,
    errors: &mut Vec<String>,
) {
    if entry_present(path) {
        skipped.push(real_path(path));
        return;
    }
    match fs::create_dir_all(path) {
        Ok(_) => created.push(real_path(path)),
        Err(e) => errors.push(format!("创建目录 {} 失败: {}", real_path(path), e)),
    }
}

fn create_dir_symlink(
    source: &Path,
    dest: &Path,
    overwrite: bool,
    created: &mut Vec<String>,
    skipped: &mut Vec<String>,
    errors: &mut Vec<String>,
) {
    if entry_present(dest) {
        if !overwrite {
            skipped.push(real_path(dest));
            return;
        }
        if let Err(e) = remove_entry_for_overwrite(dest) {
            errors.push(e);
            return;
        }
    }
    match platform::symlink_dir(source, dest) {
        Ok(_) => created.push(format!("{} -> {}", real_path(dest), real_path(source))),
        Err(e) => errors.push(format!(
            "创建软链接 {} 失败（Windows 需在「设置→开发者选项」中开启开发者模式）: {}",
            real_path(dest),
            e
        )),
    }
}

/// Build a relative link from an agent config directory to the project-level
/// shared directory. Depth matches the config_dir nesting (one `..` per level),
/// e.g. `.claude` → `../.agents/<sub>`.
fn shared_link_source(config_dir: &str, sub_dir: &str) -> PathBuf {
    let mut source = PathBuf::new();
    for _ in Path::new(config_dir).components() {
        source.push("..");
    }
    source.push(".agents");
    source.push(sub_dir);
    source
}

fn selected_shared_sub_dirs(selected_agents: &[AgentConfigRequest]) -> Vec<&'static str> {
    let mut result = Vec::new();
    for req in selected_agents {
        let Some(spec) = find_spec(&req.name) else {
            continue;
        };
        for sub_dir in spec.shared_sub_dirs {
            if !result.contains(sub_dir) {
                result.push(*sub_dir);
            }
        }
    }
    result
}

pub fn check_project_config_exists(
    target_dir: &str,
    selected_agents: &[AgentConfigRequest],
    mode: &InitMode,
    skill_ids: &[String],
    skills_global: bool,
) -> Result<CheckResult, String> {
    let base = resolve_target_dir(target_dir)?;
    let mut existing = Vec::new();
    let mut seen_config_dirs: HashSet<String> = HashSet::new();
    let mut seen_paths: HashSet<String> = HashSet::new();

    let mut push_existing = |path: PathBuf, is_dir: bool| {
        let key = path.to_string_lossy().to_string();
        if seen_paths.insert(key.clone()) && entry_present(&path) {
            existing.push(ExistingItem { path: key, is_dir });
        }
    };

    push_existing(base.join("AGENTS.md"), false);

    let skill_ids = sanitize_skill_ids(skill_ids);
    let with_skills = !skill_ids.is_empty();

    if *mode == InitMode::Symlink || with_skills {
        push_existing(base.join(".agents"), true);
    }
    if with_skills {
        push_existing(base.join(".agents").join("skills"), true);
        for id in &skill_ids {
            push_existing(base.join(".agents").join("skills").join(id), true);
        }
    }

    for req in selected_agents {
        let spec = find_spec(&req.name).ok_or_else(|| format!("未知 agent: {}", req.name))?;

        if let Some(rf) = spec.root_file {
            push_existing(base.join(rf), false);
        }

        let config_dir_key = spec.config_dir.to_string();
        if !seen_config_dirs.insert(config_dir_key) {
            continue;
        }

        push_existing(base.join(spec.config_dir), true);

        // Selected skills + agent owns its skills dir: `<config_dir>/skills` becomes
        // a link to the shared `.agents/skills` (both Full and Symlink modes).
        if with_skills && should_link_agent_skills(spec) {
            push_existing(base.join(spec.config_dir).join("skills"), true);
        }
    }

    // 「技能全局」：不管勾了哪些 Agent，都给所有「本机已安装 + 自建 skills 目录」的
    // Agent 建链，这样一次选择就能让它们都读到项目的 `.agents/skills`。
    if with_skills && skills_global {
        for spec in AGENT_SPECS.iter().filter(|s| should_link_agent_skills(s)) {
            push_existing(base.join(spec.config_dir).join("skills"), true);
        }
    }

    Ok(CheckResult { existing })
}

/// Trim / dedupe skill ids, keeping order; silently drops invalid entries
/// (empty or containing path separators).
fn sanitize_skill_ids(skill_ids: &[String]) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for raw in skill_ids {
        let id = raw.trim();
        if id.is_empty() || id.contains('/') || id.contains('\\') || id == "." || id == ".." {
            continue;
        }
        if seen.insert(id.to_string()) {
            out.push(id.to_string());
        }
    }
    out
}

pub fn init_project_config(
    target_dir: &str,
    selected_agents: &[AgentConfigRequest],
    mode: &InitMode,
    overwrite: bool,
    mcp_servers: &[McpDraft],
    skill_ids: &[String],
    skill_mode: SkillInstallMode,
    skills_global: bool,
) -> Result<InitResult, String> {
    let base = resolve_target_dir(target_dir)?;

    // Resolve library skill ids to their on-disk source dirs up front.
    let mut skill_sources: Vec<(String, PathBuf)> = Vec::new();
    let mut resolve_errors: Vec<String> = Vec::new();
    for id in sanitize_skill_ids(skill_ids) {
        match crate::skills::library_skill_dir(&id) {
            Ok(src) => skill_sources.push((id, src)),
            Err(e) => resolve_errors.push(e),
        }
    }

    let mut result = run_init(
        &base,
        selected_agents,
        mode,
        overwrite,
        mcp_servers,
        &skill_sources,
        skill_mode,
        skills_global,
    );
    result.errors.extend(resolve_errors);
    Ok(result)
}

fn run_init(
    base: &Path,
    selected_agents: &[AgentConfigRequest],
    mode: &InitMode,
    overwrite: bool,
    mcp_servers: &[McpDraft],
    skill_sources: &[(String, PathBuf)],
    skill_mode: SkillInstallMode,
    skills_global: bool,
) -> InitResult {
    let mut created = Vec::new();
    let mut skipped = Vec::new();
    let mut errors = Vec::new();

    let with_skills = !skill_sources.is_empty();

    write_file(
        &base.join("AGENTS.md"),
        agents_md_content(),
        overwrite,
        &mut created,
        &mut skipped,
        &mut errors,
    );

    match mode {
        InitMode::Full => {
            let mut seen_config_dirs: HashSet<String> = HashSet::new();

            for req in selected_agents {
                let spec = match find_spec(&req.name) {
                    Some(s) => s,
                    None => {
                        errors.push(format!("未知 agent: {}", req.name));
                        continue;
                    }
                };

                let config_dir_key = spec.config_dir.to_string();
                if !seen_config_dirs.insert(config_dir_key) {
                    continue;
                }

                let config_dir = base.join(spec.config_dir);
                create_dir(&config_dir, &mut created, &mut skipped, &mut errors);

                for sub in spec.full_sub_dirs {
                    // When skills were selected, `.agents/skills` is the shared
                    // store and each agent's skills dir becomes a link to it
                    // (created below) — do not create a real dir here.
                    if with_skills && *sub == "skills" {
                        continue;
                    }
                    create_dir(
                        &config_dir.join(sub),
                        &mut created,
                        &mut skipped,
                        &mut errors,
                    );
                }

                for (fname, content) in spec.config_files {
                    let p = config_dir.join(fname);
                    write_file(
                        &p,
                        content,
                        overwrite,
                        &mut created,
                        &mut skipped,
                        &mut errors,
                    );
                }
            }
        }

        InitMode::Symlink => {
            // 1. Create .agents/ with the shared sub-dirs used by the selected agents.
            let agents_dir = base.join(".agents");
            create_dir(&agents_dir, &mut created, &mut skipped, &mut errors);
            for sub in selected_shared_sub_dirs(selected_agents) {
                create_dir(
                    &agents_dir.join(sub),
                    &mut created,
                    &mut skipped,
                    &mut errors,
                );
            }

            let mut seen_config_dirs: HashSet<String> = HashSet::new();

            for req in selected_agents {
                let spec = match find_spec(&req.name) {
                    Some(s) => s,
                    None => {
                        errors.push(format!("未知 agent: {}", req.name));
                        continue;
                    }
                };

                let config_dir_key = spec.config_dir.to_string();
                if !seen_config_dirs.insert(config_dir_key) {
                    continue;
                }

                let config_dir = base.join(spec.config_dir);
                create_dir(&config_dir, &mut created, &mut skipped, &mut errors);

                // Symlink supported shared sub-dirs into config_dir (relative targets for portability).
                // Always directory links via platform::symlink_dir — never CWD-based is_dir().
                for sub in spec.shared_sub_dirs {
                    let dest = config_dir.join(sub);
                    let source = shared_link_source(spec.config_dir, sub);
                    create_dir_symlink(
                        &source,
                        &dest,
                        overwrite,
                        &mut created,
                        &mut skipped,
                        &mut errors,
                    );
                }

                // Agent 自建 skills 目录时，把 `<config_dir>/skills` 链到通用 `.agents/skills`；
                // 其余 agent 直接读 `.agents/skills`，不建不链。
                if with_skills && should_link_agent_skills(spec) {
                    create_dir_symlink(
                        &shared_link_source(spec.config_dir, "skills"),
                        &config_dir.join("skills"),
                        overwrite,
                        &mut created,
                        &mut skipped,
                        &mut errors,
                    );
                }
            }
        }
    }

    // --- 技能全局：为所有「已安装 + 自建 skills 目录」的 Agent 建链 ---
    // 与逐个勾选叠加，`create_dir_symlink` 自身会跳过已存在的链接。
    if mode == &InitMode::Full && with_skills && skills_global {
        for spec in AGENT_SPECS.iter().filter(|s| should_link_agent_skills(s)) {
            let config_dir = base.join(spec.config_dir);
            create_dir(&config_dir, &mut created, &mut skipped, &mut errors);
            create_dir_symlink(
                &shared_link_source(spec.config_dir, "skills"),
                &config_dir.join("skills"),
                overwrite,
                &mut created,
                &mut skipped,
                &mut errors,
            );
        }
    }

    // --- Project-level MCP files (merge by server title; never gated on overwrite) ---
    if !mcp_servers.is_empty() {
        // 同一目标路径只写一次（claude-code 与 minimax-code 共用仓库根 `.mcp.json`）；
        // 保留未知字段的语义取各选中 agent 的「或」，否则后写的 agent 会整条覆盖、
        // 抹掉前一个 agent 刚保留的 `enabled` / `description` 等字段。
        let mut targets: Vec<(PathBuf, McpDialect, bool, bool, Vec<&'static str>)> = Vec::new();
        for req in selected_agents {
            let spec = match find_spec(&req.name) {
                Some(s) => s,
                None => continue, // unknown agent already reported above
            };
            let Some(mcp) = &spec.mcp else { continue };
            let path = base.join(mcp.file);
            let preserve = crate::mcp_config::preserves_unknown_mcp_fields(spec.name);
            match targets.iter_mut().find(|t| t.0 == path) {
                Some(t) => {
                    t.3 |= preserve;
                    t.4.push(spec.name);
                }
                None => targets.push((path, mcp.dialect, mcp.jsonc, preserve, vec![spec.name])),
            }
        }

        let mut written_files: HashSet<PathBuf> = HashSet::new();
        for (path, dialect, jsonc, preserve, agent_names) in &targets {
            let mut ok_count = 0usize;
            for draft in mcp_servers {
                // Pi 及其衍生 OmO 内置 MCP 仅支持 stdio 与 streamable HTTP，拒绝 legacy SSE；
                // JsonMcpServers 方言被 claude-desktop/workbuddy/pi/omo 共用，按 agent 名拦截。
                if agent_names.iter().any(|name| matches!(*name, "pi" | "omo"))
                    && draft.transport == "sse"
                {
                    errors.push(format!(
                        "写入 MCP「{}」失败: Pi / OmO 内置 MCP 仅支持 stdio 与 streamable HTTP，不支持 SSE",
                        draft.title
                    ));
                    continue;
                }
                match crate::mcp_config::apply_draft_to_file(
                    path, *dialect, *jsonc, draft, *preserve,
                ) {
                    Ok(_) => ok_count += 1,
                    Err(e) => errors.push(format!("写入 MCP「{}」失败: {}", draft.title, e)),
                }
            }
            if ok_count > 0 && written_files.insert(path.clone()) {
                created.push(format!("{} (MCP {} 项)", real_path(path), ok_count));
            }
        }
    }

    // --- Shared skills store under .agents/skills (copy or symlink from library) ---
    if with_skills {
        let agents_dir = base.join(".agents");
        create_dir(&agents_dir, &mut created, &mut skipped, &mut errors);
        let skills_dir = agents_dir.join("skills");
        create_dir(&skills_dir, &mut created, &mut skipped, &mut errors);

        for (id, src) in skill_sources {
            install_project_skill(
                src,
                &skills_dir.join(id),
                skill_mode,
                overwrite,
                &mut created,
                &mut skipped,
                &mut errors,
            );
        }

        // Full mode: agents that own their skills dir get `<config_dir>/skills`
        // linked to the shared store; others read `.agents/skills` directly.
        // Symlink mode links `<config_dir>/skills` above under the same gate.
        if *mode == InitMode::Full {
            let mut seen_config_dirs: HashSet<String> = HashSet::new();
            for req in selected_agents {
                let spec = match find_spec(&req.name) {
                    Some(s) => s,
                    None => continue,
                };
                if !should_link_agent_skills(spec)
                    || !seen_config_dirs.insert(spec.config_dir.to_string())
                {
                    continue;
                }
                let config_dir = base.join(spec.config_dir);
                create_dir(&config_dir, &mut created, &mut skipped, &mut errors);
                create_dir_symlink(
                    &shared_link_source(spec.config_dir, "skills"),
                    &config_dir.join("skills"),
                    overwrite,
                    &mut created,
                    &mut skipped,
                    &mut errors,
                );
            }
        }
    }

    InitResult {
        created,
        skipped,
        errors,
    }
}

/// Install one library skill into `<repo>/.agents/skills/<id>` as a copy or a
/// symlink. Existing entries follow the same safety rules as the skeleton:
/// skip without `overwrite`; overwrite replaces symlinks / empty dirs but
/// never deletes a non-empty real directory.
fn install_project_skill(
    src: &Path,
    dest: &Path,
    mode: SkillInstallMode,
    overwrite: bool,
    created: &mut Vec<String>,
    skipped: &mut Vec<String>,
    errors: &mut Vec<String>,
) {
    if entry_present(dest) {
        if !overwrite {
            skipped.push(real_path(dest));
            return;
        }
        if let Err(e) = remove_entry_for_overwrite(dest) {
            errors.push(e);
            return;
        }
    }
    if let Some(parent) = dest.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            errors.push(format!("创建目录 {} 失败: {}", real_path(parent), e));
            return;
        }
    }
    let result = match mode {
        SkillInstallMode::Link => platform::symlink_any(src, dest),
        SkillInstallMode::Copy => platform::copy_dir_recursive(src, dest),
    };
    match result {
        Ok(_) => match mode {
            SkillInstallMode::Link => {
                created.push(format!("{} -> {}", real_path(dest), real_path(src)))
            }
            SkillInstallMode::Copy => created.push(real_path(dest)),
        },
        Err(e) => errors.push(format!(
            "安装技能到 {} 失败（Windows 软链接需开启开发者模式）: {}",
            real_path(dest),
            e
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn scratch(tag: &str) -> PathBuf {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!("agentbuddy-projcfg-{tag}-{n}"));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        base
    }

    fn cleanup(base: &Path) {
        let _ = fs::remove_dir_all(base);
    }

    fn req(name: &str) -> AgentConfigRequest {
        AgentConfigRequest {
            name: name.to_string(),
        }
    }

    #[test]
    fn rejects_empty_or_missing_target_dir() {
        let err = init_project_config(
            "",
            &[req("claude-code")],
            &InitMode::Full,
            false,
            &[],
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap_err();
        assert!(err.contains("空"), "{err}");

        let missing = std::env::temp_dir().join("agentbuddy-projcfg-missing-nope");
        let _ = fs::remove_dir_all(&missing);
        let err = init_project_config(
            missing.to_str().unwrap(),
            &[req("claude-code")],
            &InitMode::Full,
            false,
            &[],
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap_err();
        assert!(err.contains("不存在") || err.contains("不是目录"), "{err}");
    }

    #[test]
    fn full_mode_creates_shared_guide_and_workbuddy_dir() {
        let base = scratch("full-dedupe");
        let agents = vec![req("workbuddy"), req("codex"), req("opencode")];
        let result = init_project_config(
            base.to_str().unwrap(),
            &agents,
            &InitMode::Full,
            false,
            &[],
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(result.errors.is_empty(), "errors: {:?}", result.errors);

        assert!(base.join("AGENTS.md").is_file());
        let agents_md = fs::read_to_string(base.join("AGENTS.md")).unwrap();
        assert_eq!(
            agents_md,
            "# AGENTS.md\n\nProject-specific guidance for AI coding agents working on this repository.\n"
        );

        assert!(base.join(".workbuddy").is_dir());
        // 当前聚焦 AGENTS.md / skills / MCP：不再建 rules / skills 骨架目录。
        assert!(!base.join(".workbuddy/rules").exists());
        assert!(!base.join(".workbuddy/skills").exists());
        // Codex: 不再生成 instructions.md，也不建自建 skills 目录。
        assert!(!base.join(".codex/instructions.md").exists());
        // OpenCode 不再建 agents/commands/plugins/tools 骨架目录。
        assert!(!base.join(".opencode/agents").exists());
        assert!(!base.join(".opencode/commands").exists());

        // Only one AGENTS.md create entry
        let agents_creates = result
            .created
            .iter()
            .filter(|p| p.ends_with("AGENTS.md"))
            .count();
        assert_eq!(agents_creates, 1, "created: {:?}", result.created);

        cleanup(&base);
    }

    #[test]
    fn full_mode_writes_shared_agents_md_without_pointer() {
        let base = scratch("full-shared-guide");
        let result = init_project_config(
            base.to_str().unwrap(),
            &[req("claude-code")],
            &InitMode::Full,
            false,
            &[],
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        // claude-code 直读 AGENTS.md，不再生成 CLAUDE.md 指针。
        assert!(base.join("AGENTS.md").is_file());
        assert!(!base.join("CLAUDE.md").exists());
        cleanup(&base);
    }

    #[test]
    fn full_mode_antigravity_uses_agents_dir_and_no_pointer() {
        let base = scratch("full-antigravity");
        let mcps = vec![mcp_draft("ag-server")];
        let result = init_project_config(
            base.to_str().unwrap(),
            &[req("antigravity")],
            &InitMode::Full,
            false,
            &mcps,
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        // 不生成 GEMINI.md 指针，也不建 .gemini 项目目录。
        assert!(!base.join("GEMINI.md").exists());
        assert!(!base.join(".gemini").exists());
        // MCP 落到 .agents/mcp_config.json（JsonAntigravity）。
        let doc: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(base.join(".agents/mcp_config.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(doc["mcpServers"]["ag-server"]["command"], "npx");
        cleanup(&base);
    }

    #[test]
    fn full_mode_creates_pi_dirs_and_mcp_files() {
        let base = scratch("pi-full");
        let agents = vec![req("pi")];
        let result = init_project_config(
            base.to_str().unwrap(),
            &agents,
            &InitMode::Full,
            false,
            &[mcp_draft("shared-server")],
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(result.errors.is_empty(), "{:?}", result.errors);

        assert!(base.join("AGENTS.md").is_file());
        // 项目侧无 agent 层，也不建自建 skills 目录。
        assert!(!base.join(".pi/agent").exists());
        assert!(!base.join(".pi/skills").exists());

        let path = ".pi/mcp.json";
        let doc: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(base.join(path)).unwrap()).unwrap();
        assert_eq!(doc["mcpServers"]["shared-server"]["command"], "npx");

        cleanup(&base);
    }

    #[test]
    fn project_pi_rejects_sse_mcp() {
        let base = scratch("pi-sse-reject");
        let sse = McpDraft {
            title: "sse-server".into(),
            transport: "sse".into(),
            command: String::new(),
            args: vec![],
            env: std::collections::HashMap::new(),
            url: "https://example.com/sse".into(),
            headers: std::collections::HashMap::new(),
        };
        let result = init_project_config(
            base.to_str().unwrap(),
            &[req("pi")],
            &InitMode::Full,
            false,
            &[sse],
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(
            result.errors.iter().any(|e| e.contains("SSE")),
            "{:?}",
            result.errors
        );
        // 不写文件。
        assert!(!base.join(".pi/mcp.json").exists());
        cleanup(&base);
    }

    #[test]
    fn project_omo_rejects_sse_mcp() {
        let base = scratch("omo-sse-reject");
        let sse = McpDraft {
            title: "sse-server".into(),
            transport: "sse".into(),
            command: String::new(),
            args: vec![],
            env: std::collections::HashMap::new(),
            url: "https://example.com/sse".into(),
            headers: std::collections::HashMap::new(),
        };
        let result = init_project_config(
            base.to_str().unwrap(),
            &[req("omo")],
            &InitMode::Full,
            false,
            &[sse],
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(
            result.errors.iter().any(|e| e.contains("SSE")),
            "{:?}",
            result.errors
        );
        // 不写文件。
        assert!(!base.join(".omo/mcp.json").exists());
        cleanup(&base);
    }

    #[test]
    fn project_omp_accepts_sse_and_writes_mcp() {
        let base = scratch("omp-sse");
        let sse = McpDraft {
            title: "sse-server".into(),
            transport: "sse".into(),
            command: String::new(),
            args: vec![],
            env: std::collections::HashMap::new(),
            url: "https://example.com/sse".into(),
            headers: std::collections::HashMap::new(),
        };
        let result = init_project_config(
            base.to_str().unwrap(),
            &[req("oh-my-pi")],
            &InitMode::Full,
            false,
            &[sse],
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(result.errors.is_empty(), "{:?}", result.errors);

        assert!(base.join("AGENTS.md").is_file());
        // 项目侧单层 `.omp`，不建 agent 层或自建 skills 目录。
        assert!(!base.join(".omp/agent").exists());
        assert!(!base.join(".omp/skills").exists());
        let doc: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(base.join(".omp/mcp.json")).unwrap()).unwrap();
        assert_eq!(doc["mcpServers"]["sse-server"]["type"], "sse");
        cleanup(&base);
    }

    #[test]
    fn project_omo_writes_omo_mcp_json() {
        let base = scratch("omo-mcp");
        let draft = McpDraft {
            title: "demo-server".into(),
            transport: "stdio".into(),
            command: "node".into(),
            args: vec!["server.js".into()],
            env: std::collections::HashMap::new(),
            url: String::new(),
            headers: std::collections::HashMap::new(),
        };
        let result = init_project_config(
            base.to_str().unwrap(),
            &[req("omo")],
            &InitMode::Full,
            false,
            &[draft],
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(result.errors.is_empty(), "{:?}", result.errors);

        assert!(base.join("AGENTS.md").is_file());
        // 项目级 MCP 落在 `.omo/mcp.json`，不建自建 skills 目录。
        assert!(!base.join(".omo/skills").exists());
        assert!(!base.join(".mcp.json").exists());
        assert!(!base.join("opencode.json").exists());
        let doc: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(base.join(".omo/mcp.json")).unwrap()).unwrap();
        assert_eq!(doc["mcpServers"]["demo-server"]["command"], "node");
        cleanup(&base);
    }

    #[test]
    fn project_trae_cn_writes_trae_mcp_json() {
        let base = scratch("trae-cn");
        let result = init_project_config(
            base.to_str().unwrap(),
            &[req("trae-cn")],
            &InitMode::Full,
            false,
            &[mcp_draft("trae-server")],
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(result.errors.is_empty(), "{:?}", result.errors);

        assert!(base.join("AGENTS.md").is_file());
        assert!(!base.join(".trae/skills").exists());
        let doc: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(base.join(".trae/mcp.json")).unwrap())
                .unwrap();
        assert_eq!(doc["mcpServers"]["trae-server"]["command"], "npx");
        cleanup(&base);
    }

    #[test]
    fn project_qoder_cn_writes_settings_without_touching_root_mcp_json() {
        let base = scratch("qoder-cn");
        // 同项目其它 Agent 的 `.mcp.json` 与 Qoder 设置链无关，必须保持原样。
        let other_mcp =
            "{\n  \"mcpServers\": {\n    \"claude-only\": { \"command\": \"claude\" }\n  }\n}\n";
        fs::write(base.join(".mcp.json"), other_mcp).unwrap();
        // 既有用户设置键必须保留。
        fs::create_dir_all(base.join(".qoder")).unwrap();
        fs::write(
            base.join(".qoder/settings.json"),
            "{\n  \"model\": \"qwen3-coder\"\n}\n",
        )
        .unwrap();

        let result = init_project_config(
            base.to_str().unwrap(),
            &[req("qoder-cn")],
            &InitMode::Full,
            false,
            &[mcp_draft("qoder-server")],
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(result.errors.is_empty(), "{:?}", result.errors);

        assert!(base.join("AGENTS.md").is_file());
        assert!(!base.join(".qoder/skills").exists());
        assert_eq!(
            fs::read_to_string(base.join(".mcp.json")).unwrap(),
            other_mcp
        );
        let doc: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(base.join(".qoder/settings.json")).unwrap())
                .unwrap();
        assert_eq!(doc["model"], "qwen3-coder");
        assert_eq!(doc["mcpServers"]["qoder-server"]["command"], "npx");
        cleanup(&base);
    }

    #[test]
    fn skip_existing_without_overwrite() {
        let base = scratch("skip");
        fs::write(base.join("AGENTS.md"), "user content\n").unwrap();
        let result = init_project_config(
            base.to_str().unwrap(),
            &[req("workbuddy")],
            &InitMode::Full,
            false,
            &[],
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(result.skipped.iter().any(|p| p.ends_with("AGENTS.md")));
        assert_eq!(
            fs::read_to_string(base.join("AGENTS.md")).unwrap(),
            "user content\n"
        );
        cleanup(&base);
    }

    #[test]
    fn overwrite_file_but_not_nonempty_dir() {
        let base = scratch("overwrite-safe");
        let lib_skill = scratch("overwrite-safe-src");
        fs::write(lib_skill.join("SKILL.md"), "---\nname: demo\n---\n").unwrap();
        // User-owned nonempty .claude/skills must survive overwrite.
        fs::create_dir_all(base.join(".claude/skills")).unwrap();
        fs::write(base.join(".claude/skills/keep.md"), "keep\n").unwrap();
        let sources = vec![("demo".to_string(), lib_skill.clone())];

        // Full mode + overwrite: the nonempty real directory is never wiped;
        // the skills-link attempt records a nonempty-dir error instead.
        let result = run_init(
            &base,
            &[req("claude-code")],
            &InitMode::Full,
            true,
            &[],
            &sources,
            SkillInstallMode::Link,
            false,
        );
        assert!(
            base.join(".claude/skills/keep.md").is_file(),
            "user skill must survive"
        );
        assert!(
            result.errors.iter().any(|e| e.contains("非空目录")),
            "expected nonempty-dir error, got: {:?}",
            result.errors
        );
        cleanup(&base);
        cleanup(&lib_skill);
    }

    #[test]
    fn operation_messages_use_real_paths() {
        // 操作结果/确认提示属 b 类：必须保留真实路径，不得折叠成 ~。
        let _home_guard = crate::config::lock_home_for_test();
        let home = dirs::home_dir().expect("home");
        let target = home.join(".agents").join("AGENTS.md");
        assert_eq!(real_path(&target), target.to_string_lossy());
        assert!(!real_path(&target).starts_with('~'));
    }

    #[test]
    fn check_reports_shared_guide_for_claude_code() {
        let base = scratch("check");
        fs::write(base.join("AGENTS.md"), "x\n").unwrap();
        fs::write(base.join("CLAUDE.md"), "x\n").unwrap();
        let result = check_project_config_exists(
            base.to_str().unwrap(),
            &[req("claude-code")],
            &InitMode::Full,
            &[],
            false,
        )
        .unwrap();
        let paths: Vec<_> = result.existing.iter().map(|e| e.path.clone()).collect();
        assert_eq!(paths.iter().filter(|p| p.ends_with("AGENTS.md")).count(), 1);
        // claude-code 无指针文件，既有 CLAUDE.md 不被纳入探测结果。
        assert!(!paths.iter().any(|p| p.ends_with("CLAUDE.md")), "{paths:?}");
        assert!(paths.iter().any(|p| p.ends_with("AGENTS.md")), "{paths:?}");
        cleanup(&base);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_mode_skips_skeleton_subdir_links() {
        let base = scratch("symlink");
        let result = init_project_config(
            base.to_str().unwrap(),
            &[req("claude-code"), req("codex")],
            &InitMode::Symlink,
            false,
            &[],
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(result.errors.is_empty(), "{:?}", result.errors);

        let agents_md = fs::read_to_string(base.join("AGENTS.md")).unwrap();
        assert_eq!(
            agents_md,
            "# AGENTS.md\n\nProject-specific guidance for AI coding agents working on this repository.\n"
        );
        assert!(!base.join(".agents/AGENTS.md").exists());

        // 当前聚焦 AGENTS.md / skills / MCP：不再建 commands/rules/agents 等共享子目录与链接。
        assert!(base.join(".claude").is_dir());
        assert!(!base.join(".claude/commands").exists());
        assert!(!base.join(".claude/agents").exists());
        assert!(!base.join(".agents/commands").exists());
        assert!(!base.join(".agents/rules").exists());

        // 共享 AGENTS.md 只写一次；claude-code 不再生成 CLAUDE.md 指针。
        assert!(base.join("AGENTS.md").is_file());
        assert!(!base.join("CLAUDE.md").exists());

        cleanup(&base);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_mode_pi_uses_single_layer_no_own_skills_link() {
        let base = scratch("pi-symlink");
        let result = init_project_config(
            base.to_str().unwrap(),
            &[req("pi")],
            &InitMode::Symlink,
            false,
            &[],
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(result.errors.is_empty(), "{:?}", result.errors);

        // Pi 项目位为单层 `.pi`，无 agent 层，也不链自己的 skills 目录。
        assert!(base.join(".pi").is_dir());
        assert!(!base.join(".pi/agent").exists());
        assert!(!base.join(".pi/skills").exists());
        assert!(!base.join(".pi").join("commands").exists());
        cleanup(&base);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_overwrite_replaces_old_link_not_target() {
        let base = scratch("symlink-ow");
        let lib_skill = scratch("symlink-ow-src");
        fs::write(lib_skill.join("SKILL.md"), "---\nname: demo\n---\n").unwrap();
        let sources = vec![("demo".to_string(), lib_skill.clone())];
        fs::create_dir_all(base.join(".claude")).unwrap();
        // Pre-seed a wrong link to a nonexistent dir; ensure the shared store is safe.
        std::os::unix::fs::symlink("../nowhere", base.join(".claude/skills")).unwrap();

        let result = run_init(
            &base,
            &[req("claude-code")],
            &InitMode::Symlink,
            true,
            &[],
            &sources,
            SkillInstallMode::Copy,
            false,
        );
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        // shared store content intact
        assert!(base.join(".agents/skills/demo/SKILL.md").is_file());
        // old wrong link replaced with a link to the shared store
        assert_eq!(
            fs::read_link(base.join(".claude/skills")).unwrap(),
            PathBuf::from("../.agents/skills")
        );
        cleanup(&base);
        cleanup(&lib_skill);
    }

    fn mcp_draft(title: &str) -> McpDraft {
        McpDraft {
            title: title.to_string(),
            transport: "stdio".into(),
            command: "npx".into(),
            args: vec!["-y".into(), "some-mcp-package".into()],
            env: std::collections::HashMap::new(),
            url: String::new(),
            headers: std::collections::HashMap::new(),
        }
    }

    #[test]
    fn mcp_written_to_project_files_and_deduped() {
        let base = scratch("mcp");
        let agents = vec![req("claude-code"), req("workbuddy"), req("codex")];
        let mcps = vec![mcp_draft("shared-server")];
        let result = init_project_config(
            base.to_str().unwrap(),
            &agents,
            &InitMode::Full,
            false,
            &mcps,
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(result.errors.is_empty(), "{:?}", result.errors);

        // claude-code 写仓库根 `.mcp.json`，workbuddy 写 `.workbuddy/mcp.json`，
        // 两个独立文件分别写入，不再去重为同一目标。
        let mcp_json = base.join(".mcp.json");
        assert!(mcp_json.is_file());
        let doc: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&mcp_json).unwrap()).unwrap();
        let server = &doc["mcpServers"]["shared-server"];
        assert_eq!(server["command"], "npx");
        assert_eq!(server["args"][0], "-y");

        let wb_json = base.join(".workbuddy/mcp.json");
        assert!(wb_json.is_file());
        let wb_doc: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&wb_json).unwrap()).unwrap();
        assert_eq!(wb_doc["mcpServers"]["shared-server"]["command"], "npx");

        let mcp_lines = result
            .created
            .iter()
            .filter(|p| p.contains("mcp.json"))
            .count();
        assert_eq!(mcp_lines, 2, "created: {:?}", result.created);

        // codex project MCP lands in TOML dialect
        let toml_text = fs::read_to_string(base.join(".codex/config.toml")).unwrap();
        assert!(toml_text.contains("mcp_servers"), "{toml_text}");
        assert!(toml_text.contains("shared-server"), "{toml_text}");
        assert!(toml_text.contains("command = \"npx\""), "{toml_text}");
        cleanup(&base);
    }

    #[test]
    fn mcp_merge_preserves_existing_file_content() {
        let base = scratch("mcp-merge");
        fs::create_dir_all(base.join(".agents")).unwrap();
        fs::write(
            base.join(".agents/mcp_config.json"),
            "{\n  \"theme\": \"dark\",\n  \"mcpServers\": {\n    \"keep\": { \"command\": \"x\" }\n  }\n}\n",
        )
        .unwrap();
        let mcps = vec![mcp_draft("new-server")];
        let result = init_project_config(
            base.to_str().unwrap(),
            &[req("antigravity")],
            &InitMode::Full,
            false,
            &mcps,
            &[],
            SkillInstallMode::Link,
            false,
        )
        .unwrap();
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        let doc: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(base.join(".agents/mcp_config.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(doc["theme"], "dark");
        assert_eq!(doc["mcpServers"]["keep"]["command"], "x");
        assert_eq!(doc["mcpServers"]["new-server"]["command"], "npx");
        cleanup(&base);
    }

    #[cfg(unix)]
    #[test]
    fn skills_copy_installs_into_shared_store() {
        let base = scratch("skills-copy");
        let lib_skill = scratch("skills-copy-src");
        fs::write(lib_skill.join("SKILL.md"), "---\nname: demo\n---\n").unwrap();
        fs::write(lib_skill.join("extra.txt"), "x\n").unwrap();
        let sources = vec![("demo".to_string(), lib_skill.clone())];
        let result = run_init(
            &base,
            &[req("claude-code"), req("workbuddy")],
            &InitMode::Full,
            false,
            &[],
            &sources,
            SkillInstallMode::Copy,
            false,
        );
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert!(base.join(".agents/skills/demo/SKILL.md").is_file());
        assert!(base.join(".agents/skills/demo/extra.txt").is_file());
        assert!(!fs::symlink_metadata(base.join(".agents/skills/demo"))
            .unwrap()
            .file_type()
            .is_symlink());
        // source untouched
        assert!(lib_skill.join("SKILL.md").is_file());
        cleanup(&base);
        cleanup(&lib_skill);
    }

    #[cfg(unix)]
    /// 5.3：勾「技能全局」时，一个 Agent 都不勾也会给所有「已安装 + 自建目录」的 Agent 建链。
    #[test]
    fn skills_global_links_installed_agents_without_selecting_them() {
        let _installed = InstalledOverride::set(true);
        let base = scratch("skills-global-only");
        let lib_skill = scratch("skills-global-only-src");
        fs::write(lib_skill.join("SKILL.md"), "---\nname: demo\n---\n").unwrap();
        let sources = vec![("demo".to_string(), lib_skill.clone())];

        let result = run_init(
            &base,
            &[],
            &InitMode::Full,
            false,
            &[],
            &sources,
            SkillInstallMode::Link,
            true,
        );
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert!(fs::symlink_metadata(base.join(".agents/skills/demo")).is_ok());
        for dir in [".claude", ".workbuddy"] {
            let link = base.join(dir).join("skills");
            assert!(
                fs::symlink_metadata(&link)
                    .unwrap()
                    .file_type()
                    .is_symlink(),
                "{dir} 应因「技能全局」而建链"
            );
        }
        cleanup(&base);
    }

    /// 5.3 反例：不勾「技能全局」且不勾任何 Agent 时，不建链。
    #[test]
    fn skills_global_off_links_nothing_when_no_agent_selected() {
        let _installed = InstalledOverride::set(true);
        let base = scratch("skills-global-off");
        let lib_skill = scratch("skills-global-off-src");
        fs::write(lib_skill.join("SKILL.md"), "---\nname: demo\n---\n").unwrap();
        let sources = vec![("demo".to_string(), lib_skill.clone())];

        let result = run_init(
            &base,
            &[],
            &InitMode::Full,
            false,
            &[],
            &sources,
            SkillInstallMode::Link,
            false,
        );
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert!(!base.join(".claude/skills").exists());
        assert!(!base.join(".workbuddy/skills").exists());
        cleanup(&base);
    }

    /// 5.1：本机没装的 Agent 不建 skills 链（技能实体仍然进共享位）。
    #[test]
    fn skills_links_skip_agents_that_are_not_installed() {
        let _installed = InstalledOverride::set(false);
        let base = scratch("skills-install-gate-off");
        let lib_skill = scratch("skills-install-gate-off-src");
        fs::write(lib_skill.join("SKILL.md"), "---\nname: demo\n---\n").unwrap();
        let sources = vec![("demo".to_string(), lib_skill.clone())];

        let result = run_init(
            &base,
            &[req("claude-code"), req("workbuddy")],
            &InitMode::Full,
            false,
            &[],
            &sources,
            SkillInstallMode::Link,
            false,
        );
        assert!(result.errors.is_empty(), "{:?}", result.errors);

        // 技能实体照样进共享位
        assert!(fs::symlink_metadata(base.join(".agents/skills/demo")).is_ok());
        // 但两个 Agent 本机都没装 -> 不建链
        assert!(
            !base.join(".claude/skills").exists(),
            "未安装的 Agent 不得建链"
        );
        assert!(
            !base.join(".workbuddy/skills").exists(),
            "未安装的 Agent 不得建链"
        );
        cleanup(&base);
    }

    /// 5.1：本机已装时才建链（不依赖跑测试的机器装了什么）。
    #[test]
    fn skills_links_are_created_for_installed_agents() {
        let _installed = InstalledOverride::set(true);
        let base = scratch("skills-install-gate-on");
        let lib_skill = scratch("skills-install-gate-on-src");
        fs::write(lib_skill.join("SKILL.md"), "---\nname: demo\n---\n").unwrap();
        let sources = vec![("demo".to_string(), lib_skill.clone())];

        let result = run_init(
            &base,
            &[req("claude-code")],
            &InitMode::Full,
            false,
            &[],
            &sources,
            SkillInstallMode::Link,
            false,
        );
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        let link = base.join(".claude/skills");
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink(),
            "已安装的 Agent 应建链"
        );
        cleanup(&base);
    }

    #[test]
    fn skills_link_mode_links_shared_store_and_agents() {
        // 断言依赖「Agent 已安装」这个前提，显式固定住，避免结果随本机装了什么而变
        let _installed = InstalledOverride::set(true);
        let base = scratch("skills-link");
        let lib_skill = scratch("skills-link-src");
        fs::write(lib_skill.join("SKILL.md"), "---\nname: demo\n---\n").unwrap();
        let sources = vec![("demo".to_string(), lib_skill.clone())];
        let result = run_init(
            &base,
            &[req("claude-code"), req("workbuddy")],
            &InitMode::Full,
            false,
            &[],
            &sources,
            SkillInstallMode::Link,
            false,
        );
        assert!(result.errors.is_empty(), "{:?}", result.errors);

        let store_entry = base.join(".agents/skills/demo");
        assert!(fs::symlink_metadata(&store_entry)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_link(&store_entry).unwrap(), lib_skill);

        // Full mode: each agent's skills dir links to the shared store
        for dir in [".claude", ".workbuddy"] {
            let link = base.join(dir).join("skills");
            assert!(
                fs::symlink_metadata(&link)
                    .unwrap()
                    .file_type()
                    .is_symlink(),
                "{dir}"
            );
            assert_eq!(
                fs::read_link(&link).unwrap(),
                PathBuf::from("../.agents/skills")
            );
        }
        // skills resolvable through the agent link
        assert!(base.join(".claude/skills/demo/SKILL.md").is_file());
        cleanup(&base);
        cleanup(&lib_skill);
    }

    #[cfg(unix)]
    #[test]
    fn skills_symlink_mode_uses_existing_shared_links() {
        let _installed = InstalledOverride::set(true);
        let base = scratch("skills-symlink-mode");
        let lib_skill = scratch("skills-symlink-src");
        fs::write(lib_skill.join("SKILL.md"), "---\nname: demo\n---\n").unwrap();
        let sources = vec![("demo".to_string(), lib_skill.clone())];
        let result = run_init(
            &base,
            &[req("claude-code"), req("codex")],
            &InitMode::Symlink,
            false,
            &[],
            &sources,
            SkillInstallMode::Copy,
            false,
        );
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert!(base.join(".agents/skills/demo/SKILL.md").is_file());
        // agent skills link from the skeleton points at the same store
        assert_eq!(
            fs::read_link(base.join(".claude/skills")).unwrap(),
            PathBuf::from("../.agents/skills")
        );
        assert!(base.join(".claude/skills/demo/SKILL.md").is_file());
        cleanup(&base);
        cleanup(&lib_skill);
    }

    #[cfg(unix)]
    #[test]
    fn skills_existing_entry_skipped_without_overwrite() {
        let base = scratch("skills-skip");
        let lib_skill = scratch("skills-skip-src");
        fs::write(lib_skill.join("SKILL.md"), "---\nname: demo\n---\n").unwrap();
        fs::create_dir_all(base.join(".agents/skills/demo")).unwrap();
        fs::write(base.join(".agents/skills/demo/user.txt"), "keep\n").unwrap();
        let sources = vec![("demo".to_string(), lib_skill.clone())];
        let result = run_init(
            &base,
            &[req("claude-code")],
            &InitMode::Full,
            false,
            &[],
            &sources,
            SkillInstallMode::Copy,
            false,
        );
        assert!(result
            .skipped
            .iter()
            .any(|p| p.ends_with(".agents/skills/demo")));
        assert_eq!(
            fs::read_to_string(base.join(".agents/skills/demo/user.txt")).unwrap(),
            "keep\n"
        );

        // Even with overwrite, a non-empty real directory is never wiped
        let result2 = run_init(
            &base,
            &[req("claude-code")],
            &InitMode::Full,
            true,
            &[],
            &sources,
            SkillInstallMode::Copy,
            false,
        );
        assert!(
            result2.errors.iter().any(|e| e.contains("非空目录")),
            "expected nonempty-dir error, got: {:?}",
            result2.errors
        );
        assert_eq!(
            fs::read_to_string(base.join(".agents/skills/demo/user.txt")).unwrap(),
            "keep\n"
        );
        cleanup(&base);
        cleanup(&lib_skill);
    }

    #[test]
    fn minimax_code_project_skeleton_full_and_symlink() {
        for (tag, mode) in [("full", InitMode::Full), ("symlink", InitMode::Symlink)] {
            let base = scratch(&format!("minimax-{tag}"));
            let lib_skill = scratch("minimax-lib-skill");
            fs::write(lib_skill.join("SKILL.md"), "# demo\n").unwrap();
            let sources = vec![("demo".to_string(), lib_skill.clone())];

            let result = run_init(
                &base,
                &[req("minimax-code")],
                &mode,
                false,
                &[mcp_draft("shared-server")],
                &sources,
                SkillInstallMode::Copy,
                false,
            );
            assert!(result.errors.is_empty(), "{:?}", result.errors);

            assert!(base.join("AGENTS.md").is_file());
            assert!(base.join(".minimax").is_dir());
            // 原生读共享 `.agents/skills`，不建也不链 `.minimax/skills`。
            assert!(base.join(".agents/skills/demo/SKILL.md").is_file());
            assert!(!base.join(".minimax/skills").exists());

            let doc: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(base.join(".mcp.json")).unwrap()).unwrap();
            assert_eq!(doc["mcpServers"]["shared-server"]["command"], "npx");

            cleanup(&base);
            cleanup(&lib_skill);
        }
    }

    #[test]
    fn minimax_code_project_mcp_preserves_unknown_fields() {
        let base = scratch("minimax-mcp-preserve");
        fs::write(
            base.join(".mcp.json"),
            r#"{"mcpServers":{"shared-server":{"type":"stdio","command":"old","enabled":false}},"unrelated":{"keep":true}}"#,
        )
        .unwrap();

        let result = run_init(
            &base,
            &[req("minimax-code")],
            &InitMode::Full,
            false,
            &[mcp_draft("shared-server")],
            &[],
            SkillInstallMode::Link,
            false,
        );
        assert!(result.errors.is_empty(), "{:?}", result.errors);

        let doc: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(base.join(".mcp.json")).unwrap()).unwrap();
        let entry = &doc["mcpServers"]["shared-server"];
        assert_eq!(entry["command"], "npx");
        assert_eq!(entry["enabled"], false);
        assert_eq!(doc["unrelated"]["keep"], true);
        cleanup(&base);
    }

    #[test]
    fn minimax_code_and_claude_code_share_root_mcp_json() {
        let base = scratch("minimax-claude-mcp");
        fs::write(
            base.join(".mcp.json"),
            r#"{"mcpServers":{"other":{"type":"stdio","command":"keep"}},"unrelated":{"keep":true}}"#,
        )
        .unwrap();

        let result = run_init(
            &base,
            &[req("claude-code"), req("minimax-code")],
            &InitMode::Full,
            false,
            &[mcp_draft("shared-server")],
            &[],
            SkillInstallMode::Link,
            false,
        );
        assert!(result.errors.is_empty(), "{:?}", result.errors);

        let doc: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(base.join(".mcp.json")).unwrap()).unwrap();
        let servers = doc["mcpServers"].as_object().unwrap();
        assert_eq!(servers.len(), 2, "{servers:?}");
        assert_eq!(doc["mcpServers"]["shared-server"]["command"], "npx");
        assert_eq!(doc["mcpServers"]["other"]["command"], "keep");
        assert_eq!(doc["unrelated"]["keep"], true);
        cleanup(&base);
    }

    #[test]
    fn shared_root_mcp_json_keeps_unknown_fields_regardless_of_agent_order() {
        for (tag, order) in [
            ("minimax-first", [req("minimax-code"), req("claude-code")]),
            ("claude-first", [req("claude-code"), req("minimax-code")]),
        ] {
            let base = scratch(&format!("shared-mcp-{tag}"));
            fs::write(
                base.join(".mcp.json"),
                r#"{"mcpServers":{"shared-server":{"type":"stdio","command":"old","enabled":false}}}"#,
            )
            .unwrap();

            let result = run_init(
                &base,
                &order,
                &InitMode::Full,
                false,
                &[mcp_draft("shared-server")],
                &[],
                SkillInstallMode::Link,
                false,
            );
            assert!(result.errors.is_empty(), "{:?}", result.errors);

            let doc: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(base.join(".mcp.json")).unwrap()).unwrap();
            assert_eq!(doc["mcpServers"]["shared-server"]["command"], "npx");
            // 共享文件上不因勾选顺序把用户禁用的 server 意外启用。
            assert_eq!(
                doc["mcpServers"]["shared-server"]["enabled"], false,
                "{tag}"
            );
            cleanup(&base);
        }
    }

    #[test]
    fn check_lists_skill_entries() {
        let _installed = InstalledOverride::set(true);
        let base = scratch("check-skills");
        fs::create_dir_all(base.join(".agents/skills/demo")).unwrap();
        let result = check_project_config_exists(
            base.to_str().unwrap(),
            &[req("claude-code")],
            &InitMode::Full,
            &["demo".to_string()],
            false,
        )
        .unwrap();
        let paths: Vec<_> = result.existing.iter().map(|e| e.path.clone()).collect();
        assert!(paths.iter().any(|p| p.ends_with(".agents")), "{paths:?}");
        assert!(paths.iter().any(|p| p.ends_with("demo")), "{paths:?}");
        cleanup(&base);
    }
}
