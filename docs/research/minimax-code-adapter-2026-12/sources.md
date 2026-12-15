# 证据台账

> 抓取日期：2026-12-15。所有链接为内容真实所在的原始地址，引用前已逐条核对可达性与内容一致性。

## 汇总

| 编号 | 类型 | 可信度 | 标题 | 版本/页面日期 | 支撑结论 |
|---|---|---|---|---|---|
| S1 | 官方文档 | T2 | Configuration and models（MiniMax Code CLI） | 无显式日期；2026-12-15 抓取 | Q2、Q3、Q6、Q7 |
| S2 | 官方文档 | T2 | MCP Servers | 无显式日期；2026-12-15 抓取 | Q5、难点 2 |
| S3 | 官方文档 | T2 | Configure BYOK Models with an Agent | Updated September 16, 2026 | Q6、方案 A/B |
| S4 | 官方文档 | T2 | FAQ（MiniMax Code desktop） | 无显式日期；2026-12-15 抓取 | Q2 |
| S5 | 官方源码 | T2 | global-instructions.ts | main 分支；2026-12-15 抓取 | Q3 |
| S6 | 官方源码 | T2 | project/instructions.ts | main 分支；2026-12-15 抓取 | Q3、Q7 |
| S7 | 官方源码 | T2 | skills/roots.ts | main 分支；2026-12-15 抓取 | Q4、Q7 |
| S8 | 官方源码 | T2 | agent-modules/skills/src/registry.ts | main 分支；2026-12-15 抓取 | Q4 |
| S9 | 官方源码 | T2 | config/src/skills-config.ts | main 分支；2026-12-15 抓取 | Q4 |
| S10 | 官方源码文档 | T2 | local-runtime-v2/docs/project-mcp.md | main 分支；2026-12-15 抓取 | Q7 |
| S11 | 官方源码文档 | T2 | docs/tui-capabilities.md | main 分支；2026-12-15 抓取 | Q4、Q7 |
| S12 | 官方仓库文档/源码 | T2 | README.md、docs/installation.md、packages/config/src/data-dir.ts | main 分支（README 标 v0.8.5）；2026-12-15 抓取 | Q1、Q2、Q6 |
| S13 | 官方安装脚本（实测抓取） | T1 | install.sh | 2026-12-15 curl 原文 | Q1 |
| S14 | 官方安装脚本（实测抓取） | T1 | install.ps1 | 2026-12-15 curl 原文 | Q1 |
| S15 | 官方文档 + 官方 cask | T2 | Download and Install、homebrew-tap Casks/minimax-code.rb | cask version 3.1.0；2026-12-15 抓取 | Q1 |
| S16 | 官方 issue（带日志） | T4 | issue #562：Windows Desktop 自动更新失败 | 2026-10-30；3.1.4/3.1.7 | Q1 |
| S17 | 实测（本机） | T1 | npm `@minimax-ai/code@0.8.8` 本机安装 | 2026-12-15 | Q1、Q2、Q3、Q4、Q7 |
| S18 | 官方源码 | T2 | local-model-provider-write.ts、private-config-file.ts、config-state-lock.ts | main 分支；2026-12-15 抓取 | Q6、难点 1 |
| S19 | 本项目代码 | T1 | agents.rs / mcp_config.rs / project_config.rs / agent_model_config.rs 等 | 当前工作区 2026-12-15 | 现状基线、方案、难点 |
| S20 | 官方仓库文档 | T2 | docs/examples.md + README.md 的 provider 段落 | main 分支；2026-12-15 抓取 | Q5、Q6 |
| S21 | npm 官方文档 | T2 | folders（npm global bin 位置） | 2026-12-15 抓取 | Q1 |
| S22 | 官方源码 | T2 | local-runtime-v2 MCP runtime 文件 | main 分支；2026-12-15 抓取 | Q5 |

## 逐条详情

### [S1] Configuration and models（MiniMax Code CLI）
- **类型**:官方文档
- **可信度**:T2
- **地址**:https://code.minimax.io/docs/cli/configuration
- **版本/页面日期**:页面无显式日期；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q2 数据目录、Q3 项目规则、Q6 config.yaml、Q7
- **关键原文**:
  > The default data root is `~/.minimax`. It stores configuration, sessions, logs, plugins, skills, and other runtime data. Choose another directory with:
  >
  > ```bash
  > export MINIMAX_DATA_DIR=/path/to/mcode-data
  > ```
  >
  > `MAVIS_DATA_DIR` is a compatibility fallback; `MINIMAX_DATA_DIR` wins when both are set. The configuration file is:
  >
  > ```text
  > <data-dir>/config.yaml
  > ```
  >
  > | Runtime config | `<data-dir>/config.yaml` | Stores default model, permission mode, and MiniMax source |
  >
  > | Project rules | `AGENTS.md` in the workspace | Describes project conventions and validation |
  >
  > `/skills` opens an interactive Skills manager (optionally filtered by keyword) where you can enable or disable built-in and local user/workspace standalone skills with `Space` / `Enter` and refresh with `Ctrl+R`. Toggling updates `/` slash-command completions immediately, shares persisted disable state with Desktop when using the same data directory...
