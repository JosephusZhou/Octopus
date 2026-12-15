# MiniMax Code 适配调研报告

> 调研日期：2026-12-15 ｜ 深度：standard ｜ 调研范围：MiniMax Code（CLI `mcode` + Desktop App）的安装发现、数据目录、全局提示词、Skills、全局 MCP、模型配置、项目级配置，以及映射到 Octopus 现有结构的改动面。未覆盖：界面设计、供应商协议转换细节、Desktop App 内部打包内容。

## 1. 需求与边界

用户需求：给 Octopus 增加对 MiniMax Code 这个 Agent 的适配调研，要求覆盖安装路径识别（App 和 CLI）、全局提示词、Skills 目录、全局 MCP 配置路径、模型配置路径、项目级配置。

**本次调研回答**：

- MiniMax Code 是什么、CLI 和 App 分别装在哪、怎么被嗅探到
- 全局提示词、Skills、MCP、模型配置各自的文件路径和格式
- 项目级骨架（AGENTS.md / MCP / Skills）怎么写
- 映射到 Octopus 现有 `agents.rs` / `project_config.rs` / `agent_model_config.rs` 等模块的改动面与风险

**本次不回答**：

- 如何设计新的 UI 或图标资源
- MiniMax 供应商协议细节（与路由聚合/协议转换的关系）
- Desktop App 的私有内部实现（闭源，仅按官方文档与安装产物取证）

## 2. 现状基线

- **技术栈**：Tauri 2（Rust 后端 + React/TS 前端）[S19]。
- **Agent 注册表**：`src-tauri/src/agents.rs` 用 `AgentSpec` 统一登记身份、`bin_paths`、`search_names`、`config_paths`、MCP 方言与路径、`skills_roots`、`prompt_file`、`shared_root`；`AGENTS` 静态表当前 11 个 Agent（claude-code、claude-desktop、codex、antigravity、workbuddy、trae-cn、qoder-cn、opencode、pi、oh-my-pi、omo）[S19]。
- **Windows 发现**：`windows_bin_candidates_with_env` 按 Agent 名补 App 安装根（`%LOCALAPPDATA%\Programs`、`%PROGRAMFILES%`、`%PROGRAMFILES(X86)%`）和脚本安装目录 [S19]。
- **MCP 方言**：`McpDialect` 有 `TomlMcpServers` / `JsonMcpServers` / `JsonMcp` / `JsonAntigravity` / `ClaudeJsonUser`；`McpPath` 支持 `Fixed`、`OpencodeConfig`、`ClaudeDesktopScan`、`AppUserData` [S19]。
- **项目级骨架**：`project_config.rs` 的 `AGENT_SPECS` 决定每个 Agent 的项目根提示词文件、配置目录、Skills 归属与项目 MCP 文件；前端 `src/components/pages/project-config/types.ts` 的 `AGENT_PROJECT_INFOS` 是镜像 [S19]。
- **模型配置**：`agent_model_config.rs` 的 `ModelConfigAgent` 只有 OpenCode、Pi、OhMyPi、Omo；后端在 `opencode_config.rs` 与 `pi_model_config.rs`；`provider_sync.rs`、`backup.rs` 和前端 `opencode-config/types.ts` 各有一份 Agent 名单分支 [S19]。
- **硬约束（项目约定）**：路径嗅探与平台分支只能写在 `agents.rs` / `platform.rs`；新增 Agent 需同步 DTO、API helper、页面镜像与 `docs/AGENT_MCP_SKILLS_MAP.md`；用户可见路径展示走 `formatDisplayPath` / `platform::display_path`，真实路径与展示值分开 [S19]。

## 3. 调研问题与逐项判定

