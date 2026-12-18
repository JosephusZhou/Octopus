import { StrictMode } from "react";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import SkillsManage from "@/components/pages/SkillsManage";
import { bridge } from "./tauriBridge";

function skillRecord(overrides: Record<string, unknown> = {}) {
  return {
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
    ...overrides,
  };
}

const OK_APPLY_RESULT = {
  ok: true,
  skill: null,
  linked: 1,
  unlinked: 1,
  message: "ok",
  errors: [] as string[],
  pendingConflicts: [],
};

/** 只实现本测试需要的 command；其余返回 null，让页面自己兜底。 */
function installHandlers(
  skill: ReturnType<typeof skillRecord>,
  applyHandler?: (payload: Record<string, unknown>) => unknown,
  batchHandler?: (payload: Record<string, unknown>) => unknown,
  mergeHandler?: (payload: Record<string, unknown>) => unknown,
) {
  bridge.invoke = async (cmd: string, payload: Record<string, unknown> = {}) => {
    switch (cmd) {
      case "list_skills":
        return { skills: [skill], libraryPath: "~/.octopus/skills", message: "" };
      case "get_cached_agents":
        return [
          { name: "codex", display_name: "Codex", icon: "Cx", found: true },
          { name: "claude-code", display_name: "Claude Code", icon: "Cc", found: true },
        ];
      case "list_shared_skills_agents":
        return ["codex"];
      case "list_external_shared_skills":
        return [];
      case "apply_skill_to_agents":
        return applyHandler ? applyHandler(payload) : OK_APPLY_RESULT;
      case "batch_apply_skills_to_agents":
        return batchHandler ? batchHandler(payload) : OK_BATCH_RESULT;
      case "merge_skill_copy_into_shared":
        return mergeHandler
          ? mergeHandler(payload)
          : { ok: true, skill: null, message: "ok", errors: [] };
      default:
        return null;
    }
  };
}

const OK_BATCH_RESULT = {
  ok: true,
  succeeded: 1,
  failed: 0,
  skipped: 0,
  skills: [skillRecord()],
  message: "ok",
  errors: [] as string[],
  pendingConflicts: [] as unknown[],
};

const CONFLICT = {
  id: "demo",
  title: "Demo Skill",
  kind: "realEntry",
  path: "~/.agents/skills/demo",
  fileCount: 3,
};

/** 冲突发生在某个 Agent 自己的 skills 目录（不是公共目录）。 */
const PRIVATE_CONFLICT = {
  id: "demo",
  title: "Demo Skill",
  kind: "realEntry",
  path: "~/.workbuddy/skills/demo",
  fileCount: 2,
  agent: "workbuddy",
  agentDisplay: "WorkBuddy",
};

async function openApplyDialog(container: HTMLElement) {
  await waitFor(() => expect(screen.getByText("Demo Skill")).toBeTruthy());
  const applyButton = container.querySelector('[data-tooltip="应用到 Agent"]');
  expect(applyButton, "卡片上应存在「应用到 Agent」按钮").toBeTruthy();
  await act(async () => {
    fireEvent.click(applyButton!);
  });
  // 卡片上也可能出现同名文本，限定在编辑弹窗内查找
  await waitFor(() => expect(document.querySelector(".skill-edit-modal")).toBeTruthy());
  const dialog = document.querySelector(".skill-edit-modal") as HTMLElement;
  const globalButton = within(dialog).getByRole("button", { name: /全局/ });
  const codexButton = within(dialog).getByText("Codex").closest("button")!;
  const claudeButton = within(dialog).getByText("Claude Code").closest("button")!;
  return { globalButton, codexButton, claudeButton, dialog };
}

function selected(button: HTMLElement) {
  return button.className.includes("selected");
}

