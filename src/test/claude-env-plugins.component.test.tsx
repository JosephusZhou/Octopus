import { StrictMode } from "react";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import ClaudeEnv from "@/components/pages/ClaudeEnv";
import { bridge } from "./tauriBridge";

function env(overrides: Record<string, unknown> = {}) {
  return {
    id: "default",
    name: "默认环境",
    slug: "default",
    configDir: "/Users/tester/.claude",
    aliasName: "claude",
    isDefault: true,
    source: "default",
    notes: "",
    aliasInstalled: false,
    dirExists: true,
    hasSettings: true,
    hasSkills: true,
    skillCount: 0,
    pluginCount: 4,
    enabledPluginCount: 2,
    skillsSyncStatus: "default",
    hasAgents: false,
    mcpSyncStatus: "default",
    mcpServerCount: 0,
    globalMcpServerCount: 0,
    globalMcpPath: "",
    mcpServerNames: [],
    skillNames: [],
    baseUrl: "",
    apiKey: "",
    hasApiKey: false,
    model: "",
    modelTiers: {},
    providerId: "",
    createdAt: 0,
    updatedAt: 0,
    ...overrides,
  };
}

const DEFAULT_ENV = env();
const CUSTOM_ENV = env({
  id: "env-ds",
  name: "DS 环境",
  slug: "ds",
  configDir: "/Users/tester/.claude-ds",
  aliasName: "claude-ds",
  isDefault: false,
  source: "managed",
  pluginCount: 1,
  enabledPluginCount: 0,
  mcpSyncStatus: "in_sync",
  skillsSyncStatus: "in_sync",
});

function plugin(overrides: Record<string, unknown> = {}) {
  return {
    id: "alpha@market",
    name: "alpha",
    marketplace: "market",
    version: "1.2.3",
    scope: "user",
    enabled: true,
    installPathExists: true,
    installPathInsideEnv: true,
    installPath: "/Users/tester/.claude/plugins/alpha",
    ...overrides,
  };
}

/** 正常条目 + 「记录无文件」+「指向其他环境」+ 「路径为空」各一条。 */
const PLUGINS = [
  plugin(),
  plugin({
    id: "beta@market",
    name: "beta",
    version: "0.9.0",
    scope: "project",
    enabled: false,
    installPathExists: false,
    installPath: "/Users/tester/.claude/plugins/beta",
  }),
  plugin({
    id: "gamma@market",
    name: "gamma",
    version: "2.0.0",
    scope: "user",
    enabled: false,
    installPathExists: true,
    installPathInsideEnv: false,
    installPath: "/Users/someone-else/.claude/plugins/gamma",
  }),
  // 记录里没有 installPath：只能亮「记录无文件」，不得同时亮「指向其他环境」。
  plugin({
    id: "delta@market",
    name: "delta",
    installPathExists: false,
    installPathInsideEnv: false,
    installPath: "",
  }),
];

const SYNC_RESULT = {
  ok: false,
  message: "成功 1 个，已存在 1 个，跳过 1 个，失败 1 个",
  unlinkedPluginDir: true,
  results: [
    { pluginId: "alpha@market", status: "installed", message: "已安装" },
    { pluginId: "beta@market", status: "already", message: "目标环境已有该插件的安装记录" },
    {
      pluginId: "gamma@market",
      status: "skipped",
      message: "安装范围不是 user，未执行安装",
    },
    {
      pluginId: "delta@market",
      status: "failed",
      failureCode: "not_found",
      message: "补齐 marketplace「market」声明失败",
    },
  ],
  notices: [
    "装到目标环境的是 marketplace 的当前版本，不保证与主环境记录的版本一致",
    "插件的选项、密钥与持久数据不跟随，需要在目标环境重新配置",
    "已解除与主环境的插件目录共享，改为独立安装",
  ],
};

interface Handlers {
  envs?: unknown[];
  listPlugins?: (payload: Record<string, unknown>) => unknown;
  syncPlugins?: (payload: Record<string, unknown>) => unknown;
}

/** 只实现本测试需要的 command；其余返回 null，让页面自己兜底。 */
function installHandlers({ envs, listPlugins, syncPlugins }: Handlers = {}) {
  bridge.invoke = async (cmd: string, payload: Record<string, unknown> = {}) => {
    switch (cmd) {
      case "list_claude_environments":
        return envs ?? [DEFAULT_ENV, CUSTOM_ENV];
      case "get_claude_env_shell_status":
        return null;
      case "list_claude_env_plugins":
        return listPlugins?.(payload) ?? { ok: true, message: "", plugins: PLUGINS };
      case "sync_claude_env_plugins":
        return syncPlugins?.(payload) ?? SYNC_RESULT;
      default:
        return null;
    }
  };
}

async function renderPage() {
  const result = render(
    <StrictMode>
      <ClaudeEnv />
    </StrictMode>,
  );
  await screen.findByText("DS 环境");
  return result;
}

