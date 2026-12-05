// From Magic UI (magicui.design/r/number-ticker), adapted to this app: any formatter (rupees), the
// colour it is given, and no roll under reduced motion.
import { useEffect, useRef, type ComponentPropsWithoutRef } from "react";
import { useInView, useMotionValue, useReducedMotion, useSpring } from "motion/react";

import { cn } from "@/utils/cn";

interface NumberTickerProps extends Omit<ComponentPropsWithoutRef<"span">, "children"> {
  value: number;
  startValue?: number;
  delay?: number;
  /** Turns the running number into text. Defaults to a plain whole number. */
  format?: (n: number) => string;
}

const plain = (n: number) => Math.round(n).toLocaleString("en-IN");

export function NumberTicker({
  value,
  startValue = 0,
  delay = 0,
  format = plain,
  className,
  ...props
}: NumberTickerProps) {
  const ref = useRef<HTMLSpanElement>(null);
  const still = useReducedMotion();
  const motionValue = useMotionValue(still ? value : startValue);
  const springValue = useSpring(motionValue, { damping: 60, stiffness: 160 });
  const isInView = useInView(ref, { once: true, margin: "0px" });
  const fmt = useRef(format);
  useEffect(() => {
    fmt.current = format;
  }, [format]);

  useEffect(() => {
    if (still) {
      motionValue.jump(value);
      springValue.jump(value);
      return;
    }
    if (!isInView) return;
    const timer = setTimeout(() => motionValue.set(value), delay * 1000);
    return () => clearTimeout(timer);
  }, [motionValue, springValue, isInView, delay, value, still]);

  useEffect(
    () =>
      springValue.on("change", (latest) => {
        if (ref.current) ref.current.textContent = fmt.current(latest);
      }),
    [springValue],
  );

  return (
    <span ref={ref} className={cn("inline-block tabular-nums", className)} {...props}>
      {format(still ? value : startValue)}
    </span>
  );
}
