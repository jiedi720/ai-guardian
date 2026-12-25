import { motion } from "motion/react";
import { AlertTriangle, Cpu, Thermometer, Zap } from "lucide-react";

import { LiveUtilChart } from "@/components/gpu/HistoryChart";
import { AnimatedNumber } from "@/components/ui/animated-number";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Progress } from "@/components/ui/progress";
import { Skeleton } from "@/components/ui/skeleton";
import { useDashboard } from "@/hooks/useDashboard";
import { formatGb, gpuStateLabel, gpuStateTone, toGb } from "@/lib/utils";

/** Overview 第二排：GPU 主监控面板（显存 / 利用率 / 温度 / 实时曲线） */
export function GpuPanel() {
  const { gpu, history, settings, lang, t } = useDashboard();
  const snap = gpu.snapshot;
  const animate = settings.animations;
  const chartData = history.slice(-90).map((p) => ({
    ts: p.ts,
    time: p.time,
    util: p.util,
    vramPct: p.vramPct,
    tempC: p.tempC,
  }));

  const tone = gpuStateTone(gpu.state);

  return (
    <Card className="overflow-hidden">
      <CardHeader>
        <div>
          <CardTitle className="flex items-center gap-2">
            <Cpu className="size-4 text-[var(--accent)]" strokeWidth={1.9} />
            {t("panel.title")}
          </CardTitle>
          <CardDescription>{t("panel.desc")}</CardDescription>
        </div>
        <div className="flex items-center gap-2">
          <Badge tone={tone}>
            <span className="status-dot" style={{ color: "currentColor" }} />
            {gpuStateLabel(gpu.state, lang)}
          </Badge>
          <span className="text-[11px] text-ink-3 tabular">
            {gpu.updatedAt ? t("panel.updated", { time: gpu.updatedAt }) : t("panel.noSampleYet")}
          </span>
        </div>
      </CardHeader>
      <CardContent className="pt-1">
        {!snap ? (
          gpu.state === "error" ? (
            <div className="flex flex-col items-start gap-3 rounded-xl border border-[rgba(240,120,120,0.3)] bg-[var(--danger-soft)] p-5">
              <div className="flex items-center gap-2 text-sm font-medium text-[var(--danger)]">
                <AlertTriangle className="size-4" />
                {t("panel.samplerError")}
              </div>
              <p className="text-xs leading-relaxed text-ink-2">
                {gpu.lastError ?? t("panel.samplerErrorDefault")}
              </p>
              <p className="text-[11px] text-ink-3">
                {t("panel.lastAttempt", { time: gpu.lastAttemptAt ?? "—" })}
              </p>
            </div>
          ) : (
            <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]">
              <div className="space-y-4">
                <Skeleton className="h-8 w-48" />
                <Skeleton className="h-2 w-full" />
                <Skeleton className="h-4 w-full" />
                <Skeleton className="h-4 w-2/3" />
              </div>
              <Skeleton className="h-[200px] w-full" />
            </div>
          )
        ) : (
          <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]">
            {/* 左：显存与关键指标 */}
            <div className="space-y-5">
              <div>
                <div className="flex items-baseline justify-between">
                  <span className="text-[11px] font-semibold uppercase tracking-wider text-ink-3">
                    {t("panel.vramUsage")}
                  </span>
                  <span className="text-[11px] text-ink-3 tabular">
                    {toGb(snap.memUsedMb).toFixed(1)} / {toGb(snap.memTotalMb).toFixed(1)} GB
                  </span>
                </div>
                <div className="mt-2 flex items-end gap-2">
                  <span className="text-[34px] font-semibold leading-none tracking-tight text-ink tabular">
                    <AnimatedNumber value={snap.memUsedPct} decimals={1} suffix="%" animate={animate} />
                  </span>
                  <span className="mb-0.5 text-xs text-ink-2">
                    {t("panel.ofTotal", { total: formatGb(snap.memTotalMb) })}
                  </span>
                </div>
                <Progress
                  className="mt-3 h-2"
                  value={snap.memUsedPct}
                  tone={snap.memUsedPct >= 92 ? "danger" : snap.memUsedPct >= 75 ? "warning" : "accent"}
                />
                <div className="mt-2 flex justify-between text-[11px] text-ink-3 tabular">
                  <span>{t("panel.used", { value: formatGb(snap.memUsedMb) })}</span>
                  <span>{t("panel.free", { value: formatGb(snap.memFreeMb) })}</span>
                </div>
              </div>

              <div className="grid grid-cols-2 gap-3">
                <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-secondary)] p-3">
                  <div className="flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-wider text-ink-3">
                    <Zap className="size-3 text-[var(--accent)]" /> {t("panel.gpuUtil")}
                  </div>
                  <div className="mt-1.5 text-xl font-semibold text-ink tabular">
                    <AnimatedNumber value={snap.utilGpuPct} decimals={0} suffix="%" animate={animate} />
                  </div>
                  <Progress className="mt-2" value={snap.utilGpuPct} />
                </div>
                <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-secondary)] p-3">
                  <div className="flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-wider text-ink-3">
                    <Thermometer className="size-3 text-[var(--warning)]" /> {t("panel.temp")}
                  </div>
                  <div className="mt-1.5 text-xl font-semibold text-ink tabular">
                    <AnimatedNumber value={snap.tempC} decimals={0} suffix="°C" animate={animate} />
                  </div>
                  <Progress
                    className="mt-2"
                    value={Math.min(100, (snap.tempC / 100) * 100)}
                    tone={snap.tempC >= 85 ? "danger" : snap.tempC >= 75 ? "warning" : "success"}
                  />
                </div>
              </div>

              {gpu.state === "stale" && (
                <motion.p
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  className="flex items-center gap-2 text-[11px] text-[var(--warning)]"
                >
                  <AlertTriangle className="size-3.5 shrink-0" />
                  {t("panel.stale", { error: gpu.lastError ?? t("gpu.unknownError") })}
                </motion.p>
              )}
            </div>

            {/* 右：实时利用率曲线 */}
            <div className="min-w-0">
              <div className="mb-1 flex items-center justify-between">
                <span className="text-[11px] font-semibold uppercase tracking-wider text-ink-3">
                  {t("panel.utilRecent")}
                </span>
                <span className="text-[11px] text-ink-3 tabular">
                  {t("panel.pts", { n: chartData.length, model: snap.model })}
                </span>
              </div>
              <LiveUtilChart data={chartData} />
            </div>
          </div>
        )}
      </CardContent>
    </Card>
  );
}
