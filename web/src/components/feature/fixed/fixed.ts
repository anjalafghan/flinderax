// Pure helpers for the Fixed payments section. Money is integer paise.

import type { Bucket, Commitment } from "@/services/types";
import { freqOf } from "@/utils/freq";

/** What a payment takes each month: all of a monthly one, a twelfth of a yearly one, a share of one every few months. */
export function monthlyShare(c: Commitment): number {
  const f = freqOf(c);
  if (f.kind === "yearly") return Math.floor(c.amount_paise / 12);
  if (f.kind === "every") return Math.floor(c.amount_paise / f.months);
  return c.amount_paise;
}

/** Paid straight out each month, or set aside each month for a bill that comes later. */
export type Cadence = "monthly" | "set-aside";

export function cadenceOf(c: Commitment): Cadence {
  return freqOf(c).kind === "monthly" ? "monthly" : "set-aside";
}

export type Filter = "all" | Cadence | Bucket;

export function matches(c: Commitment, f: Filter): boolean {
  return f === "all" || cadenceOf(c) === f || c.bucket === f;
}

/** A yearly bill whose month isn't known yet: it is set aside for, but can't be put on the calendar. */
export function dueMonthMissing(c: Commitment): boolean {
  return freqOf(c).kind === "yearly" && !c.due_month;
}

/**
 * Whether a payment takes anything in this month ("YYYY-MM"): running, and inside its start and last
 * month, as the planner counts it. Before its start month nothing is paid or set aside yet.
 */
export function runsIn(c: Commitment, month: string): boolean {
  return (
    c.active &&
    !(c.start_month && month < c.start_month) &&
    !(c.end_month && month > c.end_month)
  );
}

export interface Overview {
  total_paise: number;
  active: number;
  byBucket: Record<Bucket, number>;
  /** Per paying account, biggest first. */
  byAccount: { account_id: string | null; count: number; total_paise: number }[];
}

/** Totals over the payments that take something this month (paused, ended or not yet started ones don't). */
export function overview(cs: Commitment[], month: string): Overview {
  const byBucket: Record<Bucket, number> = { needs: 0, savings: 0, wants: 0 };
  const accounts = new Map<string | null, { count: number; total_paise: number }>();
  let total = 0;
  let active = 0;
  for (const c of cs) {
    if (!runsIn(c, month)) continue;
    const m = monthlyShare(c);
    total += m;
    active += 1;
    byBucket[c.bucket] += m;
    const a = accounts.get(c.account_id) ?? { count: 0, total_paise: 0 };
    a.count += 1;
    a.total_paise += m;
    accounts.set(c.account_id, a);
  }
  return {
    total_paise: total,
    active,
    byBucket,
    byAccount: [...accounts.entries()]
      .map(([account_id, a]) => ({ account_id, ...a }))
      .sort((x, y) => y.total_paise - x.total_paise),
  };
}

/** By the day they fall on, then by name. */
export function byDay(cs: Commitment[]): Commitment[] {
  return [...cs].sort(
    (a, b) => a.day_of_month - b.day_of_month || a.label.localeCompare(b.label),
  );
}
