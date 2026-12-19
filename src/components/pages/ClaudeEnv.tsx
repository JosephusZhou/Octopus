import { useLatestRequest } from "@/lib/useLatestRequest";
import { getProviderSource, useProviderSourceChanges } from "@/lib/providerSource";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useStatusMessage } from "@/lib/useStatusMessage";
import { formatDisplayPath } from "@/lib/formatPath";
import { Toast } from "@/components/Toast";
import { CheckGlyph, useOverlayDismiss } from "../ui";
import { ModelComboBox } from "../ModelComboBox";

import type {
  ClaudeEnvironment,
  ClaudeEnvCandidate,
  ClaudeEnvShellStatus,
  ClaudeEnvPlugin,
  ClaudeEnvPluginSyncResult,
  ClaudeEnvPluginSyncStatus,
} from "./claude-env/types";

import {
  invokeList,
  invokeSniff,
  invokeImport,
  invokeClone,
  invokeUpsert,
  invokeDelete,
  invokeInstallEnvAlias,
  invokeRemoveEnvAlias,
  invokeShellStatus,
  invokeReveal,
  invokeOpenSettings,
  invokeGetSecret,
  invokeFetchRemoteModels,
  invokeSyncMcp,
  invokeSyncSkills,
  invokeListPlugins,
  invokeSyncPlugins,
} from "./claude-env/api";
import { invokeList as invokeProviderList } from "./ai-providers/api";
import { fetchRouteAggregationProvider } from "./route-aggregation/virtual-provider";
import { MODEL_TIERS, apiTypesLabel, hasApiType, type AiProvider } from "./ai-providers/types";
import {
  Blocks,
  ChevronDown,
  Copy,
  Download,
  Eye,
  EyeOff,
  FileJson,
  Folder,
  FolderOpen,
  Package,
  Pencil,
  Radar,
  Sparkles,
  Terminal,
  Trash2,
  X,
} from "lucide-react";

/* ===== Icons ===== */

const IconClone = () => <Copy size={16} strokeWidth={1.8} />;

const IconScan = () => <Radar size={16} strokeWidth={1.8} />;

const IconTerminal = () => <Terminal size={16} strokeWidth={1.8} />;

const IconTrash = () => <Trash2 size={16} strokeWidth={1.8} />;

const IconEdit = () => <Pencil size={16} strokeWidth={1.8} />;

const IconClose = () => <X size={16} strokeWidth={2} />;

const IconFolder = () => <FolderOpen size={16} strokeWidth={1.8} />;

const IconFile = () => <FileJson size={16} strokeWidth={1.8} />;

const IconCopy = () => <Copy size={16} strokeWidth={1.8} />;

const IconEye = () => <Eye size={16} strokeWidth={1.8} />;

const IconEyeOff = () => <EyeOff size={16} strokeWidth={1.8} />;

const IconSyncSkills = () => <Sparkles size={16} strokeWidth={1.8} />;

const IconSyncMcp = () => <Blocks size={16} strokeWidth={1.8} />;

const IconSyncPlugins = () => <Package size={16} strokeWidth={1.8} />;

const IconEmpty = () => <Folder size={40} strokeWidth={1.5} />;

const IconDownload = () => <Download size={16} strokeWidth={1.8} />;

const IconChevron = ({ open }: { open?: boolean }) => (
  <ChevronDown
    size={16}
    strokeWidth={1.8}
    style={{ transform: open ? "rotate(180deg)" : undefined, transition: "transform 0.15s ease" }}
  />
);

/* ===== 供应商选择下拉（Claude 环境专用：仅 Anthropic / 通用类型） ===== */

