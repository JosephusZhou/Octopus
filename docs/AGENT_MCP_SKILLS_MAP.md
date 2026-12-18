# AgentBuddy — 各 Agent MCP / Skills 配置方案

> **范围**：macOS / Windows 全局配置 + 项目级配置（与当前代码一致）
> **修订日期**：2026-11-10（v7）
> **目的**：作为 `agents.rs` / `mcp_config.rs` / `skills.rs` / `project_config.rs`
> 的**人类可读 mirror**，说明每个 Agent 的路径、方言、读写策略。
>
> **状态**：除明确标注「已声明，未启用」的条目外**全部已实现**——本文不是方案/研究稿，
> 而是当前落盘代码的规格说明（`omo` 已支持全局 MCP / Skills、项目级骨架与模型配置，见 §5.9；
> `trae-cn` / `qoder-cn` 见 §12）。
> 改 agents 路径或方言时，**先改 `agents.rs`**，再同步本文。
>
> **修订摘要（相对 v3 2026-08-14）**：
> - Agent 注册表为 12 个：`claude-code` / `claude-desktop` / `codex` / `antigravity` /
>   `workbuddy` / `trae-cn` / `qoder-cn` / `opencode` / `pi` / `oh-my-pi` / `omo` /
>   `minimax-code`（历史下线的 agent 由启动时配置升级统一清理残留）
> - McpPath 移除 `CodebuddyMcp` 变体
> - 模型配置后端保留 OpenCode / Pi 两个通用后端（`opencode_config` / `pi_model_config`），
>   `pi_model_config` 同时承载 Pi、Oh-My-Pi 与 OmO
> - 项目级 MCP 写入：经 `project_config::init_project_config` 的 `AGENT_SPECS`
>   落地（不再分散在适配器代码里）
> - §10 本机校验摘要删除（机器相关，迁入测试 fixtures）
> - 2026-10 起重新纳入 Oh-My-Pi（`oh-my-pi`）：全局 MCP `~/.omp/agent/mcp.json`、
>   项目 MCP `.omp/mcp.json`、Skills `~/.omp/agent/skills`、模型配置 YAML；
>   0.3.0 启动升级只清理 `codebuddy` / `codebuddy-cn`，不再清理 OMP 残留
> - 2026-11 新增 `omo`（Oh My OpenAgent Native）：注册身份、安装发现、配置路径展示、
>   主配置打开、全局 MCP / Skills 写入、项目级骨架（项目 MCP `.omo/mcp.json`）与模型配置；
>   `mcp_managed: true`、`skills_supported: true`，不含版本探测/门槛、安装方式识别或升级指引（路径与上游依据见 §5.9）
> - OMP 路径按官方仓库复核：原生项目 skills 为 `.omp/skills`，本应用统一复用 `.agents/skills`；
>   最新 npm 版本 `@oh-my-pi/pi-coding-agent@18.17.0`（2026-11-06）
> - 2026-12-15：新增 §13「MiniMax Code」——注册身份、安装发现（CLI `mcode` 与 Desktop App）、
>   `~/.minimax` 配置根、主配置 `config.yaml` 打开、全局 MCP（同名条目保留未知字段）、全局 Skills
>   （`SKILL.md` 必须是普通文件）、项目级骨架与模型配置（§13.5，`custom_provider` / `defaultModel`）
> - 2026-11-10：新增 §12「TRAE CN / Qoder CN」——注册表、全局 MCP / Skills / 提示词、
>   项目级骨架与项目 MCP 均已实现（v0.7.0）；TRAE 的全局 MCP 使用新增的
>   `McpPath::AppUserData` 解析到平台应用数据目录。

---

## 1. 安全与写作约定

1. 本文只记录**路径、字段名、schema、合并策略**。
2. **禁止**写入 token、API Key、密码、本机完整密钥配置。
3. Agent 标识统一使用 `agents.rs` 中的 `name` 字段（如 `claude-code`）。
4. 「全局应用」默认写**用户级**配置；项目级路径见 §8。
5. 文件写入统一走 **temp file + rename**（原子写），解析保留原 JSON 其它顶层键。

---

## 2. 与嗅探的对齐

| # | `name` | `display_name` | 嗅探 config root | `scan_app_support` |
|---|--------|----------------|------------------|--------------------|
| 1 | `codex` | Codex | `~/.codex` | false |
| 2 | `claude-code` | Claude Code | `~/.claude`（MCP 主存 `~/.claude.json`，**不**在 `~/.claude/` 内） | false |
| 3 | `claude-desktop` | Claude Desktop | `~/Library/Application Support/Claude*`（扫描含 `claude_desktop_config.json` 的目录） | true |
| 4 | `opencode` | OpenCode | `~/.config/opencode` | false |
| 5 | `antigravity` | Antigravity | `~/.gemini/config`（官方共享配置目录；根 `~/.gemini` 不做回退） | false |
| 6 | `workbuddy` | WorkBuddy | `~/.workbuddy` | false |
| 7 | `pi` | Pi | `~/.pi` | false |
| 8 | `oh-my-pi` | Oh-My-Pi | `~/.omp` | false |
| 9 | `omo` | OmO | `~/.omo` | false |
| 10 | `minimax-code` | MiniMax Code | `~/.minimax` | false |

规则（与 `sniff.rs` / `agents.rs` 一致）：

- `found == true` 仅当 App 或 CLI 二者至少其一存在；config dir 单独存在不算
- CLI 解析：静态 `bin_paths` + `PATH`（`search_names`）；App 路径排在 CLI 前
- 静态安装路径中，目录型候选（`.app` 等）直接按原样判断存在；文件型候选统一经
  `platform::candidate_executable_names`（Windows 按 `PATHEXT` 优先匹配 `.exe`/`.cmd`，
  无扩展名放在最后兜底）在父目录中查找；配置目录解析仍只按原样判断存在
- PATH / cache 解析会过滤 `cmux` 等 temp-dir 下的 shim 包装
- Windows 上 `PATH` 搜索会在进程 PATH 未命中时再读取注册表里的用户 + 系统 PATH
  （`HKCU\Environment\Path`、`HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment\Path`），
  由 `platform::parse_registry_path_value` 解析并展开 `%VAR%`（优先进程环境变量，缺失时回退读
  `HKCU`/`HKLM` `Environment` 键值做 1 层展开，仍未定义或为空值的条目跳过）；
  注册表读取失败 / 空值 / 无权限时回退为仅进程 PATH，扫描不报错
- Windows 静态候选（`agents::windows_bin_candidates`，实际由可跨平台测试的
  `agents::windows_bin_candidates_with_env(spec, env)` 构造）：
  - 桌面 App 类（`codex` / `claude-desktop` / `opencode` / `antigravity` / `workbuddy` /
    `trae-cn` / `qoder-cn`）统一查 `%LOCALAPPDATA%\Programs\<产品>`、`%PROGRAMFILES%\<产品>`、
    `%PROGRAMFILES(X86)%\<产品>`，以及各目录内的 `<产品>.exe`
  - `pi`：`<agent-dir>\bin\pi.cmd`；agent-dir 默认 `%USERPROFILE%\.pi\agent`，
    可用 `PI_CODING_AGENT_DIR` / `PI_MANAGED_BIN_DIR` 覆盖
  - `oh-my-pi`：`%LOCALAPPDATA%\omp\omp.exe`，可用 `PI_INSTALL_DIR` 覆盖
  - `opencode`：额外查 `%USERPROFILE%\.opencode\bin\opencode.exe`，可用 `OPENCODE_INSTALL_DIR` 覆盖为 `%OPENCODE_INSTALL_DIR%\opencode.exe`
  - `omo`：`%USERPROFILE%\.local\bin\omo.exe`、`%APPDATA%\npm\omo.cmd`、
    `%USERPROFILE%\.bun\bin\omo.exe`、`%LOCALAPPDATA%\pnpm\omo.cmd`
  - `minimax-code`：三个 App 安装根下的 `MiniMax Code\MiniMax Code.exe`；CLI 为
    `MCODE_INSTALL_DIR\mcode.cmd`，未设置时 `%USERPROFILE%\.minimax-code\mcode.cmd`
- Windows managed 目录（`platform::windows_managed_bin_dirs_for_home`，只收已存在的目录）：
  `AppData/Roaming/npm`、`AppData/Local/pnpm`、`AppData/Local/Volta/bin`、`.pi/agent/bin`、
  `AppData/Local/omp`、`.opencode/bin`、`scoop/shims`、`.cargo/bin`、`AppData/Local/Yarn/bin`，
  加上 `NVM_HOME` / `NVM_SYMLINK` / `PNPM_HOME` 指向的目录，以及 fnm 的
  `%APPDATA%\fnm\node-versions\<v>\installation` 与 `%FNM_DIR%\node-versions\<v>\installation`
- Codex CLI + ChatGPT App **共享** `~/.codex`
- Claude Desktop config 用 `scan_app_support` 在 `~/Library/Application Support` 扫 `claude_desktop_config.json`

---

## 3. 统一方言 Taxonomy

后续适配器按 `McpDialect` / `McpPath` 分发（见 `agents.rs`），不再有 if-else 复制逻辑。

### 3.1 MCP 方言（`agents::McpDialect`）

| variant | 顶层键 | 文件形态 | 代表 Agent |
|---------|--------|----------|------------|
| `TomlMcpServers` | `[mcp_servers.*]` | TOML | `codex` |
| `ClaudeJsonUser` | `mcpServers` | JSON | `claude-code`（独立方言，因为文件位置特殊：`~/.claude.json` 而非 `~/.claude/*.json`） |
| `JsonMcpServers` | `mcpServers` | JSON / JSONC（按 spec） | `claude-desktop` / `workbuddy` / `trae-cn` / `qoder-cn` / `pi` / `oh-my-pi` / `omo` |
| `JsonMcp` | `mcp`（**不是** `mcpServers`） | JSON / JSONC（`json5` 解析） | `opencode` |
| `JsonAntigravity` | `mcpServers`，**仅写 stdio**（远程 `serverUrl` 不建模） | JSON | `antigravity`（闭源 Google App/IDE/CLI，非开源 gcli） |

### 3.2 MCP 路径（`agents::McpPath`）

