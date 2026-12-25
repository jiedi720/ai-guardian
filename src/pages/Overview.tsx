import { Cpu, Gauge, MemoryStick, PlugZap, Thermometer } from "lucide-react";

import { GpuMetricCard } from "@/components/dashboard/GpuMetricCard";
import { GpuPanel } from "@/components/dashboard/GpuPanel";
import { RecentActivity } from "@/components/dashboard/RecentActivity";
import { PageHeader } from "@/components/layout/PageHeader";
import { ServiceCard } from "@/components/services/ServiceCard";
import { AnimatedNumber } from "@/components/ui/animated-number";
import { useDashboard } from "@/hooks/useDashboard";
import { formatVram } from "@/lib/utils";

/** 小节标题 */
function SectionTitle({ title, hint }: { title: string; hint?: string }) {
  return (
    <div className="mb-3 flex items-baseline justify-between">
      <h2 className="text-[13px] font-semibold uppercase tracking-[0.14em] text-ink-2">
        {title}
      </h2>
      {hint && <span className="text-[11px] text-ink-3">{hint}</span>}
    </div>
  );
}

/** Overview 默认首页：GPU 核心指标 / GPU 主面板 / AI Services / Recent Activity */
export function Overview() {
  const {
    gpu,
    serviceList,
    actions,
    settings,
    startService,
    stopService,
    t,
  } = useDashboard();
  const snap = gpu.snapshot;
  const animate = settings.animations;
  const loading = gpu.state === "initializing" && !snap;
  const hasPower = snap?.powerW !== null && snap?.powerW !== undefined;
  const dash = "—";

  return (
    <>
      <PageHeader title={t("overview.title")} description={t("overview.desc")} />

      <div className="space-y-6">
        {/* 第一排：GPU 核心指标 */}
        <section>
          <SectionTitle
            title={t("overview.gpuMetrics")}
            hint={gpu.lastAttemptAt ? t("overview.lastSample", { time: gpu.lastAttemptAt }) : undefined}
          />
          <div
            className={`grid grid-cols-2 gap-3.5 ${
              hasPower ? "lg:grid-cols-3 xl:grid-cols-5" : "lg:grid-cols-4"
            }`}
          >
            <GpuMetricCard
              icon={Cpu}
              label={t("metric.model")}
              delay={0}
              loading={loading}
              value={
                <span className="text-[15px] font-semibold leading-snug">
                  {snap?.model ?? dash}
                </span>
              }
              sub={
                snap
                  ? "nvidia-smi"
                  : gpu.state === "error"
                    ? t("metric.sub.samplerError")
                    : t("metric.sub.detecting")
              }
            />
            <GpuMetricCard
              icon={Gauge}
              label={t("metric.util")}
              delay={0.04}
              loading={loading}
              value={
                snap ? (
                  <AnimatedNumber value={snap.utilGpuPct} decimals={0} suffix="%" animate={animate} />
                ) : (
                  dash
                )
              }
              sub={t("metric.sub.util")}
            />
            <GpuMetricCard
              icon={MemoryStick}
              label={t("metric.vram")}
              delay={0.08}
              loading={loading}
              value={
                snap ? (
                  <AnimatedNumber value={snap.memUsedPct} decimals={1} suffix="%" animate={animate} />
                ) : (
                  dash
                )
              }
              sub={snap ? formatVram(snap.memUsedMb, snap.memTotalMb) : t("metric.sub.noSample")}
            />
            <GpuMetricCard
              icon={Thermometer}
              label={t("metric.temp")}
              delay={0.12}
              loading={loading}
              value={
                snap ? (
                  <AnimatedNumber value={snap.tempC} decimals={0} suffix="°C" animate={animate} />
                ) : (
                  dash
                )
              }
              sub={
                snap
                  ? snap.tempC >= 85
                    ? t("metric.sub.tempHigh")
                    : t("metric.sub.tempNormal")
                  : t("metric.sub.noSample")
              }
              tone={snap && snap.tempC >= 85 ? "danger" : snap && snap.tempC >= 75 ? "warning" : "accent"}
            />
            {hasPower && snap && snap.powerW !== null && (
              <GpuMetricCard
                icon={PlugZap}
                label={t("metric.power")}
                delay={0.16}
                value={
                  <AnimatedNumber value={snap.powerW} decimals={1} suffix=" W" animate={animate} />
                }
                sub={t("metric.sub.boardPower")}
                tone="warning"
              />
            )}
          </div>
        </section>

        {/* 第二排：GPU 主监控面板 */}
        <section>
          <GpuPanel />
        </section>

        {/* 第三排：AI Services */}
        <section>
          <SectionTitle title={t("overview.aiServices")} hint={t("overview.aiHint")} />
          <div className="grid gap-4 xl:grid-cols-2">
            {serviceList.map((svc, i) => (
              <ServiceCard
                key={svc.id}
                service={svc}
                action={actions[svc.id]}
                delay={0.05 * i}
                onStart={() => void startService(svc.id)}
                onStop={() => void stopService(svc.id)}
              />
            ))}
          </div>
        </section>

        {/* 第四排：Recent Activity */}
        <section>
          <RecentActivity limit={8} />
        </section>
      </div>
    </>
  );
}
