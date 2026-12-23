// A 3D keepsake (tools/keepsakes3d): modelled and lit on the Mac, shown here as finished pictures. A page
// loads one still. The frames come when it is first played, and are drawn only while something moves:
// at rest it costs the phone nothing, however real it looks.
import { useCallback, useEffect, useRef, useState, type CSSProperties } from "react";
import type { Made, SceneDef } from "./scene-types";
import { Pack, thrifty } from "./pack";

const MOMENT_FPS = 15;
const TURN_FPS = 14;
const SLOW_MS = 1800;
/** A finger this far sideways is turning it, not touching it. */
const DRAG_PX = 6;
/** This much of its own width is half a turn. */
const HALF_TURN = 0.8;
const HINT = "joy.keepsake.turned";
const knowsHow = () => {
  try {
    return localStorage.getItem(HINT) === "1";
  } catch {
    return true;
  }
};

/** Draws a keepsake's frames: `at` counts through the moment (0 … moment-1), `turn` round it (any number). */
class Player {
  private pack: Pack | null = null;
  private raf = 0;
  private want = -1;
  private drawn = -1;
  private run = 0;
  at = 0;
  turn = 0;
  private made: Made;
  private canvas: HTMLCanvasElement;
  private onDraw: (on: boolean) => void;

  constructor(made: Made, canvas: HTMLCanvasElement, onDraw: (on: boolean) => void) {
    this.made = made;
    this.canvas = canvas;
    this.onDraw = onDraw;
  }

  private frames() {
    if (this.pack?.failed) {
      this.pack.drop();
      this.pack = null;
    }
    return (this.pack ??= new Pack(this.made.pack));
  }

  /** Puts the frame for where it is now on the canvas (the nearest one that has arrived). */
  private show() {
    const { moment, turn } = this.made;
    const p = this.pack;
    if (!p) return;
    const settled = this.at >= moment - 1;
    const f = settled ? p.nearest(moment + (((Math.round(this.turn) % turn) + turn) % turn), moment, moment + turn, true) : null;
    const frame = f ?? p.nearest(Math.round(this.at), 0, moment);
    if (frame === null || frame === this.want) return;
    this.want = frame;
    void p.picture(frame).then((pic) => {
      // A newer frame may have been asked for while this one was unpacked.
      if (!pic || this.want !== frame || this.drawn === frame) return;
      const c = this.canvas;
      if (c.width !== pic.width || c.height !== pic.height) [c.width, c.height] = [pic.width, pic.height];
      const g = c.getContext("2d");
      if (!g) return;
      g.clearRect(0, 0, c.width, c.height);
      try {
        g.drawImage(pic, 0, 0);
      } catch {
        return; // let go of while it waited
      }
      this.drawn = frame;
      this.onDraw(true);
    });
  }

  /** Calls `step` with the seconds since the last picture until it answers false. */
  private loop(step: (dt: number) => boolean): Promise<void> {
    cancelAnimationFrame(this.raf);
    const run = ++this.run;
    return new Promise((done) => {
      let last = performance.now();
      const tick = (now: number) => {
        if (run !== this.run) return done();
        const dt = Math.min(0.1, (now - last) / 1000);
        last = now;
        const more = step(dt);
        this.show();
        if (more) this.raf = requestAnimationFrame(tick);
        else done();
      };
      this.raf = requestAnimationFrame(tick);
    });
  }

  /** Its moment; then, on show, one slow turn. False when the frames could not be had. */
  async play(round: boolean): Promise<boolean> {
    const run = ++this.run;
    const p = this.frames();
    // Half its moment is plenty to start on; on a slow line, a few frames spread through it will do.
    await Promise.race([p.ready(Math.ceil(this.made.moment / 2)), new Promise((r) => setTimeout(r, SLOW_MS)).then(() => p.ready(4))]);
    if (run !== this.run) return true;
    if (!p.got) return false;
    const end = this.made.moment - 1;
    await this.loop((dt) => (this.at = Math.min(end, this.at + dt * MOMENT_FPS)) < end);
    if (round && this.run === run + 1) await this.round();
    return true;
  }

  private async round() {
    const { moment, turn } = this.made;
    const run = this.run;
    await this.pack?.ready(moment + turn / 2);
    if (run !== this.run) return;
    const from = this.turn;
    await this.loop((dt) => {
      this.turn = Math.min(from + turn, this.turn + dt * TURN_FPS);
      return this.turn < from + turn;
    });
  }

