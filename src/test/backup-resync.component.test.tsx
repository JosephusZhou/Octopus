import { StrictMode } from "react";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import BackupManage from "@/components/pages/BackupManage";
import { bridge } from "./tauriBridge";

/**
 * 恢复后「清理并重建全局技能」入口（openspec add-global-skills-dir 任务 6.5）。
 *
 * 备份不含 `~/.agents/skills`，恢复后公共目录可能留着指向已不存在技能库的悬空软链；
 * 恢复结果里的 `staleGlobalSkills` 要在常驻面板上显示（不是 3 秒就消失的 toast），
 * 并给一个按钮把公共目录清理回一致状态。
 */

function installHandlers(opts: { stale: string[]; resync: unknown }) {
  bridge.invoke = async (cmd: string) => {
    switch (cmd) {
      case "list_backup_units":
        return [];
      case "get_backup_settings":
        return { defaultRemoteDir: "Octopus" };
      case "get_webdav_connections":
        return [{ id: "c1", name: "My DAV", url: "https://dav.test" }];
      case "get_auto_backup_settings":
        return { hasPassphrase: false, webdavConnectionIds: [] };
      case "get_auto_backup_status":
        return { enabled: false };
      case "get_backup_passphrase_status":
        return { hasPassphrase: false };
      case "list_remote_backups":
        return [{ name: "octopus-backup-1.zip", dir: "Octopus" }];
      case "restore_remote_backup":
        return {
          ok: true,
          message: "恢复完成：已还原 5 个文件",
          restoredFiles: 5,
          skippedFiles: 0,
          warnings: [],
          staleGlobalSkills: opts.stale,
        };
      case "resync_shared_skills":
        return opts.resync;
      default:
        return null;
    }
  };
}

async function runRestore() {
  render(
    <StrictMode>
      <BackupManage />
    </StrictMode>,
  );
  // 打开远程列表（连接来自 list_webdav_connections，第一条自动选中）
  const refresh = await screen.findByRole("button", { name: "刷新列表" });
  await act(async () => {
    fireEvent.click(refresh);
  });
  const restore = await screen.findByRole("button", { name: "恢复所选备份" });
  await waitFor(() => expect((restore as HTMLButtonElement).disabled).toBe(false));
  await act(async () => {
    fireEvent.click(restore);
  });
}

describe("恢复备份后的全局技能重建", () => {
  beforeEach(() => {
    bridge.reset();
  });

  it("把不一致的全局技能列在常驻面板上，并可一键清理", async () => {
    installHandlers({
      stale: ["orphan-a", "orphan-b"],
      resync: { removed: ["orphan-a"], relinked: [], errors: [] },
    });

    await runRestore();

    const warning = await screen.findByText(/个全局技能指向已不存在的技能库/);
    expect(warning.textContent).toContain("orphan-a");
    expect(warning.textContent).toContain("orphan-b");

    const rebuild = screen.getByRole("button", { name: "清理并重建全局技能" });
    await act(async () => {
      fireEvent.click(rebuild);
    });

    expect(bridge.commands()).toContain("resync_shared_skills");
    expect(await screen.findByText(/已清理：orphan-a/)).toBeTruthy();
    expect(screen.getByText("公共目录已与技能库一致。")).toBeTruthy();
    // 重建完成后收起按钮，避免重复点
    expect(screen.queryByRole("button", { name: "清理并重建全局技能" })).toBeNull();
  });

  it("不一致为空时不显示重建入口，只保留「备份不含公共目录」的说明", async () => {
    installHandlers({ stale: [], resync: { removed: [], relinked: [], errors: [] } });

    await runRestore();

    await screen.findByText(/备份不含/);
    expect(screen.queryByText(/个全局技能指向已不存在的技能库/)).toBeNull();
    expect(screen.queryByRole("button", { name: "清理并重建全局技能" })).toBeNull();
    // 没有不一致就不该调重建命令
    expect(bridge.commands()).not.toContain("resync_shared_skills");
  });
});
