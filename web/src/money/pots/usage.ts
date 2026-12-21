import type { Plan } from "@/services/generated";

// Overspend combines two independent shortfalls. Never charge a Dates shortfall to Myself.
export function personalOver(plan: Plan) {
  return plan.daily?.personal_over_paise ?? Math.max(0, (plan.spending.overspend_paise ?? 0) - Math.max(0, -(plan.spending.dates?.left_paise ?? 0)));
}

/** Green and nothing short or over anywhere: the word "On track" on Today's status card. */
export function onTrack(plan: Plan) {
  const { myself, dates, savings } = plan.pots;
  return plan.status === "green" && !plan.spending.overspend_paise && !dates?.held_back_paise && !myself.held_back_paise && !savings.short_paise;
}
