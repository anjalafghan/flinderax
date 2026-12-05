import { Ring as UiRing } from "@/components/ui/ring";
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

/** A decorative progress ring in one party colour (Magic UI's, via ui/Ring). Say the number beside it. */
export function Ring({
  pct,
  color,
  size = 44,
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
      <UiRing value={pct} color={color} track="hsl(var(--chip))" size={size} className="text-[11px] tabular-nums">
        {children}
      </UiRing>
    </span>
  );
}