describe("SkillsManage 公共目录同名条目的提示", () => {
  beforeEach(() => {
    bridge.reset();
  });

  it("同名真实目录：未应用到全局，但卡片提示公共目录已有同名", async () => {
    installHandlers(skillRecord({ sharedForeignEntry: true }));
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );

    await screen.findByText("Demo Skill");
    const tag = container.querySelector(".skill-tag-shared-taken");
    expect(tag, "应渲染「公共目录已有同名」提示").toBeTruthy();
    expect(tag!.textContent).toContain("公共目录已有同名");
    // 未应用到全局，所以不能同时出现「全局」标记
    expect(container.querySelector(".skill-tag-global")).toBeNull();
  });

  it("公共目录里没有同名条目时不显示该提示", async () => {
    installHandlers(skillRecord({ sharedForeignEntry: false }));
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );

    await screen.findByText("Demo Skill");
    expect(container.querySelector(".skill-tag-shared-taken")).toBeNull();
  });

  it("已应用到全局（软链是自己装的）时不显示同名提示", async () => {
    installHandlers(skillRecord({ globalApplied: true, sharedForeignEntry: false }));
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );

    await screen.findByText("Demo Skill");
    expect(container.querySelector(".skill-tag-global")).toBeTruthy();
    expect(container.querySelector(".skill-tag-shared-taken")).toBeNull();
  });
});

