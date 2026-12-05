import { RollingRupees } from "@/components/ui/rolling";

/** A rupee amount that rolls into place. It reads exactly like `formatINR(paise)`. */
export function MoneyCounter({ paise, className }: { paise: number; className?: string }) {
  return <RollingRupees paise={paise} className={className} />;
}
