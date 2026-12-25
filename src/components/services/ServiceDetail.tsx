import type { ReactNode } from "react";
import { motion } from "motion/react";
import { Clock3, Globe, Hash, HeartPulse, Info, Radio, Timer } from "lucide-react";

import {
  ActionFeedback,
  ServiceActions,
  resolvePending,
  serviceIcon,
} from "@/components/services/ServiceCard";
import { Badge } from "@/components/ui/badge";
import { Card } from "@/components/ui/card";
import { useDashboard } from "@/hooks/useDashboard";
import { cn, serviceStateLabel, serviceStateTone } from "@/lib/utils";
import type { ServiceActionState, ServiceStatusDto } from "@/types";

/** 详情字段 */
function Field({
  icon,
  label,
  children,
  tone,
}: {
  icon: ReactNode;
  label: string;
  children: ReactNode;
  tone?: "success" | "danger" | "muted";
}) {
  return (
    <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-secondary)] px-3.5 py-3">
      <div className="flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-wider text-ink-3">
        {icon}
        {label}
      </div>
      <div
        className={cn(
          "mt-1.5 truncate text-sm font-medium text-ink tabular",
          tone === "success" && "text-[var(--success)]",
          tone === "danger" && "text-[var(--danger)]",
          tone === "muted" && "text-ink-2",
        )}
      >
        {children}
      </div>
    </div>
  );
}

/** AI Services 页面：单个服务完整详情卡（真实字段 + 启停操作） */
export function ServiceDetail({
  service,
  action,
  onStart,
  onStop,
  delay = 0,
}: {
  service: ServiceStatusDto;
  action: ServiceActionState;
  onStart: () => void;
  onStop: () => void;
  delay?: number;
}) {
  const { lang, t } = useDashboard();
  const Icon = serviceIcon(service.id);
  const tone = serviceStateTone(service.state);
  const pending = resolvePending(service, action);
  const probing = service.state === "probing";

  return (
    <motion.div
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.3, delay, ease: [0.22, 1, 0.36, 1] }}
      whileHover={{ y: -2 }}
    >
      <Card className="p-5">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="flex items-center gap-3">
            <span
              className={cn(
                "flex size-11 items-center justify-center rounded-xl border border-[var(--border)] bg-[var(--surface-secondary)]",
                service.id === "qwen4" ? "text-[var(--accent)]" : "text-[var(--success)]",
              )}
            >
              <Icon className="size-5" strokeWidth={1.8} />
            </span>
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="text-base font-semibold tracking-tight text-ink">
                  {service.name}
                </h2>
                <span className="rounded-md border border-[var(--border)] bg-[var(--surface-secondary)] px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-ink-3">
                  {t(`svc.kind.${service.id}`)}
                </span>
              </div>
              <p className="mt-1 font-mono text-[11px] text-ink-3">{service.displayName}</p>
            </div>
          </div>
          <Badge tone={tone} className="px-3 py-1 text-[11px]">
            <span className="status-dot" style={{ color: "currentColor" }} />
            {serviceStateLabel(service.state, lang)}
          </Badge>
        </div>

        <div className="mt-5 grid grid-cols-2 gap-2.5 md:grid-cols-3 xl:grid-cols-6">
          <Field icon={<Globe className="size-3" />} label={t("svc.port")}>
            {service.port}
          </Field>
          <Field icon={<Hash className="size-3" />} label={t("svc.pid")}>
            {service.pid ?? "—"}
          </Field>
          <Field
            icon={<Radio className="size-3" />}
            label={t("svc.portListening")}
            tone={probing ? "muted" : service.portListening ? "success" : "muted"}
          >
            {probing ? "—" : service.portListening ? t("svc.listening") : t("svc.closed")}
          </Field>
          <Field
            icon={<HeartPulse className="size-3" />}
            label={t("svc.httpHealth")}
            tone={probing ? "muted" : service.httpOk ? "success" : "danger"}
          >
            {probing ? "—" : service.httpOk ? t("svc.httpOk") : t("svc.noResponse")}
          </Field>
          <Field
            icon={<Clock3 className="size-3" />}
            label={t("svc.lastProbe")}
            tone={service.probedAt ? undefined : "muted"}
          >
            {service.probedAt ?? "—"}
          </Field>
          <Field icon={<Timer className="size-3" />} label={t("svc.startedAt")} tone="muted">
            {service.startedAt ?? "N/A"}
          </Field>
        </div>

        {service.lastError && (
          <div className="mt-3 flex items-start gap-2 rounded-xl border border-[rgba(240,120,120,0.28)] bg-[var(--danger-soft)] px-3.5 py-2.5 text-[12px] leading-relaxed text-[var(--danger)]">
            <Info className="mt-0.5 size-3.5 shrink-0" />
            <span className="break-words">{t("svc.lastError", { error: service.lastError })}</span>
          </div>
        )}

        <div className="mt-5 flex flex-col gap-3">
          <div className="max-w-md">
            <ServiceActions
              service={service}
              action={action}
              onStart={onStart}
              onStop={onStop}
              size="default"
            />
          </div>
          <div className="min-h-[18px]">
            <ActionFeedback action={action} pending={pending} />
          </div>
          <p className="flex items-start gap-1.5 text-[11px] leading-relaxed text-ink-3">
            <Info className="mt-0.5 size-3 shrink-0" />
            {service.id === "qwen4" ? t("svc.qwenHint") : t("svc.comfyHint")}
          </p>
        </div>
      </Card>
    </motion.div>
  );
}
