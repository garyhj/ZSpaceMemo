import {
  AlertTriangle,
  ArrowRight,
  Check,
  CheckCircle2,
  ClipboardList,
  Copy,
  FolderSync,
  Plus,
  RefreshCw,
  Trash2,
} from "lucide-react";
import { useState } from "react";
import { api } from "../../api";
import type { AppSettings, BackupAuditPair, BackupAuditReport } from "../../types";
import { formatBytes } from "../../utils/format";

interface Props {
  settings: AppSettings | null;
  onSettingsChanged: (cfg: AppSettings) => void;
  onToast: (msg: string) => void;
}

export function BackupAuditPanel({ settings, onSettingsChanged, onToast }: Props) {
  const pairs: BackupAuditPair[] = settings?.backup_audit_pairs ?? [];

  const [nameInput, setNameInput] = useState("");
  const [zsInput, setZsInput] = useState("");
  const [fnInput, setFnInput] = useState("");
  const [depthInput, setDepthInput] = useState(3);
  const [saving, setSaving] = useState(false);

  const [running, setRunning] = useState(false);
  const [report, setReport] = useState<BackupAuditReport | null>(null);
  const [copied, setCopied] = useState(false);

  async function savePairs(nextPairs: BackupAuditPair[], successMsg: string) {
    if (!settings) return;
    setSaving(true);
    try {
      const next: AppSettings = { ...settings, backup_audit_pairs: nextPairs };
      await api.saveSettings(next);
      onSettingsChanged(next);
      onToast(successMsg);
    } catch (e) {
      onToast(`保存备份映射失败：${String(e)}`);
    } finally {
      setSaving(false);
    }
  }

  async function handleAddPair(e: React.FormEvent) {
    e.preventDefault();
    const zspace_dir = zsInput.trim().replace(/\/+$/, "");
    const fnos_dir = fnInput.trim().replace(/\/+$/, "");
    if (!zspace_dir || !fnos_dir) {
      onToast("请填写极空间主目录与飞牛备份目录路径");
      return;
    }
    const pair: BackupAuditPair = {
      id: `pair_${Date.now()}`,
      name: nameInput.trim() || zspace_dir.split("/").pop() || "未命名备份组",
      zspace_dir,
      fnos_dir,
      max_depth: Math.max(1, Math.min(6, depthInput || 3)),
    };
    await savePairs([...pairs, pair], `已添加备份审计映射「${pair.name}」`);
    setNameInput("");
    setZsInput("");
    setFnInput("");
  }

  async function handleRemovePair(id: string) {
    const next = pairs.filter((p) => p.id !== id);
    await savePairs(next, "已移除该备份审计映射");
  }

  async function runAudit() {
    if (pairs.length === 0) {
      onToast("请先添加至少一组「极空间主目录 ↔ 飞牛备份目录」映射");
      return;
    }
    setRunning(true);
    try {
      const res = await api.nasBackupAudit(pairs);
      setReport(res);
      onToast(
        res.total_missing > 0 || res.total_mismatch > 0
          ? `审计完成：发现 ${res.total_missing} 项缺失副本、${res.total_mismatch} 项大小不一致`
          : "审计完成：所选备份目录副本一致"
      );
    } catch (e) {
      onToast(`备份审计失败：${String(e)}`);
    } finally {
      setRunning(false);
    }
  }

  async function copyMarkdown() {
    if (!report) return;
    try {
      await navigator.clipboard.writeText(report.markdown);
      setCopied(true);
      onToast("已复制备份审计 Markdown 报告");
      window.setTimeout(() => setCopied(false), 1600);
    } catch (e) {
      onToast(`复制失败：${String(e)}`);
    }
  }

  async function saveAsTodo() {
    if (!report) return;
    try {
      await api.createTask({
        title:
          report.total_missing + report.total_mismatch > 0
            ? `双 NAS 备份差异核查（缺 ${report.total_missing} / 异 ${report.total_mismatch}）`
            : "双 NAS 备份审计归档",
        description: report.markdown,
        priority: report.total_missing > 0 ? "high" : "normal",
        labels: ["备份审计"],
      });
      onToast("已将备份审计报告转为待办事项");
    } catch (e) {
      onToast(`创建待办失败：${String(e)}`);
    }
  }

  return (
    <div className="space-y-4">
      {/* Header & Controls */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-slate-200 bg-white p-4 shadow-2xs">
        <div className="flex items-center gap-3">
          <span className="flex h-10 w-10 items-center justify-center rounded-xl bg-indigo-50 text-indigo-600">
            <FolderSync className="h-5 w-5" />
          </span>
          <div>
            <h2 className="text-sm font-semibold text-slate-900">
              极空间 ↔ 飞牛 fnOS 只读备份审计
            </h2>
            <p className="text-[11px] text-slate-400">
              纯只读目录树比对，识别缺失副本、大小不一致与异地多余项，绝不自动覆盖或删除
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
                onClick={() => void saveAsTodo()}
                className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2.5 py-1.5 text-slate-600 hover:bg-slate-50"
              >
                <ClipboardList className="h-3.5 w-3.5" />
                转为待办
              </button>
            </>
          )}
          <button
            type="button"
            disabled={running || pairs.length === 0}
            onClick={() => void runAudit()}
            className="inline-flex items-center gap-1 rounded-lg bg-indigo-600 px-3 py-1.5 font-medium text-white hover:bg-indigo-700 disabled:opacity-40"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${running ? "animate-spin" : ""}`} />
            {running ? "只读比对中…" : "立即只读比对"}
          </button>
        </div>
      </div>

      {/* Add Mapping Pair Form */}
      <form
        onSubmit={handleAddPair}
        className="rounded-2xl border border-slate-200 bg-white p-4 text-xs space-y-2.5"
      >
        <div className="font-semibold text-slate-800">配置备份目录映射对</div>
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-12">
          <input
            value={nameInput}
            onChange={(e) => setNameInput(e.target.value)}
            placeholder="名称（如 家庭照片）"
            className="sm:col-span-2 rounded-lg border border-slate-200 px-2.5 py-1.5 outline-none focus:border-indigo-400"
          />
          <input
            value={zsInput}
            onChange={(e) => setZsInput(e.target.value)}
            placeholder="极空间主目录（如 /sata11/my/data/Photos）"
            className="sm:col-span-4 rounded-lg border border-slate-200 px-2.5 py-1.5 font-mono outline-none focus:border-indigo-400"
          />
          <input
            value={fnInput}
            onChange={(e) => setFnInput(e.target.value)}
            placeholder="飞牛备份目录（如 /vol1/backup/Photos）"
            className="sm:col-span-4 rounded-lg border border-slate-200 px-2.5 py-1.5 font-mono outline-none focus:border-indigo-400"
          />
          <select
            value={depthInput}
            onChange={(e) => setDepthInput(Number(e.target.value))}
            title="最大递归深度"
            className="sm:col-span-1 rounded-lg border border-slate-200 bg-white px-2 py-1.5"
          >
            {[1, 2, 3, 4, 5, 6].map((d) => (
              <option key={d} value={d}>
                {d} 层
              </option>
            ))}
          </select>
          <button
            type="submit"
            disabled={saving || !zsInput.trim() || !fnInput.trim()}
            className="sm:col-span-1 inline-flex items-center justify-center gap-1 rounded-lg bg-slate-900 px-2.5 py-1.5 font-medium text-white hover:bg-slate-800 disabled:opacity-40"
          >
            <Plus className="h-3.5 w-3.5" />
            添加
          </button>
        </div>

        {pairs.length > 0 && (
          <div className="space-y-1.5 pt-1">
            {pairs.map((p) => (
              <div
                key={p.id}
                className="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-slate-50 px-3 py-2"
              >
                <div className="flex min-w-0 flex-wrap items-center gap-2">
                  <span className="font-semibold text-slate-800">{p.name}</span>
                  <span className="truncate font-mono text-[11px] text-blue-700">
                    极空间: {p.zspace_dir}
                  </span>
                  <ArrowRight className="h-3 w-3 shrink-0 text-slate-400" />
                  <span className="truncate font-mono text-[11px] text-indigo-700">
                    飞牛: {p.fnos_dir}
                  </span>
                  <span className="rounded bg-white px-1.5 py-0.5 text-[10px] text-slate-500">
                    深度 {p.max_depth} 层
                  </span>
                </div>
                <button
                  type="button"
                  disabled={saving}
                  onClick={() => void handleRemovePair(p.id)}
                  className="rounded p-1 text-slate-400 hover:bg-red-50 hover:text-red-600"
                  title="移除映射"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </button>
              </div>
            ))}
          </div>
        )}
      </form>

      {/* Audit Results */}
      {report && (
        <div className="space-y-3">
          {report.pairs.map((res) => (
            <div
              key={res.pair_id}
              className="rounded-2xl border border-slate-200 bg-white p-4 text-xs space-y-3"
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  {res.error ? (
                    <AlertTriangle className="h-4 w-4 text-red-500" />
                  ) : res.missing_count === 0 && res.mismatch_count === 0 ? (
                    <CheckCircle2 className="h-4 w-4 text-emerald-600" />
                  ) : (
                    <AlertTriangle className="h-4 w-4 text-amber-500" />
                  )}
                  <span className="text-sm font-semibold text-slate-900">{res.name}</span>
                  {res.truncated && (
                    <span className="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] text-slate-500">
                      已达单次 2000 项扫描上限
                    </span>
                  )}
                </div>
                <div className="flex flex-wrap items-center gap-2 text-[11px]">
                  <span className="rounded-full bg-emerald-50 px-2 py-0.5 text-emerald-700">
                    一致 {res.matched_count}
                  </span>
                  <span
                    className={`rounded-full px-2 py-0.5 ${
                      res.missing_count > 0
                        ? "bg-red-50 font-medium text-red-700"
                        : "bg-slate-100 text-slate-500"
                    }`}
                  >
                    缺失副本 {res.missing_count}
                    {res.missing_bytes > 0 ? ` (${formatBytes(res.missing_bytes)})` : ""}
                  </span>
                  <span
                    className={`rounded-full px-2 py-0.5 ${
                      res.mismatch_count > 0
                        ? "bg-amber-50 font-medium text-amber-700"
                        : "bg-slate-100 text-slate-500"
                    }`}
                  >
                    大小不符 {res.mismatch_count}
                  </span>
                  <span className="rounded-full bg-slate-100 px-2 py-0.5 text-slate-500">
                    异地多余 {res.extra_count}
                  </span>
                </div>
              </div>

              {res.error ? (
                <div className="rounded-xl bg-red-50 px-3 py-2 text-red-700">{res.error}</div>
              ) : res.diffs.length === 0 ? (
                <div className="rounded-xl bg-emerald-50/70 px-3 py-2 text-emerald-700">
                  两端目录在当前扫描深度内完全一致。
                </div>
              ) : (
                <div className="max-h-72 overflow-y-auto rounded-xl border border-slate-100 divide-y divide-slate-100">
                  {res.diffs.slice(0, 100).map((d, i) => (
                    <div
                      key={`${d.rel_path}-${i}`}
                      className="flex flex-wrap items-center justify-between gap-2 px-3 py-1.5"
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        <span
                          className={`shrink-0 rounded px-1.5 py-0.5 text-[10px] font-medium ${
                            d.kind === "missing_on_backup"
                              ? "bg-red-50 text-red-700"
                              : d.kind === "size_mismatch"
                              ? "bg-amber-50 text-amber-700"
                              : "bg-slate-100 text-slate-500"
                          }`}
                        >
                          {d.kind === "missing_on_backup"
                            ? "缺失副本"
                            : d.kind === "size_mismatch"
                            ? "大小不符"
                            : "异地多余"}
                        </span>
                        <span className="truncate font-mono text-[11px] text-slate-700">
                          {d.rel_path}
                        </span>
                      </div>
                      <span className="shrink-0 font-mono text-[10px] text-slate-400">
                        {d.kind === "size_mismatch"
                          ? `极空间 ${formatBytes(d.zspace_size ?? 0)} ≠ 飞牛 ${formatBytes(d.fnos_size ?? 0)}`
                          : d.zspace_size
                          ? formatBytes(d.zspace_size)
                          : d.fnos_size
                          ? formatBytes(d.fnos_size)
                          : "目录"}
                      </span>
                    </div>
                  ))}
                  {res.diffs.length > 100 && (
                    <div className="px-3 py-1.5 text-center text-[11px] text-slate-400">
                      仅展示前 100 项，完整差异请复制报告查看
                    </div>
                  )}
                </div>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
