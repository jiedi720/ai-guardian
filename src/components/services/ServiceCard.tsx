import type { ReactNode } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertCircle,
  BrainCircuit,
  CheckCircle2,
  Clock3,
  Globe,
  Hash,
  HeartPulse,
  Loader2,
  Play,
  Square,
  Workflow,
  type LucideIcon,
} from "lucide-react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useDashboard } from "@/hooks/useDashboard";
import { cn, serviceStateLabel, serviceStateTone } from "@/lib/utils";
import type { ServiceActionState, ServiceId, ServiceStatusDto } from "@/types";

/** 服务图标映射 */
export function serviceIcon(id: ServiceId): LucideIcon {
  return id === "qwen4" ? BrainCircuit : Workflow;
}

/** 计算当前真实 pending 动作（本地操作状态优先，其次后端 busy 标记） */
export function resolvePending(
  service: ServiceStatusDto,
  action: ServiceActionState,
): "start" | "stop" | null {
  if (action.pending) return action.pending;
  if (service.busy) {
    return service.busyAction === "stop" ? "stop" : "start";
  }
  return null;
}

/** 是否允许启动：状态已确认、未在监听、无进行中操作（防重复启动） */
export function canStartService(
  service: ServiceStatusDto,
  pending: "start" | "stop" | null,
): boolean {
  if (pending) return false;
  if (service.state === "probing") return false;
  if (service.portListening || service.state === "online" || service.state === "degraded") {
    return false;
  }
  return true;
}

/** 是否允许停止：端口在监听且探测状态已确认、无进行中操作 */
export function canStopService(
  service: ServiceStatusDto,
  pending: "start" | "stop" | null,
): boolean {
  if (pending) return false;
  if (service.state === "probing") return false;
  return service.portListening;
}

/** 单个信息瓦片 */
function Tile({
  icon: Icon,
  label,
  value,
  tone,
}: {
  icon: LucideIcon;
  label: string;
  value: ReactNode;
  tone?: "success" | "danger" | "muted";
}) {
  return (
    <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-secondary)] px-3 py-2.5">
      <div className="flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-wider text-ink-3">
        <Icon className="size-3" />
        {label}
      </div>
      <div
        className={cn(
          "mt-1 truncate text-[13px] font-medium text-ink tabular",
          tone === "success" && "text-[var(--success)]",
          tone === "danger" && "text-[var(--danger)]",
          tone === "muted" && "text-ink-2",
        )}
      >
        {value}
      </div>
    </div>
  );
}

/** 服务操作反馈（真实后端结果，不伪造成功） */
export function ActionFeedback({
  action,
  pending,
}: {
  action: ServiceActionState;
  pending: "start" | "stop" | null;
}) {
  const { t } = useDashboard();
  return (
    <AnimatePresence mode="wait" initial={false}>
      {pending ? (
        <motion.p
          key="pending"
          initial={{ opacity: 0, y: 3 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0 }}
          className="flex items-center gap-2 text-[11px] text-ink-2"
        >
          <Loader2 className="size-3.5 animate-spin text-[var(--accent)]" />
          {pending === "start" ? t("svc.starting") : t("svc.stopping")}
        </motion.p>
      ) : action.error ? (
        <motion.p
          key="error"
          initial={{ opacity: 0, y: 3 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0 }}
          className="flex items-start gap-2 text-[11px] leading-relaxed text-[var(--danger)]"
        >
          <AlertCircle className="mt-0.5 size-3.5 shrink-0" />
          <span className="break-words">{action.error}</span>
        </motion.p>
      ) : action.message ? (
        <motion.p
          key="ok"
          initial={{ opacity: 0, y: 3 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0 }}
          className="flex items-start gap-2 text-[11px] leading-relaxed text-[var(--success)]"
        >
          <CheckCircle2 className="mt-0.5 size-3.5 shrink-0" />
          <span className="break-words">{action.message}</span>
        </motion.p>
      ) : null}
    </AnimatePresence>
  );
}

