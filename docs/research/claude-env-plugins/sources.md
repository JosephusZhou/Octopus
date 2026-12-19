# 证据台账

> 抓取日期：2026-12-19。所有链接为内容真实所在的原始地址；标注「主代理已复核」的条目由主代理亲自打开原文核对，其余社区条目由子代理检索回传、主代理未逐条打开复核（引用时已标注）。
> 实测环境：macOS（darwin arm64）、Claude Code CLI `2.1.353 (Claude Code)`、可执行文件 `/Users/senfeng.zhou/.local/bin/claude` → `~/.local/share/claude/versions/2.1.353`；所有写操作只落在系统临时目录 `/private/var/folders/jg/pj55102n04dcsys87bx6jxh80000gp/T/opencode/`。

## 汇总

| 编号 | 类型 | 可信度 | 标题 | 版本/页面日期 | 支撑结论 |
|---|---|---|---|---|---|
| S1 | 实测 | T1 | 本机 claude 版本与 `claude plugin` 子命令/参数 | 2.1.353 | Q4、Q5 |
| S2 | 实测 | T1 | 主环境 `~/.claude/plugins` 结构与两个状态 JSON 字段 | 2.1.353 | Q1、Q3 |
| S3 | 实测 | T1 | 主环境 `settings.json` 的 `enabledPlugins` / `extraKnownMarketplaces` | 2.1.353 | Q1、Q5 |
| S4 | 实测 | T1 | 空 `CLAUDE_CONFIG_DIR` 下插件完全隔离 | 2.1.353 | Q2、Q5 |
| S5 | 实测 | T1 | 完整复制 `plugins/` 到新配置目录 | 2.1.353 | Q3、方案 A |
| S6 | 实测 | T1 | 只复制两个状态 JSON（不带 cache/marketplaces） | 2.1.353 | Q3 |
| S7 | 实测 | T1 | 改写 `installPath`/`installLocation` 指向副本 | 2.1.353 | Q3、方案 A |
| S8 | 实测 | T1 | `installPath` 指向不存在路径时的 `list`/`details` 行为 | 2.1.353 | Q3、难点「五种状态」 |
| S9 | 实测 | T1 | 离线目录源 marketplace 非交互安装 | 2.1.353 | Q4、方案 B |
| S10 | 实测 | T1 | 安装失败用例与 `--marketplace` 一步安装 | 2.1.353 | Q4、阻塞项 2 |
| S11 | 实测 | T1 | 目标环境 `plugins` 是软链时 install 写穿到主环境 | 2.1.353 | 阻塞项 1、Q2 |
| S12 | 实测 | T1 | 联网 GitHub 源 marketplace 非交互安装 | 2.1.353 | Q4、方案 B |
| S13 | 实测 | T1 | `file://` git URL 源被拒 | 2.1.353 | Q4 |
| S14 | 实测 | T1 | 本机 `~/.claude-ds` 是 Octopus 管理的软链模式环境 | 2026-12-19 | Q1、Q2、阻塞项 1 |
| S15 | 本项目代码 | T1 | `claude_env.rs` / `lib.rs` / `platform.rs` / `config_sync_io.rs` / `skills.rs` / `agents.rs` / `mcp_config.rs` | 工作区当前状态 | Q6、方案对比 |
| S16 | 官方文档 | T2 | Environment variables | 抓取 2026-12-19 | Q2、Q4 |
| S17 | 官方文档 | T2 | Plugin loading reference | 抓取 2026-12-19 | Q1、Q2、Q3、做不了的部分 |
| S18 | 官方文档 | T2 | Plugin commands reference | 抓取 2026-12-19 | Q4、方案 B |
| S19 | 官方文档 | T2 | Explore the .claude directory | 抓取 2026-12-19 | Q2、Q3 |
| S20 | 官方文档 | T2 | Troubleshoot plugins | 抓取 2026-12-19 | Q3、Q4、可绕过级 |
| S21 | 官方产物逆向 | T2 | 2.1.353 二进制 strings 中的插件状态机字符串 | 2.1.353 | Q1、Q3、未决问题 |
| S22 | 社区项目 | T4 | clausona 多 profile 插件同步与 issue #204 | 2026-10/11 | Q3、方案 C |
| S23 | 社区项目 | T4 | Agmux（Rust + Tauri 2）插件实现 | 2026-12 | 方案 C、难点「CLI 封装」 |
| S24 | 社区项目 | T4 | ccpm 的 V2 schema | 2026-05 | 方案 C |
| S25 | 社区项目 | T4 | agent-config-manager 读写分工 | 2026-12 | 方案 C |
| S26 | 官方 issue | T3 | #82272 软链共享 plugins 触发 corrupted installLocation（维护者已复现） | 2026-07/08，v2.1.220/2.1.233 | Q2、阻塞项 1 |
| S27 | 官方 issue | T4 | #55594 跨机器复制后插件全部加载失败 | 2026-05，v2.1.126 | Q3 |
| S28 | 官方 issue | T3 | #92645 插件安装只作用于单个 CLAUDE_CONFIG_DIR | 2026-09，v2.1.263 | Q2、方案对比 |
| S29 | 官方 issue | T4 | #69626 短命非交互进程安装的插件被 in-use sweep 剪掉 | 2026-06 | 未决问题 |
| S30 | 官方 issue | T4 | #75392 install 覆盖 `installed_plugins.json`（已修） | 2026-07，v2.1.195 | 未在正文引用（背景） |
| S31 | 官方 issue | T4 | #97264 / #106500 cwd=$HOME 时多写 project 记录 + SymlinkWriteRefusedError | 2026-09/11 | 难点「CLI 封装」 |
| S32 | 官方 issue | T4 | #114745 1 MiB 上限与软链共享可行 | 2026-12 | 未在正文引用（背景） |
| S33 | 官方 issue | T4 | #109480 claude.ai 插件同步在非默认 config dir 不工作 | 2026-11，v2.1.323 | 做不了的部分 |
| S34 | 官方 issue | T4 | #112096 `known_marketplaces.json` 0 字节永不修复 | 2026-11，v2.1.331 | Q3 |

## 逐条详情

### [S1] 实测：本机 claude 版本与 `claude plugin` 子命令/参数
- **类型**：实测 ｜ **可信度**：T1
- **环境**：macOS arm64，Claude Code 2.1.353
- **命令**：
  ```
  which claude; claude --version
  claude plugin --help
  claude plugin install --help
  claude plugin list --help
  claude plugin marketplace --help
  claude plugin marketplace add --help
  claude plugin enable --help
  claude plugin uninstall --help
  claude plugin details --help
  ```