| variant | 含义 | 用到 |
|---------|------|------|
| `Fixed(&'static str)` | 相对用户主目录的固定路径，如 `.codex/config.toml` | `codex` / `claude-code` / `antigravity` / `workbuddy` / `qoder-cn` / `pi` / `oh-my-pi` / `omo` |
| `OpencodeConfig` | `~/.config/opencode/opencode.{jsonc,json}`（存在优先，缺省 `.json`） | `opencode` |
| `ClaudeDesktopScan` | `~/Library/Application Support` 下扫 `claude_desktop_config.json` | `claude-desktop` |
| `AppUserData { product, file }` | 平台应用数据目录下的产品子目录：macOS `~/Library/Application Support/<product>/<file>`、Windows `%APPDATA%\<product>\<file>`、Linux `$XDG_CONFIG_HOME/<product>/<file>`（回退 `~/.config`） | `trae-cn`（`Trae CN/User/mcp.json`） |

> `AppUserData` 的实际解析由 `platform::os_config_dir()` 提供基目录，MCP 读写、打开配置、
> 备份收集都复用同一函数，不各自拼平台分支。

### 3.3 Skills 根（来自 `agents::skills_roots`）

专用根只作写入位；是否额外读取跨 Agent 公共目录 `~/.agents/skills` 由
`AgentSpec.reads_shared_skills` 单独登记（结论来源与实测时的 Agent 版本见 `agents.rs` 字段注释；版本只作复核参考，不参与逻辑判断）。

| Agent | Skills roots（专用根、写入位） | 是否支持 | 读 `~/.agents/skills` |
|-------|--------------|----------|----------------------|
| `codex` | `~/.codex/skills`（写入位仅此一处） | ✅ | ✅ |
| `claude-code` | `~/.claude/skills` | ✅ | ❌ |
| `claude-desktop` | — | ❌（skills 走账户同步，无本地文件目录） | ❌ |
| `opencode` | `~/.config/opencode/skills` | ✅ | ✅ |
| `antigravity` | `~/.gemini/config/skills`（写入位仅此一处） | ✅ | ✅ |
| `workbuddy` | `~/.workbuddy/skills`（官方文档：用户级路径） | ✅ | ❌ |
| `trae-cn` | `~/.trae-cn/skills` | ✅ | ✅ |
| `qoder-cn` | `~/.qoder-cn/skills` | ✅ | ✅ |
| `pi` | `~/.pi/agent/skills` | ✅ | ✅ |
| `oh-my-pi` | `~/.omp/agent/skills` | ✅ | ✅ |
| `omo` | `~/.omo/agent/skills` | ✅ | ✅ |
| `minimax-code` | `~/.minimax/skills`（`SKILL.md` 必须是普通文件，目录可软链） | ✅ | ✅ |

**可见性口径（私有根同样要过技能库归属校验）**：专用根不是本应用独占，其它工具会直接往
`~/.claude/skills`、`~/.workbuddy/skills` 这类目录写条目（uni-memory、openspec、pua 都这么装）。
因此 Agent 详情页、`skillCount` 和 `appliedAgents` 只认「能在 `~/.octopus/skills` 里认领」的条目
（目录名或 `SKILL.md` 的 frontmatter `name` 命中）。认领不到的一律算外部技能：不计入列表和计数，
详情页只用一行「另有 N 个外部技能未纳入管理」提示；公共目录那部分的外部技能仍由 Skills 页
「外部技能」统一入口展示（`list_external_shared_skills`）。

**安装冲突口径（公共目录与私有根一致）**：把技能装进公共目录或 Agent 私有根之前，先看目标位置
的形态（`entry_kind_at`）：`Missing` / `ManagedLink`（本应用装的软链）/ `OwnedCopy`（本应用用
完整复制装出来、带所有权标记的目录）直接写；`RealEntry` / `ForeignLink` 属于本应用不知道的条目，
必须先挂起等用户确认，确认后旧内容移到 `~/.octopus/skills-conflict-backup/` 再安装。未确认时整次
操作不写任何盘（公共目录与私有根两处都不写），冲突载荷 `SharedConflict` 用 `agent` /
`agentDisplay` 标明落在哪个 Agent。

**复制安装的所有权标记**：完整复制装出来的条目是真实目录，形态上与「别的工具装的真实目录」
无法区分，因此复制安装成功后在条目里落一份只读标记 `.octopus-install.json`
（`{"source": "<技能库技能目录绝对路径>", "mode": "copy"}`）。`entry_kind_at` 只在「标记存在且
`source` 指向当前技能库目录」时才认成 `OwnedCopy`；标记缺失、读不懂、来源对不上（技能库改名 /
移动）一律退回 `RealEntry` 并照常询问用户。标记文件以 `.` 开头，不参与 `hash_skill_dir`，不影响
更新检测。

**删除口径与写入一致**：解除应用（`sync_skill_installations` 的移除分支）与批量「覆盖应用」
不勾全局时的公共目录删除，都只删 `ManagedLink` / `OwnedCopy`。`RealEntry` / `ForeignLink` 一律
跳过、不删，并在结果 message / errors 里逐条写明「哪个 Agent、哪个路径、为什么跳过」，避免
「装要问、删不问」。`remove_skill_agent_copies`（删除库技能时清理副本）同样只删软链。

**写入根必须与冲突预检查同源**：两者都取 `writable_root`（`roots.first()`）；多根 Agent 的
第二个根不写也不报冲突。

**禁止穿透软链写库**：若某个写入根（或 `~/.agents/skills`）本身就是指向 `~/.octopus/skills` 的
软链，`<root>/<id>` 就是库技能目录本体，写入会把库技能 rename 进备份区。`root_aliases_library`
判定到这种布局时直接跳过并报错，装和删都不执行。

### 3.4 写策略（已实现于 `mcp_config.rs`）

| 行为 | 说明 |
|------|------|
| 合并方式 | JSON 对象按 server `title` 合并；TOML 表按 `mcp_servers.<title>` 合并 |
| 其它键 | 保留（不动文件其它顶层字段，如 Claude Code `~/.claude.json` 的大状态文件） |
| 原子写 | temp file + rename（避免半截写入） |
| 共享根去重 | 同一物理配置根的多个 agent 同时勾选 → 只写一次（canonical 取注册表最靠前且被选中的 agent） |
| JSONC | OpenCode 用 `json5` 解析；重写为 pretty JSON（注释不保留） |
| Sniff 合并 | 磁盘优先（`appliedAgents` 反映磁盘实际状态）；`__agentbuddy` 前缀的内置冒烟 server 忽略 |

---

## 4. 总览对照表

| sniff `name` | MCP 文件 | 方言 | Skills 根 |
|--------------|----------|------|-----------|
| `codex` | `~/.codex/config.toml` | `TomlMcpServers` | `~/.codex/skills` |
| `claude-code` | `~/.claude.json` 顶层 `mcpServers` | `ClaudeJsonUser` | `~/.claude/skills` |
| `claude-desktop` | `~/Library/Application Support/Claude*/claude_desktop_config.json` | `JsonMcpServers` | — |
| `opencode` | `~/.config/opencode/opencode.{jsonc,json}` | `JsonMcp` | `~/.config/opencode/skills` |
| `antigravity` | `~/.gemini/config/mcp_config.json` | `JsonAntigravity` | `~/.gemini/config/skills` |
| `workbuddy` | `~/.workbuddy/mcp.json`（无点前缀） | `JsonMcpServers` | `~/.workbuddy/skills` |
| `trae-cn` | `<应用数据>/Trae CN/User/mcp.json` | `JsonMcpServers` | `~/.trae-cn/skills` |
| `qoder-cn` | `~/.qoder-cn/settings.json` 顶层 `mcpServers` | `JsonMcpServers` | `~/.qoder-cn/skills` |
| `pi` | `~/.pi/agent/mcp.json`（内置 builtin:mcp） | `JsonMcpServers` | `~/.pi/agent/skills` |
| `oh-my-pi` | `~/.omp/agent/mcp.json` | `JsonMcpServers` | `~/.omp/agent/skills` |
| `omo` | `~/.omo/agent/mcp.json` | `JsonMcpServers` | `~/.omo/agent/skills` |
| `minimax-code` | `~/.minimax/mcp.json` | `JsonMcpServers`（同名条目保留未知字段） | `~/.minimax/skills` |

---

## 5. 分 Agent 详解

### 5.1 Codex (`codex`)

**配置根**：`~/.codex`（CLI 与 ChatGPT App 共享）

**MCP**

| 项 | 值 |
|----|-----|
| 文件 | `~/.codex/config.toml` |
| 方言 | `TomlMcpServers` |
| 结构 | `[mcp_servers.<server-name>]` |
| stdio | 官方按 `command` 推断，**不写 `type`**；`command`，`args`，可选 `enabled = true`；env 子表 `[mcp_servers.<name>.env]` |
| http | 官方按 `url` 推断，**不写 `type`**；`url` + `http_headers`（不是 `headers`），可选 `enabled = true` |
| CLI | `codex mcp add` / `codex mcp list` |

**Skills**

- 主写位：`~/.codex/skills/<skill>/SKILL.md`（写入位仅此一处）
- 全局读取：同时读 `~/.agents/skills`（0.177.4 实测，二进制里 `codex-home-skills` 与 `.agents/skills` 并列为根）。早期文档写的「不用 `~/.agents/skills`」已过时
- 项目：仓库 `.agents/skills`（原生读取，不建自建 skills 目录）
- `config.toml` 中可有 `[[skills.config]]`（path / enabled）
- 全局 `~/.codex/AGENTS.md`（不是 Skill，但是配置根一部分）

**多环境**：`codex_env.rs` 通过 `CODEX_HOME` 隔离 config root；同步 MCP 时默认 home 的
`~/.codex/config.toml` → 各 `$CODEX_HOME/config.toml`，**替换** `[mcp_servers]`，保留其它键。

### 5.2 Claude Code (`claude-code`)

**配置根**：`~/.claude`（settings / skills / agents）
**MCP 状态文件**：`~/.claude.json`（**不**在 `~/.claude/` 目录内，路径不对称）

**MCP**

| Scope | 路径 | 说明 |
|-------|------|------|
| User（全局，默认应用目标） | `~/.claude.json` 顶层 `mcpServers` | 所有项目可见 |
| Local（单项目、个人） | `~/.claude.json` → `projects["/abs/path"].mcpServers` | `claude mcp add` 默认 scope |
| Project（团队共享） | 项目根 `.mcp.json` | git 可提交；需信任/批准 |

