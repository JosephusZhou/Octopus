/**
 * Keep in sync with `src-tauri/src/project_config.rs` (`AGENT_SPECS`).
 * Backend is source of truth for paths; this list drives the picker UI only.
 * Excluded (same as Rust): claude-desktop.
 */
export type InitMode = "full" | "symlink";

/** How selected library skills are installed into `<repo>/.agents/skills`. */
export type SkillInstallMode = "link" | "copy";

/** MCP server draft written into per-agent project config files (matches Rust `McpDraft`). */
export interface McpServerDraft {
  title: string;
  type: string; // "stdio" | "http" | "sse"
  command: string;
  args: string[];
  env: Record<string, string>;
  url: string;
  headers: Record<string, string>;
}

/** Minimal skill option for the picker (subset of the skills-page SkillRecord). */
export interface SkillOption {
  id: string;
  title: string;
  description: string;
  tag: string;
  source: "local" | "github" | "gitcode";
  repoUrl: string;
  githubOwner: string;
  githubRepo: string;
  /** 该技能已应用到全局公共目录 ~/.agents/skills */
  globalApplied?: boolean;
}

export interface AgentConfigRequest {
  name: string;
}

export interface ExistingItem {
  path: string;
  isDir: boolean;
}

export interface CheckResult {
  existing: ExistingItem[];
}

export interface InitResult {
  created: string[];
  skipped: string[];
  errors: string[];
}

export interface AgentProjectInfo {
  name: string;
  displayName: string;
  rootFile: string | null;
  configDir: string;
}

export const AGENT_PROJECT_INFOS: AgentProjectInfo[] = [
  { name: "claude-code", displayName: "Claude Code", rootFile: null, configDir: ".claude" },
  { name: "codex", displayName: "Codex", rootFile: "AGENTS.md", configDir: ".codex" },
  { name: "antigravity", displayName: "Antigravity", rootFile: null, configDir: ".agents" },
  { name: "workbuddy", displayName: "WorkBuddy", rootFile: "AGENTS.md", configDir: ".workbuddy" },
  { name: "trae-cn", displayName: "TRAE CN", rootFile: "AGENTS.md", configDir: ".trae" },
  { name: "qoder-cn", displayName: "Qoder CN", rootFile: "AGENTS.md", configDir: ".qoder" },
  { name: "opencode", displayName: "OpenCode", rootFile: "AGENTS.md", configDir: ".opencode" },
  { name: "pi", displayName: "Pi", rootFile: "AGENTS.md", configDir: ".pi" },
  { name: "oh-my-pi", displayName: "Oh-My-Pi", rootFile: "AGENTS.md", configDir: ".omp" },
  { name: "omo", displayName: "OmO", rootFile: "AGENTS.md", configDir: ".omo" },
  {
    name: "minimax-code",
    displayName: "MiniMax Code",
    rootFile: "AGENTS.md",
    configDir: ".minimax",
  },
];