- **输出**（节选，已截断）：
  ```
  /Users/senfeng.zhou/.local/bin/claude
  2.1.353 (Claude Code)

  Usage: claude plugin|plugins [options] [command]
  Commands:
    configure, details, disable, enable, eval, help, init|new, install|i,
    list, marketplace, prune|autoremove, restore-set-aside, tag, test,
    uninstall|remove, update, validate

  install 选项：--accept-command <sha256> / --config <key=value> / --json /
    --marketplace <source> / -s, --scope <scope> / -y, --yes
  list 选项：--available / --data-size [plugin] / --json
  marketplace 子命令：add / list / remove|rm / update
  ```
- **支撑结论**：Q4（子命令与参数真实存在）、Q5（本机版本）
- **说明**：只跑了 `--help`/`--version` 这类只读查询，未执行任何写操作。`-y` 的 help 原文写明「required when stdin or stdout is not a TTY」，`--marketplace` 写明「A marketplace not added yet is added first」。

### [S2] 实测：主环境 `~/.claude/plugins` 结构与两个状态 JSON 字段
- **类型**：实测 ｜ **可信度**：T1
- **环境**：同上；全程只读，未打印任何密钥
- **命令**：
  ```
  ls -la ~/.claude/plugins; du -sh ~/.claude/plugins/*
  find ~/.claude/plugins -maxdepth 4 -type l
  find ~/.claude/plugins/cache -maxdepth 4 -name ".git"
  python3 -c "import json;print(json.load(open('~/.claude/plugins/installed_plugins.json')))"   # 结构与字段名
  for d in ~/.claude/plugins/cache/*/*/*/; do grep -rl "/Users/<user>" "$d" | wc -l; done
  ```
- **输出**（节选，已截断）：
  ```
  plugins/ 下：blocklist.json  cache/  data/  installed_plugins.json
              known_marketplaces.json  marketplaces/  plugin-catalog-cache.json  store/
  体积：cache 52M、marketplaces 10M、plugin-catalog-cache.json 460K
  软链：0 个；cache 下 .git：0 个；marketplaces/claude-hud 有 .git，
        marketplaces/claude-plugins-official 有 .gcs-sha（无 .git）
  installed_plugins.json:
    {"version": 2, "plugins": {
      "claude-hud@claude-hud": [{"scope":"user","installPath":".../plugins/cache/claude-hud/claude-hud/0.8.0",
        "version":"0.8.0","installedAt":"...","lastUpdated":"...","gitCommitSha":"ef5f1c8b..."}],
      "swift-lsp@claude-plugins-official": [{"scope":"user","installPath":".../.claude-ds/plugins/cache/.../swift-lsp/1", ...}],
      "clangd-lsp@claude-plugins-official": [{"...installPath":".../.claude-ds/plugins/cache/.../clangd-lsp/"}],
      "pua@pua-skills": [{"scope":"user","installPath":".../plugins/cache/pua-skills/pua/3.5.1",
        "entryDeclarations":{"strict":true,"relativeSource":"./"}}]}}
  known_marketplaces.json:
    {"claude-plugins-official":{"source":{"source":"github","repo":"anthropics/claude-plugins-official"},
        "installLocation":".../plugins/marketplaces/claude-plugins-official","lastUpdated":"..."},
     "claude-hud":{"source":{"source":"github","repo":"jarrodwatts/claude-hud"},
        "installLocation":".../.claude-ds/plugins/marketplaces/claude-hud","lastUpdated":"..."},
     "pua-skills":{"source":{"source":"directory","path":"/Users/<user>/.local/share/pua-src/pua-main"},
        "installLocation":"<同一路径>","lastUpdated":"..."}}
  data/ 下 3 个空目录；plugin-directory-bindings.json 不存在；
  4 个插件 cache 目录中包含用户主目录绝对路径的文件数：全部为 0
  ```
- **支撑结论**：Q1（字段级格式、哪些字段决定已安装与数量）、Q3（插件内容本身不含机器相关绝对路径、无软链）
- **说明**：`installPath`/`installLocation` 全是绝对路径，且同一份文件里混有 `~/.claude` 与 `~/.claude-ds` 两种前缀——这是软链环境留下的历史痕迹（见 S14）。

### [S3] 实测：主环境 `settings.json` 的 `enabledPlugins` / `extraKnownMarketplaces`
- **类型**：实测 ｜ **可信度**：T1
- **命令**：`python3` 读取 `~/.claude/settings.json`，只打印顶层键名与插件相关键（**不打印 `env` 下的任何值**）
- **输出**：
  ```
  top-level keys: ['CLAUDE_CODE_AUTO_MODE_SERVER','effortLevel','enableWorkflows','enabledPlugins',
                   'env','extraKnownMarketplaces','hooks','includeCoAuthoredBy','permissions',
                   'skipDangerousModePermissionPrompt','statusLine']
  enabledPlugins: {"claude-hud@claude-hud": true, "pua@pua-skills": true}
  extraKnownMarketplaces: keys=['pua-skills']
  has env key: True（值未打印）
  ```
- **支撑结论**：Q1（已安装 4 个但只启用 2 个）、Q5
- **说明**：证明「已安装」与「已启用」必须分开统计。

### [S4] 实测：空 `CLAUDE_CONFIG_DIR` 下插件完全隔离
- **类型**：实测 ｜ **可信度**：T1
- **命令**：
  ```
  TMP=<temp>/cc-iso-test; mkdir -p "$TMP"
  shasum ~/.claude/plugins/installed_plugins.json ~/.claude/plugins/known_marketplaces.json
  DISABLE_AUTOUPDATER=1 CLAUDE_CONFIG_DIR="$TMP" claude plugin list --json
  DISABLE_AUTOUPDATER=1 CLAUDE_CONFIG_DIR="$TMP" claude plugin marketplace list
  find "$TMP" -maxdepth 3
  shasum ...（再次）
  ```
- **输出**：
  ```
  BEFORE: c8ebb6bd...  installed_plugins.json / 748d5f80...  known_marketplaces.json
  list --json → 7 条，全部是 @builtin：
    cc-plugin-agents-md@builtin, cc-plugin-flag-gate@builtin, cc-plugin-flag@builtin,
    cc-plugin-plugin-authoring@builtin, cc-plugin-privacy@builtin,
    cc-plugin-telemetry@builtin, cc-plugin-verbs@builtin
    字段：id, version, scope, enabled, hasUserConfig, displayName, summary, category, defaultEnabled
  marketplace list → 只有 "anthropic-plugin-directory / Source: Built in (Anthropic Directory)"
  临时目录里新建：.claude.json、backups/.claude.json.backup.<ts>
  AFTER: 两个 sha256 与 mtime 与 BEFORE 完全一致
  ```
- **支撑结论**：Q2（`CLAUDE_CONFIG_DIR` 确实隔离插件目录与 `installed_plugins.json`）、Q5（零副作用）
- **说明**：同时证明 `list --json` 会带出 7 个内置插件——统计「已安装数量」必须过滤 `@builtin`。

