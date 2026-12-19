# claude-env-plugins 调研报告

> 调研日期：2026-12-19 ｜ 深度：deep ｜ 调研范围：Claude Code 插件落盘结构、自定义环境（`CLAUDE_CONFIG_DIR`）隔离性、跨目录复制可行性、`claude plugin` CLI 非交互安装、Octopus 现有代码可复用封装

## 1. 需求与边界

在 Octopus 的「Claude 环境」页面（含自定义环境）显示该环境已安装的 Claude Code 插件列表与数量；并增加「从主环境同步已安装插件到自定义环境」的功能——如果不能靠直接复制插件目录实现，就改为调用命令把插件装到自定义环境。

**本次调研回答**：

- `~/.claude/plugins` 下各文件/目录的作用与字段级格式，哪些字段决定「已安装」与「数量」
- 自定义环境下插件目录是否独立、`installed_plugins.json` 是否随之隔离
- 插件内容是否含绝对路径/机器相关状态，跨目录复制是否可行、有什么坑
- `claude plugin` 有哪些子命令、能否用 `CLAUDE_CONFIG_DIR=<dir> claude plugin install <plugin>@<marketplace>` 装到自定义环境、能否非交互、最低版本
- 本机 claude 版本与零副作用实测结果
- Octopus 现有 `claude_env.rs` / `codex_env.rs` / `skills.rs` / `platform.rs` / `agents.rs` 可复用的封装与建议新增模块边界

**本次不回答**（明确排除）：

- 插件内容本身的功能/安全性审查
- 前端 UI 具体交互设计（只给状态口径建议）
- Windows 平台实测（本机只有 macOS，Windows 结论全部来自文档与社区 issue）
- 插件依赖（plugin dependencies）的传递安装细节

## 2. 现状基线

- **技术栈**：Octopus 0.8.1，Rust（edition 2021）+ Tauri 2 后端，React 18 + TypeScript 前端；`serde`/`serde_json`/`walkdir`/`dirs 5` 等 [S15]
- **平台约束**：macOS 本机实测；项目同时支持 Windows（`platform.rs` 里有 `junction_dir`、`windows_registry_path_dirs` 等分支）[S15]
- **已有相关实现**：`src-tauri/src/claude_env.rs`（3611 行）已实现多环境管理——`CLAUDE_CONFIG_DIR` 环境 CRUD、clone（full / symlink 两种模式）、MCP 同步、skills 同步、shell alias 管理；`lib.rs` 里 20+ 个 `#[tauri::command]` + `spawn_blocking` 注册 [S15]。**目前全仓库没有任何插件（plugins）相关代码**（`grep -i plugin` 只命中 opencode 的 `@opencode-ai/plugin` 与 Tauri 事件桥）[S15]
- **本机 Claude 环境**：`claude` 2.1.353，装在 `~/.local/bin/claude` → `~/.local/share/claude/versions/2.1.353`；主环境 `~/.claude` 已装 4 个插件、启用 2 个 [S1][S2][S3]；自定义环境 `~/.claude-ds` 由 Octopus 管理（`~/.zshrc` 里有 `AgentBuddy Claude Env (managed)` 标记块与 `alias ccds="CLAUDE_CONFIG_DIR=$HOME/.claude-ds claude"`）[S14]
- **硬约束**：
  - 本次只调研与写报告，不改项目代码、不装依赖、不动用户 `~/.claude`
  - 不读取/输出任何密钥、Token、cookie（只看了 JSON 字段名与插件名）
  - 项目约定：中文、大白话、不写废话注释（`AGENTS.md`）

后面所有判定都基于这份基线。

## 3. 调研问题与逐项判定

| 编号 | 问题 | 类型 | 判定 | 关键依据 |
|---|---|---|---|---|
| Q1 | 插件落盘结构与字段级格式；哪些字段决定「已安装」与「数量」 | 能力存在性 | ✅ 可做 | [S2][S17][S18] |
| Q2 | 自定义环境下插件目录是否完全独立、`installed_plugins.json` 是否隔离 | 能力存在性 | ✅ 可做（有例外：软链环境不隔离） | [S4][S14][S15] |
| Q3 | 插件内容是否含绝对路径/机器状态；跨目录复制是否可行 | 实现路径 | ❌ 不改路径做不了 / ⚠️ 改写路径证据不足 | [S5][S6][S7][S8][S17][S21][S27] |
| Q4 | `claude plugin` 子命令；能否非交互装到自定义环境；最低版本 | 能力存在性 | ✅ 可做（marketplace 需先声明） | [S1][S9][S10][S12][S18] |
| Q5 | 本机版本与零副作用实测 | 约束边界 | ✅ 已完成 | [S1]–[S14] |
| Q6 | 项目可复用封装与新增模块边界 | 实现路径 | ✅ 可做 | [S15] |

### Q1 插件落盘结构与字段级格式