| 编号 | 问题 | 类型 | 判定 | 关键依据 |
|---|---|---|---|---|
| Q1 | CLI 与 Desktop App 的安装路径能否识别 | 能力存在性 | ✅ 可做 | [S12][S13][S14][S15][S16][S17] |
| Q2 | 数据目录与覆盖规则是什么 | 约束边界 | ✅ 可做（默认路径可直接用） | [S1][S4][S12][S17] |
| Q3 | 是否有全局提示词文件，路径在哪 | 能力存在性 | ✅ 可做 | [S5][S1][S17] |
| Q4 | 全局 Skills 目录在哪，格式与兼容根如何 | 能力存在性 | ✅ 可做 | [S7][S8][S9][S11][S17] |
| Q5 | 全局 MCP 配置文件路径与格式 | 能力存在性 | ✅ 可做（与现有方言兼容） | [S2][S20][S22] |
| Q6 | 模型配置路径与格式，能否代写 | 能力存在性 | ✅ 可做（成本高） | [S1][S3][S12][S18][S20] |
| Q7 | 项目级配置怎么写（提示词 / MCP / Skills） | 能力存在性 | ✅ 可做 | [S6][S10][S11][S1] |

### Q1 安装路径识别（App 和 CLI）

**判定**：✅ 可做

**结论（大白话）**：

- 这是一个「CLI + Desktop App」双形态产品，两条版本线独立：CLI 是 npm 包 `@minimax-ai/code`（本机实测 0.8.8），App 是 Electron 桌面端（当前 3.1.x）[S15][S17]。
- **CLI 官方脚本安装**：macOS/Linux/WSL 装到 `~/.minimax-code`，可执行文件是 `~/.minimax-code/bin/mcode` 与 `bin/mcode-tools`，安装脚本把这个 `bin` 目录写进 shell 的 PATH；`MCODE_INSTALL_DIR` 可改安装根 [S12][S13][S17]。
- **CLI Windows 脚本安装**：默认装到 `%USERPROFILE%\.minimax-code`，启动器是根目录下的 `mcode.cmd` / `mcode.ps1`（以及 `mcode-tools.cmd` / `.ps1`），脚本写用户 PATH；`MCODE_INSTALL_DIR` 可覆盖 [S12][S14]。
- **CLI npm 全局安装**：包 `bin` 字段只有 `mcode → ./cli.js` 和 `mcode-tools → ./mcode-tools.js`；Unix 链接到 `{prefix}/bin`，Windows 落到 `%APPDATA%\npm\mcode.cmd` 一类 shim，PATH 里搜 `mcode` 就能命中 [S17][S21]。
- **Desktop App**：macOS 是 `/Applications/MiniMax Code.app`（Homebrew cask 安装同一个 App，文件名就叫 `MiniMax Code.app`，主可执行文件 `Contents/MacOS/MiniMax Code`）[S15][S17]；Windows 是 NSIS per-user 安装到 `%LOCALAPPDATA%\Programs\MiniMax Code\MiniMax Code.exe` [S16]。
- **不要在配置目录里找 CLI**：Desktop 内置 Runtime 虽然带 `bin`、`mcode-tools`，但从 0.7.2 起不再把 `mcode` 写入全局 PATH；用户要用终端 `mcode` 仍需单独装 CLI [S12][S16]。

**对 Octopus 的落地**：

- `bin_paths` 可放 `~/.minimax-code/bin/mcode`、`/usr/local/bin/mcode`、`/opt/homebrew/bin/mcode`、`/Applications/MiniMax Code.app`；`search_names: &["mcode"]` 覆盖 npm 全局与 PATH [S13][S17]。
- Windows 走 `windows_bin_candidates_with_env`：复用 `push_app_candidates(..., "MiniMax Code", "MiniMax Code.exe")`（三个安装根都覆盖），再加 `%USERPROFILE%\.minimax-code\mcode.cmd` 与 `MCODE_INSTALL_DIR` 覆盖 [S14][S16][S19]。
- **不把** `%LOCALAPPDATA%\Programs\MiniMax Code\resources\...` 里的内置 Runtime 当 CLI 识别 [S12]。