### [S5] 实测：完整复制 `plugins/` 到新配置目录
- **类型**：实测 ｜ **可信度**：T1
- **命令**：
  ```
  cp ~/.claude/settings.json <temp>/cc-full/settings.json
  cp -R ~/.claude/plugins <temp>/cc-full/plugins
  shasum <temp>/cc-full/plugins/installed_plugins.json
  DISABLE_AUTOUPDATER=1 CLAUDE_CONFIG_DIR=<temp>/cc-full claude plugin list --json
  shasum <temp>/cc-full/plugins/installed_plugins.json   # 复查是否被 CLI 改写
  ```
- **输出**：
  ```
  4 个非 builtin 插件全部列出，但 installPath 仍是源环境路径：
    clangd-lsp@claude-plugins-official → /Users/<user>/.claude-ds/plugins/cache/.../clangd-lsp/
    claude-hud@claude-hud             → /Users/<user>/.claude/plugins/cache/claude-hud/claude-hud/0.8.0
    pua@pua-skills                    → /Users/<user>/.claude/plugins/cache/pua-skills/pua/3.5.1
                                        （另有 readFromFolder 指向 ~/.local/share/pua-src/pua-main）
    swift-lsp@claude-plugins-official → /Users/<user>/.claude-ds/plugins/cache/.../swift-lsp/1
  enabled 与复制过来的 settings.json 一致（claude-hud/pua=true，两个 LSP=false）
  installed_plugins.json 的 sha256 前后一致（CLI 没有改写它）
  新目录里多出 .claude.json 与 backups/
  ```
- **支撑结论**：Q3（不改路径的复制 = 记录指回源环境）、方案 A 的风险
- **说明**：这是「直接复制」路线最核心的反证。

### [S6] 实测：只复制两个状态 JSON（不带 cache/marketplaces）
- **类型**：实测 ｜ **可信度**：T1
- **命令**：`mkdir <temp>/cc-jsononly/plugins`；只拷 `settings.json` + `installed_plugins.json` + `known_marketplaces.json`；跑 `claude plugin list --json`
- **输出**：`rc=0`，stdout 仍列出 4 个非 builtin 插件（installPath 全指向源环境），stderr 为空；运行后临时目录里新建了空的 `plugins/cache/` 与 `plugins/.last_inuse_sweep`，`installed_plugins.json` sha256 未变。
- **支撑结论**：Q3（`list` 不校验内容是否存在）
- **说明**：说明「只同步 JSON」这种做法会给出「看起来装上了」的假象。

### [S7] 实测：改写 `installPath`/`installLocation` 指向副本自己的 cache
- **类型**：实测 ｜ **可信度**：T1
- **命令**：复制完整 `plugins/` 后用 python 把两个 JSON 里的 `~/.claude/plugins`、`~/.claude-ds/plugins` 前缀替换为副本路径，再跑 `list --json` 与 `plugin details`
- **输出**：
  ```
  list --json：4 个插件全部列出，installPath 已指向副本
  details pua@pua-skills → pua 3.5.1，Skills (34)、Agents (7)、Hooks (8)、MCP servers (0)
  details claude-hud@claude-hud → claude-hud 0.8.0，各组件均为 0
  details swift-lsp@claude-plugins-official → Plugin "..." not found
      （原因：原记录的目录名是 swift-lsp/1，副本里实际是 swift-lsp/1.0.0，改写后路径不存在）
  ```
- **支撑结论**：Q3（改写路径后记录层可读）、方案 A
- **说明**：只验证了 `list`/`details`，**没有验证会话启动时能否真正加载**。

### [S8] 实测：`installPath` 指向不存在路径时的行为
- **类型**：实测 ｜ **可信度**：T1
- **命令**：把副本里的 `installPath`/`installLocation` 全部改写为 `/nonexistent-xyz/plugins/...`，跑 `list --json` 与 `details`
- **输出**：
  ```
  list --json：total=11（7 builtin + 4 个非 builtin），全部照常列出，rc=0
  details claude-hud@claude-hud → 仍能打印名称/描述（该插件本身 0 组件，无法区分是否读了文件）
  details pua@pua-skills → 仍能列出 34 skills / 7 agents / 8 hooks
      （原因：pua 是目录源 marketplace，list 输出里带 readFromFolder，插件从源目录就地加载）
  details swift-lsp@claude-plugins-official → Plugin "..." not found
  4 条记录的 installPath 经 os.path.isdir 校验全部为 False
  ```
- **支撑结论**：Q3（`list` 是记录级、不校验路径）、难点「五种状态」
- **说明**：UI 若只按记录数显示「已安装 N 个」，会把坏掉的安装也算进去。

### [S9] 实测：离线目录源 marketplace 的非交互安装
- **类型**：实测 ｜ **可信度**：T1
- **环境**：临时目录里自建 marketplace（`.claude-plugin/marketplace.json` + 一个带 `plugin.json` 与一个 skill 的插件），**不联网、不碰用户数据**；子进程 stdin 接 `subprocess.DEVNULL`
- **命令**（两个独立临时环境分别跑「不加 `-y`」与「加 `-y`」）：
  ```
  CLAUDE_CONFIG_DIR=<env> claude plugin marketplace add <path> --json
  CLAUDE_CONFIG_DIR=<env> claude plugin install zz-git-hello@zz-git-mkt --json
  CLAUDE_CONFIG_DIR=<env> claude plugin install zz-hello@zz-mkt --json
  CLAUDE_CONFIG_DIR=<env> claude plugin list --json
  ```
- **输出**：
  ```
  marketplace add → {"command":"marketplace-add","outcome":"ok","marketplace":"zz-mkt",
                     "message":"Successfully added marketplace: zz-mkt (declared in user settings)"}
  install（不加 -y）→ rc=0 {"command":"install","outcome":"ok","plugin":"...","pluginId":"...",
                     "scope":"user","message":"Successfully installed plugin: ... (scope: user)"}
  install（加 -y）→ 同上，rc=0
  重复安装 → rc=0 {"outcome":"ok","message":"Plugin \"...\" is already installed (scope: user) — it loads
                     in place from <源目录>, ...","installedVersion":"0.0.1","availableVersion":"0.0.1"}
  list --json → enabled=true，installPath 在目标环境内，另带 readFromFolder / folderVersion
  落盘：<env>/plugins/{installed_plugins.json, known_marketplaces.json, cache/, marketplaces/(空)}
        installed_plugins.json 记录含 gitCommitSha 与 entryDeclarations{strict,relativeSource}
        known_marketplaces.json 记录 source={source:"directory",path}，installLocation=源路径
        <env>/settings.json 被写入 enabledPlugins 与 extraKnownMarketplaces
  真实 ~/.claude 两个 JSON 的 mtime 前后一致
  ```
