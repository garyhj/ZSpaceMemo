import { Check, Copy, RefreshCw, Shield, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api } from "../../api";
import { confirmAction } from "../../components/ConfirmDialog";
import type { AuditLogEntry } from "../../types";

interface Props {
  onToast: (msg: string) => void;
}

export function AuditLogPanel({ onToast }: Props) {
  const [logs, setLogs] = useState<AuditLogEntry[]>([]);
  const [vendor, setVendor] = useState<"all" | "zspace" | "fnos">("all");
  const [loading, setLoading] = useState(false);
  const [copied, setCopied] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const rows = await api.listAuditLogs(200, vendor === "all" ? null : vendor);
      setLogs(rows);
    } catch (e) {
      onToast(`读取审计日志失败：${String(e)}`);
    } finally {
      setLoading(false);
    }
  }, [vendor, onToast]);

  useEffect(() => {
    void load();
  }, [load]);

  async function handleClear() {
    if (
      !(await confirmAction({
        title: "清空操作审计日志",
        message: "确定清空本地所有跨 NAS 操作审计记录吗？此操作不可恢复。",
        confirmText: "清空",
        danger: true,
      }))
    ) {
      return;
    }
    try {
      const deleted = await api.clearAuditLogs();
      setLogs([]);
      onToast(`已清空 ${deleted} 条审计日志`);
    } catch (e) {
      onToast(`清空失败：${String(e)}`);
    }
  }

  async function exportMarkdown() {
    if (logs.length === 0) return;
    const header =
      "| 时间 | 设备 | 模块 | 动作 | 目标 | 状态 | 耗时(ms) | 备注 |\n" +
      "| :--- | :--- | :--- | :--- | :--- | :--- | ---: | :--- |\n";
    const body = logs
      .map(
        (l) =>
          `| ${new Date(l.timestamp_utc).toLocaleString("zh-CN", { hour12: false })} | ${l.vendor} | ${l.module} | ${l.action} | \`${l.target}\` | ${l.status} | ${l.duration_ms} | ${l.error ?? ""} |`
      )
      .join("\n");
    try {
      await navigator.clipboard.writeText(`# 跨 NAS 操作审计日志\n\n${header}${body}\n`);
      setCopied(true);
      onToast("已复制 Markdown 审计日志到剪贴板");
      window.setTimeout(() => setCopied(false), 1600);
    } catch (e) {
      onToast(`复制失败：${String(e)}`);
    }
  }

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-slate-200 bg-white px-4 py-3">
        <div className="flex items-center gap-2">
          <Shield className="h-4 w-4 text-blue-600" />
          <span className="text-sm font-semibold text-slate-900">跨 NAS 操作审计日志</span>
          <span className="text-[11px] text-slate-400">（自动记录所有写操作与只读拦截）</span>
        </div>

        <div className="flex flex-wrap items-center gap-1.5 text-xs">
          <div className="flex rounded-lg bg-slate-100 p-0.5">
            {(
              [
                ["all", "全部"],
                ["zspace", "极空间"],
                ["fnos", "飞牛 fnOS"],
              ] as const
            ).map(([k, lbl]) => (
              <button
                key={k}
                type="button"
                onClick={() => setVendor(k)}
                className={`rounded-md px-2 py-1 ${
                  vendor === k ? "bg-white font-medium text-blue-600 shadow-2xs" : "text-slate-500"
                }`}
              >
                {lbl}
              </button>
            ))}
          </div>

          <button
            type="button"
            disabled={logs.length === 0}
            onClick={() => void exportMarkdown()}
            className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2.5 py-1 text-slate-600 hover:bg-slate-50 disabled:opacity-40"
          >
            {copied ? <Check className="h-3.5 w-3.5 text-emerald-600" /> : <Copy className="h-3.5 w-3.5" />}
            {copied ? "已复制" : "导出 MD"}
          </button>
          <button
            type="button"
            disabled={logs.length === 0}
            onClick={() => void handleClear()}
            className="inline-flex items-center gap-1 rounded-lg border border-red-200 px-2.5 py-1 text-red-600 hover:bg-red-50 disabled:opacity-40"
          >
            <Trash2 className="h-3.5 w-3.5" />
            清空
          </button>
          <button
            type="button"
            onClick={() => void load()}
            className="inline-flex items-center gap-1 rounded-lg bg-blue-600 px-2.5 py-1 font-medium text-white hover:bg-blue-700"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
            刷新
          </button>
        </div>
      </div>

      {logs.length === 0 ? (
        <div className="flex h-48 items-center justify-center rounded-2xl border border-slate-200 bg-white text-xs text-slate-400">
          {loading ? "正在加载审计日志…" : "暂无跨 NAS 写操作或拦截记录"}
        </div>
      ) : (
        <div className="overflow-x-auto rounded-2xl border border-slate-200 bg-white">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-slate-100 bg-slate-50 text-[11px] text-slate-500">
              <tr>
                <th className="px-3.5 py-2.5 font-medium">时间</th>
                <th className="px-3 py-2.5 font-medium">设备</th>
                <th className="px-3 py-2.5 font-medium">操作</th>
                <th className="px-3 py-2.5 font-medium">目标</th>
                <th className="px-3 py-2.5 font-medium">结果</th>
                <th className="px-3 py-2.5 text-right font-medium">耗时</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100">
              {logs.map((row) => (
                <tr key={row.id} className="hover:bg-slate-50/70">
                  <td className="whitespace-nowrap px-3.5 py-2 font-mono text-[11px] text-slate-500">
                    {new Date(row.timestamp_utc).toLocaleString("zh-CN", { hour12: false })}
                  </td>
                  <td className="whitespace-nowrap px-3 py-2">
                    <span
                      className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                        row.vendor === "fnos"
                          ? "bg-indigo-50 text-indigo-700"
                          : "bg-blue-50 text-blue-700"
                      }`}
                    >
                      {row.vendor === "fnos" ? "飞牛 fnOS" : "极空间"}
                    </span>
                  </td>
                  <td className="whitespace-nowrap px-3 py-2 font-mono text-[11px] text-slate-700">
                    {row.module}.{row.action}
                  </td>
                  <td className="max-w-64 truncate px-3 py-2 font-mono text-[11px] text-slate-600" title={row.target}>
                    {row.target}
                  </td>
                  <td className="px-3 py-2">
                    <div className="flex items-center gap-1.5">
                      <span
                        className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-medium ${
                          row.status === "ok"
                            ? "bg-emerald-50 text-emerald-700"
                            : row.status === "blocked"
                            ? "bg-amber-50 text-amber-700"
                            : "bg-red-50 text-red-700"
                        }`}
                      >
                        {row.status === "ok"
                          ? "成功"
                          : row.status === "blocked"
                          ? "已拦截"
                          : "失败"}
                      </span>
                      {row.error && (
                        <span className="max-w-56 truncate text-[11px] text-slate-400" title={row.error}>
                          {row.error}
                        </span>
                      )}
                    </div>
                  </td>
                  <td className="whitespace-nowrap px-3 py-2 text-right font-mono text-[11px] text-slate-400">
                    {row.duration_ms} ms
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
