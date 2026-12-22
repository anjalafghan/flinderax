// The words of Today's pots, written from the engine's figures only (S5-R3 to S5-R11). Nothing here adds
// or subtracts money; it formats.
import type { AccountEarmarks, AlsoPaid, GoalPlan, NeedsItem, PotOut, SavingsOut } from "@/services/generated";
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

const KNOWN_SOURCES = ["bank_text", "statement", "typed"];

/** "5 Dec" from an instant, in the viewer's day. */
const dayMonth = (at: Date) => `${at.getDate()} ${MONTHS[at.getMonth()]}`;

/**
 * Where a balance came from and when (S5-R11). `movesSince` is the server's count of amount-only texts
 * on top of the real figure: "HDFC estimated: statement 5 Dec + 3 texts since". A source the engine
 * does not know is carried over: "HDFC estimated: carried over, 5 Dec". Otherwise "HDFC from bank
 * text, 10:04 today" (yesterday, or the day); without a time, "HDFC from bank text".
 */
export function freshness(a: AccountEarmarks, now: Date, movesSince = 0): string {
  const at = a.balance_as_of ? new Date(a.balance_as_of) : null;
  const when = at && !Number.isNaN(at.getTime()) ? at : null;
  const known = a.balance_source !== null && KNOWN_SOURCES.includes(a.balance_source);
  if (movesSince > 0) {
    const source = known ? sourceWords(a.balance_source) : "carried over";
    return `${a.name} estimated: ${source}${when ? ` ${dayMonth(when)}` : ""} + ${movesSince} ${movesSince === 1 ? "text" : "texts"} since`;
  }
  if (!known) return `${a.name} estimated: carried over${when ? `, ${dayMonth(when)}` : ""}`;
  const head = `${a.name} from ${sourceWords(a.balance_source)}`;
  if (!when) return head;
  if (sameDay(when, now)) return `${head}, ${clock(when)} today`;
  if (dayBefore(when, now)) return `${head}, yesterday ${clock(when)}`;
  return `${head}, ${dayMonth(when)}`;
}

/** "Offline, from 09:12", "Offline, from yesterday 18:40", "Offline, from 5 Dec": when the copy on screen was saved. */
export const offlineFrom = (ms: number, now: Date): string => `Offline, from ${savedWhen(ms, now)}`;

/** A saved copy shown while a slow line brings the live one. */
export const updatingFrom = (ms: number, now: Date): string => `Slow connection: from ${savedWhen(ms, now)}, updating`;

function savedWhen(ms: number, now: Date): string {
  const at = new Date(ms);
  if (sameDay(at, now)) return clock(at);
  if (dayBefore(at, now)) return `yesterday ${clock(at)}`;
  return dayMonth(at);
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

type Drawn = Pick<GoalPlan, "name" | "drawn_paise"> & { refill_left_paise?: number };

/** The goals something was taken from, biggest first. */
export function drawnGoals(goals: Drawn[]): Drawn[] {
  return goals.map((g) => ({...g, drawn_paise: g.refill_left_paise ?? g.drawn_paise})).filter((g) => g.drawn_paise > 0).sort((a, b) => b.drawn_paise - a.drawn_paise);
}

/**
 * Why savings are short, in words: "₹32,910 taken from 3 goals · back by Feb", and when part of it was
 * spent, "· ₹2,000 spent from savings". "" when savings are not short.
 */
export function takenText(s: SavingsOut, goals: Drawn[]): string {
  if (s.short_paise <= 0) return "";
  const n = drawnGoals(goals).length;
  const parts: string[] = [];
  if (s.dipped_paise > 0) {
    let dip = `${inr(s.dipped_paise)} taken from ${n || 1} ${n === 1 || n === 0 ? "goal" : "goals"}`;
    if (s.back_on_track_by) dip += ` · back by ${monthShort(s.back_on_track_by)}`;
    else if (s.no_refill_paise > 0) dip += " · no refill set yet";
    parts.push(dip);
  }
  if (s.gap_paise > 0) parts.push(`${inr(s.gap_paise)} spent from savings`);
  return parts.length ? parts.join(" · ") : `${inr(s.short_paise)} short`;
}

/** "Dec ₹21,226 · Jan ₹11,684, whole by February"; with no pace, the refillText hint; "" with no dip. */
export function goesBackText(s: SavingsOut): string {
  const months = s.refill.filter((r) => r.paise > 0).map((r) => `${monthShort(r.month)} ${inr(r.paise)}`);
  if (!months.length || !s.back_on_track_by) return refillText(s);
  return `${months.join(" · ")}, whole by ${LONG_MONTHS[Number(s.back_on_track_by.split("-")[1]) - 1]}`;
}

/** The items counted in Needs, as one line: "Office travel, Donation, ARATI KADAM AFGHAN". */
export function needsItemsText(items: NeedsItem[]): string {
  return items.map((i) => i.label).join(", ");
}

/** "Not counted here: SIP ₹25,000 (invest) · RD for trips ₹2,000 (for dates)"; "" when none. */
export function alsoPaidText(items: AlsoPaid[]): string {
  if (!items.length) return "";
  return `Not counted here: ${items.map((i) => `${i.label} ${inr(i.amount_paise)} (${i.kind === "dates" ? "for dates" : "invest"})`).join(" · ")}`;
}