**推断部分**：Windows Desktop App 的公开版安装目录来自官方 issue 的日志（`install_dir=%LOCALAPPDATA%\Programs\MiniMax Code`），官方文档只给了内部版示例；用 `push_app_candidates` 同时覆盖 `Program Files` 后这一点的风险就消掉了 [S16][S19]。

### Q2 数据目录与覆盖规则

**判定**：✅ 可做（默认路径直接用；环境变量/多 profile 覆盖不建模）

**结论（大白话）**：

- 默认数据根是 `~/.minimax`（Windows `%USERPROFILE%\.minimax`），里面放 `config.yaml`、`mcp.json`、`skills/`、`AGENTS.md`、`auth/`、`sessions/`、`plugins/`、`logs/` 等 [S1][S4][S17]。
- 可用环境变量改：`MINIMAX_DATA_DIR` 优先，`MAVIS_DATA_DIR` 兼容回退；两者都为空时才用默认 [S1][S12]。
- 多 profile：`--profile <name>` 或 `MINIMAX_PROFILE` 时数据目录变成 `~/.minimax-<name>`；`--profile default` 仍用 `~/.minimax` [S12][S17]。
- 官方明确安装目录 `~/.minimax-code` 与数据目录 `~/.minimax` 是两码事，早期源码构建曾把数据放在 `~/.minimax-code`，现在不会自动迁移 [S12]。
- CLI 与 Desktop App 共用同一个数据目录（App 的"重置登录"会连 CLI 一起退出登录；同一数据目录下 Skills 禁用状态也是共享的）[S4][S1]。

**对 Octopus 的落地**：用 `McpPath::Fixed(".minimax/mcp.json")`、`config_paths: &["~/.minimax"]`、`skills_roots: &["~/.minimax/skills"]`、`prompt_file: Some("AGENTS.md")` 即可（与大多数现有 Agent 一致，都不读环境变量覆盖）。需要记住的限制：用了 `MINIMAX_DATA_DIR` 或 `--profile` 的用户，Octopus 仍只会看默认 `~/.minimax`。

### Q3 全局提示词

**判定**：✅ 可做

**结论（大白话）**：用户级提示词就是数据目录下的 `AGENTS.md`，即 `~/.minimax/AGENTS.md`（官方仓库源码 `GlobalInstructions` 明确写死 `resolve(dataDir, 'AGENTS.md')`，最大 32 KiB，超限直接不注入）[S5][S17]。项目级是工作区根目录的 `AGENTS.md`（`mcode init .` 生成/更新它，超过 32 KiB 截断并附截断提示）[S6][S1]。

**冲突已核对**：官方仓库 main 的项目指令读取只看 `AGENTS.md` [S6]；本机 0.8.8 安装包编译代码里存在「先读 `CLAUDE.md`，没内容再读 `AGENTS.md`」的兼容逻辑 [S17]。两者不冲突于落地：Octopus 写官方入口 `AGENTS.md`，两种实现都会读到。第三方文章称测试过 `CLAUDE.md` 被读取，但没有官方文档/源码直接支撑（只作线索，未采用）。

**对 Octopus 的落地**：`prompt_file: Some("AGENTS.md")`；`agent_open` 的提示词文件路径由 `config_dir`（`~/.minimax`）+ `AGENTS.md` 拼出，与现有 Pi/OmO 行为一致 [S19]。

### Q4 全局 Skills 目录

**判定**：✅ 可做

**结论（大白话）**：

- **自家全局目录**：`<dataDir>/skills`，默认 `~/.minimax/skills`，kind 为 `global`，优先级高于所有外部兼容用户目录 [S7][S8][S17]。
- **额外 Agent 作用域目录**：`<dataDir>/agents/<agentName>/skills`（默认主 Agent 名 `mavis`），属引擎内部 Agent 配置，Octopus 不需要写 [S7]。
- **兼容读取的外部源**（默认全部开启，`skills.external.enabled: true`）[S7][S9]：
  - 用户级：`~/.claude/skills`、`~/.codex/skills`、`~/.agents/skills`
  - 工作区级：`<ws>/.minimax/skills`、`<ws>/.claude/skills`、`<ws>/.agents/skills`；`walkUp` 默认开启，会沿父目录向上收集直到最近的 `.git` 目录
