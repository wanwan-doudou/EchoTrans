import React, { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  AlertTriangle,
  BookMarked,
  Cpu,
  EyeOff,
  Keyboard,
  Languages,
  SlidersHorizontal,
  Sparkles,
} from "lucide-react";
import { BrandMark } from "../components/BrandMark";
import { ToastHost } from "../components/ToastHost";
import { applyDocumentAppearance, formatError, useToast } from "../shared/hooks";
import { ipc, isTauriRuntime, reduceSessionEvent, type SessionState } from "../shared/ipc";
import { DEFAULT_SCENARIOS } from "../shared/presets";
import type {
  HistoryItemDto,
  SettingsSnapshotDto,
  StudioTab,
  UiPreferencesDto,
} from "../shared/types";
import { AboutView } from "./views/AboutView";
import { HistoryView } from "./views/HistoryView";
import { ProvidersView } from "./views/ProvidersView";
import { ScenariosView } from "./views/ScenariosView";
import { ShortcutsView } from "./views/ShortcutsView";
import { WorkbenchView } from "./views/WorkbenchView";

const NAV_ITEMS: Array<{
  id: StudioTab;
  label: string;
  title: string;
  desc: string;
  icon: React.FC<{ size?: number }>;
}> = [
  {
    id: "workbench",
    label: "翻译工作台",
    title: "翻译工作台",
    desc: "自由输入、粘贴截图或跨语种双通道实时对照",
    icon: Languages,
  },
  {
    id: "history",
    label: "历史与生词本",
    title: "历史记录与生词本",
    desc: "本地 SQLite 全文检索、中英文短词匹配与 Markdown 导出",
    icon: BookMarked,
  },
  {
    id: "providers",
    label: "模型与服务商",
    title: "服务商与模型角色路由",
    desc: "多协议接入、文本与视觉分角色绑定、凭据系统级加密",
    icon: Cpu,
  },
  {
    id: "scenarios",
    label: "翻译场景",
    title: "翻译场景与提示词",
    desc: "定制翻译、词典详解、地道润色与代码解读行为",
    icon: Sparkles,
  },
  {
    id: "shortcuts",
    label: "快捷键与行为",
    title: "快捷键、隐私与网络代理",
    desc: "可视化组合键录制、弹窗收起策略、开机自启与无痕控制",
    icon: Keyboard,
  },
  {
    id: "about",
    label: "外观与诊断",
    title: "外观、运行诊断与更新",
    desc: "主题配色、字号、配置导入导出、脱敏诊断与在线更新",
    icon: SlidersHorizontal,
  },
];

const FALLBACK_PREFS: UiPreferencesDto = {
  theme: "light",
  fontScale: "md",
  enableMachine: true,
  incognito: false,
  popupAutoHide: false,
  snipBehavior: "confirm",
  defaultTargetLang: "auto",
  defaultScenarioId: "translate",
  scenarios: DEFAULT_SCENARIOS,
  activeTextModelLabel: "未配置",
  activeVisionModelLabel: "未配置",
  cloudPausedReason: null,
};

function initialTabFromUrl(): StudioTab {
  if (typeof window === "undefined") return "workbench";
  const param = new URLSearchParams(window.location.search).get("tab");
  if (NAV_ITEMS.some((item) => item.id === param)) {
    return param as StudioTab;
  }
  return "workbench";
}

