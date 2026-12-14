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

/** The small chips under a payment's name. */
export function tagsOf(c: CommitmentOut): string[] {
  const tags: string[] = [];
  if (c.spread) tags.push("Paid in bits");
  if (c.frequency !== "yearly" && c.every_months > 1) tags.push(`Every ${c.every_months} months`);
  if (c.waiting_from && c.first_month) tags.push(`Put off to ${monthAndYear(c.first_month)}`);
  if (!c.active) tags.push("Paused");
  return tags;
}

/** By the day they fall on, then by name. */
export const byDay = (cs: CommitmentOut[]) =>
  [...cs].sort((a, b) => a.day_of_month - b.day_of_month || a.label.localeCompare(b.label));

/** The inputs of the form a refusal can be shown beside. */
export type Field = "label" | "amount" | "day" | "every" | "first" | "due" | "category" | "account" | "spread";

/**
 * The field a refusal from the fixed payment create and update routes is about, and its words with the
 * server's field names put plainly. The server sends `field: null` for these, so the message says
 * which; one it can't place is shown under the form (`field: null`).
 */
export function errorField(message: string): { field: Field | null; message: string } {
  const plain = message
    .replace(/\s*\(first_month, like 2026-12\)/, "")
    .replace(/^day_of_month\b/, "The day")
    .replace(/^every_months\b/, "How often")
    .replace(/^first_month\b/, "The first month")
    .replace(/^due_month\b/, "The month")
    .replace(/^category\b/, "The category")
    .replace(/^label is required$/, "Give it a name")
    .replace(/^label is too long$/, "That name is too long")
    .replace(/end_month/g, "its last month");
  const field: Field | null = /^label\b/.test(message)
    ? "label"
    : /amount/i.test(message)
      ? "amount"
      : /day_of_month/.test(message)
        ? "day"
        : /every_months/.test(message)
          ? "every"
          : /first_month|first due/.test(message)
            ? "first"
            : /due_month/.test(message)
              ? "due"
              : /^category\b/.test(message)
                ? "category"
                : /account/i.test(message)
                  ? "account"
                  : /through the month/.test(message)
                    ? "spread"
                    : null;
  return { field, message: plain };
}