- **优先级**：tier 先于 priority，`project > workspace > agent > global > user > builtin`；同名时 `<dataDir>/skills` 一定赢过 `~/.claude` / `~/.codex` / `~/.agents` 下的外部技能 [S8][S9]。
- **格式**：每个技能一个直接子目录，里面放 `SKILL.md`（**不递归**嵌套目录；issue #498 仍在抱怨这个限制）；根目录和技能目录都可以是软链，但 `SKILL.md` 本身必须是普通文件 [S8][S11]。
- 官方文档的 `Skills` 页面没有正文（抓取只返回标题和索引链接），所以这一项只有官方仓库源码级证据，没有文档级声明 [S7][S8]。

**对 Octopus 的落地**：`skills_roots: &["~/.minimax/skills"]`、`skills_supported: true`。因为 MiniMax Code 原生扫 `.agents/skills`，项目级骨架里 `skills_own_dir: false`，走共享 `.agents/skills` 即可 [S7][S19]。

### Q5 全局 MCP 配置路径与格式

**判定**：✅ 可做（与 Octopus 现有 `JsonMcpServers` 方言兼容）

**结论（大白话）**：

- 手动编辑位置是数据目录下的 `mcp.json`，即 `~/.minimax/mcp.json`；官方文档也写"common location is `mcp.json` under the MiniMax Code local data directory, for example `~/.minimax/mcp.json`"，源码里路径同样是 `join(dataDir, 'mcp.json')` [S2][S22]。
- 格式是顶层 `mcpServers` 对象，每个条目字段：传输 `type`（`stdio` / `http` / `streamable-http` / `sse`），stdio 用 `command` / `args` / `env`，远程用 `url` / `headers`，公共可选字段 `enabled`、`description`、`timeout`（毫秒）[S2][S20]。
- 另有 `<dataDir>/mcp/mcp.json` 只被"已配置 server 名检测"读取，不是主写入文件 [S22]。
- `config.yaml` 不存放 MCP server 列表，只有 `mcp.*` 与 `mcpToolSearch.*` 这类开关 [S22]。
- 用户 `/mcp` 面板和 `mcode mcp ...` 读写的就是这个 `mcp.json`；旧字段 `auth` 读取时忽略、写入时剥离 [S22]。
- 另外存在 `<dataDir>/mcp-oauth/` 存放远程 MCP 的 OAuth 凭据（本机包 README 提到，属 OAuth 状态，不在 Octopus 建模范围）[S17]。

**是否兼容现有方言**：Octopus 的 `ui_to_mcp_servers_entry` 写 `{"type":"stdio","command":...}` 或 `{"type":"http","url":...}` / `{"type":"sse","url":...}`；MiniMax 本地配置接受 `stdio` / `http` / `streamable-http` / `sse`，`http` 是合法值，所以写入能直接用「JsonMcpServers」[S2][S19]。读配置时 `type: "streamable-http"` 但有 `url` 的条目会被现有 `parse_entry_value` 归为 http，也能读出来 [S19]。

**注意坑**：Octopus 的 `apply_json_object_key` 对同名条目是整条替换，会丢掉 MiniMax 文件里的 `enabled`、`description`、`timeout`；尤其是用户在 App 里设成 `enabled: false` 的 server，被 Octopus 编辑同名条目后会变回默认启用 [S2][S19]。

**对 Octopus 的落地**：`McpPath::Fixed(".minimax/mcp.json")` + `McpDialect::JsonMcpServers` + `jsonc: false`；`mcp_managed: true` [S19]。

### Q6 模型配置路径与格式

**判定**：✅ 可做（需要新增后端，成本高）

**结论（大白话）**：

