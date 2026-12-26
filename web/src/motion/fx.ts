// Paper, hearts and sparks thrown over the page: one canvas, made when something bursts and removed
// when the last piece has fallen, so an idle page costs nothing.

export type Bit = "paper" | "heart" | "spark" | "shard";

export interface Burst {
  x: number;
  y: number;
  n: number;
  colors: string[];
  kinds?: Bit[];
  /** Launch speed, px/s. */
  power?: number;
  /** Direction in degrees (-90 is up) and how wide the fan is. */
  angle?: number;
  spread?: number;
  /** Size in px. */
  size?: number;
  gravity?: number;
  /** Seconds each piece lives. */
  life?: number;
  /** Start anywhere along this width around x (rain). */
  wide?: number;
  /** Seconds over which they start. */
  over?: number;
  /** Where the canvas goes: a dialog in the top layer covers anything on the page. */
  host?: HTMLElement;
}

interface P {
  kind: Bit;
  x: number;
  y: number;
  vx: number;
  vy: number;
  r: number;
  vr: number;
  flip: number;
  vf: number;
  size: number;
  color: string;
  g: number;
  t: number;
  life: number;
}

const MOST = 420;
let canvas: HTMLCanvasElement | null = null;
let ctx: CanvasRenderingContext2D | null = null;
let bits: P[] = [];
let raf = 0;
let last = 0;

const HEART = "M0 5.6C-4.2 2.6-6.6.2-6.5-2.5-6.4-4.6-4.9-6-3.2-6-1.8-6-.7-5.2 0-4.1.7-5.2 1.8-6 3.2-6 4.9-6 6.4-4.6 6.5-2.5 6.6.2 4.2 2.6 0 5.6z";
let heart: Path2D | null = null;

const between = (a: number, b: number) => a + Math.random() * (b - a);

function fit() {
  if (!canvas || !ctx) return;
  const d = Math.min(2, window.devicePixelRatio || 1);
  canvas.width = innerWidth * d;
  canvas.height = innerHeight * d;
  ctx.setTransform(d, 0, 0, d, 0, 0);
}

function close() {
  cancelAnimationFrame(raf);
  raf = 0;
  bits = [];
  canvas?.remove();
  canvas = ctx = null;
  removeEventListener("resize", fit);
}

function draw(p: P, c: CanvasRenderingContext2D) {
  const left = 1 - p.t / p.life;
  c.save();
  c.globalAlpha = Math.min(1, left * 4);
  c.translate(p.x, p.y);
  c.fillStyle = p.color;
  if (p.kind === "spark") {
    c.rotate(Math.atan2(p.vy, p.vx));
    const len = p.size * (0.6 + left * 2);
    c.fillRect(-len, -p.size * 0.12, len, Math.max(1, p.size * 0.24));
  } else if (p.kind === "heart") {
    c.rotate(p.r * 0.35);
    c.scale((p.size / 12) * (0.75 + 0.25 * Math.cos(p.flip)), p.size / 12);
    heart ??= new Path2D(HEART);
    c.fill(heart);
  } else {
    c.rotate(p.r);
    // Turning over in the air: thin edge-on, a shade darker on its back.
    const face = Math.cos(p.flip);
    c.scale(1, Math.max(0.08, Math.abs(face)));
    const w = p.size;
    const h = p.kind === "paper" ? p.size * 0.52 : p.size * 0.8;
    if (p.kind === "paper") c.fillRect(-w / 2, -h / 2, w, h);
    else {
      c.beginPath();
      c.moveTo(-w / 2, h / 3);
      c.lineTo(w / 5, -h / 2);
      c.lineTo(w / 2, h / 2);
      c.closePath();
      c.fill();
    }
    if (face < 0) {
      c.fillStyle = "rgba(0,0,0,.18)";
      c.fillRect(-w / 2, -h / 2, w, h);
    }
  }
  c.restore();
}

function frame(now: number) {
  const dt = Math.min(0.04, (now - last) / 1000);
  last = now;
  if (!ctx) return;
  ctx.clearRect(0, 0, innerWidth, innerHeight);
  bits = bits.filter((p) => {
    p.t += dt;
    if (p.t < 0) return true;
    const paper = p.kind === "paper";
    const drag = Math.exp(-(paper ? 1.9 : 0.9) * dt);
    p.vx = p.vx * drag + (paper ? Math.sin(p.flip) * 26 * dt : 0);
    p.vy = p.vy * drag + p.g * dt;
    p.x += p.vx * dt;
    p.y += p.vy * dt;
    p.r += p.vr * dt;
    p.flip += p.vf * dt;
    if (p.t >= p.life || p.y > innerHeight + 40) return false;
    draw(p, ctx!);
    return true;
  });
  if (bits.length === 0) return close();
  raf = requestAnimationFrame(frame);
}

export function burst(o: Burst): void {
  if (typeof document === "undefined" || o.n <= 0 || o.colors.length === 0) return;
  const host = o.host ?? document.body;
  if (!canvas) {
    canvas = document.createElement("canvas");
    canvas.setAttribute("aria-hidden", "true");
    canvas.dataset.fx = "";
    Object.assign(canvas.style, { position: "fixed", inset: "0", width: "100%", height: "100%", pointerEvents: "none", zIndex: "95" });
    ctx = canvas.getContext?.("2d") ?? null;
    if (!ctx) return void (canvas = null);
    addEventListener("resize", fit);
    fit();
  }
  if (canvas.parentElement !== host) host.appendChild(canvas);
  const { power = 620, angle = -90, spread = 70, size = 12, gravity = 900, life = 1.8, kinds = ["paper"], wide = 0, over = 0 } = o;
  for (let i = 0; i < o.n && bits.length < MOST; i++) {
    const a = ((angle + between(-spread, spread)) * Math.PI) / 180;
    const v = power * between(0.35, 1);
    bits.push({
      kind: kinds[i % kinds.length]!,
      x: o.x + between(-wide, wide),
      y: o.y,
      vx: Math.cos(a) * v,
      vy: Math.sin(a) * v,
      r: between(0, 6.3),
      vr: between(-7, 7),
      flip: between(0, 6.3),
      vf: between(5, 14),
      size: size * between(0.6, 1.25),
      color: o.colors[Math.floor(Math.random() * o.colors.length)]!,
      g: gravity * between(0.8, 1.15),
      t: -Math.random() * over,
      life: life * between(0.7, 1.2),
    });
  }
  if (!raf) {
    last = performance.now();
    raf = requestAnimationFrame(frame);
  }
}

/** The jar's own papers, bright enough to throw in either theme. */
export const PAPERS = ["#FFD479", "#C3B1F5", "#FFA98F", "#9ADBA6", "#93C5FD", "#FDA4AF"];