- **支撑结论**：Q4（非交互可装、幂等、落盘位置）、方案 B
- **说明**：本地路径源被记为 `directory` 类型，`plugins/marketplaces/` 下**没有副本**，插件内容仍在源目录就地加载。

### [S10] 实测：安装失败用例与 `--marketplace` 一步安装
- **类型**：实测 ｜ **可信度**：T1
- **命令**：
  ```
  CLAUDE_CONFIG_DIR=<env> claude plugin install zz-nope@zz-mkt --json           # 未添加 marketplace
  CLAUDE_CONFIG_DIR=<env> claude plugin marketplace add <path> --json
  CLAUDE_CONFIG_DIR=<env> claude plugin install zz-nope@zz-mkt --json           # marketplace 里没这个插件
  CLAUDE_CONFIG_DIR=<env> claude plugin install zz-hello --marketplace <path> --json
  ```
- **输出**：
  ```
  未添加 marketplace → rc=1 {"outcome":"failed","failureCode":"not_found",
      "message":"Plugin \"zz-nope\" not found in marketplace \"zz-mkt\". No marketplace by that name has been added..."}
      stderr 同步输出 ✘ Failed to install plugin ...
  marketplace 里没有 → rc=1 {"outcome":"failed","failureCode":"not_found",
      "message":"... Your local copy may be out of date — try `claude plugin marketplace update zz-mkt`."}
  --marketplace 一步装（裸插件名）→ rc=0 Successfully installed
  ```
- **支撑结论**：Q4、阻塞项「目标环境必须先声明 marketplace」
- **说明**：失败时 stdout 仍有结构化 JSON，退出码 1——同步逻辑应按 `outcome`/`failureCode` 判断而不是只看退出码。

### [S11] 实测：目标环境 `plugins` 是软链时 install 写穿到主环境
- **类型**：实测 ｜ **可信度**：T1
- **环境**：临时目录里造「主环境」`<temp>/cc-main2`（真实空 `plugins/`）与「自定义环境」`<temp>/cc-linked2`（`plugins` → 主环境 `plugins` 的软链）
- **命令**：`CLAUDE_CONFIG_DIR=<temp>/cc-linked2 claude plugin marketplace add <path> --json` + `claude plugin install ... --json`
- **输出**：
  ```
  marketplace add rc=0；install rc=0 Successfully installed
  主环境 plugins/ 目录内容：['cache','installed_plugins.json','known_marketplaces.json','marketplaces']
  主环境 installed_plugins.json：{"version":2,"plugins":{"zz-hello@zz-mkt":[{"scope":"user",
      "installPath":"<temp>/cc-linked2/plugins/cache/zz-mkt/zz-hello/0.0.1", ...}]}}
  主环境 known_marketplaces.json 被写入 zz-mkt 条目
  主环境 settings.json 未变（enabledPlugins 仍为空）
  软链环境 settings.json 被写入 enabledPlugins + extraKnownMarketplaces
  ```
- **支撑结论**：阻塞项 1（软链环境同步会污染主环境）、Q2
- **说明**：这条是整个需求里最危险的一条——它意味着「同步到自定义环境」在软链环境下会**给主环境装插件**。

### [S12] 实测：联网 GitHub 源 marketplace 的非交互安装（用户授权后执行）
- **类型**：实测 ｜ **可信度**：T1
- **环境**：全新临时配置目录 `<temp>/cc-net`；stdin 接 DEVNULL；**真实 `~/.claude` 未被读写**
- **命令**：
  ```
  CLAUDE_CONFIG_DIR=<temp>/cc-net claude plugin marketplace add anthropics/claude-plugins-official --json
  CLAUDE_CONFIG_DIR=<temp>/cc-net claude plugin install agent-sdk-dev@claude-plugins-official --json
  CLAUDE_CONFIG_DIR=<temp>/cc-net claude plugin install agent-sdk-dev@claude-plugins-official --json -y
  CLAUDE_CONFIG_DIR=<temp>/cc-net claude plugin list --json
  ```
- **输出**：
  ```
  marketplace add → rc=0，用时 6.3s，message 里带：
      "SSH not configured, cloning via HTTPS: https://github.com/anthropics/claude-plugins-official.git
       Refreshing marketplace cache (timeout: 120s)… Clone complete, validating marketplace…
       Successfully added marketplace: claude-plugins-official (declared in user settings)"
  install（不加 -y）→ rc=0，用时 0.6s，Successfully installed plugin: agent-sdk-dev@claude-plugins-official (scope: user)
  install（加 -y，复跑）→ rc=0 "already installed (scope: user)"，installedVersion/availableVersion = 1.0.1
  list --json → {"id":"agent-sdk-dev@claude-plugins-official","version":"1.0.1","scope":"user","enabled":true,
      "installPath":"<temp>/cc-net/plugins/cache/claude-plugins-official/agent-sdk-dev/1.0.1", ...}
  落盘：plugins/marketplaces/claude-plugins-official 是真 git 克隆；
        known_marketplaces.json source={"source":"github","repo":"anthropics/claude-plugins-official"}；
        installed_plugins.json 带 gitCommitSha；
        settings.json 写入 enabledPlugins + extraKnownMarketplaces
  真实 ~/.claude 三个文件 mtime 与调研开始时一致
  ```
- **支撑结论**：Q4（GitHub 源 + 非交互 + 不弹确认）、方案 B
- **说明**：普通 git 源插件**不需要 `-y`**；`-y` 只在 marketplace 声明了安装命令（command 源 / headersHelper）时才必要。

### [S13] 实测：`file://` git URL 源被拒
- **类型**：实测 ｜ **可信度**：T1
- **命令**：`CLAUDE_CONFIG_DIR=<env> claude plugin marketplace add file://<本地 git 仓库> --json`
- **输出**：`rc=1 {"command":"marketplace-add","outcome":"failed","message":"Invalid marketplace source format. Try: owner/repo, https://..., or ./path","failureCode":"invalid_source"}`
- **支撑结论**：Q4
- **说明**：官方接受的 source 形式只有 `owner/repo`、`http(s)://`、`user@host:path`、本地路径（见 S18/S20），所以 clone 路径只能靠真实网络验证（已由 S12 覆盖）。

### [S14] 实测：本机 `~/.claude-ds` 是 Octopus 管理的软链模式环境
- **类型**：实测 ｜ **可信度**：T1
- **命令**：
  ```
  ls -ld ~/.claude-ds/plugins ~/.claude-ds/settings.json ~/.claude-ds/CLAUDE.md
  ls -i ~/.claude/plugins/installed_plugins.json ~/.claude-ds/plugins/installed_plugins.json
  python3 读 ~/.claude-ds/settings.json 的键名与 enabledPlugins（不打印 env 值）
  grep -n "AgentBuddy Claude Env\|CLAUDE_CONFIG_DIR" ~/.zshrc
  ```