const ProviderSelect = ({
  id,
  providers,
  value,
  onChange,
  disabled,
  allowClear,
}: {
  id?: string;
  providers: AiProvider[];
  value: AiProvider | null;
  onChange: (provider: AiProvider | null) => void;
  disabled?: boolean;
  allowClear?: boolean;
}) => {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    return () => document.removeEventListener("mousedown", onPointerDown);
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      setOpen(false);
    };
    document.addEventListener("keydown", onKey, true);
    return () => document.removeEventListener("keydown", onKey, true);
  }, [open]);

  useEffect(() => {
    if (disabled) setOpen(false);
  }, [disabled]);

  const typeLabel = (p: AiProvider) => apiTypesLabel(p.providerTypes);

  return (
    <div className={`app-select ${open ? "open" : ""} ${disabled ? "disabled" : ""}`} ref={rootRef}>
      <button
        type="button"
        id={id}
        className="app-select-trigger form-input"
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => !disabled && setOpen((v) => !v)}
        disabled={disabled}
      >
        <span className={`app-select-value ${value ? "" : "placeholder"}`}>
          {value ? `${value.name} (${typeLabel(value)})` : "未选择（自行填写）"}
        </span>
        <span className="app-select-chevron" aria-hidden>
          <IconChevron open={open} />
        </span>
      </button>
      {open && (
        <div className="app-select-menu" role="listbox" aria-label="供应商列表">
          {allowClear && value && (
            <button
              type="button"
              role="option"
              aria-selected={false}
              className="app-select-option"
              onClick={() => {
                onChange(null);
                setOpen(false);
              }}
            >
              <span className="app-select-option-title">清除选择</span>
            </button>
          )}
          {providers.map((p) => (
            <button
              key={p.id}
              type="button"
              role="option"
              aria-selected={value?.id === p.id}
              className={`app-select-option ${value?.id === p.id ? "selected" : ""}`}
              onClick={() => {
                onChange(p);
                setOpen(false);
              }}
            >
              <span className="app-select-option-title">{p.name}</span>
              <span className="app-select-option-sub">
                {typeLabel(p)} · {p.baseUrl}
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
};

/* ===== Helpers ===== */

/** 供应商的自定义模型列表 → 模型下拉选项（别名 ID 与原始模型 ID 均可选）；未配置时返回空。 */
function customModelOptionsOf(p: AiProvider | null): string[] {
  if (!p || p.customModels.length === 0) return [];
  const seen = new Set<string>();
  const opts: string[] = [];
  for (const cm of p.customModels) {
    const values = [cm.aliasId.trim() || cm.model.trim()].filter(Boolean);
    for (const v of values) {
      if (!seen.has(v)) {
        seen.add(v);
        opts.push(v);
      }
    }
  }
  return opts;
}

function sourceLabel(source: string, isDefault: boolean): string {
  if (isDefault) return "默认";
  if (source === "imported") return "已导入";
  if (source === "managed") return "自定义";
  return source;
}

function namesSummary(
  label: string,
  names: string[] | undefined,
  count: number | undefined,
): string {
  const list = names ?? [];
  if (list.length === 0) return `${label}：无`;
  return `${label}：${list.join("、")} 等 ${count ?? list.length} 个`;
}

/* ===== 插件明细 / 同步结果 ===== */

/** 插件明细面板的三种状态；明细按环境懒加载，展开才读。 */
type PluginPanelState =
  | { status: "loading" }
  | { status: "error"; message: string }
  | { status: "ready"; plugins: ClaudeEnvPlugin[] };

/** 四类结果的展示顺序与文案；后端 status 是固定枚举字符串。 */
const PLUGIN_SYNC_SECTIONS: Array<{ status: ClaudeEnvPluginSyncStatus; label: string }> = [
  { status: "installed", label: "成功" },
  { status: "already", label: "已存在" },
  { status: "skipped", label: "跳过" },
  { status: "failed", label: "失败" },
];

function PluginDetailPanel({ envId, state }: { envId: string; state: PluginPanelState }) {
  if (state.status === "loading") {
    return (
      <div className="claude-env-meta" data-testid={`claude-env-plugin-loading-${envId}`}>
        正在读取插件明细…
      </div>
    );
  }
  if (state.status === "error") {
    return (
      <div className="claude-env-meta" data-testid={`claude-env-plugin-error-${envId}`}>
        读取插件明细失败：{state.message}
      </div>
    );
  }
  if (state.plugins.length === 0) {
    return (
      <div className="claude-env-meta" data-testid={`claude-env-plugin-empty-${envId}`}>
        该环境没有已安装的插件
      </div>
    );
  }
  return (
    <div data-testid={`claude-env-plugin-list-${envId}`}>
      {state.plugins.map((plugin) => (
        <div className="claude-env-meta" key={plugin.id} data-testid="claude-env-plugin-row">
          <code>{plugin.id}</code>
          {" · 名称 "}
          <code>{plugin.name || "未知"}</code>
          {" · marketplace "}
          <code>{plugin.marketplace || "未知"}</code>
          {" · 版本 "}
          <code>{plugin.version || "未知"}</code>
          {" · scope "}
          <code>{plugin.scope || "未知"}</code>
          {" · "}
          {plugin.enabled ? "已启用" : "未启用"}
          {!plugin.installPathExists && (
            <>
              {" "}
              <span
                className="claude-env-badge warn"
                data-testid="claude-env-plugin-flag-missing-file"
              >
                记录无文件
              </span>
            </>
          )}
          {!plugin.installPathInsideEnv && plugin.installPath && (
            <>
              {" "}
              <span
                className="claude-env-badge warn"
                data-testid="claude-env-plugin-flag-other-env"
              >
                指向其他环境
              </span>
            </>
          )}
          <div className="claude-env-meta-dim">
            安装路径：<code>{formatDisplayPath(plugin.installPath) || "（记录里没有路径）"}</code>
          </div>
        </div>
      ))}
    </div>
  );
}

function PluginSyncResultPanel({ result }: { result: ClaudeEnvPluginSyncResult }) {
  return (
    <div className="claude-env-notes" data-testid="claude-env-plugin-sync-result">
      <div>同步结果：{result.message}</div>
      {PLUGIN_SYNC_SECTIONS.map((section) => {
        const items = result.results.filter((item) => item.status === section.status);
        return (
          <div
            key={section.status}
            data-testid={`claude-env-plugin-sync-section-${section.status}`}
          >
            <div>
              {section.label}（{items.length}）
            </div>
            {items.map((item) => (
              <div
                key={`${section.status}:${item.pluginId}`}
                data-testid={`claude-env-plugin-sync-item-${section.status}`}
              >
                <code>{item.pluginId}</code>
                {"："}
                {item.message || "（无原因）"}
                {item.failureCode && (
                  <>
                    {" · 失败码 "}
                    <code>{item.failureCode}</code>
                  </>
                )}
              </div>
            ))}
          </div>
        );
      })}
      {result.notices.length > 0 && (
        <div data-testid="claude-env-plugin-sync-notices">
          {result.notices.map((notice, index) => (
            <div key={`${index}:${notice}`}>{notice}</div>
          ))}
        </div>
      )}
    </div>
  );
}

/* ===== Component ===== */

export default function ClaudeEnv() {
  const [envs, setEnvs] = useState<ClaudeEnvironment[]>([]);
  const [shell, setShell] = useState<ClaudeEnvShellStatus | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [statusMsg, setStatusMsg] = useStatusMessage();
  const [busy, setBusy] = useState(false);

  // 插件：明细按环境懒加载；同步结果与失败原因按环境留存（toast 会自动消失，不能只靠它）。
  const [pluginPanels, setPluginPanels] = useState<Record<string, PluginPanelState>>({});
  const [pluginSyncResults, setPluginSyncResults] = useState<
    Record<string, ClaudeEnvPluginSyncResult>
  >({});
  const [pluginSyncErrors, setPluginSyncErrors] = useState<Record<string, string>>({});
  const [pluginSyncingIds, setPluginSyncingIds] = useState<Record<string, boolean>>({});
  // 同步中的环境集合用 ref 判重：按钮不能做成禁用态，闭包里的 state 会滞后于点击。
  const pluginSyncingRef = useRef<Set<string>>(new Set());
  // 每个环境一个请求序号：收起/重新展开后，在途的旧结果不得写回面板。
  const pluginDetailTokenRef = useRef<Record<string, number>>({});

  // Clone modal
  const [showClone, setShowClone] = useState(false);
  const [cloneSourceId, setCloneSourceId] = useState("default");
  const [cloneSourceOpen, setCloneSourceOpen] = useState(false);
  const [cloneName, setCloneName] = useState("");
  const [cloneSlug, setCloneSlug] = useState("");
  const [cloneConfigDir, setCloneConfigDir] = useState("");
  const [cloneAlias, setCloneAlias] = useState("");
  const [cloneNotes, setCloneNotes] = useState("");
  const [cloneBaseUrl, setCloneBaseUrl] = useState("");
  const [cloneApiKey, setCloneApiKey] = useState("");
  const [showCloneApiKey, setShowCloneApiKey] = useState(false);
  const [cloneModel, setCloneModel] = useState("");
  const [cloneRemoteModels, setCloneRemoteModels] = useState<string[]>([]);
  const [cloneSyncMcp, setCloneSyncMcp] = useState(true);
  const [cloneSyncSkills, setCloneSyncSkills] = useState(true);
  const [cloneSyncAgents, setCloneSyncAgents] = useState(true);
  const [cloneSyncOtherData, setCloneSyncOtherData] = useState(true);
  const [cloneSyncMode, setCloneSyncMode] = useState<"full" | "symlink">("full");
  const [cloneInstallAlias, setCloneInstallAlias] = useState(true);
  const [cloneError, setCloneError] = useState("");
  const [slugTouched, setSlugTouched] = useState(false);
  const [aliasTouched, setAliasTouched] = useState(false);
  const [dirTouched, setDirTouched] = useState(false);
  // 供应商选择 + 四档模型（可选覆盖）
  const [cloneProviders, setCloneProviders] = useState<AiProvider[]>([]);
  const [cloneSelectedProvider, setCloneSelectedProvider] = useState<AiProvider | null>(null);
  const [cloneTierModels, setCloneTierModels] = useState<Record<string, string>>({});

  // Edit modal
  const [showEdit, setShowEdit] = useState(false);
  const [editId, setEditId] = useState<string | null>(null);
  const [editName, setEditName] = useState("");
  const [editSlug, setEditSlug] = useState("");
  const [editConfigDir, setEditConfigDir] = useState("");
  const [editAlias, setEditAlias] = useState("");
  const [editNotes, setEditNotes] = useState("");
  const [editError, setEditError] = useState("");
  const [editIsDefault, setEditIsDefault] = useState(false);
  // 自定义环境的 settings.json env 字段（预填当前值，留空即删除）。
  const [editBaseUrl, setEditBaseUrl] = useState("");
  const [editApiKey, setEditApiKey] = useState("");
  const [editModel, setEditModel] = useState("");
  const [editRemoteModels, setEditRemoteModels] = useState<string[]>([]);
  const [editApiKeyVisible, setEditApiKeyVisible] = useState(false);
  const [cloneModelsLoading, setCloneModelsLoading] = useState(false);
  const [editModelsLoading, setEditModelsLoading] = useState(false);
  // 目录变更时的迁移二次确认（Tauri WebView 不支持原生 window.confirm，用受控 modal）。
  const [showMigrateConfirm, setShowMigrateConfirm] = useState(false);
  // 记录进入编辑时的原始值，用于三态判定（仅在实际变化时下发）。
  const editEnvOriginalRef = useRef({
    baseUrl: "",
    apiKey: "",
    model: "",
    modelTiers: {} as Record<string, string>,
    providerId: "",
  });
  // 进入编辑时的原始配置目录，用于判断是否发生"目录迁移"并弹确认。
  const editOriginalConfigDirRef = useRef("");
  // 编辑弹层的供应商选择 + 四档模型
  const [editProviders, setEditProviders] = useState<AiProvider[]>([]);
  const [editSelectedProvider, setEditSelectedProvider] = useState<AiProvider | null>(null);
  const [editTierModels, setEditTierModels] = useState<Record<string, string>>({});

  // Scan modal
  const [showScan, setShowScan] = useState(false);
  const [candidates, setCandidates] = useState<ClaudeEnvCandidate[]>([]);
  const [selectedPaths, setSelectedPaths] = useState<Set<string>>(new Set());
  const [aliasPaths, setAliasPaths] = useState<Set<string>>(new Set());

  // Delete modal
  const [deleteTarget, setDeleteTarget] = useState<ClaudeEnvironment | null>(null);
  const [deleteFiles, setDeleteFiles] = useState(false);

  // Shell preview modal
  const [showShellPreview, setShowShellPreview] = useState(false);

  const nameInputRef = useRef<HTMLInputElement>(null);
  const cloneSourceRef = useRef<HTMLDivElement>(null);

  const cloneDismiss = useOverlayDismiss(() => {
    closeClone();
  }, !busy);
  const editDismiss = useOverlayDismiss(() => {
    closeEdit();
  }, !busy);
  const scanDismiss = useOverlayDismiss(() => setShowScan(false), !busy);
  const deleteDismiss = useOverlayDismiss(() => setDeleteTarget(null), !busy);
  const shellPreviewDismiss = useOverlayDismiss(() => setShowShellPreview(false));
  const migrateConfirmDismiss = useOverlayDismiss(() => setShowMigrateConfirm(false), !busy);

  const cloneSaveRequest = useLatestRequest(showClone);
  const editSaveRequest = useLatestRequest(`${showEdit}:${editId}`);
  const listRequest = useLatestRequest();
  const cloneRequest = useLatestRequest(showClone);
  const editRequest = useLatestRequest(`${showEdit}:${editId}`);
  const cloneModelRequest = useLatestRequest(
    `${showClone}:${cloneSelectedProvider?.id}:${cloneBaseUrl}:${cloneApiKey}`,
  );
  const editModelRequest = useLatestRequest(
    `${showEdit}:${editId}:${editSelectedProvider?.id}:${editBaseUrl}:${editApiKey}`,
  );
  const editSecretRequest = useLatestRequest(`${showEdit}:${editId}`);
  const sourceRefreshRequest = useLatestRequest(
    `${showClone}:${showEdit}:${editId}:${cloneSelectedProvider?.id}:${editSelectedProvider?.id}`,
  );
  const [editSourceReady, setEditSourceReady] = useState(false);

  const closeClone = () => {
    cloneRequest.invalidate();
    cloneModelRequest.invalidate();
    sourceRefreshRequest.invalidate();
    setShowClone(false);
  };
  const closeEdit = () => {
    editRequest.invalidate();
    editSecretRequest.invalidate();
    editModelRequest.invalidate();
    sourceRefreshRequest.invalidate();
    setShowEdit(false);
  };

  const refresh = useCallback(async () => {
    const current = listRequest.begin();
    const [list, status] = await Promise.all([invokeList(), invokeShellStatus()]);
    if (!current()) return;
    setEnvs(list);
    setShell(status);
  }, []);

  useProviderSourceChanges(
    useCallback(async () => {
      const current = sourceRefreshRequest.begin();
      await refresh();
      const rows = await invokeProviderList();
      const eligible = rows.filter((p) => hasApiType(p.providerTypes, "anthropic"));
      const route = await fetchRouteAggregationProvider("anthropic");
      const all = route ? [route, ...eligible] : eligible;
      if (!current()) return;
      setCloneProviders(all);
      setEditProviders(all);
      if (cloneSelectedProvider) {
        const current = all.find((p) => p.id === cloneSelectedProvider.id);
        setCloneRemoteModels(current ? customModelOptionsOf(current) : []);
      }
      if (editSelectedProvider) {
        const current = all.find((p) => p.id === editSelectedProvider.id);
        setEditRemoteModels(current ? customModelOptionsOf(current) : []);
      }
    }, [refresh, cloneSelectedProvider, editSelectedProvider]),
  );

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        await refresh();
      } catch (err) {
        if (!cancelled)
          setStatusMsg(`加载失败：${err instanceof Error ? err.message : String(err)}`);
      } finally {
        if (!cancelled) setLoaded(true);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [refresh]);

  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || busy) return;
      // 关闭源环境下拉
      if (cloneSourceOpen) {
        setCloneSourceOpen(false);
        return;
      }
      closeClone();
      closeEdit();
      setShowScan(false);
      setDeleteTarget(null);
      setShowShellPreview(false);
    };
    document.addEventListener("keydown", handler);
    return () => document.removeEventListener("keydown", handler);
  }, [busy, cloneSourceOpen]);

  useEffect(() => {
    if (!cloneSourceOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      const root = cloneSourceRef.current;
      if (root && !root.contains(e.target as Node)) {
        setCloneSourceOpen(false);
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    return () => document.removeEventListener("mousedown", onPointerDown);
  }, [cloneSourceOpen]);

  useEffect(() => {
    if (showClone || showEdit) {
      setTimeout(() => nameInputRef.current?.focus(), 80);
    }
    if (!showClone) setCloneSourceOpen(false);
  }, [showClone, showEdit]);

  useEffect(() => {
    setCloneModelsLoading(false);
  }, [showClone, cloneSelectedProvider?.id, cloneBaseUrl, cloneApiKey]);
  useEffect(() => {
    setEditModelsLoading(false);
  }, [showEdit, editId, editSelectedProvider?.id, editBaseUrl, editApiKey]);

  const cloneSourceEnv = useMemo(
    () => envs.find((e) => e.id === cloneSourceId) ?? null,
    [envs, cloneSourceId],
  );

  const defaultEnv = useMemo(() => envs.find((e) => e.isDefault) ?? null, [envs]);

  const openClone = useCallback(
    (source?: ClaudeEnvironment) => {
      sourceRefreshRequest.invalidate();
      cloneRequest.setScope(true);
      const current = cloneRequest.begin();
      cloneModelRequest.invalidate();
      const src = source ?? envs.find((e) => e.isDefault) ?? envs[0];
      setCloneSourceId(src?.id ?? "default");
      setCloneSourceOpen(false);
      setCloneName("");
      setCloneSlug("");
      setCloneConfigDir("");
      setCloneAlias("");
      setCloneNotes("");
      setCloneBaseUrl("");
      setCloneApiKey("");
      setShowCloneApiKey(false);
      setCloneModel("");
      setCloneRemoteModels([]);
      setCloneModelsLoading(false);
      setCloneSyncMcp(true);
      setCloneSyncSkills(true);
      setCloneSyncAgents(true);
      setCloneSyncOtherData(true);
      setCloneSyncMode("full");
      setCloneInstallAlias(true);
      setCloneError("");
      setSlugTouched(false);
      setAliasTouched(false);
      setDirTouched(false);
      setCloneSelectedProvider(null);
      setCloneTierModels({});
      setShowClone(true);
      // 加载供应商列表；路由聚合运行时将虚拟供应商「路由聚合」置顶
      void invokeProviderList()
        .then(async (rows) => {
          // Claude 环境只展示勾选了 anthropic 协议的供应商
          const eligible = rows.filter((p) => hasApiType(p.providerTypes, "anthropic"));
          const routeAgg = await fetchRouteAggregationProvider("anthropic");
          if (!current()) return;
          setCloneProviders(routeAgg ? [routeAgg, ...eligible] : eligible);
        })
        .catch((e) => {
          if (current()) setCloneError(`读取供应商失败：${String(e)}`);
        });
    },
    [envs],
  );

  const onCloneSlugChange = (slug: string) => {
    setCloneSlug(slug);
    setSlugTouched(true);
    const clean = slug.trim().toLowerCase();
    if (!aliasTouched && clean) setCloneAlias(`claude-${clean}`);
    if (!dirTouched && clean) setCloneConfigDir(`~/.claude-${clean}`);
  };

  const onCloneNameChange = (name: string) => {
    setCloneName(name);
    if (!slugTouched) {
      const slug = name
        .trim()
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, "-")
        .replace(/^-+|-+$/g, "")
        .slice(0, 32);
      if (slug) {
        setCloneSlug(slug);
        if (!aliasTouched) setCloneAlias(`claude-${slug}`);
        if (!dirTouched) setCloneConfigDir(`~/.claude-${slug}`);
      }
    }
  };

  // 模型列表两层来源：
  // 1. 优先：所选供应商的 `customModels`（已在打开表单时同步装入 `cloneRemoteModels`
  //    / `editRemoteModels`）。这是"已配置供应商"路径，**不**触发任何远端请求。
  // 2. 回退：当前环境手填 baseUrl + apiKey 时，点击"拉取列表"按钮调用
  //    `invokeFetchRemoteModels` 远端拉取（这是"临时配置"路径，供应商库规则不适用）。
  const fetchModels = useCallback(
    async (mode: "clone" | "edit") => {
      const current = (mode === "clone" ? cloneModelRequest : editModelRequest).begin();
      const baseUrl = mode === "clone" ? cloneBaseUrl : editBaseUrl;
      const apiKey = mode === "clone" ? cloneApiKey : editApiKey;
      const setLoading = mode === "clone" ? setCloneModelsLoading : setEditModelsLoading;
      const setModels = mode === "clone" ? setCloneRemoteModels : setEditRemoteModels;
      const setModel = mode === "clone" ? setCloneModel : setEditModel;

      // 关联供应商后，customModels 是唯一来源；只有未关联供应商的临时配置
      // 才允许通过 Base URL 拉取远端列表。
      const provider = mode === "clone" ? cloneSelectedProvider : editSelectedProvider;
      if (mode === "edit" && !editSourceReady) {
        setStatusMsg("绑定来源尚未读取成功，不能拉取远端模型");
        return;
      }
      if (provider) {
        setLoading(true);
        try {
          const source = await getProviderSource(provider.id, "anthropic");
          if (!current()) return;
          const options = source.models.map((model) => model.id);
          setModels(options);
          setStatusMsg(
            options.length
              ? `已读取 ${options.length} 个已配置模型`
              : "来源未配置可用模型，请到供应商管理中配置",
          );
        } catch (error) {
          if (current()) setStatusMsg(`读取来源模型失败，已保留原候选：${String(error)}`);
        } finally {
          if (current()) setLoading(false);
        }
        return;
      }

      setLoading(true);
      try {
        const models = await invokeFetchRemoteModels(baseUrl, apiKey || undefined);
        if (!current()) return;
        if (models.length === 0) {
          setStatusMsg("远端未返回可用模型，仍可手动输入");
          return;
        }
        setModels(models);
        setModel(models[0]);
        setStatusMsg(`已拉取 ${models.length} 个远端模型`);
      } catch (err) {
        if (!current()) return;
        setStatusMsg(`拉取模型失败：${err instanceof Error ? err.message : String(err)}`);
      } finally {
        if (current()) setLoading(false);
      }
    },
    [
      cloneApiKey,
      cloneBaseUrl,
      editApiKey,
      editBaseUrl,
      cloneSelectedProvider,
      editSelectedProvider,
      editSourceReady,
      setStatusMsg,
    ],
  );

  const handleClone = useCallback(async () => {
    const current = cloneSaveRequest.begin();
    setBusy(true);
    setCloneError("");
    try {
      // 四档模型：仅传显式覆盖的档位（留空跟随主模型）
      const tiers: Record<string, string> = {};
      for (const tier of MODEL_TIERS) {
        const v = (cloneTierModels[tier.key] ?? "").trim();
        if (v) tiers[tier.key] = v;
      }
      const result = await invokeClone({
        sourceId: cloneSourceId,
        name: cloneName.trim(),
        slug: cloneSlug.trim(),
        configDir: cloneConfigDir.trim(),
        aliasName: cloneAlias.trim(),
        notes: cloneNotes.trim() || undefined,
        baseUrl: cloneBaseUrl.trim() || undefined,
        apiKey: cloneApiKey.trim() || undefined,
        model: cloneModel.trim() || undefined,
        modelHaiku: tiers.haiku || undefined,
        modelSonnet: tiers.sonnet || undefined,
        modelOpus: tiers.opus || undefined,
        modelFable: tiers.fable || undefined,
        syncMcp: cloneSyncMcp,
        syncSkills: cloneSyncSkills,
        syncAgents: cloneSyncAgents,
        syncOtherData: cloneSyncOtherData,
        syncMode: cloneSyncMode,
        installAlias: cloneInstallAlias,
        providerId: cloneSelectedProvider?.id || undefined,
      });
      if (!current()) return;
      if (!result.ok) {
        setCloneError(result.message);
        return;
      }
      setBusy(false);
      closeClone();
      setStatusMsg(result.message);
      await refresh();
    } catch (err) {
      if (!current()) return;
      setCloneError(err instanceof Error ? err.message : String(err));
    } finally {
      if (current()) setBusy(false);
    }
  }, [
    cloneSourceId,
    cloneName,
    cloneSlug,
    cloneConfigDir,
    cloneAlias,
    cloneNotes,
    cloneBaseUrl,
    cloneApiKey,
    cloneModel,
    cloneTierModels,
    cloneSyncMcp,
    cloneSyncSkills,
    cloneSyncAgents,
    cloneSyncOtherData,
    cloneSyncMode,
    cloneInstallAlias,
    refresh,
  ]);

  const openEdit = useCallback(async (env: ClaudeEnvironment) => {
    sourceRefreshRequest.invalidate();
    editRequest.setScope(`true:${env.id}`);
    const current = editRequest.begin();
    editSecretRequest.setScope(`true:${env.id}`);
    const secretCurrent = editSecretRequest.begin();
    editModelRequest.invalidate();
    setEditSourceReady(false);
    setEditId(env.id);
    setEditName(env.name);
    setEditSlug(env.slug);
    setEditConfigDir(env.configDir);
    editOriginalConfigDirRef.current = env.configDir;
    setEditAlias(env.aliasName);
    setEditNotes(env.notes);
    setEditIsDefault(env.isDefault);
    // 预填 settings.json 当前值；默认环境也参与供应商 / BaseURL / API Key / 模型编辑。
    const baseUrl = env.baseUrl ?? "";
    const model = env.model ?? "";
    // 回填四档模型（仅含与主模型不同的档位）
    const tiersRaw = env.modelTiers ?? {};
    setEditBaseUrl(baseUrl);
    setEditModel(model);
    setEditRemoteModels([]);
    setEditModelsLoading(false);
    setEditApiKeyVisible(false);
    setEditError("");
    setEditSelectedProvider(null);
    setEditTierModels({ ...tiersRaw });
    // token 列表接口不回传：先以空值打开（避免误判为删除），再按需拉取真值填入并作为三态基准。
    setEditApiKey("");
    editEnvOriginalRef.current = {
      baseUrl,
      apiKey: "",
      model,
      modelTiers: { ...tiersRaw },
      providerId: env.providerId ?? "",
    };
    setShowEdit(true);
    // 默认环境也需读取当前密钥（通过专用命令从 ~/.claude/settings.json 读取）
    if (env.hasApiKey) {
      try {
        const secret = await invokeGetSecret(env.id);
        if (current() && secretCurrent()) {
          setEditApiKey(secret);
          editEnvOriginalRef.current = {
            baseUrl,
            apiKey: secret,
            model,
            modelTiers: { ...tiersRaw },
            providerId: env.providerId ?? "",
          };
        }
      } catch {
        // 拉取失败则保持空，用户可重新输入
      }
    }
    // 加载供应商列表用于选择；路由聚合运行时将虚拟供应商「路由聚合」置顶
    if (!current()) return;
    void invokeProviderList()
      .then(async (rows) => {
        const eligible = rows.filter((p) => hasApiType(p.providerTypes, "anthropic"));
        const routeAgg = await fetchRouteAggregationProvider("anthropic");
        if (!current()) return;
        const all = routeAgg ? [routeAgg, ...eligible] : eligible;
        setEditProviders(all);
        // 预选关联的供应商；其自定义模型列表直接作为模型下拉选项
        const linked = all.find((p) => p.id === env.providerId) ?? null;
        if (env.providerId && !linked) {
          setEditError("已绑定来源不存在或不支持当前协议，请明确切换供应商或解除绑定");
          setEditSourceReady(false);
          return;
        }
        setEditSelectedProvider(linked);
        setEditSourceReady(true);
        setEditRemoteModels(customModelOptionsOf(linked));
      })
      .catch((e) => {
        if (current()) {
          setEditError(`读取绑定供应商失败，未更改原绑定：${String(e)}`);
          setEditSourceReady(false);
        }
      });
  }, []);

  const handleEdit = useCallback(async () => {
    if (!editId) return;
    if (!editSourceReady) {
      setEditError("供应商绑定尚未读取成功，请重新打开编辑后保存");
      return;
    }
    setShowMigrateConfirm(false);
    const current = editSaveRequest.begin();
    setBusy(true);
    setEditError("");
    try {
      // 三态：值未变 → undefined（不下发）；变化后为空 → ""（删除）；否则写入新值。
      const orig = editEnvOriginalRef.current;
      const diffField = (next: string, prev: string): string | undefined =>
        next === prev ? undefined : next;
      // 默认环境也支持供应商 / BaseURL / API Key / 模型编辑（settings.json env 节点）
      const envPayload = {
        baseUrl: diffField(editBaseUrl.trim(), orig.baseUrl),
        apiKey: diffField(editApiKey.trim(), orig.apiKey),
        model: diffField(editModel.trim(), orig.model),
        providerId: diffField(editSelectedProvider?.id ?? "", orig.providerId),
      };
      // 四档模型下发：只传显式变化过的档位（空串=清空该档，回退主模型）
      const tierDiff = (tierKey: string) => {
        const next = (editTierModels[tierKey] ?? "").trim();
        const prev = orig.modelTiers?.[tierKey] ?? "";
        return next === prev ? undefined : next;
      };
      const result = await invokeUpsert({
        id: editId,
        name: editName.trim(),
        slug: editSlug.trim(),
        configDir: editConfigDir.trim(),
        aliasName: editAlias.trim(),
        notes: editNotes.trim() || undefined,
        ...envPayload,
        modelHaiku: tierDiff("haiku"),
        modelSonnet: tierDiff("sonnet"),
        modelOpus: tierDiff("opus"),
        modelFable: tierDiff("fable"),
      });
      if (!current()) return;
      if (!result.ok) {
        setEditError(result.message);
        return;
      }
      setBusy(false);
      closeEdit();
      setStatusMsg(result.message);
      await refresh();
    } catch (err) {
      if (!current()) return;
      setEditError(err instanceof Error ? err.message : String(err));
    } finally {
      if (current()) setBusy(false);
    }
  }, [
    editId,
    editName,
    editSlug,
    editConfigDir,
    editAlias,
    editNotes,
    editIsDefault,
    editBaseUrl,
    editApiKey,
    editModel,
    editSelectedProvider,
    editSourceReady,
    editTierModels,
    refresh,
  ]);

  // 保存入口：非默认环境且配置目录确实变化时，先弹迁移确认；否则直接保存。
  const onSaveClick = useCallback(() => {
    if (!editId) return;
    const nextDir = editConfigDir.trim();
    const prevDir = editOriginalConfigDirRef.current;
    if (!editIsDefault && nextDir && nextDir !== prevDir) {
      setShowMigrateConfirm(true);
      return;
    }
    void handleEdit();
  }, [editId, editConfigDir, editIsDefault, handleEdit]);

  const handleScan = useCallback(async () => {
    setBusy(true);
    try {
      const result = await invokeSniff();
      setCandidates(result.candidates);
      setSelectedPaths(new Set(result.candidates.map((c) => c.path)));
      setAliasPaths(new Set());
      setShowScan(true);
      setStatusMsg(result.message);
    } catch (err) {
      setStatusMsg(`扫描失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusy(false);
    }
  }, []);

  const handleImportSelected = useCallback(async () => {
    if (selectedPaths.size === 0) {
      setStatusMsg("请先勾选要导入的目录");
      return;
    }
    setBusy(true);
    try {
      let ok = 0;
      const errors: string[] = [];
      for (const path of selectedPaths) {
        const cand = candidates.find((c) => c.path === path);
        try {
          const result = await invokeImport({
            configDir: path,
            name: cand?.suggestedName,
            slug: cand?.suggestedSlug,
            aliasName: cand?.suggestedAlias,
            installAlias: aliasPaths.has(path),
          });
          if (result.ok) ok += 1;
          else errors.push(result.message);
        } catch (err) {
          errors.push(err instanceof Error ? err.message : String(err));
        }
      }
      setShowScan(false);
      await refresh();
      if (errors.length === 0) {
        setStatusMsg(`已导入 ${ok} 个环境`);
      } else {
        setStatusMsg(`导入完成：成功 ${ok}，失败 ${errors.length}。${errors[0]}`);
      }
    } finally {
      setBusy(false);
    }
  }, [selectedPaths, candidates, aliasPaths, refresh]);

  const handleDelete = useCallback(async () => {
    if (!deleteTarget) return;
    setBusy(true);
    try {
      const result = await invokeDelete(deleteTarget.id, deleteFiles);
      setDeleteTarget(null);
      setDeleteFiles(false);
      setStatusMsg(result.message);
      await refresh();
    } catch (err) {
      setStatusMsg(`删除失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusy(false);
    }
  }, [deleteTarget, deleteFiles, refresh]);

  const handleInstallEnvAlias = useCallback(
    async (env: ClaudeEnvironment) => {
      if (env.isDefault) {
        setStatusMsg("默认环境不支持写入 shell 别名，请直接运行 claude");
        return;
      }
      setBusy(true);
      try {
        const status = await invokeInstallEnvAlias(env.id);
        setShell(status);
        setStatusMsg(status.message);
        if (status.preview) setShowShellPreview(true);
        await refresh();
      } catch (err) {
        setStatusMsg(`写入别名失败：${err instanceof Error ? err.message : String(err)}`);
      } finally {
        setBusy(false);
      }
    },
    [refresh],
  );

  const handleRemoveEnvAlias = useCallback(
    async (env: ClaudeEnvironment) => {
      if (env.isDefault) return;
      setBusy(true);
      try {
        const status = await invokeRemoveEnvAlias(env.id);
        setShell(status);
        setStatusMsg(status.message);
        await refresh();
      } catch (err) {
        setStatusMsg(`移除别名失败：${err instanceof Error ? err.message : String(err)}`);
      } finally {
        setBusy(false);
      }
    },
    [refresh],
  );

  const handleReveal = useCallback(async (id: string) => {
    try {
      const result = await invokeReveal(id);
      setStatusMsg(result.message);
    } catch (err) {
      setStatusMsg(`打开目录失败：${err instanceof Error ? err.message : String(err)}`);
    }
  }, []);

  const handleOpenSettings = useCallback(async (id: string) => {
    try {
      const result = await invokeOpenSettings(id);
      setStatusMsg(result.message);
    } catch (err) {
      setStatusMsg(`打开配置失败：${err instanceof Error ? err.message : String(err)}`);
    }
  }, []);

  const handleSyncMcp = useCallback(
    async (env: ClaudeEnvironment) => {
      if (env.isDefault) {
        setStatusMsg(
          `默认环境已直接使用 ${formatDisplayPath(env.globalMcpPath) || "MCP 文件"}，无需同步`,
        );
        return;
      }
      setBusy(true);
      try {
        const result = await invokeSyncMcp(env.id);
        setStatusMsg(result.message);
        await refresh();
      } catch (err) {
        setStatusMsg(`同步 MCP 失败：${err instanceof Error ? err.message : String(err)}`);
      } finally {
        setBusy(false);
      }
    },
    [refresh],
  );

  const handleSyncSkills = useCallback(
    async (env: ClaudeEnvironment) => {
      if (env.isDefault) {
        setStatusMsg("默认环境无需同步 skills");
        return;
      }
      setBusy(true);
      try {
        const result = await invokeSyncSkills(env.id);
        setStatusMsg(result.message);
        await refresh();
      } catch (err) {
        setStatusMsg(`同步 skills 失败：${err instanceof Error ? err.message : String(err)}`);
      } finally {
        setBusy(false);
      }
    },
    [refresh],
  );

  const loadPluginDetails = useCallback(async (env: ClaudeEnvironment) => {
    const token = (pluginDetailTokenRef.current[env.id] ?? 0) + 1;
    pluginDetailTokenRef.current[env.id] = token;
    setPluginPanels((prev) => ({ ...prev, [env.id]: { status: "loading" } }));
    try {
      const result = await invokeListPlugins(env.id);
      if (pluginDetailTokenRef.current[env.id] !== token) return;
      setPluginPanels((prev) => ({
        ...prev,
        [env.id]: { status: "ready", plugins: result.plugins ?? [] },
      }));
    } catch (err) {
      if (pluginDetailTokenRef.current[env.id] !== token) return;
      setPluginPanels((prev) => ({
        ...prev,
        [env.id]: {
          status: "error",
          message: err instanceof Error ? err.message : String(err),
        },
      }));
    }
  }, []);

  const togglePluginPanel = useCallback(
    (env: ClaudeEnvironment) => {
      if (pluginPanels[env.id]) {
        pluginDetailTokenRef.current[env.id] = (pluginDetailTokenRef.current[env.id] ?? 0) + 1;
        setPluginPanels((prev) => {
          const next = { ...prev };
          delete next[env.id];
          return next;
        });
        return;
      }
      void loadPluginDetails(env);
    },
    [pluginPanels, loadPluginDetails],
  );

  const handleSyncPlugins = useCallback(
    async (env: ClaudeEnvironment) => {
      // 入口不做禁用态（规格要求每个自定义环境都有可用入口），只用这个守卫挡同一环境的重复点击。
      if (pluginSyncingRef.current.has(env.id)) return;
      pluginSyncingRef.current.add(env.id);
      setPluginSyncingIds((prev) => ({ ...prev, [env.id]: true }));
      setPluginSyncErrors((prev) => {
        const next = { ...prev };
        delete next[env.id];
        return next;
      });
      setPluginSyncResults((prev) => {
        const next = { ...prev };
        delete next[env.id];
        return next;
      });
      try {
        const result = await invokeSyncPlugins(env.id);
        setPluginSyncResults((prev) => ({ ...prev, [env.id]: result }));
        setStatusMsg(result.message);
        await refresh();
        // 同步后计数与明细都会变，展开着的面板要重读。
        if (pluginPanels[env.id]) await loadPluginDetails(env);
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        setPluginSyncErrors((prev) => ({ ...prev, [env.id]: message }));
        setStatusMsg(`同步插件失败：${message}`);
      } finally {
        pluginSyncingRef.current.delete(env.id);
        setPluginSyncingIds((prev) => {
          const next = { ...prev };
          delete next[env.id];
          return next;
        });
      }
    },
    [pluginPanels, refresh, loadPluginDetails],
  );

  const copyPreview = useCallback(async () => {
    const text = shell?.preview || "";
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      setStatusMsg("已复制 shell 别名预览");
    } catch {
      setStatusMsg("复制失败，请手动选择文本");
    }
  }, [shell]);

  return (
    <>
      <div className="content-header">
        <div className="content-header-bar">
          <h1 className="content-title">
            <span className="title-crumb">
              环境与配置<span className="title-sep">/</span>
            </span>
            Claude 环境
          </h1>
          <div className="header-actions">
            {/* 从右到左：复制、扫描 */}
            <button
              className={`action-btn ${busy ? "sniffing" : ""}`}
              data-tooltip={loaded && envs.length === 0 ? "请先安装 Claude Code" : "扫描已有目录"}
              onClick={() => void handleScan()}
              disabled={busy || (loaded && envs.length === 0)}
            >
              <IconScan />
            </button>
            <button
              className="action-btn"
              data-tooltip={loaded && envs.length === 0 ? "请先安装 Claude Code" : "从现有环境复制"}
              onClick={() => openClone()}
              disabled={busy || envs.length === 0}
            >
              <IconClone />
            </button>
          </div>
        </div>
      </div>

      <div className="content-body">
        <Toast message={statusMsg} />

        {loaded && envs.length > 0 && (
          <div className="mcp-summary claude-env-summary">
            共 <strong>{envs.length}</strong> 个环境
          </div>
        )}

        {loaded && envs.length > 0 && (
          <div className="claude-env-disclaimer">
            {"通过 "}
            <code>CLAUDE_CONFIG_DIR</code>
            {
              " 隔离多套 Claude Code 配置目录。新建环境默认复制源环境的 settings.json 和 CLAUDE.md，skills、agents、会话、记忆等配置可选软链接或者全量复制。默认环境的 MCP 在 "
            }
            <code>{formatDisplayPath(defaultEnv?.globalMcpPath ?? "") || "全局 MCP 文件"}</code>
            {"；自定义环境在 "}
            <code>{"${自定义配置目录}/.claude.json"}</code>
            {"，默认隔离，可用「同步 MCP」功能把默认环境 MCP 同步到自定义环境中。"}
          </div>
        )}

        {!loaded ? (
          <div className="empty-state">
            <div className="empty-state-text">正在加载…</div>
          </div>
        ) : envs.length === 0 ? (
          <div className="empty-state">
            <IconEmpty />
            <div className="empty-state-text">未检测到 Claude Code</div>
            <div className="empty-state-subtext">
              请先安装 Claude Code CLI（例如 <code>claude</code>{" "}
              命令），安装后重新打开本页即可管理多环境配置。
            </div>
          </div>
        ) : (
          <div className="claude-env-list">
            {envs.map((env) => (
              <div
                key={env.id}
                className={`claude-env-card ${env.isDefault ? "is-default" : ""} ${
                  !env.dirExists ? "missing" : ""
                }`}
              >
                <div className="claude-env-card-main">
                  <div className="claude-env-title-row">
                    <span className="claude-env-name">{env.name}</span>
                    {!env.isDefault && (
                      <span className={`claude-env-badge source-${env.source}`}>
                        {sourceLabel(env.source, env.isDefault)}
                      </span>
                    )}
                    {!env.dirExists && <span className="claude-env-badge warn">目录不存在</span>}
                    {env.aliasInstalled && !env.isDefault && (
                      <span className="claude-env-badge ok">别名已写入</span>
                    )}
                    {!env.isDefault &&
                      (env.mcpSyncStatus === "out_of_sync" || env.mcpSyncStatus === "missing") && (
                        <span className="claude-env-badge warn">MCP 未对齐</span>
                      )}
                    {!env.isDefault && env.mcpSyncStatus === "in_sync" && (
                      <span className="claude-env-badge ok">MCP 已对齐</span>
                    )}
                    {!env.isDefault && env.skillsSyncStatus === "in_sync" && (
                      <span className="claude-env-badge ok">skills 已对齐</span>
                    )}
                    {!env.isDefault && env.skillsSyncStatus !== "in_sync" && (
                      <span className="claude-env-badge warn">skills 未对齐</span>
                    )}
                  </div>
                  <div className="claude-env-meta">
                    配置路径：<code>{formatDisplayPath(env.configDir)}</code>
                  </div>
                  <div className="claude-env-meta">
                    启动：
                    {env.isDefault ? <code>claude</code> : <code>{env.aliasName}</code>}
                    {!env.isDefault && (
                      <span className="claude-env-meta-dim">
                        {" （"}
                        <code>{`CLAUDE_CONFIG_DIR=${formatDisplayPath(env.configDir)} claude`}</code>
                        {"）"}
                      </span>
                    )}
                  </div>
                  <div className="claude-env-meta">
                    {namesSummary("MCP", env.mcpServerNames, env.mcpServerCount)}
                  </div>
                  <div className="claude-env-meta">
                    {namesSummary("skills", env.skillNames, env.skillCount)}
                  </div>
                  <div
                    className="claude-env-meta"
                    data-testid={`claude-env-plugin-count-${env.id}`}
                  >
                    插件：已装 {env.pluginCount} / 已启用 {env.enabledPluginCount}
                    <button
                      type="button"
                      className="claude-env-badge"
                      style={{ marginLeft: 8, cursor: "pointer" }}
                      data-testid={`claude-env-plugin-toggle-${env.id}`}
                      aria-expanded={Boolean(pluginPanels[env.id])}
                      onClick={() => togglePluginPanel(env)}
                    >
                      {pluginPanels[env.id] ? "收起插件明细" : "插件明细"}
                    </button>
                  </div>
                  {env.model && (
                    <div className="claude-env-meta">
                      模型：<code>{env.model}</code>
                    </div>
                  )}
                  {env.notes ? <div className="claude-env-notes">{env.notes}</div> : null}
                  {pluginPanels[env.id] && (
                    <PluginDetailPanel envId={env.id} state={pluginPanels[env.id]} />
                  )}
                  {pluginSyncResults[env.id] && (
                    <PluginSyncResultPanel result={pluginSyncResults[env.id]} />
                  )}
                  {pluginSyncErrors[env.id] && (
                    <div
                      className="claude-env-notes"
                      data-testid={`claude-env-plugin-sync-error-${env.id}`}
                    >
                      同步插件失败：{pluginSyncErrors[env.id]}
                    </div>
                  )}
                </div>
                <div className="claude-env-actions">
                  {!env.isDefault && (
                    <button
                      type="button"
                      className={`claude-env-action-btn ${
                        pluginSyncingIds[env.id] ? "sniffing" : ""
                      }`}
                      data-tooltip="从主环境同步插件"
                      data-testid={`claude-env-plugin-sync-${env.id}`}
                      onClick={() => void handleSyncPlugins(env)}
                    >
                      <IconSyncPlugins />
                    </button>
                  )}
                  {!env.isDefault && (
                    <button
                      type="button"
                      className="claude-env-action-btn"
                      data-tooltip="同步默认环境 skills"
                      onClick={() => void handleSyncSkills(env)}
                      disabled={busy || !env.dirExists}
                    >
                      <IconSyncSkills />
                    </button>
                  )}
                  {!env.isDefault && (
                    <button
                      type="button"
                      className="claude-env-action-btn"
                      data-tooltip="同步默认环境 MCP"
                      onClick={() => void handleSyncMcp(env)}
                      disabled={busy || !env.dirExists}
                    >
                      <IconSyncMcp />
                    </button>
                  )}
                  {!env.isDefault &&
                    (env.aliasInstalled ? (
                      <button
                        type="button"
                        className="claude-env-action-btn"
                        data-tooltip={`移除别名 ${env.aliasName}`}
                        onClick={() => void handleRemoveEnvAlias(env)}
                        disabled={busy}
                      >
                        <IconTerminal />
                      </button>
                    ) : (
                      <button
                        type="button"
                        className="claude-env-action-btn"
                        data-tooltip={`写入别名 ${env.aliasName}`}
                        onClick={() => void handleInstallEnvAlias(env)}
                        disabled={busy || !env.dirExists}
                      >
                        <IconTerminal />
                      </button>
                    ))}
                  <button
                    type="button"
                    className="claude-env-action-btn"
                    data-tooltip="打开 settings.json"
                    onClick={() => void handleOpenSettings(env.id)}
                    disabled={!env.dirExists}
                  >
                    <IconFile />
                  </button>
                  <button
                    type="button"
                    className="claude-env-action-btn"
                    data-tooltip="在 Finder 中打开"
                    onClick={() => void handleReveal(env.id)}
                    disabled={!env.dirExists}
                  >
                    <IconFolder />
                  </button>
                  <button
                    type="button"
                    className="claude-env-action-btn"
                    data-tooltip="以此为源复制"
                    onClick={() => openClone(env)}
                    disabled={!env.dirExists}
                  >
                    <IconCopy />
                  </button>
                  <button
                    type="button"
                    className="claude-env-action-btn"
                    data-tooltip="编辑环境信息"
                    onClick={() => void openEdit(env)}
                  >
                    <IconEdit />
                  </button>
                  {!env.isDefault && (
                    <button
                      type="button"
                      className="claude-env-action-btn danger"
                      data-tooltip="删除"
                      onClick={() => {
                        setDeleteTarget(env);
                        setDeleteFiles(false);
                      }}
                    >
                      <IconTrash />
                    </button>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* ===== Clone Modal ===== */}
      <div className={`modal-overlay ${showClone ? "visible" : ""}`} {...cloneDismiss}>
        <div className="modal modal-lg claude-env-modal">
          <div className="modal-header">
            <h2 className="modal-title">从现有环境复制</h2>
            <button className="modal-close" onClick={() => !busy && closeClone()} disabled={busy}>
              <IconClose />
            </button>
          </div>
          <div className="modal-body claude-env-modal-body">
            <div className="form-group">
              <label className="form-label" id="ce-source-label">
                源环境
              </label>
              <div
                className={`app-select ${cloneSourceOpen ? "open" : ""} ${busy ? "disabled" : ""}`}
                ref={cloneSourceRef}
              >
                <button
                  type="button"
                  id="ce-source"
                  className="app-select-trigger form-input"
                  aria-haspopup="listbox"
                  aria-expanded={cloneSourceOpen}
                  aria-labelledby="ce-source-label"
                  disabled={busy}
                  onClick={() => {
                    if (!busy) setCloneSourceOpen((v) => !v);
                  }}
                >
                  <span className={`app-select-value ${cloneSourceEnv ? "" : "placeholder"}`}>
                    {cloneSourceEnv
                      ? `${cloneSourceEnv.name}${cloneSourceEnv.dirExists ? "" : "（目录不存在）"}`
                      : "请选择源环境"}
                  </span>
                  <span className="app-select-chevron" aria-hidden>
                    <IconChevron open={cloneSourceOpen} />
                  </span>
                </button>
                {cloneSourceOpen && (
                  <div className="app-select-menu" role="listbox" aria-labelledby="ce-source-label">
                    {envs.length === 0 ? (
                      <div className="app-select-empty">暂无可用环境</div>
                    ) : (
                      envs.map((e) => {
                        const selected = e.id === cloneSourceId;
                        const disabled = !e.dirExists;
                        return (
                          <button
                            key={e.id}
                            type="button"
                            role="option"
                            aria-selected={selected}
                            className={`app-select-option ${selected ? "selected" : ""} ${
                              disabled ? "disabled" : ""
                            }`}
                            disabled={disabled || busy}
                            onClick={() => {
                              if (disabled || busy) return;
                              setCloneSourceId(e.id);
                              setCloneSourceOpen(false);
                            }}
                          >
                            <span className="app-select-option-title">{e.name}</span>
                            <span className="app-select-option-sub">
                              {formatDisplayPath(e.configDir)}
                              {disabled ? " · 目录不存在" : ""}
                            </span>
                          </button>
                        );
                      })
                    )}
                  </div>
                )}
              </div>
            </div>
            <div className="form-group">
              <label className="form-label" htmlFor="ce-name">
                显示名称
              </label>
              <input
                ref={nameInputRef}
                id="ce-name"
                className="form-input"
                placeholder="例如：工作账号"
                value={cloneName}
                onChange={(e) => onCloneNameChange(e.target.value)}
                disabled={busy}
              />
            </div>
            <div className="form-group">
              <label className="form-label" htmlFor="ce-slug">
                slug
              </label>
              <input
                id="ce-slug"
                className="form-input"
                placeholder="work"
                value={cloneSlug}
                onChange={(e) => onCloneSlugChange(e.target.value)}
                disabled={busy}
              />
            </div>
            <div className="form-group">
              <label className="form-label" htmlFor="ce-dir">
                配置目录
              </label>
              <input
                id="ce-dir"
                className="form-input"
                placeholder="~/.claude-work"
                value={cloneConfigDir}
                onChange={(e) => {
                  setDirTouched(true);
                  setCloneConfigDir(e.target.value);
                }}
                disabled={busy}
              />
            </div>
            <div className="form-group">
              <label className="form-label" htmlFor="ce-alias">
                shell 别名
              </label>
              <input
                id="ce-alias"
                className="form-input"
                placeholder="claude-work"
                value={cloneAlias}
                onChange={(e) => {
                  setAliasTouched(true);
                  setCloneAlias(e.target.value);
                }}
                disabled={busy}
              />
            </div>
            <div className="form-group">
              <label className="form-label" htmlFor="ce-notes">
                备注（可选）
              </label>
              <input
                id="ce-notes"
                className="form-input"
                placeholder="可选说明"
                value={cloneNotes}
                onChange={(e) => setCloneNotes(e.target.value)}
                disabled={busy}
              />
            </div>
            {/* 供应商选择：选后可一键填入 Base URL + 默认模型（位于 Base URL 之上） */}
            {cloneProviders.length > 0 && (
              <div className="form-group">
                <label className="form-label" htmlFor="ce-provider">
                  选择供应商（可选）
                </label>
                <ProviderSelect
                  id="ce-provider"
                  providers={cloneProviders}
                  value={cloneSelectedProvider}
                  onChange={async (p) => {
                    sourceRefreshRequest.invalidate();
                    cloneModelRequest.invalidate();
                    setCloneSelectedProvider(p);
                    if (p) {
                      setCloneBaseUrl(p.baseUrl);
                      // 自定义模型列表：已配置时直接作为模型下拉选项；未配置时清空（无远端拉取回退）
                      setCloneRemoteModels(customModelOptionsOf(p));
                      // 主模型与四档由环境自身配置，不从供应商带入。
                      // 填入 API Key
                      setCloneApiKey(""); // Rust resolves bound credentials when saving.
                    } else {
                      setCloneRemoteModels([]);
                    }
                  }}
                  disabled={busy}
                  allowClear
                />
                <div className="claude-env-form-hint">
                  选择后绑定供应商并读取已保存的模型；连接和凭据由后端同步，默认模型与档位由本环境选择。
                </div>
              </div>
            )}
            <div className="form-group">
              <label className="form-label" htmlFor="ce-base-url">
                Base URL（可选）
              </label>
              <input
                id="ce-base-url"
                className="form-input"
                type="url"
                placeholder="留空则复用源环境 ANTHROPIC_BASE_URL"
                value={cloneBaseUrl}
                readOnly={!!cloneSelectedProvider}
                onChange={(e) => setCloneBaseUrl(e.target.value)}
                disabled={busy}
                autoComplete="off"
                spellCheck={false}
              />
            </div>
            <div className="form-group">
              <label className="form-label" htmlFor="ce-api-key">
                API Key（可选）
              </label>
              <div className="form-input-with-action">
                <input
                  id="ce-api-key"
                  className="form-input"
                  type={showCloneApiKey ? "text" : "password"}
                  placeholder="留空则复用源环境 ANTHROPIC_AUTH_TOKEN"
                  value={cloneApiKey}
                  readOnly={!!cloneSelectedProvider}
                  onChange={(e) => setCloneApiKey(e.target.value)}
                  disabled={busy}
                  autoComplete="new-password"
                  spellCheck={false}
                />
                <button
                  type="button"
                  className="form-input-action"
                  data-tooltip={showCloneApiKey ? "隐藏 API Key" : "显示 API Key"}
                  aria-label={showCloneApiKey ? "隐藏 API Key" : "显示 API Key"}
                  aria-pressed={showCloneApiKey}
                  onClick={() => setShowCloneApiKey((v) => !v)}
                  disabled={busy}
                  tabIndex={0}
                >
                  {showCloneApiKey ? <IconEyeOff /> : <IconEye />}
                </button>
              </div>
            </div>
            <div className="form-group">
              <div className="claude-env-model-label-row">
                <label className="form-label" htmlFor="ce-model">
                  默认模型（可选）
                </label>
                <button
                  type="button"
                  className="claude-env-fetch-models-btn"
                  data-tooltip="从当前 Base URL 拉取模型列表"
                  onClick={() => void fetchModels("clone")}
                  disabled={busy || cloneModelsLoading}
                >
                  <IconDownload />
                  {cloneModelsLoading ? "拉取中…" : "拉取列表"}
                </button>
              </div>
              <ModelComboBox
                id="ce-model"
                value={cloneModel}
                onChange={(value) => {
                  cloneModelRequest.invalidate();
                  setCloneModelsLoading(false);
                  setCloneModel(value);
                }}
                options={cloneRemoteModels}
                disabled={busy}
                placeholder="留空则不指定；填写后写入 ANTHROPIC_MODEL；留空的档位回退到此值"
              />
              <div className="claude-env-form-hint">
                默认模型回用于各档位；若要按档覆盖，请在下面档位模型中填写。
              </div>
            </div>
            {/* 四档模型覆盖 */}
            <div className="form-group">
              <label className="form-label">
                档位模型 <span className="form-label-optional">可选 · 按档覆盖默认值</span>
              </label>
              {MODEL_TIERS.map((tier) => {
                const tierKey = tier.key;
                const current = cloneTierModels[tierKey] ?? "";
                const idFor = `ce-tier-${tierKey}`;
                return (
                  <div key={tierKey} style={{ marginBottom: 8 }}>
                    <div className="ai-provider-tier-label">{tier.label}</div>
                    <ModelComboBox
                      id={idFor}
                      value={current}
                      onChange={(v) => setCloneTierModels((prev) => ({ ...prev, [tierKey]: v }))}
                      options={cloneRemoteModels}
                      disabled={busy}
                      placeholder="留空则跟随默认模型"
                      clearLabel="跟随默认模型"
                    />
                  </div>
                );
              })}
            </div>
            <div className="form-group">
              <label className="ui-check" htmlFor="ce-sync-skills">
                <input
                  id="ce-sync-skills"
                  type="checkbox"
                  className="ui-check-input"
                  checked={cloneSyncSkills}
                  onChange={(e) => setCloneSyncSkills(e.target.checked)}
                  disabled={busy}
                />
                <CheckGlyph />
                <span className="ui-check-label">
                  同步 skills（复制源环境 <code>skills/</code> 目录到新环境）
                </span>
              </label>
              <label className="ui-check" htmlFor="ce-sync-agents">
                <input
                  id="ce-sync-agents"
                  type="checkbox"
                  className="ui-check-input"
                  checked={cloneSyncAgents}
                  onChange={(e) => setCloneSyncAgents(e.target.checked)}
                  disabled={busy}
                />
                <CheckGlyph />
                <span className="ui-check-label">
                  同步 agents（复制源环境 <code>agents/</code> 目录到新环境）
                </span>
              </label>
              <label className="ui-check" htmlFor="ce-sync-other-data">
                <input
                  id="ce-sync-other-data"
                  type="checkbox"
                  className="ui-check-input"
                  checked={cloneSyncOtherData}
                  onChange={(e) => setCloneSyncOtherData(e.target.checked)}
                  disabled={busy}
                />
                <CheckGlyph />
                <span className="ui-check-label">
                  同步会话、历史、记忆等其他数据（复制源环境中除上述选项外的目录和文件）
                </span>
              </label>
              <div className="claude-env-sync-mode" role="radiogroup" aria-label="同步方式">
                <label className="claude-env-sync-mode-option" htmlFor="ce-sync-mode-full">
                  <input
                    id="ce-sync-mode-full"
                    type="radio"
                    name="ce-sync-mode"
                    checked={cloneSyncMode === "full"}
                    onChange={() => setCloneSyncMode("full")}
                    disabled={busy}
                  />
                  <span className="claude-env-sync-radio" aria-hidden="true">
                    <span className="claude-env-sync-radio-dot" />
                  </span>
                  <span>全量同步</span>
                </label>
                <label className="claude-env-sync-mode-option" htmlFor="ce-sync-mode-symlink">
                  <input
                    id="ce-sync-mode-symlink"
                    type="radio"
                    name="ce-sync-mode"
                    checked={cloneSyncMode === "symlink"}
                    onChange={() => setCloneSyncMode("symlink")}
                    disabled={busy}
                  />
                  <span className="claude-env-sync-radio" aria-hidden="true">
                    <span className="claude-env-sync-radio-dot" />
                  </span>
                  <span>软链接同步</span>
                </label>
              </div>
              <label className="ui-check" htmlFor="ce-sync-mcp">
                <input
                  id="ce-sync-mcp"
                  type="checkbox"
                  className="ui-check-input"
                  checked={cloneSyncMcp}
                  onChange={(e) => setCloneSyncMcp(e.target.checked)}
                  disabled={busy}
                />
                <CheckGlyph />
                <span className="ui-check-label">
                  同步全局 MCP（将{" "}
                  <code>
                    {formatDisplayPath(defaultEnv?.globalMcpPath ?? "") || "全局 MCP 文件"}
                  </code>{" "}
                  顶层 mcpServers 写入新环境）
                </span>
              </label>
              <label className="ui-check" htmlFor="ce-install-alias">
                <input
                  id="ce-install-alias"
                  type="checkbox"
                  className="ui-check-input"
                  checked={cloneInstallAlias}
                  onChange={(e) => setCloneInstallAlias(e.target.checked)}
                  disabled={busy}
                />
                <CheckGlyph />
                <span className="ui-check-label">
                  写入 shell 别名（把 <code>{cloneAlias.trim() || "claude-<slug>"}</code> 写入{" "}
                  <code>
                    {shell
                      ? formatDisplayPath(shell.shellConfigPath || shell.zshrcPath)
                      : "shell 配置"}
                  </code>
                  ）
                </span>
              </label>
            </div>
            <div className="claude-env-form-hint">
              <span className="claude-env-form-hint-line">
                {"* 默认复制 settings.json、CLAUDE.md， 其他数据可选复制"}
              </span>
              <span className="claude-env-form-hint-line">
                {"* Base URL / API Key 留空时沿用源环境，填写则写入新环境 settings.json 配置文件中"}
              </span>
              <span className="claude-env-form-hint-line">
                {
                  "* 自定义模型留空则不指定，填写后同步写入 env.ANTHROPIC_MODEL 与各档 DEFAULT_*_MODEL /*_MODEL_NAME"
                }
              </span>
              <span className="claude-env-form-hint-line">
                {
                  "* 软链接同步（推荐）会使已选的 skills、agents 与其他数据跟随源环境变化，即共用源环境的会话、历史和记忆等内容，全量同步会创建独立副本"
                }
              </span>
              <span className="claude-env-form-hint-line">
                {"* 勾选同步 MCP 会以全局配置覆盖新环境的 MCP 配置"}
              </span>
              <span className="claude-env-form-hint-line">
                {
                  "* 勾选写入别名会把该环境的启动别名追加进当前 shell 配置文件，需 source 或新开终端后生效"
                }
              </span>
            </div>
            {cloneError && <div className="mcp-form-error">{cloneError}</div>}
          </div>
          <div className="modal-footer claude-env-clone-footer">
            <button
              className="btn btn-secondary"
              onClick={() => {
                closeClone();
              }}
              disabled={busy}
            >
              取消
            </button>
            <button className="btn btn-primary" onClick={() => void handleClone()} disabled={busy}>
              {busy ? "复制中…" : "创建"}
            </button>
          </div>
        </div>
      </div>

      {/* ===== Edit Modal ===== */}
      <div className={`modal-overlay ${showEdit ? "visible" : ""}`} {...editDismiss}>
        <div className="modal claude-env-modal">
          <div className="modal-header">
            <h2 className="modal-title">编辑环境</h2>
            <button className="modal-close" onClick={() => !busy && closeEdit()} disabled={busy}>
              <IconClose />
            </button>
          </div>
          <div className="modal-body claude-env-modal-body">
            <div className="form-group">
              <label className="form-label" htmlFor="ce-edit-name">
                显示名称
              </label>
              <input
                ref={nameInputRef}
                id="ce-edit-name"
                className="form-input"
                value={editName}
                onChange={(e) => setEditName(e.target.value)}
                disabled={busy}
              />
            </div>
            {!editIsDefault && (
              <>
                <div className="form-group">
                  <label className="form-label" htmlFor="ce-edit-slug">
                    slug
                  </label>
                  <input
                    id="ce-edit-slug"
                    className="form-input"
                    value={editSlug}
                    onChange={(e) => setEditSlug(e.target.value)}
                    disabled={busy}
                  />
                </div>
                <div className="form-group">
                  <label className="form-label" htmlFor="ce-edit-dir">
                    配置目录
                  </label>
                  <input
                    id="ce-edit-dir"
                    className="form-input"
                    value={editConfigDir}
                    onChange={(e) => setEditConfigDir(e.target.value)}
                    disabled={busy}
                  />
                  <div className="claude-env-form-hint">
                    修改后会迁移整个环境目录；目标目录必须不存在或为空。
                  </div>
                </div>
                <div className="form-group">
                  <label className="form-label" htmlFor="ce-edit-alias">
                    shell 别名
                  </label>
                  <input
                    id="ce-edit-alias"
                    className="form-input"
                    value={editAlias}
                    onChange={(e) => setEditAlias(e.target.value)}
                    disabled={busy}
                  />
                </div>
              </>
            )}
            {/* 供应商选择（位于 Base URL 之上） */}
            {!editSourceReady && (
              <div className="form-group">
                <p className="claude-env-form-hint">
                  绑定来源尚未读取成功，不会自动解除绑定或改成远端拉取。可重新打开编辑重试，或明确改为手动配置。
                </p>
                <button
                  type="button"
                  className="btn btn-secondary"
                  disabled={busy}
                  onClick={() => {
                    editRequest.invalidate();
                    editSecretRequest.invalidate();
                    editModelRequest.invalidate();
                    sourceRefreshRequest.invalidate();
                    setEditSelectedProvider(null);
                    setEditRemoteModels([]);
                    setEditSourceReady(true);
                    setEditError("");
                  }}
                >
                  改为手动配置（保存后解绑）
                </button>
              </div>
            )}

            {editProviders.length > 0 && (
              <div className="form-group">
                <label className="form-label" htmlFor="ce-edit-provider">
                  选择供应商（可选）
                </label>
                <ProviderSelect
                  id="ce-edit-provider"
                  providers={editProviders}
                  value={editSelectedProvider}
                  onChange={async (p) => {
                    sourceRefreshRequest.invalidate();
                    editModelRequest.invalidate();
                    editRequest.invalidate();
                    editSecretRequest.invalidate();
                    setEditSourceReady(true);
                    setEditSelectedProvider(p);
                    if (p) {
                      setEditBaseUrl(p.baseUrl);
                      // 自定义模型列表：已配置时直接作为模型下拉选项；未配置时清空（无远端拉取回退）
                      setEditRemoteModels(customModelOptionsOf(p));
                      // 主模型与四档由环境自身配置，不从供应商带入。
                      // 填入 API Key
                      setEditApiKey(""); // Rust resolves bound credentials when saving.
                    } else {
                      setEditRemoteModels([]);
                    }
                  }}
                  disabled={busy}
                  allowClear
                />
              </div>
            )}
            <div className="form-group">
              <label className="form-label" htmlFor="ce-edit-base-url">
                Base URL
              </label>
              <input
                id="ce-edit-base-url"
                className="form-input"
                type="url"
                placeholder="留空即从 settings.json 删除 ANTHROPIC_BASE_URL"
                value={editBaseUrl}
                readOnly={!!editSelectedProvider}
                onChange={(e) => setEditBaseUrl(e.target.value)}
                disabled={busy}
                autoComplete="off"
                spellCheck={false}
              />
            </div>
            <div className="form-group">
              <label className="form-label" htmlFor="ce-edit-api-key">
                API Key
              </label>
              <div className="form-input-with-action">
                <input
                  id="ce-edit-api-key"
                  className="form-input"
                  type={editApiKeyVisible ? "text" : "password"}
                  placeholder="留空即从 settings.json 删除 ANTHROPIC_AUTH_TOKEN"
                  value={editApiKey}
                  readOnly={!!editSelectedProvider}
                  onChange={(e) => {
                    editSecretRequest.invalidate();
                    setEditApiKey(e.target.value);
                  }}
                  disabled={busy}
                  autoComplete="new-password"
                  spellCheck={false}
                />
                <button
                  type="button"
                  className="form-input-action"
                  data-tooltip={editApiKeyVisible ? "隐藏 API Key" : "显示 API Key"}
                  aria-label={editApiKeyVisible ? "隐藏 API Key" : "显示 API Key"}
                  aria-pressed={editApiKeyVisible}
                  onClick={() => setEditApiKeyVisible((v) => !v)}
                  disabled={busy}
                  tabIndex={0}
                >
                  {editApiKeyVisible ? <IconEyeOff /> : <IconEye />}
                </button>
              </div>
            </div>
            <div className="form-group">
              <div className="claude-env-model-label-row">
                <label className="form-label" htmlFor="ce-edit-model">
                  默认模型
                </label>
                <button
                  type="button"
                  className="claude-env-fetch-models-btn"
                  data-tooltip="从当前 Base URL 拉取模型列表"
                  onClick={() => void fetchModels("edit")}
                  disabled={busy || editModelsLoading}
                >
                  <IconDownload />
                  {editModelsLoading ? "拉取中…" : "拉取列表"}
                </button>
              </div>
              <ModelComboBox
                id="ce-edit-model"
                value={editModel}
                onChange={(value) => {
                  editModelRequest.invalidate();
                  setEditModelsLoading(false);
                  setEditModel(value);
                }}
                options={editRemoteModels}
                disabled={busy}
                placeholder="留空即从 settings.json 删除 ANTHROPIC_MODEL；留空的档位回退到此值"
              />
            </div>
            {/* 四档模型覆盖 */}
            <div className="form-group">
              <label className="form-label">
                档位模型 <span className="form-label-optional">可选 · 按档覆盖默认值</span>
              </label>
              {MODEL_TIERS.map((tier) => {
                const tierKey = tier.key;
                const current = editTierModels[tierKey] ?? "";
                const idFor = `ce-edit-tier-${tierKey}`;
                return (
                  <div key={tierKey} style={{ marginBottom: 8 }}>
                    <div className="ai-provider-tier-label">{tier.label}</div>
                    <ModelComboBox
                      id={idFor}
                      value={current}
                      onChange={(v) => setEditTierModels((prev) => ({ ...prev, [tierKey]: v }))}
                      options={editRemoteModels}
                      disabled={busy}
                      placeholder="留空则跟随默认模型"
                      clearLabel="跟随默认模型"
                    />
                  </div>
                );
              })}
              <div className="claude-env-form-hint">
                默认模型与档位模型预填 settings.json 当前值，留空并保存即删除对应键。
              </div>
            </div>
            {editIsDefault && (
              <div className="claude-env-form-hint">
                默认环境路径固定为 <code>{formatDisplayPath(editConfigDir) || "默认环境目录"}</code>
                ，直接运行 <code>claude</code> 使用；该配置将写入默认 settings.json 的 env 节点。
              </div>
            )}
            <div className="form-group">
              <label className="form-label" htmlFor="ce-edit-notes">
                备注
              </label>
              <input
                id="ce-edit-notes"
                className="form-input"
                value={editNotes}
                onChange={(e) => setEditNotes(e.target.value)}
                disabled={busy}
              />
            </div>
            {editError && <div className="mcp-form-error">{editError}</div>}
          </div>
          <div className="modal-footer">
            <button
              className="btn btn-secondary"
              onClick={() => {
                closeEdit();
              }}
              disabled={busy}
            >
              取消
            </button>
            <button className="btn btn-primary" onClick={onSaveClick} disabled={busy}>
              {busy ? "保存中…" : "保存"}
            </button>
          </div>
        </div>
      </div>

      {/* ===== Scan / Import Modal ===== */}
      <div className={`modal-overlay ${showScan ? "visible" : ""}`} {...scanDismiss}>
        <div className="modal modal-lg">
          <div className="modal-header">
            <h2 className="modal-title">扫描到的目录</h2>
            <button
              className="modal-close"
              onClick={() => !busy && setShowScan(false)}
              disabled={busy}
            >
              <IconClose />
            </button>
          </div>
          <div className="modal-body">
            {candidates.length === 0 ? (
              <div className="empty-state-text">
                主目录下没有未登记的 <code>.claude-*</code> 目录
              </div>
            ) : (
              <div className="claude-env-scan-list">
                {candidates.map((c) => {
                  const checked = selectedPaths.has(c.path);
                  const aliasChecked = aliasPaths.has(c.path);
                  return (
                    <div key={c.path} className="claude-env-scan-item">
                      <label className="ui-check claude-env-scan-select">
                        <input
                          type="checkbox"
                          className="ui-check-input"
                          checked={checked}
                          onChange={() => {
                            setSelectedPaths((prev) => {
                              const next = new Set(prev);
                              if (next.has(c.path)) next.delete(c.path);
                              else next.add(c.path);
                              return next;
                            });
                            // 取消勾选目录时，一并撤销其别名写入意图，避免状态残留。
                            setAliasPaths((prev) => {
                              if (!prev.has(c.path)) return prev;
                              const next = new Set(prev);
                              next.delete(c.path);
                              return next;
                            });
                          }}
                          disabled={busy}
                        />
                        <CheckGlyph />
                      </label>
                      <div className="claude-env-scan-info">
                        <div className="claude-env-name">{c.suggestedName}</div>
                        <div className="claude-env-meta">
                          <code>{c.path}</code>
                          {" · "}
                          <code>{c.suggestedAlias}</code>
                        </div>
                        <div className="claude-env-tags">
                          <span className={c.hasSettings ? "on" : "off"}>settings</span>
                          <span className={c.hasSkills ? "on" : "off"}>skills</span>
                          <span className={c.hasAgents ? "on" : "off"}>agents</span>
                        </div>
                        <label className="ui-check claude-env-scan-alias">
                          <input
                            type="checkbox"
                            className="ui-check-input"
                            checked={aliasChecked}
                            onChange={() => {
                              setAliasPaths((prev) => {
                                const next = new Set(prev);
                                if (next.has(c.path)) next.delete(c.path);
                                else next.add(c.path);
                                return next;
                              });
                            }}
                            disabled={busy || !checked}
                          />
                          <CheckGlyph />
                          <span className="ui-check-label">
                            导入后写入 shell 别名 <code>{c.suggestedAlias}</code>
                          </span>
                        </label>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
          <div className="modal-footer">
            <button
              className="btn btn-secondary"
              onClick={() => setShowScan(false)}
              disabled={busy}
            >
              取消
            </button>
            <button
              className="btn btn-primary"
              onClick={() => void handleImportSelected()}
              disabled={busy || candidates.length === 0 || selectedPaths.size === 0}
            >
              {busy ? "导入中…" : `导入所选（${selectedPaths.size}）`}
            </button>
          </div>
        </div>
      </div>

      {/* ===== Delete Modal ===== */}
      <div className={`modal-overlay ${deleteTarget ? "visible" : ""}`} {...deleteDismiss}>
        <div className="modal" style={{ width: 400 }}>
          <div className="modal-header">
            <h2 className="modal-title">确认删除</h2>
            <button
              className="modal-close"
              onClick={() => !busy && setDeleteTarget(null)}
              disabled={busy}
            >
              <IconClose />
            </button>
          </div>
          <div className="confirm-body">
            <div className="confirm-text">
              确定从列表移除{deleteTarget ? `「${deleteTarget.name}」` : "此环境"}吗？
            </div>
            <div className="confirm-subtext">
              默认仅取消登记，不会删除磁盘文件。勾选下方选项才会删除配置目录。
            </div>
            {deleteTarget?.aliasInstalled && (
              <div className="confirm-subtext">
                该环境的 shell 别名 <code>{deleteTarget.aliasName}</code> 也将从{" "}
                <code>shell 配置文件</code> 一并移除。
              </div>
            )}
            <label className="ui-check">
              <input
                type="checkbox"
                className="ui-check-input"
                checked={deleteFiles}
                onChange={(e) => setDeleteFiles(e.target.checked)}
                disabled={busy}
              />
              <CheckGlyph />
              <span className="ui-check-label">
                同时删除磁盘目录 <code>{deleteTarget ? deleteTarget.configDir : ""}</code>
              </span>
            </label>
          </div>
          <div className="modal-footer">
            <button
              className="btn btn-secondary"
              onClick={() => setDeleteTarget(null)}
              disabled={busy}
            >
              取消
            </button>
            <button className="btn btn-danger" onClick={() => void handleDelete()} disabled={busy}>
              {busy ? "删除中…" : "删除"}
            </button>
          </div>
        </div>
      </div>

      {/* ===== Shell preview Modal ===== */}
      <div
        className={`modal-overlay ${showShellPreview ? "visible" : ""}`}
        {...shellPreviewDismiss}
      >
        <div className="modal modal-lg">
          <div className="modal-header">
            <h2 className="modal-title">Shell 别名</h2>
            <button className="modal-close" onClick={() => setShowShellPreview(false)}>
              <IconClose />
            </button>
          </div>
          <div className="modal-body">
            <div className="claude-env-form-hint">
              已写入 <code>{shell ? shell.shellConfigPath || shell.zshrcPath : "shell 配置"}</code>{" "}
              的 Octopus 标记块。请在终端执行{" "}
              <code>
                source {shell ? shell.shellConfigPath || shell.zshrcPath : "对应 rc 文件"}
              </code>{" "}
              或新开终端后生效。
            </div>
            <pre className="claude-env-preview">{shell?.preview || "（无别名内容）"}</pre>
          </div>
          <div className="modal-footer">
            <button className="btn btn-secondary" onClick={() => void copyPreview()}>
              复制
            </button>
            <button className="btn btn-primary" onClick={() => setShowShellPreview(false)}>
              知道了
            </button>
          </div>
        </div>
      </div>

      {/* ===== 目录迁移确认 Modal ===== */}
      <div
        className={`modal-overlay ${showMigrateConfirm ? "visible" : ""}`}
        {...migrateConfirmDismiss}
      >
        <div className="modal" style={{ width: 440 }}>
          <div className="modal-header">
            <h2 className="modal-title">确认迁移目录</h2>
            <button
              className="modal-close"
              onClick={() => !busy && setShowMigrateConfirm(false)}
              disabled={busy}
            >
              <IconClose />
            </button>
          </div>
          <div className="confirm-body">
            <div className="confirm-text">将迁移整个 Claude 环境目录：</div>
            <div className="confirm-subtext">
              <code>{editOriginalConfigDirRef.current}</code>
              {" → "}
              <code>{editConfigDir.trim()}</code>
            </div>
            <div className="confirm-subtext">
              目标目录必须不存在或为空；迁移成功后 shell
              别名会自动指向新路径。建议先关闭正在使用该环境的 Claude Code 进程。
            </div>
          </div>
          <div className="modal-footer">
            <button
              className="btn btn-secondary"
              onClick={() => setShowMigrateConfirm(false)}
              disabled={busy}
            >
              取消
            </button>
            <button className="btn btn-primary" onClick={() => void handleEdit()} disabled={busy}>
              {busy ? "迁移中…" : "确认迁移"}
            </button>
          </div>
        </div>
      </div>
    </>
  );
}