  /** Back to the front by the short way, then its moment backwards. */
  async rewind() {
    const n = this.made.turn;
    const home = Math.round(this.turn / n) * n;
    await this.loop((dt) => {
      const step = dt * TURN_FPS * 2.2;
      this.turn = Math.abs(home - this.turn) <= step ? home : this.turn + Math.sign(home - this.turn) * step;
      if (this.turn !== home) return true;
      this.turn = 0;
      this.at = Math.max(0, this.at - dt * MOMENT_FPS * 1.5);
      return this.at > 0;
    });
    if (this.at === 0) {
      this.want = this.drawn = -1;
      this.onDraw(false);
    }
  }

  hold() {
    this.run += 1;
    cancelAnimationFrame(this.raf);
  }

  turnTo(turn: number) {
    this.at = this.made.moment - 1;
    this.turn = turn;
    this.show();
  }

  /** Let go of while moving: it runs on and slows down. */
  fling(speed: number) {
    let v = Math.max(-90, Math.min(90, speed));
    void this.loop((dt) => {
      this.turn += v * dt;
      v *= Math.exp(-3.2 * dt);
      return Math.abs(v) > 2;
    });
  }

  drop() {
    this.hold();
    this.pack?.drop();
    this.pack = null;
  }
}

const shape = (s: SceneDef) => ({ "--ar": `${s.vb[2]} / ${s.vb[3]}`, "--arn": s.vb[2] / s.vb[3] }) as CSSProperties;

/** The picture and its player. `play` starts its moment and `round` adds the turn; leaving the screen stops it. */
function useMade(made: Made, play: boolean, round: boolean) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const player = useRef<Player | null>(null);
  const [live, setLive] = useState(false);
  const [busy, setBusy] = useState(false);
  const make = useCallback(() => {
    if (!player.current && canvas.current) player.current = new Player(made, canvas.current, setLive);
    return player.current;
  }, [made]);
  useEffect(
    () => () => {
      player.current?.drop();
      player.current = null;
      setLive(false);
    },
    [made],
  );
  useEffect(() => {
    if (!play) return void player.current?.rewind();
    const p = make();
    if (!p) return;
    let on = true;
    const slow = setTimeout(() => on && p.at === 0 && setBusy(true), 350);
    void p.play(round).finally(() => {
      clearTimeout(slow);
      if (on) setBusy(false);
    });
    // Frames started: nothing to wait for any more.
    const seen = setInterval(() => p.at > 0 && (setBusy(false), clearInterval(seen)), 200);
    return () => {
      on = false;
      clearTimeout(slow);
      clearInterval(seen);
      setBusy(false);
    };
  }, [play, round, make]);
  // Out of sight, it stops, and what it unpacked goes.
  useEffect(() => {
    const el = canvas.current;
    if (!el || typeof IntersectionObserver !== "function") return;
    const io = new IntersectionObserver((all) => !all[all.length - 1]!.isIntersecting && player.current?.hold());
    io.observe(el);
    return () => io.disconnect();
  }, []);
  return { canvas, player, live, busy, make };
}

function Picture({ made, canvas, live, busy, eager }: { made: Made; canvas: React.RefObject<HTMLCanvasElement | null>; live: boolean; busy: boolean; eager?: boolean }) {
  return (
    <span className={`ksm${live ? " is-live" : ""}${busy ? " is-busy" : ""}`}>
      <img src={made.still} alt="" width={made.width} height={made.height} loading={eager ? "eager" : "lazy"} decoding="async" draggable={false} />
      <canvas ref={canvas} width={1} height={1} aria-hidden="true" />
    </span>
  );
}

/** Just the object. `open` plays its moment, `turning` turns it round afterwards. */
export function MadeArt({ scene, open = false, eager = false, turning = false, className = "" }: { scene: SceneDef; open?: boolean; eager?: boolean; turning?: boolean; className?: string }) {
  const made = scene.made!;
  const { canvas, live, busy } = useMade(made, open && !thrifty(), turning);
  return (
    <span className={`ksc ksc-made ${className}`} style={shape(scene)} aria-hidden="true">
      <Picture made={made} canvas={canvas} live={live} busy={busy} eager={eager} />
    </span>
  );
}

