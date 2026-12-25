import { useMemo, useState } from "react";

import { useDashboard } from "@/hooks/useDashboard";
import type { GpuHistoryPoint } from "@/types";

export type GpuRange = "1m" | "5m" | "15m";

const RANGE_SPAN_MS: Record<GpuRange, number> = {
  "1m": 60_000,
  "5m": 300_000,
  "15m": 900_000,
};

export interface GpuChartPoint {
  ts: number;
  time: string;
  util: number;
  vramPct: number;
  tempC: number;
}

/** GPU 监控 Hook：当前状态 + 按时间范围筛选的真实历史采样 */
export function useGpu() {
  const { gpu, history, connection } = useDashboard();
  const [range, setRange] = useState<GpuRange>("5m");

  const filtered: GpuHistoryPoint[] = useMemo(() => {
    if (history.length === 0) return [];
    const latest = history[history.length - 1].ts;
    const cutoff = latest - RANGE_SPAN_MS[range];
    return history.filter((p) => p.ts >= cutoff);
  }, [history, range]);

  const chartData: GpuChartPoint[] = useMemo(
    () =>
      filtered.map((p) => ({
        ts: p.ts,
        time: p.time,
        util: p.util,
        vramPct: p.vramPct,
        tempC: p.tempC,
      })),
    [filtered],
  );

  return {
    gpu,
    snapshot: gpu.snapshot,
    history: filtered,
    allHistory: history,
    chartData,
    range,
    setRange,
    connection,
  };
}