| 项 | 值 |
|----|-----|
| 方言 | `ClaudeJsonUser`（独立 dialect，因为文件位置特殊） |
| stdio | `command` + `args` + 可选 `env`；可带 `type: "stdio"` |
| http/sse | `type: "http"` / `"sse"` + `url` + 可选 `headers` |
| CLI | `claude mcp add [--scope user\|project\|local] ...` |

**Skills**

| 项 | 值 |
|----|-----|
| 用户 | `~/.claude/skills/<skill-name>/SKILL.md` |
| 项目 | `.claude/skills/<skill-name>/SKILL.md` |
| 格式 | 目录 + 必需 `SKILL.md`（YAML frontmatter + Markdown） |

Claude Code **不读** `~/.agents/skills`（2.1.347 实测：该路径只出现在一条迁移提示文案里，不是扫描根）。
所以向 Claude Code 应用技能必须写入 `~/.claude/skills`，不能依赖公共目录。

**多环境**：`claude_env.rs` 通过 `CLAUDE_CONFIG_DIR` 隔离 config root；同步 MCP 时默认 home 的
`~/.claude.json` → 各 `$CLAUDE_CONFIG_DIR/.claude.json`，**替换** 顶层 `mcpServers`，保留其它键。
每 env 的 `settings.json` 写 `ANTHROPIC_BASE_URL` / `ANTHROPIC_AUTH_TOKEN` / `ANTHROPIC_MODEL`
（+ 配套 default-model 键）。

### 5.3 Claude Desktop (`claude-desktop`)

**配置根**：在 `~/Library/Application Support` 下扫 `Claude*/claude_desktop_config.json`

**MCP**

| 项 | 值 |
|----|-----|
| 文件 | `…/Claude/claude_desktop_config.json`（多实例时全部扫描） |
| 方言 | `JsonMcpServers` |
| 结构 | 顶层 `mcpServers`；stdio：`command` / `args` / `env` |
| 生效 | 通常需**完全退出并重启** Desktop |

**Skills**

- Claude Desktop 的 skills 走**账户同步**（Customize → Skills 上传、绑定账号），不读本地 `~/.claude/skills`；本地文件 skills 是 Claude Code 特性。
- `agents.rs` 中 `skills_supported: false`，前端 `SKILL_UNSUPPORTED_AGENTS` 同步置灰。
- 无本地磁盘 skills 目录，这是产品模型差异，不是缺口。

### 5.4 OpenCode (`opencode`)

**配置根**：`~/.config/opencode`（**不是** `~/.opencode` 安装目录）

**MCP**

| 项 | 值 |
|----|-----|
| 文件 | `~/.config/opencode/opencode.json`（或 `opencode.jsonc`） |
| 方言 | `JsonMcp` |
| 顶层键 | **`mcp`**（不是 `mcpServers`） |
| local | `"type": "local"`，`command` 是**字符串数组**（含 args），`environment`，`enabled` |
| remote | `"type": "remote"`，`url`，`headers`，`enabled` |
| schema | `"$schema": "https://opencode.ai/config.json"` |

**Skills**

| 项 | 值 |
|----|-----|
| 全局 | `~/.config/opencode/skills/<name>/SKILL.md` |
| 全局兼容 | `~/.claude/skills/`、`~/.agents/skills/` |
| 项目 | `.opencode/skills/` 等 |
| `~/.opencode/skills` | 非官方全局路径，见下方说明 |
| 权限 | `permissions` 数组，`action: "skill"`，`resource` 为 skill ID，`effect` 取 `allow` / `ask` / `deny` |

`~/.opencode` 是 curl 安装目录（二进制在 `~/.opencode/bin`），不是全局配置根。
`~/.opencode/skills` 仅在 cwd 位于 `$HOME` 之下时，被配置发现当作 home 层级的
project `.opencode` 目录扫描；同名 skill 会覆盖 `~/.config/opencode/skills` 的版本。
这是项目级覆盖，不是第二个全局路径；存量技能建议迁移到全局主路径，不要双写。

**模型配置**：`opencode_config.rs` 提供 `get_agent_model_config` / `upsert_agent_model` /
`upsert_agent_provider` 等命令；按 **OpenCode 2.x 原生 schema** 读写
`providers.<id>.{name,package,settings,models}` 与顶层 `model` / `agents.title.model`。
OpenCode 2.x 只认 2.x 字段，写侧约束：

- 顶层只用 `providers`；保存/删除某个 provider 时同步清理 1.x `provider.<id>` 残留
  （2.x 中 `providers` 覆盖 `provider`，同 id 双写会导致保存不生效）。
- `package`：AI SDK 包必须带 `aisdk:` 前缀（保存时自动补），否则落到原生 loader。
- 供应商请求参数在 `settings`（`baseURL` / `apiKey` / `timeout` / `chunkTimeout`）；
  密钥写 `settings.apiKey` 并收紧文件权限；1.x 的 `options` / `npm` / `whitelist` /
  `blacklist` / `setCacheKey` 不再写回。
- 模型能力在 `capabilities`（`input` / `output` / `tools` / `reasoning`）；
  `reasoning` 必须是对象（`{supported:false}` 或 `{supported:true,effort?,budget?}`），
  写成布尔会让 2.x **静默丢弃整个 provider**。`variants` 必须是数组
  `[{id, settings?, headers?, body?}]`。
- 第二模型槽位写 `agents.title.model`（1.x `small_model` 的 2.x 等价物，保存时清除旧键）。
- 1.x 的 `provider` / `auth.json`（`~/.local/share/opencode/auth.json`，2.x 不再读取）
  仅在读取时兼容：读取归入列表并给出 warning，保存时按 id 迁移到 2.x 形态。

### 5.5 Antigravity (`antigravity`)

**性质**：闭源 Google Antigravity App/IDE/CLI（`agy`）；**不是**开源 Gemini CLI（gcli），
本文不再保留 gcli 的 `settings.json` / `httpUrl` 口径。

**配置根**：`~/.gemini/config`（App / IDE / CLI 共用的官方共享配置目录；根 `~/.gemini`
只是 Gemini CLI 时代遗留的兼容位，不登记、不回退）

**主配置**：`~/.gemini/config/config.json`（与 MCP 文件不同路径，Agent 详情页提供独立打开入口）

**MCP**

| 项 | 值 |
|----|-----|
| 文件 | `~/.gemini/config/mcp_config.json` |
| 方言 | `JsonAntigravity`（顶层 `mcpServers`） |
| stdio | `command`（字符串）+ `args[]` + `env{}`；DTO 无 `cwd`，不写；不写 `type` |
| 远程 | **本应用不建模**（`serverUrl`/oauth/`disabled` 等不写）；非 stdio 直接报错不落盘 |
| 读取 | 识别已有文件的 `serverUrl` → http transport 仅用于回显；保留其它键 |

**项目级 MCP**：`<repo>/.agents/mcp_config.json`（**不建** `.gemini` 项目目录）。

**Skills**

| 项 | 值 |
|----|-----|
| 主写位 | `~/.gemini/config/skills/`（写入位仅此一处） |
| 全局读取 | 也读 `~/.agents/skills`（公共 Skills 目录） |
| 项目 | 原生读 `.agents/skills`，不建自建 skills 目录 |

不扫描也不写入 `~/.gemini/antigravity-cli/skills` 与 `~/.gemini/skills`。
**口径更新（2026-12）**：这两条是 Gemini CLI 时代的旧路径，谷歌现在把 App 与 CLI 都推荐到
`~/.gemini/config`，早期调研里「Antigravity 读 `~/.gemini/skills`（`.agents/skills` 别名）」的说法已作废——
它读的是公共目录 `~/.agents/skills` 本身，与专用写入位 `~/.gemini/config/skills` 是两个概念。
旧 CLI 根下已存在的技能不会丢：`0.7.3` 启动升级会把它下面含 `SKILL.md` 的子目录搬进
`~/.gemini/config/skills`（`skills::migrate_antigravity_cli_skills`，可重复执行、不覆盖同名目录；
冲突时两边原样保留）。

**提示文件**：`AGENTS.md`（全局 `~/.gemini/config/AGENTS.md`）。GEMINI.md 也会被读取，但
本应用只维护 AGENTS.md，不生成 GEMINI.md 指针，也不读写 `~/.gemini/GEMINI.md`。

**旧提示词迁移**：根 `~/.gemini/AGENTS.md` 的内容合并进 `~/.gemini/config/AGENTS.md`
（旧内容在前、空行分隔、不去重），合并成功后删除旧文件；旧内容为空白或已包含在新内容中时
只删不追加（幂等）。两处触发：启动版本适配步骤（`0.7.3`）与 Agent 扫描。**失败都不阻断**：
启动步骤只把原因写进日志（数据库缓存目录修正不受影响，版本号照常推进），扫描步骤把原因拼进
扫描摘要；旧文件在失败时原样保留（先写后删，不丢内容）。

**备份**：`agent:antigravity` 单元只收官方共享配置目录里的配置类数据，不收 CLI 的会话/记忆/二进制。
白名单由 `backup::antigravity_config_backup_items()` 单点维护，收集与单元估算共用同一份清单：

| 归档路径（相对 `files/agent/antigravity/`） | 源 |
|----|----|
| `mcp_config.json` | `~/.gemini/config/mcp_config.json`（注册表 `mcp_config::resolve_mcp_path` 解析） |
| `skills/**` | `~/.gemini/config/skills`（注册表 `skills_roots`） |
| `config.json` | `~/.gemini/config/config.json`（含登录态，**按敏感文件登记**） |
| `AGENTS.md` | `~/.gemini/config/AGENTS.md`（全局提示词） |
| `hooks.json` | `~/.gemini/config/hooks.json`（自定义 hooks；`hooks.json.bak` 不收） |
| `projects/**` | `~/.gemini/config/projects`（项目授信，恢复后不必逐项目重新授权） |
| `legacy-AGENTS.md` | `~/.gemini/AGENTS.md`（尚未迁移的旧提示词，存在时；加前缀避开与新位置的路径冲突） |

