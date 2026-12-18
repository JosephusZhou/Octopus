//! 集中式 Agent 注册表：agent 身份 + 发现路径 + MCP 方言/路径 + Skills 根，
//! 作为 `sniff` / `mcp_config` / `skills` 三处的单一数据源。
//!
//! 新增一个 agent 只需在 `AGENTS` 里加一条 `AgentSpec`（外加 `mcp_config` 中
//! 若有全新的路径解析方式才需扩展 `McpPath`）。`name` 是跨模块隐式主键，务必唯一稳定。

/// MCP 配置文件的写入方言。变体名与 `mcp_config` 内的分派保持一致。
#[derive(Clone, Copy)]
pub enum McpDialect {
    /// Codex: `config.toml` → `[mcp_servers.*]`
    TomlMcpServers,
    /// Claude Desktop / WorkBuddy / Pi / Oh-My-Pi / OmO: 顶层 `mcpServers`
    JsonMcpServers,
    /// OpenCode: 顶层 `mcp`（JSON/JSONC）
    JsonMcp,
    /// Antigravity（闭源 Google App/CLI）: `mcpServers`，远程用 `serverUrl`
    JsonAntigravity,
    /// Claude Code: `~/.claude.json` 顶层 `mcpServers`
    ClaudeJsonUser,
}

/// MCP 配置文件路径的解析方式（含需运行时探测的特殊场景）。
#[derive(Clone, Copy)]
pub enum McpPath {
    /// 相对用户主目录的固定路径，如 `.codex/config.toml`。
    Fixed(&'static str),
    /// OpenCode: `~/.config/opencode/opencode.{jsonc,json}`（存在优先，默认 `.json`）。
    OpencodeConfig,
    /// Claude Desktop: 在 `~/Library/Application Support` 下扫描。
    ClaudeDesktopScan,
    /// 平台应用数据目录下的产品子目录，如 `("Trae CN", "User/mcp.json")`。
    AppUserData {
        product: &'static str,
        file: &'static str,
    },
}

/// 单个 agent 的 MCP 映射。
pub struct McpSpec {
    pub dialect: McpDialect,
    pub path: McpPath,
    /// 是否按 JSONC（json5）解析写入。`OpencodeConfig` 由运行时依扩展名判定，此处填 `false`。
    pub jsonc: bool,
}

/// 一个 agent 的完整规格：身份 + 发现 + MCP + Skills。
pub struct AgentSpec {
    pub name: &'static str,
    pub display_name: &'static str,
    pub icon: &'static str,

    // ---- 发现（sniff）----
    /// 静态安装路径（App 和/或 CLI 的固定位置）。
    pub bin_paths: &'static [&'static str],
    /// 在 `PATH` 中搜索的 CLI 可执行名（按顺序，命中即止）。
    pub search_names: &'static [&'static str],
    /// 配置目录候选。
    pub config_paths: &'static [&'static str],
    /// 是否扫描 `~/Library/Application Support` 找 Claude Desktop 配置目录。
    pub scan_app_support: bool,

    // ---- MCP ----
    pub mcp: McpSpec,
    /// 该 Agent 的 MCP 是否由 Octopus 统一管理（false 表示配置独立、详情页不展示 MCP 板块）。
    pub mcp_managed: bool,

    // ---- Skills ----
    /// Skills 目录候选（相对 `~`）；扫描按序、写入取第一个。
    pub skills_roots: &'static [&'static str],
    pub skills_supported: bool,

    /// 该 Agent 是否直接读取跨 Agent 公共 Skills 目录 `~/.agents/skills`。
    ///
    /// 结论来源（2026-12 确认，用户实机验证；当时实测版本 codex 0.177.4、pi 1.10.0、
    /// claude-code 2.1.347，其余 Agent 未单独记版本）：9 个读（codex / pi / oh-my-pi / omo /
    /// minimax-code / antigravity / opencode / trae-cn / qoder-cn），3 个不读
    /// （claude-code / workbuddy 只读自己的 skills 目录；claude-desktop 没有 skills 目录）。
    ///
    /// 两处已过时的早期口径（勿再据此改回）：
    /// - OmO 早期调研未覆盖，实际会读公共目录；
    /// - Antigravity 早期调研写它读 `~/.gemini/skills` 或 `~/.gemini/antigravity-cli/skills`，
    ///   属 Gemini CLI 时代旧口径。谷歌现在把 App 与 CLI 都推荐到 `~/.gemini/config`，
    ///   Octopus 登记的正是该路径，因此不存在 App/CLI 口径分裂。
    pub reads_shared_skills: bool,

    /// 全局提示词文件名（相对配置目录），None 表示该 Agent 不支持全局提示词编辑。
    pub prompt_file: Option<&'static str>,

    /// 共享物理配置根标识（多个 agent 指向同一物理根时使用）；`None` 表示独立。
    /// 用于 MCP/Skills 写入去重，避免对同一物理根写两次。
    pub shared_root: Option<&'static str>,
}

