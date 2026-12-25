import { useId } from "react";
import {
  Area,
  AreaChart,
  CartesianGrid,
  Line,
  LineChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";

import type { GpuChartPoint } from "@/hooks/useGpu";
import { useDashboard } from "@/hooks/useDashboard";

const TOOLTIP_STYLE = {
  background: "var(--surface-solid)",
  border: "1px solid var(--border-highlight)",
  borderRadius: 12,
  boxShadow: "0 16px 40px -20px rgba(0, 0, 0, 0.8)",
  fontSize: 12,
  color: "var(--text-primary)",
  padding: "8px 12px",
} as const;

/** 实时利用率迷你曲线（Overview 面板使用） */
export function LiveUtilChart({ data }: { data: GpuChartPoint[] }) {
  const { t } = useDashboard();
  const gid = useId().replace(/:/g, "");
  if (data.length === 0) {
    return (
      <div className="flex h-[200px] items-center justify-center text-xs text-ink-3">
        {t("chart.waiting")}
      </div>
    );
  }
  return (
    <div className="h-[200px] w-full">
      <ResponsiveContainer width="100%" height="100%">
        <AreaChart data={data} margin={{ top: 8, right: 6, left: -14, bottom: 0 }}>
          <defs>
            <linearGradient id={`live-${gid}`} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="var(--accent)" stopOpacity={0.42} />
              <stop offset="100%" stopColor="var(--accent)" stopOpacity={0} />
            </linearGradient>
          </defs>
          <CartesianGrid strokeDasharray="3 6" vertical={false} />
          <XAxis dataKey="time" tickLine={false} axisLine={false} minTickGap={44} />
          <YAxis domain={[0, 100]} tickLine={false} axisLine={false} width={40} tickFormatter={(v: number) => `${v}%`} />
          <Tooltip
            contentStyle={TOOLTIP_STYLE}
            labelStyle={{ color: "var(--text-secondary)", marginBottom: 4 }}
            itemStyle={{ color: "var(--text-primary)", padding: 0 }}
            labelFormatter={(label) => t("chart.time", { label: String(label) })}
            formatter={(value) => [`${Number(value).toFixed(0)}%`, t("chart.gpuUtil")]}
          />
          <Area
            type="monotone"
            dataKey="util"
            stroke="var(--accent)"
            strokeWidth={2}
            fill={`url(#live-${gid})`}
            isAnimationActive={false}
            dot={false}
            activeDot={{ r: 3, strokeWidth: 0, fill: "var(--accent)" }}
          />
        </AreaChart>
      </ResponsiveContainer>
    </div>
  );
}

/** GPU Monitor 历史曲线：面积图 / 折线图，数据全部来自真实采样记录 */
export function TelemetryChart({
  data,
  dataKey,
  name,
  unit,
  color,
  variant = "area",
  domain,
}: {
  data: GpuChartPoint[];
  dataKey: "util" | "vramPct" | "tempC";
  name: string;
  unit: string;
  color: string;
  variant?: "area" | "line";
  domain?: [number | string | ((min: number) => number), number | string | ((max: number) => number)];
}) {
  const { t } = useDashboard();
  const gid = useId().replace(/:/g, "");
  if (data.length === 0) {
    return (
      <div className="flex h-[200px] items-center justify-center text-xs text-ink-3">
        {t("chart.empty")}
      </div>
    );
  }

  const yDomain = domain ?? [0, 100];
  const tooltip = (
    <Tooltip
      contentStyle={TOOLTIP_STYLE}
      labelStyle={{ color: "var(--text-secondary)", marginBottom: 4 }}
      itemStyle={{ color: "var(--text-primary)", padding: 0 }}
      labelFormatter={(label) => t("chart.time", { label: String(label) })}
      formatter={(value) => [
        `${Number(value).toFixed(unit === "°C" ? 0 : 1)}${unit}`,
        name,
      ]}
    />
  );
  const axes = (
    <>
      <CartesianGrid strokeDasharray="3 6" vertical={false} />
      <XAxis dataKey="time" tickLine={false} axisLine={false} minTickGap={44} />
      <YAxis
        domain={yDomain}
        tickLine={false}
        axisLine={false}
        width={44}
        tickFormatter={(v: number) => `${v}${unit === "%" ? "%" : ""}`}
      />
    </>
  );

  return (
    <div className="h-[200px] w-full">
      <ResponsiveContainer width="100%" height="100%">
        {variant === "area" ? (
          <AreaChart data={data} margin={{ top: 8, right: 6, left: -10, bottom: 0 }}>
            <defs>
              <linearGradient id={`area-${gid}`} x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor={color} stopOpacity={0.38} />
                <stop offset="100%" stopColor={color} stopOpacity={0} />
              </linearGradient>
            </defs>
            {axes}
            {tooltip}
            <Area
              type="monotone"
              dataKey={dataKey}
              stroke={color}
              strokeWidth={2}
              fill={`url(#area-${gid})`}
              isAnimationActive={false}
              dot={false}
              activeDot={{ r: 3, strokeWidth: 0, fill: color }}
            />
          </AreaChart>
        ) : (
          <LineChart data={data} margin={{ top: 8, right: 6, left: -10, bottom: 0 }}>
            {axes}
            {tooltip}
            <Line
              type="monotone"
              dataKey={dataKey}
              stroke={color}
              strokeWidth={2}
              isAnimationActive={false}
              dot={false}
              activeDot={{ r: 3, strokeWidth: 0, fill: color }}
            />
          </LineChart>
        )}
      </ResponsiveContainer>
    </div>
  );
}
