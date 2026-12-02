import {
  BookOpen,
  CheckSquare,
  Copy,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  StickyNote,
} from "lucide-react";
import { useState } from "react";
import { api } from "../../api";
import type { AiInboxPlan, AppSettings, AssetInventoryReport, NasVendor } from "../../types";

interface Props {
  settings: AppSettings | null;
  onToast: (msg: string) => void;
}

export function AssetsAiPanel({ settings, onToast }: Props) {
  // Asset Inventory & Recovery Runbook
  const [invLoading, setInvLoading] = useState(false);
  const [inventory, setInventory] = useState<AssetInventoryReport | null>(null);
  const [savingSticky, setSavingSticky] = useState(false);
  const [savingInvTodo, setSavingInvTodo] = useState(false);

  // Local AI Inbox Planner
  const [vendor, setVendor] = useState<NasVendor>("zspace");
  const [inboxDir, setInboxDir] = useState<string>(
    settings?.nas_drop_dir || "/我的文件/下载"
  );
  const [aiLoading, setAiLoading] = useState(false);
  const [plan, setPlan] = useState<AiInboxPlan | null>(null);
  const [savingPlanTodo, setSavingPlanTodo] = useState(false);

  async function generateInventory() {
    setInvLoading(true);
    try {
      const res = await api.nasAssetInventory();
      setInventory(res);
      onToast("家庭数字资产盘点与应急恢复手册已生成");
    } catch (e) {
      onToast(`生成资产盘点失败：${String(e)}`);
    } finally {
      setInvLoading(false);
    }
  }

  async function saveInventoryToSticky() {
    if (!inventory) return;
    setSavingSticky(true);
    try {
      const dateStr = new Date().toISOString().slice(0, 10);
      await api.createStickyNote({
        title: `家庭数字资产盘点 (${dateStr})`,
        content: inventory.markdown,
        color: "blue",
        pinned: true,
        floating: false,
      });
      onToast("已保存到极空间便签（已置顶）");
    } catch (e) {
      onToast(`保存便签失败：${String(e)}`);
    } finally {
      setSavingSticky(false);
    }
  }

  async function saveInventoryToTodo() {
    if (!inventory) return;
    setSavingInvTodo(true);
    try {
      const dateStr = new Date().toISOString().slice(0, 10);
      await api.createTask({
        title: `核查家庭数字资产与应急恢复手册 (${dateStr})`,
        description: inventory.markdown,
        priority: "normal",
        labels: ["NAS资产", "应急恢复"],
      });
      onToast("已转为待办任务");
    } catch (e) {
      onToast(`创建待办失败：${String(e)}`);
    } finally {
      setSavingInvTodo(false);
    }
  }

  async function runAiInbox() {
    if (!inboxDir.trim()) {
      onToast("请输入收件箱目录路径");
      return;
    }
    setAiLoading(true);
    try {
      const res = await api.nasAiInboxSuggest(vendor, inboxDir.trim());
      setPlan(res);
      onToast(
        res.source === "local_llm"
          ? `内网模型已生成 ${res.suggestions.length} 条归档建议`
          : `本地规则引擎已生成 ${res.suggestions.length} 条归档建议`
      );
    } catch (e) {
      onToast(`收件箱分析失败：${String(e)}`);
    } finally {
      setAiLoading(false);
    }
  }

  async function savePlanToTodo() {
    if (!plan) return;
    setSavingPlanTodo(true);
    try {
      await api.createTask({
        title: `确认并执行收件箱归档（${plan.suggestions.length} 个文件）`,
        description: plan.markdown,
        priority: "normal",
        labels: ["AI收件箱", "NAS整理"],
      });
      onToast("归档建议已转为待办任务");
    } catch (e) {
      onToast(`创建待办失败：${String(e)}`);
    } finally {
      setSavingPlanTodo(false);
    }
  }

  function copyMarkdown(md: string, label: string) {
    void navigator.clipboard.writeText(md);
    onToast(`已复制${label}（Markdown）`);
  }

  const aiEndpoint = settings?.local_ai_endpoint?.trim() || "";

  return (
    <div className="space-y-5">
      {/* Section 1: Asset Inventory & Recovery Runbook */}
      <div className="rounded-2xl border border-slate-200 bg-white p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <div className="flex items-center gap-1.5 text-sm font-semibold text-slate-800">
              <BookOpen className="h-4 w-4 text-blue-600" />
              家庭数字资产盘点 & 应急恢复手册
            </div>
            <p className="text-[11px] text-slate-400">
              并发汇总双机存储池、硬盘数量、Docker 容器/Compose 栈及异地备份映射，一键归档至便签或待办
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {inventory && (
              <>
                <button
                  type="button"
                  onClick={() => copyMarkdown(inventory.markdown, "资产盘点手册")}
                  className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2.5 py-1.5 text-xs text-slate-600 hover:bg-slate-50"
                >
                  <Copy className="h-3.5 w-3.5" />
                  复制手册
                </button>
                <button
                  type="button"
                  disabled={savingSticky}
                  onClick={() => void saveInventoryToSticky()}
                  className="inline-flex items-center gap-1 rounded-lg border border-blue-200 bg-blue-50 px-2.5 py-1.5 text-xs text-blue-700 hover:bg-blue-100 disabled:opacity-50"
                >
                  <StickyNote className="h-3.5 w-3.5" />
                  存为极空间便签
                </button>
                <button
                  type="button"
                  disabled={savingInvTodo}
                  onClick={() => void saveInventoryToTodo()}
                  className="inline-flex items-center gap-1 rounded-lg border border-emerald-200 bg-emerald-50 px-2.5 py-1.5 text-xs text-emerald-700 hover:bg-emerald-100 disabled:opacity-50"
                >
                  <CheckSquare className="h-3.5 w-3.5" />
                  转为待办
                </button>
              </>
            )}
            <button
              type="button"
              disabled={invLoading}
              onClick={() => void generateInventory()}
              className="inline-flex items-center gap-1 rounded-lg bg-blue-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-blue-700 disabled:opacity-50"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${invLoading ? "animate-spin" : ""}`} />
              {invLoading ? "盘点中…" : "生成资产盘点报告"}
            </button>
          </div>
        </div>

        {inventory ? (
          <div className="space-y-3">
            <div className="flex flex-wrap gap-2 text-xs">
              <span className="rounded-lg bg-slate-100 px-2.5 py-1 text-slate-700">
                极空间容器：<strong>{inventory.zspace_containers}</strong> · Compose：
                <strong>{inventory.zspace_composes}</strong>
              </span>
              <span className="rounded-lg bg-slate-100 px-2.5 py-1 text-slate-700">
                飞牛容器：<strong>{inventory.fnos_containers}</strong> · Compose：
                <strong>{inventory.fnos_composes}</strong>
              </span>
              <span className="rounded-lg bg-blue-50 px-2.5 py-1 text-blue-700">
                异地备份映射：<strong>{inventory.backup_pairs}</strong> 组
              </span>
            </div>
            <pre className="max-h-80 overflow-auto rounded-xl border border-slate-200 bg-slate-50 p-3 text-[11px] leading-relaxed text-slate-700 whitespace-pre-wrap">
              {inventory.markdown}
            </pre>
          </div>
        ) : (
          <div className="rounded-xl bg-slate-50 px-3 py-4 text-center text-xs text-slate-400">
            点击右上角「生成资产盘点报告」，自动抓取双机硬件、Docker 服务与异地备份映射，生成可保存的 Markdown 应急手册。
          </div>
        )}
      </div>

      {/* Section 2: Family AI Inbox (LAN-only Local LLM) */}
      <div className="rounded-2xl border border-slate-200 bg-white p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <div className="flex items-center gap-1.5 text-sm font-semibold text-slate-800">
              <Sparkles className="h-4 w-4 text-violet-600" />
              家庭 AI 收件箱归档建议
              <span className="inline-flex items-center gap-1 rounded-full bg-emerald-50 px-2 py-0.5 text-[10px] font-medium text-emerald-700">
                <ShieldCheck className="h-3 w-3" />
                仅限内网 · 只读出计划
              </span>
            </div>
            <p className="text-[11px] text-slate-400">
              {aiEndpoint
                ? `已配置内网本地模型：${aiEndpoint}（${settings?.local_ai_model || "qwen2.5:7b"}），文件名与元数据不出局域网`
                : "未配置内网本地 AI（可在「设置 → 通用」填写 RTX 3060 Ollama 地址），当前将自动使用本地规则引擎"}
            </p>
          </div>
          {plan && (
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => copyMarkdown(plan.markdown, "归档计划")}
                className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2.5 py-1.5 text-xs text-slate-600 hover:bg-slate-50"
              >
                <Copy className="h-3.5 w-3.5" />
                复制计划
              </button>
              <button
                type="button"
                disabled={savingPlanTodo}
                onClick={() => void savePlanToTodo()}
                className="inline-flex items-center gap-1 rounded-lg border border-emerald-200 bg-emerald-50 px-2.5 py-1.5 text-xs text-emerald-700 hover:bg-emerald-100 disabled:opacity-50"
              >
                <CheckSquare className="h-3.5 w-3.5" />
                转为待办
              </button>
            </div>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-2 text-xs">
          <select
            value={vendor}
            onChange={(e) => {
              const v = e.target.value as NasVendor;
              setVendor(v);
              setInboxDir(
                v === "fnos"
                  ? settings?.fnos_drop_dir || "/vol1/1000/Downloads"
                  : settings?.nas_drop_dir || "/我的文件/下载"
              );
            }}
            className="rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs"
          >
            <option value="zspace">极空间 (bj-nas)</option>
            <option value="fnos">飞牛 fnOS (zz-nas)</option>
          </select>
          <input
            type="text"
            value={inboxDir}
            onChange={(e) => setInboxDir(e.target.value)}
            placeholder="输入待整理的收件箱目录路径"
            className="min-w-56 flex-1 rounded-lg border border-slate-200 px-3 py-1.5 text-xs"
          />
          <button
            type="button"
            disabled={aiLoading}
            onClick={() => void runAiInbox()}
            className="inline-flex items-center gap-1 rounded-lg bg-violet-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-violet-700 disabled:opacity-50"
          >
            <Sparkles className={`h-3.5 w-3.5 ${aiLoading ? "animate-spin" : ""}`} />
            {aiLoading ? "分析中…" : "AI 建议归档"}
          </button>
        </div>

        {plan && (
          <div className="space-y-2.5">
            <div className="flex flex-wrap items-center gap-2 text-[11px]">
              <span
                className={`rounded-full px-2 py-0.5 font-medium ${
                  plan.source === "local_llm"
                    ? "bg-violet-50 text-violet-700"
                    : "bg-slate-100 text-slate-600"
                }`}
              >
                {plan.source === "local_llm"
                  ? `本地大模型${plan.model ? ` (${plan.model})` : ""}`
                  : "本地规则引擎"}
              </span>
              {plan.note && <span className="text-slate-500">{plan.note}</span>}
            </div>

            {plan.suggestions.length > 0 ? (
              <div className="overflow-x-auto rounded-xl border border-slate-200">
                <table className="w-full text-left text-xs">
                  <thead className="bg-slate-50 text-[11px] text-slate-500">
                    <tr>
                      <th className="px-3 py-2 font-medium">原文件</th>
                      <th className="px-3 py-2 font-medium">分类</th>
                      <th className="px-3 py-2 font-medium">建议归档目录</th>
                      <th className="px-3 py-2 font-medium">标签</th>
                      <th className="px-3 py-2 font-medium">建议理由</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-slate-100">
                    {plan.suggestions.map((s, idx) => (
                      <tr key={`${s.original_name}-${idx}`} className="hover:bg-slate-50/70">
                        <td className="px-3 py-2 font-mono text-[11px] text-slate-800">
                          {s.original_name}
                          {s.suggested_name && s.suggested_name !== s.original_name && (
                            <div className="text-[10px] text-violet-600">
                              → {s.suggested_name}
                            </div>
                          )}
                        </td>
                        <td className="px-3 py-2">
                          <span className="rounded bg-slate-100 px-1.5 py-0.5 text-[11px] text-slate-700">
                            {s.category}
                          </span>
                        </td>
                        <td className="px-3 py-2 font-mono text-[11px] text-blue-700">
                          {s.suggested_dir}
                        </td>
                        <td className="px-3 py-2">
                          <div className="flex flex-wrap gap-1">
                            {s.tags.map((t) => (
                              <span
                                key={t}
                                className="rounded-full bg-violet-50 px-1.5 py-0.5 text-[10px] text-violet-700"
                              >
                                #{t}
                              </span>
                            ))}
                          </div>
                        </td>
                        <td className="px-3 py-2 text-[11px] text-slate-500">{s.reason}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ) : (
              <div className="rounded-xl bg-slate-50 px-3 py-4 text-center text-xs text-slate-400">
                该收件箱目录暂无可分析文件。
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