describe("ClaudeEnv 插件计数", () => {
  beforeEach(() => {
    bridge.reset();
  });

  it("默认环境与自定义环境各自显示已装 / 已启用两个数", async () => {
    installHandlers();
    await renderPage();

    expect(screen.getByTestId("claude-env-plugin-count-default").textContent).toContain("已装 4");
    expect(screen.getByTestId("claude-env-plugin-count-default").textContent).toContain("已启用 2");
    expect(screen.getByTestId("claude-env-plugin-count-env-ds").textContent).toContain("已装 1");
    expect(screen.getByTestId("claude-env-plugin-count-env-ds").textContent).toContain("已启用 0");
  });

  it("不渲染任何「共享插件」标签", async () => {
    installHandlers();
    const { container } = await renderPage();

    const badges = Array.from(container.querySelectorAll(".claude-env-badge"));
    expect(badges.some((badge) => badge.textContent?.includes("共享"))).toBe(false);
    expect(container.textContent).not.toContain("共享插件");
  });
});

describe("ClaudeEnv 插件明细", () => {
  beforeEach(() => {
    bridge.reset();
  });

  it("展开后按环境显示标识、版本、scope、启用状态与两个异常标记", async () => {
    installHandlers();
    await renderPage();

    await act(async () => {
      fireEvent.click(screen.getByTestId("claude-env-plugin-toggle-env-ds"));
    });

    const list = await screen.findByTestId("claude-env-plugin-list-env-ds");
    expect(bridge.calls.find((call) => call.cmd === "list_claude_env_plugins")?.payload).toEqual({
      id: "env-ds",
    });

    const rows = within(list).getAllByTestId("claude-env-plugin-row");
    expect(rows).toHaveLength(4);
    expect(rows[0].textContent).toContain("alpha@market");
    expect(rows[0].textContent).toContain("1.2.3");
    expect(rows[0].textContent).toContain("user");
    expect(rows[0].textContent).toContain("已启用");
    expect(within(rows[0]).queryByTestId("claude-env-plugin-flag-missing-file")).toBeNull();
    expect(within(rows[0]).queryByTestId("claude-env-plugin-flag-other-env")).toBeNull();

    expect(rows[1].textContent).toContain("beta@market");
    expect(rows[1].textContent).toContain("未启用");
    expect(within(rows[1]).getByTestId("claude-env-plugin-flag-missing-file")).toBeTruthy();
    expect(within(rows[1]).queryByTestId("claude-env-plugin-flag-other-env")).toBeNull();

    expect(rows[2].textContent).toContain("gamma@market");
    expect(within(rows[2]).queryByTestId("claude-env-plugin-flag-missing-file")).toBeNull();
    expect(within(rows[2]).getByTestId("claude-env-plugin-flag-other-env")).toBeTruthy();

    // 路径为空：只亮「记录无文件」，「指向其他环境」语义不成立
    expect(rows[3].textContent).toContain("delta@market");
    expect(within(rows[3]).getByTestId("claude-env-plugin-flag-missing-file")).toBeTruthy();
    expect(within(rows[3]).queryByTestId("claude-env-plugin-flag-other-env")).toBeNull();
  });

  it("明细展示名称与 marketplace 两列", async () => {
    installHandlers();
    await renderPage();

    await act(async () => {
      fireEvent.click(screen.getByTestId("claude-env-plugin-toggle-env-ds"));
    });

    const list = await screen.findByTestId("claude-env-plugin-list-env-ds");
    const rows = within(list).getAllByTestId("claude-env-plugin-row");
    expect(rows[0].textContent).toContain("名称");
    expect(rows[0].textContent).toContain("alpha");
    expect(rows[0].textContent).toContain("marketplace");
    expect(rows[0].textContent).toContain("market");
  });

  it("安装路径展示走 formatDisplayPath，不泄露真实用户名", async () => {
    installHandlers();
    await renderPage();

    await act(async () => {
      fireEvent.click(screen.getByTestId("claude-env-plugin-toggle-env-ds"));
    });

    const list = await screen.findByTestId("claude-env-plugin-list-env-ds");
    expect(list.textContent).toContain("~/.claude/plugins/alpha");
    expect(list.textContent).not.toContain("tester");
    expect(list.textContent).not.toContain("someone-else");
  });

  it("收起后不再显示明细", async () => {
    installHandlers();
    await renderPage();

    await act(async () => {
      fireEvent.click(screen.getByTestId("claude-env-plugin-toggle-env-ds"));
    });
    await screen.findByTestId("claude-env-plugin-list-env-ds");

    await act(async () => {
      fireEvent.click(screen.getByTestId("claude-env-plugin-toggle-env-ds"));
    });
    expect(screen.queryByTestId("claude-env-plugin-list-env-ds")).toBeNull();
  });
});