/// 全部已登记的 agent。顺序即 UI 呈现与扫描顺序。
pub fn agents() -> &'static [AgentSpec] {
    AGENTS
}

/// 按 sniff `name` 查找规格。
pub fn find(name: &str) -> Option<&'static AgentSpec> {
    AGENTS.iter().find(|a| a.name == name)
}

/// 注册表中的展示位次；未登记的 name（手动添加）排在最后。
pub fn display_order(name: &str) -> usize {
    AGENTS
        .iter()
        .position(|a| a.name == name)
        .unwrap_or(usize::MAX)
}

/// Windows 上额外的静态安装路径候选（从环境变量解析，不硬编码盘符）。
/// 在 `cfg(windows)` 的 sniff 中与 `bin_paths` 合并；其它平台返回空。
#[cfg(windows)]
pub fn windows_bin_candidates(spec: &AgentSpec) -> Vec<std::path::PathBuf> {
    windows_bin_candidates_with_env(spec, &|var| crate::platform::windows_env_path(var, ""))
}

#[cfg(any(windows, test))]
fn push_unique(out: &mut Vec<std::path::PathBuf>, p: Option<std::path::PathBuf>) {
    if let Some(p) = p {
        if !out.iter().any(|x| x == &p) {
            out.push(p);
        }
    }
}

#[cfg(any(windows, test))]
fn env_join(
    env: &dyn Fn(&str) -> Option<std::path::PathBuf>,
    var: &str,
    relative: &str,
) -> Option<std::path::PathBuf> {
    let mut p = env(var)?;
    for part in relative.split(['/', '\\']) {
        if !part.is_empty() {
            p.push(part);
        }
    }
    Some(p)
}

/// 桌面 App 的三个安装根：`%LOCALAPPDATA%\Programs`、`%PROGRAMFILES%`、`%PROGRAMFILES(X86)%`。
#[cfg(any(windows, test))]
fn push_app_candidates(
    out: &mut Vec<std::path::PathBuf>,
    env: &dyn Fn(&str) -> Option<std::path::PathBuf>,
    product: &str,
    exe: &str,
) {
    for (var, base) in [
        ("LOCALAPPDATA", "Programs"),
        ("PROGRAMFILES", ""),
        ("PROGRAMFILES(X86)", ""),
    ] {
        push_unique(out, env_join(env, var, &format!("{base}/{product}")));
        push_unique(out, env_join(env, var, &format!("{base}/{product}/{exe}")));
    }
}

