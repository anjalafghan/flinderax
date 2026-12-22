// How a string of lights hangs across the page. Pure: a share of the way across in, a share of the drop out.

/** The nails it is hung from: how far across, how high, and how low it hangs before the next. */
const NAILS = [
  { x: -0.02, y: 0.02, sag: 0.62 },
  { x: 0.34, y: 0.19, sag: 0.46 },
  { x: 0.67, y: 0.13, sag: 0.58 },
  { x: 1.02, y: 0.16, sag: 0 },
];

/** How low the wire is at `x` (0 to 1 across), 0 the top and 1 the bottom of the space it hangs in. */
export function wireAt(x: number): number {
  const i = Math.max(0, NAILS.findIndex((_, k) => k < NAILS.length - 1 && x <= NAILS[k + 1]!.x));
  const a = NAILS[i]!;
  const b = NAILS[i + 1]!;
  const t = (x - a.x) / (b.x - a.x);
  return a.y + (b.y - a.y) * t + a.sag * 4 * t * (1 - t);
}

/** The nails you can see. */
export const nails = NAILS.filter((n) => n.x > 0 && n.x < 1);

/** The wire as a path in a 1000 × 100 box, stretched to fit. */
export const wirePath = (() => {
  const pts = Array.from({ length: 73 }, (_, i) => -0.02 + (i / 72) * 1.04);
  return pts.map((x, i) => `${i ? "L" : "M"}${(x * 1000).toFixed(1)},${(wireAt(x) * 100).toFixed(2)}`).join("");
})();

export interface Bulb {
  /** Share of the way across, and down. */
  x: number;
  y: number;
}

/** Evenly along the page, none on a nail. */
export const BULBS: Bulb[] = Array.from({ length: 22 }, (_, i) => (i + 0.5) / 22).map((x) => ({ x, y: wireAt(x) }));
