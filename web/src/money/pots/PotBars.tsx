import { inr } from "../format";

const valid = (amount: number, total: number) => Number.isSafeInteger(total) && Number.isSafeInteger(amount) && total > 0 && amount >= 0;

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
