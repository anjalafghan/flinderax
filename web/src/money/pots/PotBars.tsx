import { inr } from "../format";
import { cn } from "@/utils/cn";

/** "55%", "<1%", ">100%": the share said in words; never rounds up to 100 while there is still some to go. */
function percentText(amount: number, total: number): string {
  const percent = (amount / total) * 100;
  if (percent > 0 && percent < 1) return "<1%";
  if (percent > 100 && percent < 101) return ">100%";
  return percent < 100 ? Math.min(99, Math.round(percent)) + "%" : Math.round(percent) + "%";
}

const valid = (amount: number, total: number) => Number.isSafeInteger(total) && Number.isSafeInteger(amount) && total > 0 && amount >= 0;

/**
 * A bar that fills as you spend or pay towards a number (Myself, Dates, Office travel, Donation).
 * Display only: the figures come from the plan, nothing is worked out here.
 */
export function FillBar({
  name,
  amount,
  total,
  verb = "used",
  fill = "bg-foreground",
  caption = true,
}: {
  name: string;
  amount: number;
  total: number;
  verb?: string;
  /** A Tailwind background class for the filled part. */
  fill?: string;
  caption?: boolean;
}) {
  if (!valid(amount, total)) return null;
  const width = Math.min((amount / total) * 100, 100);
  return (
    <span className="flex flex-col gap-1.5">
      <span
        role="progressbar"
        aria-label={`${name} ${verb}`}
        aria-valuenow={Math.min(amount, total)}
        aria-valuemin={0}
        aria-valuemax={total}
        aria-valuetext={`${inr(amount)} of ${inr(total)} ${verb}`}
        className="block h-1.5 overflow-hidden rounded-pill bg-separator"
      >
        <span className={cn("block h-full rounded-pill transition-[width] duration-180 ease-state", fill)} style={{ width: `${width}%` }} />
      </span>
      {caption && (
        <span className="text-body-sm text-muted-foreground">
          {inr(amount)} of {inr(total)} {verb} · {percentText(amount, total)}
        </span>
      )}
    </span>
  );
}

/**
 * A bar that starts full and green and drains as money goes out: the part still held is green, the
 * part already taken out is red at the end. `taken` defaults to everything that is not held; pass 0
 * and the rest stays a plain track (a goal that is simply not funded yet).
 */
export function DrainBar({
  name,
  held,
  total,
  taken = total - held,
  verb = "still held",
}: {
  name: string;
  held: number;
  total: number;
  taken?: number;
  verb?: string;
}) {
  if (!valid(held, total)) return null;
  const green = Math.min((held / total) * 100, 100);
  const red = Math.max(0, Math.min((taken / total) * 100, 100 - green));
  return (
    <span
      role="progressbar"
      aria-label={`${name} ${verb}`}
      aria-valuenow={Math.min(held, total)}
      aria-valuemin={0}
      aria-valuemax={total}
      aria-valuetext={`${inr(held)} of ${inr(total)} ${verb}`}
      className="flex h-1.5 overflow-hidden rounded-pill bg-separator"
    >
      <span className="block h-full bg-accent-emerald transition-[width] duration-180 ease-state" style={{ width: `${green}%` }} />
      <span className="block h-full bg-accent-red transition-[width] duration-180 ease-state" style={{ width: `${red}%` }} />
    </span>
  );
}
