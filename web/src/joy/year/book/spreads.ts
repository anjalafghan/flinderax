// What the year book holds, worked out from the year's own data. Pure: no React, no page.
import type { YearDate, YearPhoto, YearView } from "../api";

export const NAMES = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/** Whether there is a money page to show. */
export const hasMoney = (v: YearView) => !!v.year_total || !!v.money;

/** One date standing up out of a month's spread. */
export interface Pop {
  d: YearDate;
  /** Its photos, the cover first. */
  photos: YearPhoto[];
}

export interface MonthPops {
  /** 1 to 12. */
  month: number;
  href: string;
  pops: Pop[];
}

/** "/joy/year/2026/11" → 11; 0 when it is not a month's page. */
export function monthOf(href: string): number {
  const m = Number(/\/year\/\d{4}\/(\d{1,2})$/.exec(href)?.[1] ?? 0);
  return m >= 1 && m <= 12 ? m : 0;
}

/** Every month that has dates, in order, each date with its own photos. */
export function monthsOf(dates: YearDate[], photos: YearPhoto[]): MonthPops[] {
  const by = new Map<number, MonthPops>();
  for (const d of dates) {
    const month = monthOf(d.href);
    if (!month) continue;
    const at = by.get(month) ?? { month, href: d.href, pops: [] };
    at.pops.push({ d, photos: photos.filter((p) => p.title === d.title && p.when === d.day) });
    by.set(month, at);
  }
  return [...by.values()].sort((a, b) => a.month - b.month);
}

/** The most dates that stand on one page; the rest are on the month's own page. */
export const MOST_ON_PAGE = 8;

/** Where a pop-up stands: its middle across the page and its foot down it, both in %, and how big it is. */
export interface Spot {
  x: number;
  y: number;
  size: number;
}

/** How many stand in each row, far to near, for 1, 2, … dates. */
const ROWS = [[1], [1, 1], [2, 1], [2, 2], [2, 1, 2], [2, 2, 2], [2, 3, 2], [3, 2, 3]];
/** Where the rows stand down the page: the far one leaves the month's name in sight behind it, the near one its label in front. */
const DOWN = [[], [66], [55, 92], [44, 67, 91]];
const ACROSS = [[], [50], [26, 74], [19, 50, 81]];
const SIZE = [1.15, 1.02, 0.95, 0.95, 0.8, 0.8, 0.66, 0.66];

/** Stands `n` pop-ups on a page in rows, far to near. */
export function stand(n: number): Spot[] {
  if (n <= 0) return [];
  const at = Math.min(n, MOST_ON_PAGE) - 1;
  const rows = ROWS[at]!;
  return rows.flatMap((many, row) =>
    ACROSS[many]!.map((x) => ({
      // Two dates stand either side of the middle; rows of two lean one way and then the other.
      x: n === 2 ? (row ? 62 : 38) : many === 2 ? x + (row % 2 ? 3 : -2) : x,
      y: DOWN[rows.length]![row]!,
      size: SIZE[at]!,
    })),
  );
}

/** Splits a month over the two pages of an open book, the first dates on the left. */
export function halves<T>(all: T[]): [T[], T[]] {
  const mid = Math.ceil(all.length / 2);
  return [all.slice(0, mid), all.slice(mid)];
}
