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

/** A progress ring: `pct` from 0 to 100, in one party colour. Decorative; say the number in text beside it. */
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
  const r = (size - stroke) / 2;
  const c = 2 * Math.PI * r;
  const p = Math.max(0, Math.min(100, pct));
  return (
    <span
      aria-hidden
      className="relative inline-grid shrink-0 place-items-center"
      style={{ width: size, height: size }}
    >
      <svg width={size} height={size} className="-rotate-90">
        <circle
          cx={size / 2}
          cy={size / 2}
          r={r}
          fill="none"
          stroke="hsl(var(--chip))"
          strokeWidth={stroke}
        />
        <circle
          cx={size / 2}
          cy={size / 2}
          r={r}
          fill="none"
          stroke={color}
          strokeWidth={stroke}
          strokeLinecap="round"
          strokeDasharray={c}
          strokeDashoffset={c * (1 - p / 100)}
          className="transition-[stroke-dashoffset] duration-700 ease-out"
        />
      </svg>
      {children && (
        <span className="absolute inset-0 grid place-items-center text-[11px] font-semibold tabular-nums">
          {children}
        </span>
      )}
    </span>
  );
}