describe("SkillsManage 全局目标", () => {
  beforeEach(() => {
    bridge.reset();
  });

  it("勾选「全局」后读公共目录的 Agent 变成灰勾且不可单独取消", async () => {
    installHandlers(skillRecord());
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );
    const { globalButton, codexButton } = await openApplyDialog(container);

    expect(selected(globalButton)).toBe(false);
    expect(selected(codexButton)).toBe(false);

    await act(async () => {
      fireEvent.click(globalButton);
    });

    // 全局被选中
    expect(selected(globalButton)).toBe(true);
    // codex 读公共目录 -> 派生为已选中且 disabled
    expect(selected(codexButton)).toBe(true);
    expect((codexButton as HTMLButtonElement).disabled).toBe(true);
    expect(codexButton.className).toContain("disabled");
  });

  it("取消「全局」后跟随的 Agent 一起变回未选中", async () => {
    installHandlers(skillRecord());
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );
    const { globalButton, codexButton } = await openApplyDialog(container);

    await act(async () => {
      fireEvent.click(globalButton);
    });
    expect(selected(codexButton)).toBe(true);

    await act(async () => {
      fireEvent.click(globalButton);
    });
    expect(selected(globalButton)).toBe(false);
    expect(selected(codexButton)).toBe(false);
    expect((codexButton as HTMLButtonElement).disabled).toBe(false);
  });

  it("提交时把 globalApplied 一起传给后端", async () => {
    installHandlers(skillRecord({ appliedAgents: ["claude-code"] }));
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );
    const { globalButton, dialog } = await openApplyDialog(container);

    await act(async () => {
      fireEvent.click(globalButton);
    });
    const saveButton = within(dialog).getByRole("button", { name: /保存并同步/ });
    await act(async () => {
      fireEvent.click(saveButton);
    });

    await waitFor(() => {
      const call = bridge.calls.find((c) => c.cmd === "apply_skill_to_agents");
      expect(call, "应调用 apply_skill_to_agents").toBeTruthy();
      expect(call!.payload.globalApplied).toBe(true);
      expect(call!.payload.agents).toEqual(["claude-code"]);
    });
  });

  it("不读公共目录的 Agent 仍可独立勾选", async () => {
    installHandlers(skillRecord());
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );
    const { globalButton, claudeButton } = await openApplyDialog(container);

    await act(async () => {
      fireEvent.click(globalButton);
    });
    // claude-code 不读公共目录：既不被全局带上，也不被禁用
    expect(selected(claudeButton)).toBe(false);
    expect((claudeButton as HTMLButtonElement).disabled).toBe(false);

    await act(async () => {
      fireEvent.click(claudeButton);
    });
    expect(selected(claudeButton)).toBe(true);
  });
  it("公共目录有同名条目时先弹确认；取消则不发起第二次请求", async () => {
    const calls: Array<Record<string, unknown>> = [];
    installHandlers(skillRecord(), (payload) => {
      calls.push(payload);
      return {
        ok: false,
        skill: null,
        linked: 0,
        unlinked: 0,
        message: "需要确认",
        errors: [],
        pendingConflicts: [CONFLICT],
      };
    });
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );
    const { globalButton, dialog } = await openApplyDialog(container);

    await act(async () => {
      fireEvent.click(globalButton);
    });
    await act(async () => {
      fireEvent.click(within(dialog).getByRole("button", { name: /保存并同步/ }));
    });

    await waitFor(() => expect(document.querySelector(".skill-conflict-modal")).toBeTruthy());
    const conflictModal = document.querySelector(".skill-conflict-modal") as HTMLElement;
    // 冲突信息展示（真实目录 + 条目数），不解析第三方状态文件
    expect(within(conflictModal).getByText(/真实目录（3 项）/)).toBeTruthy();
    expect(calls).toHaveLength(1);
    expect(calls[0].confirmed).toBe(false);

    await act(async () => {
      fireEvent.click(within(conflictModal).getByRole("button", { name: /取消/ }));
    });
    expect(calls, "取消后不得再发起请求").toHaveLength(1);
  });

  it("私有目录同名冲突时弹窗标出是哪个 Agent 的目录", async () => {
    const calls: Array<Record<string, unknown>> = [];
    installHandlers(skillRecord(), (payload) => {
      calls.push(payload);
      if (!payload.confirmed) {
        return {
          ok: false,
          skill: null,
          linked: 0,
          unlinked: 0,
          message: "需要确认",
          errors: [],
          pendingConflicts: [PRIVATE_CONFLICT],
        };
      }
      return OK_APPLY_RESULT;
    });
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );
    const { codexButton, dialog } = await openApplyDialog(container);

    await act(async () => {
      fireEvent.click(codexButton);
    });
    await act(async () => {
      fireEvent.click(within(dialog).getByRole("button", { name: /保存并同步/ }));
    });

    await waitFor(() => expect(document.querySelector(".skill-conflict-modal")).toBeTruthy());
    const conflictModal = document.querySelector(".skill-conflict-modal") as HTMLElement;
    // 必须能看出冲突落在哪个 Agent 的私有目录，否则用户不知道点确认会覆盖哪里
    expect(within(conflictModal).getByText(/WorkBuddy 私有目录/)).toBeTruthy();
    expect(within(conflictModal).getByText(/真实目录（2 项）/)).toBeTruthy();
    expect(calls).toHaveLength(1);
    expect(calls[0].confirmed).toBe(false);
  });

  it("确认覆盖后带 confirmed=true 重试", async () => {
    const calls: Array<Record<string, unknown>> = [];
    installHandlers(skillRecord(), (payload) => {
      calls.push(payload);
      if (!payload.confirmed) {
        return {
          ok: false,
          skill: null,
          linked: 0,
          unlinked: 0,
          message: "需要确认",
          errors: [],
          pendingConflicts: [CONFLICT],
        };
      }
      return OK_APPLY_RESULT;
    });
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );
    const { globalButton, dialog } = await openApplyDialog(container);

    await act(async () => {
      fireEvent.click(globalButton);
    });
    await act(async () => {
      fireEvent.click(within(dialog).getByRole("button", { name: /保存并同步/ }));
    });
    await waitFor(() => expect(document.querySelector(".skill-conflict-modal")).toBeTruthy());
    const conflictModal = document.querySelector(".skill-conflict-modal") as HTMLElement;

    await act(async () => {
      fireEvent.click(within(conflictModal).getByRole("button", { name: /备份并替换/ }));
    });

    await waitFor(() => {
      expect(calls).toHaveLength(2);
      expect(calls[1].confirmed).toBe(true);
      expect(calls[1].globalApplied).toBe(true);
    });
  });
  it("批量应用勾全局遇冲突时整批挂起，确认后带 confirmed=true 重试", async () => {
    const calls: Array<Record<string, unknown>> = [];
    installHandlers(skillRecord(), undefined, (payload) => {
      calls.push(payload);
      if (!payload.confirmed) {
        return { ...OK_BATCH_RESULT, ok: false, pendingConflicts: [CONFLICT] };
      }
      return OK_BATCH_RESULT;
    });
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );
    await waitFor(() => expect(screen.getByText("Demo Skill")).toBeTruthy());

    // 进入批量管理并选中该技能
    const batchToggle = container.querySelector('[data-tooltip="批量管理"]') as HTMLElement;
    await act(async () => {
      fireEvent.click(batchToggle);
    });
    const checkbox = container.querySelector("input.ui-check-input") as HTMLInputElement;
    expect(checkbox, "批量模式下卡片应有勾选框").toBeTruthy();
    await act(async () => {
      fireEvent.click(checkbox);
    });

    // 选中后工具栏的「应用到 Agent」才可用；否则说明勾选没生效
    const openBatch = screen.getByRole("button", { name: "应用到 Agent" });
    await waitFor(() => expect((openBatch as HTMLButtonElement).disabled).toBe(false));
    await act(async () => {
      fireEvent.click(openBatch);
    });
    await waitFor(() => expect(screen.getByText(/批量应用到 Agent/)).toBeTruthy());
    const batchModal = screen.getByText(/批量应用到 Agent/).closest(".modal") as HTMLElement;

    // 勾选全局（Agent 留空，只进公共目录）
    await act(async () => {
      fireEvent.click(within(batchModal).getByRole("button", { name: /全局/ }));
    });
    await act(async () => {
      fireEvent.click(within(batchModal).getByRole("button", { name: /追加应用/ }));
    });

    await waitFor(() => expect(calls).toHaveLength(1));
    expect(calls[0].globalApplied).toBe(true);
    expect(calls[0].confirmed).toBe(false);

    const conflictModal = document.querySelector(".skill-conflict-modal") as HTMLElement;
    await act(async () => {
      fireEvent.click(within(conflictModal).getByRole("button", { name: /备份并替换/ }));
    });

    await waitFor(() => {
      expect(calls).toHaveLength(2);
      expect(calls[1].confirmed).toBe(true);
      expect(calls[1].globalApplied).toBe(true);
    });
  });
  it("全局生效的技能卡片显示「全局」标记", async () => {
    installHandlers(skillRecord({ globalApplied: true }));
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );
    await waitFor(() => expect(container.querySelector(".skill-tag-global")).toBeTruthy());
  });

  it("卡片上的「全局」标记用 JS 浮层，悬停弹在 body 上而不是被内容区裁掉", async () => {
    installHandlers(skillRecord({ globalApplied: true }));
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );
    const tag = await waitFor(() => {
      const el = container.querySelector(".skill-tag-global") as HTMLElement;
      expect(el).toBeTruthy();
      return el;
    });
    // 标签在卡片最左侧：CSS 伪元素浮层右对齐会向左伸出内容区被裁，不能再用 data-tooltip
    expect(tag.hasAttribute("data-tooltip")).toBe(false);
    await act(async () => {
      fireEvent.mouseOver(tag);
    });
    const pop = document.querySelector(".tooltip-pop");
    expect(pop, "悬停应弹出浮层").toBeTruthy();
    expect(pop!.parentElement).toBe(document.body);
  });

  it("有与全局重复的副本时显示合并按钮并调用 merge 命令", async () => {
    const merged: Array<Record<string, unknown>> = [];
    installHandlers(
      skillRecord({ globalApplied: true, duplicateCopies: ["codex"] }),
      undefined,
      undefined,
      (payload) => {
        merged.push(payload);
        return { ok: true, skill: null, message: "已合并", errors: [] };
      },
    );
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );

    const dupButton = await waitFor(() => {
      const el = container.querySelector(".skill-tag-dup") as HTMLElement;
      expect(el).toBeTruthy();
      return el;
    });
    expect(dupButton.textContent).toContain("与全局重复（1）");

    // 现在需要二次确认（会删真实目录副本，旧内容先进备份区）
    await act(async () => {
      fireEvent.click(dupButton);
    });
    const mergeModal = await waitFor(() => {
      const el = document.querySelector(".skill-merge-modal") as HTMLElement;
      expect(el).toBeTruthy();
      return el;
    });
    expect(merged, "未确认前不得调用合并接口").toHaveLength(0);

    await act(async () => {
      fireEvent.click(within(mergeModal).getByRole("button", { name: /备份并合并/ }));
    });
    await waitFor(() => {
      expect(merged).toEqual([{ skillId: "demo", agent: "codex" }]);
    });
  });

  it("装在多个 Agent 且未进全局时给出提示标记", async () => {
    installHandlers(skillRecord({ appliedAgents: ["codex", "claude-code"] }));
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );
    await waitFor(() => expect(container.querySelector(".skill-tag-notglobal")).toBeTruthy());
  });

  it("只装在一个 Agent 时不显示「未进全局」", async () => {
    installHandlers(skillRecord({ appliedAgents: ["codex"] }));
    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );
    await waitFor(() => expect(screen.getByText("Demo Skill")).toBeTruthy());
    expect(container.querySelector(".skill-tag-notglobal")).toBeNull();
  });
  it("外部技能单独成区并可逐条导入", async () => {
    const imported: Array<Record<string, unknown>> = [];
    installHandlers(skillRecord());
    const base = bridge.invoke!;
    bridge.invoke = async (cmd: string, payload: Record<string, unknown> = {}) => {
      if (cmd === "list_external_shared_skills") {
        return [
          {
            id: "orca-cli",
            title: "Orca CLI",
            description: "from other tool",
            path: "~/.agents/skills/orca-cli",
          },
        ];
      }
      if (cmd === "import_external_shared_skill") {
        imported.push(payload);
        return { ok: true, skill: null, message: "已导入", errors: [] };
      }
      return base(cmd, payload);
    };

    const { container } = render(
      <StrictMode>
        <SkillsManage />
      </StrictMode>,
    );

    await waitFor(() => expect(container.querySelector(".skill-external-section")).toBeTruthy());
    expect(screen.getByText("外部技能（1）")).toBeTruthy();
    // 必须挂在 .content-body 内部：放到外面会成为它的兄弟，
    // 把 flex:1 的主列表挤成 0 高度（真实踩过的 bug）
    expect(
      container.querySelector(".content-body .skill-external-section"),
      "外部技能区必须在 .content-body 内部",
    ).toBeTruthy();
    // 位置固定在「搜索框之后、Agent 筛选之前」，和设计稿一致
    const external = container.querySelector(".skill-external-section")!;
    const search = container.querySelector(".skill-search")!;
    expect(
      search.compareDocumentPosition(external) & Node.DOCUMENT_POSITION_FOLLOWING,
      "外部技能区应排在搜索框之后",
    ).toBeTruthy();
    // 外部技能不进入主列表
    expect(screen.getByText("Demo Skill")).toBeTruthy();

    // 默认收起：只显示标题行，列表与导入按钮都不渲染
    expect(container.querySelector(".skill-external-list"), "默认应收起外部技能列表").toBeNull();
    expect(screen.queryByRole("button", { name: "导入技能库" })).toBeNull();

    const toggle = screen.getByRole("button", { name: "展开外部技能" });
    await act(async () => {
      fireEvent.click(toggle);
    });
    expect(toggle.getAttribute("aria-expanded")).toBe("true");

    const importButton = screen.getByRole("button", { name: "导入技能库" });
    await act(async () => {
      fireEvent.click(importButton);
    });
    await waitFor(() => {
      expect(imported).toEqual([{ skillId: "orca-cli", tag: "" }]);
    });
  });
});