- **备注**:官方 CLI 文档，明确数据目录、配置文件与项目规则。

### [S2] MCP Servers（官方文档）
- **类型**:官方文档
- **可信度**:T2
- **地址**:https://code.minimax.io/docs/code/agents/mcp
- **版本/页面日期**:无显式日期；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q5 全局 MCP 路径与字段、难点 2
- **关键原文**:
  > MCP configuration is stored locally on the current device. For manual editing, the common location is `mcp.json` under the MiniMax Code local data directory, for example `~/.minimax/mcp.json`.
  >
  > Local MCP configuration supports:
  >
  > | `stdio` | Local commands, Node/Python scripts, or MCP Servers launched with `npx` | `command`, `args`, `env` |
  > | `http` | Standard remote HTTP MCP services | `url`, `headers` |
  > | `streamable-http` | Remote MCP services that support Streamable HTTP | `url`, `headers` |
  > | `sse` | Remote MCP services that use SSE | `url`, `headers` |
  >
  > Common fields include:
  >
  > * `type`: Transport type.
  > * `enabled`: Whether the server is available to MiniMax Code.
  > * `description`: Human-readable description shown in the server list.
  > * `timeout`: Connection or call timeout in milliseconds.
  >
  > ```json
  > {
  >   "mcpServers": {
  >     "playwright": {
  >       "type": "stdio",
  >       "command": "npx",
  >       "args": ["-y", "@playwright/mcp", "--browser", "chromium"],
  >       "enabled": true,
  >       "description": "Playwright browser automation"
  >     }
  >   }
  > }
  > ```

### [S3] Configure BYOK Models with an Agent（官方文档）
- **类型**:官方文档
- **可信度**:T2
- **地址**:https://agent.minimax.io/docs/code/account/byok-agent-setup.md
- **版本/页面日期**:Updated September 16, 2026
- **抓取日期**:2026-12-15
- **支撑结论**:Q6 模型配置路径/结构/可代写约束、方案 A/B
- **关键原文**:
  > The file is `<dataDir>/config.yaml` on macOS and `<dataDir>\config.yaml` on Windows.
  >
  > Read and back up the existing file before editing it. Change only the intended provider and preserve other fields, providers, and models. Avoid saving settings in the app at the same time, and do not replace the entire file with the example below.
  >
  > Put custom providers under `custom_provider`. Do not put them in the managed `provider` tree or the dedicated `minimax_api` configuration.
  >
  > * Use the exact casing `options.baseURL` and put the key in `options.apiKey`.
  > * `models` is a map keyed by exact model IDs, not an array. Preserve any `/` characters within the model ID.
  > * `limit.context` and `limit.output` are positive integer token counts, not strings such as `128K` or `1M`.
  > * Do not assume `${API_KEY}` expands automatically: `apiKey` must contain the actual key.
  >
  > ```yaml
  > custom_provider:
  >   my-gateway:
  >     name: "My Gateway"
  >     kind: custom
  >     enabled: true
  >     api: openai-completions
  >     options:
  >       baseURL: "https://example.invalid/v1"
  >       apiKey: "REPLACE_WITH_REAL_API_KEY"
  >     models:
  >       "REPLACE_WITH_EXACT_MODEL_ID":
  >         name: "My Model"
  >         enabled: true
  >         limit:
  >           context: 32000
  >           output: 2048
  >         modalities:
  >           input: [text]
  >           output: [text]
  > ```
  >
  > Choose a unique provider key such as `my-gateway`. ... Avoid reserved keys: `minimax`, `minimax_api`, `openai-codex`, `provider`, and `custom_provider`.
- **备注**:官方专门教「让 agent 改配置」的文档，因此代写被官方允许，但要求合并修改、保留其它字段。页面列出三种 API 格式（anthropic-messages / openai-completions / openai-responses），与 CLI 配置页多出的 `google-generative-ai` 存在小差异。

