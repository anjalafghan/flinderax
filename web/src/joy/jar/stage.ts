// The draw's theatre: the room dims, light comes out of the open jar, papers fly. Everything here is
// decoration laid over the page (inert, hidden from screen readers) and is gone when the show ends.
import { burst, PAPERS } from "@/motion/fx";

const root = () => document.documentElement;

export interface Stage {
  /** Light out of the mouth, at viewport (x, y). */
  beam: (x: number, y: number) => void;
  off: () => void;
}

/** Dims everything but the jar and the slip. */
export function openStage(host: HTMLElement): Stage {
  const dim = document.createElement("div");
  dim.className = "show-dim";
  host.appendChild(dim);
  root().dataset.show = "draw";
  let beam: HTMLElement | null = null;
  let gone = false;
  return {
    beam(x, y) {
      if (gone) return;
      beam?.remove();
      beam = document.createElement("div");
      beam.className = "show-beam";
      Object.assign(beam.style, { left: `${x}px`, top: `${y}px` });
      host.appendChild(beam);
    },
    off() {
      if (gone) return;
      gone = true;
      delete root().dataset.show;
      for (const el of [dim, beam]) {
        if (!el) continue;
        el.classList.add("is-off");
        setTimeout(() => el.remove(), 460);
      }
    },
  };
}

/** The jar gives up a slip: papers and sparks out of its mouth. */
export function erupt(x: number, y: number, big: boolean): void {
  burst({ x, y, n: big ? 64 : 26, colors: PAPERS, power: big ? 860 : 600, spread: 34, size: 13, life: 2 });
  burst({ x, y, n: big ? 26 : 10, colors: ["#FFF1C9", "#FFD479"], kinds: ["spark"], power: 900, spread: 26, size: 9, gravity: 500, life: 0.8 });
}

/** It's a date: a ring of ink, then hearts and paper from both sides and a slow fall from above. */
export function celebrate(host: HTMLElement, x: number, y: number): void {
  const ring = document.createElement("div");
  ring.className = "show-ring";
  Object.assign(ring.style, { left: `${x}px`, top: `${y}px` });
  host.appendChild(ring);
  setTimeout(() => ring.remove(), 800);
  const blush = ["#FDA4AF", "#FF6B81", "#FFD1D8"];
  burst({ x, y, n: 34, colors: blush, kinds: ["heart"], power: 640, spread: 180, size: 17, gravity: 620, life: 1.7 });
  burst({ x: 0, y: innerHeight * 0.72, n: 55, colors: PAPERS, power: 1050, angle: -58, spread: 22, size: 13, life: 2.4 });
  burst({ x: innerWidth, y: innerHeight * 0.72, n: 55, colors: PAPERS, power: 1050, angle: -122, spread: 22, size: 13, life: 2.4 });
  burst({ x: innerWidth / 2, y: -20, n: 70, colors: [...PAPERS, ...blush], kinds: ["paper", "paper", "heart"], power: 90, angle: 90, spread: 50, size: 13, gravity: 240, life: 4, wide: innerWidth / 2, over: 1.6 });
}
