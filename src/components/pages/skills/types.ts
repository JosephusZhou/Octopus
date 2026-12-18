/** SkillsManage 页的类型定义（从页面组件抽出，供页面与 api 层共享）。 */

export type SkillSource = "local" | "github" | "gitcode";

export interface SkillRecord {
  id: string;
  title: string;
  description: string;
  source: SkillSource;
  repoUrl: string;
  githubOwner: string;
  githubRepo: string;
  githubPath: string;
  localPath: string;
  tag: string;
  /** 直接安装在各自专用 skills 目录里的 Agent；不含仅因读公共目录而可见的 Agent */
  appliedAgents: string[];
  /** 本应用是否已把该技能应用到公共目录 ~/.agents/skills（只看是否为指向技能库的软链） */
  globalApplied: boolean;
  /** 全局已装时，仍在私有目录里留着副本的 Agent（可手动合并） */
  duplicateCopies?: string[];
  /** 公共目录里有同名条目但不是本应用安装的（真实目录 / 指向别处的软链） */
  sharedForeignEntry?: boolean;
  createdAt: number;
  updatedAt: number;
  updateAvailable: boolean;
  version?: string;
}

export interface SkillDuplicateConflict {
  name: string;
  importVersion: string;
  existingId: string;
  existingVersion: string;
  existingSource: SkillSource;
}

export interface SkillDuplicateCheckResult {
  ok: boolean;
  conflicts: SkillDuplicateConflict[];
  /** 同一批内重复的技能名；导入时只保留第一个。 */
  batchDuplicates: string[];
  totalDetected: number;
  message: string;
}

export interface ExportDuplicateConflict {
  skillId: string;
  title: string;
  libraryVersion: string;
  targetVersion: string;
}

export interface ExportDuplicateCheckResult {
  ok: boolean;
  conflicts: ExportDuplicateConflict[];
  targetDir: string;
  message: string;
}

export interface AgentResult {
  name: string;
  display_name: string;
  icon: string;
  found: boolean;
}

export interface SkillsListResult {
  skills: SkillRecord[];
  libraryPath: string;
  message: string;
}

export interface SniffPreviewItem {
  key: string;
  directory: string;
  title: string;
  description: string;
  sourcePath: string;
  foundAgents: string[];
  status: "import" | "skip_exists" | string;
  statusLabel: string;
}

export interface SniffPreviewResult {
  ok: boolean;
  items: SniffPreviewItem[];
  scannedAgents: number;
  total: number;
  importable: number;
  skipExists: number;
  message: string;
}

export interface SniffImportResult {
  ok: boolean;
  imported: number;
  skipped: number;
  failed: number;
  skills: SkillRecord[];
  message: string;
  errors: string[];
}

export interface SkillUpdateCheckResult {
  skills: SkillRecord[];
  checked: number;
  updates: number;
  message: string;
}

export interface SkillActionResult {
  ok: boolean;
  skill: SkillRecord | null;
  message: string;
  /** 非致命失败项（如删除后副本清理失败），逐条可展示。 */
  errors: string[];
}

export interface SkillApplyResult {
  ok: boolean;
  skill: SkillRecord | null;
  linked: number;
  unlinked: number;
  message: string;
  errors: string[];
  /** 公共目录 / Agent 私有目录已有非本应用安装的同名条目时返回；此时本次调用没有写盘 */
  pendingConflicts: SharedConflict[];
}

/** 公共目录里不属于技能库的技能（只读展示，可逐条导入） */
export interface ExternalSharedSkill {
  id: string;
  title: string;
  description: string;
  /** 公共目录中的绝对路径（展示时需脱敏） */
  path: string;
}

/**
 * 公共目录 / 私有目录里一个已存在条目的形态。
 *
 * `ownedCopy` 是「本应用用完整复制装的目录」（带所有权标记），它永远不会出现在
 * `SharedConflict` 里——自己的副本不构成冲突；列出来只是让类型与后端契约完整对齐。
 */
export type SharedEntryKind = "missing" | "managedLink" | "foreignLink" | "realEntry" | "ownedCopy";

export interface SharedConflict {
  id: string;
  title: string;
  kind: SharedEntryKind;
  path: string;
  /** 真实目录里的直接条目数（软链为 0） */
  fileCount: number;
  /** 冲突出现在某个 Agent 的私有 skills 目录时，是该 Agent 的注册名；公共目录为 undefined */
  agent?: string;
  /** 同上，Agent 展示名，供界面直接显示 */
  agentDisplay?: string;
}

// 与后端 agent_skills_targets 中 supported=false 对齐：这些 Agent 无标准全局 Skills 目录
export const SKILL_UNSUPPORTED_AGENTS = new Set<string>(["claude-desktop"]);

// 批量操作（删除 / 复制 / 应用）的统一聚合返回，skills 为刷新后的整表
export interface BatchSkillResult {
  ok: boolean;
  succeeded: number;
  failed: number;
  skipped: number;
  skills: SkillRecord[];
  message: string;
  errors: string[];
  /** 批量更新时远端仓库已找不到（被移动/删除）的技能，供弹窗勾选删除 */
  missingUpstream?: RepoChangeRemoved[];
  /** 批量应用到全局时，公共目录里的同名冲突；非空表示本次没有写盘 */
  pendingConflicts?: SharedConflict[];
}

export type BatchApplyMode = "add" | "replace";
export type SkillInstallMode = "link" | "copy";

/* ===== 仓库差异：远端新增 / 远端已移除 ===== */

export interface RepoChangeInstall {
  agent: string;
  path: string;
  /** true = 软链接；false = 完整复制的真实目录 */
  link: boolean;
}

export interface RepoChangeAdded {
  /** 技能身份（frontmatter name，否则目录名）小写 */
  key: string;
  title: string;
  description: string;
  version: string;
  /** 技能目录在仓库内的相对路径 */
  repoPath: string;
  source: SkillSource;
  owner: string;
  repo: string;
  repoUrl: string;
  hostLabel: string;
  existsInLibrary: boolean;
}

export interface RepoChangeRemoved {
  /** 技能库目录 id */
  skillId: string;
  title: string;
  description: string;
  version: string;
  source: SkillSource;
  owner: string;
  repo: string;
  repoUrl: string;
  hostLabel: string;
  localPath: string;
  appliedAgents: string[];
  installations: RepoChangeInstall[];
}

export interface RepoChangeGroup {
  source: SkillSource;
  owner: string;
  repo: string;
  repoUrl: string;
  hostLabel: string;
  added: RepoChangeAdded[];
  removed: RepoChangeRemoved[];
}

export interface SkillRepoChangesResult {
  ok: boolean;
  groups: RepoChangeGroup[];
  addedCount: number;
  removedCount: number;
  checkedRepos: number;
  failedRepos: string[];
  message: string;
}

/** 勾选导入的一个远端新增候选 */
export interface RepoCandidateInput {
  source: SkillSource;
  owner: string;
  repo: string;
  repoUrl: string;
  path: string;
}
