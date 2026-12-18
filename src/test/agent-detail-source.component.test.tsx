import { render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import AgentDetail from "@/components/pages/AgentDetail";
import { bridge } from "./tauriBridge";

/**
 * 详情页必须标明每个技能来自公共目录 `~/.agents/skills` 还是该 Agent 的私有 skills 根
 * （openspec add-global-skills-dir / 「Agent 可见技能按公共目录与私有目录合并去重」）。
 */

function agentDetail(
  skills: Array<Record<string, unknown>>,
  externalSkills: Array<{ id: string; title: string }> = [],
) {
  return {
    name: "codex",
    displayName: "Codex",
    icon: "Co",
    found: true,
    installPaths: ["~/.nvm/versions/node/v22/bin/codex"],
    configDirs: ["~/.codex"],
    configDir: "~/.codex",
    mcpFile: "~/.codex/config.toml",
    settingsFile: null,
    promptFile: null,
    mcpSupported: true,
    skillsSupported: true,
    mcps: [],
    skills,
    externalSkills,
  };
}

function install(detail: ReturnType<typeof agentDetail>) {
  bridge.invoke = async (cmd: string) => {
    switch (cmd) {
      case "get_agent_detail":
        return detail;
      default:
        return null;
    }
  };
}

function renderDetail() {
  return render(<AgentDetail name="codex" displayName="Codex" onBack={() => {}} />);
}

describe("Agent 详情页的 Skills 来源标注", () => {
  beforeEach(() => {
    bridge.reset();
  });

  it("公共目录来的技能标「公共目录」，私有目录的标「私有目录」", async () => {
    install(
      agentDetail([
        {
          id: "only-shared",
          title: "Only Shared",
          description: "",
          path: "/home/u/.agents/skills/only-shared",
          source: "shared",
        },
        {
          id: "only-own",
          title: "Only Own",
          description: "",
          path: "/home/u/.codex/skills/only-own",
          source: "own",
        },
      ]),
    );

    renderDetail();

    const sharedRow = (await screen.findByText("Only Shared")).closest(".agent-detail-item");
    const ownRow = screen.getByText("Only Own").closest(".agent-detail-item");
    expect(sharedRow).not.toBeNull();
    expect(ownRow).not.toBeNull();

    expect(within(sharedRow as HTMLElement).getByText("公共目录")).toBeTruthy();
    expect(within(ownRow as HTMLElement).getByText("私有目录")).toBeTruthy();
    // 来源标签不能串到另一行
    expect(within(ownRow as HTMLElement).queryByText("公共目录")).toBeNull();
    expect(within(sharedRow as HTMLElement).queryByText("私有目录")).toBeNull();
  });

  it("两处同名时按后端给的来源只显示一次，且以私有目录为准", async () => {
    install(
      agentDetail([
        {
          id: "dup",
          title: "Dup Skill",
          description: "",
          path: "/home/u/.codex/skills/dup",
          source: "own",
        },
      ]),
    );

    renderDetail();

    const row = (await screen.findByText("Dup Skill")).closest(".agent-detail-item");
    expect(within(row as HTMLElement).getByText("私有目录")).toBeTruthy();
    expect(screen.queryByText("公共目录")).toBeNull();
  });

  it("私有目录里不属于技能库的外部技能只给折叠提示，不计入计数", async () => {
    install(
      agentDetail(
        [
          {
            id: "ours",
            title: "Ours",
            description: "",
            path: "/home/u/.claude/skills/ours",
            source: "own",
          },
        ],
        [
          { id: "uni-memory", title: "uni-memory" },
          { id: "openspec", title: "openspec" },
        ],
      ),
    );

    renderDetail();

    // 标题只算纳管技能：外部条目不得把计数灌大
    expect(await screen.findByText(/Skills（1）/)).toBeTruthy();
    expect(screen.getAllByText("另有 2 个外部技能未纳入管理")).toHaveLength(1);
    // 文案必须指向真实存在的入口：「外部技能」面板只扫公共目录，私有目录要导入只能走本地导入
    expect(screen.getByText(/要纳管请到「Skills」页点「添加 Skill」→「本地导入」/)).toBeTruthy();
  });
});