- **输出**：
  ```
  ~/.claude-ds/plugins -> /Users/<user>/.claude/plugins   （软链）
  两个 installed_plugins.json 的 inode 相同：67789657
  ~/.claude-ds/settings.json 是独立真实文件（65076 字节），主环境是 59975 字节
  .claude-ds enabledPlugins：4 个全为 true；主环境只有 2 个
  .claude-ds extraKnownMarketplaces：claude-hud、pua-skills
  ~/.zshrc 第 198-200 行：
      # >>> AgentBuddy Claude Env (managed) >>>
      alias ccds="CLAUDE_CONFIG_DIR=$HOME/.claude-ds claude"
      # <<< AgentBuddy Claude Env (managed) <<<
  ```
- **支撑结论**：Q1（已安装 vs 已启用）、Q2（软链环境不隔离）、阻塞项 1
- **说明**：这条把「Octopus 现有建法」和「插件隔离」直接对上了——symlink 模式建出来的自定义环境**没有自己的插件状态**。

### [S15] 本项目代码：可复用封装与现有实现
- **类型**：本项目代码 ｜ **可信度**：T1
- **地址**（当前工作区状态，可能未提交）：
  - `file:///Users/senfeng.zhou/orca/workspaces/Octopus/claude-env-plugins/src-tauri/src/claude_env.rs#L21-L23`（`CORE_FILES` / `CORE_DIRS`）
  - `.../claude_env.rs#L430-L456`（`probe_dir` / `skill_count` / `list_skill_names`）
  - `.../claude_env.rs#L817-L896`（`copy_core` / `copy_other_data`，symlink 分支）
  - `.../claude_env.rs#L1682-L1724`（`atomic_write`）
  - `.../claude_env.rs#L1728-L1735`（`list_environments`）
  - `file:///.../src-tauri/src/lib.rs#L868-L1005`（claude_env 的 `#[tauri::command]` 注册）
  - `file:///.../src-tauri/src/platform.rs#L1011-L1070`（`symlink_any` / `symlink_dir` / `junction_dir`）
  - `file:///.../src-tauri/src/config_sync_io.rs#L100-L160`（`read_to_string` / `unchanged` / `before_replace` / `replaced` / `record`）
  - `file:///.../src-tauri/src/skills.rs#L670-L713`（`is_visible_skill_dir` / `count_skills_in_root`）
  - `file:///.../src-tauri/src/agents.rs#L236-L253`（claude-code 的 `bin_paths` / `search_names` / `config_paths`）
  - `file:///.../src-tauri/src/mcp_config.rs#L1540-L1580`（唯一的 `std::process::Command` 用法）
- **支撑结论**：Q6、方案对比、难点「CLI 封装」
- **说明**：`copy_other_data()` 只排除 `settings.json`/`CLAUDE.md`/`skills`/`agents`/`.claude.json`，其余（含 `plugins`）在 symlink 模式下全部建链——这是 S14 现象的代码根因。全仓库 `grep -i plugin` 只命中 opencode 的 `@opencode-ai/plugin` 与 Tauri 事件桥，**没有任何插件相关实现**。

### [S16] 官方文档：Environment variables
- **类型**：官方文档 ｜ **可信度**：T2 ｜ **主代理已复核**（WebFetch 打开原文）
- **地址**：https://code.claude.com/docs/en/env-vars
- **版本/页面日期**：无日期；抓取 2026-12-19
- **支撑结论**：Q2、Q4
- **关键原文**：
  > `CLAUDE_CONFIG_DIR` | Override the configuration directory (default: `~/.claude`). All settings, session history, and plugins are stored under this path. … Useful for running multiple accounts side by side: for example, `alias claude-work='CLAUDE_CONFIG_DIR=~/.claude-work claude'`. … Ignored in project and local settings
  > `CLAUDE_CODE_PLUGIN_CACHE_DIR` | Override the plugins root directory. Despite the name, this sets the parent directory, not the cache itself: marketplaces and the plugin cache live in subdirectories under this path. Defaults to `~/.claude/plugins`
  > `CLAUDE_CODE_SYNC_PLUGIN_INSTALL` | Set to `1` in non-interactive mode with the `-p` flag to wait for plugin installation to complete before the first query. Without this, plugins install in the background and may not be available on the first turn
  > 清理表：`| CLAUDE_CONFIG_DIR | Removes it |`（`CLAUDE_CODE_SUBPROCESS_ENV_SCRUB=1` 时会从子进程环境里移除）
- **备注**：`CLAUDE_CODE_SYNC_PLUGIN_INSTALL` 只对 `claude -p` 生效，对 shell 版 `claude plugin install` 没用（与 S21 的二进制日志一致）。

### [S17] 官方文档：Plugin loading reference
- **类型**：官方文档 ｜ **可信度**：T2 ｜ **主代理已复核**
- **地址**：https://code.claude.com/docs/en/plugins/loading
- **版本/页面日期**：无日期；抓取 2026-12-19
- **支撑结论**：Q1、Q2、Q3、做不了的部分、方案 A/B
- **关键原文**：
  > Claude Code keeps plugin files and state records under a plugins root, which is `~/.claude/plugins` unless you set `CLAUDE_CODE_PLUGIN_CACHE_DIR`. Every path in the table except `synced/` and `.trash/` is relative to that root. Those two stay under `~/.claude/plugins`.
  > `known_marketplaces.json` records each marketplace Claude Code has fetched, with its `source`, `installLocation`, `lastUpdated`, and `autoUpdate`. There is one `known_marketplaces.json` per user
  > `installed_plugins.json` records each install with its `scope`, `installPath`, and `version`
  > `cache/<marketplace>/<plugin>/<version>/` … `${CLAUDE_PLUGIN_ROOT}` points at this directory, so its path changes with every version
  > `data/<plugin-id>/` | The plugin's persistent directory, named from its plugin ID, created on first use, and kept across updates.
  > `marketplaces/<name>/` | The clone or download of a marketplace added from GitHub, another Git host, or a URL. A marketplace added from a local `file` or `directory` source has no copy here, and its `installLocation` in `known_marketplaces.json` is the path you gave
  > Plugins load at session start from `installed_plugins.json` and the cache without using the network.
  > When you update or uninstall a plugin, Claude Code writes an `.orphaned_at` marker into the previous version directory. A background cleanup removes that directory once the marker is at least 14 days old
  > Each of these plugins loads as `<name>@synced`, with no marketplace and no install record
  > Non-sensitive values are saved under `pluginConfigs` in the user's `settings.json`. Sensitive values go to Claude Code's credential store instead.（manifest-reference，本页链接）