### [S4] FAQ（MiniMax Code desktop）
- **类型**:官方文档
- **可信度**:T2
- **地址**:https://code.minimax.io/docs/code/help/faq
- **版本/页面日期**:无显式日期；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q2 数据目录、CLI 与 Desktop 共用
- **关键原文**:
  > Reset sign-in clears the sign-in info saved on this computer and starts sign-in again. Your sessions, projects, and other local data are kept, but MiniMax Code CLI (`mcode`) will also need to sign in again. ...
  >
  > The sign-in files are in the `auth` folder of the data directory. By default this is `~/.minimax/auth` on macOS and `%USERPROFILE%\.minimax\auth` on Windows. If you set a custom data directory on Windows, look there instead.
  >
  > Can I customize the data directory on Windows? Yes. MiniMax Code for Windows supports a custom data directory...
- **备注**:官方 FAQ 明确 Windows 默认数据目录 `%USERPROFILE%\.minimax`、auth 位于 `~/.minimax/auth`，且 CLI 与 Desktop 共用。

### [S5] packages/local-runtime-v2/src/service/turn-system/persistence/global-instructions.ts
- **类型**:官方源码
- **可信度**:T2
- **地址**:https://github.com/MiniMax-AI/minimax-code/blob/main/packages/local-runtime-v2/src/service/turn-system/persistence/global-instructions.ts
- **版本/页面日期**:main 分支；2026-12-15 抓取（本机 0.8.8 编译包交叉核对，见 S17）
- **抓取日期**:2026-12-15
- **支撑结论**:Q3 全局提示词路径
- **关键原文**:
  > `/** Turn-owned access to the profile-wide AGENTS.md file. */`
  > `export class GlobalInstructions { ... constructor(private readonly dataDir: string) { this.filePath = resolve(dataDir, 'AGENTS.md'); } ... }`
  > `export const GLOBAL_INSTRUCTIONS_MAX_BYTES = 32 * 1024;`
  > `if ((await stat(this.filePath)).size > GLOBAL_INSTRUCTIONS_MAX_BYTES) return undefined;`

### [S6] packages/local-runtime/src/project/instructions.ts
- **类型**:官方源码
- **可信度**:T2
- **地址**:https://github.com/MiniMax-AI/minimax-code/blob/main/packages/local-runtime/src/project/instructions.ts
- **版本/页面日期**:main 分支；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q3、Q7 项目级提示词
- **关键原文**:
  > `export const PROJECT_INSTRUCTIONS_MAX_BYTES = 32 * 1024;`
  > `const PROJECT_INSTRUCTIONS_FILENAME = 'AGENTS.md';`
  > `/** Detect the workspace's AGENTS.md instructions file. */`
  > `export function detectProjectInstructions(workspaceDir: string): string | undefined { const agentsPath = path.join(workspaceDir, PROJECT_INSTRUCTIONS_FILENAME); ... }`
- **备注**:main 分支此文件只认 `AGENTS.md`；本机 0.8.8 编译包另有先读 `CLAUDE.md` 再读 `AGENTS.md` 的兼容逻辑（见 S17），两边都覆盖 `AGENTS.md`。

### [S7] packages/local-runtime/src/skills/roots.ts
- **类型**:官方源码
- **可信度**:T2
- **地址**:https://github.com/MiniMax-AI/minimax-code/blob/main/packages/local-runtime/src/skills/roots.ts
- **版本/页面日期**:main 分支；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q4 全局 Skills 路径与兼容源、Q7 项目 Skills
- **关键原文**:
  > `{ id: 'user-global', kind: 'global', rootPath: join(config.dataDir, 'skills') },`
  >
  > `rootPath: join(config.dataDir, 'agents', sourceAgent, 'skills'),`
  >
  > `externalSkillRoot('workspace-minimax', join(rootPath, '.minimax', 'skills'), 'workspace', skillsConfig, nearestPriorityBonus),`
  > `externalSkillRoot('workspace-cc', join(rootPath, '.claude', 'skills'), 'workspace', skillsConfig, nearestPriorityBonus),`
  > `externalSkillRoot('workspace-agents', join(rootPath, '.agents', 'skills'), 'workspace', skillsConfig, nearestPriorityBonus),`
  >
  > `externalSkillRoot('user-cc', join(homedir(), '.claude', 'skills'), 'user', skillsConfig),`
  > `externalSkillRoot('user-codex', join(homedir(), '.codex', 'skills'), 'user', skillsConfig),`
  > `externalSkillRoot('user-agents', join(homedir(), '.agents', 'skills'), 'user', skillsConfig),`
- **备注**:官方 Skills 文档页抓取无正文（只有标题），此源码为路径结论的直接依据。

