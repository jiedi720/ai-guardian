import type { ReactNode } from "react";
import { motion } from "motion/react";
import type { LucideIcon } from "lucide-react";

import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";

const TONE_TEXT: Record<string, string> = {
  accent: "text-[var(--accent)]",
  success: "text-[var(--success)]",
  warning: "text-[var(--warning)]",
  danger: "text-[var(--danger)]",
  muted: "text-ink-2",
};

/** GPU 核心指标卡片：图标 + 标签 + 主数值 + 辅助说明 */
export function GpuMetricCard({
  icon: Icon,
  label,
  value,
  sub,
  tone = "accent",
  loading = false,
  delay = 0,
  className,
}: {
  icon: LucideIcon;
  label: string;
  value: ReactNode;
  sub?: ReactNode;
  tone?: keyof typeof TONE_TEXT;
  loading?: boolean;
  delay?: number;
  className?: string;
}) {
  return (
    <motion.div
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.3, delay, ease: [0.22, 1, 0.36, 1] }}
      whileHover={{ y: -2 }}
      className={cn("h-full", className)}
    >
      <Card className="flex h-full flex-col justify-between gap-3 p-4">
        <div className="flex items-center gap-2.5">
          <span
            className={cn(
              "flex size-8 items-center justify-center rounded-lg bg-[var(--surface-secondary)] border border-[var(--border)]",
              TONE_TEXT[tone],
            )}
          >
            <Icon className="size-4" strokeWidth={1.9} />
          </span>
          <span className="text-[11px] font-semibold uppercase tracking-wider text-ink-3">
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
            <div className="truncate text-[24px] font-semibold leading-tight tracking-tight text-ink tabular">
              {value}
            </div>
            {sub && <div className="mt-1 truncate text-xs text-ink-2">{sub}</div>}
          </div>
        )}
      </Card>
    </motion.div>
  );
}