- **备注**：「There is one `known_marketplaces.json` per user」与本机实测（每个配置目录一份、空目录里是空的，S4）口径不同——文档说的「per user」应理解为「user scope 下的一份」，实际落盘位置跟着 plugins root 走。以实测为准。

### [S18] 官方文档：Plugin commands reference
- **类型**：官方文档 ｜ **可信度**：T2 ｜ **主代理已复核**
- **地址**：https://code.claude.com/docs/en/plugins/cli-reference
- **版本/页面日期**：无日期；抓取 2026-12-19
- **支撑结论**：Q4、方案 B、难点「CLI 封装」
- **关键原文**：
  > The tables below list each subcommand's commonly used options, not every option.
  > **stdin or stdout isn't a TTY, and you pass neither `-y` nor `--accept-command`**: the install is refused. The output says the command was only displayed, and the exit code is `1`
  > **Claude runs the command through its Bash tool**: `-y` is ignored. Run the command from your own terminal instead
  > `--json` | Print the result as one JSON object on the last line of stdout instead of the human-readable message, for use in scripts. … Requires Claude Code v2.1.268 or later
  > `--accept-command <sha256>` … Requires Claude Code v2.1.271 or later
  > `--marketplace <source>` … Requires Claude Code v2.1.292 or later
  > `--data-size [plugin]` … Requires Claude Code v2.1.285 or later
  > With `--json`, Claude Code prints an array with one object per installation. … `id`, `version`, `scope`, `enabled`, and `installPath` are always present
  > `enabled` | boolean | Whether the plugin is enabled in your merged settings
  > When you pass `--json` to `plugin install`, the last line of stdout is one JSON object. Parse only that line, because Claude Code prints any command the marketplace declares ahead of it.
  > `plugin marketplace add` and `plugin marketplace remove` can print no result line when the argument is the reserved name `anthropic-plugin-directory`, so check the exit code for that name.
  > **Scopes**: their `--scope` flag has no `-s` short form
  > When you remove a marketplace from the last scope that declares it, Claude Code also deletes its cache and uninstalls every plugin you installed from it.
- **备注**：版本号（2.1.268/2.1.271/2.1.285/2.1.287/2.1.292）来自本页原文，主代理已核对；本机 2.1.353 全部满足。

### [S19] 官方文档：Explore the .claude directory
- **类型**：官方文档 ｜ **可信度**：T2 ｜ **主代理已复核**
- **地址**：https://code.claude.com/docs/en/claude-directory
- **版本/页面日期**：无日期；抓取 2026-12-19
- **支撑结论**：Q2、Q3
- **关键原文**：
  > To have Claude Code use a different directory for your personal settings, session history, plugins, and `.claude.json` file, set the `CLAUDE_CONFIG_DIR` environment variable.
  > Installed plugins | `~/.claude/plugins` | Cloned marketplaces, installed plugin versions, the `installed_plugins.json` install record, and per-plugin data, managed by `claude plugin` commands.
  > `plugins/installed_plugins.set-aside.<date>.<hash>.json`, `plugins/installed_plugins.unreadable.<date>.<hash>.kept` | Dated copies Claude Code makes before rewriting `installed_plugins.json`: install records it dropped, and the contents of a file it couldn't read.
  > Don't delete `~/.claude.json`, `~/.claude/settings.json`, or `~/.claude/plugins/`: those hold your account details, preferences, and installed plugins.
- **备注**：本页的自动清理清单里**没有** `plugins/cache/`，只有 `.trash/`、`mcpb/`、`data/.set-aside/` 与两个 set-aside/unreadable 副本——即「复制来的 cache 目录不会因为保留期被清」。

### [S20] 官方文档：Troubleshoot plugins
- **类型**：官方文档 ｜ **可信度**：T2 ｜ **主代理已复核**
- **地址**：https://code.claude.com/docs/en/plugins/troubleshooting
- **版本/页面日期**：无日期；抓取 2026-12-19
- **支撑结论**：Q3、Q4、可绕过级「选项/密钥不跟随」
- **关键原文**：
  > `claude plugin install` in your shell: never prompts for `userConfig` values. It saves any `--config KEY=VALUE` values you pass, and when options remain unset it prints `N userConfig options not yet set — run /plugin configure <plugin>@<marketplace> in Claude Code, or pass --config KEY=VALUE.`
  > `Git clone timed out after 120s` … raise the limit … `export CLAUDE_CODE_PLUGIN_GIT_TIMEOUT_MS=300000`
  > Claude Code turns off git's prompts and askpass programs, including one set in `GIT_ASKPASS`, and runs SSH in batch mode.
  > To make Claude Code skip SSH for GitHub `owner/repo` sources, set `CLAUDE_CODE_PLUGIN_PREFER_HTTPS=1`.
  > Claude Code accepts a source in one of these forms: A GitHub `owner/repo` shorthand / An `https://` or `http://` URL / A `user@host:path` SSH URL / A local path starting with `./`, `../`, `/`, or `~`
  > `Plugin "<name>" not cached at <path>` … It means Claude Code found no usable copy of the plugin. For example, you cleared the cache, so the directory its install record points at is missing.

### [S21] 官方产物逆向：2.1.353 二进制里的插件状态机字符串
- **类型**：官方产物（CLI 二进制）逆向 ｜ **可信度**：T2（官方产物，但语义需推断）
- **地址**：`file:///Users/senfeng.zhou/.local/share/claude/versions/2.1.353`（Mach-O arm64，只读 `strings`）
- **版本**：2.1.353；抓取 2026-12-19
- **支撑结论**：Q1（未记载文件）、Q3（官方会改写/裁剪记录、完整性校验）、未决问题
- **关键原文**（逐字）：
  > `Syncing installed_plugins.json with enabledPlugins from all settings.json files`
  > `Skipping the enabled-plugins sync: installed_plugins.json holds what this build cannot read, so it is left as it is`
  > `...before this write drops them from installed_plugins.json`
  > `reconciler: failed to load known_marketplaces.json, treating as empty`
  > `installed_plugins.json doesn't exist, returning empty V2 object`
  > `Converted installed_plugins.json from V1 to V2 format (migrate-single-file`
  > `enabled plugin: its folder cannot be hashed` / `its install record names no commit, or pins are off` / `its folder is not the commit its record names` / `the copy it fetched earned no hash`
  > `plugin-directory-bindings.json in the plugins folder could not be used or written (unreadable, a symbolic link or not a file, over 1 MB, damaged, or written by a newer Claude Code)`
  > `installPluginsForHeadless: not recording enabled plugins: CLAUDE_CODE_SYNC_PLUGIN_INSTALL is set, so a full load follows`
  > `Refusing to write into symlinked directory:` / `Resolve the symlink and pass the real target path explicitly.`
- **备注**：这些字符串证明「官方会主动改写并可能丢弃记录」「known_marketplaces 读不到时静默按空处理」「存在 hash/commit 校验提示」，但**触发条件与后果官方文档未记载**，只能作为风险提示，不能当硬约束。`blocklist.json` 在该二进制里 0 命中。

