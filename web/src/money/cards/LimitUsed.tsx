import { Bar } from "@/components/ui/panel";
import { formatPaiseFixed } from "@/utils/money";

/** How much of the limit is used, when the card has one: green under half, amber from half, red from 90%. */
export function LimitUsed({ owedPaise, limitPaise }: { owedPaise: number; limitPaise: number | null | undefined }) {
  if (!limitPaise || limitPaise <= 0) return null;
  const pct = Math.round((Math.max(0, owedPaise) / limitPaise) * 100);
  return (
    <div className="flex flex-col gap-1.5">
      <Bar pct={pct} accent={pct >= 90 ? "red" : pct >= 50 ? "amber" : "emerald"} />
      <p className="m-0 text-body-sm text-muted-foreground">
        {pct}% of {formatPaiseFixed(limitPaise)} limit used
      </p>
    </div>
  );
}
