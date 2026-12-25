import type { ReactNode } from "react";
import { AlertTriangle, Cpu, Fan, Gauge, MemoryStick, PlugZap, Thermometer, Timer, Zap } from "lucide-react";
import { motion } from "motion/react";

import { TelemetryChart } from "@/components/gpu/HistoryChart";
import { PageHeader } from "@/components/layout/PageHeader";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { useDashboard } from "@/hooks/useDashboard";
import { useGpu, type GpuRange } from "@/hooks/useGpu";
import { cn, formatGb, gpuStateLabel, gpuStateTone } from "@/lib/utils";

const RANGES: GpuRange[] = ["1m", "5m", "15m"];

/** 指标瓦片（不支持的字段显示 N/A） */
function Stat({
  icon,
  label,
  value,
  hint,
}: {
  icon: ReactNode;
  label: string;
  value: string;
  hint?: string;
}) {
  return (
    <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-secondary)] px-3.5 py-3">
      <div className="flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-wider text-ink-3">
        {icon}
        {label}
      </div>
      <div className="mt-1.5 text-lg font-semibold leading-none text-ink tabular">{value}</div>
      {hint && <div className="mt-1.5 text-[11px] text-ink-3">{hint}</div>}
    </div>
  );
}

/** GPU Monitor 页面：完整 GPU 指标 + Recharts 历史曲线（1m / 5m / 15m） */
export function GpuMonitor() {
  const { gpu, snapshot: snap, chartData, range, setRange, allHistory } = useGpu();
  const { lang, t } = useDashboard();
  const tone = gpuStateTone(gpu.state);
  const na = "N/A";

  return (
    <>
      <PageHeader title={t("gpu.title")} description={t("gpu.desc")} />

      <div className="space-y-5">
        {/* 硬件与状态总览 */}
        <Card>
          <CardHeader>
            <div>
              <CardTitle className="flex items-center gap-2">
                <Cpu className="size-4 text-[var(--accent)]" strokeWidth={1.9} />
                {snap?.model ?? "GPU"}
              </CardTitle>
              <CardDescription>
                {gpu.updatedAt
                  ? t("gpu.lastOk", { time: gpu.updatedAt })
                  : t("gpu.waitFirst")}
                {gpu.lastAttemptAt
                  ? ` ${t("gpu.lastAttemptShort", { time: gpu.lastAttemptAt })}`
                  : ""}
              </CardDescription>
            </div>
            <Badge tone={tone}>
              <span className="status-dot" style={{ color: "currentColor" }} />
              {gpuStateLabel(gpu.state, lang)}
            </Badge>
          </CardHeader>
          <CardContent className="pt-2">
            {(gpu.state === "error" || gpu.state === "stale") && (
              <div className="mb-4 flex items-start gap-2 rounded-xl border border-[rgba(242,184,102,0.3)] bg-[var(--warning-soft)] px-3.5 py-2.5 text-[12px] leading-relaxed text-[var(--warning)]">
                <AlertTriangle className="mt-0.5 size-3.5 shrink-0" />
                <span>
                  {gpu.state === "stale"
                    ? t("gpu.staleMsg", { error: gpu.lastError ?? t("gpu.unknownError") })
                    : t("gpu.errorMsg", { error: gpu.lastError ?? t("gpu.errNoData") })}
                </span>
              </div>
            )}

            {!snap ? (
              gpu.state === "error" ? (
                <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
                  {Array.from({ length: 8 }).map((_, i) => (
                    <div
                      key={i}
                      className="rounded-xl border border-dashed border-[var(--border)] px-3.5 py-3 text-sm text-ink-3"
                    >
                      {na}
                    </div>
                  ))}
                </div>
              ) : (
                <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
                  {Array.from({ length: 8 }).map((_, i) => (
                    <Skeleton key={i} className="h-[74px] w-full" />
                  ))}
                </div>
              )
            ) : (
              <div className="grid grid-cols-2 gap-3 md:grid-cols-3 xl:grid-cols-5">
                <Stat
                  icon={<MemoryStick className="size-3" />}
                  label={t("stat.vramTotal")}
                  value={formatGb(snap.memTotalMb)}
                  hint={`${snap.memTotalMb} MB`}
                />
                <Stat
                  icon={<MemoryStick className="size-3" />}
                  label={t("stat.vramUsed")}
                  value={formatGb(snap.memUsedMb)}
                  hint={`${snap.memUsedMb} MB`}
                />
                <Stat
                  icon={<Gauge className="size-3" />}
                  label={t("stat.vramUsage")}
                  value={`${snap.memUsedPct.toFixed(1)}%`}
                  hint={t("stat.free", { value: formatGb(snap.memFreeMb) })}
                />
                <Stat
                  icon={<Zap className="size-3" />}
                  label={t("stat.gpuUtil")}
                  value={`${snap.utilGpuPct}%`}
                  hint="nvidia-smi utilization.gpu"
                />
                <Stat
                  icon={<Thermometer className="size-3" />}
                  label={t("stat.temp")}
                  value={`${snap.tempC} °C`}
                  hint={t("stat.tempHint")}
                />
                <Stat
                  icon={<PlugZap className="size-3" />}
                  label={t("stat.power")}
                  value={snap.powerW !== null ? `${snap.powerW.toFixed(1)} W` : na}
                  hint={snap.powerW !== null ? t("stat.powerHint") : t("stat.notExposed")}
                />
                <Stat
                  icon={<Timer className="size-3" />}
                  label={t("stat.gpuClock")}
                  value={snap.gpuClockMhz !== null ? `${snap.gpuClockMhz} MHz` : na}
                  hint={snap.gpuClockMhz !== null ? t("stat.gpuClockHint") : t("stat.notExposed")}
                />
                <Stat
                  icon={<Timer className="size-3" />}
                  label={t("stat.memClock")}
                  value={snap.memClockMhz !== null ? `${snap.memClockMhz} MHz` : na}
                  hint={snap.memClockMhz !== null ? t("stat.memClockHint") : t("stat.notExposed")}
                />
                <Stat
                  icon={<Fan className="size-3" />}
                  label={t("stat.fan")}
                  value={snap.fanPct !== null ? `${snap.fanPct}%` : na}
                  hint={snap.fanPct !== null ? t("stat.fanHint") : t("stat.notExposed")}
                />
              </div>
            )}
          </CardContent>
        </Card>

        {/* 历史曲线 */}
        <Card>
          <CardHeader className="flex-wrap">
            <div>
              <CardTitle>{t("hist.title")}</CardTitle>
              <CardDescription>
                {t("hist.desc", { all: allHistory.length, shown: chartData.length })}
              </CardDescription>
            </div>
            <div className="flex items-center gap-1 rounded-xl border border-[var(--border)] bg-[var(--surface-secondary)] p-1">
              {RANGES.map((key) => (
                <button
                  key={key}
                  type="button"
                  onClick={() => setRange(key)}
                  className={cn(
                    "relative rounded-lg px-3 py-1.5 text-[11px] font-semibold tracking-wider transition-colors",
                    range === key
                      ? "text-[#0b1020]"
                      : "text-ink-2 hover:text-ink",
                  )}
                >
                  {range === key && (
                    <motion.span
                      layoutId="gpu-range-pill"
                      className="absolute inset-0 rounded-lg bg-[var(--accent)]"
                      transition={{ type: "spring", stiffness: 420, damping: 34 }}
                    />
                  )}
                  <span className="relative z-10">{t(`range.${key}`)}</span>
                </button>
              ))}
            </div>
          </CardHeader>
          <CardContent className="pt-2">
            <div className="grid gap-4 xl:grid-cols-2">
              <ChartCard
                title={t("chart.title.util")}
                current={snap ? `${snap.utilGpuPct}%` : na}
                accent="var(--accent)"
              >
                <TelemetryChart
                  data={chartData}
                  dataKey="util"
                  name={t("chart.title.util")}
                  unit="%"
                  color="var(--accent)"
                  variant="area"
                />
              </ChartCard>
              <ChartCard
                title={t("chart.title.vram")}
                current={snap ? `${snap.memUsedPct.toFixed(1)}%` : na}
                accent="var(--success)"
              >
                <TelemetryChart
                  data={chartData}
                  dataKey="vramPct"
                  name={t("chart.title.vram")}
                  unit="%"
                  color="var(--success)"
                  variant="area"
                />
              </ChartCard>
              <ChartCard
                title={t("chart.title.temp")}
                current={snap ? `${snap.tempC} °C` : na}
                accent="var(--warning)"
              >
                <TelemetryChart
                  data={chartData}
                  dataKey="tempC"
                  name={t("chart.title.temp")}
                  unit="°C"
                  color="var(--warning)"
                  variant="line"
                  domain={["auto", "auto"]}
                />
              </ChartCard>
              <ChartCard
                title={t("chart.title.power")}
                current={snap?.powerW != null ? `${snap.powerW.toFixed(1)} W` : na}
                accent="var(--danger)"
              >
                <div className="flex h-[200px] flex-col items-center justify-center gap-2 rounded-xl border border-dashed border-[var(--border)] text-center">
                  <span className="text-sm font-medium text-ink-2">N/A</span>
                  <span className="max-w-[260px] text-[11px] leading-relaxed text-ink-3">
                    {t("chart.powerNA")}
                  </span>
                </div>
              </ChartCard>
            </div>
          </CardContent>
        </Card>
      </div>
    </>
  );
}

/** 单个历史曲线卡片 */
function ChartCard({
  title,
  current,
  accent,
  children,
}: {
  title: string;
  current: string;
  accent: string;
  children: ReactNode;
}) {
  return (
    <div className="rounded-2xl border border-[var(--border)] bg-[var(--surface-secondary)] p-4">
      <div className="mb-2 flex items-center justify-between">
        <span className="flex items-center gap-2 text-xs font-semibold text-ink">
          <span className="size-2 rounded-full" style={{ backgroundColor: accent }} />
          {title}
        </span>
        <span className="text-sm font-semibold text-ink tabular">{current}</span>
      </div>
      {children}
    </div>
  );
}
