import { AnimatedCircularProgressBar } from "@/components/magicui/animated-circular-progress-bar";
import { RollingNumber } from "@/components/ui/rolling";

/** Whole rupees that roll in. Screen readers (and tests) read `text`. Negative amounts stay plain. */
export function RupeeOdometer({ paise, text, className }: { paise: number; text: string; className?: string }) {
  const r = Math.round(paise / 100);
  return (
    <RollingNumber
      value={r}
      text={text}
      format={(n) => `₹${Math.round(n).toLocaleString("en-IN")}`}
      className={className}
    />
  );
}

/** A small whole number that rolls in, with its real text for screen readers. */
export function CountOdometer({ value, className }: { value: number; className?: string }) {
  return <RollingNumber value={value} text={String(value)} format={(n) => String(Math.round(n))} className={className} />;
}

/**
 * A progress ring: `pct` from 0 to 100, in one party colour, filling once on arrival (Magic UI's
 * AnimatedCircularProgressBar). Decorative; say the number in text beside it.
 */
export function Ring({
  pct,
  color,
  size = 44,
  stroke = 5,
  children,
}: {
  pct: number;
  color: string;
  size?: number;
  stroke?: number;
  children?: React.ReactNode;
}) {
  return (
    <span aria-hidden className="inline-grid shrink-0">
      <AnimatedCircularProgressBar
        value={Math.max(0, Math.min(100, pct))}
        gaugePrimaryColor={color}
        gaugeSecondaryColor="hsl(var(--chip))"
        thickness={(stroke / size) * 100}
        size={size}
        className="text-[11px] font-semibold tabular-nums"
      >
        {children ?? <span />}
      </AnimatedCircularProgressBar>
    </span>
  );
}
