// What is stuck where in the year's scrapbook, worked out from the year's own data. Pure: no React, no page.
// Nothing is random: the same date is stuck down the same way every time the book is opened.
import type { YearDate, YearPhoto, YearView } from "../api";

export const NAMES = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/** Whether there is a money page to show. */
export const hasMoney = (v: YearView) => !!v.year_total || !!v.money;

/** One date with what we kept of it. */
export interface Kept {
  d: YearDate;
  /** Its photos, the cover first. */
  photos: YearPhoto[];
}

export interface MonthKept {
  /** 1 to 12. */
  month: number;
  href: string;
  dates: Kept[];
}

/** "/joy/year/2026/11" → 11; 0 when it is not a month's page. */
export function monthOf(href: string): number {
  const m = Number(/\/year\/\d{4}\/(\d{1,2})$/.exec(href)?.[1] ?? 0);
  return m >= 1 && m <= 12 ? m : 0;
}

/** Every month that has dates, in order, each date with its own photos. */
export function monthsOf(dates: YearDate[], photos: YearPhoto[]): MonthKept[] {
  const by = new Map<number, MonthKept>();
  for (const d of dates) {
    const month = monthOf(d.href);
    if (!month) continue;
    const at = by.get(month) ?? { month, href: d.href, dates: [] };
    at.dates.push({ d, photos: photos.filter((p) => p.title === d.title && p.when === d.day) });
    by.set(month, at);
  }
  return [...by.values()].sort((a, b) => a.month - b.month);
}

/** A date with this many photos needs a page to itself. */
const MANY = 3;
export const hasMany = (k: Kept) => k.photos.length >= MANY;

/** A month's pages: the first has its name and one date, the rest two dates each, or one that needs the room (`alone`). */
export function pagesOf<T>(dates: T[], alone: (d: T) => boolean = () => false): T[][] {
  const out: T[][] = [];
  dates.forEach((d, i) => {
    const page = out[out.length - 1];
    if (i > 1 && page && out.length > 1 && page.length === 1 && !alone(page[0]!) && !alone(d)) page.push(d);
    else out.push([d]);
  });
  return out;
}

/** A steady number for a name: what makes each date's page its own. */
export function seedOf(text: string): number {
  let h = 2166136261;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
  return h >>> 0;
}

/** Small steady "random" steps from a seed, 0 to 1. */
export function steps(seed: number): () => number {
  let s = seed || 1;
  return () => {
    s = (Math.imul(s ^ (s >>> 15), 2246822507) ^ Math.imul(s ^ (s >>> 13), 3266489909)) >>> 0;
    s = (s + 0x6d2b79f5) >>> 0;
    return (s % 10007) / 10007;
  };
}

/** A torn edge as a clip-path: `rough` is how deep the tears go, in % of the piece. `sides` may leave some cut straight. */
export function torn(seed: number, rough = 2.2, sides = "trbl"): string {
  const next = steps(seed);
  const N = 13;
  const along = (i: number) => (i / N) * 100 + (i % N ? (next() - 0.5) * 5 : 0);
  const deep = (side: string) => (sides.includes(side) ? next() * rough : 0);
  const pts: [number, number][] = [];
  for (let i = 0; i < N; i++) pts.push([along(i), deep("t")]);
  for (let i = 0; i < N; i++) pts.push([100 - deep("r"), along(i)]);
  for (let i = 0; i < N; i++) pts.push([100 - along(i), 100 - deep("b")]);
  for (let i = 0; i < N; i++) pts.push([deep("l"), 100 - along(i)]);
  return `polygon(${pts.map(([x, y]) => `${Math.max(0, Math.min(100, x)).toFixed(1)}% ${Math.max(0, Math.min(100, y)).toFixed(1)}%`).join(",")})`;
}

/** Where a piece is stuck: its middle (x from the page's middle in % of the page's width, y in % of the date's space), its width and how crooked it is. */
export type Spot = [x: number, y: number, w: number, turn: number];
export type Piece = "photo" | "second" | "thing" | "title" | "note" | "receipt" | "stamp";

