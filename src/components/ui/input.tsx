import * as React from "react";

import { cn } from "@/lib/utils";

/** 输入框（内嵌三级表面，无边框，聚焦时显示柔和聚焦环） */
export const Input = React.forwardRef<
  HTMLInputElement,
  React.InputHTMLAttributes<HTMLInputElement>
>(({ className, type, ...props }, ref) => (
  <input
    type={type}
    ref={ref}
    className={cn(
      "flex h-8 w-full rounded-[9px] border border-[var(--border-subtle)] bg-[var(--surface-tertiary)] px-3 py-1 text-[13px] text-ink placeholder:text-ink-3 transition-colors",
      "focus-visible:border-[var(--border-hover)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[rgba(137,153,255,0.22)]",
      "disabled:cursor-not-allowed disabled:opacity-50",
      className,
    )}
    {...props}
  />
));
Input.displayName = "Input";
