import { AppWindow, Image as ImageIcon, Play, RefreshCw, ScrollText, Search, Square } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api } from "../../api";
import { confirmAction } from "../../components/ConfirmDialog";

interface Props {
  onToast: (msg: string) => void;
}

function extractRecords(val: Record<string, unknown> | null): Record<string, unknown>[] {
  if (!val) return [];
  if (Array.isArray(val)) return val as Record<string, unknown>[];
  for (const k of ["list", "apps", "items", "data", "rows", "logs", "photos", "folders"]) {
    const sub = val[k];
    if (Array.isArray(sub)) {
      return sub.filter((x): x is Record<string, unknown> => Boolean(x && typeof x === "object"));
    }
    if (sub && typeof sub === "object") {
      const o = sub as Record<string, unknown>;
      for (const k2 of ["list", "items", "rows", "apps", "logs", "photos"]) {
        if (Array.isArray(o[k2])) {
          return (o[k2] as unknown[]).filter(
            (x): x is Record<string, unknown> => Boolean(x && typeof x === "object")
          );
        }
      }
    }
  }
  return [];
}

export function FnosExtrasPanel({ onToast }: Props) {
  const [tab, setTab] = useState<"apps" | "photos" | "logs">("apps");
  const [loading, setLoading] = useState(false);

  const [apps, setApps] = useState<Record<string, unknown>[]>([]);
  const [actingApp, setActingApp] = useState<string | null>(null);

  const [photoQuery, setPhotoQuery] = useState("");
  const [photos, setPhotos] = useState<Record<string, unknown>[]>([]);

  const [logs, setLogs] = useState<Record<string, unknown>[]>([]);

  const loadApps = useCallback(async () => {
    setLoading(true);
    try {
      const res = await api.fnosAppList();
      setApps(extractRecords(res));
    } catch (e) {
      onToast(`加载飞牛应用中心失败：${String(e)}`);
    } finally {
      setLoading(false);
    }
  }, [onToast]);

  const loadLogs = useCallback(async () => {
    setLoading(true);
    try {
      const res = await api.fnosLoggerList(1, 50);
      setLogs(extractRecords(res));
    } catch (e) {
      onToast(`加载飞牛系统日志失败：${String(e)}`);
    } finally {
      setLoading(false);
    }
  }, [onToast]);

  const searchPhotos = useCallback(
    async (kw: string) => {
      setLoading(true);
      try {
        const res = await api.fnosPhotosSearch(kw, 30);
        setPhotos(extractRecords(res));
      } catch (e) {
        onToast(`查询飞牛相册失败：${String(e)}`);
      } finally {
        setLoading(false);
      }
    },
    [onToast]
  );

  useEffect(() => {
    if (tab === "apps") void loadApps();
    else if (tab === "logs") void loadLogs();
    else void searchPhotos(photoQuery);
  }, [tab]);

  async function handleAppAction(appName: string, action: "start" | "stop") {
    if (
      action === "stop" &&
      !(await confirmAction({
        title: "停止飞牛应用",
        message: `确定停止飞牛应用「${appName}」吗？（若开启飞牛只读保护将被自动拦截）`,
        confirmText: "停止",
        danger: true,
      }))
    ) {
      return;
    }
    setActingApp(appName);
    try {
      await api.fnosAppAction(action, appName);
      onToast(`已${action === "start" ? "启动" : "停止"}飞牛应用「${appName}」`);
      await loadApps();
    } catch (e) {
      onToast(`操作失败：${String(e)}`);
    } finally {
      setActingApp(null);
    }
  }

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-slate-200 bg-white px-4 py-3">
        <div className="flex items-center gap-2">
          <span className="text-sm font-semibold text-slate-900">飞牛 fnOS 特色模块</span>
          <div className="flex rounded-lg bg-slate-100 p-0.5 text-xs">
            {(
              [
                ["apps", "应用中心"],
                ["photos", "相册检索"],
                ["logs", "系统日志"],
              ] as const
            ).map(([k, lbl]) => (
              <button
                key={k}
                type="button"
                onClick={() => setTab(k)}
                className={`rounded-md px-2.5 py-1 ${
                  tab === k ? "bg-white font-medium text-indigo-600 shadow-2xs" : "text-slate-500"
                }`}
              >
                {lbl}
              </button>
            ))}
          </div>
        </div>

        <button
          type="button"
          onClick={() => {
            if (tab === "apps") void loadApps();
            else if (tab === "logs") void loadLogs();
            else void searchPhotos(photoQuery);
          }}
          className="inline-flex items-center gap-1 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-700"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
          刷新
        </button>
      </div>

      {tab === "apps" && (
        <div className="grid grid-cols-1 gap-2.5 lg:grid-cols-2">
          {apps.length === 0 ? (
            <div className="col-span-full flex h-44 flex-col items-center justify-center gap-2 rounded-2xl border border-slate-200 bg-white text-xs text-slate-400">
              <AppWindow className="h-8 w-8 text-slate-200" />
              <span>{loading ? "正在加载飞牛已安装应用…" : "暂无应用数据（请确认已在设置中完成飞牛授权）"}</span>
            </div>
          ) : (
            apps.map((app, i) => {
              const name = String(app.displayName ?? app.display_name ?? app.name ?? app.appName ?? `应用 #${i + 1}`);
              const appId = String(app.appName ?? app.app_name ?? app.name ?? name);
              const version = String(app.version ?? app.ver ?? "");
              const statusStr = String(app.status ?? app.state ?? "").toLowerCase();
              const running = statusStr === "running" || statusStr === "started" || statusStr === "1" || app.running === true;
              const busy = actingApp === appId;
              return (
                <div
                  key={`${appId}-${i}`}
                  className="flex items-center justify-between gap-3 rounded-xl border border-slate-200 bg-white px-4 py-3 text-xs"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="truncate font-semibold text-slate-900">{name}</span>
                      <span
                        className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                          running ? "bg-emerald-50 text-emerald-700" : "bg-slate-100 text-slate-500"
                        }`}
                      >
                        {running ? "运行中" : statusStr || "已停止"}
                      </span>
                    </div>
                    <div className="mt-0.5 font-mono text-[11px] text-slate-400">
                      {appId}
                      {version ? ` · v${version}` : ""}
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-1">
                    {running ? (
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => void handleAppAction(appId, "stop")}
                        className="inline-flex items-center gap-1 rounded-lg border border-red-200 px-2 py-1 text-red-600 hover:bg-red-50 disabled:opacity-40"
                      >
                        <Square className="h-3 w-3" />
                        停止
                      </button>
                    ) : (
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => void handleAppAction(appId, "start")}
                        className="inline-flex items-center gap-1 rounded-lg border border-emerald-200 bg-emerald-50 px-2 py-1 text-emerald-700 hover:bg-emerald-100 disabled:opacity-40"
                      >
                        <Play className="h-3 w-3" />
                        启动
                      </button>
                    )}
                  </div>
                </div>
              );
            })
          )}
        </div>
      )}

      {tab === "photos" && (
        <div className="space-y-3">
          <form
            onSubmit={(e) => {
              e.preventDefault();
              void searchPhotos(photoQuery);
            }}
            className="flex items-center gap-2 rounded-2xl border border-slate-200 bg-white p-3 text-xs"
          >
            <Search className="h-4 w-4 text-slate-400" />
            <input
              value={photoQuery}
              onChange={(e) => setPhotoQuery(e.target.value)}
              placeholder="输入关键词检索飞牛相册（留空查看扫描目录），回车搜索"
              className="min-w-0 flex-1 bg-transparent outline-none placeholder:text-slate-400"
            />
            <button
              type="submit"
              disabled={loading}
              className="rounded-lg bg-indigo-600 px-3 py-1 font-medium text-white hover:bg-indigo-700 disabled:opacity-40"
            >
              搜索
            </button>
          </form>

          {photos.length === 0 ? (
            <div className="flex h-44 flex-col items-center justify-center gap-2 rounded-2xl border border-slate-200 bg-white text-xs text-slate-400">
              <ImageIcon className="h-8 w-8 text-slate-200" />
              <span>{loading ? "正在查询飞牛相册…" : "暂无匹配的照片或目录"}</span>
            </div>
          ) : (
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3">
              {photos.map((p, idx) => {
                const title = String(p.name ?? p.fileName ?? p.file_name ?? p.path ?? `项目 #${idx + 1}`);
                const path = String(p.path ?? p.filePath ?? p.dir ?? "");
                const date = String(p.takenAt ?? p.createTime ?? p.created_at ?? p.mtime ?? "");
                return (
                  <div
                    key={`${title}-${idx}`}
                    className="rounded-xl border border-slate-200 bg-white p-3 text-xs space-y-1"
                  >
                    <div className="truncate font-semibold text-slate-800">{title}</div>
                    {path && <div className="truncate font-mono text-[11px] text-slate-400">{path}</div>}
                    {date && <div className="text-[10px] text-slate-400">{date}</div>}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {tab === "logs" && (
        <div className="rounded-2xl border border-slate-200 bg-white">
          {logs.length === 0 ? (
            <div className="flex h-44 flex-col items-center justify-center gap-2 text-xs text-slate-400">
              <ScrollText className="h-8 w-8 text-slate-200" />
              <span>{loading ? "正在加载飞牛系统日志…" : "暂无飞牛系统日志记录"}</span>
            </div>
          ) : (
            <div className="max-h-96 divide-y divide-slate-100 overflow-y-auto text-xs">
              {logs.map((row, idx) => {
                const msg = String(row.msg ?? row.message ?? row.content ?? row.detail ?? JSON.stringify(row));
                const level = String(row.level ?? row.levelName ?? "info");
                const time = String(row.time ?? row.timestamp ?? row.created_at ?? "");
                const mod = String(row.module ?? row.moduleName ?? "");
                return (
                  <div key={idx} className="flex flex-wrap items-start justify-between gap-2 px-4 py-2.5">
                    <div className="min-w-0 flex-1 space-y-0.5">
                      <div className="flex items-center gap-1.5">
                        <span className="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-medium text-slate-600">
                          {level}
                        </span>
                        {mod && <span className="text-[11px] font-medium text-indigo-700">{mod}</span>}
                      </div>
                      <div className="text-slate-700 break-words">{msg}</div>
                    </div>
                    {time && <span className="shrink-0 font-mono text-[10px] text-slate-400">{time}</span>}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
