// The words of Today's pots, written from the engine's figures only (S5-R3 to S5-R11). Nothing here adds
// or subtracts money; it formats.
import type { AccountEarmarks, PotOut, SavingsOut } from "@/services/generated";
import { inr } from "../format";

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const LONG_MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

const clock = (d: Date) => `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
const sameDay = (a: Date, b: Date) => a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
const dayBefore = (a: Date, b: Date) => sameDay(a, new Date(b.getFullYear(), b.getMonth(), b.getDate() - 1));

/** "₹4,164 of ₹5,397 left". */
export function potLine(p: PotOut): string {
  return `${inr(p.left_paise)} of ${inr(p.of_paise)} left`;
}

/** "₹208/day · 20 days left". */
export function perDay(p: PotOut): string {
  return `${inr(p.per_day_paise)}/day · ${p.days_left} ${p.days_left === 1 ? "day" : "days"} left`;
}

/** What the engine's `balance_source` says in words (S5-R11); anything else is an estimate. */
export function sourceWords(source: string | null): string {
  switch (source) {
    case "bank_text":
      return "bank text";
    case "statement":
      return "statement";
    case "typed":
      return "typed in";
    default:
      return "estimate";
  }
}

/** "HDFC from bank text, 10:04 today"; without a time, "HDFC from bank text". */
export function freshness(a: AccountEarmarks, now: Date): string {
  const head = `${a.name} from ${sourceWords(a.balance_source)}`;
  if (!a.balance_as_of) return head;
  const at = new Date(a.balance_as_of);
  if (Number.isNaN(at.getTime())) return head;
  if (sameDay(at, now)) return `${head}, ${clock(at)} today`;
  if (dayBefore(at, now)) return `${head}, yesterday ${clock(at)}`;
  return `${head}, ${at.getDate()} ${MONTHS[at.getMonth()]}`;
}

/** "just now", "5 min ago", "2 h ago", "yesterday 18:40", "5 Dec". */
export function relative(ms: number, now: Date): string {
  const at = new Date(ms);
  const secs = Math.max(0, Math.floor((now.getTime() - ms) / 1000));
  if (secs < 60) return "just now";
  if (secs < 3600 && sameDay(at, now)) return `${Math.floor(secs / 60)} min ago`;
  if (sameDay(at, now)) return `${Math.floor(secs / 3600)} h ago`;
  if (dayBefore(at, now)) return `yesterday ${clock(at)}`;
  return `${at.getDate()} ${MONTHS[at.getMonth()]}`;
}

/** "Refreshed 2 min ago". */
export function refreshed(ms: number, now: Date): string {
  return `Refreshed ${relative(ms, now)}`;
}

/** "2027-01" or "2027-01-01" -> "Jan". */
export function monthShort(ym: string): string {
  return MONTHS[Number(ym.split("-")[1]) - 1] ?? ym;
}

/** "back on track by March"; with no pace to refill at, "no refill set yet"; with no dip, "". */
export function refillText(s: SavingsOut): string {
  if (s.back_on_track_by) return `back on track by ${LONG_MONTHS[Number(s.back_on_track_by.split("-")[1]) - 1]}`;
  return s.no_refill_paise > 0 ? "no refill set yet" : "";
}

/** The Needs part of the pots line: "Needs ₹3,000 left". */
export function needsText(left: number): string {
  return `Needs ${inr(left)} left`;
}

/** "₹1,450 goes back to savings with this month's move"; "" when none of it does. A neutral note, not a shortfall. */
export function backText(s: SavingsOut): string {
  return s.back_with_move_paise > 0 ? `${inr(s.back_with_move_paise)} goes back to savings with this month's move` : "";
}

/** The Savings part of the pots line: "Savings ₹6,839 short, back on track by March", or "Savings on track". */
export function savingsText(s: SavingsOut): string {
  const short = s.short_paise;
  if (short <= 0) return "Savings on track";
  const when = refillText(s);
  return when ? `Savings ${inr(short)} short, ${when}` : `Savings ${inr(short)} short`;
}