### [S22] 社区项目：clausona（多 profile 插件同步）
- **类型**：开源项目 ｜ **可信度**：T4 ｜ **主代理未复核**（子代理回传）
- **地址**：https://github.com/larcane97/clausona ；机制文档 https://github.com/larcane97/clausona/blob/main/docs/how-it-works.md ；issue https://github.com/larcane97/clausona/issues/204
- **版本/页面日期**：v0.15.0-beta（2026-11-11）；issue #204 2026-10-19
- **支撑结论**：Q3、方案 C
- **关键原文**：
  > `plugins/` ← own directory: each entry links to `~/.claude/plugins/`, except the two JSON files that hold paths, kept as per-profile copies that a plugin install in any profile reaches
  > `claude plugin install` and `claude plugin update` reach only the profile they ran in. The other Claude profiles keep loading the version they had.（issue #204 标题与正文）
- **备注**：生态里唯一真正做跨 `CLAUDE_CONFIG_DIR` 插件同步的项目；它早期用整目录软链，后来改成「共享 cache + 每 profile 一份 JSON 副本并改写路径」——正好印证「复制 + 改写路径」这条路要自己维护一堆边界。

### [S23] 社区项目：Agmux（Rust + Tauri 2）
- **类型**：开源项目 ｜ **可信度**：T4 ｜ **主代理未复核**
- **地址**：https://github.com/zeno528/Agmux ；`src-tauri/src/services/plugins/claude.rs`、`cli.rs`、`paths.rs`
- **版本/页面日期**：2026-12-15 最后提交；作者标注基于 2026-10-17 对 claude 2.1.302 的实测
- **支撑结论**：方案 C、难点「CLI 封装」
- **关键原文**：
  > 全部经 `claude plugin` 官方子命令（--json）驱动，不读写 CLI 的内部文件（installed_plugins.json / catalog 缓存只归 CLI 管）。
  > `list` 的 `enabled` 是「user 闸 && cwd 项目闸」合并后的有效值（同插件所有行同值），不是每行 scope 的开关
  > `plugin list` 实测并非纯本地读 … 闲置后首跑 34.7s 出正确结果、随后亚秒
  > 排水线程必须在轮询前启动：OS 管道缓冲只有几 KB～几十 KB … 只能等到超时被 kill
- **备注**：与 Octopus 同技术栈，做法可借鉴；但它 `claude_home` 写死 `~/.claude` 且不注入 `CLAUDE_CONFIG_DIR`，只管主环境，不能直接用。本机实测 `list` 是 0.5–0.6s，与「首跑 34.7s」不冲突（我们的环境没有需要刷新的 marketplace）。

### [S24] 社区项目：ccpm 的 V2 schema
- **类型**：开源项目 ｜ **可信度**：T4 ｜ **主代理未复核**
- **地址**：https://github.com/kaldown/ccpm ；`src/plugin/config.rs`
- **版本/页面日期**：2026-05-06 最后提交
- **支撑结论**：方案 C
- **关键原文**：
  > Plugin installation data is read from: `~/.claude/plugins/installed_plugins.json` (includes `projectPath` for project/local scopes) / `~/.claude/plugins/known_marketplaces.json`
- **备注**：Rust 的 V2 schema（`InstalledPlugins{version, plugins}` / `InstalledPluginEntry{scope, install_path, project_path, version, installed_at, last_updated, git_commit_sha, is_local}`）可作为解析参考；但它把目录写死 `home.join(".claude")`，不支持 `CLAUDE_CONFIG_DIR`。

### [S25] 社区项目：agent-config-manager
- **类型**：开源项目 ｜ **可信度**：T4 ｜ **主代理未复核**
- **地址**：https://github.com/SpatariuRares/agent-config-manager
- **版本/页面日期**：2026-12-18 最后提交
- **支撑结论**：方案 C
- **关键原文**：
  > Removes a plugin through the official CLI, which owns the plugin files. There is no undo: the CLI deletes the plugin's files, so the way back is `claude plugin install <id>`.
- **备注**：读 JSON 出列表、写入/卸载一律走官方 CLI——与本报告推荐的分法一致。

### [S26] 官方 issue #82272：软链共享 plugins 触发 corrupted installLocation
- **类型**：官方 issue（含维护者回复） ｜ **可信度**：T3 ｜ **主代理已复核**（WebFetch 打开原文）
- **地址**：https://github.com/anthropics/claude-code/issues/82272
- **版本/页面日期**：2026-07-29 提交（v2.1.220）；2026-08-25 维护者复现；2026-10-19 被 stale bot 关为 not planned
- **支撑结论**：Q2、阻塞项 1
- **关键原文**：
  > `claude plugins marketplace update <name>` validates each marketplace's recorded `installLocation` by **string-prefix comparison** against the current `CLAUDE_CONFIG_DIR`, without resolving symlinks (`realpath`).
  > corrupted installLocation (/Users/ved/.claude/plugins/marketplaces/claude-plugins-official) — expected a path inside /Users/ved/.claude-v/plugins/marketplaces
  > bcherny（Collaborator，2026-08-25）：Reproduced on v2.1.233 (Linux). … So the validation is comparing path strings without resolving symlinks, and a shared plugins directory across profiles has no state that passes validation from both sides. Marking as reproduced.
  > The error's suggested remediation — `marketplace remove` + re-add — **silently deletes every installed plugin of that marketplace** … In my case that wiped 19 plugins
- **备注**：issue 状态是 not planned（被 bot 关掉，社区在 #87647 投诉），维护者已复现但未修。对 Octopus 的意义：软链共享 plugins 目录是「官方已知有 bug 且不会修」的形态，同步逻辑绝不能调用 `marketplace remove`。

### [S27] 官方 issue #55594：跨机器复制后插件全部加载失败
- **类型**：官方 issue ｜ **可信度**：T4 ｜ **主代理未复核**
- **地址**：https://github.com/anthropics/claude-code/issues/55594
- **版本/页面日期**：2026-05-02，v2.1.126，closed as not planned
- **支撑结论**：Q3
- **关键原文**：
  > all plugins fail to load with errors like: `✘ typescript-lsp @ claude-plugins-official (user)` / `Plugin "typescript-lsp" not found in marketplace "claude-plugins-official"`
  > `"installPath": "/home/hostuser/.claude/plugins/cache/claude-plugins-official/typescript-lsp/1.0.0"`
- **备注**：workaround 是 `sed` 批量替换两个 JSON 与 settings.json 里的路径——即「复制必须改路径」。