**判定**：✅ 可做（读懂结构没有障碍）

**结论（大白话）**：插件的所有状态都放在一个「plugins 根目录」下，这个根目录默认是 `~/.claude/plugins`，跟着 `CLAUDE_CONFIG_DIR` 走；除非你显式设了 `CLAUDE_CODE_PLUGIN_CACHE_DIR`（注意它设的是**父目录**，不是 cache 本身），而且 `synced/` 与 `.trash/` 这两个子目录永远留在 `~/.claude/plugins` 不跟着走 [S16][S17]。

决定「已安装」与「数量」的是 `installed_plugins.json`：V2 格式 `{"version": 2, "plugins": {"<name>@<marketplace>": [ {记录}, ... ]}}`，**数组里一个元素 = 一次安装**（同一插件可以在 user/project/local 多个 scope 各有一条，project/local 还带 `projectPath`）[S2][S17][S18]。所以「数量」有两种口径：按 id 去重（用户视角「几个插件」）与按记录条数（官方 `list --json` 是 one object per installation）[S18]。

本机实测的字段（只读，未打印任何敏感值）[S2]：

| 文件/目录 | 作用 | 本机实测到的字段 |
|---|---|---|
| `installed_plugins.json` | 安装记录，决定「已安装」与数量 | `version: 2`；`plugins[<id>][]`：`scope`(`user`)、`installPath`（**绝对路径**）、`version`、`installedAt`、`lastUpdated`、`gitCommitSha`（可选）、`entryDeclarations{strict, relativeSource}`（可选） |
| `known_marketplaces.json` | 已抓取的 marketplace 清单 | `<name>`：`source`（`{source:"github",repo}` 或 `{source:"directory",path}`）、`installLocation`（**绝对路径**）、`lastUpdated`；官方文档还提到 `autoUpdate` [S17]，本机三条都没有 |
| `marketplaces/<name>/` | GitHub/git/url 源的克隆副本 | `claude-plugins-official`（含 `.gcs-sha`，非 git）、`claude-hud`（含 `.git`）。**directory/file 源在这里没有副本**，`installLocation` 就是你给的路径 [S17][S2][S12] |
| `cache/<marketplace>/<plugin>/<version>/` | 插件内容副本 | 4 个插件共 52MB；内容里**没有任何包含用户主目录绝对路径的文件**（0 命中）[S2] |
| `data/<plugin-id>/` | 插件持久数据目录，id 里非 `[A-Za-z0-9_-]` 字符换成 `-` | `clangd-lsp-claude-plugins-official` 等 3 个空目录 [S2][S17] |
| `blocklist.json` | 官方文档未记载；本机是 2026-03-27 的测试数据；2.1.353 二进制里 0 命中，疑为旧版遗留 | `{fetchedAt, plugins:[{plugin, added_at, reason, text}]}` [S2][S21] |
| `plugin-catalog-cache.json` | 官方文档未记载；约 460KB 的目录缓存 | 仅观察到文件名与体积 [S2][S21] |
| `store/` | 官方文档未记载；本机只有 `cc-plugin-agents-md_builtin-<hash>.json` | `{"usage-rows-queued": "..."}` [S2] |
| `.last_inuse_sweep` | 官方文档未记载；内部清扫时间戳 | 内容是 ISO 时间戳 [S2][S21] |
| `plugin-directory-bindings.json` | 官方文档未记载；二进制里 14 处命中，作用是记录「插件是从哪个仓库装的」 | **本机不存在**，且不存在不阻塞加载 [S2][S21] |
| `mcpb/` `synced/` `.trash/` `flagged-plugins.json` `known_marketplaces_claudeai.json` `installed_plugins.set-aside/unreadable.*` | 官方文档记载，本机都没有 | [S17][S19] |

**「已安装」≠「已启用」**：已安装看 `installed_plugins.json`；是否启用看 `settings.json` 的 `enabledPlugins`（六源合并：`--add-dir` < user < project < local < flag < managed）[S17]。本机主环境装了 4 个、只启用 2 个（`claude-hud`、`pua`）[S3]；自定义环境 `.claude-ds` 装了同样 4 个（同一份文件）但启用 4 个 [S14]。UI 上这两个数必须分开，否则用户会以为插件没装上。

**推断部分**：`store/`、`blocklist.json`、`plugin-catalog-cache.json` 的用途是从文件名、内容与二进制字符串推断的，官方无记载，不能当事实用。

### Q2 自定义环境下插件目录是否独立

**判定**：✅ 可做，但有一个必须处理的例外

