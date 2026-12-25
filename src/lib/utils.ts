import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

import { translate, type Language } from "@/lib/i18n";
import type {
  ActivityKind,
  GpuState,
  ServiceState,
  SystemStatus,
} from "@/types";

/** Tailwind 类名合并 */
export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

/** MB → GB 数值（保留一位小数） */
export function toGb(mb: number): number {
  return mb / 1024;
}

/** MB → 形如 "2.0 GB" 的文本 */
export function formatGb(mb: number): string {
  return `${toGb(mb).toFixed(1)} GB`;
}

/** MB → 形如 "2.0 / 24.0 GB" 的文本 */
export function formatVram(usedMb: number, totalMb: number): string {
  return `${toGb(usedMb).toFixed(1)} / ${toGb(totalMb).toFixed(1)} GB`;
}

/** 毫秒时间戳 → 本地 HH:MM:SS */
export function formatClock(ts: number): string {
  const d = new Date(ts);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

/** 状态色（映射到 CSS Token 变量，随主题切换） */
export function gpuStateTone(state: GpuState): "success" | "warning" | "danger" | "muted" {
  switch (state) {
    case "online":
      return "success";
    case "stale":
      return "warning";
    case "error":
      return "danger";
    default:
      return "muted";
  }
}

/** GPU 状态展示文案（按语言） */
export function gpuStateLabel(state: GpuState, lang: Language): string {
  return translate(lang, `gpu.state.${state}`);
}

/** 服务状态色 */
export function serviceStateTone(
  state: ServiceState,
): "success" | "warning" | "danger" | "muted" | "accent" {
  switch (state) {
    case "online":
      return "success";
    case "degraded":
    case "probing":
      return "warning";
    case "error":
    case "timeout":
      return "danger";
    case "offline":
      return "muted";
  }
}

/** 服务状态展示文案（按语言） */
export function serviceStateLabel(state: ServiceState, lang: Language): string {
  return translate(lang, `svc.state.${state}`);
}

/** 活动日志级别色 */
export function activityTone(kind: ActivityKind): "muted" | "accent" | "success" | "warning" | "danger" {
  switch (kind) {
    case "ok":
      return "success";
    case "warn":
      return "warning";
    case "error":
      return "danger";
    case "action":
      return "accent";
    default:
      return "muted";
  }
}

/** 活动日志级别展示标签（按语言） */
export function activityLabel(kind: ActivityKind, lang: Language): string {
  return translate(lang, `act.kind.${kind}`);
}

/** 汇总系统状态：与旧 TUI 语义一致（BUSY / SYNCING / ATTENTION / OPERATIONAL） */
export function computeSystemStatus(
  input: {
    gpuState: GpuState;
    serviceStates: ServiceState[];
    anyBusy: boolean;
  },
  lang: Language,
): { status: SystemStatus; label: string; description: string } {
  const { gpuState, serviceStates, anyBusy } = input;
  if (anyBusy) {
    return {
      status: "busy",
      label: translate(lang, "sys.busy"),
      description: translate(lang, "sys.desc.busy"),
    };
  }
  const all = [gpuState, ...serviceStates];
  if (all.some((s) => s === "initializing" || s === "probing")) {
    return {
      status: "syncing",
      label: translate(lang, "sys.syncing"),
      description: translate(lang, "sys.desc.syncing"),
    };
  }
  const attention =
    gpuState === "error" ||
    gpuState === "stale" ||
    serviceStates.some(
      (s) => s === "degraded" || s === "error" || s === "timeout",
    );
  if (attention) {
    return {
      status: "attention",
      label: translate(lang, "sys.attention"),
      description: translate(lang, "sys.desc.attention"),
    };
  }
  return {
    status: "operational",
    label: translate(lang, "sys.operational"),
    description: translate(lang, "sys.desc.operational"),
  };
}

/** 将未知异常规范化为 { code, message } */
export function normalizeError(err: unknown): { code: string; message: string } {
  if (err && typeof err === "object") {
    const maybe = err as { code?: unknown; message?: unknown };
    if (typeof maybe.message === "string") {
      return {
        code: typeof maybe.code === "string" ? maybe.code : "ERROR",
        message: maybe.message,
      };
    }
  }
  if (typeof err === "string") {
    return { code: "ERROR", message: err };
  }
  return { code: "ERROR", message: "Unknown error" };
}
