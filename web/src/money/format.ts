// Money words for the Money place, written as the engine writes them (`format_inr`, `short_date`).
import type { How } from "@/services/generated";

/** 683900 -> "₹6,839"; 150 -> "₹1.50"; -5000 -> "-₹50". Indian grouping, paise only when there are some. */
export function inr(paise: number): string {
  const sign = paise < 0 ? "-" : "";
  const abs = Math.abs(paise);
  const digits = String(Math.floor(abs / 100));
  const grouped =
    digits.length <= 3
      ? digits
      : `${digits.slice(0, -3).replace(/\B(?=(\d{2})+$)/g, ",")},${digits.slice(-3)}`;
  const rest = abs % 100;
  return rest === 0 ? `${sign}₹${grouped}` : `${sign}₹${grouped}.${String(rest).padStart(2, "0")}`;
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const LONG_MONTHS = [
  "January", "February", "March", "April", "May", "June",
  "July", "August", "September", "October", "November", "December",
];

/** "2026-12-09" -> "9 Dec". */
export function shortDate(ymd: string): string {
  const [, m, d] = ymd.split("-").map(Number);
  return `${d} ${MONTHS[(m ?? 1) - 1]}`;
}

/** "12 Dec", "12–13 Dec", or "31 Dec – 1 Jan" across a month end. */
export function dayRange(first: string, last: string): string {
  if (first === last) return shortDate(first);
  const [a, b] = [shortDate(first), shortDate(last)];
  const [aDay, aMon] = a.split(" ");
  const [bDay, bMon] = b.split(" ");
  return aMon === bMon ? `${aDay}–${bDay} ${bMon}` : `${a} – ${b}`;
}

/** "2027-01-01" -> "January", or "January 2028" when it is not this year or next. */
export function monthName(ymd: string, today: string): string {
  const [y, m] = ymd.split("-").map(Number);
  const thisYear = Number(today.slice(0, 4));
  const name = LONG_MONTHS[(m ?? 1) - 1]!;
  return y === thisYear || y === thisYear + 1 ? name : `${name} ${y}`;
}

/** "2026-12" (or "2026-12-01") -> "December 2026": a month with its year, always. */
export function monthAndYear(ym: string): string {
  const [y, m] = ym.split("-").map(Number);
  return `${LONG_MONTHS[(m ?? 1) - 1]!} ${y}`;
}

/** An instant (RFC 3339) as a plain local time: "10 Dec, 10:00". Relative wording is Stage 5. */
export function instant(rfc3339: string): string {
  const d = new Date(rfc3339);
  const day = `${d.getDate()} ${MONTHS[d.getMonth()]}`;
  const time = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  return `${day}, ${time}`;
}

/** The sum that made a figure, from its terms only: "₹28,460 Wants − ₹16,000 Dates = ₹12,460 Personal". */
export function howText(how: How): string {
  const terms = how.terms
    .map((t, i) => {
      if (i === 0) return `${inr(t.paise)} ${t.label}`;
      const sign = t.paise < 0 ? "−" : "+";
      return `${sign} ${inr(Math.abs(t.paise))} ${t.label}`;
    })
    .join(" ");
  return `${terms} = ${inr(how.result_paise)} ${how.result_label}`;
}

export const WEEK = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
/** "Sat, 12 Dec". */
export const dayWords = (day: string) => `${WEEK[(new Date(`${day}T00:00:00Z`).getUTCDay() + 6) % 7]}, ${shortDate(day)}`;

/** "₹1,200 less than", "₹300 more than" or "the same as", for now against before. */
export const against = (now: number, before: number) => (now === before ? "the same as" : `${inr(Math.abs(now - before))} ${now < before ? "less" : "more"} than`);

/** "2026-11" moved by `by` months. */
export function shiftMonth(month: string, by: number): string {
  const [y, m] = month.split("-").map(Number);
  const i = y! * 12 + (m! - 1) + by;
  return `${Math.floor(i / 12)}-${String((i % 12) + 1).padStart(2, "0")}`;
}