**不**收：`~/.gemini/antigravity-cli/**`（`conversations` 会话、`brain` 记忆、`bin`/`builtin`
二进制、`conversation_summaries.db` 活库且它的 `-wal` 已被 `is_excluded` 排除）、
`config/node_modules`、`.DS_Store`、`.migrated`。口径与 `is_excluded` 对 Codex
`sessions`/`history.jsonl` 的处理一致：本应用不备份 Agent 的会话与运行时数据。

### 5.6 WorkBuddy (`workbuddy`)

**性质**：腾讯桌面办公版（WorkBuddy.app）；不含 CodeBuddy Code CLI，本文不保留 CodeBuddy 口径。

**配置根**：`~/.workbuddy`

**MCP**

| 项 | 值 |
|----|-----|
| 文件 | `~/.workbuddy/mcp.json`（**无点前缀**，不是 `.workbuddy/.mcp.json`） |
| 方言 | `JsonMcpServers`（顶层 `mcpServers`，stdio：`command`/`args`/`env`） |
| 远程格式 | 官方仅披露 stdio 示例；远程 `type: "http"` + `url` + `headers` 条目默认可加载（已确认） |
| 注意 | 合并时**保留**产品自带 server，禁止整体覆盖文件 |

**Skills**

| 项 | 值 |
|----|-----|
| 全局 | `~/.workbuddy/skills/`（官方用户级路径） |
| 项目 | `.workbuddy/skills/`（Full 模式自建目录并链到 `.agents/skills`） |
| 格式 | 目录 + `SKILL.md` |

**提示文件**：`AGENTS.md`。

### 5.7 Pi (`pi`)

**配置根**：`~/.pi`

**MCP**

| 项 | 值 |
|----|-----|
| 内置扩展 | `builtin:mcp`：0.99.0 起内置，1.x 默认开启；**不**依赖社区 pi-mcp-adapter |
| 全局文件 | `~/.pi/agent/mcp.json`（顶层 `mcpServers`，方言 `JsonMcpServers`） |
| 项目文件 | `<repo>/.pi/mcp.json`（单层 `.pi`，无 `agent` 层） |
| stdio | `command` + `args` + `env` |
| 远程 | streamable HTTP；**仅支持 stdio 与 streamable HTTP，拒绝 legacy SSE**（按 agent 名拦截，不写文件并报错） |

**Skills**

| 项 | 值 |
|----|-----|
| 全局 | `~/.pi/agent/skills/<name>/SKILL.md` |
| 项目 | 兼容 `.agents/skills`，不建 `.pi/skills` 自建目录 |

**模型配置**（`pi_model_config.rs` 后端）：

| 项 | 值 |
|----|-----|
| 模型文件 | `~/.pi/agent/models.json`（JSON，顶层 `providers`） |
| 密钥文件 | `~/.pi/agent/auth.json`（`{ providerId: { type: "api_key", key } }`） |
| 默认模型 | `~/.pi/agent/settings.json` 的 `defaultProvider` / `defaultModel` |

字段映射到通用 DTO：`contextWindow`→`limitContext`、`maxTokens`→`limitOutput`、
`input`→`modalitiesInput`；未建模字段进 `extraOptions` 原样往返。列表 DTO **永不**回传明文 API Key。

**提示文件**：`~/.pi/agent/AGENTS.md`（agent 目录，注册表 `prompt_file: Some("agent/AGENTS.md")`）。
Pi 的上下文文件从 agent 目录、工作目录及其父目录发现，`~/.pi/AGENTS.md` **不在**任何发现路径上，
不是用户级提示词；项目级规则写项目根 `AGENTS.md`。

### 5.8 Oh-My-Pi (`oh-my-pi`)

**性质**：Pi 的社区分支，CLI 命令 `omp`，配置根 `~/.omp`（与 Pi 的 `~/.pi` 完全独立）。
与 Pi 共用 `pi_model_config.rs` 后端，但文件格式与密钥归属不同。

**MCP**

| 项 | 值 |
|----|-----|
| 全局文件 | `~/.omp/agent/mcp.json`（顶层 `mcpServers`，方言 `JsonMcpServers`） |
| 项目文件 | `<repo>/.omp/mcp.json`（单层 `.omp`，无 `agent` 层） |
| stdio | `command` + `args` + `env` |
| 远程 | 支持 `stdio` / `http` / `sse` 三种；**不做 Pi 式 SSE 拦截**（拦截依据是 agent 名 `pi`，OMP 不受影响） |

**Skills**

| 项 | 值 |
|----|-----|
| 全局 | `~/.omp/agent/skills/<name>/SKILL.md` |
| 项目 | 官方原生 `.omp/skills`（最近的非空 `.omp/`）；本应用统一复用通用 `.agents/skills`，不建 `.omp/skills` 自建目录 |

**提示文件**：`AGENTS.md`（全局 `~/.omp/agent/AGENTS.md`）。

**模型配置**（复用 `pi_model_config.rs` 后端，经 `agent_model_config` 分派 `OhMyPi`）：

| 项 | 值 |
|----|-----|
| 模型文件 | `~/.omp/agent/models.yml`（YAML，顶层 `providers`；兼容扫描 `models.yaml` / `models.json`） |
| 密钥位置 | provider 内 `apiKey`（可为环境变量名或字面密钥），无独立密钥文件 |
| 默认模型 | `~/.omp/agent/config.yml` 的 `modelRoles.default`（模型 id 可含 `/`，原样读写） |
| 第二模型槽位 | `~/.omp/agent/config.yml` 的 `modelRoles.fast`（应用内以「fast 模型」展示/编辑） |
| 旧版兼容 | `~/.omp/agent/auth.json` 为一次性迁移来源：读取时把 `auth.json` 中非 `none` 的 provider 密钥迁入 `providers.<id>.apiKey` 并删除对应条目；迁移失败时列表回退为空并给出 warning |
| 文件权限 | 写入 `models.yml` / `config.yml` 后设为 0600（`atomic_write_secret`） |
| 支持 API 类型 | `openai-completions` / `openai-responses` / `anthropic-messages` |
| YAML 注释 | 读写走 `serde_yaml`，保存后原文件注释丢失；前端在 YAML 文本配置上追加 warning 提示 |

字段映射与 Pi 相同：`contextWindow`→`limitContext`、`maxTokens`→`limitOutput`、
`input`→`modalitiesInput`；未建模字段进 `extraOptions` 原样往返。列表 DTO **永不**回传明文 API Key。
`modelRoles.default` 与 `modelRoles.fast` 由模型配置页（顶部下拉选 OMP）可读写，其它角色与顶层键保留。

### 5.9 OmO (`omo`)

**性质**：Oh My OpenAgent（OmO）**Native** 版，独立 CLI `omo`，内置 `senpi` 引擎（Pi 的 fork）。
与 Pi（`~/.pi`）、Oh-My-Pi（`~/.omp`）是三个独立发行版，运行时配置根互不共享
（`omo setup` 只读探测 OMP 数据库用于凭据迁移，不读取其 MCP/Skills 运行时配置）。

**上游身份与版本**（调研日期 2026-11-06）：

| 项 | 值 |
|----|-----|
| npm 包 | `omo-ai`（CLI 只装一个 `omo` 命令） |
| 仓库 | https://github.com/code-yeongyu/oh-my-openagent |
| 最新版本 | **5.1.62**（2026-11-06 发布，npm registry） |

**安装方式（上游能力，本应用不识别）**：安装脚本
`curl -fsSL https://get.omo.dev/install.sh | bash` 写 `~/.local/bin/omo` 与 receipt
`~/.omo/install.json`；npm / bun / pnpm 全局安装分别落在各自 bin 目录。Windows 侧候选为
`%USERPROFILE%\.local\bin\omo.exe`、`%APPDATA%\npm\omo.cmd`、`%USERPROFILE%\.bun\bin\omo.exe`、
`%LOCALAPPDATA%\pnpm\omo.cmd`。以上均为上游安装方式的事实描述；应用只复用通用 `bin_paths` /
`PATH` 嗅探，不做安装方式识别、bin 路径展示或升级命令生成。

**配置**

| 项 | 值 |
|----|-----|
| 全局用户配置 | `~/.omo/omo.jsonc`（仅存在 `omo.json` 时回退） |
| 项目配置 | `<repo>/.omo/omo.jsonc`（项目层，与用户层合并） |
| 引擎状态目录 | `~/.omo/agent`（`settings.json` / `auth.json` / `models.json` 等；无 branded 布局时回退 `~/.senpi/agent`） |
| 目录覆盖环境变量 | `OMO_CODING_AGENT_DIR`（兼容 `SENPI_CODING_AGENT_DIR`） |
| 主配置打开 | `agent_open` 打开 `~/.omo/omo.jsonc`（缺省时 `omo.json`） |
| 默认模型 | `~/.omo/agent/settings.json(c)` 的 `defaultProvider` / `defaultModel` |
| 固定模型档案 | `~/.omo/omo.jsonc` 的 `[native].model_profile`（兼容旧块名 `[senpi]`） |
| 第二模型槽位 | `~/.omo/omo.jsonc` 的 `[native].categories.quick.model`（`task()` 的 quick 类别）；写入回落到已有 harness 块，避免新建 `[native]` 遮蔽旧 `[senpi]` 配置；`omo.jsonc` / `omo.json` 都不存在时按空配置创建 `~/.omo/omo.jsonc` |

**MCP（全局写入已支持）**

| 项 | 值 |
|----|-----|
| 全局文件 | `~/.omo/agent/mcp.json`（安装流程把 OpenCode 用户级 MCP 转换为引擎 schema 后合并到此） |
| 方言 | `JsonMcpServers`（顶层 `mcpServers`，与 Pi / OMP 同族） |
| JSONC | 否：按标准 JSON 解析；本机文件为严格 JSON、无注释/尾逗号 |
| 写入语义 | 按 server title 合并；同名条目整体替换，其它条目与顶层键保留；临时文件 + rename 原子写 |
| 传输 | stdio / http；应用按 Pi 衍生规则拦截 SSE（不写文件并报错） |
| 上游组成 | 内置 MCP + Claude Code `.mcp.json` 兼容加载 + `SKILL.md` frontmatter 内嵌 MCP |
| 项目级 | `<repo>/.omo/mcp.json`（`mcpServers`，已真机验证） |
| 应用状态 | `mcp_managed: true`，参与 apply / remove / sniff；详情页展示 MCP 条目 |

**Skills（全局分发已支持）**

