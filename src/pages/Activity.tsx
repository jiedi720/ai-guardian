import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  ChevronDown,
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

/** 超过该长度的日志默认折叠为单行，点击可展开查看完整内容 */
const EXPAND_THRESHOLD = 72;

/** Activity 页面：紧凑日志列表（搜索 / 类型筛选 / 长日志展开 / 分页 / 确认清空） */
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
  const [expanded, setExpanded] = useState<Set<number>>(() => new Set());

  const rangeStart = filtered.length === 0 ? 0 : (page - 1) * ACTIVITY_PAGE_SIZE + 1;
  const rangeEnd = Math.min(filtered.length, page * ACTIVITY_PAGE_SIZE);

  /** 确认后清空日志 */
  const handleClear = async () => {
    await clearLogs();
    setConfirmOpen(false);
  };

  /** 切换单条长日志的展开 / 折叠状态 */
  const toggleExpanded = (id: number) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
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

      <div className="space-y-3">
        {/* 搜索与筛选 */}
        <div className="surface-2 flex flex-wrap items-center gap-2.5 rounded-xl p-2.5">
          <div className="relative min-w-[200px] flex-1">
            <Search className="pointer-events-none absolute left-3 top-1/2 size-3.5 -translate-y-1/2 text-ink-3" />
            <Input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t("activity.searchPlaceholder")}
              className="pl-8 pr-8"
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
          <div className="surface-3 flex flex-wrap items-center gap-0.5 rounded-[9px] p-0.5">
            {KIND_FILTERS.map((k) => (
              <button
                key={k.key}
                type="button"
                onClick={() => setKindFilter(k.key)}
                className={cn(
                  "relative rounded-[7px] px-2.5 py-1.5 text-[11px] font-semibold tracking-wide transition-colors",
                  kindFilter === k.key ? "text-[#0b1020]" : "text-ink-2 hover:text-ink",
                )}
              >
                {kindFilter === k.key && (
                  <motion.span
                    layoutId="activity-filter-pill"
                    className="absolute inset-0 rounded-[7px] bg-[var(--accent)]"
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
        </div>

        {/* 紧凑日志列表 */}
        <Card className="overflow-hidden">
          {loading ? (
            <div className="space-y-2.5 p-4">
              {Array.from({ length: 8 }).map((_, i) => (
                <Skeleton key={i} className="h-6 w-full" />
              ))}
            </div>
          ) : error ? (
            <div className="p-6 text-center text-sm text-[var(--danger)]">{error}</div>
          ) : paged.length === 0 ? (
            <div className="flex flex-col items-center justify-center gap-2 py-12 text-ink-3">
              <ScrollText className="size-6 opacity-60" />
              <span className="text-xs">
                {logs.length === 0 ? t("activity.emptyLog") : t("activity.emptyFilter")}
              </span>
            </div>
          ) : (
            <ul className="divide-y divide-[var(--divider)]">
              <AnimatePresence initial={false}>
                {paged.map((entry) => {
                  const long = entry.message.length > EXPAND_THRESHOLD || entry.message.includes("\n");
                  const isOpen = expanded.has(entry.id);
                  return (
                    <motion.li
                      key={entry.id}
                      layout="position"
                      initial={{ opacity: 0, y: -4 }}
                      animate={{ opacity: 1, y: 0 }}
                      exit={{ opacity: 0 }}
                      transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
                      className={cn(
                        "flex items-start gap-2.5 px-4 py-2 transition-colors hover:bg-[var(--surface-secondary)]",
                        long && "cursor-pointer",
                      )}
                      onClick={long ? () => toggleExpanded(entry.id) : undefined}
                    >
                      <span className="mt-[3px] w-[56px] shrink-0 font-mono text-[11px] text-ink-3 tabular">
                        {entry.time}
                      </span>
                      <Badge
                        tone={activityTone(entry.kind)}
                        className="mt-[1px] w-[56px] shrink-0 justify-center px-1 py-0.5 text-[10px]"
                      >
                        {activityLabel(entry.kind, lang)}
                      </Badge>
                      <span
                        className={cn(
                          "min-w-0 flex-1 text-[12.5px] leading-relaxed text-ink-2",
                          !isOpen && "truncate",
                          isOpen && "whitespace-pre-wrap break-words",
                        )}
                        title={long && !isOpen ? entry.message : undefined}
                      >
                        {entry.message}
                      </span>
                      {long && (
                        <ChevronDown
                          className={cn(
                            "mt-1 size-3.5 shrink-0 text-ink-3 transition-transform",
                            isOpen && "rotate-180",
                          )}
                        />
                      )}
                    </motion.li>
                  );
                })}
              </AnimatePresence>
            </ul>
          )}

          {/* 分页 */}
          {!loading && !error && filtered.length > 0 && (
            <div className="flex items-center justify-between border-t border-[var(--divider)] px-4 py-2.5">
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
