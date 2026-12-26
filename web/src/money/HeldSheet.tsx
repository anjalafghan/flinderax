import { Link } from "react-router-dom";

import { PillLink, pillClass } from "@/components/ui/panel";
import type { HeldPart, Plan } from "@/services/generated";
import { HowLine } from "./HowLine";
import { inr, shortDate } from "./format";
import { Sheet } from "@/components/ui/sheet";
import { fixedLine } from "./words";

/** The fixed payments leaving the spending account before payday: amount, paid so far, left. */
function FixedList({ plan, highlight }: { plan: Plan; highlight: string | null }) {
  return (
    <div className="flex flex-col gap-3">
      <ul aria-label="Fixed payments" className="m-0 flex list-none flex-col gap-2 p-0">
        {plan.fixed.map((f) => (
          <li
            key={f.commitment_id || f.label}
            aria-current={f.commitment_id === highlight ? "true" : undefined}
            className={f.commitment_id === highlight ? "flex flex-col gap-0.5 rounded-card border border-foreground p-3" : "flex flex-col gap-0.5 rounded-card border border-separator p-3"}
          >
            <span className="text-body-md font-semibold text-foreground">{f.label}</span>
            <span className="font-mono text-body-sm tabular-nums text-foreground">{fixedLine(f)}</span>
            {f.commitment_id === "planning-tax" && <Link to="/money/planning" className="min-h-11 py-3 underline">Update the tax estimate or record payments</Link>}
            {f.spread && <span className="text-body-sm text-muted-foreground">Paid in bits through the month by what you file under it.</span>}
          </li>
        ))}
      </ul>
      <p className="m-0 text-body-sm text-muted-foreground">
        Held for them until payday: <span className="font-mono tabular-nums text-foreground">{inr(plan.fixed_left_paise)}</span>
      </p>
    </div>
  );
}

/** Dates: what is left of this month's Dates budget, kept out of what is free to spend. */
export function DatesPart({ plan }: { plan: Plan }) {
  const pot = plan.dates_pot;
  return (
    <div className="flex flex-col gap-2">
      {pot && (
        <ul aria-label="Dates this month" className="m-0 flex list-none flex-col gap-1.5 p-0">
          {[
            ["Dates budget", pot.budget_paise],
            ["Spent on dates", pot.spent_paise],
            ["Left", pot.left_paise],
          ].map(([label, paise]) => (
            <li key={label} className="flex items-baseline justify-between gap-3 text-body-md">
              <span className="text-muted-foreground">{label}</span>
              <span className="font-mono tabular-nums text-foreground">{inr(paise as number)}</span>
            </li>
          ))}
        </ul>
      )}
      <p className="m-0 text-body-sm text-muted-foreground">What is left for Dates stays in your spending account for your dates; it is never free to spend.</p>
      <div>
        <Link to="/joy" className={pillClass}>
          Open Dates
        </Link>
      </div>
    </div>
  );
}

const SAYS: Record<Exclude<HeldPart["kind"], "fixed" | "dates">, string> = {
  cards: "What your cards have spent, still to move to the account that pays their bills.",
  early_pay: "Salary already in the bank is reserved for the next calendar month.",
  tapped: "Money you said you moved that the bank has not shown leaving yet.",
  goals: "Goals whose money you keep in your spending account.",
  savings: "This month's savings, still to move to your savings account.",
  money_in: "Money that came in and you chose to save, still to move to your savings account.",
  reserve_bills: "Card money and bills your savings account must pay and can't. Move this across before they are due.",
  allowance: "More than is left of your personal money this month: it stays put until payday.",
};

/** Where each explain-only held part lives in full (Minor 7): its pot on Today, its account or its page. */
function HeldLink({ plan, kind }: { plan: Plan; kind: Exclude<HeldPart["kind"], "fixed" | "dates"> }) {
  const savings = plan.pots.savings.account_id;
  const at: Record<typeof kind, { to: string; label: string }> = {
    cards: { to: "/money/cards", label: "Open Cards" },
    early_pay: { to: "/money/plan", label: "Review pay settings" },
    tapped: { to: savings ? `/money#account-${savings}` : "/money", label: "Open the savings account" },
    goals: { to: "/money/goals", label: "Open Goals" },
    savings: { to: savings ? `/money#account-${savings}` : "/money", label: "Open the savings account" },
    money_in: { to: savings ? `/money#account-${savings}` : "/money", label: "Open the savings account" },
    reserve_bills: { to: "/money#transfers", label: "See the next step" },
    allowance: { to: "/", label: "See Myself on Today" },
  };
  const { to, label } = at[kind];
  return (
    <div>
      <PillLink to={to} className="min-h-11">
        {label}
      </PillLink>
    </div>
  );
}

/** What one held part of the money in hand is (O-1); a fixed payment opens them all (O-2). */
export function HeldSheet({ plan, part, onClose }: { plan: Plan; part: HeldPart; onClose: () => void }) {
  const title =
    part.kind === "fixed" ? `Fixed payments before ${shortDate(plan.period.until)}` : part.kind === "dates" ? `${inr(part.paise)} for Dates` : `${inr(part.paise)} held`;
  return (
    <Sheet title={title} onClose={onClose}>
      {part.kind === "fixed" ? (
        <FixedList plan={plan} highlight={part.ref_id} />
      ) : part.kind === "dates" ? (
        <DatesPart plan={plan} />
      ) : (
        <div className="flex flex-col gap-2">
          <p className="m-0 text-body-md text-foreground">{SAYS[part.kind]}</p>
          <HeldLink plan={plan} kind={part.kind} />
        </div>
      )}
      <div className="flex flex-col gap-1 border-t border-separator pt-3">
        <span className="text-label-sm text-muted-foreground">How it adds up</span>
        <HowLine how={plan.safe_to_spend.how} />
      </div>
    </Sheet>
  );
}
