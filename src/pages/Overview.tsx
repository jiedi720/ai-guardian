import { Cpu, Gauge, MemoryStick, Thermometer } from "lucide-react";

import { GpuMetricCard } from "@/components/dashboard/GpuMetricCard";
import { GpuPanel } from "@/components/dashboard/GpuPanel";
import { ComfyProgressCard } from "@/components/dashboard/ComfyProgress";
import { RecentActivity } from "@/components/dashboard/RecentActivity";
import { PageHeader } from "@/components/layout/PageHeader";
import { ServiceCard } from "@/components/services/ServiceCard";
import { AnimatedNumber } from "@/components/ui/animated-number";
import { useDashboard } from "@/hooks/useDashboard";
import { formatVram } from "@/lib/utils";

/** 小节标题（紧凑统一） */
function SectionTitle({ title, hint }: { title: string; hint?: string }) {
  return (
    <div className="mb-2.5 flex items-baseline justify-between gap-3">
      <h2 className="text-[11.5px] font-semibold uppercase tracking-[0.12em] text-ink-3">
        {title}
      </h2>
      {hint && <span className="truncate text-[11px] text-ink-3 tabular">{hint}</span>}
    </div>
  );
}

/** Overview 默认首页：GPU 核心指标 / GPU 主面板 / AI Services / Recent Activity */
export function Overview() {
  const { gpu, serviceList, actions, settings, startService, stopService, t } = useDashboard();
  const snap = gpu.snapshot;
  const animate = settings.animations;
  const loading = gpu.state === "initializing" && !snap;
  const dash = "—";

  return (
    <>
      <PageHeader title={t("overview.title")} description={t("overview.desc")} />

      <div className="space-y-5">
        {/* 第一排：GPU 核心指标（四项固定，高度统一 120px） */}
        <section>
          <SectionTitle
            title={t("overview.gpuMetrics")}
            hint={gpu.lastAttemptAt ? t("overview.lastSample", { time: gpu.lastAttemptAt }) : undefined}
          />
          <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
            <GpuMetricCard
              icon={Cpu}
              label={t("metric.model")}
              delay={0}
              loading={loading}
              valueClassName="break-words text-[14px] font-semibold leading-snug tracking-tight text-ink"
              value={
                <span title={snap?.model}>{snap?.model ?? dash}</span>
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
              delay={0.03}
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
              delay={0.06}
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
              delay={0.09}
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
          </div>
        </section>

        {/* 第二排：GPU 主监控面板（整合显存 / 利用率 / 温度 / 功耗 / 实时曲线） */}
        <section>
          <GpuPanel />
        </section>

        {/* ComfyUI 生成进度（实时节点 / 步数 / 耗时 + 输出目录跳转） */}
        <section>
          <ComfyProgressCard />
        </section>

        {/* 第三排：AI Services */}
        <section>
          <SectionTitle title={t("overview.aiServices")} hint={t("overview.aiHint")} />
          <div className="grid gap-3.5 xl:grid-cols-2">
            {serviceList.map((svc, i) => (
              <ServiceCard
                key={svc.id}
                service={svc}
                action={actions[svc.id]}
                delay={0.04 * i}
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
