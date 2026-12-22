import { ArrowRight } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router-dom";

import { Panel, pillClass } from "@/components/ui/panel";
import type { Plan, StandingKind } from "@/services/generated";
import { cn } from "@/utils/cn";
import { inr } from "../format";
import { AffordSheet } from "../wants/AffordSheet";
import { useWants } from "../wants/api";

/** What each part is kept for, where it is looked after, and its shade in the bar. */
const PARTS: Record<StandingKind, { label: string; to: string; shade: string }> = {
  spend: { label: "Yours to spend", to: "/money", shade: "bg-good" },
  bills: { label: "Cards and bills", to: "/money/cards", shade: "bg-shade-1" },
  dates: { label: "Dates and trips", to: "/joy", shade: "bg-shade-2" },
  savings: { label: "Savings and goals", to: "/money/goals", shade: "bg-shade-3" },
  moving: { label: "On its way between accounts", to: "/money#transfers", shade: "bg-shade-4" },
  later: { label: "Kept for after payday", to: "/money", shade: "bg-shade-2" },
  locked: { label: "Locked deposits", to: "/money/accounts", shade: "bg-shade-4" },
};

/** "Can I afford…?" on Today: the prices and months it needs are asked for only once it is tapped. */
function Afford() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" className={cn(pillClass, "md:min-h-11")} onClick={() => setOpen(true)}>
        Can I afford…?
      </button>
      {open && <AffordOpen onClose={() => setOpen(false)} />}
    </>
  );
}

function AffordOpen({ onClose }: { onClose: () => void }) {
  const wants = useWants();
  if (wants.error)
    return (
      <p role="alert" className="m-0 w-full text-body-sm text-accent-red">
        That didn't load: {wants.error.message}
      </p>
    );
  return wants.data ? <AffordSheet wants={wants.data} onClose={onClose} /> : null;
}

/**
 * Where your money is: everything in the accounts, split once by what it is kept for, then what is
 * promised beyond it. Every figure and the sentence are the server's (`rules/money/standing.rs`).
 */
export function Standing({ plan }: { plan: Plan }) {
  const s = plan.standing;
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
        <span aria-hidden className="flex h-2 gap-0.5 overflow-hidden rounded-pill">
          {s.parts
            .filter((p) => p.paise > 0)
            .map((p) => (
              <span key={p.kind} className={cn("block h-full", PARTS[p.kind].shade)} style={{ flexGrow: p.paise, flexBasis: 0 }} />
            ))}
        </span>
      )}
      <ul aria-label="What it is kept for" className="m-0 flex list-none flex-col divide-y divide-separator p-0">
        {s.parts.map((p) => (
          <li key={p.kind}>
            <Link to={PARTS[p.kind].to} viewTransition className="flex min-h-11 items-center justify-between gap-3 text-body-md text-foreground no-underline">
              <span className="flex min-w-0 items-center gap-2">
                <span aria-hidden className={cn("h-2 w-2 shrink-0 rounded-pill", PARTS[p.kind].shade)} />
                {PARTS[p.kind].label}
              </span>
              <span className="shrink-0 font-mono tabular-nums">{inr(p.paise)}</span>
            </Link>
          </li>
        ))}
      </ul>
      {s.short_text && (
        <Link to="/money/goals" viewTransition className="flex min-h-11 items-center justify-between gap-3 rounded-input bg-raised p-3 text-body-md text-foreground no-underline">
          <span>{s.short_text}</span>
          <ArrowRight aria-hidden size={16} className="shrink-0" />
        </Link>
      )}
      <div className="flex flex-wrap gap-2">
        <Afford />
      </div>
    </Panel>
  );
}