**结论（大白话）**：`CLAUDE_CONFIG_DIR` 会把插件目录一起搬走，官方原文是「All settings, session history, and plugins are stored under this path」[S16]，另一页写「To have Claude Code use a different directory for your personal settings, session history, plugins, and `.claude.json` file, set the `CLAUDE_CONFIG_DIR` environment variable」[S19]。实测把 `CLAUDE_CONFIG_DIR` 指到一个空临时目录，`claude plugin list --json` 只剩 7 个 `@builtin` 内置插件，`claude plugin marketplace list` 只剩内置的 `anthropic-plugin-directory`；真实环境的 `installed_plugins.json` / `known_marketplaces.json` 的 sha256 与 mtime 前后完全没变 [S4]。

**例外（必须处理）**：Octopus 的 symlink 克隆模式会把 `plugins` 建成指向主环境的软链。`claude_env.rs` 的 `copy_other_data()` 只排除 `settings.json`/`CLAUDE.md`/`skills`/`agents`/`.claude.json`，其余条目在 `sync_mode == "symlink"` 时一律 `platform::symlink_dir()` / `symlink_any()` [S15]。本机 `~/.claude-ds/plugins -> ~/.claude/plugins`，两个环境的 `installed_plugins.json` 是**同一个 inode** [S14]。也就是说：**按 Octopus 现在的建法，symlink 模式的自定义环境根本没有自己的插件状态**，它的「已安装列表」就是主环境的列表。

**附带风险**：这种共享软链会让 `claude plugin marketplace update` 报 `corrupted installLocation ... expected a path inside ...`（校验用字符串前缀比较、不解析软链），维护者 bcherny 已在 v2.1.233 上复现并打了 `reproduced` 标签，issue 后来被 stale bot 关成 not planned [S26]。官方给的修复建议 `marketplace remove` + 重新 add 会**静默删光该 marketplace 的所有已装插件**（报告者因此丢了 19 个）[S26]——同步逻辑里绝对不能调用 `marketplace remove`。

### Q3 跨目录复制是否可行

**判定**：❌ 不改路径做不了；⚠️ 改写路径后「记录层」能跑通，但会话级加载证据不足

**结论（大白话）**：

1. **不改路径直接复制 = 假安装**。把主环境 `plugins/` 整个复制到新配置目录后，`claude plugin list --json` 照样列出 4 个插件，但每条的 `installPath` 仍然指向**源环境**的 `~/.claude/plugins/cache/...` 和 `~/.claude-ds/plugins/cache/...`；CLI 全程没有改写这个文件（sha256 前后一致）[S5]。也就是说新环境只是多了一份记录，插件内容仍然从源环境加载，源环境一卸载/删除就坏。
2. **只复制两个状态 JSON（不带 cache/marketplaces）** 更糟：`list` 依然列出 4 个、退出码 0、stderr 为空，但 CLI 会在新环境里新建空的 `plugins/cache/` 与 `.last_inuse_sweep` [S6]；`details` 对 git 源插件直接报 `Plugin "..." not found` [S8]。
3. **`list` 不校验 `installPath` 是否存在**：把 `installPath` 改成不存在的路径，`list --json` 依然把 4 个插件全列出来 [S8]。这意味着 UI 如果只按记录数展示「已安装 N 个」，会把坏掉的安装也算进去。
4. **改写 `installPath`/`installLocation` 指向副本自己的 cache 后**，`list --json` 与 `plugin details` 都能正常读出内容（pua 插件 34 个 skills / 7 个 agents / 8 个 hooks）[S7]。但这只证明「记录层可读」，**没有证明会话启动时能真正加载**。
5. **插件内容本身是可移植的**：本机 4 个插件的 cache 目录里没有任何文件包含用户主目录绝对路径（0 命中），`plugins/` 下也没有任何软链 [S2]。真正绑死机器的是**状态文件里的绝对路径**，不是插件内容。
6. **不在 plugins 目录里的东西复制不到**：插件的非敏感选项存在用户 `settings.json` 的 `pluginConfigs`，敏感项存在 macOS Keychain（回退 `~/.claude/.credentials.json`）；`data/<plugin-id>/` 是插件运行数据 [S17]。复制目录不会带走这些。
7. **官方会自己改写/裁剪这个文件**：官方文档说明读不出来的 `installed_plugins.json` 会被重建（旧内容存到 `installed_plugins.unreadable.<date>.<hash>.kept`），读不懂的记录会被丢进 `installed_plugins.set-aside.<date>.<hash>.json` [S19][S20]；2.1.353 二进制里还有 `Syncing installed_plugins.json with enabledPlugins from all settings.json files` 与「写入前会从 installed_plugins.json 里丢掉记录」的字符串 [S21]。另外 `known_marketplaces.json` 读不出来时 Claude Code 会**静默按空处理**（二进制字符串 `failed to load known_marketplaces.json, treating as empty`）[S21]，社区也报过 0 字节文件永不修复、会话零提示 [S34]。手写/复制这两个文件都有被官方覆盖、裁剪或静默降级的风险。
8. **跨机器更明确**：社区 issue 报告把宿主 `~/.claude` 复制到用户名不同的 devcontainer 后所有插件加载失败（`Plugin "typescript-lsp" not found in marketplace "claude-plugins-official"`），根因就是 `installPath` 写死旧家目录，workaround 是 `sed` 批量替换两个 JSON 里的路径 [S27]。
9. **生态里的现成做法印证**：唯一真正做多 profile 插件同步的开源项目 clausona，早期用「整目录软链共享」，后来改成「cache 共享 + 每个 profile 一份 JSON 副本并改写路径」，作者自己提的 issue #204 记录了「install/update 只影响当前 profile、别的 profile 继续加载旧版本」的问题 [S22]；Agmux（同样是 Rust + Tauri 2）明确「不读写 CLI 的内部文件」[S23]。

