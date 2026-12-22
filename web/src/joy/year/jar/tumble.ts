// Little folded papers in a glass jar: they fall, bump, roll and pile up. Pure: numbers in, numbers out.
// Units are the jar drawing's own (YearJar.tsx, 260 × 320).

/** The room inside the glass. */
export const JAR = { left: 45, right: 215, floor: 284, corner: 26, shoulder: 122, neckTop: 72, neckLeft: 93, neckRight: 167, mid: 130 };

export interface Bit {
  x: number;
  y: number;
  /** Where it was a step ago: its speed is the difference. */
  px: number;
  py: number;
  r: number;
  a: number;
  /** How fast it turns, radians a second. */
  spin: number;
  /** Seconds until it is dropped in. */
  wait: number;
}

/** How big each paper is: a few fill the bottom of the jar well, many still fit. */
export function sizeFor(n: number): number {
  const room = (JAR.right - JAR.left) * (JAR.floor - JAR.shoulder);
  return Math.max(6.5, Math.min(19, Math.sqrt((room * 0.4) / (Math.PI * Math.max(1, n)))));
}

/** The most papers simulated; a bigger year still says its number beside the jar. */
export const MOST = 90;

/** `n` papers waiting above the mouth, dropped in one after another. */
export function fill(n: number, rand: () => number): Bit[] {
  const count = Math.min(n, MOST);
  const r = sizeFor(count);
  return Array.from({ length: count }, (_, i) => {
    const size = r * (0.9 + rand() * 0.2);
    const x = JAR.mid + (rand() - 0.5) * (JAR.neckRight - JAR.neckLeft - 2 * size) * 0.8;
    const y = JAR.neckTop + size;
    return { x, y, px: x - (rand() - 0.5) * 1.2, py: y - 1, r: size, a: rand() * 6.3, spin: (rand() - 0.5) * 8, wait: 0.35 + (i * Math.min(1.9, 0.13 * count)) / count };
  });
}

/** How far left and right the glass lets something of size `r` go at height `y`. */
function sides(y: number, r: number): [number, number] {
  if (y >= JAR.shoulder) return [JAR.left + r, JAR.right - r];
  // The shoulder: from the body in to the neck.
  const t = Math.max(0, Math.min(1, (JAR.shoulder - y) / (JAR.shoulder - JAR.neckTop - 14)));
  const ease = t * t * (3 - 2 * t);
  return [JAR.left + (JAR.neckLeft - JAR.left) * ease + r, JAR.right - (JAR.right - JAR.neckRight) * ease - r];
}

function keepIn(b: Bit) {
  const [lo, hi] = sides(b.y, b.r);
  if (b.x < lo) b.x = lo;
  if (b.x > hi) b.x = hi;
  if (b.y > JAR.floor - b.r) {
    // What touches the bottom is held by it: paper does not slide on glass for long.
    b.y = JAR.floor - b.r;
    b.px += (b.x - b.px) * 0.3;
  }
  if (b.y < JAR.neckTop + b.r) b.y = JAR.neckTop + b.r;
  // The round corners at the foot.
  const cy = JAR.floor - JAR.corner;
  const cx = b.x < JAR.mid ? JAR.left + JAR.corner : JAR.right - JAR.corner;
  if (b.y > cy && (b.x < JAR.mid ? b.x < cx : b.x > cx)) {
    const dx = b.x - cx;
    const dy = b.y - cy;
    const d = Math.hypot(dx, dy);
    const most = Math.max(0, JAR.corner - b.r);
    if (d > most && d > 0) {
      b.x = cx + (dx / d) * most;
      b.y = cy + (dy / d) * most;
    }
  }
}

const STEP = 1 / 120;
const GRAVITY = 900;
/** Moved less than this in a step, it lies still. Less than a step of falling, so nothing hangs in the air. */
const REST = 0.045;

/** One small step. `push` is how the jar itself is being moved (units/s²), felt the other way by what is in it. */
function tick(bits: Bit[], push: { x: number; y: number }) {
  const live = bits.filter((b) => {
    if (b.wait <= 0) return true;
    b.wait -= STEP;
    return false;
  });
  const began = live.map((b) => ({ x: b.x, y: b.y }));
  for (const b of live) {
    const vx = (b.x - b.px) * 0.996;
    const vy = (b.y - b.py) * 0.996;
    b.px = b.x;
    b.py = b.y;
    b.x += vx - push.x * STEP * STEP;
    b.y += vy + (GRAVITY - push.y) * STEP * STEP;
  }
  for (let k = 0; k < 6; k++) {
    for (let i = 0; i < live.length; i++)
      for (let j = i + 1; j < live.length; j++) {
        const a = live[i]!;
        const b = live[j]!;
        const dx = b.x - a.x;
        const dy = b.y - a.y;
        const near = (a.r + b.r) * 0.94;
        const d2 = dx * dx + dy * dy;
        if (d2 >= near * near) continue;
        const d = Math.sqrt(d2) || 0.001;
        const over = (near - d) / 2 / d;
        a.x -= dx * over;
        a.y -= dy * over;
        b.x += dx * over;
        b.y += dy * over;
        // Paper on paper: they drag on each other, so the pile holds instead of flowing like water.
        const rub = 0.06;
        const sx = (b.x - b.px - (a.x - a.px)) * rub;
        const sy = (b.y - b.py - (a.y - a.py)) * rub;
        a.px -= sx;
        a.py -= sy;
        b.px += sx;
        b.py += sy;
      }
    live.forEach(keepIn);
  }
  live.forEach((b, i) => {
    // Next to no movement is none: a pile that is held up stops trembling.
    const was = began[i]!;
    if (Math.hypot(b.x - was.x, b.y - was.y) < REST) {
      b.x = b.px = was.x;
      b.y = b.py = was.y;
    }
    // It rolls the way it goes, and stops turning when it stops.
    const roll = (b.x - b.px) / STEP / b.r;
    b.spin += (roll - b.spin) * 0.12;
    b.a += b.spin * STEP;
  });
}

/** Moves everything on by `dt` seconds. True while anything is still moving. */
export function tumble(bits: Bit[], dt: number, push = { x: 0, y: 0 }): boolean {
  for (let left = Math.min(dt, 0.05); left > 0; left -= STEP) tick(bits, push);
  return bits.some((b) => b.wait > 0 || Math.hypot(b.x - b.px, b.y - b.py) / STEP > 5 || Math.abs(b.spin) > 0.25);
}

/** A shake: the ones on top fly highest. */
export function toss(bits: Bit[], rand: () => number, strength = 1): void {
  for (const b of bits) {
    if (b.wait > 0) continue;
    const top = 1 - Math.max(0, Math.min(1, (b.y - JAR.shoulder) / (JAR.floor - JAR.shoulder)));
    b.px = b.x - (rand() - 0.5) * 5.2 * strength;
    b.py = b.y + (2 + rand() * 1.4 + top * 1.6) * strength;
    b.spin += (rand() - 0.5) * 26 * strength;
  }
}
