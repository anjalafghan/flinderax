// Joy's springs. Each element gets one Spring (below) holding its pose,
// and we paint it with the individual transform properties (translate / rotate / scale) so it stacks
// on top of the page's own CSS transforms instead of fighting them.
// Unlike Joy this touches no globals: reduced motion is checked per call and the springs jump to rest.
const QUERY = "(prefers-reduced-motion: reduce)";
export const reduced = (): boolean =>
  typeof matchMedia === "function" && matchMedia(QUERY).matches;

export interface Pose {
  x: number;
  y: number;
  r: number;
  ry: number;
  s: number;
  o: number;
}
export const REST: Pose = { x: 0, y: 0, r: 0, ry: 0, s: 1, o: 1 };
type El = HTMLElement | SVGElement;
type Key = keyof Pose;
const KEYS: Key[] = ["x", "y", "r", "ry", "s", "o"];

/** A damped spring: mass 1, `tension` pulls toward the target, `friction` slows it. */
export interface SpringConfig {
  tension: number;
  friction: number;
}

/**
 * One element's pose and the springs moving it. A few lines of physics in place of a library:
 * each frame steps every moving value in 1 ms slices, and the promise from `start` settles when
 * all of them are at rest (or when the spring is stopped or restarted).
 */
export class Spring {
  private v: Pose = { ...REST };
  private vel: Record<Key, number> = { x: 0, y: 0, r: 0, ry: 0, s: 0, o: 0 };
  private goal: Partial<Pose> = {};
  private cfg: SpringConfig = { tension: 220, friction: 20 };
  private raf = 0;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private done: (() => void) | undefined;
  private onChange: (() => void) | undefined;

  get(): Pose {
    return { ...this.v };
  }

  set(p: Partial<Pose>) {
    for (const k of KEYS) {
      const n = p[k];
      if (n !== undefined) {
        this.v[k] = n;
        this.vel[k] = 0;
      }
    }
  }

  stop() {
    if (this.raf) cancelAnimationFrame(this.raf);
    if (this.timer) clearTimeout(this.timer);
    this.raf = 0;
    this.timer = undefined;
    this.goal = {};
    const d = this.done;
    this.done = undefined;
    d?.();
  }

  start(p: Partial<Pose>, config: SpringConfig, delay = 0, onChange?: () => void): Promise<void> {
    this.stop();
    return new Promise((resolve) => {
      this.done = resolve;
      const go = () => {
        this.timer = undefined;
        this.goal = { ...p };
        this.cfg = config;
        this.onChange = onChange;
        let last = performance.now();
        const frame = (now: number) => {
          // Cap the step so a background tab coming back doesn't fling the slip.
          const ms = Math.min(64, Math.max(1, now - last));
          last = now;
          if (this.step(ms)) {
            this.raf = 0;
            this.onChange?.();
            const d = this.done;
            this.done = undefined;
            d?.();
            return;
          }
          this.onChange?.();
          this.raf = requestAnimationFrame(frame);
        };
        this.raf = requestAnimationFrame(frame);
      };
      if (delay > 0) this.timer = setTimeout(go, delay);
      else go();
    });
  }

  /** Advance by `ms`; true when every value has settled on its target. */
  private step(ms: number): boolean {
    const { tension, friction } = this.cfg;
    let resting = true;
    for (const k of KEYS) {
      const target = this.goal[k];
      if (target === undefined) continue;
      let x = this.v[k];
      let vel = this.vel[k];
      for (let i = 0; i < ms; i++) {
        const a = -tension * (x - target) - friction * vel;
        vel += (a * 1) / 1000;
        x += (vel * 1) / 1000;
      }
      const precision = k === "s" || k === "o" ? 0.0005 : 0.01;
      if (Math.abs(vel) < precision * 10 && Math.abs(x - target) < precision) {
        x = target;
        vel = 0;
      } else resting = false;
      this.v[k] = x;
      this.vel[k] = vel;
    }
    return resting;
  }
}
const ctrls = new WeakMap<El, Spring>();

export const springs = {
  snap: { tension: 380, friction: 18 } as SpringConfig, // back where it was, with a little wobble
  soft: { tension: 220, friction: 20 } as SpringConfig, // things arriving
  quick: { tension: 420, friction: 32 } as SpringConfig, // things leaving, no overshoot
  press: { tension: 650, friction: 30 } as SpringConfig,
  boing: { tension: 520, friction: 11 } as SpringConfig,
};

export function paint(el: El, p: Pose) {
  const st = el.style;
  // The swipe hint stamps read the slip's offset from this (motion.css maps it to their opacity).
  st.setProperty("--swipe-x", `${p.x}`);
  const near = (a: number, b: number, e = 0.05) => Math.abs(a - b) < e;
  if (near(p.x, 0) && near(p.y, 0)) st.removeProperty("translate");
  else st.translate = `${p.x}px ${p.y}px`;
  if (!near(p.ry, 0, 0.01)) st.rotate = `y ${p.ry}deg`;
  else if (!near(p.r, 0, 0.01)) st.rotate = `${p.r}deg`;
  else st.removeProperty("rotate");
  if (near(p.s, 1, 0.001)) st.removeProperty("scale");
  else st.scale = `${p.s}`;
  if (p.o > 0.999) st.removeProperty("opacity");
  else st.opacity = `${Math.max(0, p.o)}`;
}

export function pose(el: El): Spring {
  let c = ctrls.get(el);
  if (!c) {
    c = new Spring();
    ctrls.set(el, c);
  }
  return c;
}

/** Jump there now (dragging, setting up an entrance). */
export function set(el: El, p: Partial<Pose>) {
  const c = pose(el);
  c.stop();
  c.set(p);
  paint(el, c.get());
}

type Go = Partial<Pose> & { config?: SpringConfig; delay?: number };
/** Spring there; resolves at rest. Under reduced motion it jumps there instead. */
export function to(el: El, p: Go): Promise<unknown> {
  const c = pose(el);
  const { config = springs.soft, delay, ...vals } = p;
  if (reduced()) {
    c.stop();
    c.set(vals);
    paint(el, c.get());
    return Promise.resolve();
  }
  return c
    .start(vals, config, delay, () => paint(el, c.get()))
    .then(() => paint(el, c.get()));
}

/** Stop a spring where it is and put the element at `end` (a tap that skips the show). */
export function finish(el: El, end: Partial<Pose> = {}) {
  set(el, { ...REST, ...end });
}

export const clamp = (v: number, lo: number, hi: number) =>
  Math.min(hi, Math.max(lo, v));
export const buzz = (ms: number | number[]) => {
  try {
    navigator.vibrate?.(ms);
  } catch {
    /* no buzz */
  }
};
