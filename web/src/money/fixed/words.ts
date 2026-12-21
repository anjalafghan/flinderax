// How a fixed payment reads on its page: its schedule, its tags, and the server's refusals worded
// plainly beside the field they are about. Formatting only: no figure is worked out here.
import type { CommitmentOut } from "@/services/generated";
import { inr, monthAndYear } from "../format";

export const MONTHS = [
  "January", "February", "March", "April", "May", "June",
  "July", "August", "September", "October", "November", "December",
];

/** 1 -> "1st", 12 -> "12th", 22 -> "22nd". */
export function ordinal(n: number): string {
  const teen = n % 100 >= 11 && n % 100 <= 13;
  const end = teen ? "th" : ({ 1: "st", 2: "nd", 3: "rd" } as Record<number, string>)[n % 10] ?? "th";
  return `${n}${end}`;
}

/** "₹2,000 a month · 5th", "₹6,000 each time · 10th", "₹24,000 a year · 15 March". */
export function scheduleLine(c: CommitmentOut): string {
  const amount = inr(c.amount_paise);
  if (c.frequency === "yearly") {
    const month = c.due_month ? MONTHS[c.due_month - 1] : null;
    return month ? `${amount} a year · ${c.day_of_month} ${month}` : `${amount} a year · ${ordinal(c.day_of_month)}, month not set`;
  }
  if (c.every_months > 1) return `${amount} each time · ${ordinal(c.day_of_month)}`;
  return `${amount} a month · ${ordinal(c.day_of_month)}`;
}

/** `2027-01` -> a month count, to compare months. */
const monthIndex = (ym: string) => Number(ym.slice(0, 4)) * 12 + Number(ym.slice(5, 7)) - 1;

/** Payments left up to `end` (`2027-01`), this month's included, as of `today` (`2026-12-16`). */
export function monthsLeft(end: string, today: string): number {
  return Math.max(0, monthIndex(end) - monthIndex(today) + 1);
}

/** The names "Paid by" can show. */
export type PayerNames = {
  accounts: { account_id: string; name: string }[];
  cards: { card_id: string; card_name: string }[];
};

/** "Paid by Main Card · 1 left", "Paid from HDFC"; `null` when nothing says who pays it. */
export function paidByLine(c: CommitmentOut, names: PayerNames, today: string): string | null {
  const card = c.card_id ? names.cards.find((x) => x.card_id === c.card_id) : undefined;
  const account = c.account_id ? names.accounts.find((a) => a.account_id === c.account_id) : undefined;
  const who = c.card_id ? `Paid by ${card?.card_name ?? "a card"}` : account ? `Paid from ${account.name}` : null;
  if (!who) return null;
  if (!c.end_month) return who;
  const left = monthsLeft(c.end_month, today);
  return `${who} · ${left > 0 ? `${left} left` : "Ended"}`;
}

/** The small chips under a payment's name (`today`, `2026-12-16`, for a pause still running). */
export function tagsOf(c: CommitmentOut, today?: string): string[] {
  const tags: string[] = [];
  if (c.spread) tags.push("Paid in bits");
  if (c.frequency !== "yearly" && c.every_months > 1) tags.push(`Every ${c.every_months} months`);
  if (c.waiting_from && c.first_month) tags.push(`Put off to ${monthAndYear(c.first_month)}`);
  if (!c.active) tags.push("Paused");
  if (c.paused_until && (!today || monthIndex(c.paused_until) >= monthIndex(today))) tags.push(`Paused until ${monthAndYear(c.paused_until)}`);
  return tags;
}

/** By the day they fall on, then by name. */
export const byDay = (cs: CommitmentOut[]) =>
  [...cs].sort((a, b) => a.day_of_month - b.day_of_month || a.label.localeCompare(b.label));

/** The inputs of the form a refusal can be shown beside. */
export type Field = "label" | "amount" | "day" | "every" | "first" | "due" | "category" | "account" | "spread" | "pause";

const FIELDS: readonly string[] = ["label", "amount", "day", "every", "first", "due", "category", "account", "spread", "pause"];

/**
 * A refusal from the fixed payment create and update routes: the input it is about (the `field` the
 * server names, one this form has) and its words with the server's field names put plainly. A refusal
 * with no input of its own has `field: null` and is shown under the form.
 */
export function errorField(message: string, field?: string | null): { field: Field | null; message: string } {
  const plain = message
    .replace(/\s*\(first_month, like 2026-12\)/, "")
    .replace(/^day_of_month\b/, "The day")
    .replace(/^every_months\b/, "How often")
    .replace(/^first_month\b/, "The first month")
    .replace(/^due_month\b/, "The month")
    .replace(/^category\b/, "The category")
    .replace(/^label is required$/, "Give it a name")
    .replace(/^label is too long$/, "That name is too long")
    .replace(/^paused_until\b/, "The pause")
    .replace(/end_month/g, "its last month");
  return { field: field && FIELDS.includes(field) ? (field as Field) : null, message: plain };
}
