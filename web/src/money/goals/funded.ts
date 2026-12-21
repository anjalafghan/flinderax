import type { GoalOut } from "@/services/generated";
import { inr } from "../format";

/**
 * "₹417.16 funded of ₹1,00,000", or "₹17,603.45 of ₹1,00,000 saved" when every rupee of it is
 * backed. Every figure is the server's (ruling 2026-12-21-funded-money).
 */
export function fundedLine(g: GoalOut): string {
  const f = g.funding;
  if (f && f.awaiting_paise > 0)
    return `${inr(f.funded_paise)} funded of ${inr(g.target_paise)}`;
  return `${inr(g.saved_paise)} of ${inr(g.target_paise)} saved`;
}

/** What the bar fills to: the funded money, so it never shows money that isn't there. */
export function fundedPct(g: GoalOut): number {
  const held = g.funding ? g.funding.funded_paise : g.saved_paise;
  return g.target_paise > 0 ? Math.min(100, (held / g.target_paise) * 100) : 0;
}
