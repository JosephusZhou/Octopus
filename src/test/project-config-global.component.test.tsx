import { StrictMode } from "react";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import ProjectConfig from "@/components/pages/ProjectConfig";
import { bridge } from "./tauriBridge";

/**
 * 项目级「全局」入口（openspec add-global-skills-dir 任务 5.3 / 5.4）：
 * - 勾「技能全局」后请求必须带 skillsGlobal，且不引入新的写盘 command；
 * - 已在全局生效的技能在选择弹窗里带提示，其它技能不带。
 */

function skillOption(overrides: Record<string, unknown> = {}) {
  return {
    id: "demo",
    title: "Demo Skill",
    description: "",
    tag: "",
    source: "local",
    repoUrl: "",
    githubOwner: "",
    githubRepo: "",
    globalApplied: false,
    ...overrides,
  };
}

function installHandlers(skills: Array<Record<string, unknown>>) {
  bridge.invoke = async (cmd: string) => {
    switch (cmd) {
      case "get_mcp_servers":
        return [];
      case "list_skills":
        return { skills, libraryPath: "~/.octopus/skills", message: "" };
      case "pick_project_folder":
        return "/tmp/proj-test";
      case "check_project_config_exists":
        return { existing: [] };
      case "init_project_config":
        return { created: [], skipped: [], errors: [] };
      default:
        return null;
    }
  };
}

/** 打开「选择 Skills」弹窗并勾选指定技能，返回弹窗里的技能列表。 */
async function pickSkills(container: HTMLElement, titles: string[]) {
  const label = screen.getByText("选择 Skills（可选）");
  const group = label.closest(".form-group") as HTMLElement;
  const open = within(group).getByRole("button", { name: "选择" });
  await act(async () => {
    fireEvent.click(open);
  });

  // MCP 与 Skills 两个弹窗都在 DOM 里，只有当前打开的带 visible
  const dialog = await waitFor(() => {
    const el = container.querySelector(".modal-overlay.visible .skill-pick-modal")
      ? (container.querySelector(".modal-overlay.visible") as HTMLElement)
      : null;
    expect(el, "技能选择弹窗应已展开").toBeTruthy();
    return el as HTMLElement;
  });
  const list = dialog.querySelector(".mcp-pick-list") as HTMLElement;
  for (const title of titles) {
    const card = within(list).getByText(title).closest(".mcp-card") as HTMLElement;
    await act(async () => {
      fireEvent.click(card);
    });
  }
  return { dialog, list };
}

/** 关闭技能选择弹窗（同名「完成」按钮在 MCP 弹窗里也有一个）。 */
async function closeSkillsDialog(dialog: HTMLElement) {
  await act(async () => {
    fireEvent.click(within(dialog).getByRole("button", { name: "完成" }));
  });
}

async function setup(skills: Array<Record<string, unknown>>) {
  installHandlers(skills);
  const utils = render(
    <StrictMode>
      <ProjectConfig />
    </StrictMode>,
  );
  // 选目录
  const pickDir = utils.container.querySelector('[data-tooltip="选择目录"]') as HTMLElement;
  await act(async () => {
    fireEvent.click(pickDir);
  });
  await waitFor(() =>
    expect((screen.getByPlaceholderText(/选择项目目录/) as HTMLInputElement).value).toBe(
      "/tmp/proj-test",
    ),
  );
  return utils;
}

function lastPayload(cmd: string) {
  const calls = bridge.calls.filter((c) => c.cmd === cmd);
  return calls.length ? calls[calls.length - 1].payload : null;
}

describe("项目级「技能全局」", () => {
  beforeEach(() => {
    bridge.reset();
  });

  it("勾上后检查与初始化请求都带 skillsGlobal=true，且不新增写盘 command", async () => {
    const { container } = await setup([skillOption()]);
    const { dialog } = await pickSkills(container, ["Demo Skill"]);
    await closeSkillsDialog(dialog);

    const globalCheck = (await waitFor(() => {
      const el = container.querySelector(".proj-global-check input");
      expect(el, "勾了技能后应出现「技能全局」").toBeTruthy();
      return el as HTMLInputElement;
    })) as HTMLInputElement;
    expect(globalCheck.checked).toBe(false);

    await act(async () => {
      fireEvent.click(globalCheck);
    });
    expect(globalCheck.checked).toBe(true);

    // 至少选一个 Agent（前端要求），然后初始化
    await act(async () => {
      fireEvent.click(screen.getByText("Claude Code").closest("button") as HTMLElement);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "初始化" }));
    });

    await waitFor(() => expect(lastPayload("init_project_config")).toBeTruthy());
    expect(lastPayload("check_project_config_exists")!.skillsGlobal).toBe(true);
    expect(lastPayload("init_project_config")!.skillsGlobal).toBe(true);
    // 技能实体仍走已有的 init 入口，没有新 command
    expect(bridge.commands()).not.toContain("install_skill_to_global");
  });

  it("不勾「技能全局」时请求里 skillsGlobal=false", async () => {
    const { container } = await setup([skillOption()]);
    const { dialog } = await pickSkills(container, ["Demo Skill"]);
    await closeSkillsDialog(dialog);
    await act(async () => {
      fireEvent.click(screen.getByText("Claude Code").closest("button") as HTMLElement);
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "初始化" }));
    });

    await waitFor(() => expect(lastPayload("init_project_config")).toBeTruthy());
    expect(lastPayload("check_project_config_exists")!.skillsGlobal).toBe(false);
    expect(lastPayload("init_project_config")!.skillsGlobal).toBe(false);
  });
});

describe("项目级技能列表的「已在全局生效」提示", () => {
  beforeEach(() => {
    bridge.reset();
  });

  it("只在 globalApplied 的技能上出现", async () => {
    const { container } = await setup([
      skillOption({ id: "g", title: "Global Skill", globalApplied: true }),
      skillOption({ id: "l", title: "Local Only Skill", globalApplied: false }),
    ]);
    const { list } = await pickSkills(container, []);

    const globalCard = within(list).getByText("Global Skill").closest(".mcp-card") as HTMLElement;
    const plainCard = within(list)
      .getByText("Local Only Skill")
      .closest(".mcp-card") as HTMLElement;

    expect(within(globalCard).getByText("已在全局生效")).toBeTruthy();
    expect(within(plainCard).queryByText("已在全局生效")).toBeNull();
    // 整个列表里只出现一次
    expect(within(list).getAllByText("已在全局生效")).toHaveLength(1);
  });
});
