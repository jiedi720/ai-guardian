import * as React from "react";
import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";

import { cn } from "@/lib/utils";

// shadcn/ui 风格按钮：默认无描边，Hover 柔和背景，Active 轻微按压反馈
const buttonVariants = cva(
  "inline-flex items-center justify-center gap-1.5 whitespace-nowrap rounded-[9px] text-[13px] font-medium transition-[background-color,color,border-color,filter,transform] duration-150 disabled:pointer-events-none disabled:opacity-45 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-2 focus-visible:ring-offset-transparent active:scale-[0.98] [&_svg]:size-4 [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        default:
          "bg-[var(--accent)] font-semibold text-[#0b1020] shadow-[0_8px_20px_-12px_var(--accent)] hover:brightness-110",
        secondary: "bg-[var(--surface-secondary)] text-ink hover:bg-[var(--surface-hover)]",
        outline:
          "border border-[var(--border-subtle)] bg-transparent text-ink hover:border-[var(--border-default)] hover:bg-[var(--surface-hover)]",
        ghost: "text-ink-2 hover:bg-[var(--surface-hover)] hover:text-ink",
        success:
          "bg-[var(--success-soft)] text-[var(--success)] hover:bg-[rgba(85,214,164,0.2)]",
        danger: "bg-[var(--danger-soft)] text-[var(--danger)] hover:bg-[rgba(240,120,120,0.2)]",
      },
      size: {
        default: "h-9 px-4 py-2",
        sm: "h-8 rounded-[8px] px-3 text-xs",
        lg: "h-10 rounded-[10px] px-5",
        icon: "size-9",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  },
);

export interface ButtonProps
  extends React.ButtonHTMLAttributes<HTMLButtonElement>,
    VariantProps<typeof buttonVariants> {
  asChild?: boolean;
}

/** 按钮组件 */
export const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ className, variant, size, asChild = false, ...props }, ref) => {
    const Comp = asChild ? Slot : "button";
    return (
      <Comp
        className={cn(buttonVariants({ variant, size, className }))}
        ref={ref}
        {...props}
      />
    );
  },
);
Button.displayName = "Button";

export { buttonVariants };