**硬约束/前置条件**：判 ❌ 的依据是官方定义 `installPath`/`installLocation` 为绝对路径且会话按记录加载 [S17]，加上实测复制后记录指回源环境 [S5]。

**推断部分**：「改写路径后能正常加载」是推断——`list`/`details` 通过只说明目录可读，会话加载还要过 hash/commit 校验（二进制里有 `its folder cannot be hashed`、`its folder is not the commit its record names` 等提示串，但触发条件与后果官方未记载）[S21]。

### Q4 `claude plugin` 能否非交互装到自定义环境

**判定**：✅ 可做（前置条件：目标环境要先有 marketplace 声明）

**结论（大白话）**：`claude plugin`（别名 `claude plugins`）是完整的 shell 子命令集，2.1.353 上实测有 `install|i`、`uninstall|remove`、`enable`、`disable`、`update`、`list`、`details`、`configure`、`init|new`、`prune|autoremove`、`restore-set-aside`、`tag`、`test`、`validate`、`eval`、`marketplace add|list|remove|update` [S1]。`CLAUDE_CONFIG_DIR=<dir> claude plugin install <plugin>@<marketplace>` **实测完全可用**，并且可以非交互执行（stdin 接到 /dev/null、无 TTY）[S9][S12]。

**关键参数（本机 `--help` + 官方文档逐条核对）**[S1][S18]：

- `--json`：把结果打成**最后一行**一个 JSON 对象（`command`/`outcome`/`message` 必有，`pluginId`/`scope`/`failureCode`/`shownCommand` 等按需出现）——≥ 2.1.268
- `-y, --yes`：接受 marketplace 声明的安装命令（command 源 / `headersHelper`）——**无 TTY 且既不给 `-y` 也不给 `--accept-command` 时安装被拒、退出码 1**
- `--accept-command <sha256>`：精确接受某条命令，不能与 `-y` 同用——≥ 2.1.271
- `-s, --scope <user|project|local>`：默认 `user`（= 当前 config dir）
- `--marketplace <source>`：裸插件名 + 一步补 marketplace——≥ 2.1.292
- `--config <key=value>`：写插件 `userConfig`；**shell 版 install 永远不会弹 userConfig 对话框**，未设置的选项只打印提示 [S20]
- `list --json` / `--available`（必须配 `--json`）/ `--data-size [plugin]`（≥ 2.1.285）
- `marketplace add --json`（≥ 2.1.287）、`--scope`（无 `-s` 短形式）、`--sparse`、`--claudeai`（≥ 2.1.273）

**实测结果**（全部只写系统临时目录）[S9][S10][S12]：

- 本地目录源 marketplace：`marketplace add <path> --json` rc=0；`install <id>@<mkt> --json` **不加 `-y` 也 rc=0**；落盘 `installed_plugins.json`（`installPath` 在目标环境内）、`known_marketplaces.json`、`cache/<mkt>/<plugin>/<version>/`、以及目标环境 `settings.json` 的 `enabledPlugins` + `extraKnownMarketplaces`
- GitHub 源：`marketplace add anthropics/claude-plugins-official --json` 6.3s 克隆到 `<env>/plugins/marketplaces/claude-plugins-official`（真 git clone，SSH 不可用时自动走 HTTPS）；`install agent-sdk-dev@claude-plugins-official --json` 不加 `-y` rc=0、0.6s
- 幂等：重复安装 rc=0，message 为 `Plugin "..." is already installed (scope: user)`，并带 `installedVersion`/`availableVersion`
- 失败：未添加 marketplace → rc=1 + `{"outcome":"failed","failureCode":"not_found"}`；marketplace 里没这个插件 → rc=1 + `failureCode: not_found` 并提示 `claude plugin marketplace update <mkt>`
- `--marketplace <path>` 一步安装（裸插件名）rc=0
- `file://` 形式的 git URL **不被接受**（`Invalid marketplace source format. Try: owner/repo, https://..., or ./path`）[S13]——所以 clone 路径只能靠真实网络验证，已由上面的 GitHub 实测覆盖

**前置条件（逐条）**：

