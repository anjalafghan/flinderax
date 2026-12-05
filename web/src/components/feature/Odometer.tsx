import { RollingNumber, RollingRupees } from "@/components/ui/rolling";

/** Rupees that roll into place. Same text as formatINR: paise only when the amount has them. */
export function RupeeOdometer({ paise, className }: { paise: number; className?: string }) {
  return <RollingRupees paise={paise} className={className} />;
}

/** A whole percent that rolls into place ("28%"). */
export function PercentOdometer({ percent, className }: { percent: number; className?: string }) {
  const p = Math.round(percent);
  return <RollingNumber value={p} text={`${p}%`} format={(n) => `${Math.round(n)}%`} className={className} />;
}
