import type { ReactNode } from "react";
import { motion } from "motion/react";
import { AlertTriangle, Cpu, PlugZap, Thermometer, Zap } from "lucide-react";

import { LiveUtilChart } from "@/components/gpu/HistoryChart";
import { AnimatedNumber } from "@/components/ui/animated-number";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Progress } from "@/components/ui/progress";
import { Skeleton } from "@/components/ui/skeleton";
import { useDashboard } from "@/hooks/useDashboard";
import { cn, formatGb, gpuStateLabel, gpuStateTone, toGb } from "@/lib/utils";

/** 主面板指标条中的单个指标（无独立卡片，仅用分隔线区分） */
function StripMetric({
  icon,
  label,
  children,
}: {
  icon: ReactNode;
  label: string;
  children: ReactNode;
}) {
  return (
    <div className="min-w-0 px-3.5 first:pl-0 last:pr-0">
      <div className="flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-[0.08em] text-ink-3">
        {icon}
        <span className="truncate">{label}</span>
      </div>
      <div className="mt-1.5 text-[20px] font-semibold leading-none text-ink tabular">{children}</div>
    </div>
  );
}

/**
 * Overview GPU 主监控面板：显存 / 利用率 / 温度 / 功耗 / 实时曲线整合在单个一级面板内，
 * 内部指标使用一条共享表面 + 分隔线，不再拆成多个独立小卡片。
 */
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
  const powerText = snap?.powerW != null ? `${snap.powerW.toFixed(1)} W` : "N/A";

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
      <CardContent className="pt-1.5">
        {!snap ? (
          gpu.state === "error" ? (
            <div className="flex flex-col items-start gap-2.5 rounded-xl bg-[var(--danger-soft)] p-4">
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
            <div className="grid gap-5 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]">
              <div className="space-y-4">
                <Skeleton className="h-8 w-48" />
                <Skeleton className="h-2 w-full" />
                <Skeleton className="h-[72px] w-full" />
              </div>
              <Skeleton className="h-[190px] w-full" />
            </div>
          )
        ) : (
          <div className="grid gap-5 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]">
            {/* 左：显存 + 关键指标条 */}
            <div className="space-y-4">
              <div>
                <div className="flex items-baseline justify-between">
                  <span className="text-[11px] font-semibold uppercase tracking-[0.08em] text-ink-3">
                    {t("panel.vramUsage")}
                  </span>
                  <span className="text-[11px] text-ink-3 tabular">
                    {toGb(snap.memUsedMb).toFixed(1)} / {toGb(snap.memTotalMb).toFixed(1)} GB
                  </span>
                </div>
                <div className="mt-2 flex items-end gap-2">
                  <span className="text-[32px] font-semibold leading-none tracking-tight text-ink tabular">
                    <AnimatedNumber value={snap.memUsedPct} decimals={1} suffix="%" animate={animate} />
                  </span>
                  <span className="mb-0.5 text-xs text-ink-2">
                    {t("panel.ofTotal", { total: formatGb(snap.memTotalMb) })}
                  </span>
                </div>
                <Progress
                  className="mt-3 h-1.5"
                  value={snap.memUsedPct}
                  tone={snap.memUsedPct >= 92 ? "danger" : snap.memUsedPct >= 75 ? "warning" : "accent"}
                />
                <div className="mt-2 flex justify-between text-[11px] text-ink-3 tabular">
                  <span>{t("panel.used", { value: formatGb(snap.memUsedMb) })}</span>
                  <span>{t("panel.free", { value: formatGb(snap.memFreeMb) })}</span>
                </div>
              </div>

              {/* 显存占用方：把 GPU 进程映射到 Qwen4 / ComfyUI / 其他应用 */}
              <div>
                <div className="flex items-center justify-between">
                  <span className="text-[11px] font-semibold uppercase tracking-[0.08em] text-ink-3">
                    {t("panel.vramOwners")}
                  </span>
                  <span className="text-[11px] text-ink-3 tabular">
                    {snap.consumers.length}
                  </span>
                </div>
                <div className="mt-1.5 space-y-1">
                  {snap.consumers.length === 0 ? (
                    <p className="text-[11px] text-ink-3">{t("panel.vramOwnersNone")}</p>
                  ) : (
                    snap.consumers.map((c) => {
                      const dot =
                        c.id === "qwen4"
                          ? "bg-[var(--accent)]"
                          : c.id === "comfyui"
                            ? "bg-[var(--success)]"
                            : "bg-ink-3";
                      const title = c.id === "other" ? t("panel.vramOwnerOther") : c.name;
                      const detail =
                        c.id === "other"
                          ? [c.process, t("panel.vramOwnerCount", { n: c.processCount })]
                              .filter(Boolean)
                              .join(" · ")
                          : c.active
                            ? [c.process, c.pid != null ? `PID ${c.pid}` : null]
                                .filter(Boolean)
                                .join(" · ")
                            : t("panel.vramOwnerInactive");
                      const right =
                        c.usedMb != null
                          ? formatGb(c.usedMb)
                          : c.active
                            ? t("panel.vramOwnerActive")
                            : "—";
                      return (
                        <div
                          key={c.id}
                          className="flex items-center justify-between gap-2 text-[11.5px]"
                        >
                          <div className="flex min-w-0 items-center gap-1.5">
                            <span
                              className={cn(
                                "size-1.5 shrink-0 rounded-full",
                                dot,
                                c.active && c.id === "other" && "opacity-60",
                              )}
                            />
                            <span className="shrink-0 font-medium text-ink">{title}</span>
                            <span className="truncate text-ink-3">{detail}</span>
                          </div>
                          <span className="shrink-0 text-ink-2 tabular">{right}</span>
                        </div>
                      );
                    })
                  )}
                </div>
              </div>

              <div className="surface-2 grid grid-cols-3 divide-x divide-[var(--divider)] rounded-xl py-3">
                <StripMetric
                  icon={<Zap className="size-3 text-[var(--accent)]" />}
                  label={t("panel.gpuUtil")}
                >
                  <AnimatedNumber value={snap.utilGpuPct} decimals={0} suffix="%" animate={animate} />
                </StripMetric>
                <StripMetric
                  icon={<Thermometer className="size-3 text-[var(--warning)]" />}
                  label={t("panel.temp")}
                >
                  <AnimatedNumber value={snap.tempC} decimals={0} suffix="°C" animate={animate} />
                </StripMetric>
                <StripMetric
                  icon={<PlugZap className="size-3 text-[var(--danger)]" />}
                  label={t("panel.power")}
                >
                  <span className={powerText === "N/A" ? "text-ink-3" : undefined}>{powerText}</span>
                </StripMetric>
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
                <span className="text-[11px] font-semibold uppercase tracking-[0.08em] text-ink-3">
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