/** The ways a date is laid out, by what there is of it. Mirrored on every other date. */
export const LAYOUT: Record<"photos" | "photo" | "bare", Partial<Record<Piece, Spot>>> = {
  photos: { photo: [-23, 41, 39, -4], second: [20, 26, 28, 7], thing: [17, 63, 31, -3], title: [-18, 88, 56, -2], note: [29, 91, 38, 3], stamp: [40, 48, 17, -14] },
  photo: { photo: [-22, 42, 40, 3], thing: [21, 44, 38, -4], title: [-18, 89, 56, -2], note: [28, 85, 40, 3], receipt: [33, 14, 25, 6], stamp: [6, 12, 17, 12] },
  bare: { thing: [-17, 40, 54, -4], receipt: [32, 27, 28, 5], title: [-12, 88, 66, -2], note: [24, 65, 46, 3], stamp: [39, 91, 17, -12] },
};
export const layoutOf = (k: Kept) => LAYOUT[k.photos.length > 1 ? "photos" : k.photos.length === 1 ? "photo" : "bare"];

/** The most prints on one page: two big ones and five small. Any more are said on the last one. */
export const MOST_PRINTS = 7;

/** A page of one date's photos: two big prints, the rest small in rows under them, and what goes with them in the gaps. */
export interface Album {
  big: [Spot, Spot];
  small: Spot[];
  rest: Partial<Record<Piece, Spot>>;
}

/** Under a month's name there is less height, so everything is a little smaller and the small ones keep to one row. */
export function albumOf(photos: number, underName: boolean): Album {
  const small = Math.max(1, Math.min(MOST_PRINTS, photos) - 2);
  if (underName) {
    const rows: Spot[][] = [
      [[-26, 62, 28, 3]],
      [[-33, 61, 26, 3], [-4, 63, 26, -4]],
      [[-36, 61, 23, 3], [-11, 63, 23, -4], [14, 60, 23, 2]],
      [[-38, 61, 20, 3], [-16, 63, 20, -4], [6, 60, 20, 2], [28, 62, 20, -3]],
      [[-40, 61, 18, 3], [-20, 63, 18, -4], [0, 60, 18, 2], [20, 63, 18, -3], [40, 61, 18, 4]],
    ];
    return {
      big: [[-25, 24, 40, -4], [14, 21, 31, 5]],
      small: rows[small - 1]!,
      rest: { thing: small > 3 ? [39, 38, 19, 6] : [36, 47, 24, 6], stamp: [40, 13, 16, -12], title: [-19, 90, 54, -2], note: [29, 88, 38, 3] },
    };
  }
  const rows: Spot[][] = [
    [[24, 53, 38, 3]],
    [[-6, 56, 32, -4], [29, 53, 32, 4]],
    [[-32, 56, 29, 3], [0, 58, 29, -3], [32, 55, 29, 4]],
    [[-32, 53, 29, 3], [0, 55, 29, -3], [32, 52, 29, 4], [-31, 75, 29, -4]],
    [[-32, 53, 29, 3], [0, 55, 29, -3], [32, 52, 29, 4], [-32, 74, 28, -4], [-1, 75, 28, 3]],
  ];
  return {
    big: [[-23, 20, 47, -4], [25, 18, 38, 5]],
    small: rows[small - 1]!,
    rest: { thing: small < 3 ? [-30, 56, 32, -5] : small === 3 ? [-27, 77, 30, -5] : [small === 4 ? 14 : 32, 77, 25, 5], stamp: [41, 38, 15, -12], title: [-16, 94, 60, -2], note: small < 4 ? [26, 80, 40, 3] : [32, 93, 32, 3] },
  };
}

/** What fills a page's corners (drawn in Bits.tsx). */
export type Bit = "sprig" | "stars" | "loop" | "hearts" | "ring" | "washi" | "stitch" | "sun" | "petals";
export const BITS: Bit[] = ["sprig", "stars", "loop", "ring", "washi", "hearts", "stitch", "petals", "sun"];
