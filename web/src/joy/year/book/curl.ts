// Turning a page the way paper does it under a finger: the page stays flat, the edge you hold is where your
// finger is, and the paper between folds over on a slant with a round roll at the fold, its back showing.
// Everything is worked out from one point (where the held edge is now) and drawn with transforms only.

export interface Pt {
  x: number;
  y: number;
}
/** The page: from the binding (x 0) to its free edge (x `w`), `h` tall. */
export interface Size {
  w: number;
  h: number;
}
export interface Fold {
  /** Away from the finger, across the fold; `t` runs along it. */
  n: Pt;
  t: Pt;
  /** The held point, once the binding has had its say. */
  at: Pt;
  /** How far from `at` the fold is, and how thick its roll. */
  a: number;
  r: number;
}

/** The roll of the paper at its roundest, px. */
export const ROLL = 17;

/**
 * Where the paper folds when the point `from` of its free edge is held at `to`. The binding does not let go:
 * a pull that would lift the page off it is brought back level until it would not.
 */
export function foldAt(from: Pt, to: Pt, { w, h }: Size): Fold {
  const x = Math.max(-w, Math.min(w, to.x));
  const make = (y: number) => {
    const dx = from.x - x;
    const dy = from.y - y;
    const d = Math.hypot(dx, dy);
    const n = d < 0.01 ? { x: 1, y: 0 } : { x: dx / d, y: dy / d };
    // How far the binding's two ends are along the fold's way, seen from the finger.
    const top = -x * n.x - y * n.y;
    const foot = -x * n.x + (h - y) * n.y;
    return { n, d, room: d / 2 - Math.max(top, foot), y };
  };
  let best = make(to.y);
  if (best.room < 0) {
    let level = 0;
    let pulled = 1;
    for (let i = 0; i < 18; i++) {
      const mid = (level + pulled) / 2;
      if (make(from.y + (to.y - from.y) * mid).room >= 0) level = mid;
      else pulled = mid;
    }
    best = make(from.y + (to.y - from.y) * level);
  }
  const { n, d, y } = best;
  const r = Math.max(0, Math.min(ROLL, d / Math.PI, (2 * best.room) / Math.PI));
  return { n, t: { x: -n.y, y: n.x }, at: { x, y }, a: (d - Math.PI * r) / 2, r };
}

/** A still copy of a page: no ids to clash, nothing to tap, nothing that moves. */
export function copyOf(page: HTMLElement): HTMLElement {
  const c = page.cloneNode(true) as HTMLElement;
  c.removeAttribute("id");
  c.querySelectorAll("[id]").forEach((el) => {
    // Drawings point at their own gradients by id; only the page's own names have to go.
    if (!(el instanceof SVGElement)) el.removeAttribute("id");
  });
  // Drawn in the same frame as the page it stands in for, not when the browser gets round to it.
  c.querySelectorAll("img").forEach((img) => {
    img.loading = "eager";
    img.decoding = "sync";
  });
  c.classList.add("bk-copy");
  c.style.width = `${page.offsetWidth}px`;
  c.style.height = `${page.offsetHeight}px`;
  return c;
}

const SLICES = 9;
/** The slices past this are slivers at the very edge: plain paper there cannot be told from print. */
const PRINTED = 6;
/** Longer than any page is across: a box this big has only the edge we want in sight. */
const FAR = 2600;

const div = (cls: string, ...kids: Node[]) => {
  const el = document.createElement("div");
  el.className = cls;
  el.append(...kids);
  return el;
};
const mx = (...m: number[]) => `matrix(${m.map((v) => v.toFixed(5)).join(",")})`;
const smooth = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2);
const landing = (t: number) => 1 - (1 - t) ** 3;

export interface CurlParts extends Size {
  /** Holds the open pages: its left edge is at the binding of the page that turns. */
  host: HTMLElement;
  /** The face of the page that turns. */
  front: HTMLElement;
  /** What is printed on its back, or nothing: then its face shows through, faint and the wrong way round. */
  back: HTMLElement | null;
}

/** One page in the air. */
export class Curl {
  private readonly size: CurlParts;
  private readonly root: HTMLElement;
  private readonly flat: { clip: HTMLElement; page: HTMLElement };
  private readonly roll: { clip: HTMLElement; page: HTMLElement }[] = [];
  private readonly face: { clip: HTMLElement; page: HTMLElement };
  private readonly curled: HTMLElement;
  private readonly under: HTMLElement;
  private readonly light: HTMLElement;
  private raf = 0;
  /** Where the held point of the edge is now, and where on the edge it is held. */
  at: Pt;
  from: Pt;
  readonly height: number;