| 项 | 值 |
|----|-----|
| 全局主写位 | `~/.omo/agent/skills/<name>/SKILL.md` |
| 全局兼容位 | `~/.agents/skills`（引擎同层扫描） |
| 项目主位 | `<repo>/.agents/skills`（Agent Skills 约定；引擎同时兼容 `.senpi/skills`、`.pi/skills`） |
| 应用状态 | `skills_supported: true`，支持 Link / Copy 安装、扫描、计数与列表 |

**指令文件（全局提示词已支持查看/编辑）**：OmO 的 Native 用户级提示词固定为
`~/.omo/agent/AGENTS.md`（已确认，不再是推测）。注册表 `prompt_file: Some("agent/AGENTS.md")`，
`agent_open::open_targets` 将其解析为 `config_dir`（`~/.omo`）+ `agent/AGENTS.md`；详情页复用通用
`read_agent_prompt` / `write_agent_prompt`：文件不存在时读取返回空串，首次保存自动创建父目录与
`AGENTS.md`（临时文件 + rename 原子写），与 Pi / Oh-My-Pi 行为一致。该能力只写此提示词文件，
不改 `~/.omo/omo.jsonc` 与 `~/.omo/agent` 下的引擎状态文件。

**应用支持范围**：注册身份与嗅探（`~/.omo`）、配置路径展示、主配置打开、全局提示词查看/编辑，
全局 MCP / Skills 读写，以及项目级骨架（`AGENT_SPECS`：`.omo` + 根 `AGENTS.md` + 共享
`.agents/skills`）与模型配置（`agent_model_config` → `pi_model_config`，读写
`~/.omo/agent/models.json` / `auth.json` / `settings.json`）。项目级 MCP 写 `.omo/mcp.json`。
与 Pi / OMP 一致，复用通用 Agent 详情页（bin 路径、MCP 条目、状态卡），无 OmO 专属探测逻辑；
版本探测/门槛、安装方式识别与升级指引对全部 Agent 均未实现。

**与 Pi / OMP 的差异**：

- 同为 Pi 系（senpi 引擎），Skills 目录形状相近，但配置根分别固定为 `~/.pi` / `~/.omp` / `~/.omo`。
- Pi 内置 `builtin:mcp`；OmO Native 的 MCP 由引擎 + 内置 MCP + `.mcp.json` 兼容层组成。
- OMP 的项目 skills 原生 `.omp/skills`；OmO Native 项目 skills 原生 `.agents/skills`。
- 应用对 Pi / OMP / OmO 均已开放全局 MCP、Skills、全局提示词、项目级骨架与模型配置；
  项目级 MCP 分别为 Pi `.pi/mcp.json`、OMP `.omp/mcp.json`、OmO `.omo/mcp.json`。

---

## 6. AgentBuddy 表单 → 各方言字段映射

UI 模型（`McpManage.tsx`）：

- `title`
- `type`: `stdio` | `http` | `sse`
- `command` / `args[]` / `env{}`
- `url` / `headers{}`

| UI | `ClaudeJsonUser` / `JsonMcpServers`（Claude Code / Desktop / WorkBuddy / Pi / Oh-My-Pi） | `JsonMcp`（OpenCode） | `TomlMcpServers`（Codex） | `JsonAntigravity`（Antigravity） |
|----|------------------------------------------------------|------------------------------|-----------------------------|---------------------|
| title | `mcpServers[title]` | `mcp[title]` | `mcp_servers.title` | `mcpServers[title]` |
| stdio | `command` + `args` + `env`；可选 `type: "stdio"` | `type: "local"` + `command: [cmd, ...args]` + `environment` | **不写 `type`**；`command` + `args` + `[.env]` + `enabled = true` | `command`（字符串）+ `args[]` + `env{}`；不写 `type` |
| http | `type: "http"` + `url` + `headers` | `type: "remote"` + `url` + `headers` | **不写 `type`**；`url` + `http_headers` + `enabled = true` | 不建模（仅 stdio，非 stdio 报错不落盘） |
| sse | `type: "sse"` + `url` + `headers` | 映射为 `remote`（或文档等价） | 若官方仅 http，降级为 http 或跳过并提示 | 不支持；不写 |
| enabled | 可选 | 常写 `enabled: true` | `enabled = true` | 无统一字段时省略 |

> Pi 及其衍生 OmO 的 SSE 在应用与项目两条路径都按 agent 名拦截：
> `matches!(agent, "pi" | "omo") && transport == "sse"` 直接报错
> 「Pi / OmO 内置 MCP 仅支持 stdio 与 streamable HTTP，不支持 SSE」，不写文件。
> `JsonMcpServers` 方言被 claude-desktop / workbuddy / pi / oh-my-pi / omo 共用，拦截依据是 agent 名而非方言；
> Oh-My-Pi 实际支持 SSE，故不拦截。
> `omo` 在注册表中使用 `JsonMcpServers` + `~/.omo/agent/mcp.json`，与 Pi / OMP 走同一套
> apply / remove / sniff 流程；本表字段映射同样适用于 OmO（标准 JSON，可按需写 `type`）。

---

## 7. 全局应用 / 删除 — 统一算法（已实现）

实现入口：`mcp_config::apply_draft_to_file` / `remove_from_file`，按 `McpDialect` 分派到对应写器。

### 7.1 Apply（保存并应用）

```
输入: McpDraft, selectedAgentNames[]
for agent in selectedAgents:
  spec    = agents::find(agent.name)               # AgentSpec + McpSpec
  path    = spec.mcp.path.resolve(...)             # 固定路径 / scan / 优先选择
  dialect = spec.mcp.dialect
  doc     = read_json_or_toml(path) or empty_doc(dialect)
  entry   = draft_from_ui(dialect, draft)          # 字段映射（见 §6）
  doc     = upsert_by_title(doc, draft.title, entry, dialect)
  atomic_write(path, doc)                          # temp + rename
返回值: List<{agent, path, ok, message}>           # 仅 ok=true 的写 appliedAgents
```

原则：

1. **只写用户全局**（见 §4 总览表）
2. **同名覆盖，异名保留** — 不动文件中其它顶层键
3. **原子写**，避免半截 JSON/TOML
4. 共享物理根的多个 agent 同时勾选 → `dedupe_write_targets` 一次写入
5. Claude Code → 只动 `~/.claude.json` 的 `mcpServers`，不动其它大字段
6. **partial success 透明**：apply 失败的部分不再把该 agent 标记为已应用
7. `test_mcp_connection` 仅为运行时 probe（stdio 拉起进程 + 发送 `initialize`；
   http/sse POST `initialize`），**永不写** 配置文件

### 7.2 Delete（列表删除 + 可选同步配置）

```
if removeFromAgentConfigs:
  for agent in server.appliedAgents:
    spec = agents::find(agent)
    path = spec.mcp.path.resolve(...)
    doc  = read(path)
    doc  = remove_by_title(doc, server.title, dialect)
    atomic_write(path, doc)
从 SQLite 移除 server 行（不再有 localStorage 镜像）
```

原则：

1. 仅删除目标 server name
2. 不删除整个配置文件
3. WorkBuddy / Claude Desktop 等可能含非用户 server，禁止清空 `mcpServers`

---

## 8. 项目级 MCP / Skills（项目配置页）

「项目配置」初始化（`init_project_config`）时，用户可从 AgentBuddy 已配置的 MCP / Skills 中勾选，
落盘到所选项目目录（与全局应用互不影响）。

### 8.1 项目级 MCP 目标文件（来自 `project_config::AGENT_SPECS`）

| sniff `name` | 项目级 MCP 文件（相对项目根） | 方言 | 自建 skills 目录 |
|--------------|-------------------------------|------|:---:|
| `claude-code` | `.mcp.json`（仓库根） | `JsonMcpServers` | ✅（原生 `.claude/skills`，链到 `.agents/skills`） |
| `codex` | `.codex/config.toml` | `TomlMcpServers` | ❌（原生读 `.agents/skills`） |
| `opencode` | `opencode.json` | `JsonMcp` | ❌（兼容 `.agents/skills`） |
| `antigravity` | `.agents/mcp_config.json`（不建 `.gemini`） | `JsonAntigravity` | ❌（原生 `.agents/skills`） |
| `workbuddy` | `.workbuddy/mcp.json` | `JsonMcpServers` | ✅（`.workbuddy/skills`） |
| `trae-cn` | `.trae/mcp.json`（需在客户端启用「项目级 MCP」） | `JsonMcpServers` | ❌（原生 `.trae/skills`，本应用统一复用 `.agents/skills`） |
| `qoder-cn` | `.qoder/settings.json`（不读项目根 `.mcp.json`） | `JsonMcpServers` | ❌（官方支持 `.agents/skills`） |
| `pi` | `.pi/mcp.json`（单层，无 `agent` 层） | `JsonMcpServers` | ❌（兼容 `.agents/skills`，不建 `.pi/skills`） |
| `oh-my-pi` | `.omp/mcp.json`（单层，无 `agent` 层） | `JsonMcpServers` | ❌（原生 `.omp/skills`，本应用统一复用 `.agents/skills`） |
| `omo` | `.omo/mcp.json` | `JsonMcpServers` | ❌（原生 `.agents/skills`，本应用统一复用） |
| `minimax-code` | `.mcp.json`（仓库根，与 `claude-code` 共用） | `JsonMcpServers`（保留未知字段） | ❌（原生 `.agents/skills`） |
| `claude-desktop` | — | ❌（桌面应用，不做项目级） | — |

**写策略**：复用 `mcp_config::apply_draft_to_file` 的方言写器，**按 server title 合并**、保留文件其它键、
原子写；不参与「覆盖/跳过」确认。

**共享文件去重**：同一目标路径在一次初始化里**只写一次**（`claude-code` 与 `minimax-code` 共用仓库根
`.mcp.json`）。只要选中的 agent 里有需要保留未知字段的（`minimax-code`），该文件就整体走保留语义——
同名条目只更新 `type` / `command` / `args` / `env` / `url` / `headers`，其余键（`enabled` /
`description` / `timeout` 等）原样保留，**结果与勾选顺序无关**，不会把用户禁用的 server 意外启用。
只选 `claude-code` 时行为不变（仍整条替换）。

### 8.2 项目级骨架目录与 Skills

