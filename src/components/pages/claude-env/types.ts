/** ClaudeEnv 页的类型定义（从页面组件抽出，供页面与 api 层共享）。 */

export interface ClaudeEnvironment {
  id: string;
  name: string;
  slug: string;
  configDir: string;
  aliasName: string;
  isDefault: boolean;
  source: string;
  notes: string;
  aliasInstalled: boolean;
  dirExists: boolean;
  hasSettings: boolean;
  hasSkills: boolean;
  skillCount?: number;
  // 已安装插件数：安装记录里出现的标识，按标识去重、排除 @builtin。
  pluginCount: number;
  // 已启用插件数：设置文件里启用、且属于已安装集合的标识数。
  enabledPluginCount: number;
  skillsSyncStatus?: string;
  hasAgents: boolean;
  mcpSyncStatus?: string;
  mcpServerCount?: number;
  globalMcpServerCount?: number;
  // 全局 MCP 文件真实路径；展示前须 formatDisplayPath。
  globalMcpPath?: string;
  mcpServerNames?: string[];
  skillNames?: string[];
  // settings.json → env 节点实时读取（不入库），缺失为空串。
  baseUrl: string;
  // 列表接口出于安全不回传明文 token，此字段恒为空；编辑时经 get_claude_env_secret 拉取。
  apiKey: string;
  hasApiKey: boolean;
  model: string;
  // 四档模型覆盖（haiku/sonnet/opus/fable）：仅保留与主模型不同的档位值供编辑回填。
  modelTiers: Record<string, string>;
  // 关联的供应商 ID（空串=未关联）。供应商更新时自动反向同步。
  providerId: string;
  createdAt: number;
  updatedAt: number;
}

export interface ClaudeEnvCandidate {
  path: string;
  suggestedName: string;
  suggestedSlug: string;
  suggestedAlias: string;
  hasSettings: boolean;
  hasSkills: boolean;
  hasAgents: boolean;
}

/** 单个已安装插件（后端只读状态文件得出，不含任何"共享"标记）。 */
export interface ClaudeEnvPlugin {
  /** 插件标识，形如 `<name>@<marketplace>`。 */
  id: string;
  name: string;
  marketplace: string;
  version: string;
  scope: string;
  enabled: boolean;
  /** 安装记录指向的目录是否存在；false 即「记录无文件」。 */
  installPathExists: boolean;
  /** 安装记录指向的目录是否落在本环境插件根内；false 即「指向其他环境」。 */
  installPathInsideEnv: boolean;
  /** 记录里的绝对安装路径；展示前必须走 formatDisplayPath 脱敏。 */
  installPath: string;
}

export interface ClaudeEnvPluginsResult {
  ok: boolean;
  message: string;
  plugins: ClaudeEnvPlugin[];
}

/** 后端固定枚举：installed / already / failed / skipped。 */
export type ClaudeEnvPluginSyncStatus = "installed" | "already" | "failed" | "skipped";

export interface ClaudeEnvPluginSyncItem {
  pluginId: string;
  status: ClaudeEnvPluginSyncStatus;
  /** 官方失败码；后端没给（非零退出兜底 / 超时 / 起不来）时字段缺失。 */
  failureCode?: string;
  message: string;
}

export interface ClaudeEnvPluginSyncResult {
  ok: boolean;
  message: string;
  /** 本次同步是否解除了目标环境的插件目录链接。 */
  unlinkedPluginDir: boolean;
  results: ClaudeEnvPluginSyncItem[];
  /** 硬边界提示（marketplace 当前版本、选项/密钥/持久数据不跟随、解除链接说明）。 */
  notices: string[];
}

export interface ClaudeEnvSniffResult {
  candidates: ClaudeEnvCandidate[];
  message: string;
}

export interface ClaudeEnvShellStatus {
  /** @deprecated 使用 shellConfigPath；兼容旧字段名 */
  zshrcPath: string;
  /** @deprecated 使用 shellConfigExists */
  zshrcExists: boolean;
  /** shell 配置文件路径（zshrc / bash_profile / fish / PowerShell profile） */
  shellConfigPath?: string;
  shellConfigExists?: boolean;
  /** zsh / bash / fish / powershell */
  shellKind?: string;
  blockPresent: boolean;
  aliases: string[];
  preview: string;
  message: string;
}

export interface ClaudeEnvActionResult {
  ok: boolean;
  message: string;
  environment: ClaudeEnvironment | null;
}

export interface ClaudeEnvMcpSyncResult {
  ok: boolean;
  message: string;
  globalServerCount: number;
  globalServerNames: string[];
  results: Array<{
    id: string;
    name: string;
    ok: boolean;
    status: string;
    serverCount: number;
    message: string;
  }>;
}