1. 目标环境必须先有 marketplace 声明（`marketplace add`、或写进目标环境 `settings.json` 的 `extraKnownMarketplaces`、或 `--marketplace` 一步）[S9][S10][S18]
2. marketplace 的 source 要从主环境还原：`known_marketplaces.json` 的 `source`（`github` → `owner/repo`；`directory`/`file` → 路径）或 `settings.json` 的 `extraKnownMarketplaces` [S2][S18]
3. 私有仓库需要 git 凭据能免交互拿到（Claude Code 关掉了 git 的 prompt 与 askpass，SSH 走 batch 模式）[S20]
4. clone 默认 120s 超时（`CLAUDE_CODE_PLUGIN_GIT_TIMEOUT_MS` 可调）；插件的 Node 依赖安装 60s 超时 [S17][S20]

**注意**：`CLAUDE_CODE_SYNC_PLUGIN_INSTALL` 只对 `claude -p` 的 headless 安装生效，对 shell 版 `claude plugin install` 没用 [S16][S21]；`-y` 在「Claude 自己的 Bash tool 里」会被忽略，Octopus 作为独立进程不受影响 [S18]。

### Q5 本机版本与零副作用实测

**判定**：✅ 已完成

`claude --version` → `2.1.353 (Claude Code)` [S1]。全部实测都在系统临时目录（`/private/var/folders/.../T/opencode/`）里做，真实 `~/.claude` 的 `installed_plugins.json`（mtime 1797319607）与 `known_marketplaces.json`（mtime 1797406664）在所有实验前后一致 [S4][S9][S12]。没有读取或打印任何密钥/Token（`settings.json` 只看了顶层键名与 `enabledPlugins`/`extraKnownMarketplaces` 的插件名）[S3]。

### Q6 项目可复用封装与建议模块边界

**判定**：✅ 可做

**可直接复用的** [S15]：

| 位置 | 可复用内容 |
|---|---|
| `claude_env.rs` DTO 段 | `ClaudeEnvironment`（`#[serde(rename_all = "camelCase")]`）、`ClaudeEnvSkillsSyncResult` / `ClaudeEnvMcpSyncResult` / `ClaudeEnvMcpSyncItem` —— 同步类接口的返回结构照抄这套（`ok` + `message` + 明细数组） |
| `claude_env.rs` `atomic_write()` | 走 `config_sync_io::unchanged` → 临时文件（pid+序号防并发）→ `before_replace` → `rename` → `replaced`/`record`；写 `settings.json` 配套 `platform::current_mode` + `restore_or_private_file` 保权限 |
| `claude_env.rs` `probe_dir()` / `skill_count()` / `list_skill_names()` | 「探测目录 + 计数 + 列名」的现成范式；插件列表照这个形状写 |
| `claude_env.rs` `copy_core()` / `copy_other_data()` | 理解 symlink 模式为什么会把 `plugins` 链走（同步前必须检测 `fs::symlink_metadata`） |
| `lib.rs` | `#[tauri::command] async fn xxx() -> Result<T, String>` + `tauri::async_runtime::spawn_blocking(...)` 的注册范式 |
| `platform.rs` | `home_dir()` / `expand_home()` / `find_in_path()` / `find_in_managed_bin_dirs()`（找 `claude` 可执行文件）、`symlink_dir`/`symlink_any`/`junction_dir`（建链）、`current_mode`/`restore_or_private_file`/`set_owner_only_file` |
| `config_sync_io.rs` | `read_to_string()`（统一读法）、`observe`/`reconcile`/`active`（配置同步钩子） |
| `skills.rs` | `count_skills_in_root()`、`is_visible_skill_dir()`（可见性过滤）、`ScanCtx` 快照模式 |
| `agents.rs` | `claude-code` 的 `bin_paths` / `search_names` / `config_paths` 注册项（找 CLI 与配置根） |
| `mcp_config.rs` `test_stdio()` | 唯一现成的 `std::process::Command` + Stdio 管道用法，可参考但**不能直接复用**（它是长连接 stdio 协议，不是「跑完拿 JSON」） |

**建议新增模块边界**：新增 `src-tauri/src/claude_plugins.rs`，只放三件事——① 只读枚举（按 config dir 读插件列表 + 状态标记）；② 命令执行器（定位 `claude`、注入 `CLAUDE_CONFIG_DIR`、`--json` 取最后一行、超时、stderr 兜底）；③ 同步编排（软链检测 → marketplace 补声明 → 逐个 install → 汇总结果）。`claude_env.rs` 只在 `ClaudeEnvironment` DTO 上加几个字段并调用它，不要把插件逻辑塞进去（该文件已 3611 行）。`lib.rs` 注册 `list_claude_env_plugins` / `sync_claude_env_plugins`；前端在 `src/components/pages/claude-env/{api.ts,types.ts}` 加类型与调用。

## 4. 方案对比