- 统一安装到 `<repo>/.agents/skills/<id>`（完整复制或软链接，源为 `~/.octopus/skills` 技能库）。
- **技能全局**开关：勾选后不论上面选了哪些 Agent，都会给所有「本机已安装 + `skills_own_dir: true`」
  的 Agent 建链；本机没装的不建，避免仓库里多出用不上的目录。技能实体始终只写 `.agents/skills`。
- 技能选择列表会对「已在全局目录 `~/.agents/skills` 生效」的技能标注提示，避免用户以为只装了一份。
- 每个 agent 的 `skills_own_dir` 布尔决定自建 skills 目录：
  - **true**（`claude-code` / `workbuddy`）：Full / Symlink 模式勾选 skills 时把
    `<config_dir>/skills` 相对链接到 `.agents/skills`；
  - **false**（`codex` / `antigravity` / `trae-cn` / `qoder-cn` / `opencode` / `pi` / `oh-my-pi` /
    `omo` / `minimax-code`）：直接依赖通用
    `.agents/skills`，不建不链自己的 skills 目录。
- 骨架范围（2026-10-22 起收敛）：只创建 `AGENTS.md`、skills（`.agents/skills` 及 `skills_own_dir` 链接）、
  项目 MCP 文件三类，**不创建** `commands` / `rules` / `agents`（含 opencode 的 `plugins` / `tools`）
  等骨架目录；`codex` / `antigravity` / `pi` / `oh-my-pi` / `omo` 无额外子目录。
- 提示文件：AGENTS.md 在项目最上方统一写一次；`claude-code` / `antigravity` 的 `root_file` 为
  None，**不生成** CLAUDE.md / GEMINI.md 指针。
- 安全语义：非空真实目录拒绝删除；overwrite 可替换软链接/空目录。

### 8.3 不支持项目级

- `claude-desktop` — 桌面应用，不写项目树

---

## 9. 风险与决策（当前状态）

| 项 | 状态 | 处理 |
|----|------|------|
| Claude Desktop Skills / MCP | 均走账户同步（Customize > Skills / MCP），无本地文件目录 | MCP 页 `mcp_managed: false`、Skills 页 `skills_supported: false`，均不应用；通配扫描仅作兼容展示 |
| Antigravity MCP | 闭源 App/IDE/CLI，非 gcli | 只写 `~/.gemini/config/mcp_config.json`（`JsonAntigravity`，**仅 stdio**）；远程 `serverUrl`/oauth 不建模；gcli 的 `settings.json`/`httpUrl` 口径已移除 |
| Antigravity 配置根 | 官方共享配置目录是 `~/.gemini/config`，根 `~/.gemini` 只是兼容位 | `config_paths` 只登记 `~/.gemini/config`、不回退；Skills 只用 `~/.gemini/config/skills`，旧 CLI 根的技能由 `0.7.3` 启动升级搬进来（不覆盖同名）；启动升级步骤与扫描都会把根 `~/.gemini/AGENTS.md` 合并进 `~/.gemini/config/AGENTS.md` 并删除旧文件；缓存行里的旧配置目录在同一步骤内改写；上述两件文件搬运失败只告警，不阻断版本推进 |
| WorkBuddy 远程格式 | 官方文档仅披露 stdio 示例；远程 `url`+`headers` 条目默认可加载（已确认） | 按通用 http `url`+`headers` 写 `~/.workbuddy/mcp.json`；`~/.workbuddy/skills` 为官方用户级路径 |
| Codex Skills | 全局收敛为 `~/.codex/skills` | 扫描与写入均仅使用 `~/.codex/skills`（不再使用 `~/.agents/skills`） |
| Pi MCP | 内置 `builtin:mcp`（0.99.0 起，1.x 默认开） | 不再依赖社区 pi-mcp-adapter；仅 stdio / streamable HTTP，SSE 按 agent 名拦截 |
| Oh-My-Pi MCP | 支持 `stdio` / `http` / `sse` 三种传输 | 复用 `JsonMcpServers`；SSE 拦截只针对 agent 名 `pi`，OMP 不拦截 |
| Oh-My-Pi 模型配置 | YAML（`~/.omp/agent/models.yml`），密钥在 provider 内 `apiKey` | `serde_yaml` 读写，写入后 0600；YAML 注释保存后丢失，前端给 warning |
| Oh-My-Pi 旧版 auth | `~/.omp/agent/auth.json` 为历史密钥文件 | 读取时一次性迁移到 `providers.<id>.apiKey` 并移除对应条目；迁移失败时列表为空并 warning |
| Oh-My-Pi 默认模型 | `~/.omp/agent/config.yml` 的 `modelRoles.default` / `modelRoles.fast` | 可读写这两个角色，其它角色与顶层键保留 |
| OmO 第二模型槽位 | `~/.omo/omo.jsonc` 的 `[native].categories.quick.model` | 与 `model_profile` 同一次读-改-写；保留其它类别与同级字段；容器读取兼容 `native` / `[senpi]`，写入回落到已有块 |
| OmO 支持范围 | 全局 MCP / Skills / 提示词、项目级骨架与模型配置已支持；项目 MCP 写 `.omo/mcp.json` | `mcp_managed: true`、`skills_supported: true`、`prompt_file: Some("agent/AGENTS.md")`；`~/.omo/agent/mcp.json` 按 title 合并 + 原子写，Skills 写 `~/.omo/agent/skills`，提示词查看/编辑写 `~/.omo/agent/AGENTS.md`；`AGENT_SPECS` 建 `.omo/` + 根 `AGENTS.md`、复用 `.agents/skills`，项目 MCP 写 `.omo/mcp.json`（`JsonMcpServers`）；模型配置经 `pi_model_config` 读写 `~/.omo/agent/models.json` / `auth.json` / `settings.json`；无版本探测/门槛、安装方式识别或升级指引 |
| OmO 上游路径 | `~/.omo/omo.jsonc` / `~/.omo/agent/mcp.json` / `~/.omo/agent/skills` / `~/.omo/agent/AGENTS.md` | 全局 MCP 与模型配置已真机验证读写正常；stdio 条目为 `{ type: "stdio", command, args, env }`，远程为 `{ type: "http", url, headers }`。项目级 MCP 已真机验证为 `<项目>/.omo/mcp.json` 顶层 `mcpServers` |
| 0.3.0 启动升级 | 曾清理 OMP 相关残留 | 现仅清理 `codebuddy` / `codebuddy-cn`；OMP 数据（`omp` / `ohMyPi` 键）保留 |
| Claude Code 大文件 | `~/.claude.json` 含大量状态字段 | 只改 `mcpServers` 键，独立方言 `ClaudeJsonUser` |
| 项目级 MCP | 写项目会进 git / 需信任 | 全局应用默认不写项目；项目级写入由用户在「项目配置」页显式勾选触发 |
| SSE 方言差异 | 各产品支持不一 | Pi / OmO 直接拒绝 SSE；Oh-My-Pi 支持；其余能映射则映射，否则提示跳过 |
| 密钥 | 配置中常含 token | AgentBuddy 永不日志打印 env/headers 值；API Key 经 `crypto::encrypt` 落 SQLite |
| OpenCode JSONC | 注释 / 尾逗号 | `json5` 解析；重写 pretty JSON（注释不保留，会抛 warn 给用户） |
| OpenCode 全局目录 | 硬编码 `~/.config/opencode`（`agents.rs`、`opencode_config.rs`、`mcp_config.rs` 共四处），不解析 `OPENCODE_CONFIG_DIR` / `XDG_CONFIG_HOME` | 设置了变量的用户，OpenCode 实际读取的全局目录与 App 写入/扫描的目录不一致，可能出现「App 显示已安装但 agent 读不到」或反向误判；全局提示词 `AGENTS.md` 同受影响；默认用户不受影响。后续按 `OPENCODE_CONFIG_DIR` → `$XDG_CONFIG_HOME/opencode` → `~/.config/opencode` 适配 |
| partial failure | apply 批次中部分 agent 失败 | UI 只把 ok=true 的 agent 写进 `appliedAgents` |
| Pi 模型配置 | JSON 解析（`~/.pi/agent/models.json`） | 字段映射到统一 DTO，列表 DTO 不回传明文 Key |
| Pi 全局提示词 | 仅 agent 目录下的 `AGENTS.md` 生效 | 注册表 `prompt_file: Some("agent/AGENTS.md")`，查看/编辑写 `~/.pi/agent/AGENTS.md`；`~/.pi/AGENTS.md` 不在上下文文件发现路径上，写到那里对 Pi 无效 |
| Pi 系提示词目录不可配置 | Pi / Oh-My-Pi / OmO 的提示词路径由 `agents.rs` 固定为 `~/.pi` / `~/.omp` / `~/.omo` 下的 agent 子目录 | 运行时 agent 目录可被改造，App 不感知：Pi 与 OMP 认 `PI_CODING_AGENT_DIR`，OMP 另有 `PI_PROFILE`（`~/.omp/profiles/<name>/agent`）和 Linux `omp config init-xdg`（落 `$XDG_DATA_HOME/omp`，无 agent 层），OmO 认 `OMO_CODING_AGENT_DIR`，senpi 引擎还可用 `settings.json` 的 `contextFiles.globalPath` 换掉全局提示词文件。用了这些的用户，App 读写的 `agent/AGENTS.md` 与运行时实际加载的文件不一致；默认安装不受影响 |
| Oh-My-Pi 模型配置 | YAML 解析（`~/.omp/agent/models.yml`） | 与 Pi 共用 `pi_model_config` 后端；密钥在 provider `apiKey`；列表 DTO 不回传明文 Key |
| 内部冒烟 server | 嗅探时混入 | 嗅探忽略 `__agentbuddy` 前缀 title |

---

## 10. 来源索引

### 官方 / 准官方

