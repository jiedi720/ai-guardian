import { useState, type ReactNode } from "react";
import { motion } from "motion/react";
import {
  AlertCircle,
  ChevronDown,
  Clock3,
  ExternalLink,
  FileText,
  FolderOpen,
  Globe,
  Hash,
  HeartPulse,
  Info,
  Radio,
  Timer,
} from "lucide-react";

import {
  ActionFeedback,
  ServiceActions,
  resolvePending,
  serviceIcon,
} from "@/components/services/ServiceCard";
import { ComfyProgressBody } from "@/components/dashboard/ComfyProgress";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { useDashboard } from "@/hooks/useDashboard";
import { QWEN_CONTEXT_TIERS } from "@/lib/qwenContext";
import { openComfyOutput, openComfyuiPage, openServiceLog } from "@/lib/tauri";
import { cn, normalizeError, serviceStateLabel, serviceStateTone } from "@/lib/utils";
import type { ServiceActionState, ServiceStatusDto } from "@/types";

/** 详情字段（三级内嵌表面，无描边） */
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
    <div className="surface-3 min-w-0 rounded-[10px] px-3 py-2.5">
      <div className="flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-[0.06em] text-ink-3">
        {icon}
        <span className="truncate">{label}</span>
      </div>
      <div
        className={cn(
          "mt-1.5 truncate text-[13px] font-medium text-ink tabular",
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

/** 最近错误提示：默认折叠为两行，长文本可展开查看完整内容 */
function ErrorNotice({ text }: { text: string }) {
  const { t } = useDashboard();
  const [open, setOpen] = useState(false);
  return (
    <div className="mt-3 rounded-xl bg-[var(--danger-soft)] px-3.5 py-2.5 text-[12px] leading-relaxed text-[var(--danger)]">
      <div className="flex items-start gap-2">
        <Info className="mt-0.5 size-3.5 shrink-0" />
        <span className={cn("min-w-0 flex-1 break-words", !open && "line-clamp-2")}>{text}</span>
      </div>
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="mt-1.5 inline-flex items-center gap-1 rounded-md pl-5 text-[11px] font-medium text-[var(--danger)] transition-opacity hover:opacity-80"
      >
        {open ? t("svc.collapse") : t("svc.expand")}
        <ChevronDown className={cn("size-3 transition-transform", open && "rotate-180")} />
      </button>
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
  const { lang, t, comfyProgress, settings, saveSettings } = useDashboard();
  const Icon = serviceIcon(service.id);
  const tone = serviceStateTone(service.state);
  const pending = resolvePending(service, action);
  const probing = service.state === "probing";
  // 打开 ComfyUI 页面失败时的后端错误信息（例如服务刚好停止）
  const [pageError, setPageError] = useState<string | null>(null);
  // 打开输出目录失败时的后端错误信息
  const [outputError, setOutputError] = useState<string | null>(null);
  // ComfyUI 页面仅在端口已监听时可跳转（探测中 / 未运行时禁用按钮）
  const comfyOnline = !probing && service.portListening;

  return (
    <motion.div
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.22, delay, ease: [0.22, 1, 0.36, 1] }}
    >
      <Card className="p-4 sm:p-5">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="flex min-w-0 items-center gap-3">
            <span
              className={cn(
                "flex size-10 shrink-0 items-center justify-center rounded-[10px] bg-[var(--surface-tertiary)]",
                service.id === "qwen4" ? "text-[var(--accent)]" : "text-[var(--success)]",
              )}
            >
              <Icon className="size-[18px]" strokeWidth={1.8} />
            </span>
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="text-[15px] font-semibold tracking-tight text-ink">
                  {service.name}
                </h2>
                <span className="rounded-md bg-[var(--surface-tertiary)] px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-[0.1em] text-ink-3">
                  {t(`svc.kind.${service.id}`)}
                </span>
              </div>
              <p className="mt-0.5 truncate font-mono text-[11px] text-ink-3">{service.displayName}</p>
            </div>
          </div>
          <Badge tone={tone} className="shrink-0 px-2.5 py-1">
            <span className="status-dot" style={{ color: "currentColor" }} />
            {serviceStateLabel(service.state, lang)}
          </Badge>
        </div>

        <div className="mt-4 grid grid-cols-2 gap-2 md:grid-cols-3 xl:grid-cols-6">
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

        {service.lastError && <ErrorNotice text={t("svc.lastError", { error: service.lastError })} />}

        <div className="mt-4 flex flex-col gap-2.5">
          <div className="flex flex-wrap items-center gap-2.5">
            <div className="min-w-[240px] max-w-md flex-1">
              <ServiceActions
                service={service}
                action={action}
                onStart={onStart}
                onStop={onStop}
                size="default"
              />
            </div>
            {service.id === "qwen4" && (
              <div className="flex items-center gap-2">
                <span className="text-[11px] text-ink-3">{t("svc.qwenContextLabel")}</span>
                <div className="relative">
                  <select
                    value={settings.qwenContext}
                    title={t("svc.qwenContextTitle")}
                    aria-label={t("settings.qwenContextAria")}
                    onChange={(e) =>
                      void saveSettings({ qwenContext: Number(e.target.value) }).catch(() => {})
                    }
                    className="h-8 w-[300px] max-w-full cursor-pointer appearance-none rounded-[8px] border border-[var(--border-subtle)] bg-[var(--surface-tertiary)] pl-2.5 pr-7 text-[12px] text-ink outline-none tabular focus:border-[var(--accent)]"
                  >
                    {QWEN_CONTEXT_TIERS.map((tier) => (
                      <option key={tier.tokens} value={tier.tokens}>
                        {t("svc.qwenContextOption", {
                          label: tier.label,
                          tokens: tier.tokens,
                          prompt: tier.promptTps,
                          gen: tier.genTps,
                        })}
                      </option>
                    ))}
                  </select>
                  <ChevronDown className="pointer-events-none absolute right-2 top-1/2 size-3.5 -translate-y-1/2 text-ink-3" />
                </div>
              </div>
            )}
            <Button
              variant="ghost"
              size="sm"
              title={t("svc.openLogTitle")}
              onClick={() => void openServiceLog(service.id).catch(() => {})}
            >
              <FileText className="size-3.5" strokeWidth={1.9} />
              {t("svc.openLog")}
            </Button>
            {service.id === "comfyui" && (
              <Button
                variant="secondary"
                size="sm"
                disabled={!comfyOnline}
                title={comfyOnline ? t("svc.openComfyuiTitle") : t("svc.openComfyuiOffline")}
                onClick={() => {
                  setPageError(null);
                  void openComfyuiPage().catch((err) =>
                    setPageError(normalizeError(err).message),
                  );
                }}
              >
                <ExternalLink className="size-3.5" strokeWidth={1.9} />
                {t("svc.openComfyui")}
              </Button>
            )}
            {service.id === "comfyui" && (
              <Button
                variant="ghost"
                size="sm"
                title={t("svc.openOutputTitle")}
                onClick={() => {
                  setOutputError(null);
                  void openComfyOutput().catch((err) =>
                    setOutputError(normalizeError(err).message),
                  );
                }}
              >
                <FolderOpen className="size-3.5" strokeWidth={1.9} />
                {t("svc.openOutput")}
              </Button>
            )}
          </div>
          {/* ComfyUI 生成中 / 排队中：在服务详情卡内同步展示实时进度 */}
          {service.id === "comfyui" &&
            (comfyProgress.state === "running" || comfyProgress.state === "queued") && (
              <div className="surface-2 rounded-xl px-3.5 py-3">
                <ComfyProgressBody progress={comfyProgress} />
              </div>
            )}
          {outputError && (
            <p className="flex items-start gap-1.5 text-[11px] leading-relaxed text-[var(--danger)]">
              <AlertCircle className="mt-0.5 size-3.5 shrink-0" />
              <span className="break-words">
                {t("svc.openOutputFailed", { error: outputError })}
              </span>
            </p>
          )}
          {pageError && (
            <p className="flex items-start gap-1.5 text-[11px] leading-relaxed text-[var(--danger)]">
              <AlertCircle className="mt-0.5 size-3.5 shrink-0" />
              <span className="break-words">{t("svc.openComfyuiFailed", { error: pageError })}</span>
            </p>
          )}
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