### [S28] 官方 issue #92645：插件安装只作用于单个 CLAUDE_CONFIG_DIR
- **类型**：官方 issue ｜ **可信度**：T3 ｜ **主代理已复核**
- **地址**：https://github.com/anthropics/claude-code/issues/92645
- **版本/页面日期**：2026-09-07 提交（v2.1.263）；2026-11-12 被 stale bot 关为 not planned
- **支撑结论**：Q2、方案对比
- **关键原文**：
  > Plugin installs are scoped to a single `CLAUDE_CONFIG_DIR`. There is no `user`-wide (machine-wide) scope that spans multiple config dirs
  > `plugin install` writes `installed_plugins.json`, `known_marketplaces.json`, and `cache/` under the active `CLAUDE_CONFIG_DIR/plugins/` only. `--scope` accepts `user | project | local`, and `user` means "this config dir".
  > **The only workaround is a junction/symlink of the whole `plugins/` dir** into every profile. That works, but it is exactly the setup that trips the `installLocation` validation reported in #82272 and #85325
- **备注**：与本机实测（S4 隔离、S11 软链写穿）完全吻合；官方明确「没有跨配置目录的插件 scope」，所以「同步」只能逐环境安装。

### [S29] 官方 issue #69626：短命非交互进程安装的插件被 in-use sweep 剪掉
- **类型**：官方 issue ｜ **可信度**：T4 ｜ **主代理未复核**
- **地址**：https://github.com/anthropics/claude-code/issues/69626
- **版本/页面日期**：2026-06-19；2026-08-01 closed as not planned
- **支撑结论**：未决问题
- **关键原文**：
  > A plugin that is installed and enabled **programmatically** (via `claude plugin install` run from a short-lived, non-interactive process — a script, CI step, or a background daemon) is silently removed by Claude Code's periodic plugin **in-use sweep**
  > The plugin disappears from all three of: `~/.claude/settings.json` → `enabledPlugins` … `extraKnownMarketplaces` … `~/.claude/plugins/installed_plugins.json` … leaving `~/.claude/plugins/known_marketplaces.json` behind
- **备注**：这条正好命中「GUI spawn claude plugin install」的场景。**未在 2.1.353 上复验**（本机实测只看到 `.last_inuse_sweep` 文件被创建），需按报告第 8 节建议做长周期验证。

### [S30] 官方 issue #75392：install 覆盖 `installed_plugins.json`（已修）
- **类型**：官方 issue ｜ **可信度**：T4 ｜ **主代理未复核**
- **地址**：https://github.com/anthropics/claude-code/issues/75392
- **版本/页面日期**：2026-07-07，v2.1.195，closed as completed
- **支撑结论**：未在正文引用（背景）
- **关键原文**：
  > Each call to `claude plugin install <plugin> --scope project` overwrites `~/.claude/plugins/installed_plugins.json` with a fresh single-entry file
- **备注**：未采用原因：已在旧版本修复，且本机 2.1.353 实测 install 是合并写入（S9/S12 中两次安装共存）。保留作为「不要手写这个文件」的背景。

### [S31] 官方 issue #97264 / #106500：cwd=$HOME 时多写 project 记录 + 软链写入被拒
- **类型**：官方 issue ｜ **可信度**：T4 ｜ **主代理未复核**
- **地址**：https://github.com/anthropics/claude-code/issues/97264 ；https://github.com/anthropics/claude-code/issues/106500
- **版本/页面日期**：2026-09-25（v2.1.282/2.1.274）；2026-11-01（v2.1.316）
- **支撑结论**：难点「CLI 封装」
- **关键原文**：
  > When `CLAUDE_CONFIG_DIR` points anywhere other than `~/.claude` and Claude Code starts with cwd = `$HOME`, it treats `~/.claude/settings.json` as `$HOME`'s project settings.（#97264）
  > `plugin uninstall --scope project` and `plugin disable --scope project` fail with SymlinkWriteRefusedError ("Refusing to write into symlinked directory: $H/.claude")（#106500）
- **备注**：Octopus 起 `claude plugin` 子进程时要显式指定 cwd，避免落在 `$HOME`。

### [S32] 官方 issue #114745：1 MiB 上限与软链共享可行
- **类型**：官方 issue ｜ **可信度**：T4 ｜ **主代理未复核**
- **地址**：https://github.com/anthropics/claude-code/issues/114745
- **版本/页面日期**：2026-12-07
- **支撑结论**：未在正文引用（背景）
- **关键原文**：
  > Several `CLAUDE_CONFIG_DIR`s here share this plugins dir through a symlink; no plugin has two records for the same scope and path, so that does not multiply them.
  > `[ERROR] Failed to load installed plugins from disk: no plain file under the cap`
- **备注**：未采用原因：与本报告结论不冲突（软链共享在记录层可行，但 marketplace update 会报 corrupted installLocation，见 S26）。1 MiB 上限提示「不要把大文件塞进 installed_plugins.json」。

### [S33] 官方 issue #109480：claude.ai 插件同步在非默认 config dir 不工作
- **类型**：官方 issue ｜ **可信度**：T4 ｜ **主代理未复核**
- **地址**：https://github.com/anthropics/claude-code/issues/109480
- **版本/页面日期**：2026-11-13，v2.1.323，closed
- **支撑结论**：做不了的部分
- **关键原文**：
  > Plugin sync from claude.ai never runs when CLAUDE_CONFIG_DIR points to a non-default folder.
  > `claude plugin marketplace add --claudeai claudeai-organization-library` fails with "claude.ai marketplaces are not available here — sign in to claude.ai (claude /login) with plugin sync on"
- **备注**：这条只有 T4 证据，判「做不了」时另有 T2 支撑（`@synced` 插件无 marketplace、无安装记录，S17）。

### [S34] 官方 issue #112096：`known_marketplaces.json` 0 字节永不修复
- **类型**：官方 issue ｜ **可信度**：T4 ｜ **主代理未复核**
- **地址**：https://github.com/anthropics/claude-code/issues/112096
- **版本/页面日期**：2026-11-25，v2.1.331
- **支撑结论**：Q3
- **关键原文**：
  > `claude plugin marketplace list`: `Failed to load marketplace configuration: JSON Parse error: Unexpected EOF`
  > A session (interactive and `claude -p`): no message. The file is still 0 bytes after later sessions.
- **备注**：与 S21 的「读不到按空处理」一致——手写/复制 `known_marketplaces.json` 写坏的后果是静默降级而非显式报错。

## 台账纪律自查

- 正文每个 `[S编号]` 在台账里都有对应条目；台账里 S30、S32 标注为「未在正文引用」。
- 本项目代码作为证据时地址写到 `file:line`，并注明是当前工作区状态。
- 摘录保持原文语言（英文原文照抄，中文原文照抄），解释写在「备注」。
- 社区条目中只有 S26、S28 由主代理亲自打开原文复核，其余标注「主代理未复核」，正文引用时已按此口径使用。
