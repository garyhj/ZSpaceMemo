import {
  AlertTriangle,
  Box,
  Check,
  CheckCircle2,
  ClipboardList,
  Copy,
  HardDrive,
  Lock,
  RefreshCw,
  Server,
  ShieldAlert,
  ShieldCheck,
} from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../../api";
import type { DualNasPatrolReport } from "../../types";
import { formatBytes } from "../../utils/format";

interface Props {
  onToast: (msg: string) => void;
}

export function DualPatrolPanel({ onToast }: Props) {
  const [report, setReport] = useState<DualNasPatrolReport | null>(null);
  const [loading, setLoading] = useState(false);
  const [copied, setCopied] = useState(false);
  const [creatingTodo, setCreatingTodo] = useState(false);

  async function runPatrol() {
    setLoading(true);
    try {
      const res = await api.nasDualPatrol();
      setReport(res);
    } catch (e) {
      onToast(`联合巡检失败：${String(e)}`);
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    void runPatrol();
  }, []);

  async function copyMarkdown() {
    if (!report) return;
    try {
      await navigator.clipboard.writeText(report.markdown);
      setCopied(true);
      onToast("已复制双 NAS 巡检 Markdown 报告");
      window.setTimeout(() => setCopied(false), 1600);
    } catch (e) {
      onToast(`复制失败：${String(e)}`);
    }
  }

  async function createFollowUpTodo() {
    if (!report) return;
    setCreatingTodo(true);
    try {
      const title =
        report.total_alerts > 0
          ? `双 NAS 巡检异常处理（${report.total_alerts} 项告警）`
          : "双 NAS 巡检例行归档";
      await api.createTask({
        title,
        description: report.markdown,
        priority: report.error_alerts > 0 ? "high" : "normal",
        labels: ["NAS巡检"],
      });
      onToast("已将巡检报告保存为待办事项");
    } catch (e) {
      onToast(`创建待办失败：${String(e)}`);
    } finally {
      setCreatingTodo(false);
    }
  }

  return (
    <div className="space-y-4">
      {/* Top Banner: Pre-Trip & Dual Patrol Summary */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-slate-200 bg-white p-4 shadow-2xs">
        <div className="flex items-center gap-3">
          {report ? (
            report.error_alerts > 0 ? (
              <span className="flex h-10 w-10 items-center justify-center rounded-xl bg-red-50 text-red-600">
                <ShieldAlert className="h-5 w-5" />
              </span>
            ) : report.warn_alerts > 0 ? (
              <span className="flex h-10 w-10 items-center justify-center rounded-xl bg-amber-50 text-amber-600">
                <AlertTriangle className="h-5 w-5" />
              </span>
            ) : (
              <span className="flex h-10 w-10 items-center justify-center rounded-xl bg-emerald-50 text-emerald-600">
                <ShieldCheck className="h-5 w-5" />
              </span>
            )
          ) : (
            <span className="flex h-10 w-10 items-center justify-center rounded-xl bg-slate-100 text-slate-400">
              <ShieldCheck className="h-5 w-5" />
            </span>
          )}
          <div>
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="text-sm font-semibold text-slate-900">
                双 NAS 联合巡检 / 出行前检查
              </h2>
              {report && (
                <span
                  className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${
                    report.error_alerts > 0
                      ? "bg-red-50 text-red-700"
                      : report.warn_alerts > 0
                      ? "bg-amber-50 text-amber-700"
                      : "bg-emerald-50 text-emerald-700"
                  }`}
                >
                  {report.error_alerts > 0
                    ? `${report.error_alerts} 项严重异常`
                    : report.warn_alerts > 0
                    ? `${report.warn_alerts} 项预警`
                    : "全部在线正常"}
                </span>
              )}
            </div>
            <p className="mt-0.5 text-[11px] text-slate-400">
              {report
                ? `阈值：已用 ≥ ${report.storage_warn_pct}% 或剩余 < ${report.min_free_gb} GB · 更新于 ${new Date(report.generated_at_utc).toLocaleString("zh-CN", { hour12: false })}`
                : "并发探测极空间（主服务）与飞牛 fnOS（异地备份）在线状态、存储水位、SMART 与容器存活"}
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-1.5 text-xs">
          {report && (
            <>
              <button
                type="button"
                onClick={() => void copyMarkdown()}
                className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2.5 py-1.5 text-slate-600 hover:bg-slate-50"
              >
                {copied ? <Check className="h-3.5 w-3.5 text-emerald-600" /> : <Copy className="h-3.5 w-3.5" />}
                {copied ? "已复制" : "复制报告"}
              </button>
              <button
                type="button"
                disabled={creatingTodo}
                onClick={() => void createFollowUpTodo()}
                className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2.5 py-1.5 text-slate-600 hover:bg-slate-50 disabled:opacity-50"
              >
                <ClipboardList className="h-3.5 w-3.5" />
                转为待办
              </button>
            </>
          )}
          <button
            type="button"
            disabled={loading}
            onClick={() => void runPatrol()}
            className="inline-flex items-center gap-1 rounded-lg bg-blue-600 px-3 py-1.5 font-medium text-white hover:bg-blue-700 disabled:opacity-50"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
            {loading ? "巡检中…" : "立即联合巡检"}
          </button>
        </div>
      </div>

      {/* Node Cards */}
      {report ? (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
          {report.nodes.map((node) => (
            <div
              key={node.vendor}
              className="flex flex-col gap-3 rounded-2xl border border-slate-200 bg-white p-4 shadow-2xs"
            >
              <div className="flex items-start justify-between gap-2">
                <div className="flex items-center gap-2.5">
                  <span
                    className={`flex h-9 w-9 items-center justify-center rounded-xl ${
                      node.vendor === "fnos"
                        ? "bg-indigo-50 text-indigo-600"
                        : "bg-blue-50 text-blue-600"
                    }`}
                  >
                    {node.vendor === "fnos" ? (
                      <HardDrive className="h-4 w-4" />
                    ) : (
                      <Server className="h-4 w-4" />
                    )}
                  </span>
                  <div>
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="text-sm font-semibold text-slate-900">{node.label}</span>
                      <span className="text-xs text-slate-500">
                        {node.device_name !== "-" ? node.device_name : ""}
                      </span>
                      {node.read_only && (
                        <span className="inline-flex items-center gap-0.5 rounded-full bg-amber-50 px-2 py-0.5 text-[10px] font-medium text-amber-700">
                          <Lock className="h-2.5 w-2.5" />
                          只读保护
                        </span>
                      )}
                    </div>
                    <div className="text-[11px] text-slate-400">
                      {node.os_version !== "-" ? `系统 ${node.os_version} · ` : ""}
                      延迟 {node.latency_ms} ms
                    </div>
                  </div>
                </div>
                <span
                  className={`inline-flex shrink-0 items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
                    !node.configured
                      ? "bg-slate-100 text-slate-500"
                      : node.online
                      ? "bg-emerald-50 text-emerald-700"
                      : "bg-red-50 text-red-700"
                  }`}
                >
                  {!node.configured ? (
                    "未配置"
                  ) : node.online ? (
                    <>
                      <CheckCircle2 className="h-3 w-3" />
                      在线
                    </>
                  ) : (
                    <>
                      <AlertTriangle className="h-3 w-3" />
                      离线
                    </>
                  )}
                </span>
              </div>

              {/* Metrics Row */}
              {node.online && (
                <div className="grid grid-cols-4 gap-2 rounded-xl bg-slate-50 p-2.5 text-center text-xs">
                  <div>
                    <div className="text-[10px] text-slate-400">CPU</div>
                    <div className="mt-0.5 font-semibold text-slate-800">
                      {node.cpu_pct !== null && node.cpu_pct !== undefined ? `${node.cpu_pct}%` : "-"}
                    </div>
                  </div>
                  <div>
                    <div className="text-[10px] text-slate-400">内存</div>
                    <div className="mt-0.5 font-semibold text-slate-800">
                      {node.mem_pct !== null && node.mem_pct !== undefined ? `${node.mem_pct}%` : "-"}
                    </div>
                  </div>
                  <div>
                    <div className="text-[10px] text-slate-400">硬盘</div>
                    <div
                      className={`mt-0.5 font-semibold ${
                        node.disks_unhealthy > 0 ? "text-red-600" : "text-slate-800"
                      }`}
                    >
                      {node.disks_total > 0
                        ? node.disks_unhealthy > 0
                          ? `${node.disks_total} (${node.disks_unhealthy}异常)`
                          : `${node.disks_total} 正常`
                        : "-"}
                    </div>
                  </div>
                  <div>
                    <div className="text-[10px] text-slate-400">Docker</div>
                    <div className="mt-0.5 inline-flex items-center justify-center gap-1 font-semibold text-slate-800">
                      <Box className="h-3 w-3 text-slate-400" />
                      {node.containers_total > 0
                        ? `${node.containers_running}/${node.containers_total}`
                        : "-"}
                    </div>
                  </div>
                </div>
              )}

              {/* Storage Pools */}
              {node.pools.length > 0 && (
                <div className="space-y-2">
                  {node.pools.map((p) => (
                    <div key={p.name} className="space-y-1 text-xs">
                      <div className="flex items-center justify-between gap-2">
                        <span className="truncate font-medium text-slate-700">{p.name}</span>
                        <span
                          className={`shrink-0 tabular-nums text-[11px] ${
                            p.low_space ? "font-semibold text-red-600" : "text-slate-500"
                          }`}
                        >
                          剩 {formatBytes(p.free_bytes)} / {formatBytes(p.total_bytes)} ({p.used_pct}%)
                        </span>
                      </div>
                      <div className="h-1.5 overflow-hidden rounded-full bg-slate-100">
                        <div
                          className={`h-full rounded-full ${
                            p.low_space ? "bg-red-500" : "bg-blue-500"
                          }`}
                          style={{ width: `${Math.min(100, Math.max(2, p.used_pct))}%` }}
                        />
                      </div>
                    </div>
                  ))}
                </div>
              )}

              {/* Alerts */}
              {node.alerts.length > 0 && (
                <div className="space-y-1.5 border-t border-slate-100 pt-2.5">
                  {node.alerts.map((a, idx) => (
                    <div
                      key={`${a.category}-${idx}`}
                      className={`flex items-start gap-1.5 rounded-lg px-2.5 py-1.5 text-[11px] ${
                        a.level === "error"
                          ? "bg-red-50 text-red-700"
                          : a.level === "warn"
                          ? "bg-amber-50 text-amber-700"
                          : "bg-slate-50 text-slate-500"
                      }`}
                    >
                      <AlertTriangle className="mt-0.5 h-3 w-3 shrink-0" />
                      <span>{a.message}</span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          ))}
        </div>
      ) : (
        <div className="flex h-48 items-center justify-center rounded-2xl border border-slate-200 bg-white text-xs text-slate-400">
          {loading ? "正在并发巡检极空间与飞牛 fnOS…" : "点击「立即联合巡检」获取双机状态报告"}
        </div>
      )}
    </div>
  );
}
