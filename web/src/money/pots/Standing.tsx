import { ArrowRight } from "lucide-react";
import { Link } from "react-router-dom";

import { Panel } from "@/components/ui/panel";
import type { Plan, StandingKind } from "@/services/generated";
import { RollingMoney } from "@/motion/RollingMoney";
import { useFrom } from "@/motion/useFrom";
import { cn } from "@/utils/cn";
import { inr } from "../format";
import { PURPOSE, share } from "../purpose";

/** What each part is kept for, and where it is looked after. */
const PARTS: Record<StandingKind, { label: string; to: string }> = {
  spend: { label: "Yours to spend", to: "/money" },
  bills: { label: "Cards and bills", to: "/money/cards" },
  dates: { label: "Dates and trips", to: "/joy" },
  savings: { label: "Savings and goals", to: "/money/goals" },
  moving: { label: "On its way between accounts", to: "/money#transfers" },
  later: { label: "Kept for after payday", to: "/money" },
  locked: { label: "Locked deposits", to: "/money/accounts" },
};

/**
 * Where your money is: everything in the accounts, split once by what it is kept for, then what is
 * promised beyond it. Every figure and the sentence are the server's (`rules/money/standing.rs`).
 */
export function Standing({ plan }: { plan: Plan }) {
  const s = plan.standing;
  const widths = useFrom<Partial<Record<StandingKind, number>>>("standing", Object.fromEntries((s?.parts ?? []).map((p) => [p.kind, p.paise])));
  // A plan saved offline before 22 Dec has none.
  if (!s) return null;
  return (
    <Panel aria-labelledby="standing-h" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-baseline justify-between gap-x-3">
        <h2 id="standing-h" className="m-0 text-section-title text-foreground">
          Where your money is
        </h2>
        <span className="font-mono text-metric-md tabular-nums text-foreground">{inr(s.have_paise)}</span>
      </div>
      {s.have_paise > 0 && (
        <span aria-hidden className="flex h-3 gap-0.5 overflow-hidden rounded-pill">
          {s.parts
            .filter((p) => p.paise > 0)
            .map((p) => (
              // Never thinner than can be seen.
              <span key={p.kind} className={cn("slide-to block h-full min-w-1.5", PURPOSE[p.kind])} style={{ flexGrow: widths[p.kind] ?? p.paise, flexBasis: 0 }} />
            ))}
        </span>
      )}
      <ul aria-label="What it is kept for" className="m-0 flex list-none flex-col divide-y divide-separator p-0">
        {s.parts.map((p) => (
          <li key={p.kind}>
            <Link to={PARTS[p.kind].to} viewTransition className="flex min-h-11 items-center justify-between gap-3 text-body-md text-foreground no-underline">
              <span className="flex min-w-0 items-center gap-2">
                <span aria-hidden className={cn("h-2 w-2 shrink-0 rounded-pill", PURPOSE[p.kind])} />
                {PARTS[p.kind].label}
              </span>
              <span className="flex shrink-0 items-baseline gap-3 font-mono tabular-nums">
                <span className="text-body-sm text-muted-foreground">{share(p.paise, s.have_paise)}</span>
                <RollingMoney id={`standing-${p.kind}`} paise={p.paise} />
              </span>
            </Link>
          </li>
        ))}
        {s.short_text && (
          <li>
            <Link to="/money/goals" viewTransition aria-label={s.short_text} className="flex min-h-11 items-center justify-between gap-3 text-body-md text-foreground no-underline">
              <span>Promised, not there yet</span>
              <span className="flex shrink-0 items-center gap-3">
                <span className="font-mono tabular-nums text-accent-red">−{inr(s.short_paise)}</span>
                <span className="inline-flex items-center gap-1 text-label-md underline underline-offset-2">
                  Fix <ArrowRight aria-hidden size={14} />
                </span>
              </span>
            </Link>
          </li>
        )}
      </ul>
    </Panel>
  );
}