- 模型/供应商全部在数据目录下的 `config.yaml`，即 `~/.minimax/config.yaml`（Windows `%USERPROFILE%\.minimax\config.yaml`）[S1][S3]。
- 结构分三块 [S3][S12][S20]：
  - `custom_provider.<provider-id>`：用户/第三方供应商，字段 `name`、`kind: custom`、`enabled`、`api`（`anthropic-messages` / `openai-completions` / `openai-responses` / `google-generative-ai`）、`options.baseURL`、`options.apiKey`（明文；也支持 `options.apiKeys` 多 key 轮换、`options.headers`）、`models`（**按模型 ID 做 key 的对象**，不是数组，模型里有 `name`、`enabled`、`limit.context` / `limit.output`、`modalities` 等）
  - `minimax_api`：官方 MiniMax API 专用；`provider` 是托管树，外部不要写
  - 顶层：`defaultModel`（`provider-id/model-id`，可带 `#variant`）、`defaultModelVariant`、`minimaxModelSource`
- 官方专门给了「Configure BYOK Models with an Agent」文档：让 agent 先读并备份 `config.yaml`，只改目标 provider 字段，保留其它字段/供应商/凭证，不要整文件替换，也不要与 App 同时保存；`apiKey` 必须写真实值，不能写 `${API_KEY}` 占位 [S3]。
- mcode 自己写 `config.yaml` 时用 `proper-lockfile` 锁文件（默认 `config.yaml.lock` 目录）、保留注释序列化、非 Windows 上强制 0600 权限，并会收紧已有文件的组/其他权限 [S18][S20]。
- 现有 provider 还可能有 `options.authMode`、`models.<id>.thinking.effortOptions`、`compat`、`capabilities` 等字段，外部写入必须原样保留 [S3][S20]。

**对 Octopus 的落地（二期）**：

- 新增 `ModelConfigAgent::MinimaxCode` 并在 `agent_model_config` / `provider_sync` 补齐 match 分支；建议新写 `minimax_model_config.rs`（复用 `opencode_config` 的 `atomic_write_secret` 与 DTO、以及 `serde_yaml`），按 `custom_provider` 读写，`models` 是 map 需转成前端数组模型；`defaultModel` 解析/写入带 `provider/model` 前缀 [S3][S19]。
- `backup.rs` 要把 `~/.minimax/config.yaml` 加进 `agent_model_files` 并标敏感（含明文 Key）[S19]。
- 写文件前必须兼容 mcode 的锁语义（至少做到不与 App 同时保存时的冲突兜底），并保持每条 provider 未知字段往返 [S18]。

**推断部分**：`provider_sync` 的供应商绑定同步若接入 MiniMax，需要把 Octopus 的协议名（anthropic / openai_chat / openai_responses）映射成 MiniMax 的 `api` 名称，且 `models` 用 map 写回、不能整块替换 `config.yaml` 其它键；这部分尚无代码，工作量按新增后端估算 [S3][S19]。

### Q7 项目级配置

**判定**：✅ 可做

**结论（大白话）**：

- **根提示词**：`<repo>/AGENTS.md`（`mcode init .` 生成，超过 32 KiB 截断）；官方文档只说 `AGENTS.md` [S6][S1]。本机 0.8.8 包还存在先读 `<repo>/CLAUDE.md` 再读 `AGENTS.md` 的兼容逻辑，但 Octopus 写 `AGENTS.md` 两端都覆盖 [S17]。
- **项目 MCP**：`<repo>/.mcp.json`，顶层 `mcpServers`，支持 `stdio` / `http` / `streamable-http` / `sse`，支持 `enabled: false`；`command`/`args`/`env`/`url`/`headers` 里可用 `${VAR}`、`${VAR:-default}`；只读主工作目录的 `.mcp.json`、不向上搜索、不写回用户 `mcp.json`；同名 server 规则是「ACP session > project > profile」整条替换 [S10]。
- **项目 Skills**：`<repo>/.minimax/skills`（自家，优先级 65）、`.claude/skills`（60）、`.agents/skills`（55），默认 `walkUp` 会沿父目录向上直到某个 `.git` 为止；这些目录和单个 skill 目录支持目录软链，`SKILL.md` 必须是普通文件 [S7][S9][S11]。
- 项目级没有单独的模型配置文件：模型配置仍在用户级 `~/.minimax/config.yaml` [S1][S3]。
- 项目级还有 `hooks.json` 的说法（issue #637 称 `~/.minimax/hooks.json` 与 `.minimax/hooks.json`），但官方 docs/源码没给路径，未列进本次适配范围（见第 8 节未决问题）。