  constructor(size: CurlParts, from: Pt, start: Pt = from) {
    this.size = size;
    const { w, h, front, back } = size;
    this.height = h;
    const paper = (inside: Node | null, cls: string) => {
      const p = div(`cu-page ${cls}`);
      p.style.width = `${w}px`;
      p.style.height = `${h}px`;
      if (inside) p.append(inside);
      return p;
    };
    const behind = () => {
      if (back) return div("cu-back", back.cloneNode(true));
      return div("cu-ghost", front.cloneNode(true));
    };
    this.face = { page: paper(front, "is-face"), clip: div("cu-clip") };
    this.face.clip.append(this.face.page);
    this.under = div("cu-under");
    this.flat = { page: paper(behind(), "is-back"), clip: div("cu-clip") };
    // On the paper itself, so the light stops where the page does.
    this.light = div("cu-light");
    this.flat.page.append(this.light);
    this.flat.clip.append(this.flat.page);
    for (let i = 0; i < SLICES; i++) {
      // The print goes on round the roll, without its drawings: they are heavy, and too thin here to see.
      const print = i < PRINTED ? behind() : null;
      print?.querySelectorAll(".sc-thing").forEach((el) => el.remove());
      const page = paper(print, "is-roll");
      const shade = div("cu-shade");
      shade.style.opacity = (0.02 + 0.26 * ((i + 0.5) / SLICES) ** 2.2).toFixed(3);
      const clip = div("cu-clip", page);
      page.append(shade);
      this.roll.push({ clip, page });
    }
    this.curled = div("cu-clip", this.flat.clip, ...this.roll.map((s) => s.clip));
    const beneath = div("cu-beneath", this.under);
    beneath.style.width = `${w}px`;
    beneath.style.height = `${h}px`;
    this.root = div("cu", beneath, this.face.clip, this.curled);
    this.root.setAttribute("aria-hidden", "true");
    this.root.inert = true;
    for (const c of this.root.querySelectorAll<HTMLElement>(".cu-clip")) c.style.width = c.style.height = `${FAR}px`;
    this.from = from;
    this.at = start;
    this.hold(start);
    size.host.append(this.root);
  }

  /** Puts the held point of the edge at `to` and folds the paper to suit. */
  hold(to: Pt): void {
    this.at = to;
    const { n, t, at, a, r } = foldAt(this.from, to, this.size);
    const half = FAR / 2;
    // A clip's right side (or left) lies on a line across the fold's way, `p` from the finger.
    const box = (p: number) => mx(n.x, n.y, t.x, t.y, at.x + n.x * p - t.x * half, at.y + n.y * p - t.y * half);
    // The page inside a clip that starts at `p0`, with its distance across the fold sent through k·p + b.
    const inside = (p0: number, k: number, b: number) =>
      mx(k * n.x, t.x, k * n.y, t.y, -k * (at.x * n.x + at.y * n.y) + b - p0, -(at.x * t.x + at.y * t.y) + half);

    this.face.clip.style.transform = box(a - FAR);
    this.face.page.style.transform = inside(a - FAR, 1, 0);
    // Everything curled is cut off where the roll is widest; the parts inside are set against that box.
    const p0 = a + r - FAR;
    this.curled.style.transform = box(p0);
    this.flat.clip.style.transform = `translateX(${(-r).toFixed(3)}px)`;
    this.flat.page.style.transform = inside(a - FAR, -1, 2 * a + Math.PI * r);
    let x = 0;
    let d = Math.PI * r;
    const lit = a + d;
    this.light.style.transform = mx(n.x, n.y, t.x, t.y, at.x + n.x * lit - t.x * half, at.y + n.y * lit - t.y * half);
    this.roll.forEach((s, i) => {
      // Evenly round the roll, from lying on top to standing at its edge.
      const turn = ((i + 1) / SLICES) * (Math.PI / 2);
      const x1 = r * Math.sin(turn);
      const d1 = r * (Math.PI - turn);
      const k = r > 0.01 ? (x1 - x) / (d1 - d) : -1;
      s.clip.style.transform = `translateX(${(FAR - r + x).toFixed(3)}px)`;
      s.page.style.transform = inside(a + x, k, a + x - k * (a + d));
      x = x1;
      d = d1;
    });
    this.under.style.transform = `${box(a + r * 0.5)} translateY(${half - 1300}px)`;
    this.under.style.opacity = Math.min(1, r / 7).toFixed(2);
    this.root.style.setProperty("--deep", Math.min(1, r / 9).toFixed(2));
  }

  /** Carries the held point on to `to`. Resolves when it is there, even when the page is not being drawn. */
  carry(to: Pt, ms: number, how: "turn" | "land" = "land", lift = 0): Promise<void> {
    const from = this.at;
    const began = performance.now();
    return new Promise((done) => {
      const end = () => {
        cancelAnimationFrame(this.raf);
        clearTimeout(late);
        this.hold(to);
        done();
      };
      const late = setTimeout(end, ms + 500);
      const step = (now: number) => {
        const k = Math.max(0, Math.min(1, (now - began) / ms));
        if (k >= 1) return end();
        const e = how === "turn" ? smooth(k) : landing(k);
        this.hold({ x: from.x + (to.x - from.x) * e, y: from.y + (to.y - from.y) * e - lift * Math.sin(Math.PI * e) });
        this.raf = requestAnimationFrame(step);
      };
      this.raf = requestAnimationFrame(step);
    });
  }

  clear(): void {
    cancelAnimationFrame(this.raf);
    this.root.remove();
  }
}
