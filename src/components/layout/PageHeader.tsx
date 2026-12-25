import type { ReactNode } from "react";
import { RefreshCw } from "lucide-react";
import { motion } from "motion/react";

import { StatusPill } from "@/components/layout/StatusPill";
import { Button } from "@/components/ui/button";
import { useDashboard } from "@/hooks/useDashboard";
import { cn, formatClock } from "@/lib/utils";

/** 页面顶部栏：标题 / 说明 / 系统状态 / 手动刷新 */
export function PageHeader({
  title,
  description,
  actions,
}: {
  title: string;
  description: string;
  actions?: ReactNode;
}) {
  const { system, refreshing, refresh, lastSyncedAt, connection, t } = useDashboard();
  return (
    <header className="flex flex-wrap items-start justify-between gap-4 pb-5">
      <div className="min-w-0">
        <motion.h1
          initial={{ opacity: 0, y: 4 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.25 }}
          className="text-[22px] font-semibold tracking-tight text-ink"
        >
          {title}
        </motion.h1>
        <p className="mt-1 max-w-2xl text-[13px] leading-relaxed text-ink-2">{description}</p>
      </div>
      <div className="flex shrink-0 items-center gap-2.5">
        {actions}
        <StatusPill status={system.status} label={system.label} />
        <span className="hidden text-[11px] text-ink-3 lg:inline tabular">
          {connection === "live" && lastSyncedAt
            ? t("header.synced", { time: formatClock(lastSyncedAt) })
            : t("header.noSync")}
        </span>
        <Button variant="secondary" size="sm" onClick={() => void refresh()} disabled={refreshing}>
          <RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
          {t("header.refresh")}
        </Button>
      </div>
    </header>
  );
}
