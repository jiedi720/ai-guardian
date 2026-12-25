import { cn } from "@/lib/utils";
import type { SystemStatus } from "@/types";

const TONE: Record<SystemStatus, { dot: string; text: string; bg: string; border: string }> = {
  operational: {
    dot: "bg-[var(--success)]",
    text: "text-[var(--success)]",
    bg: "bg-[var(--success-soft)]",
    border: "border-[rgba(85,214,164,0.3)]",
  },
  attention: {
    dot: "bg-[var(--warning)]",
    text: "text-[var(--warning)]",
    bg: "bg-[var(--warning-soft)]",
    border: "border-[rgba(242,184,102,0.3)]",
  },
  syncing: {
    dot: "bg-[var(--accent)]",
    text: "text-[var(--accent)]",
    bg: "bg-[var(--accent-soft)]",
    border: "border-[rgba(139,156,255,0.3)]",
  },
  busy: {
    dot: "bg-[var(--warning)]",
    text: "text-[var(--warning)]",
    bg: "bg-[var(--warning-soft)]",
    border: "border-[rgba(242,184,102,0.3)]",
  },
};

/** 系统状态药丸（颜色 + 指示器随状态过渡） */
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
        "inline-flex items-center gap-2 rounded-full border px-3 py-1 text-[11px] font-semibold tracking-wider transition-colors duration-300",
        tone.bg,
        tone.text,
        tone.border,
        className,
      )}
      title={label}
    >
      <span
        className={cn(
          "size-1.5 rounded-full transition-colors duration-300",
          tone.dot,
          status === "syncing" && "animate-pulse",
        )}
      />
      {!compact && label}
    </span>
  );
}
