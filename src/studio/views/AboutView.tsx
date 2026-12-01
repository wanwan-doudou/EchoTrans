import React, { useCallback, useEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import {
  Download,
  ExternalLink,
  RefreshCw,
  ShieldCheck,
  Upload,
} from "lucide-react";
import { applyDocumentAppearance, formatError } from "../../shared/hooks";
import { ipc, isTauriRuntime } from "../../shared/ipc";
import { formatRelativeTime } from "../../shared/presets";
import type {
  DiagnosticsDto,
  FontScale,
  SettingsSnapshotDto,
  ThemeMode,
} from "../../shared/types";

interface AboutViewProps {
  settings: SettingsSnapshotDto;
  onSettingsUpdated: (next: SettingsSnapshotDto) => void;
  showToast: (msg: string, tone?: "info" | "ok" | "err") => void;
}

const OFFICIAL_RELEASES_URL = "https://github.com/wanwan-doudou/EchoTrans/releases";

function formatConfigHealthLabel(status: DiagnosticsDto["configHealth"]): string {
  switch (status) {
    case "fresh_install":
      return "首次初始化";
    case "loaded":
      return "正常加载";
    case "recovered_from_backup":
      return "已从备份恢复";
    case "corrupted":
      return "主备均损坏（云端已暂停）";
    case "unsupported_future_version":
      return "版本高于当前客户端";
  }
}

function formatProxyLabel(mode: DiagnosticsDto["proxyMode"]): string {
  switch (mode) {
    case "system":
      return "跟随系统";
    case "direct":
      return "直连";
    case "manual":
      return "手动指定";
  }
}

export const AboutView: React.FC<AboutViewProps> = ({
  settings,
  onSettingsUpdated,
  showToast,
}) => {
  const [appVersion, setAppVersion] = useState("未知");
  const [diagnostics, setDiagnostics] = useState<DiagnosticsDto | null>(null);
  const [diagLoading, setDiagLoading] = useState(true);
  const [updateMsg, setUpdateMsg] = useState<{ kind: "info" | "ok" | "err"; text: string } | null>(
    null,
  );
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [availableVersion, setAvailableVersion] = useState<string | null>(null);
  const pendingUpdateRef = useRef<Update | null>(null);
  const mountedRef = useRef(true);
  const checkEpochRef = useRef(0);
  const importInputRef = useRef<HTMLInputElement | null>(null);

  const disposePendingUpdate = useCallback(async () => {
    const current = pendingUpdateRef.current;
    pendingUpdateRef.current = null;
    if (current) {
      await current.close().catch(() => undefined);
    }
  }, []);

  const loadDiagnostics = useCallback(async () => {
    setDiagLoading(true);
    try {
      const diag = await ipc.getDiagnostics();
      if (!mountedRef.current) return;
      setDiagnostics(diag);
      setAppVersion(diag.appVersion || "未知");
    } catch (err) {
      if (mountedRef.current) {
        showToast(`读取诊断信息失败：${formatError(err)}`, "err");
      }
    } finally {
      if (mountedRef.current) {
        setDiagLoading(false);
      }
    }
  }, [showToast]);

  useEffect(() => {
    mountedRef.current = true;
    void loadDiagnostics();
    return () => {
      mountedRef.current = false;
      checkEpochRef.current += 1;
      void disposePendingUpdate();
    };
  }, [loadDiagnostics, disposePendingUpdate]);

  const updateAppearance = async (patch: { theme?: ThemeMode; fontScale?: FontScale }) => {
    const nextBehavior = {
      ...settings.behavior,
      ...patch,
    };
    applyDocumentAppearance(nextBehavior.theme, nextBehavior.fontScale);
    try {
      const next = await ipc.patchSettings({
        expectedRevision: settings.revision,
        behavior: nextBehavior,
      });
      onSettingsUpdated(next);
      showToast("外观偏好已即时同步到全部窗口", "ok");
    } catch (err) {
      showToast(`保存外观失败：${formatError(err)}`, "err");
    }
  };

  const handleExportConfig = async () => {
    try {
      const json = await ipc.exportConfigJson();
      const blob = new Blob([json], { type: "application/json;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = "echotrans-config-redacted.json";
      a.click();
      URL.revokeObjectURL(url);
      showToast("已导出脱敏配置（不含任何 API Key）", "ok");
    } catch (err) {
      showToast(`导出配置失败：${formatError(err)}`, "err");
    }
  };

  const handleImportConfig = async (file: File) => {
    try {
      const rawJson = await file.text();
      const next = await ipc.importConfigJson(rawJson);
      onSettingsUpdated(next);
      applyDocumentAppearance(next.behavior.theme, next.behavior.fontScale);
      showToast("配置导入成功，本地加密密钥已自动保留", "ok");
      void loadDiagnostics();
    } catch (err) {
      showToast(`导入配置失败：${formatError(err)}`, "err");
    }
  };

  const handleCheckUpdate = async () => {
    if (!isTauriRuntime()) {
      setUpdateMsg({
        kind: "ok",
        text: `浏览器预览模式：当前版本 v${appVersion}，请在桌面客户端中执行签名在线更新。`,
      });
      return;
    }

    const epoch = ++checkEpochRef.current;
    setCheckingUpdate(true);
    setAvailableVersion(null);
    await disposePendingUpdate();
    setUpdateMsg({ kind: "info", text: "正在检查 GitHub Release 签名更新清单…" });

    try {
      const found = await check({ timeout: 20_000 });
      // 若页面已卸载或发起了更新代次的检查，立即释放迟到的 Update 句柄防泄漏
      if (!mountedRef.current || checkEpochRef.current !== epoch) {
        if (found) {
          await found.close().catch(() => undefined);
        }
        return;
      }
      if (found) {
        pendingUpdateRef.current = found;
        setAvailableVersion(found.version);
        const notes = found.body ? `\n${found.body}` : "";
        setUpdateMsg({ kind: "ok", text: `发现新版本 v${found.version}${notes}` });
      } else {
        setUpdateMsg({ kind: "ok", text: `当前已是最新版本 v${appVersion}` });
      }
    } catch (err) {
      if (mountedRef.current && checkEpochRef.current === epoch) {
        setUpdateMsg({ kind: "err", text: `检查更新失败：${formatError(err)}` });
      }
    } finally {
      if (mountedRef.current && checkEpochRef.current === epoch) {
        setCheckingUpdate(false);
      }
    }
  };

  const handleInstallUpdate = async () => {
    const candidate = pendingUpdateRef.current;
    if (!candidate) return;
    setInstallingUpdate(true);
    let downloaded = 0;
    let total = 0;

    try {
      await candidate.downloadAndInstall(
        (event) => {
          if (event.event === "Started") {
            downloaded = 0;
            total = event.data.contentLength ?? 0;
            setUpdateMsg({ kind: "info", text: `开始下载 v${candidate.version}…` });
          } else if (event.event === "Progress") {
            downloaded += event.data.chunkLength;
            const pct = total ? Math.round((downloaded / total) * 100) : 0;
            setUpdateMsg({ kind: "info", text: `正在下载并校验签名… ${pct}%` });
          } else if (event.event === "Finished") {
            setUpdateMsg({ kind: "ok", text: "签名校验通过，正在安装并准备重启…" });
          }
        },
        { timeout: 180_000 },
      );
      await disposePendingUpdate();
      await relaunch();
    } catch (err) {
      setUpdateMsg({
        kind: "err",
        text: `安装失败：${formatError(err)}\n可重试或通过官方 Release 页面手动下载。`,
      });
    } finally {
      setInstallingUpdate(false);
    }
  };

  const handleOpenOfficialReleases = async () => {
    const url = availableVersion
      ? `${OFFICIAL_RELEASES_URL}/tag/v${encodeURIComponent(availableVersion)}`
      : OFFICIAL_RELEASES_URL;
    if (isTauriRuntime()) {
      await openUrl(url).catch((err) => showToast(`打开浏览器失败：${formatError(err)}`, "err"));
    } else {
      window.open(url, "_blank", "noopener");
    }
  };

  return (
    <div className="studio-container">
      {/* 外观与阅读字号 */}
      <section className="panel">
        <div className="panel-head">
          <div>
            <h2 className="panel-title">外观与阅读舒适度</h2>
            <p className="panel-subtitle">
              Daylight Folio 暖瓷亮色与 Obsidian Ink 玄墨暗色，实时作用于悬浮窗与主工作台。
            </p>
          </div>
        </div>

        <div className="panel-body">
          <div className="setting-row">
            <div className="setting-row-info">
              <div className="setting-row-title">界面配色主题</div>
              <div className="setting-row-desc">切换立即生效并写入配置，无需先填 API Key。</div>
            </div>
            <div className="segmented">
              {(
                [
                  { value: "system", label: "跟随系统" },
                  { value: "light", label: "暖瓷亮色" },
                  { value: "dark", label: "玄墨暗色" },
                ] as Array<{ value: ThemeMode; label: string }>
              ).map((opt) => (
                <button
                  key={opt.value}
                  type="button"
                  className={`segmented-item ${settings.behavior.theme === opt.value ? "active" : ""}`}
                  onClick={() => void updateAppearance({ theme: opt.value })}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          </div>

          <div className="setting-row">
            <div className="setting-row-info">
              <div className="setting-row-title">译文阅读字号</div>
              <div className="setting-row-desc">调整机翻与 AI 正文区域的阅读字体比例。</div>
            </div>
            <div className="segmented">
              {(
                [
                  { value: "sm", label: "紧凑" },
                  { value: "md", label: "标准" },
                  { value: "lg", label: "舒朗" },
                ] as Array<{ value: FontScale; label: string }>
              ).map((opt) => (
                <button
                  key={opt.value}
                  type="button"
                  className={`segmented-item ${settings.behavior.fontScale === opt.value ? "active" : ""}`}
                  onClick={() => void updateAppearance({ fontScale: opt.value })}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          </div>
        </div>
      </section>

      {/* 配置迁移与备份 */}
      <section className="panel">
        <div className="panel-head">
          <div>
            <h2 className="panel-title">配置备份与迁移</h2>
            <p className="panel-subtitle">
              导出文件自动剔除所有密钥凭据，可安全跨设备同步服务商结构、场景提示词与快捷键。
            </p>
          </div>
          <div className="inline-row">
            <input
              ref={importInputRef}
              type="file"
              accept="application/json,.json"
              hidden
              onChange={(e) => {
                const file = e.target.files?.[0];
                if (file) void handleImportConfig(file);
                e.target.value = "";
              }}
            />
            <button type="button" className="btn sm" onClick={() => void handleExportConfig()}>
              <Download size={12} />
              <span>导出脱敏配置</span>
            </button>
            <button
              type="button"
              className="btn sm"
              onClick={() => importInputRef.current?.click()}
            >
              <Upload size={12} />
              <span>导入配置</span>
            </button>
          </div>
        </div>
      </section>

      {/* 系统运行诊断 */}
      <section className="panel">
        <div className="panel-head">
          <div>
            <h2 className="panel-title">运行状态与脱敏诊断</h2>
            <p className="panel-subtitle">
              仅记录请求 ID、状态码与耗时，绝不记录翻译原文、译文或密钥。
            </p>
          </div>
          <button
            type="button"
            className="btn sm ghost"
            disabled={diagLoading}
            onClick={() => void loadDiagnostics()}
          >
            <RefreshCw size={12} />
            <span>刷新诊断</span>
          </button>
        </div>

        <div className="panel-body">
          {diagnostics && (
            <>
              <div className="diag-grid">
                <div className="diag-cell">
                  <div className="diag-label">键盘监听钩子</div>
                  <div className="diag-value">
                    {diagnostics.hotkeyListenerRunning ? "运行正常" : "监听异常"}
                  </div>
                </div>
                <div className="diag-cell">
                  <div className="diag-label">凭据保护后端</div>
                  <div className="diag-value mono">{diagnostics.secretStoreBackend}</div>
                </div>
                <div className="diag-cell">
                  <div className="diag-label">配置状态</div>
                  <div className="diag-value">{formatConfigHealthLabel(diagnostics.configHealth)}</div>
                </div>
                <div className="diag-cell">
                  <div className="diag-label">本地历史 / 缓存</div>
                  <div className="diag-value tabular">
                    {diagnostics.historyCount} 条 / {diagnostics.cacheCount} 缓存
                  </div>
                </div>
                <div className="diag-cell">
                  <div className="diag-label">代理模式</div>
                  <div className="diag-value">{formatProxyLabel(diagnostics.proxyMode)}</div>
                </div>
                <div className="diag-cell">
                  <div className="diag-label">开机自启（OS 实际）</div>
                  <div className="diag-value">{diagnostics.autostartEnabled ? "已启用" : "未启用"}</div>
                </div>
              </div>

              {diagnostics.hotkeyError && (
                <div className="banner err">
                  <span>键盘钩子异常：{diagnostics.hotkeyError}</span>
                </div>
              )}

              <div>
                <div className="field-label">配置路径</div>
                <div className="mono" style={{ fontSize: 12, color: "var(--ink-secondary)" }}>
                  {diagnostics.configPath}
                </div>
              </div>

              <div>
                <div className="field-label">最近运行事件（已脱敏）</div>
                <div className="log-list">
                  {diagnostics.recentLogs.length === 0 ? (
                    <div className="log-line">暂无事件记录</div>
                  ) : (
                    diagnostics.recentLogs.map((log, i) => (
                      <div className={`log-line ${log.level}`} key={i}>
                        <span className="tabular">[{formatRelativeTime(log.timestampMs)}]</span>
                        <span>[{log.target}]</span>
                        <span>{log.message}</span>
                      </div>
                    ))
                  )}
                </div>
              </div>
            </>
          )}
        </div>
      </section>

      {/* 关于与签名更新 */}
      <section className="panel">
        <div className="panel-head">
          <div>
            <h2 className="panel-title">关于 EchoTrans</h2>
            <p className="panel-subtitle">
              EchoTrans v{appVersion} · 本地优先 · 无中间服务器 · 签名在线更新
            </p>
          </div>
          <div className="inline-row">
            <button
              type="button"
              className="btn sm"
              disabled={checkingUpdate || installingUpdate}
              onClick={() => void handleCheckUpdate()}
            >
              <ShieldCheck size={13} />
              <span>{checkingUpdate ? "检查中…" : "检查更新"}</span>
            </button>
            <button
              type="button"
              className="btn sm ghost"
              onClick={() => void handleOpenOfficialReleases()}
            >
              <ExternalLink size={12} />
              <span>官方发布页</span>
            </button>
          </div>
        </div>

        {updateMsg && (
          <div className="panel-body">
            <div className={`banner ${updateMsg.kind === "info" ? "" : updateMsg.kind}`}>
              <div style={{ whiteSpace: "pre-wrap", flex: 1 }}>{updateMsg.text}</div>
            </div>
            {availableVersion && (
              <div className="inline-row">
                <button
                  type="button"
                  className="btn primary sm"
                  disabled={installingUpdate}
                  onClick={() => void handleInstallUpdate()}
                >
                  <Download size={12} />
                  <span>{installingUpdate ? "下载安装中…" : `立即升级至 v${availableVersion}`}</span>
                </button>
              </div>
            )}
          </div>
        )}
      </section>
    </div>
  );
};
