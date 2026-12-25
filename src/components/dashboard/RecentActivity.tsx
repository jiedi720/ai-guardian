import { Link } from "react-router-dom";
import { AnimatePresence, motion } from "motion/react";
import { ArrowRight, ScrollText } from "lucide-react";

import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { useDashboard } from "@/hooks/useDashboard";
import { activityLabel, activityTone } from "@/lib/utils";

/** Overview 第四排：最近活动（紧凑列表，最多 8 条，新事件轻量动画进入） */
export function RecentActivity({ limit = 8 }: { limit?: number }) {
  const { recentActivity, lang, t } = useDashboard();
  const entries = recentActivity.slice(0, limit);

  return (
    <Card>
      <CardHeader>
        <div>
          <CardTitle className="flex items-center gap-2">
            <ScrollText className="size-4 text-[var(--accent)]" strokeWidth={1.9} />
            {t("recent.title")}
          </CardTitle>
          <CardDescription>{t("recent.desc")}</CardDescription>
        </div>
        <Link
          to="/activity"
          className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-[11.5px] font-medium text-[var(--accent)] transition-colors hover:bg-[var(--accent-soft)]"
        >
          {t("recent.viewAll")} <ArrowRight className="size-3.5" />
        </Link>
      </CardHeader>
      <CardContent className="pt-1">
        {entries.length === 0 ? (
          <div className="surface-3 flex h-[96px] items-center justify-center rounded-xl text-xs text-ink-3">
            {t("recent.empty")}
          </div>
        ) : (
          <ul className="divide-y divide-[var(--divider)]">
            <AnimatePresence initial={false}>
              {entries.map((entry) => (
                <motion.li
                  key={entry.id}
                  layout="position"
                  initial={{ opacity: 0, y: -4 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
                  className="flex items-center gap-3 py-2 first:pt-1 last:pb-1"
                >
                  <span className="w-[58px] shrink-0 font-mono text-[11px] text-ink-3 tabular">
                    {entry.time}
                  </span>
                  <Badge tone={activityTone(entry.kind)} className="w-[60px] shrink-0 justify-center px-1.5">
                    {activityLabel(entry.kind, lang)}
                  </Badge>
                  <span className="min-w-0 flex-1 truncate text-[12.5px] text-ink-2" title={entry.message}>
                    {entry.message}
                  </span>
                </motion.li>
              ))}
            </AnimatePresence>
          </ul>
        )}
      </CardContent>
    </Card>
  );
}
