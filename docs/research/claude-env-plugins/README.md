# claude-env-plugins 调研结论

> 调研日期：2026-12-19 ｜ 深度：deep ｜ 关键版本：Claude Code CLI 2.1.353（本机实测）、Octopus 0.8.1（Rust + Tauri 2 + React 18）

## 一句话结论

⚠️ **有条件可做** —— 「显示每个环境已装插件」直接可做；「从主环境同步到自定义环境」必须走 `claude plugin install`（实测非交互可用），不能靠复制目录，且必须先解决「自定义环境的 `plugins` 是指向主环境的软链」这个坑，否则同步会直接写进主环境。

## 推荐方案

**读：用 `CLAUDE_CONFIG_DIR=<dir> claude plugin list --json`（或直读 `<dir>/plugins/installed_plugins.json` 兜底）；写：逐个 `claude plugin marketplace add`（按需）+ `claude plugin install <id> --scope user --json -y`**。

- 选它的理由：这是官方唯一受支持的安装路径，实测在自定义配置目录下完全隔离、非交互可跑、幂等、失败有结构化错误码 [S9][S10][S12]；复制目录方案实测会把安装记录指回源环境 [S5]，社区已有多起踩坑 [S22][S26][S27]。
- 放弃了什么：装到目标环境的是 marketplace **当前**版本，不保证与主环境记录版本一致；插件的 `pluginConfigs`/Keychain 密钥与 `data/` 持久数据不会跟着走 [S17][S20]。
- 工作量量级：后端新增一个模块（只读枚举 + 命令执行器 + 结果 DTO）+ 前端列表与同步按钮。依据：现有 `claude_env.rs` 已有 DTO/原子写/命令注册全套范式可抄 [S15]，主要新增是「带环境变量跑外部 CLI 并解析 JSON」这层封装（项目里目前没有现成的）[S15]。

## 开工前必须先解决

| 级别 | 事项 | 说明 | 证据 |
|---|---|---|---|
| 阻塞 | 目标环境 `plugins` 是软链时必须拦截 | Octopus 的 symlink 模式会把 `plugins` 建成指向主环境的软链（本机 `~/.claude-ds` 就是），此时在自定义环境里跑 install 会**写进主环境**的 `installed_plugins.json` 与 `cache/`。同步前必须检测并拒绝/提示 | [S11][S14][S15] |
| 阻塞 | 目标环境必须先声明 marketplace | `install <id>@<mkt>` 在目标环境没这个 marketplace 时直接失败（rc=1，`failureCode: not_found`）。要按主环境 `known_marketplaces.json` / `extraKnownMarketplaces` 还原 source 后先 `marketplace add` | [S9][S10][S18] |
| 高成本 | 「已安装 / 已启用 / 共享 / 指向别的环境 / 有记录没文件」五种状态要分清 | `list` 只读记录、不校验 `installPath` 是否存在；软链环境与主环境共用同一份安装记录但 `settings.json` 独立（本机：主环境装 4 启用 2，`.claude-ds` 装 4 启用 4） | [S3][S8][S14] |
| 高成本 | 外部 CLI 调用封装 | 要处理：找 `claude` 可执行文件、非 TTY、超时（clone 默认 120s）、stdout 只取最后一行 JSON、argv 注入防护、Windows | [S15][S18][S20][S23] |

## 做不了的部分

- **「直接复制插件目录/JSON 且不改路径」做不了** —— 硬约束：官方定义 `installPath`/`installLocation` 是绝对路径、会话按记录加载 [S17]；实测复制后记录仍指向源环境 [S5]，源环境一删就坏。
- **用 `install` 同步 `@synced`（claude.ai 同步）插件做不了** —— 硬约束：官方说明这类插件「没有 marketplace、没有安装记录」[S17]，不存在可安装的 id。
- `@skills-dir` / `@inline` / project-local scope 的插件不在「环境级同步」范围内 —— 官方定义它们不属于 marketplace 安装 [S17][S18]。

## 证据充分度

核心结论全部有 T1（本机实测）或 T2（官方文档，主代理逐页打开核对）支撑：隔离性 [S4]、复制后果 [S5][S6][S7][S8]、非交互安装 [S9][S10][S12]、软链写穿 [S11]。仍是证据不足的两点：改写路径后**会话能否真正加载**（未验证）、**in-use sweep 是否会剪掉 GUI 短命进程装的插件**（社区 issue 已 closed as not planned，未在 2.1.353 上复验）。

## 详细

- [完整报告](report.md)
- [证据台账](sources.md)
