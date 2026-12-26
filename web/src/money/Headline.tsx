import { useState } from "react";

import { ChevronDown, ChevronRight } from "lucide-react";
import type { HeldPart, Plan } from "@/services/generated";
import { HeldSheet } from "./HeldSheet";
import { inr } from "./format";
import { SafeHero } from "./pots/SafeHero";
import { heldWords } from "./words";

/**
 * Money's first card: Today's own (one figure, one design), with the money in hand said as what it is
 * held for (O-1), each held part a button that opens what is behind it (the fixed payments one by one, O-2).
 */
export function Headline({ plan }: { plan: Plan }) {
  const h = plan.in_hand;
  const [open, setOpen] = useState<HeldPart | null>(null);
  return (
    <SafeHero plan={plan} title="h1">
      <details className="group border-t border-separator">
        <summary className="flex min-h-11 cursor-pointer list-none flex-wrap items-center gap-x-2 text-body-md [&::-webkit-details-marker]:hidden">
          <span>{inr(h.in_hand_paise)} in hand</span>
          {h.short_paise > 0 && <span className="font-semibold text-accent-red">{inr(h.short_paise)} total shortfall</span>}
          <ChevronDown aria-hidden size={16} className="ml-auto group-open:rotate-180" />
        </summary>
        {h.held.length === 0 && <p className="text-body-sm text-muted-foreground">Nothing set aside.</p>}
        {h.held.map((x, i) => (
          <button
            key={`${x.kind}-${x.ref_id ?? i}`}
            type="button"
            className="flex min-h-11 w-full items-center gap-2 border-t border-separator text-left text-body-md"
            onClick={() => setOpen(x)}
          >
            <span className="font-mono tabular-nums">{inr(x.paise)}</span>
            <span>{heldWords(x)}</span>
            <ChevronRight aria-hidden size={16} className="ml-auto shrink-0" />
          </button>
        ))}
      </details>
      {open && <HeldSheet plan={plan} part={open} onClose={() => setOpen(null)} />}
    </SafeHero>
  );
}
