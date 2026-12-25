import type { ReactNode } from "react";
import { motion } from "motion/react";
import type { LucideIcon } from "lucide-react";

import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";

const TONE_TEXT: Record<string, string> = {
  accent: "text-[var(--accent)]",
  success: "text-[var(--success)]",
  warning: "text-[var(--warning)]",
  danger: "text-[var(--danger)]",
  muted: "text-ink-2",
};

/**
 * GPU 核心指标卡片（KPI）：
 * 二级表面无描边、固定紧凑高度（120px），图标容器仅使用轻量背景，不再嵌套玻璃卡片。
 */
export function GpuMetricCard({
  icon: Icon,
  label,
  value,
  sub,
  tone = "accent",
  loading = false,
  delay = 0,
  className,
  valueClassName,
}: {
  icon: LucideIcon;
  label: string;
  value: ReactNode;
  sub?: ReactNode;
  tone?: keyof typeof TONE_TEXT;
  loading?: boolean;
  delay?: number;
  className?: string;
  /** 覆盖数值区域样式（如型号卡片使用较小字号并允许换行） */
  valueClassName?: string;
}) {
  return (
    <motion.div
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.22, delay, ease: [0.22, 1, 0.36, 1] }}
      className={cn("h-full", className)}
    >
      <div className="card-hover surface-2 flex h-full min-h-[120px] flex-col justify-between gap-2 rounded-xl p-4">
        <div className="flex items-center gap-2">
          <span
            className={cn(
              "flex size-6 shrink-0 items-center justify-center rounded-md bg-[var(--surface-tertiary)]",
              TONE_TEXT[tone],
            )}
          >
            <Icon className="size-3.5" strokeWidth={1.9} />
          </span>
          <span className="truncate text-[11px] font-semibold uppercase tracking-[0.08em] text-ink-3">
            {label}
          </span>
        </div>
        {loading ? (
          <div className="space-y-2">
            <Skeleton className="h-7 w-24" />
            <Skeleton className="h-3 w-16" />
          </div>
        ) : (
          <div className="min-w-0">
            <div
              className={cn(
                "min-w-0",
                valueClassName ??
                  "truncate text-[28px] font-semibold leading-none tracking-tight text-ink tabular",
              )}
            >
              {value}
            </div>
            {sub && <div className="mt-1.5 truncate text-[11px] text-ink-3">{sub}</div>}
          </div>
        )}
      </div>
    </motion.div>
  );
}