| 方案 | 一句话原理 | 需求满足度 | 工作量量级 | 主要风险 | 前置条件 | 证据 |
|---|---|---|---|---|---|---|
| A 直接复制 `plugins/` + 改写 `installPath`/`installLocation` | 把目录拷过去，再把两个 JSON 里的绝对路径前缀换成目标环境 | 部分（记录层可读，会话加载未验证） | 中（要处理 V1/V2、合并而非覆盖、软链跳过） | 官方会重建/裁剪 `installed_plugins.json`；hash/commit 校验触发条件未知；版本、依赖、密钥、`data/` 都不跟随 | 需要自己实现路径改写与合并 | [S5][S7][S8][S17][S19][S21] |
| B 调 CLI 逐个安装（推荐） | 对主环境每个 user-scope marketplace 插件，在目标环境补 marketplace 声明后跑 `claude plugin install <id> --scope user --json -y` | 全满足（除 `@synced` 等非 marketplace 插件） | 中（新增一个命令执行器 + 编排 + 结果 DTO） | 版本可能与主环境不一致；`pluginConfigs`/Keychain/`data/` 不跟随；私有仓库需免交互 git 凭据；软链环境会写穿到主环境 | 目标环境 `plugins` 不是软链；marketplace 可从主环境还原 source | [S9][S10][S12][S18][S11] |
| C 用现成库/不自己造 | 找生态里现成的多环境插件管理实现 | 不满足 | — | 生态里**没有可直接用的**：ccpm 把目录写死 `~/.claude` 且不支持 `CLAUDE_CONFIG_DIR`；Agmux（Rust+Tauri 2）走 `claude plugin list --json` 但不注入 `CLAUDE_CONFIG_DIR`，只管主环境；clausona 是 Node 且方案是「共享 cache + 每 profile JSON 副本」 | — | [S22][S23][S24][S25] |
| D 降级：只显示 + 一键复制安装命令 | 不做自动同步，UI 给出可粘贴的 `CLAUDE_CONFIG_DIR=... claude plugin install ...` 命令 | 需求 1 满足、需求 2 降级 | 小 | 用户要手动跑，体验差 | 无 | [S18] |

**推荐 B**：它是官方唯一受支持的安装路径，实测在自定义配置目录下隔离、非交互、幂等、失败有结构化错误码；A 方案要自己维护「改写路径 + 合并 + 兼容官方裁剪」这套脆弱逻辑，且会话级加载没验证；C 没有可直接用的现成实现（但 ccpm 的 V2 schema 与 clausona 的坑清单值得抄）；D 只作为 B 的兜底（当目标环境是软链、或 marketplace source 还原不出来时，给出命令让用户自己跑）。

## 5. 难点分级

### [阻塞级] 目标环境 `plugins` 是软链时，同步会写穿到主环境

- **卡在哪（大白话）**：Octopus 的 symlink 克隆模式把 `plugins` 建成指向主环境的软链，此时在自定义环境里跑 `claude plugin install`，写的是**主环境**的 `installed_plugins.json` 与 `cache/`。实测：软链环境的 install 成功后，主环境 `plugins/` 下多出 `cache/`、`installed_plugins.json`、`known_marketplaces.json`、`marketplaces/`，记录里的 `installPath` 写的是软链那一侧的路径 [S11]。本机 `~/.claude-ds` 就是这种环境 [S14]。
- **触发场景**：用户在 Octopus 里用「symlink 模式 + 同步其他数据」克隆出一个自定义环境（现有 UI 就支持 [S15]），然后点「同步插件」。结果是主环境被悄悄装了插件，且两个环境的记录混在一份文件里。
- **有没有解**：有，同步前用 `fs::symlink_metadata(<config_dir>/plugins)` 判断，是软链就**拒绝并提示**（说明该环境与主环境共享插件目录，无需同步；或提示用户先解除软链）。代价是要在 UI 上多一个状态「与主环境共享插件」。

### [阻塞级] 目标环境没有 marketplace 声明时 install 直接失败

- **卡在哪（大白话）**：`install <id>@<mkt>` 只在**当前配置目录已注册的 marketplace** 里找插件；没注册就 rc=1、`failureCode: not_found` [S10]。而主环境的 marketplace 声明在主环境的 `known_marketplaces.json` 与 `settings.json` 的 `extraKnownMarketplaces` 里 [S2][S3]。
- **触发场景**：任何一次同步的第一条插件都会撞上——目标环境是新建的、从来没装过插件。
- **有没有解**：有。同步前先读主环境 marketplace 清单，按 source 类型在目标环境跑 `claude plugin marketplace add <source> --json`（github → `owner/repo`；directory/file → 路径），或直接用 `install <name> --marketplace <source>` 一步完成（≥2.1.292）[S18][S10]。代价：GitHub 源要联网克隆（实测 6.3s，超时默认 120s）[S12][S20]。

### [高成本级] 「已安装 / 已启用 / 共享 / 指向别处 / 有记录没文件」五种状态要分清