### [S8] packages/agent-modules/skills/src/registry.ts
- **类型**:官方源码
- **可信度**:T2
- **地址**:https://github.com/MiniMax-AI/minimax-code/blob/main/packages/agent-modules/skills/src/registry.ts
- **版本/页面日期**:main 分支；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q4 技能目录结构与优先级
- **关键原文**:
  > `* MCode's own global skills directory (`<dataDir>/skills`, kind `global`) must win over every externally-discovered user directory (`kind `user` ...`
  >
  > `const skillFile = path.join(contentDir, 'SKILL.md');`
  >
  > `const name = stringValue(frontmatter.name) ?? path.basename(path.dirname(fileLocation));`
- **备注**:每个根只读一层直接子目录，**不递归**；目录软链允许，`SKILL.md` 软链被拒绝（warning `skill_symlink_rejected`）。第三方 issue #498（2026-10-16，open）抱怨嵌套技能目录不被发现，与源码一致。

### [S9] packages/config/src/skills-config.ts
- **类型**:官方源码
- **可信度**:T2
- **地址**:https://github.com/MiniMax-AI/minimax-code/blob/main/packages/config/src/skills-config.ts
- **版本/页面日期**:main 分支；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q4 兼容源默认开启与优先级
- **关键原文**:
  > `const DEFAULT_SKILLS_CONFIG = { external: { enabled: true, walkUp: true, duplicateWarn: true, sources: { 'workspace-minimax': { enabled: true, priority: 65 }, 'workspace-cc': { enabled: true, priority: 60 }, 'workspace-agents': { enabled: true, priority: 55 }, 'user-cc': { enabled: true, priority: 40 }, 'user-codex': { enabled: true, priority: 35 }, 'user-agents': { enabled: true, priority: 30 } } }, freezeCatalog: true };`
  >
  > `/** Walk parent dirs up to the nearest `.git/` collecting `.claude/.agents`. */`
- **备注**:（原文逐字摘录，长行保留原样）

### [S10] packages/local-runtime-v2/docs/project-mcp.md
- **类型**:官方源码文档
- **可信度**:T2
- **地址**:https://github.com/MiniMax-AI/minimax-code/blob/main/packages/local-runtime-v2/docs/project-mcp.md
- **版本/页面日期**:main 分支；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q7 项目级 MCP 路径、格式与合并规则
- **关键原文**:
  > 本地 Runtime 按当前 session 的主工作目录读取 `.mcp.json`，Desktop、MCode 交互式 TUI、`mcode exec`、`mcode acp` 和使用同一 Runtime 的 CLI 共用这一能力。无需导入，也不设置 MCP 专属批准或配置摘要授权。
  >
  > 只读取主工作目录的 `.mcp.json`，不向上搜索、不扫描 `/add-dir`。...
  > 支持 stdio、`http`、`streamable-http`、`sse`；不支持的 transport 显示错误。
  > `command`、`args`、`env`、`url`、`headers` 支持 `${VAR}`、`${VAR:-default}`。
  > 文件始终只读，不会导入或写回 profile 的 `mcp.json`，不持久化项目配置授权。
  > 普通配置同名按 **ACP session > project > profile** 整条替换，不跨来源拼接 URL、command、env 或 headers。

### [S11] docs/tui-capabilities.md
- **类型**:官方源码文档
- **可信度**:T2
- **地址**:https://github.com/MiniMax-AI/minimax-code/blob/main/docs/tui-capabilities.md
- **版本/页面日期**:main 分支（文档自述能力目标 TUI 0.7.2）；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q4、Q7 工作区技能目录软链支持
- **关键原文**:
  > ## Skill directory links
  >
  > Workspace `.agents/skills`, `.claude/skills`, and `.minimax/skills` support directory symlinks, both for the entire skill root and for individual skill directories. Targets may live outside the workspace. Existing external-source enable settings and duplicate-name priority still apply. Linked directories are watched for `SKILL.md` creation and edits; broken links are skipped. `SKILL.md` itself must remain a regular file.

### [S12] 官方仓库 README / docs/installation.md / config data-dir.ts
- **类型**:官方仓库文档/源码
- **可信度**:T2
- **地址**:
  - https://github.com/MiniMax-AI/minimax-code/blob/main/README.md
  - https://github.com/MiniMax-AI/minimax-code/blob/main/docs/installation.md
  - https://github.com/MiniMax-AI/minimax-code/blob/main/packages/config/src/data-dir.ts
- **版本/页面日期**:main 分支（README 标 "MiniMax Code (`mcode`, v0.8.5)"）；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q1 CLI 安装目录、Q2 profile/覆盖、Q6 custom_provider
- **关键原文**:
  > The scripts install into `~/.minimax-code` on macOS / Linux / WSL and `%USERPROFILE%\.minimax-code` on Windows. The launchers are `bin/mcode` and `bin/mcode-tools` on POSIX, or `mcode.cmd` / `mcode.ps1` and `mcode-tools.cmd` / `mcode-tools.ps1` on Windows. Set `MCODE_INSTALL_DIR` before installation to choose a different location. ...
  >
  > The Windows installer updates user Path rather than your PowerShell profile; `MCODE_NO_MODIFY_PATH` skips that persistent update.
  >
  > Every surface drives the same local runtime and persisted session store (`~/.minimax` by default, or `~/.minimax-<name>` with `--profile <name>` / `MINIMAX_PROFILE`).
  >
  > Providers added this way are stored under `custom_provider` in the active profile's `config.yaml` (including optional multi-key rotation via `options.apiKeys`), while `minimax_api` stays reserved for the official MiniMax API.
  >
  > Both accept a non-empty `MINIMAX_DATA_DIR`, falling back to a non-empty `MAVIS_DATA_DIR`, before the default. ... It does not set either data-directory override. Installation files and user data are separate concerns, even when their directories have the same name. Earlier source builds used `~/.minimax-code` for user data. The new default does not move or merge that data.
  >
  > A selected profile uses `~/.minimax-<profile>`. The source default is defined in `data-dir.ts`.
- **备注**:README main 标 v0.8.5，本机 npm 是 0.8.8；路径与字段在两处一致（本机包已核对，见 S17）。

### [S13] 实测：官方 install.sh 原文
- **类型**:实测
- **可信度**:T1
- **环境**:macOS 15（darwin），curl 抓取官方脚本
- **命令**:
  ```
  curl -fsSL --max-time 25 https://filecdn.minimax.chat/public/install.sh -o /tmp/mcode-install.sh
  grep -n "MCODE_INSTALL_DIR\|minimax-code\|bin/mcode\|install.json" /tmp/mcode-install.sh
  ```
- **输出（关键片段，已截断）**:
  ```
  91:MCODE_INSTALL_DIR="${MCODE_INSTALL_DIR:-$HOME/.minimax-code}"
  191:  MCODE_INSTALL_DIR         User install directory (default: ~/.minimax-code).
  857:  local launcher="$MCODE_INSTALL_DIR/bin/mcode" native_binding actual_version installed_node
  869:  local mcode_bin="$MCODE_INSTALL_DIR/bin/mcode" mcode_tools_bin="$MCODE_INSTALL_DIR/bin/mcode-tools"
  1093:      ["mcode", manifest.bin?.mcode, ".mcode-launcher"],
  1092:      ["mcode-tools", manifest.bin?.["mcode-tools"], ".mcode-tools-launcher"],
  ```
- **支撑结论**:Q1 macOS/Linux CLI 安装落盘位置
- **说明**:证明默认安装根 `~/.minimax-code`、启动器 `bin/mcode` 与 `bin/mcode-tools`、`MCODE_INSTALL_DIR` 可覆盖。脚本会修改 shell rc 的 PATH（已看到 `install_bin` 写入逻辑），但本次未逐行摘录全部 PATH 逻辑。

### [S14] 实测：官方 install.ps1 原文
- **类型**:实测
- **可信度**:T1
- **环境**:macOS 上用 curl 抓取 Windows PowerShell 脚本原文；未在 Windows 上执行
- **命令**:
  ```
  curl -fsSL --max-time 25 https://filecdn.minimax.chat/public/install.ps1 -o /tmp/mcode-install.ps1
  grep -n "InstallDir\|mcode.cmd\|mcode.ps1" /tmp/mcode-install.ps1
  ```
- **输出（关键片段，已截断）**:
  ```
  38:$InstallDir = if ($env:MCODE_INSTALL_DIR) { $env:MCODE_INSTALL_DIR } else { Join-Path $env:USERPROFILE '.minimax-code' }
  798:  $mcodeCmd = Join-Path $InstallDir 'mcode.cmd'
  799:  $mcodePowerShell = Join-Path $InstallDir 'mcode.ps1'
  ```
- **支撑结论**:Q1 Windows CLI 安装落盘位置、Windows 候选路径
- **说明**:证明 Windows 默认安装根 `%USERPROFILE%\.minimax-code`，启动器在根目录（`mcode.cmd` / `mcode.ps1`），不在 `bin\` 下。未执行脚本，未验证静默安装参数。

### [S15] 官方文档 Download and Install + 官方 Homebrew cask
- **类型**:官方文档 / 官方仓库文件
- **可信度**:T2
- **地址**:
  - https://code.minimax.io/docs/code/get-started/download
  - https://github.com/MiniMax-AI/homebrew-tap/blob/main/Casks/minimax-code.rb
- **版本/页面日期**:cask version 3.1.0；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q1 macOS App 路径与名称
- **关键原文**:
  > On macOS, open the .dmg and drag the app into Applications. On Windows, run the installer and follow the prompts.
  >
  > ```ruby
  > arch arm: "-arm64", intel: ""
  > version "3.1.0"
  > url "#{release_base}/MiniMax%20Code-#{version}#{arch}.dmg",
  > name "MiniMax Code"
  > desc "AI agent desktop application"
  > app "MiniMax Code.app"
  > zap trash: [
  >   "~/.minimax",
  >   "~/Library/Application Support/MiniMax Agent",
  >   "~/Library/Application Support/MiniMax",
  >   ...
  > ]
  > ```
- **备注**:cask 注释说明 userData 目录名与 bundle id 沿用旧值（国内 MiniMax / com.minimax.agent.cn，海外 MiniMax Agent / com.minimax.agent）；`zap` 列表含 `~/.minimax` 再次印证数据根。

### [S16] issue #562：Windows Desktop 安装目录与 exe 名
- **类型**:官方 issue（带日志的社区复现）
- **可信度**:T4
- **地址**:https://github.com/MiniMax-AI/minimax-code/issues/562
- **版本/页面日期**:2026-10-30；Desktop 3.1.4.185 / 3.1.7.194，Windows 11 x64
- **抓取日期**:2026-12-15
- **支撑结论**:Q1 Windows Desktop App 安装路径、exe 名
- **关键原文**:
  > 1. Install MiniMax Code Desktop 3.1.4 for Windows (per-user install into `%LOCALAPPDATA%\Programs\MiniMax Code`).
  > ...
  > 4. ... `%LOCALAPPDATA%\MiniMax\installer-logs\nsis-com.minimax.agent-3.1.7-<pid>.log` records:
  > ...
  > `taskkill /F /T /IM "MiniMax Code.exe"`
  > ...
  > User data lives in `%USERPROFILE%\.minimax` and `%APPDATA%\MiniMax Agent`
- **备注**:官方文档只给了内部版示例 `%LOCALAPPDATA%\Programs\MiniMax Internal Code`；公开版路径由该 issue 日志给出。`%APPDATA%\MiniMax Agent` 是 Electron 自身的目录（日志等），不是本次要写的配置根。

### [S17] 实测：本机 npm `@minimax-ai/code@0.8.8`
- **类型**:实测
- **可信度**:T1
- **环境**:macOS（darwin），Node v22.22.1，npm 全局安装的 `@minimax-ai/code@0.8.8`，路径 `~/.nvm/versions/node/v22.22.1/lib/node_modules/@minimax-ai/code`
- **命令**:
  ```
  mcode --version
  mcode --help
  cat ~/.nvm/versions/node/v22.22.1/lib/node_modules/@minimax-ai/code/package.json
  python3 - <<'EOF'  # 在 chunks/*.js 里检索数据目录/技能/提示词相关常量
  ...
  EOF
  ```
- **输出（关键片段，已截断）**:
  ```
  0.8.8
  --
  Usage: mcode [options] [command] [prompt]
  Options:
    --profile <name>       account and config profile
                           (~/.minimax-<name>, or "default" for ~/.minimax)
  Commands:
    init, exec, acp, app-server, login, logout, update, app, provider, plugin, mcp
  
  package.json:
  "name": "@minimax-ai/code", "version": "0.8.8",
  "bin": { "mcode": "./cli.js", "mcode-tools": "./mcode-tools.js" }
  
  chunks/chunk-CMKCBXSL.js:
    MINIMAX_DATA_DIR / MAVIS_DATA_DIR / MINIMAX_PROFILE 读取逻辑
  chunks/chunk-4P2DW7MH.js:
    join(t,"skills"), builtinSkillsDir: join(t,".builtin-skills"), pluginsDir: join(t,"plugins")
  chunks/chunk-4MUSMSAM.js:
    rootPath: YO(e.dataDir,"skills")  // user-global
    YO(e.dataDir,"agents",a,"skills") // agent-user
    .minimax/skills / .claude/skills / .agents/skills（workspace）
    .claude/skills / .codex/skills / .agents/skills（user 兼容源）
    Lre(e.dataDir,"AGENTS.md")  // 全局提示词
    var UNl="CLAUDE.md"; qfi 按 [CLAUDE.md, AGENTS.md] 顺序取先找到的非空文件
  ```
- **支撑结论**:Q1 npm 安装、Q2 数据目录/profile、Q3 全局提示词、Q4 Skills、Q7 根提示词兼容逻辑
- **说明**:证明本机 0.8.8 的 `bin` 名、profile 语法、数据目录常量、全局技能/提示词/工作区技能路径与 GitHub main 源码一致；证明 0.8.8 编译包存在 `CLAUDE.md` → `AGENTS.md` 的兼容读取。未运行 TUI 或写入任何配置，未读取 `config.yaml`/auth 内容（本机不存在 `~/.minimax` 目录）。

### [S18] 官方源码：config.yaml 写入锁与权限
- **类型**:官方源码
- **可信度**:T2
- **地址**:
  - https://github.com/MiniMax-AI/minimax-code/blob/main/packages/config/src/local-model-provider-write.ts
  - https://github.com/MiniMax-AI/minimax-code/blob/main/packages/config/src/private-config-file.ts
  - https://github.com/MiniMax-AI/minimax-code/blob/main/packages/config/src/config-state-lock.ts
- **版本/页面日期**:main 分支；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q6、难点 1
- **关键原文**:
  > `export const PRIVATE_CONFIG_FILE_MODE = 0o600;`
  >
  > `/** Remove non-owner access without changing an owner's read-only policy. */`
  > `export function restrictConfigFileSync(filePath: string): void { ... }`
  >
  > `await fs.promises.writeFile(configPath, '', { flag: 'a', mode: LOCAL_CONFIG_FILE_MODE });`
  > `await fs.promises.chmod(configPath, LOCAL_CONFIG_FILE_MODE);`
  > `release = await lockfile.lock(configPath, { stale: 10_000, retries: { retries: 20, factor: 1, minTimeout: 5, maxTimeout: 25 } });`
  >
  > `await atomicWriteFile(configPath, serializeConfigPreservingComments(readFileSync(configPath, 'utf-8'), previousRaw, previous), beforeCommit);`
- **备注**:`lockfile` 来自 `proper-lockfile`，默认在目标文件旁创建 `.lock`。证明 mcode 自己写 config.yaml 时会加锁、保留注释并以 0600 落盘；外部写入应兼容这些不变量。

### [S19] 本项目代码基线
- **类型**:本项目代码
- **可信度**:T1
- **地址**（当前工作区状态，2026-12-15）:
  - `/Users/senfeng.zhou/github/Octopus/src-tauri/src/agents.rs:9`（`McpDialect`）、`:24`（`McpPath`）、`:47`（`AgentSpec`）、`:131`（`push_app_candidates`）、`:149`（`windows_bin_candidates_with_env`）、`:207`（`AGENTS` 静态表）
  - `/Users/senfeng.zhou/github/Octopus/src-tauri/src/mcp_config.rs:400`（`parse_entry_value`）、`:1036`（`ui_to_mcp_servers_entry`）、`:1254`（`apply_json_object_key`）
  - `/Users/senfeng.zhou/github/Octopus/src-tauri/src/project_config.rs:87`（`AGENT_SPECS`）
  - `/Users/senfeng.zhou/github/Octopus/src-tauri/src/agent_model_config.rs:11`（`ModelConfigAgent`）
  - `/Users/senfeng.zhou/github/Octopus/src-tauri/src/agent_open.rs:105`（`resolve_settings_file`）
  - `/Users/senfeng.zhou/github/Octopus/src-tauri/src/pi_model_config.rs:85`（`family_paths`）
  - `/Users/senfeng.zhou/github/Octopus/src-tauri/src/backup.rs:604`、`:645`、`:701-760`、`:2037-2055`（模型配置 Agent 的备份/敏感标记分支）
  - `/Users/senfeng.zhou/github/Octopus/src-tauri/src/sniff.rs:230`（`sniff_agents` 遍历注册表）
  - `/Users/senfeng.zhou/github/Octopus/src/components/pages/project-config/types.ts:60`（`AGENT_PROJECT_INFOS`）
  - `/Users/senfeng.zhou/github/Octopus/src/components/agent-icons.tsx:14`（`KNOWN_AGENTS`）
  - `/Users/senfeng.zhou/github/Octopus/docs/AGENT_MCP_SKILLS_MAP.md:427`（OmO 章节，新增 Agent 的写作模板）
- **支撑结论**:现状基线、Q1–Q7 的落地映射、方案对比、难点 1/2/3
- **关键原文（示意）**:
  > `McpDialect::JsonMcpServers`（Claude Desktop / WorkBuddy / Pi / Oh-My-Pi / OmO: 顶层 `mcpServers`）
  >
  > `fn ui_to_mcp_servers_entry(draft: &McpDraft) -> Value { ... "stdio" => { entry.insert("type", json!("stdio")); ... } "http" | "sse" => { entry.insert("type", json!(draft.transport)); entry.insert("url", ...); } }`
  >
  > `fn apply_json_object_key(...) { ... let map = map_mut(&mut doc, root_key)?; map.insert(title.to_string(), entry); write_json_value(path, &doc)?; }`
  >
  > `ModelConfigAgent { Opencode, Pi, OhMyPi, Omo }`
- **备注**:行号对应当前工作区文件，可能随未提交改动漂移。

### [S20] 官方仓库 docs/examples.md + README provider 段落
- **类型**:官方仓库文档
- **可信度**:T2
- **地址**:
  - https://github.com/MiniMax-AI/minimax-code/blob/main/docs/examples.md
  - https://github.com/MiniMax-AI/minimax-code/blob/main/README.md
- **版本/页面日期**:main 分支；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q5 项目 `.mcp.json` 例子、Q6 custom_provider 与明文权限
- **关键原文**:
  > `--api-key-env` reads the current environment variable value and stores that value in the active profile's `config.yaml`; it does not save an environment-variable reference. The file still contains plaintext credentials. On POSIX systems, config writes and temporary copies use `0600`.
  >
  > Providers created by `mcode provider add` are stored under `custom_provider` in the active profile's `config.yaml`. That tree is the supported home for any endpoint other than the official MiniMax API; `minimax_api` is reserved for the official endpoint and keeps its fixed authentication scheme.
  >
  > Create `.mcp.json` in the workspace root you will launch MCode from:
  > ...
  > Only the session's main workspace directory is checked for `.mcp.json`
  >
  > ## MCP authorization (OAuth)
  > Remote MCP servers (`streamable-http` / `sse`) from the user `mcp.json`, the project `.mcp.json`, and local (custom) Plugins support standard MCP OAuth ...
- **备注**:`docs/examples.md:254` 是项目 `.mcp.json` 段落；`docs/examples.md:76` 是明文凭证/0600 段落。

### [S21] npm 官方文档：folders（全局 bin 位置）
- **类型**:官方文档
- **可信度**:T2
- **地址**:https://docs.npmjs.com/cli/v11/configuring-npm/folders
- **版本/页面日期**:无显式日期；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q1 npm 全局安装路径
- **关键原文**:
  > When in global mode, executables are linked into `{prefix}/bin` on Unix, or directly into `{prefix}` on Windows.
  >
  > prefix ... On Windows, it's `%AppData%\npm`.
- **备注**:Windows npm shim（`.cmd`/`.ps1`）是 npm cmd-shim 通用产物，未在 Windows 实机核对。

### [S22] 官方源码：local-runtime-v2 MCP runtime
- **类型**:官方源码
- **可信度**:T2
- **地址**:
  - https://github.com/MiniMax-AI/minimax-code/blob/main/packages/local-runtime-v2/src/service/mcp/runtime/local-mcp.service.ts
  - https://github.com/MiniMax-AI/minimax-code/blob/main/packages/local-runtime-v2/src/service/mcp/runtime/config-file.ts
  - https://github.com/MiniMax-AI/minimax-code/blob/main/packages/local-runtime-v2/src/service/mcp/runtime/configuration.repository.ts
  - https://github.com/MiniMax-AI/minimax-code/blob/main/packages/local-runtime-v2/src/service/mcp/runtime/settings-config.ts
- **版本/页面日期**:main 分支；2026-12-15 抓取
- **抓取日期**:2026-12-15
- **支撑结论**:Q5 用户 mcp.json 路径、字段与写入语义
- **关键原文**:
  > `private filePath(): string { return join(this.dataDir(), 'mcp.json'); }`
  >
  > `[join(dataDir, 'mcp.json'), join(dataDir, 'mcp', 'mcp.json')].map(readMcpServerNamesFile)`
  >
  > `export interface LocalMcpFile extends Record<string, unknown> { mcpServers: Record<string, LocalMcpServerConfig>; }`
  >
  > `const { auth, ...rest } = config;`
  >
  > `assertOptionalBoolean(config, 'enabled');` ... `assertOptionalStoredTransport(config['type']);`
- **备注**:`config.yaml` 没有用户级 MCP server 列表，只有 `mcp.*` / `mcpToolSearch.*`；`<dataDir>/mcp/mcp.json` 仅用于名字检测。`configuration.repository.ts` 写入用临时文件 + sync + rename、0600（本机 README 也提到）。

---

### 未采用证据

- CC Switch 3.20.4 changelog（https://ccswitch.io/en/changelog/3.20.4）：搜索摘要称已用「additive custom_provider + 尊重 config lock + MCP 双向同步 `~/.minimax/mcp.json` + Skills 部署到 `~/.minimax/skills`」支持 MiniMax Code，但页面抓取失败，未取得原文，不作为判定依据；与官方文档/源码结论一致，仅作旁证线索。
- 第三方「MiniMax Code 源码解读」站点（daiw.org / 道雾轩）与指南站：仅用于定位源码文件，正文结论一律回到官方仓库/SDK 实测核对。
- misakanet.org 的 `mcode` 集成页：声称「does not take a user-level MCP config」，与官方文档 S2 和源码 S22 冲突，未采用。
- issue #498（嵌套 SKILL.md 不递归）与 issue #637（hooks 路径）：作为未决线索记录，未进入正文判定（#498 与 S8 源码一致，已写入 S8 备注）。
