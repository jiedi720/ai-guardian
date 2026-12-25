import * as React from "react";
import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";

import { cn } from "@/lib/utils";

// shadcn/ui 风格按钮：增加 glass / success / danger 变体
const buttonVariants = cva(
  "inline-flex items-center justify-center gap-2 whitespace-nowrap rounded-xl text-sm font-medium transition-all duration-150 disabled:pointer-events-none disabled:opacity-45 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-2 focus-visible:ring-offset-transparent active:scale-[0.97] [&_svg]:size-4 [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        default:
          "bg-[var(--accent)] text-[#0b1020] font-semibold shadow-[0_10px_28px_-12px_var(--accent)] hover:brightness-110",
        secondary:
          "glass-subtle text-ink hover:bg-[var(--surface-hover)]",
        outline:
          "border border-[var(--border-highlight)] bg-transparent text-ink hover:bg-[var(--surface-hover)]",
        ghost: "text-ink-2 hover:bg-[var(--surface-hover)] hover:text-ink",
        success:
          "bg-[var(--success-soft)] text-[var(--success)] border border-[rgba(85,214,164,0.35)] hover:bg-[rgba(85,214,164,0.2)]",
        danger:
          "bg-[var(--danger-soft)] text-[var(--danger)] border border-[rgba(240,120,120,0.35)] hover:bg-[rgba(240,120,120,0.2)]",
      },
      size: {
        default: "h-9 px-4 py-2",
        sm: "h-8 rounded-lg px-3 text-xs",
        lg: "h-10 rounded-xl px-5",
        icon: "h-9 w-9",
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