export const StudioApp: React.FC = () => {
  const { toast, showToast } = useToast();
  const [tab, setTab] = useState<StudioTab>(initialTabFromUrl);
  const [settings, setSettings] = useState<SettingsSnapshotDto | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [draftInput, setDraftInput] = useState("");
  const [session, setSession] = useState<SessionState>({
    sessionId: "",
    lastSeq: 0,
    snapshot: null,
    preferences: FALLBACK_PREFS,
  });

  const refreshSettings = useCallback(async () => {
    try {
      const snap = await ipc.getSettingsSnapshot();
      setSettings(snap);
      setLoadError(null);
      applyDocumentAppearance(snap.behavior.theme, snap.behavior.fontScale);
      // 首次使用且尚未配置任何有效密钥时，主动引导至服务商配置页（若 URL 未显式指定 tab）
      const urlTab = new URLSearchParams(window.location.search).get("tab");
      if (
        !urlTab &&
        snap.configHealth === "fresh_install" &&
        !snap.providers.some((p) => p.hasSecret || p.protocol === "ollama")
      ) {
        setTab("providers");
      }
    } catch (err) {
      setLoadError(formatError(err));
    }
  }, []);

  useEffect(() => {
    void refreshSettings();

    let active = true;
    let dispose: (() => void) | undefined;
    let retryTimer: ReturnType<typeof setTimeout> | undefined;
    const retryDelays = [120, 300, 600];

    const connect = (attempt: number) => {
      void ipc
        .attachSession(
          (initial) => {
            if (!active) return;
            setSession({
              sessionId: initial.sessionId,
              lastSeq: initial.watermark,
              snapshot: initial.activeSnapshot,
              preferences: initial.preferences,
            });
          },
          (envelope) => {
            if (!active) return;
            setSession((prev) => reduceSessionEvent(prev, envelope));
            if (envelope.payload.type === "preferencesChanged") {
              const prefs = envelope.payload.preferences;
              applyDocumentAppearance(prefs.theme, prefs.fontScale);
              // 同步后端最新 settings 快照与 revision，防止托盘改动偏好后保存时发生 revision_conflict
              void refreshSettings();
            }
          },
        )
        .then((attached) => {
          if (!active) {
            attached.dispose();
            return;
          }
          dispose = attached.dispose;
        })
        .catch(() => {
          if (!active) return;
          if (attempt < retryDelays.length) {
            retryTimer = setTimeout(() => connect(attempt + 1), retryDelays[attempt]);
          }
        });
    };

    connect(0);

    let unlistenNav: (() => void) | undefined;
    if (isTauriRuntime()) {
      void listen<{ tab: string | null; sourceText: string | null }>(
        "studio-navigate",
        (event) => {
          const nextTab = event.payload?.tab;
          if (nextTab && NAV_ITEMS.some((n) => n.id === nextTab)) {
            setTab(nextTab as StudioTab);
          }
          if (event.payload?.sourceText) {
            setDraftInput(event.payload.sourceText);
          }
        },
      ).then((fn) => {
        if (!active) {
          fn();
          return;
        }
        unlistenNav = fn;
      });
    }

    return () => {
      active = false;
      clearTimeout(retryTimer);
      dispose?.();
      unlistenNav?.();
    };
  }, [refreshSettings]);

  const handleToggleIncognito = async () => {
    if (!settings) return;
    try {
      const next = await ipc.patchSettings({
        expectedRevision: settings.revision,
        behavior: {
          ...settings.behavior,
          incognito: !settings.behavior.incognito,
        },
      });
      setSettings(next);
      showToast(next.behavior.incognito ? "已开启无痕模式（停止写入历史与缓存）" : "已恢复正常历史记录");
    } catch (err) {
      showToast(`切换无痕模式失败：${formatError(err)}`, "err");
    }
  };

  const handleLoadHistoryIntoWorkbench = (item: HistoryItemDto) => {
    if (item.sourceKind === "snip") {
      setTab("workbench");
      showToast("图片历史不含原图，请在工作台重新截屏或拖入 PNG/JPEG 图片");
      return;
    }
    setDraftInput(item.sourceText);
    setTab("workbench");
    showToast("已载入工作台，按 Ctrl+Enter 可重译");
  };

  const activeNav = NAV_ITEMS.find((item) => item.id === tab) ?? NAV_ITEMS[0];

  return (
    <div className="studio-layout">
      <aside className="studio-sidebar" aria-label="主导航">
        <div className="sidebar-brand">
          <BrandMark size={26} />
          <div className="sidebar-brand-text">
            <div className="sidebar-brand-title">EchoTrans</div>
            <div className="sidebar-brand-sub">AI 语言工作台</div>
          </div>
        </div>

        <nav className="sidebar-nav">
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            return (
              <button
                key={item.id}
                type="button"
                className={`nav-item ${tab === item.id ? "active" : ""}`}
                onClick={() => setTab(item.id)}
                title={item.label}
              >
                <Icon size={16} />
                <span>{item.label}</span>
              </button>
            );
          })}
        </nav>

        <div className="sidebar-footer">
          <div className="sidebar-quick-row">
            <span className="inline-row sidebar-quick-label" style={{ gap: 6 }}>
              <EyeOff size={14} />
              <span>无痕模式</span>
            </span>
            <button
              type="button"
              role="switch"
              aria-label="切换无痕模式"
              aria-checked={settings?.behavior.incognito ?? false}
              className="switch"
              disabled={!settings}
              onClick={() => void handleToggleIncognito()}
            />
          </div>
        </div>
      </aside>

      <main className="studio-main">
        <header className="studio-topbar">
          <div>
            <h1 className="studio-view-title">{activeNav.title}</h1>
            <p className="studio-view-desc">{activeNav.desc}</p>
          </div>
          {settings && (
            <div className="inline-row">
              {settings.behavior.incognito && (
                <span className="badge warn">
                  <EyeOff size={11} />
                  无痕模式中
                </span>
              )}
              {settings.configHealth === "recovered_from_backup" && (
                <span className="badge warn">已从备份恢复配置</span>
              )}
            </div>
          )}
        </header>

        {loadError && (
          <div className="banner err" style={{ margin: "14px 24px 0" }}>
            <AlertTriangle size={16} style={{ flexShrink: 0, marginTop: 2 }} />
            <div>
              <div>加载配置失败：{loadError}</div>
              <button
                type="button"
                className="btn sm"
                style={{ marginTop: 8 }}
                onClick={() => void refreshSettings()}
              >
                重新加载
              </button>
            </div>
          </div>
        )}

        {tab === "workbench" ? (
          <WorkbenchView
            snapshot={session.snapshot}
            preferences={session.preferences}
            scenarios={settings?.scenarios ?? session.preferences.scenarios}
            draftInput={draftInput}
            onDraftInputChange={setDraftInput}
            onOpenTab={(nextTab) => setTab(nextTab)}
            onStarChange={(historyId, starred) => {
              setSession((prev) =>
                prev.snapshot && prev.snapshot.historyId === historyId
                  ? { ...prev, snapshot: { ...prev.snapshot, starred } }
                  : prev,
              );
            }}
            showToast={showToast}
          />
        ) : (
          <div className="studio-scroll">
            {tab === "history" && (
              <HistoryView
                onLoadIntoWorkbench={handleLoadHistoryIntoWorkbench}
                showToast={showToast}
              />
            )}
            {tab === "providers" && settings && (
              <ProvidersView
                settings={settings}
                onSettingsUpdated={setSettings}
                showToast={showToast}
              />
            )}
            {tab === "scenarios" && settings && (
              <ScenariosView
                settings={settings}
                onSettingsUpdated={setSettings}
                showToast={showToast}
              />
            )}
            {tab === "shortcuts" && settings && (
              <ShortcutsView
                settings={settings}
                onSettingsUpdated={setSettings}
                showToast={showToast}
              />
            )}
            {tab === "about" && settings && (
              <AboutView
                settings={settings}
                onSettingsUpdated={setSettings}
                showToast={showToast}
              />
            )}
          </div>
        )}
      </main>

      <ToastHost toast={toast} />
    </div>
  );
};
