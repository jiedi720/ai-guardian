import * as React from "react";
import { cva, type VariantProps } from "class-variance-authority";

import { cn } from "@/lib/utils";

// 状态徽标：统一的状态色语言
const badgeVariants = cva(
  "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] font-semibold uppercase tracking-wider",
  {
    variants: {
      tone: {
        muted:
          "border-[var(--border)] bg-[var(--surface-secondary)] text-ink-2",
        accent:
          "border-[rgba(139,156,255,0.35)] bg-[var(--accent-soft)] text-[var(--accent)]",
        success:
          "border-[rgba(85,214,164,0.35)] bg-[var(--success-soft)] text-[var(--success)]",
        warning:
          "border-[rgba(242,184,102,0.35)] bg-[var(--warning-soft)] text-[var(--warning)]",
        danger:
          "border-[rgba(240,120,120,0.35)] bg-[var(--danger-soft)] text-[var(--danger)]",
      },
    },
    defaultVariants: { tone: "muted" },
  },
);

export interface BadgeProps
  extends React.HTMLAttributes<HTMLSpanElement>,
    VariantProps<typeof badgeVariants> {}

/** 状态徽标 */
export function Badge({ className, tone, ...props }: BadgeProps) {
  return <span className={cn(badgeVariants({ tone }), className)} {...props} />;
}