**对 Octopus 的落地**：`AGENT_SPECS` 新增一条 [S19]（示意，未运行）：

```rust
AgentProjectSpec {
    name: "minimax-code",
    root_file: Some("AGENTS.md"),
    config_dir: ".minimax",
    full_sub_dirs: &[],
    shared_sub_dirs: &[],
    config_files: &[],
    skills_own_dir: false, // 原生读 .agents/skills
    mcp: Some(ProjectMcpSpec {
        file: ".mcp.json", // 与 claude-code 共用同一份 mcpServers
        dialect: McpDialect::JsonMcpServers,
        jsonc: false,
    }),
}
```

## 4. 方案对比

| 方案 | 一句话原理 | 需求满足度 | 工作量量级 | 主要风险 | 前置条件 | 证据 |
|---|---|---|---|---|---|---|
| A 完整接入（含模型配置） | 复用通用注册表/项目骨架，再新建 `config.yaml` 模型后端并接入 provider_sync/backup/前端 | 全满足 | 改 12+ 文件 + 1 个新 Rust 模块，并补模型页/备份/同步测试 | 与 App 并发写 `config.yaml` 丢配置；协议名映射错；模型 map 结构转换漏字段 | 先明确锁与未知字段保留策略 | [S3][S18][S19] |
| B 分阶段接入（推荐） | 一期完成注册表/发现/MCP/Skills/提示词/项目骨架；二期再评估模型配置 | 除模型配置页外全满足 | 一期改 8~10 个已有文件；二期同方案 A | 一期无高风险；MCP 同名条目覆盖 `enabled` 需顺带处理 | 无 | [S1][S2][S5][S7][S10][S19] |
| C 最小接入（仅识别与展示） | 只加注册表条目与嗅探，不开放任何配置写入 | 只满足路径识别 | 改 2~3 个文件 | 体验割裂（详情页能看不能改） | 无 | [S19] |
| 现成实现/依赖 | 没有可直接复用的 Rust 库；同类工具（CC Switch）也是自己读 `custom_provider` 合并写入并处理锁，只能抄语义不能抄代码 | 参考 | 0 | 无 | 无 | [S3][S18][S19] |

**推荐方案 B**：一期用现有 `AgentSpec` + `AGENT_SPECS` 能力就能覆盖用户列出的所有"路径识别 + 全局 MCP/Skills/提示词 + 项目级配置"，完全不引入新依赖；放弃的是一期同步拥有模型配置页；只有当用户明确要供应商绑定/模型可视化也支持 MiniMax 时，再启动方案 A 的二期（新增模型配置后端）。

## 5. 难点分级

### [高成本级] 模型配置写入 `config.yaml` 与 App 并发冲突

- **代价是什么**：mcode 自己写 `config.yaml` 用 `proper-lockfile`（`config.yaml.lock`）加锁、保留注释、0600 权限；Octopus 若直接读-改-写会丢用户注释、可能和 App 保存互相覆盖，且文件含明文 Key [S18][S20]。
- **量级估计与依据**：要新增一个模型配置后端（config.yaml 解析/序列化、provider map、models map、defaultModel 拼接），再改 `ModelConfigAgent` 枚举、`provider_sync.rs` 的所有 match 分支、`backup.rs` 的敏感文件清单和前端模型配置页；依据是现有 OpenCode/Pi 后端各自的代码量与三处 Agent 名单分支 [S19]。
- **触发场景**：用户一边在 MiniMax Code App 里点「保存」自定义模型，一边在 Octopus 供应商绑定页同步模型；或用户在 `config.yaml` 里写了注释/其它 provider，Octopus 整段序列化后被覆盖。

