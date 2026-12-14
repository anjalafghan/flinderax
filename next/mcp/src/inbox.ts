// The unrecognised-alert inbox: bank texts joy's parser could not read sit in `unrecognized_alerts`
// for 30 days. These helpers let Claude help sort them: read them (masked), run a cleaned-up copy
// through joy's own parser, then dismiss. Typing a transaction in by hand is the web app's for now
// (money-first cutover D21). Pure functions; no IO.

/** Categories the server accepts (next's `rules/alerts.rs` CATEGORIES; a test keeps them equal). */
export const CATEGORIES = [
  "food",
  "groceries",
  "shopping",
  "transport",
  "fuel",
  "bills",
  "entertainment",
  "health",
  "travel",
  "rent",
  "emi",
  "cash",
  "dates",
  "people",
  "transfer",
  "income",
  "investments",
  "fees",
  "refund",
  "other",
  "uncategorized",
  "donation",
  "gifts",
  "subscriptions",
  "personal_care",
  "household",
  "education",
  "date_travel",
  "emi_purchase",
  "lent",
] as const;

/** Card, account, phone and reference numbers: 8+ digits in a row, or a 4-4-4-4 card. Keeps the last 4. */
export function maskDigits(text: string): string {
  return text
    .replace(/\b\d{4}[ -]\d{4}[ -]\d{4}[ -]\d{4}\b/g, (m) => `XX${m.slice(-4)}`)
    .replace(/\d{8,}/g, (m) => `XX${m.slice(-4)}`);
}

/** First 16 bytes of SHA-256, as hex. */
export async function shortHash(text: string): Promise<string> {
  const digest = new Uint8Array(
    await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text)),
  );
  return [...digest.slice(0, 16)]
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
}

export const SORT_INBOX_PROMPT = [
  "Sort my joy inbox: bank texts the app could not read.",
  "1. Call money_unrecognized. Numbers of 8 digits or more are masked to their last 4; that is enough.",
  "2. For each text decide: a transaction, not a transaction (an OTP, a promo, a balance-only message, a failed or reversed payment), or unsure.",
  "3. For each transaction, write a cleaned-up copy in the shape of an ordinary bank text joy can read (the bank's wording, the amount exactly as written, the date, the account's or card's last 4 digits, the payee).",
  "4. Show me one table of what you propose (the cleaned-up texts, plus the ones you'd dismiss and why) and wait for my yes. Do not send anything before I answer.",
  "5. After I say yes: call money_parse_text with each cleaned-up text and its alert_id. It clears the alert only when it answers created. When it answers duplicate, leave the alert and show me which existing transaction it matched, so I can say whether it really is the same payment; when it answers unrecognized, leave the alert and tell me to type that one in the app. Call money_dismiss_unrecognized for the non-transactions (after my yes). Leave the unsure ones alone.",
  "6. Finally say how many were added, dismissed and left, and name any bank template that kept failing so the parser can learn it.",
  "Clear a transaction's alert only when it answers created. Never change existing transactions.",
].join("\n");
