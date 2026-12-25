import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  ChevronLeft,
  ChevronRight,
  Search,
  ScrollText,
  Trash2,
  X,
} from "lucide-react";

import { PageHeader } from "@/components/layout/PageHeader";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { ACTIVITY_PAGE_SIZE, useActivity } from "@/hooks/useActivity";
import { useDashboard } from "@/hooks/useDashboard";
import { activityLabel, activityTone, cn } from "@/lib/utils";
import type { ActivityKind } from "@/types";

const KIND_FILTERS: Array<{ key: ActivityKind | "all"; labelKey: string }> = [
  { key: "all", labelKey: "act.filter.all" },
  { key: "action", labelKey: "act.filter.action" },
  { key: "ok", labelKey: "act.filter.ok" },
  { key: "info", labelKey: "act.filter.info" },
  { key: "warn", labelKey: "act.filter.warn" },
  { key: "error", labelKey: "act.filter.error" },
];

/** Activity 页面：完整活动记录（搜索 / 类型筛选 / 分页 / 确认清空） */
export function ActivityPage() {
  const {
    logs,
    filtered,
    paged,
    loading,
    error,
    query,
    setQuery,
    kindFilter,
    setKindFilter,
    page,
    setPage,
    pageCount,
    clearLogs,
    clearing,
  } = useActivity();
  const { lang, t } = useDashboard();
  const [confirmOpen, setConfirmOpen] = useState(false);

  const rangeStart = filtered.length === 0 ? 0 : (page - 1) * ACTIVITY_PAGE_SIZE + 1;
  const rangeEnd = Math.min(filtered.length, page * ACTIVITY_PAGE_SIZE);

  /** 确认后清空日志 */
  const handleClear = async () => {
    await clearLogs();
    setConfirmOpen(false);
  };

  return (
    <>
      <PageHeader
        title={t("activity.title")}
        description={t("activity.desc")}
        actions={
          <Button
            variant="outline"
            size="sm"
            onClick={() => setConfirmOpen(true)}
            disabled={logs.length === 0 || clearing}
          >
            <Trash2 className="size-3.5" />
            {t("activity.clear")}
          </Button>
        }
      />

      <div className="space-y-4">
        {/* 搜索与筛选 */}
        <Card subtle className="flex flex-wrap items-center gap-3 p-3">
          <div className="relative min-w-[220px] flex-1">
            <Search className="pointer-events-none absolute left-3 top-1/2 size-3.5 -translate-y-1/2 text-ink-3" />
            <Input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t("activity.searchPlaceholder")}
              className="pl-9 pr-8"
            />
            {query && (
              <button
                type="button"
                onClick={() => setQuery("")}
                className="absolute right-2.5 top-1/2 -translate-y-1/2 rounded p-0.5 text-ink-3 hover:text-ink"
                title={t("activity.clearSearch")}
              >
                <X className="size-3.5" />
              </button>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-1 rounded-xl border border-[var(--border)] bg-[var(--surface-secondary)] p-1">
            {KIND_FILTERS.map((k) => (
              <button
                key={k.key}
                type="button"
                onClick={() => setKindFilter(k.key)}
                className={cn(
                  "relative rounded-lg px-2.5 py-1.5 text-[11px] font-semibold tracking-wide transition-colors",
                  kindFilter === k.key ? "text-[#0b1020]" : "text-ink-2 hover:text-ink",
                )}
              >
                {kindFilter === k.key && (
                  <motion.span
                    layoutId="activity-filter-pill"
                    className="absolute inset-0 rounded-lg bg-[var(--accent)]"
                    transition={{ type: "spring", stiffness: 420, damping: 34 }}
                  />
                )}
                <span className="relative z-10">{t(k.labelKey)}</span>
              </button>
            ))}
          </div>
          <span className="ml-auto text-[11px] text-ink-3 tabular">
            {t("activity.count", { shown: filtered.length, total: logs.length })}
          </span>
        </Card>

        {/* 日志列表 */}
        <Card className="overflow-hidden">
          {loading ? (
            <div className="space-y-3 p-5">
              {Array.from({ length: 8 }).map((_, i) => (
                <Skeleton key={i} className="h-8 w-full" />
              ))}
            </div>
          ) : error ? (
            <div className="p-6 text-center text-sm text-[var(--danger)]">{error}</div>
          ) : paged.length === 0 ? (
            <div className="flex flex-col items-center justify-center gap-2 py-14 text-ink-3">
              <ScrollText className="size-6 opacity-60" />
              <span className="text-xs">
                {logs.length === 0 ? t("activity.emptyLog") : t("activity.emptyFilter")}
              </span>
            </div>
          ) : (
            <ul className="divide-y divide-[var(--border)]">
              <AnimatePresence initial={false}>
                {paged.map((entry) => (
                  <motion.li
                    key={entry.id}
                    layout="position"
                    initial={{ opacity: 0, y: -6 }}
                    animate={{ opacity: 1, y: 0 }}
                    exit={{ opacity: 0 }}
                    transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
                    className="flex items-start gap-3 px-5 py-3 hover:bg-[var(--surface-secondary)]"
                  >
                    <span className="mt-0.5 w-[64px] shrink-0 font-mono text-[11px] text-ink-3 tabular">
                      {entry.time}
                    </span>
                    <Badge tone={activityTone(entry.kind)} className="mt-0.5 w-[68px] shrink-0 justify-center px-1.5">
                      {activityLabel(entry.kind, lang)}
                    </Badge>
                    <span className="min-w-0 flex-1 break-words text-[13px] leading-relaxed text-ink-2">
                      {entry.message}
                    </span>
                  </motion.li>
                ))}
              </AnimatePresence>
            </ul>
          )}

          {/* 分页 */}
          {!loading && !error && filtered.length > 0 && (
            <div className="flex items-center justify-between border-t border-[var(--border)] px-5 py-3">
              <span className="text-[11px] text-ink-3 tabular">
                {t("activity.showing", { start: rangeStart, end: rangeEnd, total: filtered.length })}
              </span>
              <div className="flex items-center gap-2">
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={page <= 1}
                  onClick={() => setPage(page - 1)}
                >
                  <ChevronLeft className="size-3.5" />
                  {t("activity.prev")}
                </Button>
                <span className="text-[11px] text-ink-2 tabular">
                  {t("activity.page", { page, count: pageCount })}
                </span>
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={page >= pageCount}
                  onClick={() => setPage(page + 1)}
                >
                  {t("activity.next")}
                  <ChevronRight className="size-3.5" />
                </Button>
              </div>
            </div>
          )}
        </Card>
      </div>

      {/* 清空确认 */}
      <Dialog open={confirmOpen} onOpenChange={setConfirmOpen}>
        <DialogContent>
          <DialogTitle>{t("activity.dialogTitle")}</DialogTitle>
          <DialogDescription>
            {t("activity.dialogDesc", { count: logs.length })}
          </DialogDescription>
          <DialogFooter>
            <Button variant="secondary" size="sm" onClick={() => setConfirmOpen(false)} disabled={clearing}>
              {t("activity.cancel")}
            </Button>
            <Button variant="danger" size="sm" onClick={() => void handleClear()} disabled={clearing}>
              <Trash2 className="size-3.5" />
              {clearing ? t("activity.clearing") : t("activity.clear")}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
