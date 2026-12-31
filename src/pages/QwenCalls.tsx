import { Fragment, useCallback, useEffect, useRef, useState } from "react";
import { motion } from "motion/react";
import { Activity, ChevronRight, FileText, ScrollText, Sparkles, Workflow } from "lucide-react";

import { PageHeader } from "@/components/layout/PageHeader";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { useDashboard } from "@/hooks/useDashboard";
import { getComfyCallLogs, getQwenCallLogs, getQwenPrompt, openServiceLog } from "@/lib/tauri";
import { cn, formatClock, normalizeError } from "@/lib/utils";
import type { ComfyCallLogsDto, ComfyCallRecord, QwenCallLogsDto, QwenCallRecord } from "@/types";

/** 调用记录轮询间隔（毫秒） */
const POLL_INTERVAL_MS = 3000;

/** 毫秒耗时 → 紧凑文本（小于 1 秒显示 ms，否则显示 s） */
function formatMs(ms: number): string {
  if (!Number.isFinite(ms)) return "—";
  if (ms >= 1000) return `${(ms / 1000).toFixed(2)} s`;
  return `${Math.round(ms)} ms`;
}

/** token/s → 文本，缺失时显示破折号 */
function formatTps(tps: number | null): string {
  return tps == null ? "—" : `${tps.toFixed(1)} tok/s`;
}

/** 整数 → 千分位文本（如 1234567 → 1,234,567） */
function formatCount(n: number): string {
  return n.toLocaleString("en-US");
}

