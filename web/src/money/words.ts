// The Money place's sentences, built from the server's figures (owner test feedback O-1 to O-3):
// what is held in hand, a fixed payment's line and an earmark's line. The "What was it?" words
// come from the server (rules::money::picker). Pure: the components that show them import from here.
import type { Earmark, EnvelopeOut, FixedOut, HeldPart, Plan } from "@/services/generated";
import { inr } from "./format";

/** A held part in the page's words: "for Dates", "for office travel", "for card bills". */
export function heldWords(h: HeldPart): string {
  switch (h.kind) {
    case "fixed":
      return `for ${h.label}`;
    case "dates":
      return "for Dates";
    case "cards":
      return "for card bills";
    case "early_pay":
      return "for next month";
    case "tapped":
      return "tapped, not seen leaving yet";
    case "goals":
      return "for goals kept here";
    case "savings":
      return "savings to move";
    case "money_in":
      return "money in to move to savings";
    case "reserve_bills":
      return `for bills ${h.label} can't cover`;
    case "allowance":
      return "beyond your allowance";
  }
}

/** "₹0 free to spend · ₹4,522 in hand: ₹2,934 for Dates, ₹1,588 for office travel" (O-1). */
export function inHandText(plan: Plan): string {
  const h = plan.in_hand;
  const parts = h.held.map((x) => `${inr(x.paise)} ${heldWords(x)}`).join(", ");
  const short = h.short_paise > 0 ? `; ${inr(h.short_paise)} short` : "";
  return `${inr(h.free_paise)} free to spend · ${inr(h.in_hand_paise)} in hand${parts ? `: ${parts}` : ""}${short}`;
}

/** "₹2,000 · paid ₹412 · left ₹1,588": one fixed payment this pay period (O-2). */
export function fixedLine(f: FixedOut): string {
  const paid = f.day_passed && f.left_paise === 0 ? "its day has passed" : `paid ${inr(f.paid_paise)}`;
  return `${inr(f.amount_paise)} · ${paid} · left ${inr(f.left_paise)}`;
}

/**
 * One earmark in words (O-3). With the envelopes not loaded yet it is plain ("Birthday ₹1,667"), so the line never changes its wording once they arrive.
 * An envelope says what it is saving ("Birthday: saving ₹1,666.66 this
 * month" while it holds no more than a month's share, else "Birthday: ₹5,000 saved"); money taken back
 * says it waits to move ("Waiting to move: ₹2,619.05 taken back from Birthday"); the rest "label ₹X".
 */
export function earmarkText(e: Earmark, envelopes?: EnvelopeOut[]): string {
  // Until the wants have loaded (`envelopes` undefined) an envelope reads plainly, like any earmark.
  if (e.kind === "envelope" && envelopes) {
    const env = envelopes.find((x) => x.id === e.ref_id);
    return env && e.paise <= env.monthly_paise ? `${e.label}: saving ${inr(e.paise)} this month` : `${e.label}: ${inr(e.paise)} saved`;
  }
  if (e.kind === "to_move_back") return `Waiting to move: ${inr(e.paise)} ${e.label.charAt(0).toLowerCase()}${e.label.slice(1)}`;
  return `${e.label} ${inr(e.paise)}`;
}