### [可绕过级] MCP 同名条目整体替换会丢 MiniMax 专有字段

- **绕法**：写 MiniMax 的 `mcp.json` 时先读取旧条目，合并保留 `enabled` / `description` / `timeout` 等未知字段（或至少保留 `enabled`），只更新 Octopus 管理的传输字段；或者在 `mcp_config.rs` 的 JSON 写入处统一做「同名条目合并」[S2][S19]。
- **绕完损失什么**：改动公共写入函数会影响所有 `JsonMcpServers` Agent，需要跑全量 MCP 单测；若只给 MiniMax 特判则多一条分支。
- **触发场景**：用户在 App 里添加并禁用了某个 MCP server（`enabled: false`），随后在 Octopus MCP 页编辑同名 server 并保存，该 server 会被意外启用。

### [可绕过级] 数据目录环境变量与多 profile 不建模

- **绕法**：只识别默认 `~/.minimax`；文档/提示里说明高级用户若设置了 `MINIMAX_DATA_DIR` / `MAVIS_DATA_DIR` / `MINIMAX_PROFILE` 需要把配置放回默认目录，或后续在 `AgentSpec` 层扩展数据根解析 [S1][S12]。
- **绕完损失什么**：高级用户使用自定义数据目录时 Octopus 看不到其 MCP/Skills/提示词/模型配置。
- **触发场景**：用户设置了 `MINIMAX_DATA_DIR=/data/mcode` 或常用 `mcode --profile work`，Octopus 仍读写 `~/.minimax`。

## 6. 实施路径

| 阶段 | 做什么 | 验收标准 | 依赖 |
|---|---|---|---|
| 1 | `agents.rs` 注册 `minimax-code`：`bin_paths` 加 `~/.minimax-code/bin/mcode`、`/usr/local/bin/mcode`、`/opt/homebrew/bin/mcode`、`/Applications/MiniMax Code.app`；`search_names: ["mcode"]`；`config_paths: ["~/.minimax"]`；MCP `Fixed(".minimax/mcp.json")` + `JsonMcpServers`；`skills_roots: ["~/.minimax/skills"]`；`prompt_file: Some("AGENTS.md")`；Windows 分支加 `push_app_candidates("MiniMax Code", "MiniMax Code.exe")` + `%USERPROFILE%\.minimax-code\mcode.cmd` + `MCODE_INSTALL_DIR` | 单测覆盖：模拟 Windows env 命中 App 与脚本安装目录；sniff 能发现本机 npm 版 `mcode`；注册表测试通过 | 无 |
| 2 | `agent_open.rs` 的 `resolve_settings_file` 增加 `minimax-code → ~/.minimax/config.yaml`；无需改 `McpPath` 方言（现有 `JsonMcpServers` 即可）；补前端 `AGENT_PROJECT_INFOS`、`agent-icons.tsx` 的 `KNOWN_AGENTS`（图标可先回退缩写）、`docs/AGENT_MCP_SKILLS_MAP.md` 新增章节 | 详情页能看到配置目录、MCP、主配置（`config.yaml`）与提示词文件并可打开；MCP 页可对 MiniMax 增删条目且其它条目保留 | 阶段 1 |
| 3 | `project_config.rs` 增加 `AGENT_SPECS` 条目（根 `AGENTS.md`、`.mcp.json`、`skills_own_dir: false`） | 项目配置 Full / Symlink 两种模式初始化后，生成的 `.mcp.json` 可被 mcode 读取（`.agents/skills` 自动被发现），单测通过 | 阶段 1 |
| 4（可选二期） | 新增 `config.yaml` 模型配置后端：`ModelConfigAgent::MinimaxCode`、`provider_sync.rs`、`backup.rs` 敏感文件清单、前端 `ModelConfigAgentId` 与页签 | 能读/写/删 `custom_provider` 条目、保留未知字段与其它 provider、0600 权限、备份包含 `config.yaml` 并标记敏感 | 明确文件锁与未知字段策略 |

