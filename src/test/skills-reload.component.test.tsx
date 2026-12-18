import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import SkillsManage from "@/components/pages/SkillsManage";
import { bridge } from "./tauriBridge";

/**
 * 「重新读取」按钮：外部工具改了 `~/.agents/skills` 之后，用户不用退出 Skills 页
 * 就能把技能库列表与「外部技能」分区重新读一遍。
 */

const SKILL = {
  id: "demo",
  title: "Demo Skill",
  description: "",
  source: "local",
  repoUrl: "",
  githubOwner: "",
  githubRepo: "",
  githubPath: "",
  localPath: "/tmp/octopus/skills/demo",
  tag: "",
  appliedAgents: [] as string[],
  globalApplied: false,
  createdAt: 1,
  updatedAt: 1,
  updateAvailable: false,
  version: "",
};

describe("Skills 页的「重新读取」按钮", () => {
  beforeEach(() => {
    bridge.reset();
  });

  it("点一次就重新拉技能库与外部技能，外部技能分区随之出现", async () => {
    let external = [] as Array<Record<string, unknown>>;
    let listSkillsCalls = 0;

    bridge.invoke = async (cmd: string) => {
      switch (cmd) {
        case "get_cached_agents":
          return [];
        case "list_shared_skills_agents":
          return [];
        case "list_skills":
          listSkillsCalls += 1;
          return { skills: [SKILL], libraryPath: "~/.octopus/skills", message: "" };
        case "list_external_shared_skills":
          return external;
        default:
          return null;
      }
    };

    render(<SkillsManage />);

    // 初次加载：没有外部技能，分区不出现
    await screen.findByText("Demo Skill");
    expect(screen.queryByText(/外部技能（/)).toBeNull();
    expect(listSkillsCalls).toBe(1);

    // 模拟别的工具往 ~/.agents/skills 里装了一个技能
    external = [
      { id: "outside", title: "Outside Skill", description: "来自外部工具", path: "/x/outside" },
    ];

    await act(async () => {
      fireEvent.click(screen.getByLabelText("重新读取技能库"));
    });

    expect(await screen.findByText("外部技能（1）")).toBeTruthy();
    // 分区默认收起：展开后能看到刚被外部工具装进来的那条
    await act(async () => {
      fireEvent.click(screen.getByLabelText("展开外部技能"));
    });
    expect(screen.getByText("Outside Skill")).toBeTruthy();
    expect(listSkillsCalls).toBe(2);
    await waitFor(() => expect(screen.getByText("已重新读取技能库与公共目录")).toBeTruthy());
  });
});