/// `windows_bin_candidates` 的纯函数形式：环境变量由调用方注入，便于在非 Windows 上单测。
#[cfg(any(windows, test))]
pub fn windows_bin_candidates_with_env(
    spec: &AgentSpec,
    env: &dyn Fn(&str) -> Option<std::path::PathBuf>,
) -> Vec<std::path::PathBuf> {
    use std::path::PathBuf;

    let mut out: Vec<PathBuf> = Vec::new();
    match spec.name {
        "codex" => push_app_candidates(&mut out, env, "Codex", "Codex.exe"),
        "claude-desktop" => push_app_candidates(&mut out, env, "Claude", "Claude.exe"),
        "opencode" => {
            push_app_candidates(&mut out, env, "OpenCode", "OpenCode.exe");
            // 安装脚本落盘目录：默认 `%USERPROFILE%\.opencode\bin`，可用 OPENCODE_INSTALL_DIR 直接覆盖该目录
            if let Some(dir) = env("OPENCODE_INSTALL_DIR") {
                push_unique(&mut out, Some(dir.join("opencode.exe")));
            }
            push_unique(
                &mut out,
                env_join(env, "USERPROFILE", ".opencode/bin/opencode.exe"),
            );
        }
        "antigravity" => push_app_candidates(&mut out, env, "Antigravity", "Antigravity.exe"),
        "workbuddy" => push_app_candidates(&mut out, env, "WorkBuddy", "WorkBuddy.exe"),
        "trae-cn" => push_app_candidates(&mut out, env, "Trae CN", "Trae CN.exe"),
        "qoder-cn" => push_app_candidates(&mut out, env, "Qoder CN", "Qoder CN.exe"),
        "pi" => {
            // 官方 PowerShell 安装器的托管目录 `<agent-dir>\bin\pi.cmd`；
            // agent-dir 默认 `%USERPROFILE%\.pi\agent`，可用 PI_CODING_AGENT_DIR / PI_MANAGED_BIN_DIR 覆盖
            if let Some(bin) = env("PI_MANAGED_BIN_DIR") {
                push_unique(&mut out, Some(bin.join("pi.cmd")));
            }
            let agent_dir =
                env("PI_CODING_AGENT_DIR").or_else(|| env_join(env, "USERPROFILE", ".pi/agent"));
            if let Some(dir) = agent_dir {
                push_unique(&mut out, Some(dir.join("bin").join("pi.cmd")));
            }
        }
        "oh-my-pi" => {
            // 官方 install.ps1 落盘目录：默认 `%LOCALAPPDATA%\omp`，可用 PI_INSTALL_DIR 覆盖
            if let Some(dir) = env("PI_INSTALL_DIR") {
                push_unique(&mut out, Some(dir.join("omp.exe")));
            }
            push_unique(&mut out, env_join(env, "LOCALAPPDATA", "omp/omp.exe"));
        }
        "omo" => {
            // Native installer writes into %USERPROFILE%\.local\bin; npm and
            // bun shims live in their own global bin dirs.
            push_unique(&mut out, env_join(env, "USERPROFILE", ".local/bin/omo.exe"));
            push_unique(&mut out, env_join(env, "APPDATA", "npm/omo.cmd"));
            push_unique(&mut out, env_join(env, "USERPROFILE", ".bun/bin/omo.exe"));
            push_unique(&mut out, env_join(env, "LOCALAPPDATA", "pnpm/omo.cmd"));
        }
        "minimax-code" => {
            push_app_candidates(&mut out, env, "MiniMax Code", "MiniMax Code.exe");
            // 官方 PowerShell 脚本的启动器落在安装根目录（不在 bin\ 下）：
            // 默认 `%USERPROFILE%\.minimax-code`，可用 MCODE_INSTALL_DIR 覆盖。
            if let Some(dir) = env("MCODE_INSTALL_DIR") {
                push_unique(&mut out, Some(dir.join("mcode.cmd")));
            }
            push_unique(
                &mut out,
                env_join(env, "USERPROFILE", ".minimax-code/mcode.cmd"),
            );
        }
        // CLI-only agents rely on PATH + PATHEXT; no extra App paths.
        _ => {}
    }
    out
}