/** The object in your hands: touch it to play its moment, then turn it round with a finger or the arrow keys. */
export function MadeButton({ scene, what, className = "", arrive = false, playing = false, swipes = false, onArrived }: { scene: SceneDef; what: string; className?: string; arrive?: boolean; playing?: boolean; /** It hangs in something you swipe sideways: a finger moves that, not the keepsake. */ swipes?: boolean; onArrived?: () => void }) {
  const made = scene.made!;
  const [open, setOpen] = useState(false);
  const [fresh, setFresh] = useState(arrive);
  const [hint, setHint] = useState(() => !knowsHow());
  const cue = playing && !thrifty();
  const [cued, setCued] = useState(false);
  if (cue !== cued) {
    setCued(cue);
    setOpen(cue);
  }
  const { canvas, player, live, busy } = useMade(made, open, cue);
  const btn = useRef<HTMLButtonElement>(null);
  const arrived = useRef(onArrived);
  useEffect(() => {
    arrived.current = onArrived;
  }, [onArrived]);
  // New: it plays once by itself when it is well in view.
  useEffect(() => {
    const el = btn.current;
    if (!fresh || !el || typeof IntersectionObserver !== "function") return;
    const io = new IntersectionObserver(
      (all) => {
        if (!all.some((s) => s.intersectionRatio > 0.6)) return;
        io.disconnect();
        arrived.current?.();
        if (!thrifty()) setOpen(true);
      },
      { threshold: 0.65 },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [fresh]);

  const drag = useRef<{ x: number; from: number; last: number; t: number; v: number; moved: boolean } | null>(null);
  const turned = useRef(false);
  const learnt = () => {
    if (!hint) return;
    setHint(false);
    try {
      localStorage.setItem(HINT, "1");
    } catch {
      /* private window: it will say so again */
    }
  };
  const canTurn = (e: React.PointerEvent) => open && live && !(swipes && e.pointerType === "touch");
  return (
    <button
      ref={btn}
      type="button"
      className={`ksc ksc-btn ksc-made${open ? " open" : ""}${fresh ? " is-new" : ""}${swipes ? " is-swiped" : ""} ${className}`}
      style={shape(scene)}
      aria-expanded={open}
      aria-label={`${scene.name}, from ${what}. ${open ? `${scene.close}. Left and right arrows turn it` : scene.open}.`}
      onPointerDown={(e) => {
        turned.current = false;
        if (e.button !== 0 || !canTurn(e) || !player.current) return;
        drag.current = { x: e.clientX, from: player.current.turn, last: e.clientX, t: e.timeStamp, v: 0, moved: false };
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        const p = player.current;
        if (!d || !p) return;
        if (!d.moved) {
          if (Math.abs(e.clientX - d.x) < DRAG_PX) return;
          d.moved = turned.current = true;
          e.currentTarget.setPointerCapture(e.pointerId);
          p.hold();
          learnt();
        }
        const per = made.turn / 2 / (e.currentTarget.offsetWidth * HALF_TURN);
        const dt = (e.timeStamp - d.t) / 1000;
        if (dt > 0) d.v = 0.6 * d.v + 0.4 * (((e.clientX - d.last) * per) / dt);
        [d.last, d.t] = [e.clientX, e.timeStamp];
        p.turnTo(d.from + (e.clientX - d.x) * per);
      }}
      onPointerUp={(e) => {
        const d = drag.current;
        drag.current = null;
        if (d?.moved && e.timeStamp - d.t < 80) player.current?.fling(d.v);
      }}
      onPointerCancel={() => (drag.current = null)}
      onKeyDown={(e) => {
        const way = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
        const p = player.current;
        if (!way || !open || !p || swipes) return;
        e.preventDefault();
        e.stopPropagation();
        p.hold();
        p.turnTo(p.turn + way * Math.max(1, Math.round(made.turn / 24)));
      }}
      onClick={() => {
        if (turned.current) return void (turned.current = false);
        setFresh(false);
        setOpen((o) => !o);
      }}
    >
      <Picture made={made} canvas={canvas} live={live} busy={busy} />
      {fresh && (
        <span className="ksc-new" aria-hidden="true">
          new in the museum
        </span>
      )}
      {open && live && hint && !swipes && (
        <span className="ksm-hint" aria-hidden="true">
          drag to turn it
        </span>
      )}
    </button>
  );
}
