import React, { useEffect, useState } from "react";
import { Save, ShieldAlert } from "lucide-react";
import { ShortcutRecorder } from "../../components/ShortcutRecorder";
import { formatError } from "../../shared/hooks";
import { ipc } from "../../shared/ipc";
import { LANGUAGE_OPTIONS, validateHotkeyString } from "../../shared/presets";
import type {
  BehaviorConfigDto,
  LanguageCode,
  ProxyMode,
  SettingsSnapshotDto,
  ShortcutsConfigDto,
  SnipBehavior,
} from "../../shared/types";

interface ShortcutsViewProps {
  settings: SettingsSnapshotDto;
  onSettingsUpdated: (next: SettingsSnapshotDto) => void;
  showToast: (msg: string, tone?: "info" | "ok" | "err") => void;
}

export const ShortcutsView: React.FC<ShortcutsViewProps> = ({
  settings,
  onSettingsUpdated,
  showToast,
}) => {
  const [shortcuts, setShortcuts] = useState<ShortcutsConfigDto>(settings.shortcuts);
  const [behavior, setBehavior] = useState<BehaviorConfigDto>(settings.behavior);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setShortcuts(settings.shortcuts);
    setBehavior(settings.behavior);
  }, [settings.shortcuts, settings.behavior]);

  const handleSave = async () => {
    if (
      !validateHotkeyString(shortcuts.snipHotkey) ||
      !validateHotkeyString(shortcuts.workbenchHotkey) ||
      !validateHotkeyString(shortcuts.clipboardHotkey)
    ) {
      showToast("快捷键格式无效，请使用修饰键 + 字母/数字/F 键", "err");
      return;
    }
    if (behavior.proxyMode === "manual" && !behavior.manualProxyUrl.trim()) {
      showToast("手动代理模式下请填写代理地址（如 http://127.0.0.1:7890）", "err");
      return;
    }

    setSaving(true);
    try {
      const next = await ipc.patchSettings({
        expectedRevision: settings.revision,
        shortcuts,
        behavior,
      });
      onSettingsUpdated(next);
      showToast("快捷键、交互行为与代理设置已生效", "ok");
    } catch (err) {
      showToast(`保存失败：${formatError(err)}`, "err");
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="studio-container">
      {/* 快捷键与触发机制 */}
      <section className="panel">
        <div className="panel-head">
          <div>
            <h2 className="panel-title">快捷键与触发方式</h2>
            <p className="panel-subtitle">
              独立追踪左右修饰键防粘连，支持字母、数字、F1~F12 与 Space 组合录制。
            </p>
          </div>
          <button
            type="button"
            className="btn primary sm"
            disabled={saving}
            onClick={() => void handleSave()}
          >
            <Save size={13} />
            <span>{saving ? "保存中…" : "保存全部变更"}</span>
          </button>
        </div>

        <div className="panel-body">
          <div className="setting-row">
            <div className="setting-row-info">
              <div className="setting-row-title">三连 Ctrl+C 划词翻译</div>
              <div className="setting-row-desc">
                被动监听系统复制手势，完全不拦截常规复制操作，要求完整按放防长按误触。
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={shortcuts.tripleCopyEnabled}
              className="switch"
              onClick={() =>
                setShortcuts((s) => ({ ...s, tripleCopyEnabled: !s.tripleCopyEnabled }))
              }
            />
          </div>

          {shortcuts.tripleCopyEnabled && (
            <>
              <div className="setting-row">
                <div className="setting-row-info">
                  <div className="setting-row-title">三连击判定时间窗（毫秒）</div>
                  <div className="setting-row-desc">
                    相邻两次 Ctrl+C 的最大允许间隔，推荐 500–700 ms。
                  </div>
                </div>
                <input
                  type="number"
                  min={250}
                  max={1500}
                  step={50}
                  className="input tabular"
                  style={{ width: 110 }}
                  value={shortcuts.tripleCopyWindowMs}
                  onChange={(e) => {
                    const n = Number(e.target.value);
                    setShortcuts((s) => ({
                      ...s,
                      tripleCopyWindowMs: Number.isFinite(n) ? n : 600,
                    }));
                  }}
                />
              </div>

              <div className="setting-row">
                <div className="setting-row-info">
                  <div className="setting-row-title">受限窗口剪贴板序号兜底（Steam 等）</div>
                  <div className="setting-row-desc">
                    部分游戏/特殊客户端会屏蔽低级键盘钩子。开启后通过剪贴板连续三次相同内容变更兜底触发，自动排除本应用写入防止循环。
                  </div>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-checked={shortcuts.clipboardFallbackEnabled}
                  className="switch"
                  onClick={() =>
                    setShortcuts((s) => ({
                      ...s,
                      clipboardFallbackEnabled: !s.clipboardFallbackEnabled,
                    }))
                  }
                />
              </div>
            </>
          )}

          <div className="setting-row">
            <div className="setting-row-info">
              <div className="setting-row-title">冻结帧截屏翻译快捷键</div>
              <div className="setting-row-desc">
                按下瞬间冻结当前屏幕画面，悬停菜单与视频帧保持静止，松手裁切识译。
              </div>
            </div>
            <ShortcutRecorder
              value={shortcuts.snipHotkey}
              onChange={(next) => setShortcuts((s) => ({ ...s, snipHotkey: next }))}
            />
          </div>

          <div className="setting-row">
            <div className="setting-row-info">
              <div className="setting-row-title">唤起主工作台快捷键</div>
              <div className="setting-row-desc">
                随时呼出可自由输入、拖图与查历史的独立翻译工作台。
              </div>
            </div>
            <ShortcutRecorder
              value={shortcuts.workbenchHotkey}
              onChange={(next) => setShortcuts((s) => ({ ...s, workbenchHotkey: next }))}
            />
          </div>

          <div className="setting-row">
            <div className="setting-row-info">
              <div className="setting-row-title">直接翻译当前剪贴板快捷键</div>
              <div className="setting-row-desc">
                按一次即读取系统剪贴板文本并在鼠标旁弹出翻译（可选）。
              </div>
            </div>
            <ShortcutRecorder
              value={shortcuts.clipboardHotkey}
              onChange={(next) => setShortcuts((s) => ({ ...s, clipboardHotkey: next }))}
            />
          </div>
        </div>
      </section>

      {/* 交互行为与隐私 */}
      <section className="panel">
        <div className="panel-head">
          <div>
            <h2 className="panel-title">窗口行为、默认路由与隐私</h2>
            <p className="panel-subtitle">
              控制悬浮窗失焦策略、截屏确认模式、开机自启与无痕留痕边界。
            </p>
          </div>
        </div>

        <div className="panel-body">
          <div className="setting-row">
            <div className="setting-row-info">
              <div className="setting-row-title">默认目标语言</div>
              <div className="setting-row-desc">
                所有通道（微软机翻与 AI）共享同一目标语种，弹窗内可随时临时覆盖。
              </div>
            </div>
            <select
              className="select"
              style={{ width: 200 }}
              value={behavior.defaultTargetLang}
              onChange={(e) =>
                setBehavior((b) => ({ ...b, defaultTargetLang: e.target.value as LanguageCode }))
              }
            >
              {LANGUAGE_OPTIONS.map((lang) => (
                <option key={lang.code} value={lang.code}>
                  {lang.label}
                </option>
              ))}
            </select>
          </div>

          <div className="setting-row">
            <div className="setting-row-info">
              <div className="setting-row-title">截屏框选完成后的动作</div>
              <div className="setting-row-desc">
                确认动作条可微调选区并自选翻译/OCR/复制原图；极速模式松手立即开始翻译。
              </div>
            </div>
            <div className="segmented">
              {(
                [
                  { value: "confirm", label: "微调与动作条" },
                  { value: "instant", label: "松手立即翻译" },
                ] as Array<{ value: SnipBehavior; label: string }>
              ).map((opt) => (
                <button
                  key={opt.value}
                  type="button"
                  className={`segmented-item ${behavior.snipBehavior === opt.value ? "active" : ""}`}
                  onClick={() => setBehavior((b) => ({ ...b, snipBehavior: opt.value }))}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          </div>

          <div className="setting-row">
            <div className="setting-row-info">
              <div className="setting-row-title">未固定时点击外部自动收起悬浮窗</div>
              <div className="setting-row-desc">
                收起时自动取消该窗口未完成的流式生成，避免后台继续消耗额度；点亮顶栏图钉即可常驻阅读。
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={behavior.popupAutoHide}
              className="switch"
              onClick={() => setBehavior((b) => ({ ...b, popupAutoHide: !b.popupAutoHide }))}
            />
          </div>

          <div className="setting-row">
            <div className="setting-row-info">
              <div className="setting-row-title">AI 翻译完成后自动复制译文</div>
              <div className="setting-row-desc">
                适合批量查词与跨软件粘贴工作流，自动避开触发循环。
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={behavior.autoCopyAiResult}
              className="switch"
              onClick={() => setBehavior((b) => ({ ...b, autoCopyAiResult: !b.autoCopyAiResult }))}
            />
          </div>

          <div className="setting-row">
            <div className="setting-row-info">
              <div className="setting-row-title">开机自动启动</div>
              <div className="setting-row-desc">登录 Windows 后静默常驻系统托盘，随时待命。</div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={behavior.autostart}
              className="switch"
              onClick={() => setBehavior((b) => ({ ...b, autostart: !b.autostart }))}
            />
          </div>

          <div className="setting-row">
            <div className="setting-row-info">
              <div className="setting-row-title">无痕模式（本地零留痕）</div>
              <div className="setting-row-desc">
                开启后不写入本地历史、不建全文索引、不写翻译缓存，保护敏感文档阅读隐私。
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={behavior.incognito}
              className="switch"
              onClick={() => setBehavior((b) => ({ ...b, incognito: !b.incognito }))}
            />
          </div>

          <div className="setting-row">
            <div className="setting-row-info">
              <div className="setting-row-title">非收藏历史保留天数（0 为永久）</div>
              <div className="setting-row-desc">启动时自动清理超过保留期限的非收藏历史与缓存。</div>
            </div>
            <input
              type="number"
              min={0}
              max={3650}
              className="input tabular"
              style={{ width: 110 }}
              value={behavior.historyRetentionDays}
              onChange={(e) => {
                const n = Number(e.target.value);
                setBehavior((b) => ({
                  ...b,
                  historyRetentionDays: Number.isFinite(n) && n >= 0 ? Math.floor(n) : 90,
                }));
              }}
            />
          </div>
        </div>
      </section>

      {/* 网络代理 */}
      <section className="panel">
        <div className="panel-head">
          <div>
            <h2 className="panel-title">网络代理策略</h2>
            <p className="panel-subtitle">
              本机回环地址（127.0.0.1 / localhost）默认直连，不受外部代理影响。
            </p>
          </div>
        </div>

        <div className="panel-body">
          <div className="setting-row">
            <div className="setting-row-info">
              <div className="setting-row-title">代理模式</div>
              <div className="setting-row-desc">支持 HTTP / HTTPS / SOCKS5 代理，保存后自动重建连接池。</div>
            </div>
            <div className="segmented">
              {(
                [
                  { value: "system", label: "跟随系统" },
                  { value: "direct", label: "直连" },
                  { value: "manual", label: "手动指定" },
                ] as Array<{ value: ProxyMode; label: string }>
              ).map((opt) => (
                <button
                  key={opt.value}
                  type="button"
                  className={`segmented-item ${behavior.proxyMode === opt.value ? "active" : ""}`}
                  onClick={() => setBehavior((b) => ({ ...b, proxyMode: opt.value }))}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          </div>

          {behavior.proxyMode === "manual" && (
            <div>
              <label className="field-label" htmlFor="manual-proxy">
                代理服务器地址
              </label>
              <input
                id="manual-proxy"
                className="input mono"
                value={behavior.manualProxyUrl}
                onChange={(e) => setBehavior((b) => ({ ...b, manualProxyUrl: e.target.value }))}
                placeholder="http://127.0.0.1:7890 或 socks5://127.0.0.1:1080"
              />
            </div>
          )}

          {settings.configHealth === "corrupted" && (
            <div className="banner err">
              <ShieldAlert size={15} style={{ flexShrink: 0, marginTop: 2 }} />
              <span>
                检测到原配置文件损坏，当前云端自动通道已安全暂停。请核对服务商与隐私设置后点击上方“保存全部变更”恢复正常运行。
              </span>
            </div>
          )}
        </div>
      </section>
    </div>
  );
};
