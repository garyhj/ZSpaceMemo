import {
  Check,
  CheckCircle2,
  ClipboardList,
  Copy,
  CopyCheck,
  Film,
  RefreshCw,
} from "lucide-react";
import { useState } from "react";
import { api } from "../../api";
import type { DuplicateScanReport, MediaAuditReport, NasVendor } from "../../types";
import { formatBytes } from "../../utils/format";

interface Props {
  onToast: (msg: string) => void;
}

export function MediaDupAuditPanel({ onToast }: Props) {
  const [subMode, setSubMode] = useState<"media" | "dup">("media");
  const [vendor, setVendor] = useState<NasVendor>("zspace");
  const [rootDir, setRootDir] = useState("");
  const [maxDepth, setMaxDepth] = useState(4);
  const [minSizeMb, setMinSizeMb] = useState(10);
  const [running, setRunning] = useState(false);

  const [mediaReport, setMediaReport] = useState<MediaAuditReport | null>(null);
  const [dupReport, setDupReport] = useState<DuplicateScanReport | null>(null);
  const [copied, setCopied] = useState(false);

  async function handleRun(e: React.FormEvent) {
    e.preventDefault();
    const clean = rootDir.trim();
    if (!clean) {
      onToast("请填写需要扫描的 NAS 目录路径");
      return;
    }
    setRunning(true);
    try {
      if (subMode === "media") {
        const res = await api.nasMediaAudit(vendor, clean, maxDepth);
        setMediaReport(res);
        onToast(`影视审计完成：扫描 ${res.video_folders} 个影片目录，发现 ${res.issue_folders} 个缺项`);
      } else {
        const res = await api.nasDuplicateScan(vendor, clean, maxDepth, minSizeMb);
        setDupReport(res);
        onToast(
          res.duplicate_groups > 0
            ? `查重完成：发现 ${res.duplicate_groups} 组重复文件，可释放 ${formatBytes(res.total_reclaimable_bytes)}`
            : "查重完成：未发现符合阈值的重复文件"
        );
      }
    } catch (err) {
      onToast(`扫描失败：${String(err)}`);
    } finally {
      setRunning(false);
    }
  }

  const activeMarkdown = subMode === "media" ? mediaReport?.markdown : dupReport?.markdown;

  async function copyReport() {
    if (!activeMarkdown) return;
    try {
      await navigator.clipboard.writeText(activeMarkdown);
      setCopied(true);
      onToast("已复制 Markdown 报告");
      window.setTimeout(() => setCopied(false), 1600);
    } catch (e) {
      onToast(`复制失败：${String(e)}`);
    }
  }

  async function saveAsTodo() {
    if (!activeMarkdown) return;
    try {
      const title =
        subMode === "media"
          ? `影视库缺项整理（${mediaReport?.issue_folders ?? 0} 个目录）`
          : `重复文件清理核对（${dupReport?.duplicate_groups ?? 0} 组）`;
      await api.createTask({
        title,
        description: activeMarkdown,
        priority: "normal",
        labels: [subMode === "media" ? "影视审计" : "重复清理"],
      });
      onToast("已保存为待办事项");
    } catch (e) {
      onToast(`创建待办失败：${String(e)}`);
    }
  }

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-slate-200 bg-white p-4 shadow-2xs">
        <div className="flex items-center gap-3">
          <span className="flex h-10 w-10 items-center justify-center rounded-xl bg-amber-50 text-amber-600">
            {subMode === "media" ? <Film className="h-5 w-5" /> : <CopyCheck className="h-5 w-5" />}
          </span>
          <div>
            <div className="flex items-center gap-2">
              <h2 className="text-sm font-semibold text-slate-900">
                {subMode === "media" ? "影视库只读审计" : "重复文件只读查重（计划清单）"}
              </h2>
              <div className="flex rounded-lg bg-slate-100 p-0.5 text-xs">
                <button
                  type="button"
                  onClick={() => setSubMode("media")}
                  className={`rounded-md px-2 py-0.5 ${
                    subMode === "media" ? "bg-white font-medium text-blue-600 shadow-2xs" : "text-slate-500"
                  }`}
                >
                  影视缺项审计
                </button>
                <button
                  type="button"
                  onClick={() => setSubMode("dup")}
                  className={`rounded-md px-2 py-0.5 ${
                    subMode === "dup" ? "bg-white font-medium text-blue-600 shadow-2xs" : "text-slate-500"
                  }`}
                >
                  重复文件查重
                </button>
              </div>
            </div>
            <p className="mt-0.5 text-[11px] text-slate-400">
              {subMode === "media"
                ? "检测影片目录是否缺少 .nfo 元数据、外挂字幕（srt/ass）或海报（poster.jpg），纯只读零风险"
                : "按「文件名 + 大小」识别疑似重复文件并估算可释放空间，仅生成清理计划，永不自动删除"}
            </p>
          </div>
        </div>

        {activeMarkdown && (
          <div className="flex items-center gap-1.5 text-xs">
            <button
              type="button"
              onClick={() => void copyReport()}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2.5 py-1.5 text-slate-600 hover:bg-slate-50"
            >
              {copied ? <Check className="h-3.5 w-3.5 text-emerald-600" /> : <Copy className="h-3.5 w-3.5" />}
              {copied ? "已复制" : "复制计划"}
            </button>
            <button
              type="button"
              onClick={() => void saveAsTodo()}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2.5 py-1.5 text-slate-600 hover:bg-slate-50"
            >
              <ClipboardList className="h-3.5 w-3.5" />
              转为待办
            </button>
          </div>
        )}
      </div>

      {/* Scan Form */}
      <form
        onSubmit={handleRun}
        className="flex flex-wrap items-center gap-2 rounded-2xl border border-slate-200 bg-white p-4 text-xs"
      >
        <select
          value={vendor}
          onChange={(e) => setVendor(e.target.value as NasVendor)}
          className="rounded-lg border border-slate-200 bg-white px-2.5 py-1.5"
        >
          <option value="zspace">极空间 (bj-nas)</option>
          <option value="fnos">飞牛 fnOS (zz-nas)</option>
        </select>

        <input
          value={rootDir}
          onChange={(e) => setRootDir(e.target.value)}
          placeholder={
            vendor === "fnos"
              ? "飞牛目录（如 /vol1/Media 或 /vol1/downloads）"
              : "极空间目录（如 /sata11/my/data/Media）"
          }
          className="min-w-60 flex-1 rounded-lg border border-slate-200 px-3 py-1.5 font-mono outline-none focus:border-blue-400"
        />

        <select
          value={maxDepth}
          onChange={(e) => setMaxDepth(Number(e.target.value))}
          className="rounded-lg border border-slate-200 bg-white px-2 py-1.5"
        >
          {[2, 3, 4, 5, 6].map((d) => (
            <option key={d} value={d}>
              深度 {d} 层
            </option>
          ))}
        </select>

        {subMode === "dup" && (
          <label className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2 py-1 text-slate-600">
            <span>≥</span>
            <input
              type="number"
              min={1}
              max={10000}
              value={minSizeMb}
              onChange={(e) => setMinSizeMb(Math.max(1, Number(e.target.value) || 1))}
              className="w-14 bg-transparent text-right outline-none"
            />
            <span>MB</span>
          </label>
        )}

        <button
          type="submit"
          disabled={running || !rootDir.trim()}
          className="inline-flex items-center gap-1 rounded-lg bg-blue-600 px-3.5 py-1.5 font-medium text-white hover:bg-blue-700 disabled:opacity-40"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${running ? "animate-spin" : ""}`} />
          {running ? "扫描中…" : "开始只读扫描"}
        </button>
      </form>

      {/* Media Audit Output */}
      {subMode === "media" && mediaReport && (
        <div className="rounded-2xl border border-slate-200 bg-white p-4 text-xs space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-semibold text-slate-800">
              扫描 {mediaReport.video_folders} 个影片目录（共 {mediaReport.scanned_files} 个文件）
            </span>
            <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
              <span className="rounded-full bg-amber-50 px-2 py-0.5 text-amber-700">
                缺 NFO：{mediaReport.missing_nfo_count}
              </span>
              <span className="rounded-full bg-blue-50 px-2 py-0.5 text-blue-700">
                缺字幕：{mediaReport.missing_subtitle_count}
              </span>
              <span className="rounded-full bg-purple-50 px-2 py-0.5 text-purple-700">
                缺海报：{mediaReport.missing_poster_count}
              </span>
            </div>
          </div>

          {mediaReport.items.length === 0 ? (
            <div className="flex items-center gap-1.5 rounded-xl bg-emerald-50 px-3 py-2 text-emerald-700">
              <CheckCircle2 className="h-4 w-4" />
              所有影片目录元数据、字幕与海报均齐全！
            </div>
          ) : (
            <div className="max-h-80 overflow-y-auto rounded-xl border border-slate-100 divide-y divide-slate-100">
              {mediaReport.items.map((it) => (
                <div key={it.folder} className="flex flex-wrap items-center justify-between gap-2 px-3 py-2">
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-mono font-medium text-slate-800">{it.folder}</div>
                    <div className="truncate text-[11px] text-slate-400">
                      {it.video_count} 个视频 · 示例：{it.sample_video}
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-1 text-[10px]">
                    {it.missing_nfo && (
                      <span className="rounded bg-amber-50 px-1.5 py-0.5 text-amber-700">缺 NFO</span>
                    )}
                    {it.missing_subtitle && (
                      <span className="rounded bg-blue-50 px-1.5 py-0.5 text-blue-700">缺字幕</span>
                    )}
                    {it.missing_poster && (
                      <span className="rounded bg-purple-50 px-1.5 py-0.5 text-purple-700">缺海报</span>
                    )}
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {/* Duplicate Scan Output */}
      {subMode === "dup" && dupReport && (
        <div className="rounded-2xl border border-slate-200 bg-white p-4 text-xs space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-semibold text-slate-800">
              发现 {dupReport.duplicate_groups} 组重复文件（共扫描 {dupReport.scanned_files} 个文件）
            </span>
            <span className="rounded-full bg-amber-50 px-2.5 py-0.5 text-[11px] font-medium text-amber-700">
              预计可释放：{formatBytes(dupReport.total_reclaimable_bytes)}
            </span>
          </div>

          {dupReport.groups.length === 0 ? (
            <div className="flex items-center gap-1.5 rounded-xl bg-emerald-50 px-3 py-2 text-emerald-700">
              <CheckCircle2 className="h-4 w-4" />
              未发现超过 {dupReport.min_size_mb} MB 的重复文件。
            </div>
          ) : (
            <div className="max-h-80 space-y-2 overflow-y-auto">
              {dupReport.groups.map((g, idx) => (
                <div key={`${g.name}-${idx}`} className="rounded-xl border border-slate-100 bg-slate-50/70 p-2.5 space-y-1">
                  <div className="flex items-center justify-between gap-2">
                    <span className="truncate font-semibold text-slate-800">{g.name}</span>
                    <span className="shrink-0 font-mono text-[11px] text-amber-700">
                      单份 {formatBytes(g.size_bytes)} × {g.count}（可省 {formatBytes(g.reclaimable_bytes)}）
                    </span>
                  </div>
                  <ul className="space-y-0.5 pl-2 font-mono text-[11px] text-slate-500">
                    {g.paths.map((p) => (
                      <li key={p} className="truncate">
                        • {p}
                      </li>
                    ))}
                  </ul>
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
