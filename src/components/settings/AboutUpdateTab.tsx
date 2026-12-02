import { openUrl } from "@tauri-apps/plugin-opener";
import { Download, FolderOpen, RefreshCw, ShieldCheck, Sparkles } from "lucide-react";
import { api } from "../../api";
import {
  checkLatestRelease,
  formatBytesCompact,
  type ReleaseUpdateInfo,
  type UpdateProgressEvent,
} from "../../utils/updater";

interface Props {
  appVersion: string;
  checkingUpdate: boolean;
  setCheckingUpdate: (v: boolean) => void;
  installingUpdate: boolean;
  localUpdate: ReleaseUpdateInfo | null;
  setLocalUpdate: (v: ReleaseUpdateInfo | null) => void;
  updateProgress?: UpdateProgressEvent | null;
  updateError?: string | null;
  setMsg: (msg: string) => void;
  onUpdateChecked?: (info: ReleaseUpdateInfo) => void;
  onInstallUpdate?: (info: ReleaseUpdateInfo) => Promise<void>;
}

export function AboutUpdateTab({
  appVersion,
  checkingUpdate,
  setCheckingUpdate,
  installingUpdate,
  localUpdate,
  setLocalUpdate,
  updateProgress,
  updateError,
  setMsg,
  onUpdateChecked,
  onInstallUpdate,
}: Props) {
  return (
    <div className="grid h-full grid-cols-1 gap-3 md:grid-cols-2">
      {/* Left: Version & Update Control */}
      <div className="flex flex-col justify-between rounded-xl border border-slate-200 bg-white p-4 text-xs space-y-3">
        <div className="space-y-3">
          <div className="flex items-center justify-between">
            <div>
              <div className="text-sm font-semibold text-slate-900">ZSpace Kit</div>
              <div className="text-[11px] text-slate-400">
                极空间 + 飞牛 fnOS 双 NAS 桌面工作台
              </div>
            </div>
            <span className="rounded-lg bg-slate-100 px-2.5 py-1 font-mono text-xs font-semibold text-slate-700">
              v{appVersion}
            </span>
          </div>

          {localUpdate?.has_update ? (
            <div className="space-y-2 rounded-xl border border-blue-200 bg-blue-50 p-3 text-blue-800">
              <div className="flex items-center justify-between gap-2">
                <span className="inline-flex items-center gap-1 font-medium">
                  <Sparkles className="h-3.5 w-3.5 text-blue-600" />
                  发现新版 v{localUpdate.latest_version}
                  {(localUpdate.asset_size ?? 0) > 0 && (
                    <span className="text-[11px] font-normal text-blue-600">
                      （{formatBytesCompact(localUpdate.asset_size)}）
                    </span>
                  )}
                </span>
                <div className="flex items-center gap-1">
                  {localUpdate.auto_install_supported && onInstallUpdate && (
                    <button
                      type="button"
                      disabled={installingUpdate}
                      onClick={() => void onInstallUpdate(localUpdate)}
                      className="inline-flex items-center gap-1 rounded-lg bg-blue-600 px-2.5 py-1 text-[11px] font-medium text-white hover:bg-blue-700 disabled:opacity-60"
                    >
                      <Download className="h-3 w-3" />
                      {installingUpdate ? "更新中…" : "立即更新"}
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => void openUrl(localUpdate.release_url)}
                    className="rounded-lg border border-blue-200 bg-white px-2 py-1 text-[11px] text-blue-700 hover:bg-blue-100"
                  >
                    详情
                  </button>
                </div>
              </div>
              {updateProgress && installingUpdate && (
                <div className="space-y-1">
                  <div className="flex items-center justify-between gap-2 text-[11px] text-blue-700">
                    <span className="truncate">{updateProgress.message}</span>
                    <span className="shrink-0 tabular-nums font-medium">
                      {Math.round(updateProgress.percent)}%
                    </span>
                  </div>
                  <div className="h-1.5 overflow-hidden rounded-full bg-blue-200">
                    <div
                      className="h-full rounded-full bg-blue-600 transition-all duration-150"
                      style={{ width: `${Math.max(4, updateProgress.percent)}%` }}
                    />
                  </div>
                </div>
              )}
              {updateError && <div className="text-[11px] text-red-600">{updateError}</div>}
            </div>
          ) : (
            <div className="rounded-xl border border-slate-200 bg-slate-50/70 p-3 text-[11px] text-slate-600">
              {localUpdate
                ? `当前 v${appVersion} 已是最新版本。`
                : "点击下方「检查更新」获取 GitHub Release 最新安装包。"}
            </div>
          )}

          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={checkingUpdate || installingUpdate}
              onClick={async () => {
                setCheckingUpdate(true);
                setMsg("");
                try {
                  const info = await checkLatestRelease();
                  setLocalUpdate(info);
                  onUpdateChecked?.(info);
                  setMsg(
                    info.has_update
                      ? `发现新版本 v${info.latest_version}${
                          (info.asset_size ?? 0) > 0
                            ? `（${formatBytesCompact(info.asset_size)}）`
                            : ""
                        }`
                      : `当前 v${appVersion} 已是最新版本`
                  );
                } catch (e) {
                  setMsg(`检查更新失败：${String(e)}`);
                } finally {
                  setCheckingUpdate(false);
                }
              }}
              className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg bg-blue-600 px-3 py-1.5 font-medium text-white hover:bg-blue-700 disabled:opacity-50"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${checkingUpdate ? "animate-spin" : ""}`} />
              {checkingUpdate ? "检查中…" : "检查更新"}
            </button>
            <button
              type="button"
              onClick={async () => {
                try {
                  const dir = await api.openLogsDir();
                  setMsg(`已打开日志目录：${dir}`);
                } catch (e) {
                  setMsg(`打开日志目录失败：${String(e)}`);
                }
              }}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-300 bg-white px-3 py-1.5 text-slate-700 hover:bg-slate-100"
            >
              <FolderOpen className="h-3.5 w-3.5" />
              日志目录
            </button>
          </div>
        </div>

        <div className="border-t border-slate-100 pt-2 text-[11px] text-slate-400">
          安装包更新启用 SHA-256 校验 · 滚动日志已自动脱敏
        </div>
      </div>

      {/* Right: Architecture & Security Info */}
      <div className="flex flex-col justify-between rounded-xl border border-slate-200 bg-slate-50/70 p-4 text-xs space-y-3">
        <div className="space-y-2.5">
          <div className="flex items-center gap-1.5 font-semibold text-slate-800">
            <ShieldCheck className="h-4 w-4 text-emerald-600" />
            内置官方侧载与安全机制
          </div>
          <ul className="space-y-1.5 text-[11px] leading-relaxed text-slate-600">
            <li>• 极空间官方 CLI（`zspace-cli`）与飞牛官方 CLI（`fnos-cli`）双引擎独立授权、互不干扰。</li>
            <li>• 支持双机只读巡检护栏与本地 SQLite 跨 NAS 写操作审计日志。</li>
            <li>• 家庭 AI 收件箱严格限制内网地址（局域网 / Tailscale / localhost），文件元数据不出内网。</li>
            <li>• 所有应用配置保存在本地应用数据目录，卸载重装不影响 NAS 原始数据。</li>
          </ul>
        </div>

        <div className="border-t border-slate-200/80 pt-2 text-[11px] text-slate-400">
          开源仓库：github.com/garyhj/ZSpaceMemo
        </div>
      </div>
    </div>
  );
}
