import type { Plan } from "@/services/generated";

// Overspend combines two independent shortfalls. Never charge a Dates shortfall to Myself.
export function personalOver(plan: Plan) {
  return Math.max(0, (plan.spending.overspend_paise ?? 0) - Math.max(0, -(plan.spending.dates?.left_paise ?? 0)));
}
