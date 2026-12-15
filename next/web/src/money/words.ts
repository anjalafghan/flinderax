// The Money place's sentences, built from the server's figures (owner test feedback O-1 to O-4):
// what is held in hand, a fixed payment's line, an earmark's line, and the plain-word answers to
// "What was it?". Pure: the components that show them import from here.
import type { AnswerPart, Choices, Earmark, EnvelopeOut, FixedOut, HeldPart, Plan, QuestionView } from "@/services/generated";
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
    case "tapped":
      return "tapped, not seen leaving yet";
    case "goals":
      return "for goals kept here";
    case "savings":
      return "savings to move";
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
 * One earmark in words (O-3). An envelope says what it is saving ("Birthday: saving ₹1,666.66 this
 * month" while it holds no more than a month's share, else "Birthday: ₹5,000 saved"); money taken back
 * says it waits to move ("Waiting to move: ₹2,619.05 taken back from Birthday"); the rest "label ₹X".
 */
export function earmarkText(e: Earmark, envelopes: EnvelopeOut[] = []): string {
  if (e.kind === "envelope") {
    const env = envelopes.find((x) => x.id === e.ref_id);
    return env && e.paise <= env.monthly_paise ? `${e.label}: saving ${inr(e.paise)} this month` : `${e.label}: ${inr(e.paise)} saved`;
  }
  if (e.kind === "to_move_back") return `Waiting to move: ${inr(e.paise)} ${e.label.charAt(0).toLowerCase()}${e.label.slice(1)}`;
  return `${e.label} ${inr(e.paise)}`;
}

/**
 * What the money was, in plain words (O-4), each one of the engine's answers:
 * "Just spending" is spent from savings (`want_from_savings`), and so is "Dates" (the row is then
 * filed under Dates); "A fixed payment" names a bill (`need`); "Bought what you saved for" names an
 * envelope (`want`) or a goal (`need`); "Money moved" and "Invested" are as they say.
 */
export type Choice = "spending" | "dates" | "fixed" | "saved" | "moved" | "invested";

export function choiceLabel(c: Choice, choices: Choices): string {
  switch (c) {
    case "spending":
      return "Just spending";
    case "dates":
      return "Dates";
    case "fixed":
      return "A fixed payment";
    case "saved":
      return "Bought what you saved for";
    case "moved":
      return `Money moved to ${choices.spending_account ?? "spending"}`;
    case "invested":
      return "Invested";
  }
}

/** The choices offered, in the owner's order: Just spending first, then Dates (one whole answer, so
 * not in a split nor for money from before)… */
export function offered(c: Choices, noDates: boolean): Choice[] {
  const has = (k: string) => c.kinds.includes(k as Choices["kinds"][number]);
  const out: Choice[] = [];
  if (has("want_from_savings")) out.push("spending");
  if (has("want_from_savings") && !noDates) out.push("dates");
  if (has("need") && c.bills.length > 0) out.push("fixed");
  if ((has("want") && c.want_goals.length > 0) || (has("need") && c.need_goals.length > 0)) out.push("saved");
  if (has("moved_to_spending")) out.push("moved");
  if (has("invested")) out.push("invested");
  return out;
}

/** What a choice may name: a fixed payment names a bill; "saved for" an envelope or a goal. */
export function picks(c: Choice, q: Choices): { value: string; label: string }[] {
  if (c === "fixed") return q.bills.map((b) => ({ value: `bill:${b.id}`, label: b.name }));
  if (c === "saved")
    return [...q.want_goals.map((g) => ({ value: `want:${g.id}`, label: g.name })), ...q.need_goals.map((g) => ({ value: `need:${g.id}`, label: g.name }))];
  return [];
}

export const needsPick = (c: Choice) => c === "fixed" || c === "saved";

export function part(c: Choice, amount_paise: number, pick: string): AnswerPart {
  const id = pick.slice(pick.indexOf(":") + 1);
  switch (c) {
    case "spending":
    case "dates":
      return { kind: "want_from_savings", amount_paise, goal_id: null, commitment_id: null };
    case "fixed":
      return { kind: "need", amount_paise, goal_id: null, commitment_id: id };
    case "saved":
      return { kind: pick.startsWith("want:") ? "want" : "need", amount_paise, goal_id: id, commitment_id: null };
    case "moved":
      return { kind: "moved_to_spending", amount_paise, goal_id: null, commitment_id: null };
    case "invested":
      return { kind: "invested", amount_paise, goal_id: null, commitment_id: null };
  }
}

/** A stored part as a choice and its pick (a reopened answer's parts, pre-filled). */
export function fromPart(p: AnswerPart): { choice: Choice; pick: string } {
  switch (p.kind) {
    case "want_from_savings":
      return { choice: "spending", pick: "" };
    case "need":
      return p.commitment_id ? { choice: "fixed", pick: `bill:${p.commitment_id}` } : { choice: "saved", pick: `need:${p.goal_id ?? ""}` };
    case "want":
      return { choice: "saved", pick: `want:${p.goal_id ?? ""}` };
    case "moved_to_spending":
      return { choice: "moved", pick: "" };
    case "invested":
      return { choice: "invested", pick: "" };
    // "Just spending" from Kotak (S5-R1). Task 4's picker gives it its own choice.
    case "myself":
      return { choice: "spending", pick: "" };
  }
}

/** An answer in plain words: "Just spending ₹2,380", "Dates ₹2,380", "office travel ₹412". */
export function saidText(q: QuestionView): string {
  const name = (id: string | null, list: { id: string; name: string }[]) => list.find((x) => x.id === id)?.name;
  const dates = q.category === "dates" && q.parts.length === 1 && q.parts[0]!.kind === "want_from_savings";
  return q.parts
    .map((p) => {
      const words = dates
        ? "Dates"
        : p.kind === "need" && p.commitment_id
          ? (name(p.commitment_id, q.choices.bills) ?? "A fixed payment")
          : p.kind === "want" || p.kind === "need"
            ? `Bought ${name(p.goal_id, [...q.choices.want_goals, ...q.choices.need_goals]) ?? "what you saved for"}`
            : choiceLabel(fromPart(p).choice, q.choices);
      return `${words} ${inr(p.amount_paise)}`;
    })
    .join(", ");
}