**先做哪一步能最快验证可行性**：阶段 1 的 `agents.rs` 注册 + Windows 候选单测，改完直接跑 `cargo test --manifest-path src-tauri/Cargo.toml --lib agents`（或全量 lib 测试）与 `pnpm typecheck`；这一步没有新模块，能立刻验证嗅探与注册语义是否跑通。

## 7. 做不了的部分

未发现明确做不了的部分。

| 做不到的点 | 硬约束类型 | 依据原文 | 证据 |
|---|---|---|---|
| （无） | — | — | — |

## 8. 未决问题与下一步

| 疑点 | 还差什么证据 | 建议怎么查 | 是否影响现在开工 |
|---|---|---|---|
| 官方 Skills 文档页没有正文 | 官方文档级的目录声明 | 等 `code.minimax.io/docs/code/agents/skills` 补内容，或直接以官方仓库 `packages/local-runtime/src/skills/roots.ts` 为准 | 否，源码证据已足够实现默认路径 |
| Windows 公开版 App 安装目录官方未逐字声明 | 官方文档或安装器清单（安装目录/静默参数） | 在 Windows 上跑官方安装器，查看 `%LOCALAPPDATA%\Programs\MiniMax Code` 与卸载注册表项；或拆 NSIS 安装包 | 否（Windows 分支用 `push_app_candidates` 三个根兜底） |
| `CLAUDE.md` 是否被项目级读取 | 0.8.8 与 main 行为不一致，官方仓库 main 只看 `AGENTS.md`；本机 0.8.8 包有先读 `CLAUDE.md` 的逻辑 | 用 0.8.8 实测一个只有 `CLAUDE.md` 的工作区；或在源码里追踪 `readProjectInstructions` 调用链 | 否（Octopus 写 `AGENTS.md`，两种行为都能读到） |
| MCP 同名条目合并策略 | 现有代码是否接受改公共 `apply_json_object_key` 为合并语义 | 读 `mcp_config.rs` 相关单测并评估其它 `JsonMcpServers` Agent 的回归范围 | 否，但阶段 2 写 MCP 前要定 |
| 模型配置文件锁兼容 | 是否需要在 Rust 侧实现与 `proper-lockfile` 兼容的 `config.yaml.lock` | 参考 mcode 源码 `local-model-provider-write.ts` / `config-state-lock.ts`，并在二期设计时决定「抢锁 vs 原子写 + 冲突重试」 | 否，属于二期 |
| 项目 hooks 路径（`hooks.json`） | 官方源码/文档未确认路径，仅 issue #637 提到 | 查 0.8.8 源码或等官方文档 | 否，不在本次要求范围 |

## 9. 本次调研的局限

- 本机只装了 CLI npm 版 0.8.8，未安装 Desktop App，App 安装路径依赖官方文档、官方 cask 与 issue 日志，未实机核对。
- 官方仓库 `main` 的 README 标注 0.8.5，本机 npm 包是 0.8.8；源码可能有小版本差异，关键路径已用本机包编译代码交叉核对（数据目录、`AGENTS.md`、`skills`、`config.yaml` 字段、`mcp.json`）。
- `Skills` 官方文档缺正文，Skills 结论全部为源码级证据；`CLAUDE.md` 行为存在 main 与 0.8.8 包的差异，已如实记录。
- 结论基于 2026-12-15 的官网文档与仓库 main；MiniMax Code 迭代快（npm 包 2026-08 创建、2026-12 已到 0.8.8），升级后需重查路径与格式。