- **代价是什么**：UI 不能只给一个数字。`list` 只读记录、不校验 `installPath` 是否存在 [S8]；软链环境与主环境共用记录但 `settings.json` 独立 [S14]；复制来的记录可能指向别的环境 [S5]。
- **量级估计与依据**：需要为每条记录补三个派生标记（`enabled` 来自 `list --json` 或 settings 合并；`installPath` 是否存在；`installPath` 是否落在本环境 `plugins` 下）。依据是本机实测的四种形态都真实存在 [S5][S6][S8][S14]，每种都对应一种用户困惑。
- **触发场景**：用户从别处复制过插件目录、或主环境卸载过插件、或环境是软链建的。

### [高成本级] 外部 CLI 调用封装

- **代价是什么**：项目里没有「带环境变量跑外部 CLI 并解析 JSON」的现成封装（`mcp_config.rs` 那个是 stdio 长连接）[S15]。要自己处理：定位 `claude`（`platform::find_in_path` / `agents.rs` 的 `bin_paths`）、注入 `CLAUDE_CONFIG_DIR`、stdin 给 `Stdio::null()`（避免卡在提示上）、超时、**只解析 stdout 最后一行 JSON**（官方明确说前面可能还有 marketplace 声明的命令输出）[S18]、插件 id 做 argv 注入防护（Agmux 的做法：拒绝路径分隔符/冒号/空白/开关前缀）[S23]、大输出要边跑边读管道避免死锁 [S23]、Windows 下 `claude` 可能是 `.cmd`。
- **量级估计与依据**：一个独立模块，参考 Agmux 同类实现（Rust + Tauri 2，含超时分级与管道排水）[S23]。
- **触发场景**：弱网下 marketplace 克隆慢（120s）、插件很多导致 `list --json` 输出大、用户在 UI 上重复点同步。
- **额外注意**：子进程的 **cwd 要显式指定**。社区实测当 `CLAUDE_CONFIG_DIR` 指向非默认目录、且 cwd 恰好是 `$HOME` 时，Claude Code 会把 `~/.claude/settings.json` 当成 `$HOME` 的项目设置，给每个插件多写一条 `scope: project` 记录，并在写软链目录时报 `SymlinkWriteRefusedError` [S31]。Octopus 起子进程时应把 cwd 设到一个与任何 `.claude` 无关的目录。

### [可绕过级] 装过去的版本不保证与主环境一致

- **绕法**：`install` 没有 `--version` 参数 [S1][S18]，装的是 marketplace 当前版本。要严格一致，只能在同步后比对 `installed_plugins.json` 的 `version` 并提示差异。
- **绕完损失什么**：主环境如果锁了 marketplace 的 `ref`（`known_marketplaces.json` 的 `source` 里带 ref），目标环境要按同样的 source 重建声明才可能一致；否则版本会漂。
- **触发场景**：主环境插件版本落后于 marketplace 最新版时点同步。

### [可绕过级] 插件的选项/密钥/持久数据不跟随

- **绕法**：同步后提示用户「插件选项与密钥需要在目标环境重新配置」，给出 `claude plugin configure <id>`（≥2.1.285）或 `--config KEY=VALUE` [S18][S20]。
- **绕完损失什么**：目标环境里插件可能因为缺必填 `userConfig` 而功能不完整。
- **触发场景**：主环境插件配过 API key 之类的 `userConfig`。

### [可绕过级] 部分插件类型无法同步

- **绕法**：同步时跳过并明确列出：id 以 `@synced` / `@skills-dir` / `@inline` 结尾的、scope 为 `project`/`local` 的 [S17][S18]。
- **绕完损失什么**：这些插件在目标环境不会自动出现，用户需自行处理。
- **触发场景**：用户开了 claude.ai 插件同步、或把插件装在某个项目 scope。

## 6. 实施路径

| 阶段 | 做什么 | 验收标准 | 依赖 |
|---|---|---|---|
| 1 | 新增 `claude_plugins.rs` 只读部分：按 config dir 枚举插件（`claude plugin list --json`，失败时回退直读 `installed_plugins.json`），输出 id/version/scope/enabled/installPath + 三个派生标记；`ClaudeEnvironment` DTO 加 `plugin_count` / `plugin_names` / `plugins_shared_with_default` | 在本机主环境与 `~/.claude-ds` 上分别显示：主环境 4 个已装 2 个启用；`.claude-ds` 4 个已装 4 个启用且标记「与主环境共享」 | Q1/Q2 结论 |
| 2 | 同步编排：软链检测 → 读主环境 marketplace 清单 → 目标环境按需 `marketplace add --json` → 逐个 `install --scope user --json -y` → 汇总每条结果（复用 `ClaudeEnvMcpSyncItem` 的形状） | 在临时配置目录上跑通：GitHub 源与本地目录源都能装上，重复点同步不报错（幂等），软链环境被拒绝并给出原因 | 阶段 1 + Q4 结论 |
| 3 | 打磨：超时与取消、进度展示、失败项重试、跳过项说明、版本差异提示、`pluginConfigs` 未配置提示 | 断网、marketplace 源缺失、私有仓库无凭据三种情况下都有可读错误而不是卡死 | 阶段 2 |

