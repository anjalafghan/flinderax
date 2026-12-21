import { Link } from "react-router-dom";

import { cn } from "@/utils/cn";
import { inr } from "../format";

const CIRCLE = 2 * Math.PI * 50;

/**
 * A pot as one continuous ring: the arc is the money you still have out of the pot's whole amount,
 * the figure sits in the middle, and nothing else is written. Tapping it goes to Money. The sentence
 * a screen reader hears carries the whole amount.
 */
export function PotRing({
  name,
  dot,
  stroke,
  left,
  of,
  over = false,
  to = "/money",
  onOpen,
  verb = "left",
}: {
  name: string;
  /** Tailwind background class for the name's dot. */
  dot: string;
  /** Tailwind stroke class for the arc. */
  stroke: string;
  left: number;
  of: number;
  /** Spent past the pot: the arc is empty and drawn in red. */
  over?: boolean;
  to?: string;
  /** Open a sheet in place instead of going to Money. */
  onOpen?: () => void;
  /** What the figure is: "left" for a spending pot, "to pay" for a fixed payment. */
  verb?: string;
}) {
  const shown = Math.max(0, left);
  const share = of > 0 ? Math.min(1, shown / of) : 0;
  const cls =
    "flex min-h-11 min-w-0 cursor-pointer flex-col gap-2 rounded-input border border-separator bg-raised p-3 text-left text-foreground no-underline transition-colors duration-180 ease-state hover:border-foreground";
  const label = over && left < 0
    ? `${name}: ${inr(-left)} over budget of ${inr(of)}`
    : `${name}: ${inr(shown)} ${verb} of ${inr(of)}${over ? ", over budget" : ""}`;
  const body = (
    <>
      <span className="inline-flex items-center gap-1.5 text-label-sm uppercase tracking-wider text-muted-foreground">
        <span aria-hidden className={cn("h-1.5 w-1.5 shrink-0 rounded-pill", dot)} />
        {name}
      </span>
      <span className="relative mx-auto block aspect-square w-full max-w-[168px] [container-type:inline-size]">
        <svg viewBox="0 0 120 120" className="h-full w-full -rotate-90" aria-hidden>
          <circle cx="60" cy="60" r="50" fill="none" strokeWidth="10" className="stroke-separator" />
          {share > 0 && (
            <circle
              cx="60"
              cy="60"
              r="50"
              fill="none"
              strokeWidth="10"
              strokeLinecap="round"
              className={over ? "stroke-accent-red" : stroke}
              strokeDasharray={`${share * CIRCLE} ${CIRCLE}`}
            />
          )}
        </svg>
        <span
          aria-hidden
          className={cn(
            "absolute inset-0 flex items-center justify-center font-metric text-[11.5cqw] font-bold leading-none tabular-nums",
            over ? "text-accent-red" : "text-foreground",
          )}
        >
          {over && left < 0 ? `${inr(-left)} over` : inr(shown)}
        </span>
      </span>
    </>
  );
  return onOpen ? (
    <button type="button" aria-label={label} onClick={onOpen} className={cls}>
      {body}
    </button>
  ) : (
    <Link to={to} viewTransition aria-label={`${label}. Open Money`} className={cls}>
      {body}
    </Link>
  );
}