/** 大数 → 紧凑文本（如 180008 → 180K，1234567 → 1.23M），用于柱状图数值标签 */
function compactCount(n: number): string {
  if (n >= 1_000_000_000) return `${(n / 1_000_000_000).toFixed(2)}B`;
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(n >= 10_000_000 ? 1 : 2)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(n >= 100_000 ? 0 : 1)}K`;
  return String(n);
}

/** Date → 本地日期键 YYYY-MM-DD */
function localDateKey(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

/** 最近 n 天（含今天）的本地日期键，升序 */
function recentDayKeys(n: number): string[] {
  const out: string[] = [];
  const today = new Date();
  today.setHours(12, 0, 0, 0);
  for (let i = n - 1; i >= 0; i -= 1) {
    const d = new Date(today);
    d.setDate(today.getDate() - i);
    out.push(localDateKey(d));
  }
  return out;
}

/** 最近 n 个月（含本月）的月份键 YYYY-MM，升序 */
function recentMonthKeys(n: number): string[] {
  const out: string[] = [];
  const now = new Date();
  for (let i = n - 1; i >= 0; i -= 1) {
    const d = new Date(now.getFullYear(), now.getMonth() - i, 1);
    out.push(`${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`);
  }
  return out;
}

/** 解析后的一条对话消息（来自模型实际收到的 ChatML 文本） */
interface ChatMessage {
  role: string;
  content: string;
}

/**
 * 把 llama-server 记录的 ChatML 提示词文本解析为调用方发送的消息列表。
 * 按 `<|im_start|>role` 分段并去除尾部 `<|im_end|>` 标记；不含 ChatML 标记时返回空数组。
 */
function parseChatMessages(text: string): ChatMessage[] {
  const re = /<\|im_start\|>[ \t]*([^\r\n]+)\r?\n/g;
  const starts = [...text.matchAll(re)];
  if (starts.length === 0) return [];
  const out: ChatMessage[] = [];
  for (let i = 0; i < starts.length; i += 1) {
    const m = starts[i];
    const contentStart = (m.index ?? 0) + m[0].length;
    const contentEnd = i + 1 < starts.length ? (starts[i + 1].index ?? text.length) : text.length;
    const content = text
      .slice(contentStart, contentEnd)
      .replace(/<\|im_end\|>\s*$/, "")
      .trim();
    out.push({ role: m[1].trim().toLowerCase(), content });
  }
  return out;
}

/** 消息角色 → 徽标配色类名 */
function roleBadgeClass(role: string): string {
  switch (role) {
    case "user":
      return "bg-[var(--accent-soft)] text-[var(--accent)]";
    case "assistant":
      return "bg-[var(--success-soft)] text-[var(--success)]";
    case "tool":
      return "bg-[var(--warning-soft)] text-[var(--warning)]";
    case "system":
      return "bg-[var(--surface-hover)] text-ink-2";
    default:
      return "bg-[var(--surface-hover)] text-ink-3";
  }
}

/** 生成一条 Qwen 记录的稳定 key（轮询刷新时新记录插到最前，索引会变，需用内容特征定位） */
function qwenRowKey(r: QwenCallRecord): string {
  return `${r.atMs ?? "na"}-${r.totalTokens}-${Math.round(r.totalMs)}`;
}

/** ComfyUI 执行状态 → Badge 色调 */
function comfyStatusTone(status: string): "success" | "danger" | "warning" | "muted" {
  switch (status) {
    case "success":
      return "success";
    case "error":
      return "danger";
    case "interrupted":
      return "warning";
    default:
      return "muted";
  }
}

/** ComfyUI 执行状态 → i18n 键（未知状态回退为 unknown） */
function comfyStatusKey(status: string): string {
  return status === "success" || status === "error" || status === "interrupted"
    ? `comfy.status.${status}`
    : "comfy.status.unknown";
}

/** 概览条中的单个统计格 */
function StatCell({ label, value, hint }: { label: string; value: string; hint: string }) {
  return (
    <div className="min-w-0 flex-1 px-4 py-3">
      <p className="text-[10.5px] font-semibold uppercase tracking-[0.08em] text-ink-3">{label}</p>
      <p className="mt-1 truncate font-mono text-[17px] font-semibold text-ink tabular">{value}</p>
      <p className="mt-0.5 truncate text-[11px] text-ink-3">{hint}</p>
    </div>
  );
}

/** 可展开行左侧的箭头占位（无详情时保持缩进对齐） */
function ExpandChevron({ open, canExpand }: { open: boolean; canExpand: boolean }) {
  if (!canExpand) return <span className="inline-block size-3.5 shrink-0" />;
  return (
    <ChevronRight
      className={cn(
        "size-3.5 shrink-0 text-ink-3 transition-transform duration-150",
        open && "rotate-90",
      )}
    />
  );
}

/** 底部数据来源说明条 */
function SourceFoot({ text }: { text: string }) {
  return (
    <div className="border-t border-[var(--divider)] px-4 py-2.5">
      <p className="truncate font-mono text-[11px] text-ink-3" title={text}>
        {text}
      </p>
    </div>
  );
}

/**
 * 调用记录页面：顶部切换 Qwen4 大模型 / ComfyUI 工作流，
 * 两个面板各自每 3 秒轮询刷新真实调用记录。
 */
export function QwenCalls() {
  const { t } = useDashboard();
  const [tab, setTab] = useState<"qwen" | "comfy">("qwen");
  const tabs: Array<{ key: "qwen" | "comfy"; labelKey: string }> = [
    { key: "qwen", labelKey: "calls.tab.qwen" },
    { key: "comfy", labelKey: "calls.tab.comfy" },
  ];

  return (
    <>
      <PageHeader
        title={t("calls.title")}
        description={t("calls.desc")}
        actions={
          <Button
            variant="outline"
            size="sm"
            title={t("calls.openLogTitle")}
            onClick={() => void openServiceLog(tab === "qwen" ? "qwen4" : "comfyui").catch(() => {})}
          >
            <FileText className="size-3.5" />
            {t("calls.openLog")}
          </Button>
        }
      />

      <div className="space-y-3">
        {/* 服务切换（Qwen4 / ComfyUI） */}
        <div className="surface-2 inline-flex rounded-[10px] p-0.5">
          {tabs.map((item) => (
            <button
              key={item.key}
              type="button"
              onClick={() => setTab(item.key)}
              className={cn(
                "relative rounded-[8px] px-3.5 py-1.5 text-[12px] font-semibold tracking-wide transition-colors",
                tab === item.key ? "text-[#0b1020]" : "text-ink-2 hover:text-ink",
              )}
            >
              {tab === item.key && (
                <motion.span
                  layoutId="calls-tab-pill"
                  className="absolute inset-0 rounded-[8px] bg-[var(--accent)]"
                  transition={{ type: "spring", stiffness: 420, damping: 34 }}
                />
              )}
              <span className="relative z-10">{t(item.labelKey)}</span>
            </button>
          ))}
        </div>

        {tab === "qwen" ? <QwenPanel /> : <ComfyPanel />}
      </div>
    </>
  );
}

/**
 * Qwen4 面板：解析 llama-server 运行日志中的 slot print_timing 记录，
 * 展示每次请求的提示词 / 生成 token 数、耗时与速度，点击行可展开完整提示词。
 */
function QwenPanel() {
  const { t } = useDashboard();
  const [data, setData] = useState<QwenCallLogsDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  // 已展开提示词的记录 key 集合
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  // 按需加载的完整提示词：key 为记录 key，值为加载中 / 文本 / 错误
  const [fullPrompts, setFullPrompts] = useState<
    Record<string, { loading?: boolean; text?: string; error?: string }>
  >({});
  // 累计生成 tokens 柱状图的时间粒度：按天（近 7 天）/ 按月（近 6 个月）
  const [usageRange, setUsageRange] = useState<"day" | "month">("day");
  // 每条记录的提示词展示方式：messages（解析后的调用方消息，默认）/ raw（原始 ChatML 文本）
  const [promptView, setPromptView] = useState<Record<string, "messages" | "raw">>({});
  // 单条消息的展开 / 收起覆盖状态（key 为 `${记录key}:${消息序号}`）
  const [msgOpen, setMsgOpen] = useState<Record<string, boolean>>({});
  // 组件是否仍挂载（避免卸载后异步 setState）
  const aliveRef = useRef(true);

  /** 拉取调用记录；首次加载失败才展示错误，轮询失败保留上次数据 */
  const load = useCallback(async (initial: boolean) => {
    try {
      const next = await getQwenCallLogs();
      if (!aliveRef.current) return;
      setData(next);
      setError(null);
    } catch (err) {
      if (!aliveRef.current) return;
      if (initial) setError(normalizeError(err).message);
    } finally {
      if (aliveRef.current && initial) setLoading(false);
    }
  }, []);

  // 挂载时立即加载，之后每 3 秒轮询一次
  useEffect(() => {
    aliveRef.current = true;
    void load(true);
    const timer = window.setInterval(() => void load(false), POLL_INTERVAL_MS);
    return () => {
      aliveRef.current = false;
      window.clearInterval(timer);
    };
  }, [load]);

  const records = data?.records ?? [];
  const latest = records[0] ?? null;
  const totals = data?.totals ?? null;

  // 柱状图数据：按天取近 7 天，按月取近 6 个月（缺失时段补 0，保证坐标轴连续）
  const usageKeys = usageRange === "day" ? recentDayKeys(7) : recentMonthKeys(6);
  const usageLookup = new Map(
    (usageRange === "day" ? (data?.daily ?? []) : (data?.monthly ?? [])).map((bucket) => [
      bucket.period,
      bucket,
    ]),
  );
  const usageBars = usageKeys.map((key) => {
    const bucket = usageLookup.get(key);
    return {
      key,
      generated: bucket?.generatedTokens ?? 0,
      prompt: bucket?.promptTokens ?? 0,
      requests: bucket?.requests ?? 0,
    };
  });
  const usageMax = Math.max(1, ...usageBars.map((bar) => bar.generated));
  const usageTotal = usageBars.reduce((sum, bar) => sum + bar.generated, 0);
  // 有统计记录的最早日期：用于提示统计起点（更早的日期没有可回溯的历史用量）
  const firstUsageDate = (data?.daily ?? []).reduce<string | null>(
    (min, bucket) => (min == null || bucket.period < min ? bucket.period : min),
    null,
  );

  /** 按提示词文件名从后端读取完整提示词（仅在展开被截断的记录时触发） */
  const loadFullPrompt = useCallback(async (key: string, file: string) => {
    setFullPrompts((prev) => ({ ...prev, [key]: { loading: true } }));
    try {
      const text = await getQwenPrompt(file);
      if (!aliveRef.current) return;
      setFullPrompts((prev) => ({ ...prev, [key]: { text } }));
    } catch (err) {
      if (!aliveRef.current) return;
      setFullPrompts((prev) => ({
        ...prev,
        [key]: { error: normalizeError(err).message },
      }));
    }
  }, []);

  /** 切换某条记录的提示词展开 / 收起；展开被截断的记录时自动加载完整提示词 */
  const togglePrompt = (r: QwenCallRecord) => {
    const key = qwenRowKey(r);
    const willExpand = !expanded.has(key);
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
    if (willExpand && r.promptTruncated && r.promptFile && !fullPrompts[key]) {
      void loadFullPrompt(key, r.promptFile);
    }
  };

  return (
    <div className="space-y-3">
      {/* 累计生成 tokens：图标 + 大数字 + 按天/按月柱状图 */}
      <motion.div
        initial={{ opacity: 0, y: 4 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.2 }}
      >
        <Card className="p-4 sm:p-5">
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div className="flex min-w-0 items-center gap-3">
              <span className="flex size-10 shrink-0 items-center justify-center rounded-[12px] bg-[var(--accent-soft)] text-[var(--accent)]">
                <Sparkles className="size-5" strokeWidth={1.9} />
              </span>
              <div className="min-w-0">
                <div className="text-[10.5px] font-semibold uppercase tracking-[0.08em] text-ink-3">
                  {t("calls.usage.title")}
                </div>
                <div className="mt-0.5 flex flex-wrap items-baseline gap-2">
                  <span className="font-mono text-[28px] font-semibold leading-none text-ink tabular">
                    {formatCount(totals?.generatedTokens ?? 0)}
                  </span>
                  <span className="text-[11px] text-ink-3">tokens</span>
                </div>
                <div className="mt-1 text-[11px] text-ink-3">
                  {t("calls.usage.sub", {
                    prompt: formatCount(totals?.promptTokens ?? 0),
                    requests: formatCount(totals?.requests ?? 0),
                  })}
                </div>
              </div>
            </div>
            <div className="inline-flex items-center gap-0.5 rounded-[9px] bg-[var(--surface-tertiary)] p-0.5">
              {(["day", "month"] as const).map((range) => (
                <button
                  key={range}
                  type="button"
                  onClick={() => setUsageRange(range)}
                  className={cn(
                    "rounded-[7px] px-3 py-1.5 text-[12px] font-medium transition-colors",
                    usageRange === range
                      ? "bg-[var(--accent)] font-semibold text-[#0b1020]"
                      : "text-ink-2 hover:bg-[var(--surface-hover)] hover:text-ink",
                  )}
                >
                  {t(range === "day" ? "calls.usage.day" : "calls.usage.month")}
                </button>
              ))}
            </div>
          </div>

          <div className="mt-4">
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2 text-[11px] text-ink-3">
              <span className="inline-flex items-center gap-1.5">
                <Activity className="size-3" />
                {t(usageRange === "day" ? "calls.usage.dayRange" : "calls.usage.monthRange")}
              </span>
              {usageTotal > 0 && (
                <span>{t("calls.usage.rangeTotal", { n: formatCount(usageTotal) })}</span>
              )}
            </div>
            <div className="flex h-32 items-end gap-1.5 sm:gap-2">
              {usageBars.map((bar) => {
                const pct =
                  bar.generated > 0
                    ? Math.max(4, Math.round((bar.generated / usageMax) * 100))
                    : 0;
                return (
                  <div
                    key={bar.key}
                    className="flex h-full min-w-0 flex-1 flex-col items-center justify-end gap-1"
                  >
                    <span className="flex h-3.5 items-end text-[10px] font-medium leading-none text-ink-3 tabular">
                      {bar.generated > 0 ? compactCount(bar.generated) : ""}
                    </span>
                    <div className="flex min-h-0 w-full flex-1 items-end justify-center">
                      <div
                        title={t("calls.usage.barTitle", {
                          period: bar.key,
                          gen: formatCount(bar.generated),
                          prompt: formatCount(bar.prompt),
                          requests: formatCount(bar.requests),
                        })}
                        style={bar.generated > 0 ? { height: `${pct}%` } : undefined}
                        className={cn(
                          "w-full max-w-[46px] rounded-t-[5px]",
                          bar.generated > 0
                            ? "bg-[var(--accent)] transition-[height] duration-300 hover:opacity-80"
                            : "h-[2px] bg-[var(--surface-hover)]",
                        )}
                      />
                    </div>
                    <span className="max-w-full truncate text-[10px] leading-none text-ink-3 tabular">
                      {usageRange === "day" ? bar.key.slice(5) : bar.key}
                    </span>
                  </div>
                );
              })}
            </div>
            {usageTotal === 0 && (
              <p className="mt-2 text-[11px] text-ink-3">{t("calls.usage.empty")}</p>
            )}
            {firstUsageDate && (
              <p className="mt-2 text-[11px] text-ink-3">
                {t("calls.usage.since", { date: firstUsageDate })}
              </p>
            )}
          </div>
        </Card>
      </motion.div>

      {/* 概览条：最近生成速度 / 最近调用 / 日志更新时间 */}
      <motion.div
        initial={{ opacity: 0, y: 4 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.2, delay: 0.05 }}
      >
        <Card subtle className="flex flex-wrap divide-x divide-[var(--divider)] sm:flex-nowrap">
          <StatCell
            label={t("calls.stat.speed")}
            value={formatTps(latest?.evalTps ?? null)}
            hint={t("calls.stat.speedHint")}
          />
          <StatCell
            label={t("calls.stat.last")}
            value={latest?.atMs != null ? formatClock(latest.atMs) : "—"}
            hint={t("calls.stat.lastHint")}
          />
          <StatCell
            label={t("calls.stat.updated")}
            value={data?.updatedAtMs != null ? formatClock(data.updatedAtMs) : "—"}
            hint={t("calls.stat.updatedHint")}
          />
        </Card>
      </motion.div>

      {/* 调用记录列表 */}
      <Card className="overflow-hidden">
        {loading ? (
          <div className="space-y-2.5 p-4">
            {Array.from({ length: 7 }).map((_, i) => (
              <Skeleton key={i} className="h-6 w-full" />
            ))}
          </div>
        ) : error ? (
          <div className="p-6 text-center text-sm text-[var(--danger)]">
            {t("calls.loadError", { error })}
          </div>
        ) : records.length === 0 ? (
          <div className="flex flex-col items-center justify-center gap-2 py-14 text-ink-3">
            <ScrollText className="size-6 opacity-60" />
            <span className="text-[13px] text-ink-2">{t("calls.empty")}</span>
            <span className="max-w-md text-center text-[11.5px] leading-relaxed">
              {t("calls.emptyHint")}
            </span>
          </div>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full border-collapse text-[12px]">
              <thead>
                <tr className="border-b border-[var(--divider)] text-[10.5px] font-semibold uppercase tracking-[0.08em] text-ink-3">
                  <th className="whitespace-nowrap px-4 py-2 text-left font-semibold">
                    {t("calls.col.time")}
                  </th>
                  <th className="whitespace-nowrap px-3 py-2 text-right font-semibold">
                    {t("calls.col.prompt")}
                  </th>
                  <th className="whitespace-nowrap px-3 py-2 text-right font-semibold">
                    {t("calls.col.prefill")}
                  </th>
                  <th className="whitespace-nowrap px-3 py-2 text-right font-semibold">
                    {t("calls.col.gen")}
                  </th>
                  <th className="whitespace-nowrap px-3 py-2 text-right font-semibold">
                    {t("calls.col.genTime")}
                  </th>
                  <th className="whitespace-nowrap px-3 py-2 text-right font-semibold">
                    {t("calls.col.speed")}
                  </th>
                  <th className="whitespace-nowrap px-4 py-2 text-right font-semibold">
                    {t("calls.col.total")}
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--divider)]">
                {records.map((r) => {
                  const key = qwenRowKey(r);
                  const canExpand = r.prompt != null;
                  const isOpen = canExpand && expanded.has(key);
                  const full = fullPrompts[key];
                  // 仅当拿到未截断的完整文本（或本身未截断）时才解析消息，避免展示残缺的系统提示片段
                  const promptText = full?.text ?? r.prompt ?? "";
                  const parsedMessages =
                    full?.text || !r.promptTruncated ? parseChatMessages(promptText) : [];
                  const view = promptView[key] ?? "messages";
                  return (
                    <Fragment key={key}>
                      <tr
                        className={cn(
                          "transition-colors hover:bg-[var(--surface-secondary)]",
                          canExpand && "cursor-pointer",
                        )}
                        onClick={canExpand ? () => togglePrompt(r) : undefined}
                        title={
                          canExpand
                            ? isOpen
                              ? t("calls.hidePrompt")
                              : t("calls.showPrompt")
                            : undefined
                        }
                      >
                        <td className="whitespace-nowrap px-4 py-2 font-mono text-ink-2 tabular">
                          <span className="inline-flex items-center gap-1.5">
                            <ExpandChevron open={isOpen} canExpand={canExpand} />
                            {r.atMs != null ? formatClock(r.atMs) : "—"}
                          </span>
                        </td>
                        <td className="whitespace-nowrap px-3 py-2 text-right font-mono text-ink-2 tabular">
                          {t("calls.tok", { n: r.promptTokens })}
                        </td>
                        <td
                          className="whitespace-nowrap px-3 py-2 text-right font-mono text-ink-2 tabular"
                          title={formatTps(r.promptTps)}
                        >
                          {formatMs(r.promptMs)}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2 text-right font-mono text-ink-2 tabular">
                          {t("calls.tok", { n: r.evalTokens })}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2 text-right font-mono text-ink-2 tabular">
                          {formatMs(r.evalMs)}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2 text-right font-mono text-[var(--accent)] tabular">
                          {formatTps(r.evalTps)}
                        </td>
                        <td className="whitespace-nowrap px-4 py-2 text-right font-mono font-medium text-ink tabular">
                          {formatMs(r.totalMs)}
                        </td>
                      </tr>
                      {isOpen && (
                        <tr className="bg-[var(--surface-secondary)]">
                          <td colSpan={7} className="px-4 pb-3 pt-0">
                            <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                              <span className="text-[10.5px] font-semibold uppercase tracking-[0.08em] text-ink-3">
                                {parsedMessages.length > 0 && view === "messages"
                                  ? t("calls.promptViewMessages")
                                  : full?.text
                                    ? t("calls.fullPromptLabel")
                                    : t("calls.promptLabel")}
                              </span>
                              {full?.text && (
                                <span className="text-[11px] text-ink-3">
                                  {t("calls.promptChars", { n: full.text.length })}
                                </span>
                              )}
                              {r.promptTruncated && !full?.text && !full?.error && (
                                <span className="text-[11px] text-[var(--warning)]">
                                  {!r.promptFile
                                    ? t("calls.promptTruncatedNoFile")
                                    : full?.loading
                                      ? t("calls.promptLoading")
                                      : t("calls.promptTruncated")}
                                </span>
                              )}
                              {full?.error && (
                                <span className="inline-flex flex-wrap items-center gap-1.5 text-[11px] text-[var(--danger)]">
                                  {t("calls.promptLoadFailed", { error: full.error })}
                                  {r.promptFile && (
                                    <button
                                      type="button"
                                      className="underline transition-opacity hover:opacity-80"
                                      onClick={(e) => {
                                        e.stopPropagation();
                                        void loadFullPrompt(key, r.promptFile!);
                                      }}
                                    >
                                      {t("calls.promptRetry")}
                                    </button>
                                  )}
                                </span>
                              )}
                              {r.promptTruncated &&
                                r.promptFile &&
                                !full?.loading &&
                                !full?.text &&
                                !full?.error && (
                                  <button
                                    type="button"
                                    className="text-[11px] text-[var(--accent)] underline transition-opacity hover:opacity-80"
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      void loadFullPrompt(key, r.promptFile!);
                                    }}
                                  >
                                    {t("calls.loadFullPrompt")}
                                  </button>
                                )}
                              {parsedMessages.length > 0 && (
                                <div
                                  className="ml-auto inline-flex items-center gap-0.5 rounded-[8px] bg-[var(--surface-tertiary)] p-0.5"
                                  onClick={(e) => e.stopPropagation()}
                                >
                                  {(["messages", "raw"] as const).map((mode) => (
                                    <button
                                      key={mode}
                                      type="button"
                                      onClick={() =>
                                        setPromptView((prev) => ({ ...prev, [key]: mode }))
                                      }
                                      className={cn(
                                        "rounded-[6px] px-2 py-1 text-[11px] font-medium transition-colors",
                                        view === mode
                                          ? "bg-[var(--accent)] font-semibold text-[#0b1020]"
                                          : "text-ink-2 hover:bg-[var(--surface-hover)] hover:text-ink",
                                      )}
                                    >
                                      {t(
                                        mode === "messages"
                                          ? "calls.promptViewMessages"
                                          : "calls.promptViewRaw",
                                      )}
                                    </button>
                                  ))}
                                </div>
                              )}
                            </div>
                            {parsedMessages.length > 0 && view === "messages" ? (
                              <>
                                <div className="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11px] text-ink-3">
                                  <span>
                                    {t("calls.promptMessagesCount", {
                                      n: parsedMessages.length,
                                    })}
                                  </span>
                                  <span>·</span>
                                  <span>{t("calls.promptParseHint")}</span>
                                </div>
                                <div
                                  className="mt-1.5 max-h-96 space-y-1.5 overflow-auto rounded-lg bg-[var(--surface-tertiary)] p-2"
                                  onClick={(e) => e.stopPropagation()}
                                >
                                  {[...parsedMessages].reverse().map((msg, revIdx) => {
                                    const origIndex = parsedMessages.length - 1 - revIdx;
                                    const msgKey = `${key}:${origIndex}`;
                                    const long = msg.content.length > 1200;
                                    // 默认展开用户消息与较短的助手消息，系统提示与工具结果默认折叠
                                    const defaultOpen =
                                      msg.role === "user" ||
                                      (!["system", "tool"].includes(msg.role) && !long);
                                    const openMsg = msgOpen[msgKey] ?? defaultOpen;
                                    const roleKey = ["system", "user", "assistant", "tool"].includes(
                                      msg.role,
                                    )
                                      ? msg.role
                                      : "other";
                                    return (
                                      <div
                                        key={msgKey}
                                        className="rounded-[8px] bg-[var(--surface-secondary)] px-3 py-2"
                                      >
                                        <div className="flex items-center justify-between gap-2">
                                          <div className="flex items-center gap-2">
                                            <span
                                              className={cn(
                                                "rounded-full px-2 py-0.5 text-[10px] font-semibold uppercase tracking-[0.06em]",
                                                roleBadgeClass(msg.role),
                                              )}
                                            >
                                              {t(`calls.role.${roleKey}`)}
                                            </span>
                                            <span className="text-[10.5px] text-ink-3 tabular">
                                              {t("calls.promptChars", { n: msg.content.length })}
                                            </span>
                                          </div>
                                          <button
                                            type="button"
                                            className="rounded-md px-1.5 py-0.5 text-[11px] font-medium text-[var(--accent)] transition-colors hover:bg-[var(--accent-soft)]"
                                            onClick={() =>
                                              setMsgOpen((prev) => ({
                                                ...prev,
                                                [msgKey]: !openMsg,
                                              }))
                                            }
                                          >
                                            {openMsg
                                              ? t("calls.msgCollapse")
                                              : t("calls.msgExpand")}
                                          </button>
                                        </div>
                                        {openMsg ? (
                                          <pre className="mt-1.5 max-h-64 overflow-auto whitespace-pre-wrap break-words font-mono text-[11.5px] leading-relaxed text-ink-2">
                                            {msg.content}
                                          </pre>
                                        ) : (
                                          <p className="mt-1 truncate font-mono text-[11px] text-ink-3">
                                            {msg.content.replace(/\s+/g, " ").slice(0, 160)}
                                          </p>
                                        )}
                                      </div>
                                    );
                                  })}
                                </div>
                              </>
                            ) : (
                              <pre className="mt-1.5 max-h-96 overflow-auto whitespace-pre-wrap break-words rounded-lg bg-[var(--surface-tertiary)] px-3 py-2.5 font-mono text-[11.5px] leading-relaxed text-ink-2">
                                {full?.text ?? r.prompt}
                              </pre>
                            )}
                          </td>
                        </tr>
                      )}
                    </Fragment>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}

        {/* 底部说明：数据来源路径与刷新频率 */}
        {data?.logPath && !loading && !error && (
          <SourceFoot text={t("calls.foot", { path: data.logPath })} />
        )}
      </Card>
    </div>
  );
}

/**
 * ComfyUI 面板：轮询后端 get_comfy_call_logs（来自 ComfyUI /history 与本地缓存），
 * 展示每次工作流执行的时间、状态、耗时、输出数、节点数，点击行可展开提示词 / 节点流程 / 错误。
 */
function ComfyPanel() {
  const { t } = useDashboard();
  const [data, setData] = useState<ComfyCallLogsDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  // 已展开详情的记录 id 集合
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const aliveRef = useRef(true);

  /** 拉取 ComfyUI 生成记录；首次加载失败才展示错误，轮询失败保留上次数据 */
  const load = useCallback(async (initial: boolean) => {
    try {
      const next = await getComfyCallLogs();
      if (!aliveRef.current) return;
      setData(next);
      setError(null);
    } catch (err) {
      if (!aliveRef.current) return;
      if (initial) setError(normalizeError(err).message);
    } finally {
      if (aliveRef.current && initial) setLoading(false);
    }
  }, []);

  // 挂载时立即加载，之后每 3 秒轮询一次
  useEffect(() => {
    aliveRef.current = true;
    void load(true);
    const timer = window.setInterval(() => void load(false), POLL_INTERVAL_MS);
    return () => {
      aliveRef.current = false;
      window.clearInterval(timer);
    };
  }, [load]);

  const records = data?.records ?? [];
  const latest = records[0] ?? null;

  /** 切换某条记录详情的展开 / 收起状态 */
  const toggleDetail = (id: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  /** 一条记录是否有可展开的详情（提示词 / 节点流程 / 错误信息） */
  const canExpand = (r: ComfyCallRecord) => r.prompt != null || r.nodes.length > 0 || r.error != null;

  return (
    <div className="space-y-3">
      {/* 概览条：已记录生成 / 最近生成 / 最近耗时 / ComfyUI 状态 */}
      <motion.div
        initial={{ opacity: 0, y: 4 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.2 }}
      >
        <Card subtle className="flex flex-wrap divide-x divide-[var(--divider)] sm:flex-nowrap">
          <StatCell
            label={t("comfy.stat.total")}
            value={String(records.length)}
            hint={t("comfy.stat.totalHint")}
          />
          <StatCell
            label={t("comfy.stat.last")}
            value={latest?.atMs != null ? formatClock(latest.atMs) : "—"}
            hint={t("comfy.stat.lastHint")}
          />
          <StatCell
            label={t("comfy.stat.duration")}
            value={latest?.durationMs != null ? formatMs(latest.durationMs) : "—"}
            hint={t("comfy.stat.durationHint")}
          />
          <StatCell
            label={t("comfy.stat.server")}
            value={data ? t(data.running ? "comfy.state.running" : "comfy.state.stopped") : "—"}
            hint={t("comfy.stat.serverHint")}
          />
        </Card>
      </motion.div>

      {/* 生成记录列表 */}
      <Card className="overflow-hidden">
        {loading ? (
          <div className="space-y-2.5 p-4">
            {Array.from({ length: 6 }).map((_, i) => (
              <Skeleton key={i} className="h-6 w-full" />
            ))}
          </div>
        ) : error ? (
          <div className="p-6 text-center text-sm text-[var(--danger)]">
            {t("comfy.loadError", { error })}
          </div>
        ) : records.length === 0 ? (
          <div className="flex flex-col items-center justify-center gap-2 py-14 text-ink-3">
            <Workflow className="size-6 opacity-60" />
            <span className="text-[13px] text-ink-2">{t("comfy.empty")}</span>
            <span className="max-w-md text-center text-[11.5px] leading-relaxed">
              {t("comfy.emptyHint")}
            </span>
            {data && !data.running && (
              <span className="max-w-md text-center text-[11.5px] leading-relaxed text-[var(--warning)]">
                {t("comfy.notRunningHint")}
              </span>
            )}
          </div>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full border-collapse text-[12px]">
              <thead>
                <tr className="border-b border-[var(--divider)] text-[10.5px] font-semibold uppercase tracking-[0.08em] text-ink-3">
                  <th className="whitespace-nowrap px-4 py-2 text-left font-semibold">
                    {t("comfy.col.time")}
                  </th>
                  <th className="whitespace-nowrap px-3 py-2 text-left font-semibold">
                    {t("comfy.col.status")}
                  </th>
                  <th className="whitespace-nowrap px-3 py-2 text-right font-semibold">
                    {t("comfy.col.duration")}
                  </th>
                  <th className="whitespace-nowrap px-3 py-2 text-right font-semibold">
                    {t("comfy.col.outputs")}
                  </th>
                  <th className="whitespace-nowrap px-4 py-2 text-right font-semibold">
                    {t("comfy.col.nodes")}
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--divider)]">
                {records.map((r) => {
                  const expandable = canExpand(r);
                  const isOpen = expandable && expanded.has(r.id);
                  return (
                    <Fragment key={r.id}>
                      <tr
                        className={cn(
                          "transition-colors hover:bg-[var(--surface-secondary)]",
                          expandable && "cursor-pointer",
                        )}
                        onClick={expandable ? () => toggleDetail(r.id) : undefined}
                        title={
                          expandable
                            ? isOpen
                              ? t("comfy.hideDetail")
                              : t("comfy.showDetail")
                            : undefined
                        }
                      >
                        <td className="whitespace-nowrap px-4 py-2 font-mono text-ink-2 tabular">
                          <span className="inline-flex items-center gap-1.5">
                            <ExpandChevron open={isOpen} canExpand={expandable} />
                            {r.atMs != null ? formatClock(r.atMs) : "—"}
                          </span>
                        </td>
                        <td className="whitespace-nowrap px-3 py-2">
                          <Badge
                            tone={comfyStatusTone(r.status)}
                            className="px-1.5 py-0.5 text-[10px]"
                          >
                            {t(comfyStatusKey(r.status))}
                          </Badge>
                        </td>
                        <td className="whitespace-nowrap px-3 py-2 text-right font-mono text-ink-2 tabular">
                          {r.durationMs != null ? formatMs(r.durationMs) : "—"}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2 text-right font-mono text-ink-2 tabular">
                          {r.outputsCount}
                        </td>
                        <td className="whitespace-nowrap px-4 py-2 text-right font-mono text-ink-2 tabular">
                          {r.nodeCount}
                        </td>
                      </tr>
                      {isOpen && (
                        <tr className="bg-[var(--surface-secondary)]">
                          <td colSpan={5} className="space-y-2.5 px-4 pb-3 pt-0">
                            {r.error != null && (
                              <div>
                                <p className="text-[10.5px] font-semibold uppercase tracking-[0.08em] text-[var(--danger)]">
                                  {t("comfy.errorLabel")}
                                </p>
                                <p className="mt-1 whitespace-pre-wrap break-words rounded-lg bg-[var(--danger-soft)] px-3 py-2 font-mono text-[11.5px] leading-relaxed text-[var(--danger)]">
                                  {r.error}
                                </p>
                              </div>
                            )}
                            <div>
                              <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                                <span className="text-[10.5px] font-semibold uppercase tracking-[0.08em] text-ink-3">
                                  {t("comfy.promptLabel")}
                                </span>
                                {r.promptTruncated && (
                                  <span className="text-[11px] text-[var(--warning)]">
                                    {t("comfy.promptTruncated")}
                                  </span>
                                )}
                              </div>
                              {r.prompt != null ? (
                                <pre className="mt-1.5 max-h-64 overflow-auto whitespace-pre-wrap break-words rounded-lg bg-[var(--surface-tertiary)] px-3 py-2.5 font-mono text-[11.5px] leading-relaxed text-ink-2">
                                  {r.prompt}
                                </pre>
                              ) : (
                                <p className="mt-1 text-[11.5px] text-ink-3">
                                  {t("comfy.noPrompt")}
                                </p>
                              )}
                            </div>
                            {r.nodes.length > 0 && (
                              <div>
                                <p className="text-[10.5px] font-semibold uppercase tracking-[0.08em] text-ink-3">
                                  {t("comfy.nodesLabel")}
                                </p>
                                <p className="mt-1 break-words text-[11.5px] leading-relaxed text-ink-2">
                                  {r.nodes.join(" → ")}
                                </p>
                              </div>
                            )}
                          </td>
                        </tr>
                      )}
                    </Fragment>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}

        {/* 底部说明：数据来源与刷新频率 */}
        {data?.logPath && !loading && !error && (
          <SourceFoot text={t("comfy.foot", { path: data.logPath })} />
        )}
      </Card>
    </div>
  );
}