static AGENTS: &[AgentSpec] = &[
    // 1. Claude Code CLI
    AgentSpec {
        name: "claude-code",
        display_name: "Claude Code",
        icon: "Cc",
        bin_paths: &[
            "~/.local/bin/claude",
            "/usr/local/bin/claude",
            "/opt/homebrew/bin/claude",
        ],
        search_names: &["claude", "claude-code"],
        config_paths: &["~/.claude"],
        scan_app_support: false,
        mcp: McpSpec {
            dialect: McpDialect::ClaudeJsonUser,
            path: McpPath::Fixed(".claude.json"),
            jsonc: false,
        },
        mcp_managed: true,
        skills_roots: &["~/.claude/skills"],
        skills_supported: true,
        reads_shared_skills: false,
        prompt_file: Some("CLAUDE.md"),
        shared_root: None,
    },
    // 2. Claude Desktop App
    AgentSpec {
        name: "claude-desktop",
        display_name: "Claude Desktop",
        icon: "Cd",
        bin_paths: &["/Applications/Claude.app"],
        search_names: &[],
        config_paths: &[],
        scan_app_support: true,
        mcp: McpSpec {
            dialect: McpDialect::JsonMcpServers,
            path: McpPath::ClaudeDesktopScan,
            jsonc: false,
        },
        mcp_managed: false,
        skills_roots: &[],
        skills_supported: false,
        reads_shared_skills: false,
        prompt_file: None,
        shared_root: None,
    },
    // 3. Codex（CLI + App，共享 ~/.codex）
    AgentSpec {
        name: "codex",
        display_name: "Codex",
        icon: "Co",
        bin_paths: &[
            "/usr/local/bin/codex",
            "/opt/homebrew/bin/codex",
            "/Applications/ChatGPT.app",
        ],
        search_names: &["codex"],
        config_paths: &["~/.codex"],
        scan_app_support: false,
        mcp: McpSpec {
            dialect: McpDialect::TomlMcpServers,
            path: McpPath::Fixed(".codex/config.toml"),
            jsonc: false,
        },
        mcp_managed: true,
        // Codex 全局 skills 收敛为 `~/.codex/skills`：扫描与写入均仅此一处。
        skills_roots: &["~/.codex/skills"],
        skills_supported: true,
        reads_shared_skills: true,
        prompt_file: Some("AGENTS.md"),
        shared_root: None,
    },
    // 4. Antigravity（闭源 Google App/IDE/CLI；不是开源 Gemini CLI gcli）
    AgentSpec {
        name: "antigravity",
        display_name: "Antigravity",
        icon: "Ag",
        bin_paths: &["~/.local/bin/agy", "/Applications/Antigravity.app"],
        search_names: &["agy", "antigravity"],
        // 官方共享配置目录（App / IDE / CLI 共用）；根 `~/.gemini` 只是 Gemini CLI 时代遗留的兼容位，不做回退。
        config_paths: &["~/.gemini/config"],
        scan_app_support: false,
        mcp: McpSpec {
            dialect: McpDialect::JsonAntigravity,
            path: McpPath::Fixed(".gemini/config/mcp_config.json"),
            jsonc: false,
        },
        mcp_managed: true,
        // 只使用共享配置目录下的主根；CLI 根 `~/.gemini/antigravity-cli/skills` 不再扫描与写入。
        skills_roots: &["~/.gemini/config/skills"],
        skills_supported: true,
        reads_shared_skills: true,
        prompt_file: Some("AGENTS.md"),
        shared_root: None,
    },
    // 5. WorkBuddy（腾讯桌面办公版；不含 CodeBuddy Code CLI）
    AgentSpec {
        name: "workbuddy",
        display_name: "WorkBuddy",
        icon: "Wb",
        bin_paths: &["/Applications/WorkBuddy.app"],
        search_names: &["workbuddy"],
        config_paths: &["~/.workbuddy"],
        scan_app_support: false,
        mcp: McpSpec {
            dialect: McpDialect::JsonMcpServers,
            path: McpPath::Fixed(".workbuddy/mcp.json"),
            jsonc: false,
        },
        mcp_managed: true,
        skills_roots: &["~/.workbuddy/skills"],
        skills_supported: true,
        reads_shared_skills: false,
        prompt_file: Some("AGENTS.md"),
        shared_root: None,
    },
    // 6. TRAE CN（字节跳动国内版）
    // 全局 MCP 不在 `~/.trae-cn`，而是 IDE 用户数据目录 `<应用数据>/Trae CN/User/mcp.json`；
    // 全局规则是目录 `~/.trae-cn/user_rules`，没有单一全局 AGENTS.md，故不接入提示词编辑。
    AgentSpec {
        name: "trae-cn",
        display_name: "TRAE CN",
        icon: "Tc",
        bin_paths: &["/Applications/Trae CN.app"],
        search_names: &["traecli"],
        config_paths: &["~/.trae-cn"],
        scan_app_support: false,
        mcp: McpSpec {
            dialect: McpDialect::JsonMcpServers,
            path: McpPath::AppUserData {
                product: "Trae CN",
                file: "User/mcp.json",
            },
            jsonc: false,
        },
        mcp_managed: true,
        skills_roots: &["~/.trae-cn/skills"],
        skills_supported: true,
        reads_shared_skills: true,
        prompt_file: None,
        shared_root: None,
    },
    // 7. Qoder CN（阿里国内版）
    // 全局 MCP / Skills / 提示词均在 `~/.qoder-cn`；项目 MCP 写 `.qoder/settings.json`
    // （有效设置为 user → project → local 浅合并，不读项目根 `.mcp.json`）。
    AgentSpec {
        name: "qoder-cn",
        display_name: "Qoder CN",
        icon: "Qc",
        bin_paths: &["/Applications/Qoder CN.app"],
        search_names: &["qodercn"],
        config_paths: &["~/.qoder-cn"],
        scan_app_support: false,
        mcp: McpSpec {
            dialect: McpDialect::JsonMcpServers,
            path: McpPath::Fixed(".qoder-cn/settings.json"),
            jsonc: false,
        },
        mcp_managed: true,
        skills_roots: &["~/.qoder-cn/skills"],
        skills_supported: true,
        reads_shared_skills: true,
        prompt_file: Some("AGENTS.md"),
        shared_root: None,
    },
    // 8. OpenCode（CLI + App，共享配置）
    AgentSpec {
        name: "opencode",
        display_name: "OpenCode",
        icon: "Oc",
        bin_paths: &[
            "/usr/local/bin/opencode",
            "/opt/homebrew/bin/opencode",
            "~/.opencode/bin/opencode",
            "/Applications/OpenCode.app",
        ],
        search_names: &["opencode"],
        config_paths: &["~/.config/opencode"],
        scan_app_support: false,
        mcp: McpSpec {
            dialect: McpDialect::JsonMcp,
            path: McpPath::OpencodeConfig,
            jsonc: false,
        },
        mcp_managed: true,
        skills_roots: &["~/.config/opencode/skills"],
        skills_supported: true,
        reads_shared_skills: true,
        prompt_file: Some("AGENTS.md"),
        shared_root: None,
    },
    // 9. Pi（earendil-works/pi，CLI-only）
    // MCP 内置：0.99.0 起内置扩展 `builtin:mcp`（1.x 默认开启），直接读取
    // `~/.pi/agent/mcp.json`（标准 mcpServers）；仅支持 stdio 与 streamable HTTP，拒绝 legacy SSE。
    AgentSpec {
        name: "pi",
        display_name: "Pi",
        icon: "Pi",
        bin_paths: &[
            "~/.local/bin/pi",
            "/usr/local/bin/pi",
            "/opt/homebrew/bin/pi",
        ],
        search_names: &["pi"],
        config_paths: &["~/.pi"],
        scan_app_support: false,
        mcp: McpSpec {
            dialect: McpDialect::JsonMcpServers,
            path: McpPath::Fixed(".pi/agent/mcp.json"),
            jsonc: false,
        },
        mcp_managed: true,
        skills_roots: &["~/.pi/agent/skills"],
        skills_supported: true,
        reads_shared_skills: true,
        // Pi 的用户级提示词位于 agent 子目录（`~/.pi/agent/AGENTS.md`），
        // 由 docs/configuration.md 的 agent 目录表定义；`~/.pi/AGENTS.md` 不会被读取。
        prompt_file: Some("agent/AGENTS.md"),
        shared_root: None,
    },
    // 10. Oh-My-Pi（can1357/oh-my-pi，CLI `omp`，Pi 的全功能 fork）
    // 全局 MCP：内置 `mcp.json`（标准 mcpServers），支持 stdio / http / sse。
    AgentSpec {
        name: "oh-my-pi",
        display_name: "Oh-My-Pi",
        icon: "Om",
        bin_paths: &[
            "~/.bun/bin/omp",
            "~/.local/bin/omp",
            "/usr/local/bin/omp",
            "/opt/homebrew/bin/omp",
        ],
        search_names: &["omp"],
        config_paths: &["~/.omp"],
        scan_app_support: false,
        mcp: McpSpec {
            dialect: McpDialect::JsonMcpServers,
            path: McpPath::Fixed(".omp/agent/mcp.json"),
            jsonc: false,
        },
        mcp_managed: true,
        skills_roots: &["~/.omp/agent/skills"],
        skills_supported: true,
        reads_shared_skills: true,
        // OMP 的用户级提示词位于 agent 子目录（`~/.omp/agent/AGENTS.md`）。
        prompt_file: Some("agent/AGENTS.md"),
        shared_root: None,
    },
    // 11. OmO Native（oh-my-openagent 独立 `omo` 命令，内置 senpi 引擎）
    // 注册身份、安装发现、主配置打开，全局 MCP / Skills / 提示词写入，以及项目级骨架与
    // 模型配置（`agent_model_config` → `pi_model_config`）。
    AgentSpec {
        name: "omo",
        display_name: "OmO",
        icon: "OM",
        bin_paths: &[
            "~/.local/bin/omo",
            "~/.bun/bin/omo",
            "/usr/local/bin/omo",
            "/opt/homebrew/bin/omo",
            "/usr/bin/omo",
        ],
        search_names: &["omo"],
        config_paths: &["~/.omo"],
        scan_app_support: false,
        mcp: McpSpec {
            dialect: McpDialect::JsonMcpServers,
            path: McpPath::Fixed(".omo/agent/mcp.json"),
            jsonc: false,
        },
        mcp_managed: true,
        skills_roots: &["~/.omo/agent/skills"],
        skills_supported: true,
        reads_shared_skills: true,
        // OmO 的用户级提示词位于 agent 子目录（`~/.omo/agent/AGENTS.md`）。
        prompt_file: Some("agent/AGENTS.md"),
        shared_root: None,
    },
    // 12. MiniMax Code（CLI `mcode` + Desktop App；数据根 `~/.minimax`）
    // 不建模 MINIMAX_DATA_DIR / --profile 数据目录覆盖，只识别默认 `~/.minimax`。
    AgentSpec {
        name: "minimax-code",
        display_name: "MiniMax Code",
        icon: "Mc",
        bin_paths: &[
            "~/.minimax-code/bin/mcode",
            "/usr/local/bin/mcode",
            "/opt/homebrew/bin/mcode",
            "/Applications/MiniMax Code.app",
        ],
        search_names: &["mcode"],
        config_paths: &["~/.minimax"],
        scan_app_support: false,
        mcp: McpSpec {
            dialect: McpDialect::JsonMcpServers,
            path: McpPath::Fixed(".minimax/mcp.json"),
            jsonc: false,
        },
        mcp_managed: true,
        skills_roots: &["~/.minimax/skills"],
        skills_supported: true,
        reads_shared_skills: true,
        prompt_file: Some("AGENTS.md"),
        shared_root: None,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// 公共 Skills 目录读取登记表（2026-12 用户实机验证）：9 读 / 3 不读。
    /// 新增 Agent 时必须在这两个表里表态，否则会静默漏登记被默认值吞掉。
    const READS_SHARED: &[&str] = &[
        "codex",
        "pi",
        "oh-my-pi",
        "omo",
        "minimax-code",
        "antigravity",
        "opencode",
        "trae-cn",
        "qoder-cn",
    ];
    const DOES_NOT_READ_SHARED: &[&str] = &["claude-code", "workbuddy", "claude-desktop"];

    #[test]
    fn reads_shared_skills_registry_matches_verified_table() {
        for name in READS_SHARED {
            let spec = find(name).unwrap_or_else(|| panic!("未登记的 Agent：{name}"));
            assert!(
                spec.reads_shared_skills,
                "{name} 应登记为读取 ~/.agents/skills"
            );
        }
        for name in DOES_NOT_READ_SHARED {
            let spec = find(name).unwrap_or_else(|| panic!("未登记的 Agent：{name}"));
            assert!(
                !spec.reads_shared_skills,
                "{name} 不应读取 ~/.agents/skills"
            );
        }

        // 登记表必须覆盖全部已注册 Agent，新增 Agent 时迫使作者表态。
        assert_eq!(
            agents().len(),
            READS_SHARED.len() + DOES_NOT_READ_SHARED.len()
        );
        for spec in agents() {
            assert!(
                READS_SHARED.contains(&spec.name) || DOES_NOT_READ_SHARED.contains(&spec.name),
                "新增 Agent {} 未在公共 Skills 目录读取登记表中表态",
                spec.name
            );
        }
    }

    #[test]
    fn unsupported_skills_agents_never_read_shared_dir() {
        for spec in agents() {
            if !spec.skills_supported {
                assert!(
                    !spec.reads_shared_skills,
                    "{} 没有 Skills 目录却登记为读取公共目录",
                    spec.name
                );
            }
        }
    }

    fn fake_env(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<PathBuf> {
        let owned: Vec<(String, String)> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name: &str| {
            owned
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| PathBuf::from(v))
        }
    }

    // 断言用字符串比较：Unix 上 `Path::join` 用 `/`，Windows 路径在单测里会被拼成混合分隔符。
    fn norm(p: &std::path::Path) -> String {
        p.to_string_lossy().replace('\\', "/")
    }

    fn has(dirs: &[PathBuf], want: &str) -> bool {
        let want = want.replace('\\', "/");
        dirs.iter().any(|p| norm(p) == want)
    }

    #[test]
    fn pi_candidates_cover_managed_install() {
        let env = fake_env(&[("USERPROFILE", r"C:\Users\alice")]);
        let dirs = windows_bin_candidates_with_env(find("pi").expect("pi spec"), &env);
        assert!(
            has(&dirs, r"C:\Users\alice\.pi\agent\bin\pi.cmd"),
            "{dirs:?}"
        );
    }

    #[test]
    fn pi_candidates_respect_env_overrides() {
        let env = fake_env(&[
            ("USERPROFILE", r"C:\Users\alice"),
            ("PI_CODING_AGENT_DIR", r"D:\pi\agent"),
            ("PI_MANAGED_BIN_DIR", r"D:\pi\bin"),
        ]);
        let dirs = windows_bin_candidates_with_env(find("pi").expect("pi spec"), &env);
        assert!(has(&dirs, r"D:\pi\agent\bin\pi.cmd"), "{dirs:?}");
        assert!(has(&dirs, r"D:\pi\bin\pi.cmd"), "{dirs:?}");
    }

    #[test]
    fn oh_my_pi_candidates_cover_installer_dir() {
        let env = fake_env(&[("LOCALAPPDATA", r"C:\Users\alice\AppData\Local")]);
        let dirs = windows_bin_candidates_with_env(find("oh-my-pi").expect("oh-my-pi spec"), &env);
        assert!(
            has(&dirs, r"C:\Users\alice\AppData\Local\omp\omp.exe"),
            "{dirs:?}"
        );
    }

    #[test]
    fn oh_my_pi_candidates_respect_install_dir() {
        let env = fake_env(&[("PI_INSTALL_DIR", r"D:\omp")]);
        let dirs = windows_bin_candidates_with_env(find("oh-my-pi").expect("oh-my-pi spec"), &env);
        assert!(has(&dirs, r"D:\omp\omp.exe"), "{dirs:?}");
    }

    #[test]
    fn opencode_candidates_cover_script_install() {
        let env = fake_env(&[("USERPROFILE", r"C:\Users\alice")]);
        let dirs = windows_bin_candidates_with_env(find("opencode").expect("opencode spec"), &env);
        assert!(
            has(&dirs, r"C:\Users\alice\.opencode\bin\opencode.exe"),
            "{dirs:?}"
        );
    }

    #[test]
    fn opencode_candidates_respect_install_dir() {
        let env = fake_env(&[("OPENCODE_INSTALL_DIR", r"D:\MyTools\OpenCode")]);
        let dirs = windows_bin_candidates_with_env(find("opencode").expect("opencode spec"), &env);
        assert!(has(&dirs, r"D:\MyTools\OpenCode\opencode.exe"), "{dirs:?}");
    }

    #[test]
    fn desktop_apps_cover_all_three_roots() {
        let env = fake_env(&[
            ("LOCALAPPDATA", r"C:\Users\alice\AppData\Local"),
            ("PROGRAMFILES", r"C:\Program Files"),
            ("PROGRAMFILES(X86)", r"C:\Program Files (x86)"),
        ]);
        for name in [
            "codex",
            "claude-desktop",
            "opencode",
            "antigravity",
            "workbuddy",
            "trae-cn",
            "qoder-cn",
        ] {
            let dirs = windows_bin_candidates_with_env(find(name).expect(name), &env);
            let joined: Vec<String> = dirs.iter().map(|p| norm(p)).collect();
            for root in [
                "C:/Users/alice/AppData/Local/Programs/",
                "C:/Program Files/",
                "C:/Program Files (x86)/",
            ] {
                assert!(
                    joined.iter().any(|p| p.starts_with(root)),
                    "{name} 缺少 {root}: {joined:?}"
                );
            }
        }
    }

    #[test]
    fn minimax_code_candidates_cover_script_install() {
        let env = fake_env(&[("USERPROFILE", r"C:\Users\alice")]);
        let dirs = windows_bin_candidates_with_env(find("minimax-code").expect("spec"), &env);
        assert!(
            has(&dirs, r"C:\Users\alice\.minimax-code\mcode.cmd"),
            "{dirs:?}"
        );
    }

    #[test]
    fn minimax_code_candidates_respect_install_dir() {
        let env = fake_env(&[
            ("USERPROFILE", r"C:\Users\alice"),
            ("MCODE_INSTALL_DIR", r"D:\mcode"),
        ]);
        let dirs = windows_bin_candidates_with_env(find("minimax-code").expect("spec"), &env);
        assert!(has(&dirs, r"D:\mcode\mcode.cmd"), "{dirs:?}");
    }

    #[test]
    fn minimax_code_app_candidates_cover_all_three_roots() {
        let env = fake_env(&[
            ("LOCALAPPDATA", r"C:\Users\alice\AppData\Local"),
            ("PROGRAMFILES", r"C:\Program Files"),
            ("PROGRAMFILES(X86)", r"C:\Program Files (x86)"),
        ]);
        let dirs = windows_bin_candidates_with_env(find("minimax-code").expect("spec"), &env);
        for want in [
            r"C:\Users\alice\AppData\Local\Programs\MiniMax Code\MiniMax Code.exe",
            r"C:\Program Files\MiniMax Code\MiniMax Code.exe",
            r"C:\Program Files (x86)\MiniMax Code\MiniMax Code.exe",
        ] {
            assert!(has(&dirs, want), "{want} 缺失: {dirs:?}");
        }
    }

    #[test]
    fn cli_only_agents_have_no_windows_candidates() {
        let env = fake_env(&[("USERPROFILE", r"C:\Users\alice")]);
        for name in ["claude-code"] {
            let dirs = windows_bin_candidates_with_env(find(name).expect(name), &env);
            assert!(dirs.is_empty(), "{name}: {dirs:?}");
        }
    }

    /// Antigravity 只登记共享配置目录与主 Skills 根，不回退根目录、不扫 CLI 根。
    #[test]
    fn antigravity_uses_shared_config_dir_and_single_skills_root() {
        let spec = find("antigravity").expect("antigravity spec");
        assert_eq!(spec.config_paths.len(), 1);
        assert_eq!(spec.config_paths[0], "~/.gemini/config");
        assert_eq!(spec.skills_roots.len(), 1);
        assert_eq!(spec.skills_roots[0], "~/.gemini/config/skills");
        assert_eq!(spec.prompt_file, Some("AGENTS.md"));
    }
}
