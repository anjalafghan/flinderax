// The folded papers in the jar, drawn once each and stamped on the canvas after that: a lucky star, a heart or
// a note folded small, in the colour of the kind of date it was.
import { seedOf, steps } from "../book/scrap";
import { JAR, type Bit } from "./tumble";

export type Shape = "star" | "heart" | "note";
export interface Paper {
  shape: Shape;
  /** Its paper, lit side; the folds are worked out from it. */
  hue: [number, number, number];
}

/** HSL. Three papers a kind, so a year of dinners is not all one pink. */
const HUES: Record<string, [number, number, number][]> = {
  local: [[354, 92, 80], [14, 92, 78], [338, 78, 82]],
  home: [[44, 92, 74], [36, 90, 78], [50, 84, 80]],
  apart: [[268, 66, 82], [246, 62, 82], [288, 54, 82]],
  day_trip: [[100, 44, 74], [140, 38, 74], [80, 48, 74]],
  travel: [[204, 74, 78], [188, 56, 74], [220, 72, 82]],
};

/** What a date is folded into: the same every time you look. */
export function paperFor(name: string, kind: string): Paper {
  const seed = seedOf(name);
  const next = steps(seed);
  const roll = next();
  const hues = HUES[kind] ?? HUES.local!;
  return { shape: roll < 0.5 ? "star" : roll < 0.8 ? "heart" : "note", hue: hues[seed % hues.length]! };
}

const hsl = ([h, s, l]: Paper["hue"], light: number) => `hsl(${h} ${s}% ${Math.max(0, Math.min(97, l + light))}%)`;

function star(g: CanvasRenderingContext2D, r: number, hue: Paper["hue"]) {
  const at = (i: number, k: number): [number, number] => {
    const a = (i / 10) * 2 * Math.PI - Math.PI / 2;
    return [Math.cos(a) * r * k, Math.sin(a) * r * k];
  };
  const edge = (i: number) => at(i, i % 2 ? 0.66 : 1.08);
  // Puffed up like the real ones: soft points, and a fold down the middle of every arm.
  g.lineJoin = "round";
  g.lineWidth = r * 0.22;
  for (let i = 0; i < 10; i++) {
    const [x0, y0] = edge(i);
    const [x1, y1] = edge(i + 1);
    // Lit from the upper left: each face by the way it leans, and the two sides of an arm unlike.
    const mid = ((i + 0.5) / 10) * 2 * Math.PI - Math.PI / 2;
    const lit = Math.cos(mid + Math.PI * 0.75) * 9 + (i % 2 ? -5 : 4);
    g.fillStyle = g.strokeStyle = hsl(hue, lit);
    g.beginPath();
    g.moveTo(0, 0);
    g.lineTo(x0 * 0.88, y0 * 0.88);
    g.lineTo(x1 * 0.88, y1 * 0.88);
    g.closePath();
    g.fill();
    g.beginPath();
    g.moveTo(x0 * 0.88, y0 * 0.88);
    g.lineTo(x1 * 0.88, y1 * 0.88);
    g.stroke();
  }
  g.lineWidth = Math.max(0.5, r * 0.035);
  g.strokeStyle = hsl(hue, -22);
  g.globalAlpha = 0.4;
  g.beginPath();
  for (let i = 1; i < 10; i += 2) {
    const [x, y] = edge(i);
    g.moveTo(0, 0);
    g.lineTo(x * 0.98, y * 0.98);
  }
  g.stroke();
  g.globalAlpha = 1;
}

