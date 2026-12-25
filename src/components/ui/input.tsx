import * as React from "react";

import { cn } from "@/lib/utils";

/** 输入框（玻璃风格） */
export const Input = React.forwardRef<
  HTMLInputElement,
  React.InputHTMLAttributes<HTMLInputElement>
>(({ className, type, ...props }, ref) => (
  <input
    type={type}
    ref={ref}
    className={cn(
      "flex h-9 w-full rounded-xl border border-[var(--border)] bg-[var(--surface-secondary)] px-3 py-1 text-sm text-ink placeholder:text-ink-3 transition-colors",
      "focus-visible:border-[var(--accent)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[rgba(139,156,255,0.25)]",
      "disabled:cursor-not-allowed disabled:opacity-50",
      className,
    )}
    {...props}
  />
));
Input.displayName = "Input";