/** 服务启停按钮组（START / STOP，带状态约束与 Loading） */
export function ServiceActions({
  service,
  action,
  onStart,
  onStop,
  size = "sm",
}: {
  service: ServiceStatusDto;
  action: ServiceActionState;
  onStart: () => void;
  onStop: () => void;
  size?: "sm" | "default";
}) {
  const { t } = useDashboard();
  const pending = resolvePending(service, action);
  const startOk = canStartService(service, pending);
  const stopOk = canStopService(service, pending);
  return (
    <div className="flex items-center gap-2">
      <Button
        variant="success"
        size={size}
        className="flex-1"
        disabled={!startOk}
        onClick={onStart}
        title={startOk ? t("svc.startTitle.ok") : t("svc.startTitle.disabled")}
      >
        {pending === "start" ? (
          <Loader2 className="size-3.5 animate-spin" />
        ) : (
          <Play className="size-3.5" />
        )}
        {pending === "start" ? t("svc.btn.starting") : t("svc.btn.start")}
      </Button>
      <Button
        variant="danger"
        size={size}
        className="flex-1"
        disabled={!stopOk}
        onClick={onStop}
        title={stopOk ? t("svc.stopTitle.ok") : t("svc.stopTitle.disabled")}
      >
        {pending === "stop" ? (
          <Loader2 className="size-3.5 animate-spin" />
        ) : (
          <Square className="size-3.5" />
        )}
        {pending === "stop" ? t("svc.btn.stopping") : t("svc.btn.stop")}
      </Button>
    </div>
  );
}

/** Overview 第三排：AI 服务卡片（名称 / 状态 / 端口 / PID / HTTP / 最后探测 / START / STOP） */
export function ServiceCard({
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
  const httpTone: "success" | "danger" | "muted" =
    service.state === "probing"
      ? "muted"
      : service.httpOk
        ? "success"
        : "danger";
  return (
    <motion.div
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.3, delay, ease: [0.22, 1, 0.36, 1] }}
      whileHover={{ y: -2 }}
      className="h-full"
    >
      <Card className="flex h-full flex-col p-5">
        <div className="flex items-start justify-between gap-3">
          <div className="flex items-center gap-3">
            <span
              className={cn(
                "flex size-10 items-center justify-center rounded-xl border border-[var(--border)] bg-[var(--surface-secondary)]",
                service.id === "qwen4" ? "text-[var(--accent)]" : "text-[var(--success)]",
              )}
            >
              <Icon className="size-5" strokeWidth={1.8} />
            </span>
            <div className="min-w-0">
              <div className="text-[15px] font-semibold tracking-tight text-ink">
                {service.name}
              </div>
              <div className="mt-0.5 text-[10px] font-semibold uppercase tracking-[0.14em] text-ink-3">
                {t(`svc.kind.${service.id}`)}
              </div>
            </div>
          </div>
          <Badge tone={tone}>
            <span className="status-dot" style={{ color: "currentColor" }} />
            {serviceStateLabel(service.state, lang)}
          </Badge>
        </div>

        <div className="mt-4 grid grid-cols-2 gap-2.5 sm:grid-cols-4">
          <Tile icon={Globe} label={t("svc.port")} value={service.port} />
          <Tile icon={Hash} label={t("svc.pid")} value={service.pid ?? "—"} tone={service.pid ? undefined : "muted"} />
          <Tile
            icon={HeartPulse}
            label={t("svc.httpHealth")}
            value={
              service.state === "probing"
                ? "—"
                : service.httpOk
                  ? t("svc.healthy")
                  : t("svc.unreachable")
            }
            tone={httpTone}
          />
          <Tile
            icon={Clock3}
            label={t("svc.lastProbe")}
            value={service.probedAt ?? "—"}
            tone={service.probedAt ? undefined : "muted"}
          />
        </div>

        <div className="mt-4 flex flex-col gap-2.5">
          <ServiceActions service={service} action={action} onStart={onStart} onStop={onStop} />
          <div className="min-h-[16px]">
            <ActionFeedback action={action} pending={pending} />
          </div>
        </div>
      </Card>
    </motion.div>
  );
}