function heart(g: CanvasRenderingContext2D, r: number, hue: Paper["hue"]) {
  const half = (m: 1 | -1) => {
    g.beginPath();
    g.moveTo(0, r * 1.02);
    g.bezierCurveTo(m * r * 0.5, r * 0.6, m * r * 1.12, r * 0.15, m * r * 1.05, -r * 0.32);
    g.bezierCurveTo(m * r * 0.98, -r * 0.92, m * r * 0.2, -r * 1.02, 0, -r * 0.42);
    g.closePath();
    g.fill();
  };
  g.fillStyle = hsl(hue, 3);
  half(-1);
  g.fillStyle = hsl(hue, -9);
  half(1);
  // the two corners turned in
  g.fillStyle = hsl(hue, 8);
  g.beginPath();
  g.moveTo(0, -r * 0.42);
  g.lineTo(-r * 0.62, -r * 0.05);
  g.lineTo(0, r * 0.34);
  g.closePath();
  g.fill();
  g.fillStyle = hsl(hue, -3);
  g.beginPath();
  g.moveTo(0, -r * 0.42);
  g.lineTo(r * 0.62, -r * 0.05);
  g.lineTo(0, r * 0.34);
  g.closePath();
  g.fill();
}

function note(g: CanvasRenderingContext2D, r: number, hue: Paper["hue"]) {
  const w = r * 1.12;
  const h = r * 0.72;
  g.fillStyle = hsl(hue, 2);
  g.beginPath();
  g.roundRect(-w, -h, 2 * w, 2 * h, r * 0.08);
  g.fill();
  g.fillStyle = hsl(hue, -10);
  g.beginPath();
  g.moveTo(-w, h);
  g.lineTo(0, -h * 0.05);
  g.lineTo(w, h);
  g.closePath();
  g.fill();
  g.fillStyle = hsl(hue, 9);
  g.beginPath();
  g.moveTo(-w, -h);
  g.lineTo(0, h * 0.3);
  g.lineTo(w, -h);
  g.closePath();
  g.fill();
  // a dot of wax to hold it shut
  g.fillStyle = "hsl(6 62% 42%)";
  g.beginPath();
  g.arc(0, h * 0.24, r * 0.2, 0, 7);
  g.fill();
}

const DRAW = { star, heart, note };
const PAD = 1.5;
const stamps = new Map<string, HTMLCanvasElement>();

/** The paper as a picture at this size, its shadow with it. */
function stampOf(p: Paper, px: number): HTMLCanvasElement {
  const size = Math.ceil(px);
  const key = `${p.shape} ${p.hue.join()} ${size}`;
  let c = stamps.get(key);
  if (!c) {
    c = document.createElement("canvas");
    c.width = c.height = Math.ceil(size * PAD * 2);
    const g = c.getContext("2d");
    if (g) {
      g.translate(c.width / 2, c.height / 2);
      g.save();
      g.shadowColor = "rgba(50, 20, 10, .5)";
      g.shadowBlur = size * 0.55;
      g.shadowOffsetY = size * 0.12;
      g.fillStyle = hsl(p.hue, -20);
      g.beginPath();
      g.arc(0, 0, size * 0.5, 0, 7);
      g.fill();
      g.restore();
      DRAW[p.shape](g, size, p.hue);
    }
    stamps.set(key, c);
  }
  return c;
}

/** Draws them all, `scale` canvas pixels to a unit. What is still waiting is not there yet. */
export function draw(g: CanvasRenderingContext2D, bits: Bit[], papers: Paper[], scale: number): void {
  g.setTransform(1, 0, 0, 1, 0, 0);
  g.clearRect(0, 0, g.canvas.width, g.canvas.height);
  bits.forEach((b, i) => {
    if (b.wait > 0) return;
    const s = stampOf(papers[i]!, b.r * scale);
    g.setTransform(Math.cos(b.a), Math.sin(b.a), -Math.sin(b.a), Math.cos(b.a), b.x * scale, b.y * scale);
    g.drawImage(s, -s.width / 2, -s.height / 2);
  });
  // Deeper in the pile is darker, and the lights in the jar warm the top of it.
  g.setTransform(scale, 0, 0, scale, 0, 0);
  g.globalCompositeOperation = "source-atop";
  const shade = g.createLinearGradient(0, JAR.shoulder, 0, JAR.floor);
  shade.addColorStop(0, "rgba(255, 220, 150, .14)");
  shade.addColorStop(0.6, "rgba(255, 200, 130, 0)");
  shade.addColorStop(1, "rgba(60, 20, 30, .34)");
  g.fillStyle = shade;
  g.fillRect(0, 0, 260, 320);
  g.globalCompositeOperation = "source-over";
}