describe("ClaudeEnv 插件同步入口", () => {
  beforeEach(() => {
    bridge.reset();
  });

  it("同一环境同步进行中重复点击只发一次请求（按钮不做禁用态）", async () => {
    let resolveSync: (value: unknown) => void = () => {};
    installHandlers({
      syncPlugins: () =>
        new Promise((resolve) => {
          resolveSync = resolve;
        }),
    });
    await renderPage();

    const button = screen.getByTestId("claude-env-plugin-sync-env-ds");
    await act(async () => {
      fireEvent.click(button);
    });
    await act(async () => {
      fireEvent.click(button);
    });

    expect(bridge.calls.filter((call) => call.cmd === "sync_claude_env_plugins")).toHaveLength(1);
    expect((button as HTMLButtonElement).disabled).toBe(false);

    await act(async () => {
      resolveSync(SYNC_RESULT);
    });
    await screen.findByTestId("claude-env-plugin-sync-result");
  });

  it("默认环境没有同步按钮，每个自定义环境都有可用按钮", async () => {
    installHandlers();
    await renderPage();

    expect(screen.queryByTestId("claude-env-plugin-sync-default")).toBeNull();
    const button = screen.getByTestId("claude-env-plugin-sync-env-ds");
    expect(button).toBeTruthy();
    expect((button as HTMLButtonElement).disabled).toBe(false);
    expect(button.getAttribute("data-tooltip")).toBe("从主环境同步插件");
  });
});

describe("ClaudeEnv 插件同步结果", () => {
  beforeEach(() => {
    bridge.reset();
  });

  it("按成功 / 已存在 / 跳过 / 失败四类分区展示，每条带标识与原因，并展示边界提示", async () => {
    installHandlers();
    await renderPage();

    await act(async () => {
      fireEvent.click(screen.getByTestId("claude-env-plugin-sync-env-ds"));
    });

    const panel = await screen.findByTestId("claude-env-plugin-sync-result");
    expect(bridge.calls.find((call) => call.cmd === "sync_claude_env_plugins")?.payload).toEqual({
      id: "env-ds",
    });

    const installed = within(panel).getByTestId("claude-env-plugin-sync-section-installed");
    expect(installed.textContent).toContain("成功（1）");
    expect(installed.textContent).toContain("alpha@market");
    expect(installed.textContent).toContain("已安装");

    const already = within(panel).getByTestId("claude-env-plugin-sync-section-already");
    expect(already.textContent).toContain("已存在（1）");
    expect(already.textContent).toContain("beta@market");
    expect(already.textContent).toContain("目标环境已有该插件的安装记录");

    const skipped = within(panel).getByTestId("claude-env-plugin-sync-section-skipped");
    expect(skipped.textContent).toContain("跳过（1）");
    expect(skipped.textContent).toContain("gamma@market");
    expect(skipped.textContent).toContain("安装范围不是 user，未执行安装");

    const failed = within(panel).getByTestId("claude-env-plugin-sync-section-failed");
    expect(failed.textContent).toContain("失败（1）");
    expect(failed.textContent).toContain("delta@market");
    expect(failed.textContent).toContain("补齐 marketplace「market」声明失败");
    expect(failed.textContent).toContain("not_found");

    const notices = within(panel).getByTestId("claude-env-plugin-sync-notices");
    for (const notice of SYNC_RESULT.notices) {
      expect(notices.textContent).toContain(notice);
    }
  });

  it("同步失败时展示后端返回的可读错误", async () => {
    installHandlers({
      syncPlugins: () => {
        throw new Error("默认环境就是主环境，不能同步插件");
      },
    });
    await renderPage();

    await act(async () => {
      fireEvent.click(screen.getByTestId("claude-env-plugin-sync-env-ds"));
    });

    const error = await screen.findByTestId("claude-env-plugin-sync-error-env-ds");
    expect(error.textContent).toContain("默认环境就是主环境，不能同步插件");
    expect(screen.queryByTestId("claude-env-plugin-sync-result")).toBeNull();
  });

  it("同步后重新读取环境列表，计数随之刷新", async () => {
    let synced = false;
    installHandlers({
      envs: [DEFAULT_ENV, CUSTOM_ENV],
      syncPlugins: () => {
        synced = true;
        return SYNC_RESULT;
      },
      listPlugins: () => ({ ok: true, message: "", plugins: PLUGINS }),
    });
    await renderPage();

    await act(async () => {
      fireEvent.click(screen.getByTestId("claude-env-plugin-sync-env-ds"));
    });
    await screen.findByTestId("claude-env-plugin-sync-result");

    expect(synced).toBe(true);
    await waitFor(() =>
      expect(
        bridge.calls.filter((call) => call.cmd === "list_claude_environments").length,
      ).toBeGreaterThan(1),
    );
  });
});
