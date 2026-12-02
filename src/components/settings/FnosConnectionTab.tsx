import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Check,
  Copy,
  ExternalLink,
  HardDrive,
  KeyRound,
  LogOut,
  RefreshCw,
  Stethoscope,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api } from "../../api";
import type {
  AppSettings,
  FnosAuthStatus,
  FnosOAuthStart,
  FnosScheme,
  NasDoctorReport,
} from "../../types";

interface Props {
  settings: AppSettings;
  busy: boolean;
  setMsg: (msg: string) => void;
  saveSettingsPatch: (
    updater: (cur: AppSettings) => AppSettings,
    successMsg?: string
  ) => Promise<AppSettings | null>;
}

export function FnosConnectionTab({
  settings,
  busy,
  setMsg,
  saveSettingsPatch,
}: Props) {
  const [host, setHost] = useState(settings.fnos_host ?? "");
  const [port, setPort] = useState(String(settings.fnos_port ?? 5666));
  const [scheme, setScheme] = useState<FnosScheme>(settings.fnos_scheme ?? "auto");
  const [profile, setProfile] = useState(settings.fnos_profile ?? "home");
  const [allowHttp, setAllowHttp] = useState(Boolean(settings.fnos_allow_insecure_http));
  const [tlsInsecure, setTlsInsecure] = useState(Boolean(settings.fnos_tls_insecure));
  const [dropDir, setDropDir] = useState(settings.fnos_drop_dir ?? "");

  const [status, setStatus] = useState<FnosAuthStatus | null>(null);
  const [checking, setChecking] = useState(false);
  const [startingAuth, setStartingAuth] = useState(false);
  const [oauthStart, setOauthStart] = useState<FnosOAuthStart | null>(null);
  const [codeInput, setCodeInput] = useState("");
  const [submittingCode, setSubmittingCode] = useState(false);
  const [copiedUrl, setCopiedUrl] = useState(false);
  const [diagnosing, setDiagnosing] = useState(false);
  const [doctorReport, setDoctorReport] = useState<NasDoctorReport | null>(null);

  useEffect(() => {
    setHost(settings.fnos_host ?? "");
    setPort(String(settings.fnos_port ?? 5666));
    setScheme(settings.fnos_scheme ?? "auto");
    setProfile(settings.fnos_profile ?? "home");
    setAllowHttp(Boolean(settings.fnos_allow_insecure_http));
    setTlsInsecure(Boolean(settings.fnos_tls_insecure));
    setDropDir(settings.fnos_drop_dir ?? "");
  }, [settings]);

  const refreshStatus = useCallback(async () => {
    setChecking(true);
    try {
      const st = await api.fnosAuthStatus();
      setStatus(st);
    } catch (e) {
      setStatus({
        logged_in: false,
        profile,
        host: host || null,
        port: Number(port) || 5666,
        scheme,
        error: String(e),
      });
    } finally {
      setChecking(false);
    }
  }, [host, port, profile, scheme]);

  useEffect(() => {
    void refreshStatus();
  }, []);

  const parsedPort = Math.max(1, Math.min(65535, Number(port) || 5666));
  const dirty =
    host.trim() !== (settings.fnos_host ?? "") ||
    parsedPort !== (settings.fnos_port ?? 5666) ||
    scheme !== (settings.fnos_scheme ?? "auto") ||
    (profile.trim() || "home") !== (settings.fnos_profile ?? "home") ||
    allowHttp !== Boolean(settings.fnos_allow_insecure_http) ||
    tlsInsecure !== Boolean(settings.fnos_tls_insecure) ||
    dropDir.trim() !== (settings.fnos_drop_dir ?? "");

  async function saveFnosConfig(): Promise<boolean> {
    const saved = await saveSettingsPatch(
      (cur) => ({
        ...cur,
        fnos_host: host.trim() || null,
        fnos_port: parsedPort,
        fnos_scheme: scheme,
        fnos_profile: profile.trim() || "home",
        fnos_allow_insecure_http: allowHttp,
        fnos_tls_insecure: tlsInsecure,
        fnos_drop_dir: dropDir.trim() || null,
      }),
      "飞牛 fnOS 连接配置已保存"
    );
    return Boolean(saved);
  }

  async function handleStartOAuth() {
    if (!host.trim()) {
      setMsg("请先填写飞牛 NAS 主机地址（局域网 IP 或飞牛 Connect 域名）");
      return;
    }
    if (dirty) {
      const ok = await saveFnosConfig();
      if (!ok) return;
    }
    setStartingAuth(true);
    setMsg("");
    try {
      const res = await api.fnosAuthStart();
      setOauthStart(res);
      setCodeInput("");
      try {
        await openUrl(res.authorization_url);
        setMsg("已在浏览器打开飞牛授权页，登录确认后请复制一次性授权码粘贴到下方");
      } catch {
        setMsg("已生成飞牛授权链接，请点击复制并在浏览器打开完成授权");
      }
    } catch (e) {
      setMsg(`生成飞牛授权链接失败：${String(e)}`);
    } finally {
      setStartingAuth(false);
    }
  }

  async function handleExchangeCode(e: React.FormEvent) {
    e.preventDefault();
    const clean = codeInput.trim();
    if (!clean) return;
    setSubmittingCode(true);
    setMsg("");
    try {
      const nextStatus = await api.fnosAuthExchangeCode(clean);
      setStatus(nextStatus);
      setCodeInput("");
      setOauthStart(null);
      setMsg(
        nextStatus.logged_in
          ? `飞牛 fnOS 授权成功${nextStatus.device_name ? `（${nextStatus.device_name}）` : ""}`
          : `授权码已提交，但探测状态异常：${nextStatus.error ?? "请重试"}`
      );
    } catch (err) {
      setMsg(`飞牛授权码兑换失败：${String(err)}`);
    } finally {
      setSubmittingCode(false);
    }
  }

  async function handleLogout() {
    try {
      await api.fnosLogout();
      setOauthStart(null);
      setCodeInput("");
      await refreshStatus();
      setMsg("已退出当前飞牛 fnOS 登录会话");
    } catch (e) {
      setMsg(`退出飞牛登录失败：${String(e)}`);
    }
  }

  async function handleDoctor() {
    if (dirty) {
      const ok = await saveFnosConfig();
      if (!ok) return;
    }
    setDiagnosing(true);
    setDoctorReport(null);
    try {
      const report = await api.fnosDoctor();
      setDoctorReport(report);
      if (report.ok) {
        await refreshStatus();
        setMsg(`飞牛连接正常（延迟 ${report.latency_ms} ms）`);
      } else {
        setMsg(`飞牛连接诊断异常：${report.error ?? "未知错误"}`);
      }
    } catch (e) {
      setMsg(`诊断失败：${String(e)}`);
    } finally {
      setDiagnosing(false);
    }
  }

  async function copyAuthUrl() {
    if (!oauthStart) return;
    try {
      await navigator.clipboard.writeText(oauthStart.authorization_url);
      setCopiedUrl(true);
      window.setTimeout(() => setCopiedUrl(false), 1600);
    } catch {
      // ignore clipboard errors
    }
  }

  return (
    <div className="space-y-3.5 text-xs">
      {/* Status Banner */}
      <div className="rounded-xl border border-slate-200 bg-slate-50/70 p-3.5 space-y-2">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <HardDrive className="h-4 w-4 text-indigo-600" />
            <span className="font-semibold text-slate-900">飞牛 fnOS 连接状态</span>
            <span
              className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                status?.logged_in
                  ? "bg-emerald-50 text-emerald-700"
                  : "bg-slate-200/80 text-slate-600"
              }`}
            >
              {checking ? "检测中…" : status?.logged_in ? "已授权连接" : "未连接"}
            </span>
          </div>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              disabled={checking}
              onClick={() => void refreshStatus()}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-200 bg-white px-2 py-1 text-[11px] text-slate-600 hover:bg-slate-50 disabled:opacity-50"
            >
              <RefreshCw className={`h-3 w-3 ${checking ? "animate-spin" : ""}`} />
              刷新
            </button>
            <button
              type="button"
              disabled={diagnosing}
              onClick={() => void handleDoctor()}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-200 bg-white px-2 py-1 text-[11px] text-slate-600 hover:bg-slate-50 disabled:opacity-50"
            >
              <Stethoscope className="h-3 w-3" />
              {diagnosing ? "诊断中…" : "连接诊断"}
            </button>
            {status?.logged_in && (
              <button
                type="button"
                onClick={() => void handleLogout()}
                className="inline-flex items-center gap-1 rounded-lg border border-red-200 bg-white px-2 py-1 text-[11px] text-red-600 hover:bg-red-50"
              >
                <LogOut className="h-3 w-3" />
                退出
              </button>
            )}
          </div>
        </div>
        <div className="text-[11px] text-slate-500">
          {status?.logged_in ? (
            <span>
              设备：{status.device_name || status.host || "-"}
              {status.trim_version ? ` · fnOS ${status.trim_version}` : ""}
              {" · "}Profile: <code className="font-mono">{status.profile}</code>
            </span>
          ) : (
            <span>{status?.error || "填写主机地址并完成两段式 OAuth 授权后，即可在工具箱顶部切换到飞牛 fnOS。"}</span>
          )}
        </div>
        {doctorReport && (
          <div
            className={`rounded-lg px-2.5 py-1.5 text-[11px] ${
              doctorReport.ok
                ? "bg-emerald-50 text-emerald-700"
                : "bg-amber-50 text-amber-700"
            }`}
          >
            {doctorReport.ok
              ? `诊断通过：${doctorReport.effective_host ?? "-"} · 延迟 ${doctorReport.latency_ms} ms`
              : `诊断失败：${doctorReport.error ?? "请检查网络与授权"}`}
          </div>
        )}
      </div>

      {/* Connection Settings */}
      <div className="rounded-xl border border-slate-200 bg-white p-3.5 space-y-2.5">
        <div className="flex items-center justify-between">
          <span className="font-semibold text-slate-800">主机与连接参数</span>
          <button
            type="button"
            disabled={busy || !dirty}
            onClick={() => void saveFnosConfig()}
            className="rounded-lg bg-indigo-600 px-3 py-1 text-[11px] font-medium text-white hover:bg-indigo-700 disabled:opacity-40"
          >
            {busy ? "保存中…" : dirty ? "保存配置" : "已保存"}
          </button>
        </div>

        <div className="grid grid-cols-1 gap-2 sm:grid-cols-4">
          <label className="sm:col-span-2 space-y-1">
            <span className="text-[11px] text-slate-500">主机地址（IP 或飞牛 Connect 域名）</span>
            <input
              value={host}
              onChange={(e) => setHost(e.target.value)}
              placeholder="192.168.1.100 或 xxx.fnos.net"
              className="w-full rounded-lg border border-slate-200 px-2.5 py-1.5 text-xs outline-none focus:border-indigo-400"
            />
          </label>
          <label className="space-y-1">
            <span className="text-[11px] text-slate-500">端口</span>
            <input
              type="number"
              min={1}
              max={65535}
              value={port}
              onChange={(e) => setPort(e.target.value)}
              className="w-full rounded-lg border border-slate-200 px-2.5 py-1.5 text-xs outline-none focus:border-indigo-400"
            />
          </label>
          <label className="space-y-1">
            <span className="text-[11px] text-slate-500">协议</span>
            <select
              value={scheme}
              onChange={(e) => setScheme(e.target.value as FnosScheme)}
              className="w-full rounded-lg border border-slate-200 bg-white px-2 py-1.5 text-xs outline-none focus:border-indigo-400"
            >
              <option value="auto">自动 (auto)</option>
              <option value="http">HTTP</option>
              <option value="https">HTTPS</option>
            </select>
          </label>
        </div>

        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
          <label className="space-y-1">
            <span className="text-[11px] text-slate-500">Profile 名称</span>
            <input
              value={profile}
              onChange={(e) => setProfile(e.target.value)}
              placeholder="home"
              className="w-full rounded-lg border border-slate-200 px-2.5 py-1.5 text-xs outline-none focus:border-indigo-400"
            />
          </label>
          <label className="space-y-1">
            <span className="text-[11px] text-slate-500">默认文件/下载目录（/vol1/...）</span>
            <input
              value={dropDir}
              onChange={(e) => setDropDir(e.target.value)}
              placeholder="/vol1/downloads"
              className="w-full rounded-lg border border-slate-200 px-2.5 py-1.5 font-mono text-xs outline-none focus:border-indigo-400"
            />
          </label>
        </div>

        <div className="flex flex-wrap items-center gap-4 pt-0.5 text-[11px] text-slate-600">
          <label className="inline-flex cursor-pointer items-center gap-1.5">
            <input
              type="checkbox"
              checked={allowHttp}
              onChange={(e) => setAllowHttp(e.target.checked)}
              className="accent-indigo-600"
            />
            允许明文 HTTP 连接（局域网 5666 端口常用）
          </label>
          <label className="inline-flex cursor-pointer items-center gap-1.5">
            <input
              type="checkbox"
              checked={tlsInsecure}
              onChange={(e) => setTlsInsecure(e.target.checked)}
              className="accent-indigo-600"
            />
            忽略自签 HTTPS 证书校验
          </label>
          <label className="inline-flex cursor-pointer items-center gap-1.5 text-amber-700">
            <input
              type="checkbox"
              checked={settings.fnos_read_only ?? true}
              onChange={(e) => {
                const checked = e.target.checked;
                void saveSettingsPatch(
                  (cur) => ({ ...cur, fnos_read_only: checked }),
                  checked ? "已开启飞牛 fnOS 只读巡检保护" : "已放开飞牛 fnOS 写操作权限"
                );
              }}
              className="accent-amber-600"
            />
            只读巡检模式（拦截写操作）
          </label>
        </div>
      </div>

      {/* Two-step OAuth2 PKCE Authorization */}
      <div className="rounded-xl border border-indigo-200/80 bg-indigo-50/40 p-3.5 space-y-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 font-semibold text-indigo-950">
            <KeyRound className="h-3.5 w-3.5 text-indigo-600" />
            两段式 OAuth2 授权登录（不保存明文密码）
          </div>
          <button
            type="button"
            disabled={startingAuth || !host.trim()}
            onClick={() => void handleStartOAuth()}
            className="inline-flex items-center gap-1 rounded-lg bg-indigo-600 px-3 py-1 text-[11px] font-medium text-white hover:bg-indigo-700 disabled:opacity-40"
          >
            <ExternalLink className="h-3 w-3" />
            {startingAuth ? "生成中…" : "1. 生成授权链接并打开"}
          </button>
        </div>

        {oauthStart && (
          <div className="flex items-center gap-1.5 rounded-lg border border-indigo-200 bg-white px-2.5 py-1.5">
            <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-slate-600">
              {oauthStart.authorization_url}
            </span>
            <button
              type="button"
              onClick={() => void copyAuthUrl()}
              className="inline-flex shrink-0 items-center gap-1 rounded border border-slate-200 px-2 py-0.5 text-[11px] text-slate-600 hover:bg-slate-50"
            >
              {copiedUrl ? <Check className="h-3 w-3 text-emerald-600" /> : <Copy className="h-3 w-3" />}
              {copiedUrl ? "已复制" : "复制链接"}
            </button>
          </div>
        )}

        <form onSubmit={handleExchangeCode} className="flex items-center gap-2">
          <input
            value={codeInput}
            onChange={(e) => setCodeInput(e.target.value)}
            placeholder="2. 粘贴浏览器授权成功后显示的一次性 code（5 分钟有效）"
            className="min-w-0 flex-1 rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 font-mono text-xs outline-none focus:border-indigo-400"
          />
          <button
            type="submit"
            disabled={submittingCode || !codeInput.trim()}
            className="shrink-0 rounded-lg bg-emerald-600 px-3 py-1.5 text-[11px] font-medium text-white hover:bg-emerald-700 disabled:opacity-40"
          >
            {submittingCode ? "验证中…" : "完成授权"}
          </button>
        </form>
      </div>
    </div>
  );
}
