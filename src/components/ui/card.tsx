import * as React from "react";

import { cn } from "@/lib/utils";

/**
 * 面板容器：
 * - 默认：一级玻璃面板（单层极淡边框 + 适度模糊 + 柔和阴影）
 * - subtle：二级表面（仅用背景明度区分，无边框、不重复模糊）
 */
export const Card = React.forwardRef<
  HTMLDivElement,
  React.HTMLAttributes<HTMLDivElement> & { subtle?: boolean }
>(({ className, subtle = false, ...props }, ref) => (
  <div
    ref={ref}
    className={cn(subtle ? "surface-2" : "glass", "rounded-2xl text-ink", className)}
    {...props}
  />
));
Card.displayName = "Card";

/** 卡片头部 */
export const CardHeader = React.forwardRef<
  HTMLDivElement,
  React.HTMLAttributes<HTMLDivElement>
>(({ className, ...props }, ref) => (
  <div
    ref={ref}
    className={cn("flex items-start justify-between gap-3 px-5 pt-4 pb-2", className)}
    {...props}
  />
));
CardHeader.displayName = "CardHeader";

/** 卡片标题 */
export const CardTitle = React.forwardRef<
  HTMLHeadingElement,
  React.HTMLAttributes<HTMLHeadingElement>
>(({ className, ...props }, ref) => (
  <h3
    ref={ref}
    className={cn("text-[15px] font-semibold tracking-tight text-ink", className)}
    {...props}
  />
));
CardTitle.displayName = "CardTitle";

/** 卡片说明 */
export const CardDescription = React.forwardRef<
  HTMLParagraphElement,
  React.HTMLAttributes<HTMLParagraphElement>
>(({ className, ...props }, ref) => (
  <p
    ref={ref}
    className={cn("mt-0.5 text-[12px] leading-relaxed text-ink-2", className)}
    {...props}
  />
));
CardDescription.displayName = "CardDescription";

/** 卡片内容 */
export const CardContent = React.forwardRef<
  HTMLDivElement,
  React.HTMLAttributes<HTMLDivElement>
>(({ className, ...props }, ref) => (
  <div ref={ref} className={cn("px-5 pb-4", className)} {...props} />
));
CardContent.displayName = "CardContent";

/** 卡片底部 */
export const CardFooter = React.forwardRef<
  HTMLDivElement,
  React.HTMLAttributes<HTMLDivElement>
>(({ className, ...props }, ref) => (
  <div
    ref={ref}
    className={cn("flex items-center gap-2 border-t border-[var(--divider)] px-5 py-3", className)}
    {...props}
  />
));
CardFooter.displayName = "CardFooter";
