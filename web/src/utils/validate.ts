// Form checks shared by more than one screen. Pure: strings in, a value or a message out.
// Rupees become paise only through `toPaise`; nothing here uses float money.

import { parseDay } from "@/utils/dates";
import { toPaise } from "@/utils/money";

/** What an income or a fixed payment form needs before it is sent: a name, a positive amount and a day. */
export type DatedAmount =
  | { ok: true; label: string; amount_paise: number; day_of_month: number }
  | { ok: false; error: string };

export const DATED_AMOUNT_ERROR =
  "Add a name, a positive amount and the day of the month (1-31).";

/** Checks a name, an amount in rupees and a day of the month, as typed. The name comes back trimmed. */
export function checkDatedAmount(f: {
  label: string;
  amount: string;
  day: string;
}): DatedAmount {
  const amount = toPaise(f.amount);
  const day = parseDay(f.day);
  if (!f.label.trim() || amount === null || amount <= 0 || day === null) {
    return { ok: false, error: DATED_AMOUNT_ERROR };
  }
  return {
    ok: true,
    label: f.label.trim(),
    amount_paise: amount,
    day_of_month: day,
  };
}

/**
 * A card's optional statement day, due day and credit limit, as typed. Blank is fine (nothing set);
 * anything typed must be a day 1-31 or an amount. Returns the message to show, or null when all is well.
 */
export function cardFieldsError(f: {
  statementDay: string;
  dueDay: string;
  creditLimit: string;
}): string | null {
  if (
    (f.statementDay.trim() && parseDay(f.statementDay) === null) ||
    (f.dueDay.trim() && parseDay(f.dueDay) === null)
  ) {
    return "Statement day and due day must be between 1 and 31";
  }
  if (f.creditLimit.trim() && toPaise(f.creditLimit) === null) {
    return "Credit limit must be an amount";
  }
  return null;
}
