// From Magic UI (magicui.design/r/number-ticker), adapted to this app: any formatter (rupees), the
// colour it is given. Instead of Magic UI's spring from zero
// (which crawls for seconds on a large rupee figure), it settles from 80% of the value in a short
// ease-out, so the number lands in under half a second.
import { useEffect, useRef, type ComponentPropsWithoutRef } from "react";
import { animate, useInView, useMotionValue } from "motion/react";

import { prefersReducedMotion } from "@/utils/motion";

import { cn } from "@/utils/cn";

interface NumberTickerProps extends Omit<ComponentPropsWithoutRef<"span">, "children"> {
  value: number;
  /** Where the roll starts. Defaults to 80% of `value`. */
  startValue?: number;
  delay?: number;
  /** Turns the running number into text. Defaults to a plain whole number. */
  format?: (n: number) => string;
}

const plain = (n: number) => Math.round(n).toLocaleString("en-IN");

export function NumberTicker({
  value,
  startValue,
  delay = 0,
  format = plain,
  className,
  ...props
}: NumberTickerProps) {
  const ref = useRef<HTMLSpanElement>(null);
  const still = prefersReducedMotion();
  const from = startValue ?? value * 0.8;
  const motionValue = useMotionValue(still ? value : from);
  const isInView = useInView(ref, { once: true, margin: "0px" });
  const fmt = useRef(format);
  useEffect(() => {
    fmt.current = format;
  }, [format]);

  useEffect(() => {
    if (still) {
      motionValue.jump(value);
      return;
    }
    if (!isInView) return;
    const controls = animate(motionValue, value, { duration: 0.45, delay, ease: [0.2, 0, 0, 1] });
    return () => controls.stop();
  }, [motionValue, isInView, delay, value, still]);

  useEffect(
    () =>
      motionValue.on("change", (latest) => {
        if (ref.current) ref.current.textContent = fmt.current(latest);
      }),
    [motionValue],
  );

  return (
    <span ref={ref} className={cn("inline-block tabular-nums", className)} {...props}>
      {format(still ? value : from)}
    </span>
  );
}
