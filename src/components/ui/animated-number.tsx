import { useEffect } from "react";
import { motion, useMotionValue, useReducedMotion, useSpring, useTransform } from "motion/react";

/** 数字平滑过渡组件：数值变化时用弹簧动画过渡，关闭动效或系统减少动态时直接显示 */
export function AnimatedNumber({
  value,
  decimals = 0,
  suffix = "",
  animate = true,
  className,
}: {
  value: number;
  decimals?: number;
  suffix?: string;
  animate?: boolean;
  className?: string;
}) {
  const reduce = useReducedMotion();
  const mv = useMotionValue(value);
  const spring = useSpring(mv, { stiffness: 150, damping: 24, mass: 0.6 });
  const text = useTransform(spring, (v) => `${v.toFixed(decimals)}${suffix}`);

  useEffect(() => {
    mv.set(value);
  }, [value, mv]);

  if (!animate || reduce) {
    return (
      <span className={className}>
        {value.toFixed(decimals)}
        {suffix}
      </span>
    );
  }

  return (
    <motion.span className={className}>{text}</motion.span>
  );
}
