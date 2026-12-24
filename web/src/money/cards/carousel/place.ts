// Where each card of the carousel stands (pure). `pos` is the place in front, in cards; between two cards it is a fraction.

/** With three or more the cards go round in a ring; two only slide side to side. */
export const rings = (n: number) => n >= 3;

/** How many places card `i` is from the front: negative on the left. */
export function away(i: number, pos: number, n: number): number {
  if (!rings(n)) return i - pos;
  const d = (((i - pos) % n) + n) % n;
  return d > n / 2 ? d - n : d;
}

export interface Place {
  transform: string;
  opacity: number;
  /** The nearer to the front, the higher. */
  layer: number;
  /** Where the streak of light is across the card, in card widths: off its edge while the card faces you. */
  glint: number;
}

export function placeOf(i: number, pos: number, n: number): Place {
  const d = away(i, pos, n);
  const far = Math.abs(d);
  const near = Math.min(far, 1);
  // Half way round the ring a card changes sides: it has faded out by then.
  const edge = rings(n) ? n / 2 : 2.5;
  const opacity = Math.max(0, Math.min(1, (edge - far) / 0.45)) * (1 - 0.3 * near);
  return {
    transform: `translate3d(${(d * 58).toFixed(3)}%, 0, ${(-190 * far).toFixed(2)}px) rotateY(${(-Math.sign(d) * near * 34).toFixed(3)}deg)`,
    opacity: Number(opacity.toFixed(3)),
    layer: 100 - Math.round(far * 20),
    glint: Number((-1.3 + 2.6 * near).toFixed(3)),
  };
}

/** The card to settle on when a finger lets go at `pos`, moving at `speed` cards a second; never more than one past it. */
export function settleOn(pos: number, speed: number, from: number, n: number): number {
  const to = Math.max(from - 1, Math.min(from + 1, Math.round(pos + Math.max(-0.6, Math.min(0.6, speed * 0.18)))));
  return rings(n) ? to : Math.max(0, Math.min(n - 1, to));
}

/** Dragged past the last of two, it gives a little and no more. */
export function held(pos: number, n: number): number {
  if (rings(n)) return pos;
  if (pos < 0) return pos * 0.25;
  return pos > n - 1 ? n - 1 + (pos - n + 1) * 0.25 : pos;
}

export const indexOf = (place: number, n: number) => ((place % n) + n) % n;
