import type { Accent } from "@/components/ui/accent";
import type { GapImpact, GapRecovery, GoalFunding, GoalPlan } from "@/services/generated";
import { inr, monthAndYear } from "../format";

// Words for funded money (ruling 2026-12-21-funded-money). Every figure is the server's.

/** "₹417.16 of ₹1,00,000 saved": only money that is really there counts as saved. */
export function fundedText(f: GoalFunding): string {
  return `${inr(f.funded_paise)} of ${inr(f.target_paise)} saved`;
}

/** A goal's bar says how it stands: green on track or full, amber behind or short, ink with no date to keep. */
export function goalAccent(status: GoalPlan["status"], f: GoalFunding): Accent {
  if (status === "done" || (status === "on_track" && f.awaiting_paise === 0)) return "emerald";
  return status === "behind" || status === "awaiting_funding" || f.awaiting_paise > 0 ? "amber" : "ink";
}

/** What a goal's bar fills to: funded money only, so it never shows money that isn't there. */
export function fundedPct(f: GoalFunding): number {
  return f.target_paise > 0 ? Math.min(100, (f.funded_paise / f.target_paise) * 100) : 0;
}

/** " Then savings backup is full by December 2027." for the goals one way of closing a gap moves; "" when it moves none. */
export function thenText(r: GapRecovery, pick: (i: GapImpact) => string | null): string {
  const moved = r.impact.filter((i) => pick(i) !== i.as_is);
  if (moved.length === 0) return "";
  const each = moved.map((i) => {
    const d = pick(i);
    return `${i.name} is ${d ? `full by ${monthAndYear(d)}` : "not full within 5 years"}`;
  });
  return ` Then ${each.join("; ")}.`;
}