**先做哪一步能最快验证可行性**：阶段 1 的只读枚举（半天量级）——它同时验证了「环境隔离」「软链共享」「已安装 vs 已启用」三件事；跑通后再做阶段 2。

## 7. 做不了的部分

| 做不到的点 | 硬约束类型 | 依据原文 | 证据 |
|---|---|---|---|
| 靠「复制目录/JSON 且不改路径」实现同步 | 官方定义 + 实测 | 「`installed_plugins.json` records each install with its `scope`, `installPath`, and `version`」；实测复制后 `installPath` 仍指向源环境 | [S17][S5] |
| 用 `install` 同步 claude.ai 同步下来的插件（`@synced`） | 平台不提供 | 「Each of these plugins loads as `<name>@synced`, with no marketplace and no install record」 | [S17] |
| 在自定义环境里自动同步 claude.ai 插件 | 平台不提供（社区实测） | 「Plugin sync from claude.ai never runs when CLAUDE_CONFIG_DIR points to a non-default folder」 | [S33] |
| 同步 `@skills-dir` / `@inline` / project-local scope 插件 | 平台不提供 | 官方定义这三类不属于 marketplace 安装（session-only / skills 目录 / 项目 settings） | [S17][S18] |

## 8. 未决问题与下一步

| 疑点 | 还差什么证据 | 建议怎么查 | 是否影响现在开工 |
|---|---|---|---|
| 改写 `installPath` 后会话能否真正加载插件 | 会话级加载证据（`list`/`details` 通过不算） | 在临时配置目录里改写路径后跑一次 `claude -p "hi" --debug`，看 `~/.claude/debug/` 日志里有没有插件加载失败或 hash/commit 警告 | 否——推荐方案不依赖它 |
| GUI 短命进程装的插件会不会被 in-use sweep 剪掉 | 2.1.353 上的实测 | 在临时配置目录装一个插件，放 1–2 天后 `claude plugin list --json` 看是否还在；社区 issue #69626（2026-06 报告，closed as not planned）说由短命非交互进程安装的插件会被周期性 in-use sweep 从 `enabledPlugins`、`extraKnownMarketplaces`、`installed_plugins.json` 里静默剪掉 [S29] | 是——若成立，同步后可能被静默摘掉，需要在 UI 上做「同步后校验」 |
| `claude plugin list` 会不会改写 `installed_plugins.json` | 覆盖更多场景的实测 | 本机实测 `list` 前后 sha256 不变 [S5]，但二进制里有 `Syncing installed_plugins.json with enabledPlugins from all settings.json files` [S21]；建议同步前备份目标环境两个 JSON | 否——备份即可 |
| Windows 行为 | Windows 实测 | 在 Windows 上跑一遍阶段 1/2，重点看 junction、路径分隔符、`git` 依赖 | 是——如果要在 Windows 上线 |
| `installed_plugins.json` V1 格式的完整字段 | 官方文档与 CHANGELOG 都没有 | 找一台还留着 V1 文件的机器，或从二进制里 `Converted installed_plugins.json from V1 to V2 format` 附近的字符串反推 | 否——2.1.353 读不到 V1 会自动迁移 |
| 主环境 marketplace 带 `ref` 时如何保证版本一致 | `install` 无 `--version` 的替代方案 | 读 `known_marketplaces.json` 的 `source` 是否带 ref，带则用同样 source 重建声明后比对 `version` | 否——先做「提示版本差异」 |

## 9. 本次调研的局限

- 全部实测在 macOS + Claude Code 2.1.353 上做的；Windows 结论来自官方文档与社区 issue，未实测。
- 社区证据（GitHub issue、开源项目）由子代理检索回传，其中 #82272 与 #92645 由主代理亲自打开原文复核 [S26][S28]，其余（#55594、#69626、#75392、#97264、#106500、#109480、#112096、#114745 及 clausona/Agmux/ccpm/agent-config-manager）**主代理未逐条打开复核**，仅按子代理提供的 URL 与摘录采信，引用时已标注。
- 官方文档页面无发布日期，结论基于 2026-12-19 抓取的内容；Claude Code 迭代很快（本次就遇到 2.1.353 二进制里存在官方文档未记载的行为），升级后需重查。
- 插件状态文件里的 `store/`、`blocklist.json`、`plugin-catalog-cache.json`、`plugin-directory-bindings.json`、`.last_inuse_sweep` 官方均无记载，本报告只描述本机观察到的形态，不建议据此写代码。
- 没有做任何会话级（`claude -p`）验证，因此「插件在自定义环境里真的能用」这一层只有 `install` + `list` + `details` 的证据。
