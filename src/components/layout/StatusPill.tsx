import { cn } from "@/lib/utils";
import type { SystemStatus } from "@/types";

const TONE: Record<SystemStatus, { dot: string; text: string; bg: string }> = {
  operational: {
    dot: "bg-[var(--success)]",
    text: "text-[var(--success)]",
    bg: "bg-[var(--success-soft)]",
  },
  attention: {
    dot: "bg-[var(--warning)]",
    text: "text-[var(--warning)]",
    bg: "bg-[var(--warning-soft)]",
  },
  syncing: {
    dot: "bg-[var(--accent)]",
    text: "text-[var(--accent)]",
    bg: "bg-[var(--accent-soft)]",
  },
  busy: {
    dot: "bg-[var(--warning)]",
    text: "text-[var(--warning)]",
    bg: "bg-[var(--warning-soft)]",
  },
};

/** 系统状态药丸（无描边，仅柔和背景 + 状态色；颜色随状态平滑过渡） */
export function StatusPill({
  status,
  label,
  className,
  compact = false,
}: {
  status: SystemStatus;
  label: string;
  className?: string;
  compact?: boolean;
}) {
  const tone = TONE[status];
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[11px] font-semibold tracking-wide transition-colors duration-300",
        tone.bg,
        tone.text,
        className,
      )}
      title={label}
    >
      <span
        className={cn(
          "status-dot transition-colors duration-300",
          tone.dot,
          status === "syncing" && "animate-pulse",
        )}
      />
      {!compact && label}
    </span>
  );
}