- Claude Code MCP / Settings / Skills：https://code.claude.com/docs/en/mcp 、https://code.claude.com/docs/en/settings 、https://code.claude.com/docs/en/skills
- Claude Desktop MCP：https://modelcontextprotocol.io/docs/develop/connect-local-servers
- Codex Config / MCP / Skills / AGENTS.md：https://developers.openai.com/codex/config-reference 、https://developers.openai.com/codex/mcp 、https://developers.openai.com/codex/skills 、https://developers.openai.com/codex/guides/agents-md
- OpenCode Config / MCP / Skills：https://opencode.ai/docs/config/ 、https://opencode.ai/docs/en/mcp-servers 、https://opencode.ai/docs/skills/
- Antigravity（闭源 App/IDE/CLI，非 gcli）：MCP https://antigravity.google/docs/mcp/ 、Skills https://antigravity.google/docs/skills/ 、Rules https://antigravity.google/docs/rules/
- WorkBuddy 桌面（MCP 指南；远程格式与 skills 路径已确认可用）：https://www.workbuddy.ai/docs/zh/workbuddy/From-Beginner-to-Expert-Guide/Function-Description/MCP-Guide
- Pi（内置 builtin:mcp）：https://pi.dev/docs/latest/mcp 、https://pi.dev/docs/latest/configuration 、https://pi.dev/docs/latest/skills 、仓库 https://github.com/badlogic/pi-mono
- Oh-My-Pi（`omp`，Pi 分支）：仓库 https://github.com/can1357/oh-my-pi ，文档站 https://omp.sh ；
  官方文档 MCP https://github.com/can1357/oh-my-pi/blob/main/docs/mcp-config.md 、
  Skills https://github.com/can1357/oh-my-pi/blob/main/docs/skills.md 、
  Settings https://github.com/can1357/oh-my-pi/blob/main/docs/settings.md 、
  Context files https://github.com/can1357/oh-my-pi/blob/main/docs/context-files.md ；
  安装 `bun install -g @oh-my-pi/pi-coding-agent`（npm 最新 18.17.0，2026-11-06）；本机配置以
  `~/.omp/agent/models.yml`（YAML `providers`）、`~/.omp/agent/config.yml`（`modelRoles`）、
  `~/.omp/agent/mcp.json`、`~/.omp/agent/skills` 为准
- OmO / Oh My OpenAgent Native（`omo`）：仓库 https://github.com/code-yeongyu/oh-my-openagent ，
  文档 https://omo.dev/docs ，npm https://www.npmjs.com/package/omo-ai ；
  安装指南 https://github.com/code-yeongyu/oh-my-openagent/blob/dev/docs/guide/installation.md ，
  配置参考 https://github.com/code-yeongyu/oh-my-openagent/blob/dev/docs/reference/configuration.md ，
  `omo.json` 参考 https://github.com/code-yeongyu/oh-my-openagent/blob/dev/docs/reference/omo-json.md ；
  最新 `omo-ai@5.1.62`（2026-11-06，npm registry）

### 工程内对照

- 嗅探定义 / Agent 注册表：[`src-tauri/src/agents.rs`](src-tauri/src/agents.rs) （`AgentSpec` / `McpDialect` / `McpPath`）
- 嗅探实现：[`src-tauri/src/sniff.rs`](src-tauri/src/sniff.rs)
- MCP 写器（apply / remove / sniff）：[`src-tauri/src/mcp_config.rs`](src-tauri/src/mcp_config.rs)
- Skills 库：[`src-tauri/src/skills.rs`](src-tauri/src/skills.rs)
- Pi / Oh-My-Pi 模型配置：[`src-tauri/src/pi_model_config.rs`](src-tauri/src/pi_model_config.rs) +
  [`src-tauri/src/agent_model_config.rs`](src-tauri/src/agent_model_config.rs)（`ModelConfigAgent` 分派）
- 项目级骨架 + 项目级 MCP：[`src-tauri/src/project_config.rs`](src-tauri/src/project_config.rs) （`AGENT_SPECS`）
- MCP UI 模型：[`src/components/pages/McpManage.tsx`](src/components/pages/McpManage.tsx)
- 项目级 UI：[`src/components/pages/ProjectConfig.tsx`](src/components/pages/ProjectConfig.tsx) +
  [`src/components/pages/project-config/types.ts`](src/components/pages/project-config/types.ts) （`AGENT_PROJECT_INFOS`，与 `project_config.rs` 同步）

---

## 11. 结论（可执行摘要）

1. **5 种 MCP 方言**覆盖 12 个注册 Agent：`TomlMcpServers` / `ClaudeJsonUser` / `JsonMcpServers` /
   `JsonMcp` / `JsonAntigravity`（其中 `ClaudeJsonUser` 为 Claude Code 独立方言，因其文件位置
   `~/.claude.json` 特殊）；12 个均可写全局 MCP。
2. **12 个 Agent**（2026-12）：`claude-code` / `claude-desktop` / `codex` / `antigravity` /
   `workbuddy` / `trae-cn` / `qoder-cn` / `opencode` / `pi` / `oh-my-pi` / `omo` / `minimax-code`。历史下线的
   agent 由启动时配置升级统一清理残留（0.3.0 只清理 `codebuddy` / `codebuddy-cn`，不再清理 OMP）。
3. **Skills** 主流是 `<root>/skills/<name>/SKILL.md`，项目优先复用通用 `.agents/skills`；
   Claude Desktop 无本地文件 skills/MCP（账户同步）；Codex 全局 skills 收敛为 `~/.codex/skills`（扫描与写入一致）。
4. **全局应用**默认只写用户级文件；Claude Code 写 `~/.claude.json` 顶层 `mcpServers`，
   Antigravity 写 `~/.gemini/config/mcp_config.json`，**仅 stdio**，远程不建模。
5. **项目级** MCP 由 `project_config::AGENT_SPECS` 决定落地路径；目前注册 11 个 agent，均有项目级
   MCP 落点（claude-code / codex / antigravity / workbuddy / trae-cn / qoder-cn / opencode / pi /
   oh-my-pi / omo / minimax-code）；OmO 项目级 MCP 写 `.omo/mcp.json`，Qoder CN 写
   `.qoder/settings.json`，MiniMax Code 与 claude-code 共用仓库根 `.mcp.json`（见 §8.1 共享文件去重）。
6. **OpenCode** 用 `mcp` 顶层键 + `local`/`remote`，不是 `mcpServers`；JSONC 用 `json5`。
7. **Pi** 内置 `builtin:mcp`（不再依赖 pi-mcp-adapter），用 `JsonMcpServers` 方言，仅 stdio /
   streamable HTTP，拒绝 SSE（OmO 作为 Pi 衍生同样拦截）；模型配置经通用 `agent_model_config` + 各自后端
   （`opencode_config` / `pi_model_config`）。
8. **Oh-My-Pi** 配置根 `~/.omp`，全局 MCP `~/.omp/agent/mcp.json`、项目 MCP `.omp/mcp.json`、
   Skills `~/.omp/agent/skills`；与 Pi 共用 `pi_model_config` 后端但模型文件为 YAML
   （`~/.omp/agent/models.yml`，provider 内 `apiKey`），默认模型读 `config.yml modelRoles.default`；
   支持 SSE。
9. **OmO**（Oh My OpenAgent Native）配置根 `~/.omo`，全局配置 `~/.omo/omo.jsonc`，全局 MCP
   `~/.omo/agent/mcp.json`、全局 Skills `~/.omo/agent/skills`、全局提示词
   `~/.omo/agent/AGENTS.md`；应用已支持全局 MCP / Skills 写入与提示词查看/编辑，
   项目级骨架（`.omo/` + 根 `AGENTS.md` + 共享 `.agents/skills`）与模型配置（`pi_model_config`
   读写 `~/.omo/agent/models.json` / `auth.json` / `settings.json`）已接入，项目级 MCP 写
   `.omo/mcp.json`（`mcpServers`）；不提供版本探测/门槛、安装方式识别或升级指引。
10. **改动路径**：改 agents / 方言 → 先改 `agents.rs` → 同步本文件 + `AGENT_PROJECT_INFOS`
    （前端 mirror）。

---

## 12. TRAE CN / Qoder CN（已实现）

> 路径依据见 [`research/agent-config-survey-2026-10.md`](research/agent-config-survey-2026-10.md) §12 / §13。

### 12.1 注册表

| sniff `name` | display_name | 安装发现 | 配置根 | 全局 MCP | 方言 | 全局 Skills | 提示词 |
|---|---|---|---|---|---|---|---|
| `trae-cn` | TRAE CN | `/Applications/Trae CN.app`；Windows `%LOCALAPPDATA%\Programs\Trae CN\Trae CN.exe`；PATH `traecli` | `~/.trae-cn` | `<应用数据>/Trae CN/User/mcp.json` | `JsonMcpServers` | `~/.trae-cn/skills` | **None**（全局规则是目录 `~/.trae-cn/user_rules`，不做 AGENTS.md 占位） |
| `qoder-cn` | Qoder CN | `/Applications/Qoder CN.app`；Windows `%LOCALAPPDATA%\Programs\Qoder CN\Qoder CN.exe`【待核实】；PATH `qodercn` | `~/.qoder-cn` | `~/.qoder-cn/settings.json` 顶层 `mcpServers` | `JsonMcpServers` | `~/.qoder-cn/skills` | `AGENTS.md` → `~/.qoder-cn/AGENTS.md` |

### 12.2 `McpPath::AppUserData` 变体

```rust
enum McpPath {
    // ...现有变体
    /// 平台应用数据目录下的产品子目录，如 ("Trae CN", "User/mcp.json")
    AppUserData { product: &'static str, file: &'static str },
}
```

- macOS：`~/Library/Application Support/<product>/<file>`
- Windows：`%APPDATA%\<product>\<file>`
- Linux：`$XDG_CONFIG_HOME/<product>/<file>`，回退 `~/.config/<product>/<file>`【待核实】
- `agent_open::open_targets` 与 `backup` 必须复用同一解析函数，不得各自拼平台分支。

### 12.3 项目级落点（`project_config::AGENT_SPECS`）

| `name` | root_file | config_dir | skills_own_dir | 项目 MCP | 方言 |
|---|---|---|---|---|---|
| `trae-cn` | `AGENTS.md` | `.trae` | false（复用 `.agents/skills`；原生 `.trae/skills`） | `.trae/mcp.json` | `JsonMcpServers` |
| `qoder-cn` | `AGENTS.md` | `.qoder` | false（复用 `.agents/skills`） | `.qoder/settings.json` | `JsonMcpServers` |

Qoder CN 只写 `.qoder/settings.json`：有效设置按 user `~/.qoder-cn/settings.json` → project
`.qoder/settings.json` → local `.qoder/settings.local.json` 合并，`mcpServers` 为浅合并
（同名整条覆盖，不同名共存）。项目根 `.mcp.json` 不在该链内（`Qoder CN.app` 0.5.7 `app.asar`
只读核对），因此与其它 Agent 的 `.mcp.json` 互不冲突；未来版本若新增导入需重新核实。

