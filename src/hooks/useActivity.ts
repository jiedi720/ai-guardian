import { useCallback, useEffect, useMemo, useState } from "react";

import * as api from "@/lib/tauri";
import { normalizeError } from "@/lib/utils";
import type { ActivityEntryDto, ActivityKind } from "@/types";

/** 活动日志每页条数 */
export const ACTIVITY_PAGE_SIZE = 20;

export interface UseActivityResult {
  logs: ActivityEntryDto[];
  filtered: ActivityEntryDto[];
  paged: ActivityEntryDto[];
  loading: boolean;
  error: string | null;
  query: string;
  setQuery: (q: string) => void;
  kindFilter: ActivityKind | "all";
  setKindFilter: (k: ActivityKind | "all") => void;
  page: number;
  setPage: (p: number) => void;
  pageCount: number;
  clearLogs: () => Promise<void>;
  clearing: boolean;
}

/** 活动日志 Hook：完整日志加载、搜索、类型筛选、分页与清空（卸载时清理监听） */
export function useActivity(): UseActivityResult {
  const [logs, setLogs] = useState<ActivityEntryDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [kindFilter, setKindFilter] = useState<ActivityKind | "all">("all");
  const [page, setPage] = useState(1);
  const [clearing, setClearing] = useState(false);

  useEffect(() => {
    let disposed = false;
    let unlisten: Array<() => void> = [];

    const load = async () => {
      try {
        const data = await api.getActivityLogs();
        if (!disposed) {
          setLogs(data);
          setError(null);
          setLoading(false);
        }
      } catch (err) {
        if (!disposed) {
          setError(normalizeError(err).message);
          setLoading(false);
        }
      }
    };

    void (async () => {
      await load();
      const subs = await Promise.all([
        api.subscribe<ActivityEntryDto>(api.EVENTS.activityNew, (entry) => {
          setLogs((prev) => [entry, ...prev.filter((e) => e.id !== entry.id)]);
        }),
        api.subscribe<unknown>(api.EVENTS.activityCleared, () => {
          setLogs([]);
        }),
      ]);
      if (disposed) {
        subs.forEach((u) => u());
        return;
      }
      unlisten = subs;
    })();

    return () => {
      disposed = true;
      unlisten.forEach((u) => u());
    };
  }, []);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return logs.filter((entry) => {
      if (kindFilter !== "all" && entry.kind !== kindFilter) return false;
      if (q && !entry.message.toLowerCase().includes(q) && !entry.time.includes(q)) {
        return false;
      }
      return true;
    });
  }, [logs, query, kindFilter]);

  // 筛选条件变化时回到第一页
  useEffect(() => {
    setPage(1);
  }, [query, kindFilter]);

  const pageCount = Math.max(1, Math.ceil(filtered.length / ACTIVITY_PAGE_SIZE));
  const safePage = Math.min(page, pageCount);
  const paged = useMemo(() => {
    const start = (safePage - 1) * ACTIVITY_PAGE_SIZE;
    return filtered.slice(start, start + ACTIVITY_PAGE_SIZE);
  }, [filtered, safePage]);

  /** 清空日志（后端清空并广播 activity://cleared） */
  const clearLogs = useCallback(async () => {
    setClearing(true);
    try {
      const data = await api.clearActivityLogs();
      setLogs(data);
      setError(null);
    } catch (err) {
      setError(normalizeError(err).message);
    } finally {
      setClearing(false);
    }
  }, []);

  return {
    logs,
    filtered,
    paged,
    loading,
    error,
    query,
    setQuery,
    kindFilter,
    setKindFilter,
    page: safePage,
    setPage,
    pageCount,
    clearLogs,
    clearing,
  };
}
