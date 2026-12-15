# MiniMax Code 适配调研结论

> 调研日期：2026-12-15 ｜ 深度：standard ｜ 关键版本：MiniMax Code CLI（`@minimax-ai/code`）0.8.8；Desktop App 3.1.x（当前安装包 3.1.26）

## 一句话结论

✅ 可做 —— MiniMax Code 的配置都落在固定文件上：数据根 `~/.minimax`，全局 MCP `~/.minimax/mcp.json`，全局 Skills `~/.minimax/skills`，全局提示词 `~/.minimax/AGENTS.md`，模型配置 `~/.minimax/config.yaml`，项目级 `AGENTS.md` + `.mcp.json` + `.agents/skills`。在 Octopus 的 `agents.rs` 注册表加一条（外加项目级骨架、前端镜像与主配置打开）即可先跑通基础适配；模型配置要新写一个 YAML 后端，成本明显更高。

## 推荐方案

**方案 B：分阶段接入**。一期只做注册表 + 安装发现 + 全局 MCP / Skills / 提示词 + 项目级骨架；二期再评估模型配置。

- 选它的理由：一期全部能复用现有通用能力（`AgentSpec`、`JsonMcpServers`、`skills_roots`、`prompt_file`、`AGENT_SPECS`），改动集中在几处清单；模型配置的 `config.yaml` 还要处理文件锁、注释保留、0600 权限和备份/同步联动，风险与工作量都大得多 [S3][S18][S19]。
- 放弃了什么：一期上线后模型配置页暂时看不到 MiniMax Code，供应商绑定/同步也不能直接写给它。
- 工作量量级：一期是「注册表条目 + 若干清单分支」，改动 8~10 个已有文件，不新建模块；二期要新增一个模型配置后端，并改动 `ModelConfigAgent`、`provider_sync`、`backup` 和前端模型配置页 [S19]。

## 开工前必须先解决

| 级别 | 事项 | 说明 | 证据 |
|---|---|---|---|
| 高成本 | 模型配置写 `~/.minimax/config.yaml` | 文件含明文 API Key，mcode 自己用文件锁 + 保留注释方式写并收紧到 0600；直接整文件重写会丢用户配置或与 App 保存互相覆盖 | [S3][S18] |
| 高成本 | MCP 同名条目写入会覆盖 MiniMax 字段 | Octopus 现有 `apply_json_object_key` 对同名 server 是整体替换；MiniMax 用户通过 App 配置的 `enabled` / `description` / `timeout` 会被抹掉（`enabled: false` 会被意外启用） | [S2][S19] |

无阻塞项，可直接开工。

## 做不了的部分

未发现明确做不了的部分。

证据不足、需留意的点：

- 官方文档 `Skills` 页没有正文（抓取只有标题），Skills 目录结论全部来自官方仓库源码 [S7][S8]。
- Windows 公开版 Desktop App 安装目录没有官方文档逐字声明，依据是官方 issue 里带日志的复现记录 [S16]；Windows 静默安装参数未找到公开资料。

## 证据充分度

核心结论有 T1 实测（本机 npm 包 0.8.8 源码核对、`install.sh` / `install.ps1` 原文抓取）与 T2 官方仓库源码/官方文档/官方 Homebrew cask 支撑；Windows Desktop App 安装目录为 T3/T4（官方 issue 日志）。模型配置可代写有官方 BYOK 文档的明确"让 agent 改配置"指引 [S3]。

## 详细

- [完整报告](report.md)
- [证据台账](sources.md)