### 12.4 前端与备份

- 图标：`public/agent-icons/trae-cn.svg`、`qoder-cn.svg`，并加入 `KNOWN_AGENTS`。两者与
  `opencode` / `pi` / `oh-my-pi` / `omo` 同属单色图标（`MONO_AGENTS`），深色主题用白色变体
  `<name>-dark.svg`，由 CSS 按主题切换。
- 项目配置镜像：`AGENT_PROJECT_INFOS` 增加两条（`configDir` / `rootFile` 与 §12.3 一致）。
- 备份：`build_generic_agent_unit` 已通过 `resolve_mcp_path` 收集 MCP 文件，TRAE CN 的应用数据
  MCP 会随 `AppUserData` 解析自动纳入；配置目录与 Skills 由 `config_paths` / `skills_roots` 驱动。
  无需新增专用收集代码，但必须补测试确认。
- 明确排除：`~/.trae-cn/mcps/`（内置工具元数据）、`~/.qoder-cn/mcp-router.json`（运行时路由状态，
  含本机地址与凭据），不展示、不备份、不读取内容。

---

## 13. MiniMax Code（已实现）

> 路径依据见 [`research/minimax-code-adapter-2026-12/report.md`](research/minimax-code-adapter-2026-12/report.md)。

### 13.1 注册表（`agents.rs`）

| 项 | 值 |
|---|---|
| `name` / `display_name` / `icon` | `minimax-code` / MiniMax Code / `Mc`（后端缩写兜底；前端有品牌图标 `public/agent-icons/minimax-code.svg`） |
| `bin_paths` | `~/.minimax-code/bin/mcode`、`/usr/local/bin/mcode`、`/opt/homebrew/bin/mcode`、`/Applications/MiniMax Code.app` |
| `search_names` | `mcode`（npm 全局安装靠 PATH / 托管 bin 目录命中） |
| Windows 候选 | `push_app_candidates("MiniMax Code", "MiniMax Code.exe")`（`%LOCALAPPDATA%\Programs`、`%PROGRAMFILES%`、`%PROGRAMFILES(X86)%`）；CLI 为 `MCODE_INSTALL_DIR\mcode.cmd`，未设置时 `%USERPROFILE%\.minimax-code\mcode.cmd` |
| `config_paths` | `~/.minimax` |
| 全局 MCP | `~/.minimax/mcp.json`（`McpPath::Fixed(".minimax/mcp.json")` + `JsonMcpServers`，`jsonc: false`） |
| 全局 Skills | `~/.minimax/skills` |
| 全局提示词 | `~/.minimax/AGENTS.md` |
| 主配置（独立于 MCP） | `~/.minimax/config.yaml`（`agent_open::resolve_settings_file` 的 `minimax-code` 分支） |

Desktop App 内置 Runtime 不作为 CLI 安装识别：只有静态 App 路径与 PATH 中的 `mcode` 会被报告。

### 13.2 全局 MCP 写入：同名条目保留未知字段

MiniMax Code 的条目带 App 写入的扩展字段（`enabled` / `description` / `timeout` 等）。
`mcp_config::apply_json_object_key_preserving`（仅 `minimax-code` 走这条路径，全局 `apply_one` 与
项目级 `apply_draft_to_file` 共用）：

- 只更新管理字段 `type` / `command` / `args` / `env` / `url` / `headers`；
- 写入前先清掉全部管理字段，因此切换传输（http → stdio）后旧 `url` / `headers` 不残留；
- 其余未知键原样保留（不会把 `enabled: false` 的 server 意外启用）；
- 删除仍只移除目标 title；其它 Agent 的**全局**写入仍是整条替换，行为不变。
- 项目级共享 `.mcp.json` 上，只要本次选中了 `minimax-code`，该文件就整体走保留语义（见 §8.1）。

### 13.3 全局 Skills

`~/.minimax/skills/<name>/SKILL.md`，不递归嵌套目录。MiniMax Code 允许技能目录是软链，
但要求 `SKILL.md` 本身是普通文件，因此 `skills.rs` 对 `minimax-code` 用
`is_skill_dir_for_agent`（`symlink_metadata` 判定普通文件），其余 Agent 判定不变。
安装侧同样按目标 Agent 复核源目录（`sync_skill_installations`）：库技能的 `SKILL.md` 是软链时，
对 `minimax-code` 直接报错跳过，不会装出扫描看不见、也解除不掉的目录。

### 13.4 项目级落点（`project_config::AGENT_SPECS`）

| `name` | root_file | config_dir | skills_own_dir | 项目 MCP | 方言 |
|---|---|---|---|---|---|
| `minimax-code` | `AGENTS.md` | `.minimax` | false（原生读 `.agents/skills`） | `.mcp.json`（仓库根，与 `claude-code` 共用） | `JsonMcpServers`（保留未知字段） |

### 13.5 模型配置（`minimax_model_config.rs`）

模型配置页的 MiniMax Code Tab 只读写 `~/.minimax/config.yaml`：

| Octopus 字段 | `config.yaml` 路径 | 说明 |
|---|---|---|
| 供应商 | `custom_provider.<provider-id>` | `name` / `kind`（新建固定 `custom`，编辑保留原值，缺失才补）/ `enabled`（新建 `true`，编辑保留原值）/ `api` / `options.baseURL` / `options.apiKey` |
| 协议 `api` | `custom_provider.<id>.api` | 写入 `anthropic-messages` / `openai-completions` / `openai-responses` / `google-generative-ai`；缺失时按官方默认 `anthropic-messages` 读取 |
| 模型 | `custom_provider.<id>.models.<modelId>` | **按模型 ID 做 key 的 map**（ID 里的 `/` 原样保留）；`name` / `limit.context` / `limit.output`（正整数，不写 `"128K"` 这类字符串）/ `modalities.input` / `modalities.output` / `reasoning` / `tool_call` |
| 未建模字段 | 同一供应商 / 模型条目的其余键 | `enabled`、`thinking`、`capabilities`、`compat`、模型级 `headers`、供应商级 `model_order`、`options.headers`、`options.apiKeys`、`options.authMode` 等进 `extra_options` 原样往返 |
| 默认模型 | 顶层 `defaultModel` | `provider-id/model-id`（可带 `#variant`）；清除时移除该键，`defaultModelVariant` 等其它顶层键不动 |
| 第二模型槽位 | 无 | `small_model_supported: false`，前端不展示 |

- **不动官方与托管配置**：只改 `custom_provider` 与顶层 `defaultModel`；托管树 `provider` 与官方 `minimax_api` 段只读。
- **保留键**：`minimax`、`minimax_api`、`openai-codex`、`provider`、`custom_provider` 不能作为供应商 ID，保存直接报中文错误且不写文件；供应商 ID 也不能含空格或 `/`。
- **密钥**：明文在 `options.apiKey`；列表 DTO 只回传 `hasApiKey` / `apiKeySource`，明文走 `get_agent_provider_secret` 按需读取。
- **写入安全**：临时文件 + rename 原子替换，POSIX 上收紧为 0600；写入前检查 mcode 的 `config.yaml.lock`，锁存在且 mtime 新鲜（< 10s，与 proper-lockfile 默认 stale 一致）时重试 20 次 × 25ms 后返回「MiniMax Code 正在写入配置，请稍后重试；若 mcode 已退出，可删除锁 <路径>」，本次不写入；超过 stale 阈值的陈旧锁（mcode 崩溃残留）不阻塞写入。不抢锁、不实现 proper-lockfile 的完整语义，检查与 rename 之间仍有极短竞态。
- **值树保真**：读写用 `serde_yaml::Value` / `Mapping`，键顺序、键类型（数字/布尔键）与 tag 原样保留；未知键在 `extra_options` 往返时若值未变，仍写回原 YAML 值（不会被 JSON 投影抹掉类型）。
- **前端**：模态是自由列表（不按 Pi 家族收窄成 text/image），`tool_call` 可编辑；MiniMax schema 没有 `limit.input`，前端不展示该输入框。
- **已知限制**：YAML 注释与原始排版不保留（与 Oh-My-Pi 的 YAML 写入一致）；`limit_input` 在 MiniMax schema 无对应键，读取恒为空、写入忽略。
- **不建模**：`MINIMAX_DATA_DIR` / `MAVIS_DATA_DIR` / `--profile` 数据目录覆盖、OAuth 登录态、`minimax_api` 与托管 `provider` 的可视化编辑。
- **同步与备份**：`provider_sync` 支持绑定、同步模型集合、设置默认模型与解绑（解绑只删 `custom_provider.<id>`，不动 `provider`、`minimax_api` 与顶层 `defaultModel`）；`google-generative-ai` 可读写，但供应商绑定只覆盖三种既有协议。**不参与启动时的旧配置绑定自动迁移**（`migrate_bindings` 名单不含 minimax-code）：按 baseURL 自动绑定会在用户无操作时整文件重写用户手写的 YAML，所以只支持在模型配置页显式绑定。备份把 `~/.minimax/config.yaml` 纳入 MiniMax Code 单元并标记为含密钥文件。

### 13.6 限制

- 只识别默认数据根 `~/.minimax`：设置 `MINIMAX_DATA_DIR` / `MAVIS_DATA_DIR` 或用 `--profile`
  （`~/.minimax-<name>`）的用户，Octopus 仍读写默认路径。
- 不接入项目 `hooks.json`，不新增 `streamable-http` 传输选项（`http` 已被本地配置接受）。
- 技能列表只扫 `~/.minimax/skills`：MiniMax Code 还会兼容读取 `~/.claude/skills`、
  `~/.codex/skills`、`~/.agents/skills`，那些目录里的技能生效但不在 MiniMax Code 名下显示。
- 模型配置只读写 `custom_provider` 与顶层 `defaultModel`（见 §13.5），不管理官方模型与登录态。
- 图标：`public/agent-icons/minimax-code.svg`（Magpie `minimax-color.svg` 原样拷贝，粉→橙渐变、
  透明底），同时加入 `agent-icons.tsx` 的 `KNOWN_AGENTS`；因为自带亮色渐变，深浅主题共用一套，
  不进 `MONO_AGENTS`。后端 `icon: "Mc"` 保留为未命中图标表时的缩写兜底。
